//! The run of a host that runs a conductor (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/011-core-api-publique.md` §4):
//! a game, an editor, `p1-simulation`. [`EngineBuilder`] fills the launch and starts the
//! host — the start common to every host, then the conductor, its attachment, its service hooks,
//! the modules and the first image —; [`Engine::run`] runs the conductor on the calling thread
//! until a stop is asked; [`Engine::stop`] stops the host in order, and an [`Engine`] dropped
//! without it does the same. When a loop of the system takes the main thread (the module
//! `window`), the conductor runs on a thread of its own and
//! [`Engine::run`] gives the calling thread to that loop ([`main_thread`]).

mod births;
mod copies;
mod costs;
mod journal_file;
mod loading;
mod main_thread;
mod modules;
mod pressure;
pub(crate) mod role;
mod sink;
mod source;
mod start;
mod world;

use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use t3dd_base::{
    ArgValue, EngineError, HostKind, HostProfile, KnownModule, NO_MODULES, Nanos, SessionSeed,
    TrackId,
};
use t3dd_collections::BoundedQueue;
use t3dd_command::Registry;
use t3dd_frame::conductor::{ConductorStatus, FrameConductor};
use t3dd_frame::service::ServiceNode;
use t3dd_frame::track::FrameError;
use t3dd_journal::IdleWakerHold;
use t3dd_module::{BuildMark, ChangeCause, PresentModule, ServiceContext};
use t3dd_settings::SettingSetDecl;
use t3dd_settings::commands::{SettingsService, UserSave};
use t3dd_tasks::{DedicatedThread, Scheduler, codes as scheduler_codes};

pub use main_thread::TurnsWake;
pub(crate) use main_thread::{MainThreadWait, takes_the_main_thread};
pub(crate) use modules::{
    DeclaredModules, born_before_freeze, born_on_resolved, check_stop_waits, inscribe_modules,
};
pub(crate) use start::initially_on;
pub(crate) use world::{main_rate, main_types, step_period, world_declarations};

use self::source::FacadeServices;
use crate::boot::files::host_storage;
use crate::boot::{ConductorLaunch, HostLaunch, ProgramCommands, StartParts, start_parts};
use crate::engine_commands::StopAsk;
use crate::host::{ServedBy, SetsOfProgram};
use crate::stop::{
    LotsAtTheStop, StopReport, ask_threads_to_end, every_save_tried, finish, serve_the_stop,
    threads_running,
};

/// Puts `value` in the passage of one place `queue`, in place of a value not taken yet: the
/// last wins.
pub(crate) fn put_last<T>(queue: &BoundedQueue<T>, value: T) {
    if let Err(refused) = queue.push(value) {
        let _older = queue.pop();
        let _ = queue.push(refused);
    }
}

/// What the facade does while it waits on work of the service it posted — the preparations of
/// the start, the pump of the scheduler and the application of `task.*` at the stop —: one slice
/// of the work of the service played on the attachment of `conductor`, so that the wait never
/// hangs on a worker of the service the system keeps off the cores for its class; whether it
/// played any task. A refusal is said once, `waiting` naming the wait: a refusal that holds for
/// good (`refused_for_good`) ends the help, and the wait sleeps until the work ends, as before;
/// any other is tried again at the next call.
pub(crate) fn helping<'a>(
    conductor: &'a mut FrameConductor,
    scheduler: &'a Scheduler,
    waiting: &'static str,
) -> impl FnMut() -> bool + 'a {
    helping_by(move || conductor.help_service(scheduler), waiting)
}

/// `helping`, one slice of help played by `help`.
fn helping_by(
    mut help: impl FnMut() -> Result<bool, FrameError>,
    waiting: &'static str,
) -> impl FnMut() -> bool {
    let (mut told, mut ended) = (false, false);
    move || {
        if ended {
            return false;
        }
        match help() {
            Ok(played) => played,
            Err(error) => {
                ended = refused_for_good(&error);
                if !told {
                    told = true;
                    t3dd_journal::journal!(
                        warn,
                        "engine",
                        "{} without playing the work of the service: {}",
                        waiting,
                        error.to_string()
                    );
                }
                false
            }
        }
    }
}

/// Whether the scheduler refused the help for good: by the code its refusal carries in the
/// detail `code`, the calling thread runs a task (`task.wait_inside_task`) or is a worker
/// (`task.wait_on_worker`) — what the thread of the facade is never changes. Any other refusal
/// (`task.too_many_threads`, a place of attached thread taken for a while…) may pass.
fn refused_for_good(error: &FrameError) -> bool {
    let Some(args) = error.message.args() else {
        return false;
    };
    let Some(at) = error
        .message
        .template()
        .names
        .iter()
        .position(|name| *name == REFUSAL_DETAIL)
    else {
        return false;
    };
    matches!(
        args.value(at),
        Some(ArgValue::Text { text, .. })
            if text == scheduler_codes::WAIT_INSIDE_TASK.as_str()
                || text == scheduler_codes::WAIT_ON_WORKER.as_str()
    )
}

/// Fixed (format): the name of the detail of a refusal of the frame loop that carries the code
/// of the scheduler.
const REFUSAL_DETAIL: &str = "code";

/// Fixed (format): the build mark of a program that names no module.
const NO_MARK: BuildMark = BuildMark("");

/// The conductor of a host that names no module: none present, none known, no build mark, no
/// seed given, no value offered.
fn conductor_without_modules() -> ConductorLaunch {
    ConductorLaunch {
        present: &[],
        directory: NO_MODULES,
        mark: NO_MARK,
        seed: None,
        host_offers: Vec::new(),
        service_nodes: Vec::new(),
    }
}

/// What a program gives the facade to start a host that runs a conductor.
pub struct EngineBuilder {
    launch: HostLaunch,
    conductor: ConductorLaunch,
    /// Whether the main track starts paused.
    paused: bool,
}

impl EngineBuilder {
    /// A host of kind `host` launched with the profile `profile`, its arguments those of the
    /// process, the name of the program left out; no module.
    pub fn new(host: HostKind, profile: HostProfile) -> Self {
        Self {
            launch: HostLaunch {
                kind: host,
                profile,
                arguments: std::env::args().skip(1).collect(),
                sets: &[],
                program: ProgramCommands::NONE,
            },
            conductor: conductor_without_modules(),
            paused: false,
        }
    }

    /// Replaces the arguments of the process by `arguments` (a test, an editor that opens a
    /// project it chose: `--project <folder>`).
    #[must_use]
    pub fn arguments(mut self, arguments: Vec<String>) -> Self {
        self.launch.arguments = arguments;
        self
    }

    /// The modules present, in the order of the start, every module of the engine, and the build
    /// mark of the program.
    #[must_use]
    pub fn modules(
        mut self,
        present: &'static [&'static PresentModule],
        directory: &'static [KnownModule],
        mark: BuildMark,
    ) -> Self {
        self.conductor.present = present;
        self.conductor.directory = directory;
        self.conductor.mark = mark;
        self
    }

    /// The global allocator of the program: the constant `ENGINE_ALLOCATOR` its line
    /// `t3dd_alloc::install_engine_allocator!` writes. `memory.allocator` and `memory.info` show
    /// it. Without this call, they show the system's allocator, which a program without the line
    /// runs on. Said for the whole process, at once: the first one stays.
    #[must_use]
    pub fn allocator(self, choice: t3dd_alloc::AllocatorChoice) -> Self {
        t3dd_alloc::say_installed_choice(choice);
        self
    }

    /// The seed of the session: it wins over `id.session_seed` and the entropy (a test, a
    /// replay).
    #[must_use]
    pub fn session_seed(mut self, seed: SessionSeed) -> Self {
        self.conductor.seed = Some(seed);
        self
    }

    /// The commands and the codes of the program (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): its sets
    /// inscribed after those of the foundation and before those of the modules, its codes in the
    /// table of the host. The start refuses `MainTrackHolder::Program` (`engine.main_track_held`),
    /// before any thread: a conductor holds the main track. `MainTrackHolder::Beside` gives the
    /// program a track of its own ([`Engine::served`]). `ProgramCommands::NONE` by default.
    #[must_use]
    pub fn program(mut self, program: ProgramCommands) -> Self {
        self.launch.program = program;
        self
    }

    /// The sets of settings of the program itself, inscribed with those of the foundation. None by
    /// default: those of the modules are inscribed by their declarations.
    #[must_use]
    pub fn sets(mut self, sets: &'static [&'static SettingSetDecl]) -> Self {
        self.launch.sets = sets;
        self
    }

    /// Starts the main track paused, as `frame.pause` leaves it: an editor, whose world does not play
    /// until it is asked to, takes no step at rest. The commands are served all the same.
    #[must_use]
    pub fn paused(mut self) -> Self {
        self.paused = true;
        self
    }

    /// Offers `value` under the name `name` to the modules that take it
    /// (`ModuleDeclarations::takes_from_host`): a console gives its makers of input producers so
    /// (`input.producer_makers`). The host of the modules holds it as long as the engine; a
    /// module takes it at each of its preparations, and a value never offered is absent to it
    /// (`module.offer_absent`), never a failure. None by default.
    #[must_use]
    pub fn host_offer(mut self, name: &'static str, value: Box<dyn core::any::Any + Send>) -> Self {
        self.conductor.host_offers.push((name, value));
        self
    }

    /// Lays `node` in the graph of service of every track, the main one and those born later: a
    /// module that works on the world of a track outside its steps gives it so — the scene, whose
    /// node projects the documents (`t3dd_scene::project::SceneNode`). Each cycle a track is home
    /// costs one question to the node (`ServiceNode::pending`), each lot of service one call.
    /// None by default.
    #[must_use]
    pub fn service_node(mut self, node: Arc<dyn ServiceNode>) -> Self {
        self.conductor.service_nodes.push(node);
        self
    }

    /// Starts the host: the steps 1 to 8 of the start (§3.7).
    ///
    /// # Errors
    ///
    /// A refusal of the common start (its code, its message and its hint), a module whose
    /// declaration or preparation failed, the conductor or its main track refused.
    pub fn start(mut self) -> Result<Engine, EngineError> {
        let mut parts = start_parts(&self.launch, &self.conductor, host_storage)?;
        parts.paused = self.paused;
        parts.service_nodes = core::mem::take(&mut self.conductor.service_nodes);
        // The values the program offers, given the host of the modules before any preparation.
        if let Some(host) = parts.modules.as_mut() {
            for (name, value) in self.conductor.host_offers.drain(..) {
                host.host_offer(name, value);
            }
        }
        let served = parts
            .commands
            .program_track()
            .map(|track| Box::new(served_beside(track, self.launch.sets, &mut parts)));
        let side = match parts.main_thread.take() {
            None => EngineSide::Here(Box::new(start::with_conductor(parts)?)),
            Some(wait) => EngineSide::Away(Box::new(main_thread::start_away(parts, wait)?)),
        };
        Ok(Engine { side, served })
    }

    /// The whole life of a program that runs the engine: starts it, runs its conductor until a
    /// stop is asked, then stops it in order; the code the process ends with. A refusal of the
    /// start, or a run that failed, is said on the standard error (`error_text`) and ends the
    /// process on a failure, the engine stopped first when it had started. Written once for every
    /// program of the engine.
    pub fn run_to_exit(self) -> ExitCode {
        let mut engine = match self.start() {
            Ok(engine) => engine,
            Err(refused) => {
                t3dd_base::say_error!("{}", crate::error_text(&refused));
                return ExitCode::FAILURE;
            }
        };
        if let Err(failed) = engine.run() {
            t3dd_base::say_error!("{}", crate::error_text(&failed));
            let _report = engine.stop();
            return ExitCode::FAILURE;
        }
        engine.stop().exit_code()
    }
}

/// Why a run of the conductor ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitCause {
    /// A stop was asked: `engine.stop`, or the program.
    Asked,
    /// A panic stopped the engine in order (`engine.stopped_on_panic`).
    StoppedOnPanic,
    /// The loop of the system's events, given the main thread, left on a fault, and the engine
    /// stopped: the run gives the fault.
    LoopFailed,
}

/// What a run or the stop of an engine says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitReport {
    /// Why the run ended.
    pub cause: ExitCause,
    /// What the stop did: given by [`Engine::stop`] only.
    pub stop: Option<StopReport>,
    /// The last counts of the conductor: given by [`Engine::stop`] only.
    pub conductor: Option<ConductorStatus>,
}

impl ExitCause {
    /// The code the process ends with: success for a stop asked, failure for a stop on a panic or
    /// a loop of the main thread that left on a fault.
    pub(crate) fn exit_code(self) -> ExitCode {
        match self {
            Self::Asked => ExitCode::SUCCESS,
            Self::StoppedOnPanic | Self::LoopFailed => ExitCode::FAILURE,
        }
    }
}

impl ExitReport {
    /// The code the process ends with: success for a stop asked, failure for a stop on a panic or
    /// a loop of the main thread that left on a fault.
    pub fn exit_code(&self) -> ExitCode {
        self.cause.exit_code()
    }

    /// What a run that ended on `cause` says: nothing of a stop.
    pub(crate) fn of_run(cause: ExitCause) -> Self {
        Self {
            cause,
            stop: None,
            conductor: None,
        }
    }
}

/// What runs while the engine is not stopped.
struct Running {
    conductor: FrameConductor,
    services: FacadeServices,
    scheduler: Arc<Scheduler>,
    commands: Arc<Registry>,
}

/// A host that runs a conductor, started: its conductor on the calling thread, or on a thread of
/// its own when a loop of the system takes the main thread.
pub struct Engine {
    side: EngineSide,
    /// What the program beside the conductor serves with, until it takes it or the conductor runs.
    served: Option<Box<ServedBy>>,
}

/// An engine whose conductor runs on a thread of its own, sent by the thread that started it to the
/// main thread of the program ([`Engine::given_to_main`]), which gives itself to the loop a module
/// asks: an editor starts its engine beside what it opens. Dropped, it stops the host in order.
pub struct MainThreadEngine(Box<main_thread::AwayEngine>);

impl MainThreadEngine {
    /// Runs the conductor and, on the calling thread, the loop a module gave: as [`Engine::run`].
    ///
    /// # Errors
    ///
    /// Those of [`Engine::run`].
    pub fn run(&mut self) -> Result<ExitReport, EngineError> {
        self.0.run()
    }

    /// Runs the conductor and returns at once: in place of [`Self::run`], for a program whose own
    /// loop of the system outlives the engine — an editor, whose windows stay open while one
    /// engine takes the place of another. That program looks at the engine at each of its turns:
    /// it serves the loop a module gave ([`Self::take_loop`]), says when that loop left
    /// ([`Self::loop_left`]), and takes the outcome once the engine is over ([`Self::over`],
    /// [`Self::finish_run`]). `wake` wakes its loop, from any thread, when one of these changed.
    pub fn begin(&mut self, wake: TurnsWake) {
        self.0.begin(wake);
    }

    /// The loop a module gave the main thread, when one waits. Waits for nothing.
    pub fn take_loop(&mut self) -> Option<Box<dyn t3dd_module::MainThreadLoop>> {
        self.0.take_loop()
    }

    /// Says that the loop taken left, on `ran`: the engine is asked to stop, as when
    /// [`Self::run`] sees its loop leave. Waits for nothing.
    pub fn loop_left(&self, ran: Result<(), EngineError>) {
        self.0.loop_left(ran);
    }

    /// Whether the engine is over: the host stopped in order, the thread of the conductor ended.
    /// Waits for nothing.
    pub fn over(&self) -> bool {
        self.0.over()
    }

    /// The outcome of an engine begun ([`Self::begin`]), the file of its journal closed; asks the
    /// stop of an engine that is not over, and waits for its end.
    ///
    /// # Errors
    ///
    /// Those of [`Engine::run`].
    pub fn finish_run(self) -> Result<ExitReport, EngineError> {
        (*self.0).finish_run()
    }

    /// Stops the host in order, unless its run did: as [`Engine::stop`].
    pub fn stop(self) -> ExitReport {
        (*self.0).stop()
    }
}

/// What a loop served turn by turn stops the engine with.
impl t3dd_module::EngineEnd for MainThreadEngine {
    fn ask_stop(&self) {
        main_thread::MainEnd(&self.0).ask_stop();
    }

    fn stop_and_wait(&self) {
        main_thread::MainEnd(&self.0).stop_and_wait();
    }
}

/// Where the conductor of an engine runs.
enum EngineSide {
    /// On the thread that started the engine.
    Here(Box<LocalEngine>),
    /// On a thread of its own; the calling thread goes to the loop of the system.
    Away(Box<main_thread::AwayEngine>),
}

impl Engine {
    /// What the program that holds a track beside the main one serves with
    /// (`MainTrackHolder::Beside`), given once, before the run: the registry, the opener of its
    /// track, the values and the changes of its sets and of those of its modules, and dedicated
    /// threads, which the stop asks to end. Its follower of a set is called where the conductor
    /// passes the settings, off the steps: it posts and wakes, never more. The thread that holds
    /// the track plays its boundary at its own turn while the conductor runs. The stop of the host
    /// closes the track: the calls of its queue are answered `command.unavailable`, those its guard
    /// holds when its holder lets it go; no lot, no image and no stop waits for that thread.
    /// Until the run begins, nothing plays the main track nor the global commands: a call of one of
    /// them (`setting.list`) gets no answer, and is not waited for.
    /// `None`: the program asked for no track of its own, it was given already, or the conductor
    /// ran.
    pub fn served(&mut self) -> Option<ServedBy> {
        self.served.take().map(|served| *served)
    }

    /// The engine for the main thread, when its conductor runs on a thread of its own: started on
    /// any thread, it is run on the one the system wants its loop on. What the program serves with
    /// ([`Self::served`]) is taken before.
    ///
    /// # Errors
    ///
    /// The engine itself, whose conductor runs on the thread that started it: no loop of the system
    /// takes the main thread.
    pub fn given_to_main(self) -> Result<MainThreadEngine, Box<Self>> {
        match self.side {
            EngineSide::Away(engine) => Ok(MainThreadEngine(engine)),
            EngineSide::Here(_) => Err(Box::new(self)),
        }
    }

    /// Runs the conductor until a stop is asked; gives the cause. When the conductor runs on a
    /// thread of its own, the calling thread runs the loop a module gave it meanwhile, and the stop
    /// of the host is done before the run returns, the loop still running while the modules stop.
    ///
    /// # Errors
    ///
    /// A cycle of the conductor failed (`frame.lockstep_needs_output`); the thread of the conductor
    /// ended on a panic (`engine.conductor_panicked`); the loop of the main thread left on a fault
    /// while the run of the conductor ended well: that fault, with its own code, and the stop then
    /// gives the cause `ExitCause::LoopFailed`.
    pub fn run(&mut self) -> Result<ExitReport, EngineError> {
        // Left there, it would hold the registry of commands past the stop.
        drop(self.served.take());
        match &mut self.side {
            EngineSide::Here(engine) => engine.run(),
            EngineSide::Away(engine) => engine.run(),
        }
    }

    /// Stops the host in order; gives the cause of the last run, or `Asked` without a run, the
    /// report of the stop and the last counts of the conductor.
    pub fn stop(self) -> ExitReport {
        drop(self.served);
        match self.side {
            EngineSide::Here(engine) => (*engine).stop(),
            EngineSide::Away(engine) => (*engine).stop(),
        }
    }
}

/// What the program that holds `track` beside the conductor of `parts` serves with, the sets
/// `passed` its own; the pass of the settings of the conductor told which sets it may follow.
fn served_beside(
    track: TrackId,
    passed: &[&'static SettingSetDecl],
    parts: &mut StartParts,
) -> ServedBy {
    let SetsOfProgram {
        sets,
        resolved,
        modules_on,
    } = SetsOfProgram::read(passed, &parts.declared, parts.service.registry());
    parts.followed = Some(Arc::clone(&sets));
    ServedBy {
        commands: Arc::clone(&parts.commands),
        program_track: Some(track),
        opener_closed: AtomicBool::new(false),
        track_opened: Arc::new(AtomicBool::new(false)),
        loop_waker: None,
        agent: parts.agent,
        scheduler: Arc::downgrade(&parts.scheduler),
        grants: parts.grants,
        sets,
        resolved,
        modules_on,
        state: Arc::clone(&parts.state),
        threads: Arc::clone(&parts.threads),
    }
}

/// A host whose conductor runs on the thread that holds it.
pub(crate) struct LocalEngine {
    running: Option<Running>,
    main: TrackId,
    /// The dedicated threads of a program beside the conductor: none in a game.
    threads: Arc<Mutex<Vec<DedicatedThread>>>,
    /// The file of the journal, if it writes one, and the thread that writes it.
    journal_file: Arc<journal_file::JournalFile>,
    /// The limit of the waits of the stop, in nanoseconds, as the settings said it last.
    stop_limit: Arc<AtomicU64>,
    /// When another thread closes the file of the journal (the main thread, once its loop left):
    /// the stop leaves it open and writes here whether the journal writes one.
    journal_closed_by: Option<Arc<AtomicBool>>,
    /// The cause of the last run, as the request of the stop carried it.
    cause: ExitCause,
    /// Whether the last run ended on a panic it told: false from the start of each run, and
    /// after a run that failed, which takes no request.
    run_said_a_panic: bool,
    /// The watch of the stop signals of the system: let go once the stop is done, after
    /// everything above, so that a signal during a stop may end a stop that hangs anywhere.
    signals: Option<crate::signals::SignalWatch>,
    /// The hold of the waker of the journal, taken at the first step of the start; the last
    /// field, let go once the stop is done.
    _journal_wake: IdleWakerHold,
}

impl LocalEngine {
    /// Leaves the file of the journal open at the stop: the stop writes in `closer` whether the
    /// journal writes one, for the thread that closes it.
    pub(crate) fn leave_journal_open(&mut self, closer: Arc<AtomicBool>) {
        self.journal_closed_by = Some(closer);
    }

    /// The request to stop its conductor, while it runs.
    pub(crate) fn stop_handle(&self) -> Option<t3dd_frame::conductor::ConductorStop> {
        self.running
            .as_ref()
            .map(|running| running.conductor.stop_handle())
    }

    /// Runs the conductor on the calling thread until a stop is asked; gives the cause.
    ///
    /// # Errors
    ///
    /// A cycle of the conductor failed (`frame.lockstep_needs_output`).
    pub(crate) fn run(&mut self) -> Result<ExitReport, EngineError> {
        self.run_said_a_panic = false;
        if let Some(running) = self.running.as_mut() {
            // The sorter sorts on this thread from now on: an emitter of the cycles of the
            // conductor wakes nothing, one of another thread wakes the conductor.
            running.commands.sort_on_this_thread();
            // What was emitted between two runs, or since the start, is numbered now: it never
            // waits for a cycle that may not come.
            running.services.sort_events();
            let ran = running
                .conductor
                .run(&running.scheduler, &mut running.services);
            // What the last cycle emitted, its pass at rest perhaps not due yet, is numbered as
            // the run ends, however it ended.
            running.services.sort_events();
            ran?;
            // The cause the request of the stop carries: a panic once one asked it; and whether
            // the run told a panic, by its own bit, whatever the cause. The request is spent: the
            // next run ends on its own.
            if let Some(ask) = t3dd_command::published::<StopAsk>(&running.commands) {
                (self.cause, self.run_said_a_panic) = ask.end_of_run();
            }
        }
        Ok(ExitReport::of_run(self.cause))
    }

    /// Stops the host in order; gives the cause of the last run, or `Asked` without a run, the
    /// report of the stop and the last counts of the conductor.
    pub(crate) fn stop(mut self) -> ExitReport {
        let (stop, conductor) = self.stop_in_order();
        ExitReport {
            cause: self.cause,
            stop: Some(stop),
            conductor,
        }
    }

    /// The stop, once, its waits within one due taken as it begins: no application of `task.*` is
    /// posted any more and the one in flight is awaited; the files of the player written and the
    /// jobs of the commands ended (`serve_the_stop`); the modules stopped, in the reverse order of
    /// the sort, in the main world at home; the conductor closed, every lot taken back; the host
    /// of the modules let go; then the end common to every host.
    fn stop_in_order(&mut self) -> (StopReport, Option<ConductorStatus>) {
        let mut report = StopReport::default();
        // From now on a stop signal asks nothing more: it is a signal during a stop, which may
        // still end the process.
        let limit = t3dd_base::NanoDuration(self.stop_limit.load(Ordering::Relaxed));
        if let Some(signals) = &self.signals {
            signals.stop_asking(limit);
        }
        let Some(Running {
            mut conductor,
            mut services,
            scheduler,
            commands,
        }) = self.running.take()
        else {
            return (report, None);
        };
        // The track of the program closed, whether a job goes on or not: the calls of its queue are
        // answered, no boundary of a thread this stop does not wait for would. Before its threads
        // are asked to end: none starts any more once it is closed.
        if let Some(track) = commands.program_track() {
            let _closed = commands.close_track(track);
        }
        let mut threads = ask_threads_to_end(&self.threads);
        // One due for the waits of the stop, all together, from here.
        let clock = commands.clock();
        let deadline = clock.now().saturating_add(limit);
        // The last run told its panic already: one read by this stop is not told again. Read
        // from the last run alone: the cause a run that failed leaves is an older run's.
        if self.run_said_a_panic
            && let Some(ask) = t3dd_command::published::<StopAsk>(&commands)
        {
            ask.panic_said_by_the_run();
        }
        // Without a worker of the service, the tasks the facade posted — the pump of the
        // scheduler, an application of `task.*` — are played on this thread first: the stop that
        // follows awaits them, and no other thread would play them. Refused, or ended by a stop
        // of the conductor asked meanwhile, tasks are left that nothing plays: the stop does not
        // await them.
        let played = match conductor.play_service_left(&scheduler) {
            Ok(true) => true,
            Ok(false) => {
                t3dd_journal::journal!(
                    warn,
                    "engine",
                    "the stop of the conductor ended the play of the tasks of the service left before the stop"
                );
                false
            }
            Err(refused) => {
                t3dd_journal::journal!(
                    warn,
                    "engine",
                    "the tasks of the service left were not played before the stop: {}",
                    refused.to_string()
                );
                false
            }
        };
        services.stop_applying(
            played,
            &mut helping(&mut conductor, &scheduler, "the stop waits for the service"),
        );
        // Whether the journal writes a file, read once no application of settings changes it any
        // more: closed at the end of this stop, or, when another thread closes it, said to that
        // thread now, so that a panic later in this stop leaves it to that thread all the same.
        let holds_file = self.journal_file.held();
        if let Some(closer) = &self.journal_closed_by {
            closer.store(holds_file, Ordering::Relaxed);
        }
        // A run that failed left its lots out, or the main world exchanging its types, the host of
        // the modules lent with it: they are taken back first (the stop asked, the loop runs no
        // cycle and only drains), so that the modules stop in order in the main world at home.
        if services.host_mut().is_none() {
            conductor.stop_handle().request();
            if let Err(refused) = conductor.run(&scheduler, &mut services) {
                t3dd_journal::journal!(
                    warn,
                    "engine",
                    "the lots of the conductor were not taken back before the stop of the modules: {}",
                    refused.to_string()
                );
            }
        }
        let mut lots = ConductorAtTheStop {
            conductor: &mut conductor,
            scheduler: &scheduler,
            commands: &commands,
        };
        serve_the_stop(&mut lots, &commands, deadline, &mut report);
        if let (Some(host), Some(lot)) = (services.host_mut(), conductor.track_lot(self.main)) {
            let mut ctx = ServiceContext {
                track: self.main,
                world: &mut lot.world,
                output: None,
            };
            let _left = host.stop_all(&mut ctx, ChangeCause::HostStop);
        }
        let status = match conductor.close(&scheduler, &mut services) {
            Ok(closed) => Some(closed),
            Err(refused) => {
                t3dd_journal::journal!(
                    warn,
                    "engine",
                    "the conductor did not give back all it held at its close: {}",
                    refused.to_string()
                );
                None
            }
        };
        // The watch of the panics of the workers, handed over by the source of service for the
        // last look of the common end.
        let panics = services.take_panic_watch();
        // The sorter of the events, handed over in the same way: the common end sorts what its
        // last look told.
        let mut sorter = services.take_sorter();
        // On the thread of the facade, before the common end: what holds graphs, the scheduler
        // or the registry let go — the conductor by its close, then the source of service (the
        // host of the modules, the compiler of the recipes, the timers).
        drop(services);
        let close_here = holds_file && self.journal_closed_by.is_none();
        // A stop on a panic asked during this stop, after the end of the last run — a panic of a
        // worker read by the last look of the common end, once the scheduler stopped —: told by
        // `engine.stopped_on_panic` already, the exit fails for it too.
        // What the files of the player and the jobs left of the due.
        let left = move || deadline.saturating_since(clock.now());
        self.journal_file.end(left());
        if finish(
            scheduler,
            commands,
            &panics,
            sorter.as_mut(),
            left,
            close_here,
            &mut report,
        ) {
            self.cause = ExitCause::StoppedOnPanic;
        }
        // One that found the track open just before it closed is asked too.
        threads.append(&mut ask_threads_to_end(&self.threads));
        report.threads_left = threads_running(&threads);
        (report, status)
    }
}

/// The conductor at the stop, its loop ended: it plays no step any more, and its main track, at
/// home, still serves its calls, the global commands and the ends of the jobs
/// (`FrameConductor::end_global_work`), the modules still there.
struct ConductorAtTheStop<'a> {
    conductor: &'a mut FrameConductor,
    scheduler: &'a Scheduler,
    commands: &'a Registry,
}

impl ConductorAtTheStop<'_> {
    /// Serves until `ended`, or until `until`; a refusal of the scheduler is said, what it leaves
    /// is told by the common end.
    fn serve(
        &mut self,
        until: Nanos,
        starts_saves: bool,
        ended: &mut dyn FnMut(Option<&SettingsService>) -> bool,
    ) {
        let served = self.conductor.end_global_work(
            self.scheduler,
            self.commands,
            until,
            starts_saves,
            ended,
        );
        if let Err(refused) = served {
            t3dd_journal::journal!(
                warn,
                "engine",
                "the stop did not wait for the files of the player nor for the jobs of the commands: {}",
                refused.to_string()
            );
        }
    }
}

impl LotsAtTheStop for ConductorAtTheStop<'_> {
    fn lift_the_energy_pause(&self) {
        self.scheduler.lift_energy_pause_for_the_stop();
    }

    fn user_saves(&mut self) -> &[UserSave] {
        self.conductor
            .main_service_load()
            .and_then(|load| load.settings.as_deref())
            .map_or(&[], SettingsService::user_saves)
    }

    fn write_saves(&mut self, deadline: Nanos) {
        self.serve(deadline, true, &mut |service| {
            service.is_none_or(|service| every_save_tried(service.user_saves()))
        });
    }

    fn end_the_jobs(&mut self, deadline: Nanos) {
        let commands = self.commands;
        commands.close_every_other_track();
        self.serve(deadline, false, &mut |_service| {
            commands.cancel_jobs_for_the_stop() == 0
        });
        let load = self.conductor.main_service_load();
        if let Some(service) = load.and_then(|load| load.settings.as_deref_mut()) {
            service.try_user_saves_again();
        }
    }
}

impl Drop for LocalEngine {
    fn drop(&mut self) {
        let _ = self.stop_in_order();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_base::test_support::{TestFolder, until_within};
    use t3dd_base::{HostKind, HostProfile};
    use t3dd_command::test_support::interface_person;

    use super::ExitCause;
    use crate::boot::files::host_storage;
    use crate::boot::{BootStep, ConductorLaunch, HostLaunch, ProgramCommands, start_parts};
    use crate::service_only::test_host::ONE_AT_A_TIME;
    use crate::test_support::launch_arguments;

    /// A refusal of the help as the frame loop gives it, the scheduler's code `refusal` in its
    /// detail `code`.
    fn refusal(refusal: t3dd_base::ErrorCode) -> t3dd_frame::track::FrameError {
        t3dd_base::EngineError::new(
            refusal,
            t3dd_base::message!("the scheduler refused a thread of the frame loop: {code}", code = refusal;
                                hint = "read the threads of the scheduler"),
        )
    }

    /// A refusal that may pass is tried again at the next call; a refusal for good — the
    /// calling thread runs a task, or is a worker — ends the help, never asked again. Fault
    /// posed: every refusal ends the help — the help refused once while the places of attached
    /// threads were taken never plays again.
    #[test]
    fn the_help_tries_a_passing_refusal_again_and_ends_on_one_for_good() {
        let passing = [Err(refusal(t3dd_tasks::codes::TOO_MANY_THREADS)), Ok(true)];
        let mut answers = passing.into_iter();
        let mut help = super::helping_by(|| answers.next().unwrap_or(Ok(false)), "the test waits");
        assert!(!help(), "a refusal plays nothing");
        assert!(help(), "the help refused for a while plays again");
        for code in [
            t3dd_tasks::codes::WAIT_INSIDE_TASK,
            t3dd_tasks::codes::WAIT_ON_WORKER,
        ] {
            let mut asked = 0_u32;
            let mut help = super::helping_by(
                || {
                    asked += 1;
                    if asked == 1 {
                        Err(refusal(code))
                    } else {
                        Ok(true)
                    }
                },
                "the test waits",
            );
            assert!(!help(), "a refusal plays nothing");
            assert!(!help(), "the help refused for good ({code}) plays again");
            drop(help);
            assert_eq!(
                asked, 1,
                "the help refused for good ({code}) is asked again"
            );
        }
    }

    /// The rank of `step` among `steps`.
    fn rank(steps: &[BootStep], step: BootStep) -> usize {
        steps
            .iter()
            .position(|held| *held == step)
            .unwrap_or_else(|| panic!("{step:?} is marked: {steps:?}"))
    }

    /// The launch of a host with a conductor in a folder of its own, `project` the text of the
    /// file of its project, if any.
    pub(super) fn launch_in(folder: &std::path::Path, project: Option<&str>) -> HostLaunch {
        let project_dir = folder.join("project");
        let arguments = launch_arguments(folder, &project_dir, &[]);
        if let Some(text) = project {
            let settings = project_dir.join("settings");
            std::fs::create_dir_all(&settings)
                .unwrap_or_else(|error| panic!("{} is made: {error}", settings.display()));
            std::fs::write(settings.join("project.toml"), text)
                .unwrap_or_else(|error| panic!("the file of the project is written: {error}"));
        }
        HostLaunch {
            kind: HostKind::Game,
            profile: HostProfile::Headless,
            arguments,
            sets: &[],
            program: ProgramCommands::NONE,
        }
    }

    /// The parts of the start of a host of `launch` with the conductor `conductor`.
    pub(super) fn started_parts(
        launch: &HostLaunch,
        conductor: &ConductorLaunch,
    ) -> crate::boot::StartParts {
        start_parts(launch, conductor, host_storage)
            .unwrap_or_else(|error| panic!("the host starts: {}", crate::error_text(&error)))
    }

    /// An engine of `launch`, without a module, started on the calling thread.
    pub(super) fn engine_of(launch: &HostLaunch) -> super::LocalEngine {
        let parts = started_parts(launch, &super::conductor_without_modules());
        super::start::with_conductor(parts)
            .unwrap_or_else(|error| panic!("the engine starts: {}", crate::error_text(&error)))
    }

    /// A start of a host with a conductor refused once the pump of its scheduler is in place
    /// (the record of the global commands missing at `session.calls_capacity = 0`) lets go of
    /// its scheduler and of its registry of commands: the cell of the pump keeps no hold of them,
    /// the conductor gives back its slots of graphs, whose bodies hold the registry, and the
    /// scheduler stops; a second start in the same process finds no former scheduler.
    #[test]
    fn a_refused_start_with_a_conductor_lets_its_scheduler_go() {
        let _alone = ONE_AT_A_TIME.locked();
        // Removed whatever ends the test.
        let folder = TestFolder::new("t3dd-refused-start");
        let conductor = super::conductor_without_modules();
        let refused = launch_in(
            &folder.path().join("refused"),
            Some("format = \"t3dd.settings.v1\"\n[values]\n\"session.calls_capacity\" = 0\n"),
        );
        let parts = started_parts(&refused, &conductor);
        let scheduler = std::sync::Arc::downgrade(&parts.scheduler);
        let commands = std::sync::Arc::downgrade(&parts.commands);
        let Err(error) = super::start::with_conductor(parts) else {
            panic!("a start without a record of the global commands is refused");
        };
        assert!(
            crate::error_text(&error).contains("global commands"),
            "refused for the record: {}",
            crate::error_text(&error)
        );
        assert!(
            scheduler.upgrade().is_none(),
            "the scheduler of the refused start is let go"
        );
        assert_eq!(
            commands.strong_count(),
            0,
            "the registry of the refused start is let go"
        );
        let second = launch_in(&folder.path().join("second"), None);
        let parts = started_parts(&second, &conductor);
        let engine = super::start::with_conductor(parts)
            .unwrap_or_else(|error| panic!("the second start: {}", crate::error_text(&error)));
        let report = engine.stop();
        assert!(
            report.stop.is_some_and(|stop| stop.registry_ended_here),
            "the second host ends its registry on its thread"
        );
    }

    /// Each run of an engine ends on its own stop: a run stopped on a panic, then a run stopped
    /// by `engine.stop`, gives a stop asked for the second, which the request counts as the first
    /// of its run.
    #[test]
    fn a_run_after_a_stop_on_a_panic_ends_on_its_own_stop() {
        use crate::engine_commands::StopAsk;
        let _alone = ONE_AT_A_TIME.locked();
        // Removed whatever ends the test.
        let folder = TestFolder::new("t3dd-second-run");
        let mut engine = engine_of(&launch_in(folder.path(), None));
        let commands = commands_of(&engine);
        let Some(ask) = t3dd_command::published::<StopAsk>(&commands) else {
            panic!("the request of the stop is published");
        };
        let mut runs = Vec::new();
        for cause in [ExitCause::StoppedOnPanic, ExitCause::Asked] {
            let first = ask.ask(cause);
            let report = engine
                .run()
                .unwrap_or_else(|error| panic!("the run: {}", crate::error_text(&error)));
            runs.push((first, report.cause));
        }
        let _report = engine.stop();
        assert_eq!(
            runs,
            [(true, ExitCause::StoppedOnPanic), (true, ExitCause::Asked)],
            "each run ends on its own stop"
        );
    }

    /// The stop of a host with a conductor tells the end of each job once, no step played any
    /// more: the end deposited after the last lot, finished; the job that waits, cancelled.
    /// Faults posed: no pass at the stop and no last telling → neither end is told; the last
    /// telling alone → the job that had finished is told cancelled.
    #[test]
    fn the_stop_tells_the_end_of_each_job_once() {
        use crate::service_only::test_host::{TRIAL_PROGRAM, end_told, trial_job};
        use t3dd_command::JobState;
        let _alone = ONE_AT_A_TIME.locked();
        let folder = TestFolder::new("t3dd-jobs-at-the-stop");
        let mut launch = launch_in(folder.path(), None);
        launch.program = TRIAL_PROGRAM;
        let engine = engine_of(&launch);
        let commands = commands_of(&engine);
        let mut heard =
            t3dd_command::test_support::Heard::sorted_by_the_host(&commands, &["job.finished"])
                .unwrap_or_else(|said| panic!("{said}"));
        let waiting = trial_job(&commands, "session.trial.wait", JobState::Running);
        let ended = trial_job(&commands, "session.trial.run", JobState::Finishing);
        let _report = engine.stop();
        assert_eq!(
            end_told(&mut heard, &commands, ended),
            (1, Some(JobState::Finished))
        );
        assert_eq!(
            end_told(&mut heard, &commands, waiting),
            (1, Some(JobState::Cancelled))
        );
    }

    /// An engine of the program of the trials with the arguments `more`.
    fn trial_engine(folder: &TestFolder, more: &[&str]) -> super::LocalEngine {
        let mut launch = launch_in(folder.path(), None);
        launch.program = crate::service_only::test_host::TRIAL_PROGRAM;
        launch
            .arguments
            .extend(more.iter().map(|argument| String::from(*argument)));
        engine_of(&launch)
    }

    /// The file of the user of `engine` changed now, its write waiting for its delay.
    fn change_the_user_file(engine: &mut super::LocalEngine) {
        engine
            .running
            .as_mut()
            .and_then(|running| running.conductor.main_service_load())
            .and_then(|load| load.settings.as_deref_mut())
            .unwrap_or_else(|| panic!("the settings service is at home"))
            .mark_user_changed(None);
    }

    /// The files of the player `engine` wrote and left at its stop.
    fn files_at_the_stop(engine: super::LocalEngine) -> (usize, usize) {
        let report = engine
            .stop()
            .stop
            .unwrap_or_else(|| panic!("the stop gives its report"));
        (report.user_files_written, report.user_files_failed)
    }

    /// The stop of a host with a conductor writes the file of the player that waits for its delay,
    /// with workers of the service or without, a job of a command going on beside it. Fault posed:
    /// no write started at the stop → the file is not written.
    #[test]
    fn the_stop_writes_the_file_of_the_player_that_waits() {
        use crate::service_only::test_host::trial_job;
        let _alone = ONE_AT_A_TIME.locked();
        for workers in [
            "--set=task.service_workers=1",
            "--set=task.service_workers=0",
        ] {
            let folder = TestFolder::new("t3dd-files-at-the-stop");
            let mut engine = trial_engine(
                &folder,
                &["--set=setting.user_save_delay_ms=60000", workers],
            );
            let commands = commands_of(&engine);
            let _waiting = trial_job(
                &commands,
                "session.trial.wait",
                t3dd_command::JobState::Running,
            );
            drop(commands);
            change_the_user_file(&mut engine);
            assert_eq!(files_at_the_stop(engine), (1, 0), "{workers}");
        }
    }

    /// A machine that saves its energy pauses the background jobs, the write of a file of the
    /// player among them: the stop of a host with a conductor writes the file all the same. Fault
    /// posed: the pause not lifted → the stop waits its whole due and the file is left.
    #[test]
    fn the_stop_writes_the_file_of_the_player_while_the_machine_saves_energy() {
        let _alone = ONE_AT_A_TIME.locked();
        let folder = TestFolder::new("t3dd-files-saving-energy");
        let mut engine = trial_engine(&folder, &["--set=setting.user_save_delay_ms=60000"]);
        let Some(running) = engine.running.as_ref() else {
            panic!("the engine runs");
        };
        let saving =
            t3dd_topology::test_support::energy_state(true, t3dd_topology::ThermalLevel::Cool);
        running.scheduler.set_energy_state(&saving);
        change_the_user_file(&mut engine);
        assert_eq!(files_at_the_stop(engine), (1, 0));
    }

    /// A value of the player still to be applied when a host with a conductor stops, no file
    /// waiting then, is served with the jobs and its file written after them. Fault posed: the
    /// files written before the jobs alone → the value answered done is lost.
    #[test]
    fn a_value_of_the_player_applied_with_the_jobs_is_written() {
        use crate::service_only::test_host::trial_job;
        let _alone = ONE_AT_A_TIME.locked();
        let folder = TestFolder::new("t3dd-value-at-the-stop");
        let engine = trial_engine(&folder, &["--set=setting.user_save_delay_ms=60000"]);
        let commands = commands_of(&engine);
        let _waiting = trial_job(
            &commands,
            "session.trial.wait",
            t3dd_command::JobState::Running,
        );
        let set = called(
            &commands,
            t3dd_settings::commands::commands::UserSetCommand::NAME,
            r#"{"name":"setting.list_page_size","value":"42"}"#,
        );
        assert!(
            matches!(set, t3dd_command::CallTicket::Queued(_)),
            "the value waits for a lot"
        );
        drop(commands);
        assert_eq!(files_at_the_stop(engine), (1, 0));
    }

    /// With no time at all for the waits of the stop, the file of the player whose write had not
    /// ended is counted, and named in the journal. Fault posed: nothing said of the files left.
    #[test]
    fn the_stop_names_the_file_of_the_player_it_leaves() {
        use t3dd_journal::test_support::{messages_after, settle};
        let _alone = ONE_AT_A_TIME.locked();
        let folder = TestFolder::new("t3dd-file-left");
        let mut engine = trial_engine(
            &folder,
            &[
                "--set=setting.user_save_delay_ms=60000",
                "--set=engine.stop.user_files_budget_ms=0",
            ],
        );
        change_the_user_file(&mut engine);
        settle();
        let before = messages_after(0, None).1.last;
        assert_eq!(files_at_the_stop(engine), (0, 1));
        settle();
        let told = messages_after(before, Some(crate::CHANNEL)).0;
        assert_eq!(
            told.iter()
                .filter(|told| told.contains("the file of the player of the user was not written"))
                .count(),
            1,
            "{told:?}"
        );
    }

    /// The due of the stop is taken as it begins: a task of the service played first, longer than
    /// the whole due, leaves nothing to the waits after it. Fault posed: the due taken once the
    /// tasks are played → the waits have it whole.
    #[test]
    fn the_due_of_the_stop_counts_from_its_start() {
        /// Fixed (test): a due no slower than the task, which is what the test compares.
        const TASK: std::time::Duration = std::time::Duration::from_millis(40);
        let _alone = ONE_AT_A_TIME.locked();
        let folder = TestFolder::new("t3dd-due-of-the-stop");
        let engine = trial_engine(
            &folder,
            &[
                "--set=engine.stop.user_files_budget_ms=40",
                "--set=task.service_workers=0",
            ],
        );
        let Some(running) = engine.running.as_ref() else {
            panic!("the engine runs");
        };
        let posted = running.scheduler.spawn_boxed(
            t3dd_tasks::Band::Service,
            t3dd_tasks::TaskTraits::default(),
            Box::new(|_context| std::thread::sleep(TASK)),
        );
        assert!(posted.is_ok(), "the task of the service is posted");
        let _report = engine.stop();
        assert_eq!(
            crate::stop::LAST_STACKS_LIMIT.get(),
            Some(t3dd_base::NanoDuration(0)),
            "the due is taken after the tasks of the service"
        );
    }

    /// A host with a conductor: an image holds the stack of a panic at a pass of the pump, and
    /// nothing asks the pump again; the stop writes the stack. Fault posed: no last writing at
    /// the stop → no stack told.
    #[test]
    fn the_stop_writes_a_stack_an_image_held() {
        use crate::engine_commands::{a_worker_panics, wait_until};
        use crate::tasks::upkeep::{post_pump, pump_posted};
        use t3dd_journal::test_support::{messages_after, settle};
        let _alone = ONE_AT_A_TIME.locked();
        let folder = TestFolder::new("t3dd-last-stacks");
        let mut launch = launch_in(folder.path(), None);
        launch
            .arguments
            .push(String::from("--set=task.panic.on_system=stop"));
        let engine = engine_of(&launch);
        settle();
        let before = messages_after(0, None).1.last;
        let stacks = || {
            settle();
            messages_after(before, Some(t3dd_tasks::CHANNEL))
                .0
                .iter()
                .filter(|told| told.starts_with("the stack of the panic caught by the worker"))
                .count()
        };
        let Some(running) = engine.running.as_ref() else {
            panic!("the engine runs");
        };
        let scheduler = std::sync::Arc::clone(&running.scheduler);
        scheduler.open_frame_run();
        a_worker_panics(&scheduler, BOUND);
        wait_until(|| !pump_posted(), "the pump is free", BOUND);
        assert!(post_pump(&scheduler), "the pump is posted");
        wait_until(|| !pump_posted(), "the pump passes", BOUND);
        assert_eq!(stacks(), 0, "written while the image runs");
        scheduler.close_frame_run();
        drop(scheduler);
        let _report = engine.stop();
        assert!(stacks() > 0, "the stack is lost");
    }

    /// Fixed (test): the cycles of the conductor played before the stop is asked.
    const CYCLES: u64 = 8;

    /// Fixed (test): the longest a start, its run and its stop may take, far above what they
    /// take on a loaded machine; past it, the run or the stop is held and the test fails.
    const BOUND: std::time::Duration = t3dd_base::test_support::TEST_WAIT_LIMIT;

    /// Fixed (test): the launches played one after the other, each with the families it leaves
    /// without a worker: the service alone, then both (the calling thread alone), then the
    /// service alone without any place of attached thread (`task.attached_participants_max = 0`,
    /// written in the file of the project, its only source), so that the conductor plays on the
    /// place the scheduler keeps for it; the main track kept awake, so that it plays an image at
    /// each cycle.
    const WITHOUT_WORKERS: [(&[&str], Option<&str>); 3] = [
        (
            &[
                "--set=frame.idle.sleep=false",
                "--set=task.service_workers=0",
            ],
            None,
        ),
        (
            &[
                "--set=frame.idle.sleep=false",
                "--set=task.frame_workers=0",
                "--set=task.service_workers=0",
            ],
            None,
        ),
        (
            &[
                "--set=frame.idle.sleep=false",
                "--set=task.service_workers=0",
            ],
            Some(
                "format = \"t3dd.settings.v1\"\n[values]\n\"task.attached_participants_max\" = 0\n",
            ),
        ),
    ];

    /// What `commands` answers to `name` with the arguments `args`, called by a person granted
    /// every class, as JSON; `None` when the call waits for a boundary.
    pub(super) fn answer(
        commands: &t3dd_command::Registry,
        name: &str,
        args: &str,
    ) -> Option<serde_json::Value> {
        t3dd_command::test_support::answer_json(
            commands,
            &mut interface_person(),
            t3dd_command::CallRequest::json(name, args),
        )
    }

    /// The count `field` of the conductor, as `frame.status` answers it.
    fn conductor_count(commands: &t3dd_command::Registry, field: &str) -> Option<u64> {
        answer(commands, "frame.status", "{}")?["result"]["conductor"][field]
            .as_str()?
            .parse()
            .ok()
    }

    /// `name` called with the arguments `args` by a person granted every class: its ticket.
    fn called(
        commands: &t3dd_command::Registry,
        name: &str,
        args: &str,
    ) -> t3dd_command::CallTicket {
        commands.call(
            &mut interface_person(),
            t3dd_command::CallRequest::json(name, args),
        )
    }

    /// The answer of `ticket` as JSON: at once, or taken from the answers sent since.
    pub(super) fn answer_of(
        commands: &t3dd_command::Registry,
        ticket: t3dd_command::CallTicket,
    ) -> Option<serde_json::Value> {
        let envelope = match ticket {
            t3dd_command::CallTicket::Ready(envelope) => envelope,
            t3dd_command::CallTicket::Queued(invocation) => {
                core::iter::from_fn(|| commands.take_outbound())
                    .find(|envelope| envelope.invocation == invocation)?
            }
        };
        Some(t3dd_command::test_support::envelope_json(
            commands, &envelope,
        ))
    }

    /// A host without a worker of the service, or without any worker, or without a worker of
    /// the service nor a place of attached thread, plays its cycles, then stops on `engine.stop`
    /// and stops in order: the tasks of the service its facade posted —
    /// the pump of the scheduler at each return of the main lot — are played by the conductor,
    /// between two images and before the stop, which awaits them
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// §3.5, A34;
    /// `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
    /// §9, `task.service_workers`: "0: the service passes on the caller between two images").
    /// Bounded in time: a stop held fails the test, it never holds it.
    #[test]
    fn a_host_without_workers_plays_and_stops_on_engine_stop() {
        let _alone = ONE_AT_A_TIME.locked();
        for (case, (arguments, project)) in WITHOUT_WORKERS.into_iter().enumerate() {
            // Removed whatever ends the test.
            let folder = TestFolder::new(&format!("t3dd-without-workers-{case}"));
            let (lent, commands) = std::sync::mpsc::channel();
            let (done, ended) = std::sync::mpsc::channel();
            let launched = folder.path().to_path_buf();
            // The engine runs on a thread of its own, its attachments with it, so that a run or
            // a stop held never holds the test.
            let _engine = std::thread::spawn(move || {
                let mut launch = launch_in(&launched, project);
                launch
                    .arguments
                    .extend(arguments.iter().map(|argument| (*argument).to_owned()));
                let mut engine = engine_of(&launch);
                if let Some(running) = engine.running.as_ref() {
                    let _sent = lent.send(std::sync::Arc::clone(&running.commands));
                }
                let run = engine
                    .run()
                    .unwrap_or_else(|error| panic!("the run: {}", crate::error_text(&error)));
                let report = engine.stop();
                let _sent = done.send((run.cause, report.conductor.map(|last| last.tally.cycles)));
            });
            let commands = commands
                .recv_timeout(BOUND)
                .unwrap_or_else(|_| panic!("{arguments:?}: the engine did not start"));
            crate::engine_commands::wait_until(
                || conductor_count(&commands, "cycles").is_some_and(|cycles| cycles >= CYCLES),
                &format!("{arguments:?}: {CYCLES} cycles played"),
                BOUND,
            );
            assert!(
                answer(&commands, "engine.stop", "{}").is_none(),
                "{arguments:?}: engine.stop waits for the boundary"
            );
            drop(commands);
            let (cause, cycles) = ended.recv_timeout(BOUND).unwrap_or_else(|_| {
                panic!("{arguments:?}: the run and its stop did not end within {BOUND:?}")
            });
            assert_eq!(cause, ExitCause::Asked, "{arguments:?}");
            assert!(
                cycles.is_some_and(|cycles| cycles >= CYCLES),
                "{arguments:?}: {cycles:?} cycles"
            );
        }
    }

    /// The one worker of the frame panics under `task.panic.on_system = stop` while a lot of the
    /// conductor is in flight, a worker of service at rest that never helps the frame: the lot comes
    /// back, the run ends on the panic, and the engine stops. Fault posed: no worker takes the place
    /// of the one lost → the lot never comes back, and the run never ends.
    #[test]
    fn a_lot_in_flight_comes_back_after_the_one_worker_of_the_frame_panics() {
        let _alone = ONE_AT_A_TIME.locked();
        // Removed whatever ends the test.
        let folder = TestFolder::new("t3dd-frame-worker-lost");
        let (lent, held) = std::sync::mpsc::channel();
        let (done, ended) = std::sync::mpsc::channel();
        let launched = folder.path().to_path_buf();
        // The engine runs on a thread of its own, so that a run held never holds the test.
        let _engine = std::thread::spawn(move || {
            // A setting of the project alone.
            let project = "format = \"t3dd.settings.v1\"\n[values]\n\"task.service_helps_frame\" = \"never\"\n";
            let mut launch = launch_in(&launched, Some(project));
            launch.arguments.extend(
                [
                    "--set=frame.idle.sleep=false",
                    "--set=task.frame_workers=1",
                    "--set=task.service_workers=1",
                    "--set=task.panic.on_system=stop",
                ]
                .map(String::from),
            );
            let mut engine = engine_of(&launch);
            if let Some(running) = engine.running.as_ref() {
                let _sent = lent.send((
                    std::sync::Arc::clone(&running.commands),
                    std::sync::Arc::clone(&running.scheduler),
                ));
            }
            let run = engine
                .run()
                .unwrap_or_else(|error| panic!("the run: {}", crate::error_text(&error)));
            let _report = engine.stop();
            let _sent = done.send(run.cause);
        });
        let (commands, scheduler) = held
            .recv_timeout(BOUND)
            .unwrap_or_else(|_| panic!("the engine did not start"));
        crate::engine_commands::wait_until(
            || conductor_count(&commands, "cycles").is_some_and(|cycles| cycles >= CYCLES),
            "the conductor plays",
            BOUND,
        );
        // The worker held in a task until a lot is out, which it alone may play, then lost.
        let panics = std::sync::Arc::new(AtomicBool::new(false));
        let holding = std::sync::Arc::new(AtomicBool::new(false));
        let (told, holds) = (
            std::sync::Arc::clone(&panics),
            std::sync::Arc::clone(&holding),
        );
        let posted = scheduler.spawn_boxed(
            t3dd_tasks::Band::Urgent,
            t3dd_tasks::TaskTraits::default(),
            Box::new(move |_context| {
                holds.store(true, Ordering::Release);
                t3dd_base::test_support::held_until(&told);
                panic!("the trial panic of the one worker of the frame");
            }),
        );
        assert!(posted.is_ok(), "the task that panics is posted");
        crate::engine_commands::wait_until(
            || holding.load(Ordering::Acquire),
            "the worker of the frame is held",
            BOUND,
        );
        crate::engine_commands::wait_until(
            || conductor_count(&commands, "in_flight").is_some_and(|lots| lots > 0),
            "a lot of the conductor is in flight",
            BOUND,
        );
        panics.store(true, Ordering::Release);
        drop((commands, scheduler));
        let cause = ended
            .recv_timeout(BOUND)
            .unwrap_or_else(|_| panic!("the run and its stop did not end within {BOUND:?}"));
        assert_eq!(cause, ExitCause::StoppedOnPanic);
    }

    /// Without a worker of service, the conductor plays the drain of the journal between two images:
    /// the file of the journal then has a thread of its own, which a slow disk holds in its place;
    /// a stop ends that thread, the last records written. Without a file, no thread is made. Fault
    /// seen failing: the file left to the drains.
    #[test]
    fn the_file_of_the_journal_has_a_thread_of_its_own_beside_the_conductor() {
        use crate::engine_commands::StopAsk;
        let _alone = ONE_AT_A_TIME.locked();
        let folder = TestFolder::new("t3dd-journal-file");
        let path = folder.path().join("journal.log");
        for file in [None, Some(&path)] {
            let mut launch = launch_in(folder.path(), None);
            launch
                .arguments
                .push(String::from("--set=task.service_workers=0"));
            if let Some(file) = file {
                launch
                    .arguments
                    .push(format!("--set=journal.file={}", file.display()));
            }
            let mut engine = engine_of(&launch);
            let commands = engine
                .running
                .as_ref()
                .map(|running| std::sync::Arc::clone(&running.commands));
            assert!(
                t3dd_base::test_support::until_within(
                    BOUND,
                    core::time::Duration::from_millis(1),
                    &mut || t3dd_journal::file_has_thread() == file.is_some()
                ),
                "a thread for the file {file:?}"
            );
            let Some(commands) = commands else {
                panic!("the engine runs");
            };
            if let Some(ask) = t3dd_command::published::<StopAsk>(&commands) {
                let _first = ask.ask(ExitCause::Asked);
            }
            drop(commands);
            assert!(engine.run().is_ok());
            t3dd_journal::journal!(warn, "engine", "the last record of the file {}", 7_u32);
            let _report = engine.stop();
            assert!(!t3dd_journal::file_has_thread(), "the stop ends the thread");
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(text.contains("the last record of the file 7"), "{text}");
    }

    /// What came of the runs of an engine and of its stop after a panic of a worker.
    struct StopAfterPanic {
        /// The causes of the runs, `None` for a run that failed.
        runs: Vec<Option<ExitCause>>,
        /// The cause the stop gave.
        stop: ExitCause,
        /// The code of the exit.
        code: std::process::ExitCode,
        /// The events of `engine.stopped_on_panic` told.
        told: usize,
    }

    /// An engine launched with `task.service_workers = 0`, `task.panic.on_system = stop` and
    /// `more`, run once per cause of `runs` — the stop asked for that cause before it, by a
    /// panic told for `StoppedOnPanic`, as a panic that stops the engine asks it, none for
    /// `None` —; then a worker of the frame panics, which no cycle of the conductor reads, and
    /// the engine stops. Bounded: a run or a stop held fails the test.
    fn stop_after_a_worker_panic(
        name: &str,
        more: &'static [&'static str],
        runs: &'static [Option<ExitCause>],
    ) -> StopAfterPanic {
        use crate::engine_commands::StopAsk;
        let _alone = ONE_AT_A_TIME.locked();
        // Removed whatever ends the test.
        let folder = TestFolder::new(&format!("t3dd-{name}"));
        let (done, ended) = std::sync::mpsc::channel();
        let launched = folder.path().to_path_buf();
        let _engine = std::thread::spawn(move || {
            let mut launch = launch_in(&launched, None);
            launch.arguments.extend(
                [
                    "--set=task.service_workers=0",
                    "--set=task.panic.on_system=stop",
                ]
                .iter()
                .chain(more)
                .map(|argument| (*argument).to_owned()),
            );
            let mut engine = engine_of(&launch);
            let Some((commands, scheduler)) = engine.running.as_ref().map(|running| {
                (
                    std::sync::Arc::clone(&running.commands),
                    std::sync::Arc::clone(&running.scheduler),
                )
            }) else {
                panic!("the engine runs");
            };
            let Some(ask) = t3dd_command::published::<StopAsk>(&commands) else {
                panic!("the request of the stop is published");
            };
            // The host sorts: its last pass is the end of the stop's, after its last look.
            let mut heard = t3dd_command::test_support::Heard::sorted_by_the_host(
                &commands,
                &["engine.stopped_on_panic"],
            )
            .unwrap_or_else(|said| panic!("{said}"));
            let causes = runs
                .iter()
                .map(|cause| {
                    match cause {
                        Some(ExitCause::StoppedOnPanic) => {
                            crate::engine_commands::stop_on_panic(
                                &commands,
                                crate::engine_commands::PanicSource::System,
                                [0; crate::engine_commands::PANIC_WORDS],
                            );
                        }
                        Some(cause) => {
                            let _first = ask.ask(*cause);
                        }
                        None => {}
                    }
                    engine.run().ok().map(|run| run.cause)
                })
                .collect();
            // A worker of the frame panics after the runs, which no cycle of the conductor
            // reads: the stop reads it.
            crate::engine_commands::a_worker_panics(&scheduler, BOUND);
            drop(scheduler);
            let report = engine.stop();
            let told = heard
                .all(&commands, crate::engine_commands::PANICS_READ_AT_MOST)
                .len();
            let _sent = done.send(StopAfterPanic {
                runs: causes,
                stop: report.cause,
                code: report.exit_code(),
                told,
            });
        });
        ended
            .recv_timeout(BOUND)
            .unwrap_or_else(|_| panic!("the runs and the stop did not end within {BOUND:?}"))
    }

    /// A panic of a worker under `task.panic.on_system = stop` that came after the end of the
    /// last run, which ended on a stop asked — no cycle of the conductor reads it —, is read by
    /// the stop, told once, sorted by the host after that last look (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`),
    /// and fails the exit: the stop on a panic it asks is taken at the end of
    /// the stop. Fault posed: the common end given no sorter → the event never numbered, none
    /// heard.
    #[test]
    fn a_panic_told_during_the_stop_fails_the_exit() {
        let ended = stop_after_a_worker_panic("panic-at-stop", &[], &[Some(ExitCause::Asked)]);
        assert_eq!(
            ended.runs,
            [Some(ExitCause::Asked)],
            "the run ended on the stop asked"
        );
        assert_eq!(
            ended.stop,
            ExitCause::StoppedOnPanic,
            "the panic told during the stop"
        );
        assert_eq!(ended.code, std::process::ExitCode::FAILURE);
        assert_eq!(ended.told, 1, "engine.stopped_on_panic told by the stop");
    }

    /// A run ended on a panic it told, then a run that fails — a track in lockstep without an
    /// output (`frame.lockstep_needs_output`) —: the panic of a worker the stop reads is told,
    /// the run that failed having told none. Faults posed: whether the last run told a panic read
    /// from the cause it left, which a run that failed leaves to an older run, or not put back to
    /// false at the start of each run, which a run that failed keeps from an older run → the
    /// panic read by the stop told by nothing.
    #[test]
    fn a_panic_read_by_the_stop_after_a_failed_run_is_told() {
        let ended = stop_after_a_worker_panic(
            "panic-after-failed-run",
            &["--set=frame.clock_mode=lockstep"],
            &[Some(ExitCause::StoppedOnPanic), None],
        );
        assert_eq!(
            ended.runs,
            [Some(ExitCause::StoppedOnPanic), None],
            "a run ended on the panic, then a run failed"
        );
        assert_eq!(ended.stop, ExitCause::StoppedOnPanic);
        assert_eq!(
            ended.told, 2,
            "the panic of the first run, then the panic read by the stop, each told once"
        );
    }

    /// A resource of the module of the tests `stocked`, in its domain.
    #[derive(
        Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_reflect::Reflect, t3dd_ecs::Resource,
    )]
    #[reflect(name = "stocked.stock")]
    struct Stock {
        count: u64,
    }

    /// A resource the module `stocked` declares outside its domain.
    #[derive(
        Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_reflect::Reflect, t3dd_ecs::Resource,
    )]
    #[reflect(name = "elsewhere.thing")]
    struct Foreign {
        count: u64,
    }

    /// The resources of `stocked`, in its domain.
    static STOCKED_RESOURCES: t3dd_ecs::ResourceSet = t3dd_ecs::ResourceSet {
        module: "stocked",
        resources: &[<Stock as t3dd_ecs::Resource>::DECL],
        events: &[],
    };

    /// The resources of `stocked`, one outside its domain.
    static FOREIGN_RESOURCES: t3dd_ecs::ResourceSet = t3dd_ecs::ResourceSet {
        module: "stocked",
        resources: &[<Foreign as t3dd_ecs::Resource>::DECL],
        events: &[],
    };

    /// A module of the tests that declares the resources its commands would read: `set`.
    struct Stocked(&'static t3dd_ecs::ResourceSet);

    impl t3dd_module::ModuleDefinition for Stocked {
        fn declare(&self) -> Result<t3dd_module::ModuleDeclarations, t3dd_base::EngineError> {
            let mut declared = t3dd_module::ModuleDeclarations::new();
            declared.resources(self.0);
            Ok(declared)
        }

        fn prepare(
            &self,
            _context: &mut t3dd_module::PrepareContext<'_>,
        ) -> Result<Box<dyn t3dd_module::PreparedModule>, t3dd_base::EngineError> {
            Err(t3dd_base::EngineError::new(
                crate::boot::error::PART_REFUSED,
                t3dd_base::message!("the module of the test is never prepared"),
            ))
        }
    }

    static STOCKED: Stocked = Stocked(&STOCKED_RESOURCES);
    static MISPLACED: Stocked = Stocked(&FOREIGN_RESOURCES);

    /// The module `stocked` present, declaring `module`.
    const fn stocked(module: &'static Stocked) -> t3dd_module::PresentModule {
        t3dd_module::PresentModule {
            initial_state: t3dd_module::InitialState {
                development: false,
                shipped: false,
            },
            ..t3dd_module::PresentModule::new(
                t3dd_base::ModuleName("stocked"),
                &[],
                t3dd_base::HostSet::of(&[HostKind::Game]),
                module,
            )
        }
    }

    static P_STOCKED: t3dd_module::PresentModule = stocked(&STOCKED);
    static P_MISPLACED: t3dd_module::PresentModule = stocked(&MISPLACED);
    static WITH_STOCKED: [&t3dd_module::PresentModule; 1] = [&P_STOCKED];
    static WITH_MISPLACED: [&t3dd_module::PresentModule; 1] = [&P_MISPLACED];

    /// The types of the main world of a host whose module present is `present`: the freeze its
    /// start published, or its start refused.
    fn main_types_with(
        name: &str,
        present: &'static [&'static t3dd_module::PresentModule],
    ) -> Result<t3dd_ecs::FrozenTypes, t3dd_base::EngineError> {
        // Removed whatever ends the test.
        let folder = TestFolder::new(&format!("t3dd-module-resources-{name}"));
        let conductor = ConductorLaunch {
            present,
            ..super::conductor_without_modules()
        };
        let parts = start_parts(&launch_in(folder.path(), None), &conductor, host_storage)?;
        let types = t3dd_command::published::<t3dd_ecs::FrozenTypes>(&parts.commands)
            .cloned()
            .unwrap_or_else(|| panic!("the start publishes the freeze of the types"));
        drop(parts);
        Ok(types)
    }

    /// The resources a module present declares — switched off at the start — are declared in
    /// the types of the main world before they are frozen (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_module_resource_is_declared_before_the_freeze() {
        let _alone = ONE_AT_A_TIME.locked();
        let types = main_types_with("declared", &WITH_STOCKED)
            .unwrap_or_else(|error| panic!("the types freeze: {}", crate::error_text(&error)));
        assert!(
            types.resources().key_of::<Stock>().is_some(),
            "the resource of the module is a type of the main world"
        );
    }

    /// A resource a module declares outside its domain is refused when the types freeze, the
    /// refusal naming the module (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_module_resource_outside_its_domain_is_refused() {
        let _alone = ONE_AT_A_TIME.locked();
        let Err(refused) = main_types_with("outside", &WITH_MISPLACED) else {
            panic!("a resource outside the domain of its module is refused");
        };
        let text = crate::error_text(&refused);
        assert!(text.contains("module stocked"), "the module named: {text}");
        assert!(
            text.contains("elsewhere.thing"),
            "the resource named: {text}"
        );
    }

    /// Fixed (test): the length of a short run of an engine, ended by a stop asked from another
    /// thread: a few cycles of a loop that never rests.
    const SHORT_RUN: std::time::Duration = std::time::Duration::from_millis(20);

    /// The registry of commands of a running `engine`.
    pub(super) fn commands_of(
        engine: &super::LocalEngine,
    ) -> std::sync::Arc<t3dd_command::Registry> {
        engine
            .running
            .as_ref()
            .map(|running| std::sync::Arc::clone(&running.commands))
            .unwrap_or_else(|| panic!("the engine runs"))
    }

    /// Runs `engine` for a short run, ended by a stop asked from another thread.
    pub(super) fn run_a_little(engine: &mut super::LocalEngine) {
        let commands = commands_of(engine);
        let asker = std::thread::spawn(move || {
            std::thread::sleep(SHORT_RUN);
            if let Some(ask) = t3dd_command::published::<crate::engine_commands::StopAsk>(&commands)
            {
                let _first = ask.ask(ExitCause::Asked);
            }
        });
        let _run = engine
            .run()
            .unwrap_or_else(|error| panic!("the run: {}", crate::error_text(&error)));
        assert!(asker.join().is_ok(), "the stop was asked");
    }

    /// Runs `engine` by short runs until its conductor gives its worlds the costs of the
    /// propagation: what it gives them. Bounded: past `BOUND`, the test fails.
    fn run_until_costs(engine: &mut super::LocalEngine) -> t3dd_ecs::spatial::PropagationCosts {
        // A short run before each look, kept in the fact waited for.
        let mut costs = None;
        let _came = until_within(BOUND, std::time::Duration::ZERO, &mut || {
            run_a_little(engine);
            costs = engine
                .running
                .as_ref()
                .and_then(|running| running.conductor.propagation_costs());
            costs.is_some()
        });
        costs.unwrap_or_else(|| {
            panic!("the conductor took no costs of the propagation within {BOUND:?}")
        })
    }

    /// The costs of the propagation of the placement are measured once per process, on the
    /// workers of the frame, then again at each change of the topology the scheduler runs on
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the first host measures them, and its conductor gives
    /// them to its worlds, completed by the frame workers; a change of the topology measures
    /// them again; a second host of the process takes the measure kept, without measuring.
    #[test]
    fn propagation_costs_measured_once_per_topology() {
        let _alone = ONE_AT_A_TIME.locked();
        super::costs::forget_measure();
        let measures = || super::costs::MEASURES.load(Ordering::SeqCst);
        let before = measures();
        let folder = TestFolder::new("t3dd-costs");
        let start = |name: &str, project: Option<&str>| {
            let mut launch = launch_in(&folder.path().join(name), project);
            launch.arguments.extend(
                ["--set=frame.idle.sleep=false", "--set=task.frame_workers=2"].map(str::to_owned),
            );
            engine_of(&launch)
        };
        let mut first = start("first", None);
        let costs = run_until_costs(&mut first);
        assert_eq!(measures(), before + 1, "the first host measured once");
        assert_eq!(costs.workers, 2, "completed by the frame workers");
        assert!(
            costs.dirty_trees_ns > 0.0 && costs.levels_ns > 0.0,
            "{costs:?}"
        );
        // The topology changed: measured again, and given again.
        let Some((follow, topology)) = first
            .running
            .as_ref()
            .and_then(|running| running.services.measure.as_ref())
            .map(|measure| (measure.follow(), measure.topology()))
        else {
            panic!("the host measures");
        };
        follow.topology_changed(topology);
        // The runs until the costs between two looks, kept in the fact waited for.
        let measured_again = until_within(BOUND, std::time::Duration::ZERO, &mut || {
            let measured = measures() >= before + 2;
            if !measured {
                let _costs = run_until_costs(&mut first);
            }
            measured
        });
        assert!(
            measured_again,
            "no measure after the change of the topology within {BOUND:?}"
        );
        let _report = first.stop();
        // A second host of the process: the measure kept, none made.
        let mut second = start("second", None);
        let costs = run_until_costs(&mut second);
        let _report = second.stop();
        let kept = measures();
        // A third host whose worlds are made with other rules measures again: the measure kept
        // was made with the rules of the first.
        let mut third = start("third", Some(OTHER_CHUNKS));
        let _costs = run_until_costs(&mut third);
        let _report = third.stop();
        assert_eq!(kept, before + 2, "one measure per topology");
        assert_eq!(costs.workers, 2);
        assert_eq!(measures(), kept + 1, "other rules, another measure");
    }

    /// Fixed (test): a project whose worlds take chunks of the largest size of their setting.
    const OTHER_CHUNKS: &str =
        "format = \"t3dd.settings.v1\"\n[values]\n\"ecs.chunk.target_bytes\" = 1048576\n";

    /// Fixed (test): the short runs of a host with fewer than two workers of the frame, read for
    /// a measure that must not come.
    const FEW_RUNS: u32 = 5;

    /// A host started without a worker of the frame measures the costs of the propagation once
    /// workers of the frame come in play (`task.frame_workers` from 0 to 2): the measure stayed
    /// due, a later return of a lot of the main track posts it, and the conductor completes it
    /// with the wake the scheduler calibrated at its start, without a worker of the frame.
    #[test]
    fn a_measure_waits_for_the_workers_of_the_frame() {
        measured_once_the_frame_shares_work(0);
    }

    /// A host started with one worker of the frame measures nothing: its propagation stays in
    /// series, which no measure changes. Its second worker of the frame added in play, the
    /// measure is made, handed to the conductor and completed (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn one_worker_of_the_frame_measures_nothing_until_a_second_comes() {
        measured_once_the_frame_shares_work(1);
    }

    /// A host started with `first` workers of the frame, fewer than two: no measure is made
    /// while they are, nor any cost given to the conductor; then `task.frame_workers` written at
    /// 2 in play: the measure is made once, handed, and completed by the conductor with the two
    /// workers and the wake calibrated at the start.
    fn measured_once_the_frame_shares_work(first: u32) {
        let _alone = ONE_AT_A_TIME.locked();
        super::costs::forget_measure();
        let before = super::costs::MEASURES.load(Ordering::SeqCst);
        // A folder of its own for each case, removed whatever ends the test.
        let folder = TestFolder::new(&format!("t3dd-costs-workers-{first}"));
        // In the file of the project, which a value of the session written in play wins over.
        let mut launch = launch_in(
            folder.path(),
            Some(&format!(
                "format = \"t3dd.settings.v1\"\n[values]\n\"task.frame_workers\" = {first}\n"
            )),
        );
        launch
            .arguments
            .push("--set=frame.idle.sleep=false".to_owned());
        let mut engine = engine_of(&launch);
        let commands = commands_of(&engine);
        // Fewer than two workers of the frame: nothing measured, nothing given.
        for _ in 0..FEW_RUNS {
            run_a_little(&mut engine);
        }
        let measured_alone = super::costs::MEASURES.load(Ordering::SeqCst) - before;
        let given_alone = engine
            .running
            .as_ref()
            .and_then(|running| running.conductor.propagation_costs());
        let ticket = called(
            &commands,
            "setting.set",
            r#"{"name":"task.frame_workers","value":"2"}"#,
        );
        // Measured, handed to the conductor, and completed by it with the wake the scheduler
        // calibrated at its start.
        let costs = run_until_costs(&mut engine);
        // The write of the setting answered, in success.
        let succeeded = answer_of(&commands, ticket).is_some_and(|value| value["error"].is_null());
        drop(commands);
        let _report = engine.stop();
        assert!(succeeded, "task.frame_workers written in play");
        assert_eq!(
            measured_alone, 0,
            "no measure with {first} worker of the frame"
        );
        assert_eq!(
            given_alone, None,
            "no cost given with {first} worker of the frame"
        );
        assert_eq!(super::costs::MEASURES.load(Ordering::SeqCst), before + 1);
        assert_eq!(
            costs.workers, 2,
            "completed by the workers of the frame come"
        );
        assert!(costs.wake_ns > 0.0, "with the wake calibrated at the start");
    }

    /// The start of a host with a conductor keeps its order: the sets inscribed, then the modules
    /// declared, then the registry of settings frozen, then the host of the modules born on the
    /// resolved values, then the scheduler, which every preparation comes after.
    #[test]
    fn boot_order_holds_with_a_conductor() {
        let _alone = ONE_AT_A_TIME.locked();
        // Removed whatever ends the test.
        let folder = TestFolder::new("t3dd-boot-order");
        let launch = launch_in(folder.path(), None);
        let parts = started_parts(&launch, &super::conductor_without_modules());
        let steps = parts.steps.clone();
        assert!(parts.modules.is_some(), "the host of the modules is born");
        drop(super::start::with_conductor(parts));
        let order = [
            BootStep::SetsInscribed,
            BootStep::ModulesDeclared,
            BootStep::SettingsFrozen,
            BootStep::ModuleHostBorn,
            BootStep::SchedulerStarted,
            BootStep::CommandValuesApplied,
        ];
        for pair in order.windows(2) {
            assert!(
                rank(&steps, pair[0]) < rank(&steps, pair[1]),
                "{:?} before {:?}: {steps:?}",
                pair[0],
                pair[1]
            );
        }
    }
}
