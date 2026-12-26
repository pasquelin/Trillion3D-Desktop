//! The host of the engine the editor opens on the project open (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/002-editeur-reglages-architecture.md
//! §3.2, amendment 1): started by the facade (`t3dd_engine::start_declaring`) on a thread the editor
//! makes and names, the one it adds (`HOST_THREAD`), with the declarations of every module the
//! editor links and the sets of the crates the facade does not link; joined once before the first
//! image, within `editor.engine_host.start_wait_ms`; stopped in its order at the close of the
//! editor. The server the facade waits for is the bridge of the editor: it hands the registry of
//! commands, the resolved values of the sets the editor follows and their followers to the main
//! thread, then waits for the close.
//!
//! The window of settings calls the registry by a local source of its own (origin `Local`, author
//! `Person`); its answers come back in the queue of that source, apart from the outbound queue the
//! entry point of the host reads, and wake the loop of the window by an event of its loop
//! ([`HostWake`]): a permit kept, never lost while the bridge works (amendment 1 point 9).
//! Nothing here reads the memory of the registry of settings: commands only, no lock, no shared
//! reference.
//!
//! **One registry in the process** (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, step 3; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the
//! host inscribes the commands of the editor. Beside the conductor of the engine
//! (`EDITOR_BESIDE`), they are on a track of its own, and the module `window` runs the loop of the
//! editor on the main thread ([`crate::app::WINDOW`]); in a host that serves the settings alone
//! (`EDITOR_PROGRAM`: the module `window` switched off, the tests), on the main track, left to it.
//! The session of the window opens that track on the window thread ([`TrackOpener`]) and plays its
//! boundary there; a close or a restart plays it alone while it waits for the host. Once the track
//! is held, the bridge opens the entry point of the host ([`crate::link`]): a terminal, MCP and
//! UTCP reach `editor.*` and `setting.*` by it.

use std::any::Any;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use t3dd_base::{EngineError, HostKind, HostProfile, HostSet, KnownModule};
use t3dd_command::{
    AuthorKind, BoundaryBudget, CallOrigin, CallRequest, CallTicket, Effect, Envelope, EventsRead,
    Grants, InvocationId, LocalSource, NoDocuments, PlayLimits, Registry, ServiceWaker, Status,
    SubscriptionId, TopicId, WorldAccess, WorldRead,
};
use t3dd_engine::{
    EngineBuilder, FileRefused, HostLaunch, MainThreadEngine, MainTrackHolder, ProgramCommands,
    ProgramStep, ProgramTrack, ProgramTrackOpener, ServedBy, error_text, start_declaring,
};
use t3dd_module::{
    BuildMark, InitialState, ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule,
    PresentModule, RunningModule,
};
use t3dd_reflect::Reflect;
use t3dd_settings::SettingSetDecl;
use t3dd_settings::commands::{FILE_CHANGED, ORIGIN_CHANGED, PENDING_CHANGED, SETTING_CHANGED};

use crate::engine_settings::FollowBox;

/// The name of the thread of the host the editor makes: the one thread this design adds, listed
/// (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/002-editeur-reglages-architecture.md §3.2, §5), until the facade opens the loop of service on a
/// thread of its own scheduler (the demand H to docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md).
pub(crate) const HOST_THREAD: &str = "t3dd-editor-engine-host";

/// Fixed (structure): what the editor brings to the one registry of its host (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md amendment
/// 68, point 3): its commands, its codes, and the main track, which its window holds. Those of the
/// entry point it opens ([`crate::link`]) enter the table of the host with the declaration of the
/// module `link` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
pub(crate) const EDITOR_PROGRAM: ProgramCommands = ProgramCommands {
    sets: &[&crate::command::commands::SET],
    codes: &[&crate::command::codes::LIST],
    main_track: MainTrackHolder::Program,
};

/// Fixed (structure): the same program beside the conductor of the engine, in one host: its commands
/// on a track of its own, which its window holds, the conductor keeping the main track
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1).
pub(crate) const EDITOR_BESIDE: ProgramCommands = ProgramCommands {
    main_track: MainTrackHolder::Beside,
    ..EDITOR_PROGRAM
};

/// Fixed (structure): the topics the window follows: what an agent, a terminal or a file read again changes while it
/// is open.
pub(crate) const FOLLOWED_TOPICS: [&str; 6] = [
    SETTING_CHANGED_TOPIC,
    ORIGIN_CHANGED.name,
    SETTING_PENDING_TOPIC,
    FILE_CHANGED.name,
    MODULE_TOPICS[0],
    MODULE_TOPICS[1],
];

/// Fixed (structure): the topics whose events say a module was turned on or off: the lines of its
/// settings say it (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/002-editeur-reglages-architecture.md §3.5).
const MODULE_TOPICS: [&str; 2] = [
    t3dd_module::commands::STARTED.name,
    t3dd_module::commands::STOPPED.name,
];

/// The topic whose events carry the value of a setting changed, as the registry declares it.
const SETTING_CHANGED_TOPIC: &str = SETTING_CHANGED.name;

/// The topic whose events say a value began or ceased to wait for a reload, as the registry
/// declares it.
const SETTING_PENDING_TOPIC: &str = PENDING_CHANGED.name;

/// A module for its declarations alone: its settings, its codes and its commands are in the host,
/// whose conductor starts it as a module that does nothing; a command of it says its state is not
/// there.
struct Declared(&'static dyn ModuleDefinition);

impl ModuleDefinition for Declared {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        self.0.declare()
    }

    fn prepare(&self, _: &mut PrepareContext<'_>) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(DoesNothing))
    }
}

/// What a module [`Declared`] runs as.
struct DoesNothing;

impl PreparedModule for DoesNothing {
    t3dd_module::installs_as_is!();
}

impl RunningModule for DoesNothing {
    t3dd_module::trims_nothing!();
    t3dd_module::stops_nothing!();
}

// The modules of the engine the editor links, declared to its host: what each requires and the hosts
// it lives on as its manifest says; on at the launch as the manifests say (`initial-state`), which
// the test of their names reads: all of them. `input`, `window` and `system_ui` run; the others are
// declared alone ([`Declared`]), the entry point of `link` being opened by the editor. Beside the
// conductor, those that present the main window run too ([`RUNNING`]).
static GPU: PresentModule = PresentModule::new(
    t3dd_gpu::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game, HostKind::Editor, HostKind::Tool]),
    &Declared(&t3dd_gpu_module::MODULE),
);
static INPUT: PresentModule = PresentModule::new(
    t3dd_input::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game, HostKind::Editor, HostKind::Tool]),
    &t3dd_input::MODULE,
);
static WINDOW: PresentModule = PresentModule::new(
    t3dd_platform::MODULE_NAME,
    &[t3dd_input::MODULE_NAME.0],
    HostSet::of(&[HostKind::Game, HostKind::Editor]),
    &crate::app::WINDOW,
);
static RENDER_GRAPH: PresentModule = PresentModule::new(
    t3dd_render_graph::MODULE_NAME,
    &[t3dd_gpu::MODULE_NAME.0],
    HostSet::of(&[HostKind::Game, HostKind::Editor]),
    &Declared(&t3dd_render_graph::MODULE),
);
static PRESENT: PresentModule = PresentModule::new(
    t3dd_present::MODULE_NAME,
    &[t3dd_gpu::MODULE_NAME.0, t3dd_render_graph::MODULE_NAME.0],
    HostSet::of(&[HostKind::Game, HostKind::Editor]),
    &Declared(&t3dd_present::MODULE),
);
/// The panel of measures: beside the conductor it draws in the view in space of the main window.
static DEBUG_PANEL: PresentModule = PresentModule {
    initial_state: InitialState {
        development: true,
        shipped: false,
    },
    ..PresentModule::new(
        t3dd_debug_panel::MODULE_NAME,
        &[
            t3dd_present::MODULE_NAME.0,
            t3dd_render_graph::MODULE_NAME.0,
        ],
        HostSet::of(&[HostKind::Game, HostKind::Editor]),
        &Declared(&t3dd_debug_panel::MODULE),
    )
};
static SHADER: PresentModule = PresentModule::new(
    t3dd_shader::MODULE_NAME,
    &[t3dd_gpu::MODULE_NAME.0],
    HostSet::of(&[HostKind::Game, HostKind::Editor]),
    &Declared(&t3dd_shader::MODULE),
);
static SCREEN_PASS: PresentModule = PresentModule::new(
    t3dd_screen_pass::MODULE_NAME,
    &[
        t3dd_present::MODULE_NAME.0,
        t3dd_render_graph::MODULE_NAME.0,
        t3dd_shader::MODULE_NAME.0,
    ],
    HostSet::of(&[HostKind::Game, HostKind::Editor]),
    &Declared(&t3dd_screen_pass::MODULE),
);
static RENDER: PresentModule = PresentModule::new(
    t3dd_renderer::MODULE_NAME,
    &[
        t3dd_present::MODULE_NAME.0,
        t3dd_render_graph::MODULE_NAME.0,
        t3dd_screen_pass::MODULE_NAME.0,
        t3dd_shader::MODULE_NAME.0,
    ],
    HostSet::of(&[HostKind::Game, HostKind::Editor]),
    &Declared(&t3dd_renderer::MODULE),
);
static LINK: PresentModule = PresentModule {
    switch_needs_admin: true,
    initial_state: InitialState {
        development: true,
        shipped: false,
    },
    ..PresentModule::new(
        t3dd_link::MODULE_NAME,
        &[],
        HostSet::of(&[HostKind::Game, HostKind::Editor, HostKind::Server]),
        &Declared(&t3dd_link::MODULE),
    )
};

pub(crate) static SYSTEM_UI: PresentModule = PresentModule::new(
    t3dd_system_ui::MODULE_NAME,
    &[t3dd_platform::MODULE_NAME.0],
    HostSet::of(&[HostKind::Game, HostKind::Editor]),
    &crate::own_header::MODULE,
);

/// Fixed (structure): the modules of the engine the editor links, in the order of their
/// requirements, declared to its host (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): their sets, their keys, the
/// channels of their journal, their codes. The editor opens the entry point of `link` itself
/// ([`crate::link`]) and serves the header of its window by `system_ui` ([`crate::own_header`]),
/// on the values of their sets and their switches as the host resolved them (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
/// `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
pub(crate) static MODULES: [&PresentModule; 11] = [
    &GPU,
    &INPUT,
    &WINDOW,
    &RENDER_GRAPH,
    &PRESENT,
    &DEBUG_PANEL,
    &SHADER,
    &SCREEN_PASS,
    &RENDER,
    &LINK,
    &SYSTEM_UI,
];

/// The module `gpu` running: its device, the one the render of the engine draws on.
static GPU_RUNNING: PresentModule = running(&GPU, &t3dd_gpu_module::MODULE);
static RENDER_GRAPH_RUNNING: PresentModule = running(&RENDER_GRAPH, &t3dd_render_graph::MODULE);
static PRESENT_RUNNING: PresentModule = running(&PRESENT, &t3dd_present::MODULE);
static SHADER_RUNNING: PresentModule = running(&SHADER, &t3dd_shader::MODULE);
static SCREEN_PASS_RUNNING: PresentModule = running(&SCREEN_PASS, &t3dd_screen_pass::MODULE);
/// The module `render` running: what draws the view in space ([`crate::view`]).
static RENDER_RUNNING: PresentModule = running(&RENDER, &t3dd_renderer::MODULE);

/// The module `debug_panel` running: it measures the images and the memory and draws nothing over
/// the view: the editor shows its figures in its own interface ([`crate::debug`]).
static DEBUG_PANEL_RUNNING: PresentModule = running(&DEBUG_PANEL, &t3dd_debug_panel::MEASURING);

/// What gives the main window its output ([`crate::display`]).
static DISPLAY: PresentModule = PresentModule::new(
    crate::display::MODULE_NAME,
    &[
        t3dd_present::MODULE_NAME.0,
        t3dd_render_graph::MODULE_NAME.0,
    ],
    HostSet::of(&[HostKind::Editor]),
    &crate::display::MODULE,
);

/// `declared`, run by `module` instead of declared alone.
const fn running(declared: &PresentModule, module: &'static dyn ModuleDefinition) -> PresentModule {
    PresentModule {
        module,
        ..*declared
    }
}

/// Fixed (structure): the modules of the host beside the conductor: those of [`MODULES`], the ones
/// that draw and present the main window running; `editor_display` comes after `render`, whose views
/// it gives, and does without it when it is switched off (docs/specs/P3-rendu-3d-editeur-et-personnages/359-editeur-affichage/001-editeur-affichage.md).
static RUNNING: [&PresentModule; 12] = [
    &GPU_RUNNING,
    &INPUT,
    &WINDOW,
    &RENDER_GRAPH_RUNNING,
    &PRESENT_RUNNING,
    &SHADER_RUNNING,
    &SCREEN_PASS_RUNNING,
    &RENDER_RUNNING,
    &DEBUG_PANEL_RUNNING,
    &DISPLAY,
    &LINK,
    &SYSTEM_UI,
];

/// The directory of the modules of the engine the editor knows: none beyond those it links.
static DIRECTORY: [KnownModule; 0] = [];

/// Fixed (format): the build mark of the editor, which no tool generates: none.
const NO_MARK: BuildMark = BuildMark("");

/// The sets of settings of the crates the facade does not link, passed by the editor
/// (`HostLaunch::sets`): its own and the controls' (which it follows), the scene's (its documents,
/// its loading, its edits), the server of MCP's and those of the build of the shaders, which the tool
/// `t3dd` runs (carried for their declarations alone: the editor does not run them yet); never those
/// of the tool `t3dd_project`, which no host links
/// (`engine_settings::LEFT_OUT`). Made once per process: the facade takes a list that lives as
/// long as it.
pub(crate) fn passed_sets() -> &'static [&'static SettingSetDecl] {
    static PASSED: OnceLock<Vec<&'static SettingSetDecl>> = OnceLock::new();
    PASSED.get_or_init(|| {
        crate::settings::SETTING_SETS
            .iter()
            .map(|(set, _)| *set)
            .chain(t3dd_controls::settings::SETTING_SETS.iter().copied())
            .chain(
                t3dd_scene::settings::SceneDocumentSettings::SETS
                    .iter()
                    .copied(),
            )
            .chain(
                t3dd_scene::settings::SceneLoadSettingSets::SETS
                    .iter()
                    .copied(),
            )
            .chain(
                t3dd_scene::settings::SceneSaveSettingSets::SETS
                    .iter()
                    .copied(),
            )
            .chain([t3dd_scene::settings::SceneEditSettings::DECL])
            .chain([t3dd_mcp::McpSettings::DECL])
            .chain(t3dd_shader_build::settings::SETTING_SETS.iter().copied())
            .collect()
    })
}

/// The sets the editor follows, each with its type and its copier.
pub(crate) type Follows = &'static [(
    &'static SettingSetDecl,
    &'static t3dd_reflect::TypeDesc,
    Copier,
)];

/// What copies the values of a set the editor follows, as the follower of the facade gives them,
/// into a value the main thread takes: `None` for values of another type (never: the facade gives
/// the values of the set it follows).
pub(crate) type Copier = fn(&dyn Reflect) -> Option<Box<dyn Any + Send + Sync>>;

/// What wakes the loop of the editor: given once the loop exists; a wake given before it is kept
/// as a permit, and the first look after the join reads what came.
pub(crate) struct HostWake {
    /// Raised by a wake, lowered by the reader before it reads (never after): a wake given while
    /// it reads raises it again, and its event comes.
    raised: AtomicBool,
    /// What a wake calls: an event of the loop of the window.
    target: OnceLock<Box<dyn Fn() + Send + Sync>>,
    /// The thread that waits for a wake outside of the loop ([`Self::wait_raised`]), woken too.
    waiter: arc_swap::ArcSwapOption<std::thread::Thread>,
    /// Whether the entry point of the host serves now: raised once it opens, lowered when its loop
    /// ends, whatever way; what the status bar of the window says.
    link_open: AtomicBool,
}

impl HostWake {
    /// A wake with nothing to call yet.
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            raised: AtomicBool::new(false),
            target: OnceLock::new(),
            waiter: arc_swap::ArcSwapOption::empty(),
            link_open: AtomicBool::new(false),
        })
    }

    /// Says whether the entry point of the host serves now (`open`), then wakes the loop, which
    /// shows it.
    pub(crate) fn set_link_open(&self, open: bool) {
        // Release, before the wake: the loop woken reads the state given.
        self.link_open.store(open, Ordering::Release);
        self.wake();
    }

    /// Whether the entry point of the host serves now.
    pub(crate) fn link_open(&self) -> bool {
        self.link_open.load(Ordering::Acquire)
    }

    /// What a wake calls from now on, once.
    pub(crate) fn aim(&self, target: Box<dyn Fn() + Send + Sync>) {
        let _first = self.target.set(target);
    }

    /// Raises the permit, and calls the target when the permit was down: one event of the loop per
    /// series of wakes between two reads, none lost.
    pub(crate) fn wake(&self) {
        // SeqCst: what the waker published before is seen by the reader that lowers the permit;
        // and this store then the load of the waiter, against the store of the waiter then the
        // load of the permit in `wait_raised`, cross in one order: one of the two sees the other.
        if !self.raised.swap(true, Ordering::SeqCst)
            && let Some(target) = self.target.get()
        {
            target();
        }
        if let Some(waiter) = &*self.waiter.load() {
            waiter.unpark();
        }
    }

    /// Waits, asleep, until a wake raises the permit or `until` comes; whether it is raised. What
    /// the editor does outside of its loop, when it needs an answer before it goes on (the budget
    /// of the stop of its host, before it stops it): never at an image.
    fn wait_raised(&self, until: std::time::Instant) -> bool {
        // Known before the permit is read: a wake given after the read unparks it, and its unpark
        // is kept if it comes before the park.
        self.waiter.store(Some(Arc::new(std::thread::current())));
        let raised = loop {
            // SeqCst: crosses the swap of `wake` (see there): a wake is never missed by both.
            if self.raised.load(Ordering::SeqCst) {
                break true;
            }
            let Some(left) = until
                .checked_duration_since(std::time::Instant::now())
                .filter(|left| !left.is_zero())
            else {
                break false;
            };
            std::thread::park_timeout(left);
        };
        self.waiter.store(None);
        raised
    }

    /// Lowers the permit before a read: a wake given from now on calls the target again.
    pub(crate) fn lower(&self) {
        // AcqRel: a read-modify-write, so the lowering takes the last raise in its order and sees
        // what its waker published before it; and the loads of the read that follows stay after.
        self.raised.swap(false, Ordering::AcqRel);
    }
}

/// What the registry calls when an answer comes to a local source of the window, or a call to the
/// main track the window holds from another thread (the entry point, the service): the wake of the
/// loop of the window.
pub(crate) struct WindowWaker(pub(crate) Arc<HostWake>);

impl ServiceWaker for WindowWaker {
    fn wake(&self) {
        self.0.wake();
    }
}

/// What the bridge is told by the window, on the channel whose last order, or end, stops it.
enum BridgeOrder {
    /// The session of the window took the main track: the entry point of the host opens. With it,
    /// the way of [`Self::Answered`].
    TrackTaken(Sender<BridgeOrder>),
    /// An answer came to the source of calls of the bridge.
    Answered,
    /// The end of the host: the bridge stops, whether or not the window still holds an opener of
    /// the track it never opened (a test, a launch that stops early).
    Stop,
}

/// Tells the bridge that an answer came to its source.
struct BridgeWaker(Sender<BridgeOrder>);

impl ServiceWaker for BridgeWaker {
    fn wake(&self) {
        let _ = self.0.send(BridgeOrder::Answered);
    }
}

/// What opens the main track of the host for the window, when the editor holds it (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md
/// `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, point 6 (i)): handed by the bridge with the registry, sent to the window, opened
/// there by its session ([`crate::session::Host::open`]), on the thread that plays it.
pub(crate) struct TrackOpener {
    opener: ProgramTrackOpener,
    /// Tells the bridge to open the entry point once the track is held.
    opens_link: Sender<BridgeOrder>,
    registry: Arc<Registry>,
}

impl TrackOpener {
    /// Opens the main track on the calling thread, which becomes its holder, with the bounds of
    /// play `limits`; a call that reaches it from another thread (the entry point, the service)
    /// wakes the loop of the window by `wake`. The registry it is a track of, and its guard; why
    /// it did not open otherwise. At the opening: it allocates.
    pub(crate) fn open(
        self,
        limits: &PlayLimits,
        wake: &Arc<HostWake>,
    ) -> Result<(Arc<Registry>, HeldTrack), String> {
        let waker = Box::new(WindowWaker(Arc::clone(wake)));
        let track = self.opener.open(limits, waker).map_err(|refused| {
            format!("the main track of the host: {}", error_text(&refused.error))
        })?;
        Ok((
            self.registry,
            HeldTrack {
                track,
                opens_link: Some(self.opens_link),
            },
        ))
    }
}

/// The main track of the host, held by the window that opened it ([`TrackOpener::open`]), with
/// what opens the entry point of the host once the session plays it.
pub(crate) struct HeldTrack {
    /// The guard of the track: its boundary is played on the thread of the window alone.
    pub(crate) track: ProgramTrack,
    /// Tells the bridge to open the entry point, once.
    opens_link: Option<Sender<BridgeOrder>>,
}

impl HeldTrack {
    /// Tells the bridge that the session holds the track: the entry point of the host opens, and a
    /// call from a terminal or an agent finds the commands of the editor served. Once.
    pub(crate) fn open_link(&mut self) {
        if let Some(order) = self.opens_link.take() {
            let answers = order.clone();
            let _ = order.send(BridgeOrder::TrackTaken(answers));
        }
    }

    /// Closes the track for good (`ProgramTrack::close`): every call it holds answered, then the
    /// service of the host woken, which releases a stop held at its next lot.
    pub(crate) fn close(self) {
        self.track.close();
    }

    /// Plays the boundary of the step `tick` of the track on no world, within the bounds `limits`
    /// and the budget `budget`: what the editor does while it waits for its host outside of the
    /// loop of its window (the settings of a host about to be stopped read first), so that a call
    /// of its window to the host crosses the track to the service. A command of the editor that
    /// comes then is refused: no session is lent.
    pub(crate) fn play_alone(&mut self, limits: PlayLimits, budget: BoundaryBudget, tick: u64) {
        let _report = self.track.play(
            &mut NoWorld,
            ProgramStep {
                steps: &mut NoDocuments,
                tick: t3dd_base::TickIndex(tick),
                budget,
                limits,
            },
        );
    }
}

/// The world of the boundaries played without a session ([`HeldTrack::play_alone`]): none. A call
/// of the window's settings crosses it to the service.
struct NoWorld;

impl WorldRead for NoWorld {
    fn with_resource(&self, _id: std::any::TypeId, _f: &mut dyn FnMut(&dyn Any)) -> bool {
        false
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for NoWorld {
    fn with_resource_mut(
        &mut self,
        _id: std::any::TypeId,
        _f: &mut dyn FnMut(&mut dyn Any),
    ) -> bool {
        false
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// What the bridge hands to the main thread once the host serves.
pub(crate) struct Served {
    /// The registry of commands of the host, frozen.
    pub(crate) commands: Arc<Registry>,
    /// The latest copies of the sets the editor follows: the values the start resolved, then
    /// each copy their followers post.
    pub(crate) follows: Arc<FollowBox>,
    /// The lines of the window, made from the schema on the thread of the host once it serves:
    /// handed to the link of the window by its join.
    schema: Option<Receiver<Result<crate::engine_settings::Schema, String>>>,
    /// What opens the main track, when the editor holds it: taken by the session of the window
    /// ([`crate::session::Host::open`]); none when the facade holds it.
    pub(crate) track: Option<TrackOpener>,
    /// Whether the module `system_ui` is on: the window then has its header served.
    pub(crate) system_ui_on: bool,
    /// The engine whose conductor plays the main track, when the editor is beside it: its module
    /// `window` runs the loop of the editor. None in a host that serves the settings alone.
    pub(crate) engine: Option<MainThreadEngine>,
    /// What opens the tasks of the scheduler of the host, taken by its join.
    tasks: Option<t3dd_tasks::TaskOpener>,
    /// What the entry point of the host opens with, for the one the editor opens itself while no
    /// engine serves it; none when the module `link` is off.
    pub(crate) entry: Option<crate::link::EntryValues>,
    /// What the start refused of the files of settings, and went on without: said in the log.
    pub(crate) files_refused: Vec<FileRefused>,
}

/// A host started on its thread, not yet joined. Dropped unjoined (a launch that stops early), its
/// end stops the host and joins its thread ([`HostEnd`]).
pub(crate) struct HostStart {
    ready: Receiver<Result<Served, NotStarted>>,
    end: Option<HostEnd>,
    wake: Arc<HostWake>,
    /// How long its stop is waited for ([`stop_bound`]), whatever ends it: a close, a launch that
    /// stops early, a wait that ran out.
    stop_wait: Duration,
}

/// Why a host did not start: the text the terminal says, and the refusal of the engine it comes from,
/// when it gave one, whose code, place and hint the person and a program read.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct NotStarted {
    pub(crate) text: String,
    pub(crate) refused: Option<Box<EngineError>>,
}

impl From<String> for NotStarted {
    fn from(text: String) -> Self {
        Self {
            text,
            refused: None,
        }
    }
}

impl From<EngineError> for NotStarted {
    fn from(refused: EngineError) -> Self {
        Self {
            text: error_text(&refused),
            refused: Some(Box::new(refused)),
        }
    }
}

impl std::fmt::Display for NotStarted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

/// Why the editor has no host, and the end of a host still starting when the wait for it ran
/// out: kept by the editor until it closes, then joined like any other.
pub(crate) struct Absent {
    /// What the window says.
    pub(crate) why: NotStarted,
    /// The host still starting, already told to stop as soon as it serves.
    pub(crate) end: Option<HostEnd>,
}

/// The end of the thread of a host: the bridge told to stop (its channel dropped), then the thread
/// joined. Its join waits at most `bound` ([`stop_bound`], and what is left of its start for a host
/// not joined yet): a host that does not end in time is left to the end of the process, and said.
pub(crate) struct HostEnd {
    /// What stops the bridge: its order sent, then dropped (the bridge stops too when every end of
    /// its orders is gone).
    stop: Option<Sender<BridgeOrder>>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// Disconnected when the body of the thread ends: what its end waits on, woken at once.
    done: Receiver<()>,
    bound: Duration,
}

/// Wakes the loop as it is dropped: the thread of a host ends, whatever way.
struct WakesAtTheEnd(Arc<HostWake>);

impl Drop for WakesAtTheEnd {
    fn drop(&mut self) {
        self.0.wake();
    }
}

impl HostEnd {
    /// Whether the host ended, its thread joined; told to stop at the first look. Waits for
    /// nothing: the loop is woken as the thread ends.
    pub(crate) fn over(&mut self) -> bool {
        self.tell();
        if self.thread.is_none() {
            return true;
        }
        if !matches!(self.done.try_recv(), Err(TryRecvError::Disconnected)) {
            return false;
        }
        if let Some(thread) = self.thread.take() {
            let _ended = thread.join();
        }
        true
    }

    /// Tells the bridge to stop, without waiting: the host stops as soon as it serves.
    fn tell(&mut self) {
        if let Some(stop) = self.stop.take() {
            // A bridge already gone has nothing to stop.
            let _ = stop.send(BridgeOrder::Stop);
        }
    }

    /// Its end waited for within `bound` from now on.
    pub(crate) fn bounded(mut self, bound: Duration) -> Self {
        self.bound = bound;
        self
    }

    /// Stops the host and waits for its thread within its bound; whether it ended (joined). Past
    /// the bound, the thread is left to the end of the program, and said.
    pub(crate) fn finish(mut self) -> bool {
        self.end()
    }

    /// What [`Self::finish`] does, once.
    fn end(&mut self) -> bool {
        self.tell();
        let Some(thread) = self.thread.take() else {
            return true;
        };
        if matches!(
            self.done.recv_timeout(self.bound),
            Err(RecvTimeoutError::Disconnected)
        ) {
            let _ = thread.join();
            true
        } else {
            t3dd_base::say_error!(
                "t3dd-editor: the host of the engine did not end within {} ms: left to the end of the program",
                self.bound.as_millis()
            );
            false
        }
    }
}

/// The longest the end of a host is waited for: its budget for the files of the person
/// (`engine.stop.user_files_budget_ms`), and `editor.engine_host.stop_margin_ms` for the rest of
/// its stop, as the host holds them ([`crate::engine_settings::EngineSettings::stop_wait`]), else
/// their declared defaults. A write of the file of the player is never cut.
pub(crate) fn stop_bound((budget_ms, margin_ms): (Option<u32>, Option<u32>)) -> Duration {
    let budget =
        budget_ms.unwrap_or(t3dd_engine::settings::foundation::DEFAULT_STOP_USER_FILES_BUDGET_MS);
    let margin = margin_ms.unwrap_or(crate::settings::EngineHostSettings::STOP_MARGIN_MS_DEFAULT);
    Duration::from_millis(u64::from(budget) + u64::from(margin))
}

impl Drop for HostEnd {
    fn drop(&mut self) {
        let _ended = self.end();
    }
}

/// Fixed (structure): the facts that name the folders of the person (configuration, data, cache):
/// what the self-test and the tests give their host, so that it never reads nor writes the person's.
#[cfg(any(test, feature = "self-test"))]
pub(crate) const PERSON_FOLDER_FACTS: [&str; 3] = [
    t3dd_settings::fact_names::USER_CONFIG_DIR,
    t3dd_settings::fact_names::USER_DATA_DIR,
    t3dd_settings::fact_names::USER_CACHE_DIR,
];

/// The facts of the launch that give the folders of the person as `folders` (in the order of
/// [`PERSON_FOLDER_FACTS`]).
#[cfg(any(test, feature = "self-test"))]
pub(crate) fn person_facts(
    folders: [std::path::PathBuf; PERSON_FOLDER_FACTS.len()],
) -> Vec<String> {
    PERSON_FOLDER_FACTS
        .iter()
        .zip(folders)
        .map(|(fact, folder)| format!("--fact={fact}={}", folder.display()))
        .collect()
}

/// The arguments of the launch of the host on `project`, with the values the command line of the
/// editor gives (`given`, each `--set name=value`) and the facade's own (`more`: facts given, for
/// the tests).
pub(crate) fn arguments(project: &Path, given: &[(&str, String)], more: &[String]) -> Vec<String> {
    let mut arguments = vec![String::from("--project"), project.display().to_string()];
    for (name, words) in given {
        arguments.push(String::from(t3dd_settings::file::SET_FLAG));
        arguments.push(format!("{name}={words}"));
    }
    arguments.extend(more.iter().cloned());
    arguments
}

impl HostStart {
    /// Starts the host on its thread with `arguments`, following the sets of `follow` (each with
    /// its copier), waking the editor by `wake`, the program `program` inscribed in its registry
    /// ([`EDITOR_PROGRAM`] for the editor: its commands, its codes, its main track). Returns at
    /// once: the start goes on beside what the editor opens. At the opening: it allocates.
    pub(crate) fn begin(
        arguments: Vec<String>,
        waits: (Duration, Duration),
        follow: Follows,
        hands: (Arc<HostWake>, ProgramCommands),
    ) -> Self {
        Self::begin_with(passed_sets(), arguments, waits, follow, hands)
    }

    /// [`Self::begin`], the host given the sets `sets` in place of [`passed_sets`].
    pub(crate) fn begin_with(
        sets: &'static [&'static SettingSetDecl],
        arguments: Vec<String>,
        (bound, stop_wait): (Duration, Duration),
        follow: Follows,
        (wake, program): (Arc<HostWake>, ProgramCommands),
    ) -> Self {
        let (ready_given, ready) = channel();
        let (stop, orders) = channel::<BridgeOrder>();
        let (ending, done) = channel::<()>();
        let woken = Arc::clone(&wake);
        let refused = ready_given.clone();
        // The window's end of the orders, handed with the opener of the track: dropped once its
        // one order is sent, so that the end of the host alone stops the bridge.
        let opens_link = stop.clone();
        let thread = std::thread::Builder::new()
            .name(HOST_THREAD.to_owned())
            .spawn(move || {
                // Dropped as the body ends, whatever way: the end of the host wakes at once, the
                // loop last, which then finds it ended.
                let _woken = WakesAtTheEnd(Arc::clone(&woken));
                let _ending = ending;
                let launch = HostLaunch {
                    kind: HostKind::Editor,
                    profile: HostProfile::Development,
                    arguments,
                    sets,
                    program,
                };
                let launch = if program.main_track == MainTrackHolder::Beside {
                    match start_beside(launch) {
                        Ok(Beside::Conductor(served, engine)) => {
                            let ready = (&ready_given, Some(engine));
                            bridge(&served, follow, (&woken, opens_link), ready, &orders);
                            return;
                        }
                        Ok(Beside::NoWindow(launch)) => launch,
                        Err(why) => {
                            let _ = ready_given.send(Err(why));
                            return;
                        }
                    }
                } else {
                    launch
                };
                let host = match start_declaring(launch, &MODULES, &DIRECTORY) {
                    Ok(host) => host,
                    Err(error) => {
                        let _ = ready_given.send(Err(error.into()));
                        return;
                    }
                };
                let serve = Box::new(move |served: ServedBy| {
                    let ready = (&ready_given, None);
                    bridge(&served, follow, (&woken, opens_link), ready, &orders);
                    Ok(())
                });
                let (_code, _report) = host.serve_and_report(serve);
            });
        let thread = match thread {
            Ok(thread) => Some(thread),
            Err(error) => {
                let _ = refused.send(Err(format!("the thread of the host: {error}").into()));
                None
            }
        };
        Self {
            ready,
            // Not joined yet: what is left of its start, then its stop.
            end: Some(HostEnd {
                stop: Some(stop),
                thread,
                done,
                bound: bound + stop_wait,
            }),
            wake,
            stop_wait,
        }
    }

    /// Waits at most `wait` for the host to serve: the link of the window, or why there is none
    /// (the start refused, or past `wait`; the host then stopped as soon as it serves).
    pub(crate) fn join(mut self, wait: Duration) -> Result<(EngineHostLink, Served), Absent> {
        let came = self.ready.recv_timeout(wait);
        self.joined(came, wait)
    }

    /// As [`Self::join`], without waiting: none while the host starts and `until` has not come;
    /// `wait`, how long it was given. The loop is woken once the host serves, or ends.
    pub(crate) fn look(
        &mut self,
        until: std::time::Instant,
        wait: Duration,
    ) -> Option<Result<(EngineHostLink, Served), Absent>> {
        let came = match self.ready.try_recv() {
            Ok(came) => Ok(came),
            Err(TryRecvError::Disconnected) => Err(RecvTimeoutError::Disconnected),
            Err(TryRecvError::Empty) if std::time::Instant::now() >= until => {
                Err(RecvTimeoutError::Timeout)
            }
            Err(TryRecvError::Empty) => return None,
        };
        let joined = self.joined(came, wait);
        Some(joined.map_err(|mut absent| {
            // Never joined here: its thread may still be ending.
            absent.end = absent.end.or_else(|| self.end.take());
            absent
        }))
    }

    /// The end of a host nobody waits for any more: it stops as soon as it serves.
    pub(crate) fn into_end(mut self) -> Option<HostEnd> {
        self.end.take()
    }

    /// The link of the window with what the host answered, `came`, within `wait`.
    fn joined(
        &mut self,
        came: Result<Result<Served, NotStarted>, RecvTimeoutError>,
        wait: Duration,
    ) -> Result<(EngineHostLink, Served), Absent> {
        let absent = |why: NotStarted| Absent { why, end: None };
        let mut served = match came {
            Ok(Ok(served)) => served,
            // The thread ends at once: its end joins it here.
            Ok(Err(why)) => return Err(absent(why)),
            Err(RecvTimeoutError::Disconnected) => {
                return Err(absent(
                    String::from("the host of the engine ended before it served").into(),
                ));
            }
            Err(RecvTimeoutError::Timeout) => {
                // Told to stop as soon as it serves; joined when the editor closes, within the bound
                // of its stop alone: the wait for its start is spent.
                let mut end = self.end.take();
                if let Some(end) = end.as_mut() {
                    end.tell();
                    end.bound = self.stop_wait;
                }
                return Err(Absent {
                    why: format!(
                        "the host of the engine did not start within {} ms ({setting})",
                        wait.as_millis(),
                        setting = crate::settings::EngineHostSettings::START_WAIT_MS_NAME
                    )
                    .into(),
                    end,
                });
            }
        };
        let mut link = EngineHostLink::open(
            Arc::clone(&served.commands),
            Arc::clone(&self.wake),
            self.end.take().map(|mut end| {
                // Serving: its stop alone is waited for.
                end.bound = self.stop_wait;
                end
            }),
        )
        .map_err(|why| absent(why.into()))?;
        link.schema = served.schema.take();
        // The works of the loop, whose thread joins the host, are tasks of its scheduler.
        if let Some(tasks) = served.tasks.take() {
            crate::answering::run_on(tasks);
        }
        Ok((link, served))
    }
}

/// What [`start_beside`] started.
enum Beside {
    /// A host with a conductor: what the editor serves with, and the engine its main thread runs.
    Conductor(Box<ServedBy>, MainThreadEngine),
    /// Nothing: the module `window` is switched off at the start, and the loop of the editor would
    /// have no engine to run it. The launch, for a host that serves the settings alone.
    NoWindow(HostLaunch),
}

/// Starts, on the calling thread, a host whose conductor runs the modules of the editor beside it.
/// Without what the display of the engine needs (no card), it starts again with those modules
/// declared alone: the editor then presents its main window itself. A file of the project refused is
/// no fault of the display: the start ends there.
fn start_beside(launch: HostLaunch) -> Result<Beside, NotStarted> {
    let start = |modules: &'static [&'static PresentModule]| {
        EngineBuilder::new(launch.kind, launch.profile)
            .arguments(launch.arguments.clone())
            .sets(launch.sets)
            .program(launch.program)
            .modules(modules, &DIRECTORY, NO_MARK)
            .paused()
            .start()
    };
    let mut engine = start(&RUNNING).or_else(|refused| {
        if refused.code == t3dd_engine::FILE_REFUSED {
            return Err(refused);
        }
        let why = error_text(&refused);
        t3dd_base::say_error!("t3dd-editor: the engine does not present the main window: {why}");
        start(&MODULES)
    })?;
    let served = engine.served();
    match (served, engine.given_to_main()) {
        (Some(served), Ok(engine)) => Ok(Beside::Conductor(Box::new(served), engine)),
        (served, engine) => {
            // The registry let go before the stop.
            drop(served);
            let _report = match engine {
                Ok(engine) => engine.stop(),
                Err(engine) => engine.stop(),
            };
            Ok(Beside::NoWindow(HostLaunch {
                program: ProgramCommands {
                    main_track: MainTrackHolder::Program,
                    ..launch.program
                },
                ..launch
            }))
        }
    }
}

/// The bridge between the host and the editor, on the thread of the server: what `served` gives is
/// handed to the editor, then its orders are followed until it closes or drops its end (its order
/// `Stop`), even while an opener of the track is held and never opened. The entry point is opened
/// once the session holds the track of the editor, when the module `link` is on, and stopped with
/// the bridge.
fn bridge(
    served: &ServedBy,
    follow: Follows,
    (wake, opens_link): (&Arc<HostWake>, Sender<BridgeOrder>),
    ready: (
        &Sender<Result<Served, NotStarted>>,
        Option<MainThreadEngine>,
    ),
    orders: &Receiver<BridgeOrder>,
) {
    let values = crate::link::EntryValues::of(served);
    serve_the_editor(served, follow, (wake, opens_link, values.clone()), ready);
    let mut entry = None;
    loop {
        let answers = match orders.recv() {
            Ok(BridgeOrder::TrackTaken(answers)) => answers,
            Ok(BridgeOrder::Answered) => continue,
            Ok(BridgeOrder::Stop) | Err(_) => break,
        };
        if entry.is_none() {
            // Before the first agent is served, and the change of any setting `link.*` followed.
            let taken_back = values.as_ref().and_then(|values| values.taken_back());
            if let Some(taken_back) = taken_back
                && let Err(why) = write_for_the_session(served, &taken_back, (answers, orders))
            {
                let Some(why) = why else { break };
                t3dd_base::say_error!(
                    "t3dd-editor: the host of the engine opens no entry point, what was taken back \
                     from the agents not kept: {why}"
                );
                continue;
            }
            let opened = crate::link::LinkServing::open(served, values.as_ref(), wake);
            entry = opened.unwrap_or_else(|why| {
                // An editor that let go of the track meanwhile, for another project or its close,
                // wants no entry point any more: nothing failed.
                let commands = served.commands();
                let track = commands.program_track();
                if commands.track_ready(track.unwrap_or(t3dd_base::TrackId::MAIN)) {
                    t3dd_base::say_error!(
                        "t3dd-editor: the host of the engine opens no entry point: {why}"
                    );
                }
                None
            });
        }
    }
}

/// Writes `values` in the settings of the host `served`, for the session, and waits for each on the
/// thread of the bridge, whose `orders` say by `answers` that one is answered. Why one was refused;
/// none when the bridge was told to stop meanwhile.
fn write_for_the_session(
    served: &ServedBy,
    values: &[(&str, String)],
    (answers, orders): (Sender<BridgeOrder>, &Receiver<BridgeOrder>),
) -> Result<(), Option<String>> {
    let commands = served.commands();
    let writes = Grants::NONE.grant(Effect::Control).grant_admin();
    let mut source =
        local_source_waking(&commands, writes, Box::new(BridgeWaker(answers))).map_err(Some)?;
    let written = values.iter().try_for_each(|(name, value)| {
        let args = serde_json::json!({ "name": name, "value": value }).to_string();
        let set = crate::settings_target::Level::Trial.set_command();
        let envelope = match source.call(&commands, CallRequest::json(set, &args)) {
            CallTicket::Ready(envelope) => envelope,
            CallTicket::Queued(asked) => loop {
                match source.next_answer(&commands) {
                    Some(envelope) if envelope.invocation == asked => break envelope,
                    Some(envelope) => source.give_back(envelope),
                    None => match orders.recv() {
                        Ok(BridgeOrder::Answered | BridgeOrder::TrackTaken(_)) => {}
                        Ok(BridgeOrder::Stop) | Err(_) => return Err(None),
                    },
                }
            },
        };
        match envelope.status {
            Status::Done | Status::Unchanged => Ok(()),
            _ => {
                let why = envelope.error.as_ref().map(ToString::to_string);
                Err(Some(format!("{name}: {}", why.unwrap_or_default())))
            }
        }
    });
    let _closed = source.close(&commands);
    written
}

/// On the thread of the server: the followers of the sets the editor follows given, then the
/// registry, the resolved values and, when the program holds the main track, its opener handed to
/// the editor; then the schema read.
fn serve_the_editor(
    served: &ServedBy,
    follow: Follows,
    (wake, opens_link, entry): (
        &Arc<HostWake>,
        Sender<BridgeOrder>,
        Option<crate::link::EntryValues>,
    ),
    (ready, engine): (
        &Sender<Result<Served, NotStarted>>,
        Option<MainThreadEngine>,
    ),
) {
    let commands = served.commands();
    let follows = FollowBox::new();
    for (set, _, copy) in follow {
        // The follower first, then the resolved values, posted only where the follower posted
        // nothing yet: a change between the two is the follower's, newer, and stays.
        let posted = Arc::clone(&follows);
        let woken = Arc::clone(wake);
        let copy = *copy;
        let set = *set;
        let followed = served.follow(
            set,
            Box::new(move |values| {
                if let Some(values) = copy(values) {
                    posted.post(set, values);
                    woken.wake();
                }
            }),
        );
        if !followed {
            let _ = ready.send(Err(
                format!("the host does not follow {}", set.type_name).into()
            ));
            return;
        }
        if let Some(values) = served.resolved(set).and_then(copy) {
            follows.post_first(set, values);
        }
    }
    // The opener of the main track, given once, when the program holds it; none when the facade
    // does (a host of the tests that serves the settings alone).
    let track = served
        .program_track_opener()
        .ok()
        .map(|opener| TrackOpener {
            opener,
            opens_link,
            registry: Arc::clone(&commands),
        });
    let (schema_given, schema) = channel();
    let _ = ready.send(Ok(Served {
        commands: Arc::clone(&commands),
        follows,
        schema: Some(schema),
        track,
        system_ui_on: served.module_initially_on(t3dd_system_ui::MODULE_NAME),
        engine,
        tasks: served.task_opener(),
        entry,
        files_refused: served.files_refused().to_vec(),
    }));
    // An editor open already looks at its turns.
    wake.wake();
    // The schema (some hundreds of kilobytes) read and its lines made here, after the editor was
    // told the host serves: never on the way to its first image.
    // A source that reads, and nothing else: the schema and the budget of the stop.
    let reads = Grants::NONE.grant(t3dd_command::Effect::Observe);
    let read = local_source(&commands, reads, wake).and_then(|mut source| {
        let read = crate::engine_settings::read_schema(&commands, &mut source);
        // Its answers all read: its place given back at once.
        let _closed = source.close(&commands);
        read
    });
    if schema_given.send(read).is_ok() {
        wake.wake();
    }
}

/// A local source of calls of the person on `commands`, with `grants`, its answers waking the loop
/// of the window by `wake` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1): they come to it apart,
/// never through the outbound queue the entry point of the host reads.
pub(crate) fn local_source(
    commands: &Registry,
    grants: Grants,
    wake: &Arc<HostWake>,
) -> Result<LocalSource, String> {
    local_source_waking(commands, grants, Box::new(WindowWaker(Arc::clone(wake))))
}

/// [`local_source`], its answers said by `waker`.
fn local_source_waking(
    commands: &Registry,
    grants: Grants,
    waker: Box<dyn ServiceWaker>,
) -> Result<LocalSource, String> {
    commands
        .open_local_source(CallOrigin::Local, grants, (AuthorKind::Person, 0), waker)
        .map_err(|error| format!("a source of calls of the window: {error}"))
}

/// The source of the person in front of the window on `commands`, beside the one of the window: it
/// alone holds the scope `approve`, and only what she clicks goes through it
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2).
pub(crate) fn source_of_the_person(
    commands: &Registry,
    wake: &Arc<HostWake>,
) -> Result<LocalSource, String> {
    let grants = Grants::NONE
        .grant(Effect::Observe)
        .grant(Effect::Control)
        .grant_approve();
    local_source(commands, grants, wake)
}

/// The answers the window holds for a later read in its look, each in the box it came in: the
/// box moves from the queue of its source to the window and back to the reserve of its source,
/// never copied.
pub(crate) type HeldAnswers = Vec<Box<Envelope>>;

/// The window's side of the host: its source of calls, its subscription to the topics, and the end
/// of the host when the editor owns it.
pub(crate) struct EngineHostLink {
    commands: Arc<Registry>,
    /// A local source: its answers come to it apart, never through the outbound queue the entry
    /// point of the host reads. Taken and closed when the link goes, before its host stops;
    /// always there until then.
    source: Option<LocalSource>,
    subscription: Option<SubscriptionId>,
    /// The topic `setting.changed`: the one whose events carry a value of a setting.
    changed: Option<TopicId>,
    /// The topic `setting.origin.changed`: a value stayed, where it comes from moved.
    origin: Option<TopicId>,
    /// The topic `setting.pending.changed`: a value began or ceased to wait for a reload.
    pending: Option<TopicId>,
    /// The topics that say a module was turned on or off.
    modules: [Option<TopicId>; MODULE_TOPICS.len()],
    /// The lines of the window the thread of the host makes from the schema, until they come.
    schema: Option<Receiver<Result<crate::engine_settings::Schema, String>>>,
    wake: Arc<HostWake>,
    ending: Option<HostEnd>,
    /// The settings a test wrote in the session, cleared when its link goes.
    #[cfg(test)]
    written: Vec<String>,
    /// The settings a test wrote in the file of the player, cleared when its link goes.
    #[cfg(test)]
    written_user: Vec<String>,
    /// The answers the window reads after the events read with them (the readings of the session
    /// before a save), held and read within the same look; the table keeps its room from one look
    /// to the next, emptied, never made again (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md §6).
    held: HeldAnswers,
    /// Every call sent, but the dry runs, in its order, with its arguments: what a test replays.
    #[cfg(test)]
    sent: Vec<(String, String)>,
    /// Whether the calls lent are noted in what a test replays ([`Self::note_no_lent_call`]).
    #[cfg(test)]
    notes_lent: bool,
}

impl std::fmt::Debug for EngineHostLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineHostLink")
            .field("source", &self.source.as_ref().map(LocalSource::id))
            .finish_non_exhaustive()
    }
}

impl EngineHostLink {
    /// The link of a source of calls of its own on `commands`, subscribed to the topics the window
    /// follows; `ending` stops the host at its close.
    fn open(
        commands: Arc<Registry>,
        wake: Arc<HostWake>,
        ending: Option<HostEnd>,
    ) -> Result<Self, String> {
        let mut source = local_source(&commands, Grants::NONE.grant_all(), &wake)?;
        // The window gives back what it reads: its reserve and its journal of arguments made now,
        // before any call (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1).
        source
            .reserve_envelopes(&commands)
            .map_err(|error| format!("the reserve of the window: {error}"))?;
        let topics: Vec<TopicId> = FOLLOWED_TOPICS
            .iter()
            .filter_map(|name| commands.topic(name))
            .collect();
        let subscription = commands.subscribe(source.id(), &topics);
        let changed = commands.topic(SETTING_CHANGED_TOPIC);
        let origin = commands.topic(ORIGIN_CHANGED.name);
        let pending = commands.topic(SETTING_PENDING_TOPIC);
        let modules = MODULE_TOPICS.map(|name| commands.topic(name));
        Ok(Self {
            commands,
            source: Some(source),
            subscription,
            changed,
            origin,
            pending,
            modules,
            schema: None,
            wake,
            ending,
            #[cfg(test)]
            written: Vec::new(),
            #[cfg(test)]
            written_user: Vec::new(),
            held: Vec::new(),
            #[cfg(test)]
            sent: Vec::new(),
            #[cfg(test)]
            notes_lent: true,
        })
    }

    /// A second link on the registry of the host of this one, which keeps owning it: its own
    /// source and subscription (the tests, which share the host of their program).
    #[cfg(test)]
    pub(crate) fn beside(&self) -> Result<Self, String> {
        Self::open(Arc::clone(&self.commands), Arc::clone(&self.wake), None)
    }

    /// The link of a window on `commands`, the registry of a host a test runs itself.
    #[cfg(test)]
    pub(crate) fn on(commands: Arc<Registry>) -> Result<Self, String> {
        Self::open(commands, HostWake::new(), None)
    }

    /// Calls `name` with the JSON `args`, never waiting: an answer ready now is given back, else
    /// it comes in the queue of the source of the window ([`Self::next_answer`]).
    pub(crate) fn call(&mut self, name: &str, args: &str) -> CallTicket {
        #[cfg(test)]
        self.note_call(name, args);
        self.send(CallRequest::json(name, args))
    }

    /// Calls `name` with `args`, lent, never waiting, as [`Self::call`]: the registry copies them
    /// into the box its source keeps, so that a call of a command whose envelope is kept
    /// allocates nothing (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, step 1b). Each envelope read is given back
    /// ([`Self::give_back`]).
    pub(crate) fn lend(&mut self, name: &str, args: &dyn Reflect) -> CallTicket {
        #[cfg(test)]
        if self.notes_lent {
            match serde_json::to_string(&t3dd_reflect::ValueToSerde(args)) {
                Ok(json) => self.note_call(name, &json),
                Err(error) => panic!("the arguments of {name} in JSON: {error}"),
            }
        }
        self.send(CallRequest::lent(name, args))
    }

    /// Sends `request` through the source of the window. Once its source is closed, which happens
    /// only as the link goes, the answer says the link to the host gone.
    fn send(&mut self, request: CallRequest<'_>) -> CallTicket {
        match self.source.as_mut() {
            Some(source) => source.call(&self.commands, request),
            None => CallTicket::Ready(Box::new(Envelope::link_interrupted(InvocationId::NONE))),
        }
    }

    /// Gives back `envelope`, read: the reserve of the source of the window keeps it, with its
    /// boxes, for the next call of its command (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1).
    pub(crate) fn give_back(&mut self, envelope: Box<Envelope>) {
        if let Some(source) = self.source.as_mut() {
            source.give_back(envelope);
        }
    }

    /// Holds `envelope`, an answer the window reads later in the same look ([`Self::take_held`]).
    pub(crate) fn hold(&mut self, envelope: Box<Envelope>) {
        self.held.push(envelope);
    }

    /// The answers held, taken out of their kept table while each is read; put back emptied
    /// ([`Self::put_held`]).
    pub(crate) fn take_held(&mut self) -> HeldAnswers {
        std::mem::take(&mut self.held)
    }

    /// Puts back the table of the answers held, emptied: its room kept for the next look.
    pub(crate) fn put_held(&mut self, mut held: HeldAnswers) {
        held.clear();
        self.held = held;
    }

    /// Whether the link holds an answer for a later read in its look ([`Self::hold`]).
    #[cfg(test)]
    pub(crate) fn holds(&self) -> bool {
        !self.held.is_empty()
    }

    /// Notes the call of `name` with the JSON `args`: what a test replays, and the settings it
    /// wrote, cleared when its link goes.
    #[cfg(test)]
    fn note_call(&mut self, name: &str, args: &str) {
        if let Some(written) = match name {
            "setting.set" => Some(&mut self.written),
            "setting.user.set" => Some(&mut self.written_user),
            _ => None,
        } && let Ok(serde_json::Value::Object(map)) = serde_json::from_str(args)
            && let Some(serde_json::Value::String(named)) = map.get("name")
        {
            written.push(named.clone());
        }
        self.sent.push((name.to_owned(), args.to_owned()));
    }

    /// The calls lent from now on are noted no more ([`Self::note_call`]), which allocates: what a
    /// test that counts the allocations of a gesture asks, once the settings it writes are noted
    /// (each cleared when its link goes).
    #[cfg(test)]
    pub(crate) fn note_no_lent_call(&mut self) {
        self.notes_lent = false;
    }

    /// What the reserve of the envelopes of the window counted.
    #[cfg(test)]
    pub(crate) fn reserve_counts(&self) -> t3dd_command::ReserveCounts {
        self.source
            .as_ref()
            .map(LocalSource::reserve_counts)
            .unwrap_or_default()
    }

    /// Calls `name` with the JSON `args` as a dry run, never waiting: nothing is written, the
    /// answer says what the call would do (the warning that a stronger level masks the value,
    /// `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/002-editeur-reglages-architecture.md` §3.4).
    pub(crate) fn call_dry(&mut self, name: &str, args: &str) -> CallTicket {
        self.send(CallRequest::json(name, args).dry_run())
    }

    /// The answer `envelope` as JSON, read by its registry: what a test reads of a result the
    /// editor has no type for (`backup.list`).
    #[cfg(test)]
    pub(crate) fn json_of(&self, envelope: &Envelope) -> serde_json::Value {
        envelope.json_value(&self.commands)
    }

    /// Every call this link sent, but the dry runs, in its order, with its arguments.
    #[cfg(test)]
    pub(crate) fn sent(&self) -> &[(String, String)] {
        &self.sent
    }

    /// A source of calls of the window beside the one of this link, whose answers and events wake the
    /// same loop, with the registry it calls.
    pub(crate) fn source_beside(&self) -> Result<(Arc<Registry>, LocalSource), String> {
        let source = local_source(&self.commands, Grants::NONE.grant_all(), &self.wake)?;
        Ok((Arc::clone(&self.commands), source))
    }

    /// Lowers the permit of the wake: what comes from now on wakes the loop again. Called before
    /// the answers and the events are read, never after.
    pub(crate) fn lower(&self) {
        self.wake.lower();
    }

    /// Waits, asleep, until the host wakes the link or `until` comes; whether it woke it.
    pub(crate) fn wait_wake(&self, until: std::time::Instant) -> bool {
        self.wake.wait_raised(until)
    }

    /// The next answer of a call of the window, in the queue of its source.
    pub(crate) fn next_answer(&mut self) -> Option<Box<Envelope>> {
        self.source.as_mut()?.next_answer(&self.commands)
    }

    /// Whether the main track of the host is open and held by the window, its own wake set: two
    /// atomic reads.
    pub(crate) fn main_track_open(&self) -> bool {
        self.commands.track_ready(t3dd_base::TrackId::MAIN)
    }

    /// The delay a call refused `busy` on the main track waits before it is asked again, as the
    /// track advises it: one atomic read.
    pub(crate) fn busy_retry(&self) -> Duration {
        Duration::from_millis(self.commands.retry_after_ms(t3dd_base::TrackId::MAIN))
    }

    /// What wakes the loop of the window when the host answers or calls come to its track.
    pub(crate) fn wake(&self) -> &Arc<HostWake> {
        &self.wake
    }

    /// The schema the thread of the host reads, waited for at most `wait` when it has not come:
    /// what the editor needs before it stops its host at once (the budget of its stop). Blocks the
    /// calling thread, never at an image: before a host started again, or at the close.
    pub(crate) fn wait_schema(
        &mut self,
        wait: Duration,
    ) -> Option<Result<crate::engine_settings::Schema, String>> {
        let read = self.schema.as_ref()?.recv_timeout(wait).ok()?;
        self.schema = None;
        Some(read)
    }

    /// The lines the thread of the host made from the schema, once they came; asked once.
    pub(crate) fn take_schema(&mut self) -> Option<Result<crate::engine_settings::Schema, String>> {
        let read = self.schema.as_ref()?.try_recv().ok()?;
        self.schema = None;
        Some(read)
    }

    /// Reads the schema now, on the calling thread, by the reading of the thread of the host: what
    /// a test does, on the host of its program.
    #[cfg(test)]
    pub(crate) fn read_schema_now(&mut self) -> Result<crate::engine_settings::Schema, String> {
        let source = self.source.as_mut().ok_or("the link is closed")?;
        crate::engine_settings::read_schema(&self.commands, source)
    }

    /// The topic `setting.changed`, by its number: an event of another topic carries no value.
    pub(crate) fn changed_topic(&self) -> Option<TopicId> {
        self.changed
    }

    /// The topic `setting.origin.changed`, by its number: its events carry the words of
    /// `setting.changed`, without a value.
    pub(crate) fn origin_topic(&self) -> Option<TopicId> {
        self.origin
    }

    /// The topic `setting.pending.changed`, by its number.
    pub(crate) fn pending_topic(&self) -> Option<TopicId> {
        self.pending
    }

    /// Whether the call of the word `invocation` (`invocation_word`, as an event names its call)
    /// is one of the window's own: its source is the window's, whatever its rank.
    pub(crate) fn is_own_call(&self, invocation: u64) -> bool {
        // The word carries no run: the number of the source tells it.
        self.source.as_ref().is_some_and(|source| {
            t3dd_settings::commands::invocation_of(invocation)
                .source
                .number
                == source.id().number
        })
    }

    /// Whether `topic` says a module was turned on or off.
    pub(crate) fn is_module_topic(&self, topic: TopicId) -> bool {
        self.modules.contains(&Some(topic))
    }

    /// The events of the followed topics sorted since the last read; `None` without a
    /// subscription, or once the subscription is gone.
    /// At most `limit` events (`editor.engine_host.events_per_read`).
    pub(crate) fn read_events(&self, limit: usize) -> Option<EventsRead> {
        let subscription = self.subscription?;
        self.commands
            .read_subscription(self.source.as_ref()?.id(), subscription, limit)
            .ok()
    }

    /// The end of the host this link owns, waited for within `bound` when the link goes
    /// ([`crate::engine_settings::EngineSettings::stop_wait`]): what its budget and the margin of
    /// the editor say as the host holds them.
    pub(crate) fn bound_stop(&mut self, bound: Duration) {
        if let Some(end) = self.ending.as_mut() {
            end.bound = bound;
        }
    }

    /// How long the end of the host is waited for when the link goes.
    #[cfg(test)]
    pub(crate) fn stop_bound(&self) -> Option<Duration> {
        self.ending.as_ref().map(|end| end.bound)
    }

    /// The engine stopped by itself: the bridge lets go of the entry point of the host, which refuses
    /// every call from then on, and ends; nothing is waited for.
    pub(crate) fn leave_engine(&mut self) {
        if let Some(ending) = self.ending.as_mut() {
            ending.tell();
        }
    }

    /// [`Self::stop`], the end of the host this link owns waited for within `bound` (a multiple of
    /// [`stop_bound`]); whether it ended.
    pub(crate) fn stop_within(mut self, bound: Duration) -> bool {
        // In the order of the drop: the source ends first (and what a test wrote is cleared) while
        // the host still serves, then the host stops and its end is waited for.
        let ending = self.ending.take();
        self.stop();
        ending.is_none_or(|end| end.bounded(bound).finish())
    }

    /// Ends the source, and gives the end of the host this link owns, told to stop: waited for by
    /// its looks ([`HostEnd::over`]), never here.
    pub(crate) fn into_end(mut self) -> Option<HostEnd> {
        let mut end = self.ending.take();
        if let Some(end) = end.as_mut() {
            end.tell();
        }
        end
    }

    /// Ends the source; and the host when this link owns it, in its order: what the files of the
    /// person wait for is written before it returns (`engine.stop.user_files_budget_ms`).
    pub(crate) fn stop(self) {
        drop(self);
    }

    /// Keeps what the test wrote when the link goes: the test reads it after.
    #[cfg(test)]
    pub(crate) fn keep_what_a_test_wrote(&mut self) {
        self.written.clear();
        self.written_user.clear();
    }

    /// What a test wrote in the session of the host of its program, and in the file of its player,
    /// is cleared, and the copies of the sets followed are posted again, before the next test reads
    /// them: each test leaves the host as it found it.
    #[cfg(test)]
    fn clear_what_a_test_wrote(&mut self) {
        if self.written.is_empty() && self.written_user.is_empty() {
            return;
        }
        let names = |written: &mut Vec<String>| {
            let mut names = std::mem::take(written);
            names.sort();
            names.dedup();
            (!names.is_empty()).then(|| serde_json::json!({"names": names}).to_string())
        };
        let (clear, clear_user) = (names(&mut self.written), names(&mut self.written_user));
        // The copies the lot of the clear posts come after its answer: a reading asked after it is
        // answered after that lot. One deadline for the three answers: a host that no longer
        // answers (a test that panics on it) holds the drop one bound at most, never three.
        let deadline = std::time::Instant::now() + t3dd_base::test_support::TEST_WAIT_LIMIT;
        for (name, args) in [
            ("setting.clear", clear),
            ("setting.user.clear", clear_user),
            ("setting.list", Some(String::from(r#"{"limit":1}"#))),
        ]
        .into_iter()
        // A list left empty sends nothing.
        .filter_map(|(name, args)| Some((name, args?)))
        {
            let args = args.as_str();
            let CallTicket::Queued(asked) = self.call(name, args) else {
                continue;
            };
            let came = t3dd_base::test_support::until_within(
                deadline.saturating_duration_since(std::time::Instant::now()),
                t3dd_base::test_support::TEST_PAUSE,
                &mut || {
                    std::iter::from_fn(|| self.next_answer())
                        .any(|answer| answer.invocation == asked)
                },
            );
            assert!(
                came || std::thread::panicking(),
                "{name} of the session of a test answers"
            );
        }
    }
}

impl Drop for EngineHostLink {
    /// The source ends with the link, closed while its host still serves: its subscriptions and
    /// its waits ended now, the answers it never read counted, its place given back; then the host
    /// when the link owns it, in its order: a link dropped without its stop (a failure, a test that
    /// panics) stops its host all the same.
    fn drop(&mut self) {
        #[cfg(test)]
        self.clear_what_a_test_wrote();
        if let Some(source) = self.source.take() {
            // A registry that is not the one it opened in cannot be: its place goes back all the
            // same.
            let _closed = source.close(&self.commands);
        }
        // The host this link owns stops and its thread is joined ([`HostEnd`]).
        self.ending = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_kit::host_turn;
    use std::sync::atomic::AtomicU32;
    use t3dd_base::test_support::TEST_WAIT_LIMIT;

    /// A wake given while the reader works, after it lowered the permit, calls the loop again: the
    /// reader lowers before it reads, never after. Fault caught: the permit lowered after the
    /// reading (or never), which swallows the wake of an answer come while it read, and leaves it
    /// in its queue until a wake that may never come.
    #[test]
    fn a_wake_during_the_work_of_the_bridge_is_not_lost() {
        let wake = HostWake::new();
        let events = Arc::new(AtomicU32::new(0));
        let counted = Arc::clone(&events);
        wake.aim(Box::new(move || {
            counted.fetch_add(1, Ordering::Relaxed);
        }));
        let count = || events.load(Ordering::Relaxed);
        // An answer comes: the loop is called once, however many wakes before it reads.
        wake.wake();
        wake.wake();
        assert_eq!(count(), 1, "one event for a series of wakes");
        // The loop reads: it lowers the permit first; an answer comes while it reads.
        wake.lower();
        wake.wake();
        assert_eq!(
            count(),
            2,
            "the wake given during the reading calls the loop again"
        );
        // A wake given before the loop could hear it is kept: the first look reads what came.
        let early = HostWake::new();
        early.wake();
        assert!(early.raised.load(Ordering::Acquire), "kept as a permit");
    }

    /// A link stopped within a bound ends its source, and clears what its window wrote, while its
    /// host still serves, then waits for the end of the host: in the order of its drop. Fault
    /// caught: the host stopped first, and the last calls of the link sent to a host that answers
    /// no more.
    #[test]
    fn a_link_stopped_within_a_bound_ends_its_source_before_its_host() {
        let mut turn = host_turn();
        let folder = turn.alone();
        let (mut link, _served) = match folder.start(&[]) {
            Ok(joined) => joined,
            Err(why) => panic!("the host starts: {why}"),
        };
        let CallTicket::Queued(asked) =
            link.call("setting.set", r#"{"name":"editor.log_lines","value":"13"}"#)
        else {
            panic!("the write is answered by the host");
        };
        let answered = crate::test_kit::until(|| {
            std::iter::from_fn(|| link.next_answer()).any(|answer| answer.invocation == asked)
        });
        assert!(answered, "the value is taken");
        // What the link wrote is cleared at its end: answered only by a host that still serves.
        assert!(
            link.stop_within(TEST_WAIT_LIMIT),
            "the host ended within its bound"
        );
    }

    /// A link that goes closes its source while its host serves: its subscription to the topics
    /// the window follows ends at once, not at the next sorting of the events. Fault caught: the
    /// source let go without its close, its subscription still counted after the link went.
    #[test]
    fn a_link_that_goes_ends_its_subscriptions_at_once() {
        let mut turn = host_turn();
        let folder = turn.alone();
        let (link, served) = match folder.start(&[]) {
            Ok(joined) => joined,
            Err(why) => panic!("the host starts: {why}"),
        };
        let Some(topic) = served.commands.topic(SETTING_CHANGED_TOPIC) else {
            panic!("the host knows setting.changed");
        };
        let before = served.commands.subscribers(topic);
        let beside = match link.beside() {
            Ok(beside) => beside,
            Err(why) => panic!("a second link: {why}"),
        };
        assert_eq!(served.commands.subscribers(topic), before + 1);
        drop(beside);
        assert_eq!(
            served.commands.subscribers(topic),
            before,
            "its subscription ended as it went"
        );
        link.stop();
    }

    /// What the person writes in the file of the player of this project waits for its delay
    /// (`setting.user_save_delay_ms`); the editor that closes before it writes it all the same, in
    /// the order of the stop of the host. Fault caught: a value lost at the close (a host left to
    /// end alone, its link never waiting for it).
    #[test]
    fn the_editor_close_writes_the_waiting_player_file() {
        let mut turn = host_turn();
        let folder = turn.alone();
        let (mut link, _served) = match folder.start(&[]) {
            Ok(joined) => joined,
            Err(why) => panic!("the host starts: {why}"),
        };
        let name = crate::settings::EditorSettings::KEY_TURN_NAME;
        let CallTicket::Queued(asked) = link.call(
            "setting.user.set",
            &serde_json::json!({"name": name, "value": "0.5"}).to_string(),
        ) else {
            panic!("the write is answered by the host");
        };
        let answered = crate::test_kit::until(|| {
            std::iter::from_fn(|| link.next_answer()).any(|answer| answer.invocation == asked)
        });
        assert!(answered, "the value is taken");
        // Closed at once, well within the delay of the file: what it wrote stays, the file is the
        // test.
        link.keep_what_a_test_wrote();
        link.stop();
        let written = files_under(&folder.user())
            .iter()
            .any(|file| std::fs::read_to_string(file).is_ok_and(|text| text.contains(name)));
        assert!(
            written,
            "the file of the player holds {name} once the editor closed"
        );
    }

    /// Every file under `folder`, its sub-folders included.
    fn files_under(folder: &Path) -> Vec<std::path::PathBuf> {
        let mut files = Vec::new();
        let mut folders = vec![folder.to_path_buf()];
        while let Some(folder) = folders.pop() {
            let Ok(entries) = std::fs::read_dir(&folder) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    files.push(path);
                }
            }
        }
        files
    }

    /// A host that cannot start (its project is no folder) says why, and nothing waits for it.
    #[test]
    fn a_start_refused_says_why() {
        let mut turn = host_turn();
        let folder = turn.alone();
        let missing = folder.project().join("no-such-folder");
        let refused = HostStart::begin(
            arguments(&missing, &[], &folder.facts()),
            (TEST_WAIT_LIMIT, TEST_WAIT_LIMIT),
            &crate::engine_settings::FOLLOWED,
            (HostWake::new(), EDITOR_PROGRAM),
        )
        .join(TEST_WAIT_LIMIT);
        let Err(absent) = refused else {
            panic!("a project that is no folder is refused");
        };
        assert!(absent.why.text.contains("no-such-folder"), "{}", absent.why);
    }

    /// A line refused in the file of the project, the file of the person that is no JSON, and that
    /// for all her projects that is no TOML, stop no start: the host serves on the rest, each file as
    /// it was, and what it left out is handed to the editor, which says it. Faults posed: only the
    /// standard error said it → nothing to say; the file for all the projects taken for one of the
    /// project → no start.
    #[test]
    fn what_the_start_leaves_out_of_the_settings_is_handed_to_the_editor() {
        const LINE_REFUSED: &str = "[values]\n\"no.such\" = 1\n";
        let mut turn = crate::test_kit::host_turn();
        let folder = turn.alone_on(Some(LINE_REFUSED));
        let person = folder.user().join("t3dd/projects/project");
        let written = std::fs::create_dir_all(&person)
            .and_then(|()| std::fs::write(person.join("settings.json"), "{ no JSON"));
        assert!(written.is_ok(), "{written:?}");
        const NO_TOML: &str = "[values\n";
        let all = folder
            .user()
            .join(t3dd_settings::commands::ALL_PROJECTS_FILE_PATH);
        let written = std::fs::write(&all, NO_TOML);
        assert!(written.is_ok(), "{written:?}");
        let (link, served) = folder
            .start(&[])
            .unwrap_or_else(|why| panic!("the host starts: {why}"));
        let said = &served.files_refused;
        let says = |file: &str, line: &str| {
            said.iter()
                .any(|refused| refused.path.ends_with(file) && refused.why.contains(line))
        };
        assert!(says("project.toml", "line 2"), "{said:?}");
        assert!(says("settings.json", "line 1"), "{said:?}");
        assert!(says("all-projects.toml", "line 1"), "{said:?}");
        drop(link);
        let left = std::fs::read_to_string(&all).ok();
        assert_eq!(left.as_deref(), Some(NO_TOML), "never written");
    }

    /// The thread of a host is always joined: a start dropped before its join (a launch that stops
    /// early), and one whose wait ran out, end before the next host starts, which the facade
    /// refuses while another runs; a host stopped while the window holds the opener of its track,
    /// never opened, ends too. Faults caught: a thread left to end alone, its host still running
    /// when the next one starts; a bridge that waits for the opener to go before it stops.
    #[test]
    fn the_thread_of_a_host_is_always_joined() {
        let mut turn = host_turn();
        let folder = turn.alone();
        let start = || {
            HostStart::begin(
                arguments(&folder.project(), &[], &folder.facts()),
                (TEST_WAIT_LIMIT, TEST_WAIT_LIMIT),
                &crate::engine_settings::FOLLOWED,
                (HostWake::new(), EDITOR_PROGRAM),
            )
        };
        // Dropped unjoined.
        drop(start());
        // Its wait run out at once: its end kept, then dropped.
        let late = start().join(Duration::ZERO);
        let Err(absent) = late else {
            panic!("a wait of no time runs out");
        };
        drop(absent.end);
        // The next host starts: none runs any more.
        let (link, served) = match start().join(TEST_WAIT_LIMIT) {
            Ok(joined) => joined,
            Err(absent) => panic!("{}", absent.why),
        };
        // Stopped while the window still holds the opener of the track it never opened: it ends.
        assert!(served.track.is_some(), "the editor holds the main track");
        assert!(
            link.stop_within(TEST_WAIT_LIMIT),
            "a host ends while an opener of its track is held"
        );
        drop(served);
    }

    /// The texts the command line gives reach the host whole: a font named like a number, a path
    /// with quotes. Fault caught: a text read by the host as a number (`--set editor.font.path=2024`)
    /// and the start refused, or a quote that cuts it.
    #[test]
    fn a_text_of_the_command_line_reaches_the_host_whole() {
        let mut turn = host_turn();
        let folder = turn.alone();
        for font in ["2024", "a \"quoted\" font", "true"] {
            let given = crate::engine_settings::host_words(&[(
                crate::settings::FontSettings::PATH_NAME,
                font.to_owned(),
            )]);
            let (link, served) = match folder.start(&given) {
                Ok(joined) => joined,
                Err(why) => panic!("{font}: the host starts: {why}"),
            };
            let settings = crate::engine_settings::EngineSettings::of_host(served.follows);
            assert_eq!(settings.followed().font.now().path, font);
            link.stop();
        }
    }
}
