//! The facade's side of the service point of a host with a conductor (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md`
//! §3.7): the host of the modules lent
//! to each lot of the main track alone, and taken back on its return; the recipes node S3 builds
//! compiled in the background, one set in flight, an older result dropped; the graphs carried to
//! the next lot of the main track, a binding refused carried again once; the generation in force
//! said to the host once its graph of steps is installed; the values of `task.*` the sink of the
//! foundation deposits applied by a job of the background, at most one in flight, never during
//! the stop. The conductor reads one atomic word per cycle where the main track is at home.
//!
//! The board knows when the host is lent: a bit raised meanwhile wakes
//! nobody, the lot out waking the conductor at its return. A compilation always ends with an
//! end the facade reads; an application of `task.*` holds one state shared with the facade and
//! the stop; a post the scheduler refuses for a full shelf is posted again after
//! `engine.post_retry_us` by a timer of the scheduler, without a lot.
//!
//! One circuit for every world the host holds (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): a recipe of a
//! world other than the main one is compiled as the recipe of the main world, its end taken by
//! the lot of the main track, and its graphs carried to the lots of its own track, under the same
//! rules of refusal and of carrying again; their fate reaches the host as soon as it is home.

use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::Thread;

use t3dd_alloc::TrimReport;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{ErrorCode, HasErrorCode, NanoDuration, Nanos, TrackId};
use t3dd_collections::{BoundedQueue, name_head};
use t3dd_command::Registry;
use t3dd_ecs::{AuthorityCheck, FrozenTypes};
use t3dd_frame::conductor::{
    LotTrim, OutputBoard, RunOwner, ServiceBundle, ServiceDemand, ServiceSource, WaitChange,
};
use t3dd_frame::service::{CompiledTrackGraphs, ServiceNode, ServiceTemplate};
use t3dd_frame::step::{OwnedStepTarget, StepSettings, StepTarget, StepTemplate};
use t3dd_frame::track::FrameError;
use t3dd_module::{GraphRecipe, ModuleBoard, ModuleDemand, ModuleHost, RecipeId};
use t3dd_settings::{FactSet, SettingsEntry};
use t3dd_tasks::{
    Band, GraphCompiler, NodeOrigin, RunOutcome, Scheduler, SchedulerControl, TaskContext,
    TaskError, TaskHandle, TaskKind, TaskPayload, TaskTraits, TimerHandle, TimerSpec,
};

use super::births::WorldBirths;
use super::copies::CopyMeasure;
use super::costs::{PropagationMeasure, TopologyFollow};
use super::pressure::PressureTimer;
use super::sink::TaskValues;
use super::world::MAIN_BOUNDARY;
use crate::engine_commands::memory::{TrimAsks, TrimOutcome, TrimTicket};
use crate::engine_commands::{
    PANIC_OF_THE_APPLICATION, PANIC_OF_THE_ENGINE, PANIC_WORDS, PanicSource, stop_on_panic,
};
use crate::events::{HostSorter, RestPass};
use crate::settings::FACADE_MODULE;

/// Fixed (structure): one place in each passage between the threads: one set of graphs in flight,
/// the last values of `task.*` win.
const ONE_PLACE: NonZeroUsize = NonZeroUsize::MIN;

/// How a compilation in the background ended: always one of these, which the facade reads at
/// the next lot (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
pub(crate) enum CompileEnd {
    /// The graphs of the recipe, boxed where they were compiled, off the frame: the facade carries
    /// the box as it is.
    Graphs(Box<CompiledTrackGraphs>),
    /// The compilation was refused, or panicked (`task.job_panicked`): the generation is said
    /// failed to the host.
    Refused(ErrorCode),
    /// Nothing to compile: the place of the recipe was empty, or its recipe not above the
    /// generation in force, given back.
    Nothing,
}

/// A set of graphs compiled in the background: its generation, the identity of its recipe
/// (`GraphRecipe::id`), whether they come in force at the generation in force
/// (`GraphRecipe::renews_graphs_in_force`), and how it ended.
pub(crate) struct Compiled {
    generation: u64,
    recipe: RecipeId,
    renews: bool,
    /// Whether its recipe was built for the types of a reload (`GraphRecipe::reloads_types`).
    reloads: bool,
    end: CompileEnd,
}

/// The graphs of `track` carried again with their mode over `lots` lots — none: let go —: what
/// `module.status` says of the mode of the main world, so said only when `track` is the main
/// track `main`.
fn say_carried(board: &ModuleBoard, main: Option<TrackId>, track: TrackId, lots: u32) {
    if Some(track) == main {
        board.authority_carried(track, lots);
    }
}

/// Whether the graphs of the recipe `recipe`, of `generation`, are out of date beside the
/// generation `in_force`: those of the main world below it; or at it, unless they renew the
/// graphs in force (`renews`): they carry a mode of authority the main world waits for, or what
/// the graphs hold changed (a count of passes, values that wait for a new graph of steps, the
/// types of the main world), which node S3 builds at the generation in force (the set of modules
/// does not change) and which must come in force all the same (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md` precision 55).
/// The graphs of another world hold no module: no generation judges them.
fn out_of_date(recipe: RecipeId, generation: u64, renews: bool, in_force: u64) -> bool {
    recipe.track().is_none() && (generation < in_force || (generation == in_force && !renews))
}

/// What the facade holds of graphs of one track: their generation, the identity of their
/// recipe, given back to the host with their installation or their refusal (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`),
/// whether they are already carried again after a binding refused, the lots that
/// carried them back with the mode of authority the world waits for, unbound (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`),
/// and the graphs, `None` while the lot of the track carries them.
struct Carried {
    track: TrackId,
    generation: u64,
    recipe: RecipeId,
    again: bool,
    lots: u32,
    /// Whether the world still waits for the types they were compiled for
    /// (`GraphRecipe::reloads_types`).
    reloads: bool,
    graphs: Option<Box<CompiledTrackGraphs>>,
}

impl Carried {
    /// Whether they are graphs of `track` kept, or waiting, for its next lot.
    fn waits_on(&self, track: TrackId) -> bool {
        self.track == track && self.graphs.is_some()
    }

    /// Whether they are graphs of `track` its lot out carries.
    fn out_on(&self, track: TrackId) -> bool {
        self.track == track && self.graphs.is_none()
    }

    /// Whether they are graphs of `track` kept for a mode of authority: bound once, came back
    /// with their mode, which the conductor may install again without a lot that carries them.
    fn kept_for_a_mode_on(&self, track: TrackId) -> bool {
        self.waits_on(track) && self.lots > 0
    }

    /// Whether they wait for a lot of their track that asks for them: not carried, and not kept
    /// for a mode of authority, which the conductor tries again itself, never in a loop.
    fn asks_a_lot(&self, track: TrackId) -> bool {
        self.track == track
            && self
                .graphs
                .as_ref()
                .is_some_and(|graphs| self.lots == 0 || graphs.authority.is_none())
    }
}

/// What the host is told of graphs, as soon as it is home.
#[derive(Clone, Copy)]
enum Fate {
    /// Installed on their track (`ModuleHost::recipe_in_force`).
    InForce(u64, RecipeId),
    /// Refused (`ModuleHost::recipe_refused`).
    Refused(u64, RecipeId, ErrorCode),
    /// Dropped, never carried (`ModuleHost::recipe_dropped`).
    Dropped(RecipeId),
    /// The types of the reload they were compiled for were refused
    /// (`ModuleHost::recipe_types_refused`).
    TypesRefused(u64, RecipeId),
    /// The world has those types, whatever comes of the graphs
    /// (`ModuleHost::recipe_types_in_force`).
    TypesInForce(RecipeId),
}

impl Fate {
    /// Tells `host`.
    fn tell(self, host: &mut ModuleHost) {
        match self {
            Self::InForce(generation, recipe) => host.recipe_in_force(generation, recipe),
            Self::Refused(generation, recipe, code) => {
                host.recipe_refused(generation, recipe, code);
            }
            Self::Dropped(recipe) => host.recipe_dropped(recipe),
            Self::TypesRefused(generation, recipe) => {
                host.recipe_types_refused(generation, recipe);
            }
            Self::TypesInForce(recipe) => host.recipe_types_in_force(recipe),
        }
    }
}

/// Fixed (structure): the graphs the facade may hold of one track at once: the ones its lot
/// carries, and newer ones that wait for the next.
const GRAPHS_PER_TRACK: usize = 2;

/// What compiles the recipes of every world, off the frame: the compiler of the scheduler and
/// what the templates of the graphs are made of — the registry of the commands, the cases of the
/// publication.
pub(crate) struct RecipeCompiler {
    pub(crate) compiler: GraphCompiler,
    pub(crate) commands: Arc<Registry>,
    /// The cases of the publication of a step: the places of the participants of the scheduler.
    pub(crate) cases: NonZeroU32,
    /// The board of the outputs of the conductor: the registry the channels the systems of the
    /// modules write are declared in, and the consumers that take them
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A57.3).
    pub(crate) outputs: OutputBoard,
    /// The nodes the program lays in the graph of service of every track, each asked whether
    /// work waits for it (`FacadeServices::pending`).
    pub(crate) service_nodes: Vec<Arc<dyn ServiceNode>>,
}

impl RecipeCompiler {
    /// Compiles `recipe` for the track of its world, as every set of graphs of the modules is
    /// made: every graph of steps of this host of the same template, which plays the commands
    /// of its track at each boundary and publishes in the cases of the participants of the
    /// scheduler; the graph of service of the main track.
    pub(crate) fn compile(&self, recipe: &GraphRecipe) -> Result<CompiledTrackGraphs, FrameError> {
        recipe.compile(
            &self.compiler,
            self.step_template(),
            ServiceTemplate::main(Arc::clone(&self.commands)).with_nodes(&self.service_nodes),
            None,
        )
    }

    /// Compiles the two graphs of a world being born for `target` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
    /// its graph of steps of the template of every graph of steps, without a
    /// system of a module, and the graph of service of a track that is not the main one, both
    /// for the identity reserved.
    pub(crate) fn compile_birth(
        &self,
        target: &OwnedStepTarget,
    ) -> Result<CompiledTrackGraphs, FrameError> {
        let counts = |key| target.settings.count(key);
        let step_target = StepTarget {
            world: target.world,
            types: &target.types,
            authority: target.authority,
            settings: Some(StepSettings {
                index: &target.settings.index,
                count: &counts,
            }),
        };
        let step = self
            .step_template()
            .assemble(&step_target, &[])?
            .compile_with(&self.compiler, None)?;
        let service = ServiceTemplate::track()
            .with_nodes(&self.service_nodes)
            .for_world(&step_target)
            .compile_with(&self.compiler)?;
        Ok(CompiledTrackGraphs {
            step: Some(step),
            service: Some(service),
            authority: None,
            types: None,
        })
    }

    /// The template of every graph of steps of this host: it plays the commands of its track at
    /// each boundary, publishes in the cases of the participants of the scheduler, and its systems
    /// write the channels of their modules for the consumers of the board of the outputs.
    fn step_template(&self) -> StepTemplate {
        StepTemplate::ordinary()
            .with_commands(Arc::clone(&self.commands), MAIN_BOUNDARY)
            .publish_cases(self.cases)
            .with_channels(self.outputs.clone())
    }
}

/// The compilation of a recipe of the modules, posted as a job of the background: it takes the
/// recipe itself, so that a post refused leaves the recipe on the board.
struct CompileJob {
    recipes: Arc<RecipeCompiler>,
    board: Arc<ModuleBoard>,
    out: Arc<BoundedQueue<Compiled>>,
    /// For the tests: the work panics once the recipe is taken.
    #[cfg(test)]
    panics: bool,
}

/// What a compilation holds while it runs: at whatever end — its end, or a panic that unwinds —
/// the recipe still held goes back to the board, the end is posted (a recipe taken and no end
/// written: `task.job_panicked`), and `COMPILED` is raised.
struct CompileHold<'a> {
    job: &'a CompileJob,
    recipe: Option<GraphRecipe>,
    generation: Option<u64>,
    recipe_id: RecipeId,
    renews: bool,
    reloads: bool,
    end: Option<CompileEnd>,
}

impl Drop for CompileHold<'_> {
    fn drop(&mut self) {
        let board = &self.job.board;
        if let Some(recipe) = self.recipe.take() {
            board.give_recipe_back(recipe);
        }
        let end = self.end.take().unwrap_or(match self.generation {
            Some(_) => CompileEnd::Refused(t3dd_tasks::codes::JOB_PANICKED),
            None => CompileEnd::Nothing,
        });
        let compiled = Compiled {
            generation: self.generation.unwrap_or(0),
            recipe: self.recipe_id,
            renews: self.renews,
            reloads: self.reloads,
            end,
        };
        // One compilation in flight: its place is free. Were it not, the last end wins.
        super::put_last(&self.job.out, compiled);
        board.raise(ModuleDemand::COMPILED);
    }
}

/// The body of a compilation: the recipe taken; none, nothing; one not above the generation in
/// force, given back, nothing; otherwise compiled, then given back with its end.
fn compile_body(job: CompileJob) {
    let mut hold = CompileHold {
        job: &job,
        recipe: None,
        generation: None,
        recipe_id: RecipeId::default(),
        renews: false,
        reloads: false,
        end: None,
    };
    let Some(recipe) = job.board.take_recipe() else {
        hold.end = Some(CompileEnd::Nothing);
        return;
    };
    let generation = recipe.generation();
    hold.generation = Some(generation);
    hold.recipe_id = recipe.id();
    hold.renews = recipe.renews_graphs_in_force();
    hold.reloads = recipe.reloads_types();
    let recipe = hold.recipe.insert(recipe);
    #[cfg(test)]
    assert!(!job.panics, "the trial compilation panics");
    if out_of_date(
        hold.recipe_id,
        generation,
        hold.renews,
        job.board.generation_in_force(),
    ) {
        // Out of date: given back by the hold, with nothing.
        hold.end = Some(CompileEnd::Nothing);
        return;
    }
    let end = match job.recipes.compile(recipe) {
        Ok(graphs) => CompileEnd::Graphs(Box::new(graphs)),
        Err(refused) => CompileEnd::Refused(refused.code),
    };
    hold.end = Some(end);
}

/// Fixed (format): no application of `task.*` holds the state.
const IDLE: u8 = 0;
/// Fixed (format): an application of `task.*` holds the state.
const RUNNING: u8 = 1;
/// Fixed (format): the stop took the state; nothing takes it again.
const STOPPED: u8 = 2;

/// What the facade, the jobs that apply `task.*` and the stop share, made once with the facade
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): one state, at most one application in flight, the stop
/// that waits for it.
pub(crate) struct TaskApplying {
    state: AtomicU8,
    /// The stop waits: a job that gives the state back wakes `stopper`.
    stop_waits: AtomicBool,
    /// The thread of the stop.
    stopper: OnceLock<Thread>,
}

impl TaskApplying {
    fn new() -> Self {
        Self {
            state: AtomicU8::new(IDLE),
            stop_waits: AtomicBool::new(false),
            stopper: OnceLock::new(),
        }
    }

    /// The facade's side, at the return of a lot: the state first, then the bit. Whether an
    /// application is to be posted, the state held.
    fn begin(&self, board: &ModuleBoard) -> bool {
        if !self.take_state() {
            // Another holds it, and reads the bit again once it gives it back; or the stop.
            return false;
        }
        if !board.take(ModuleDemand::TASK_VALUES) {
            self.release();
            return false;
        }
        true
    }

    /// Takes the state from rest: whether it was at rest.
    fn take_state(&self) -> bool {
        self.state
            .compare_exchange(IDLE, RUNNING, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }

    /// Puts the state held back at rest, unless the stop took it meanwhile (`stop_unplayed`),
    /// which it keeps: nothing takes it again.
    fn release(&self) {
        let _kept = self
            .state
            .compare_exchange(RUNNING, IDLE, Ordering::SeqCst, Ordering::SeqCst);
    }

    /// Gives the state back: at rest, unless the stop took it, then the thread of the stop woken
    /// when it waits.
    fn give_back(&self) {
        self.release();
        if self.stop_waits.load(Ordering::SeqCst)
            && let Some(stopper) = self.stopper.get()
        {
            stopper.unpark();
        }
    }

    /// The stop when no thread plays the job posted: the state taken once and for all, from
    /// rest or from the job, never awaited. Whether a job held it, which nothing will end.
    fn stop_unplayed(&self) -> bool {
        self.state.swap(STOPPED, Ordering::SeqCst) == RUNNING
    }

    /// The stop: the state taken from rest once and for all; between two tries, the calling
    /// thread plays by `help` the work of the service it may take — the job posted, when no
    /// worker took it yet — and, when `help` played nothing, parks until the job that gives the
    /// state back wakes it. Nothing applies after it.
    fn stop(&self, help: &mut dyn FnMut() -> bool) {
        let _ = self.stopper.set(std::thread::current());
        self.stop_waits.store(true, Ordering::SeqCst);
        loop {
            match self
                .state
                .compare_exchange(IDLE, STOPPED, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) | Err(STOPPED) => return,
                Err(_) => {
                    if !help() {
                        std::thread::park();
                    }
                }
            }
        }
    }
}

/// The application of the values of `task.*`, posted as a job of the background.
struct ApplyJob {
    values: Arc<TaskValues>,
    control: SchedulerControl,
    applying: Arc<TaskApplying>,
    board: Arc<ModuleBoard>,
    /// Told when the scheduler takes a topology that changed: the costs of the propagation are
    /// measured again.
    topology: Option<TopologyFollow>,
    /// Told the same: the saturation of the copies is measured again.
    copies: Option<Arc<CopyMeasure>>,
    /// For the tests: what replaces the application, and what runs between the state given back
    /// and the bit read again.
    #[cfg(test)]
    trial: Option<Arc<tests::ApplyTrial>>,
}

impl ApplyJob {
    /// Applies `config`, the values deposited if any, to the scheduler, with a topology read
    /// again once the pass of its facts is over; a refusal is said, the configuration kept.
    fn apply(&self, config: Option<t3dd_tasks::SchedulerConfig>) {
        #[cfg(test)]
        if let Some(trial) = &self.trial {
            if let Some(config) = &config {
                trial.apply(config);
            }
            return;
        }
        let changed = crate::tasks::upkeep::apply_task_values(&self.control, config);
        if let Some(copies) = &self.copies {
            match &changed {
                Some(changed) => copies.topology_changed(changed),
                None => copies.applied(),
            }
        }
        if let Some(topology) = &self.topology {
            match changed {
                Some(changed) => topology.topology_changed(changed),
                None => topology.applied(),
            }
        }
    }
}

/// The state held by a job that applies `task.*`: at whatever end — its end, or a panic that
/// unwinds —, given back while held.
struct StateHeld<'a> {
    applying: &'a TaskApplying,
    held: bool,
}

impl StateHeld<'_> {
    fn give_back(&mut self) {
        self.held = false;
        self.applying.give_back();
    }
}

impl Drop for StateHeld<'_> {
    fn drop(&mut self) {
        if self.held {
            self.applying.give_back();
        }
    }
}

/// The body of an application of `task.*`, the state held: the newest values applied; the
/// state given back first, then the bit read again; up, the state taken again and the bit
/// taken, and again.
fn apply_body(job: ApplyJob) {
    let mut state = StateHeld {
        applying: &job.applying,
        held: true,
    };
    'apply: loop {
        job.apply(job.values.take());
        loop {
            state.give_back();
            #[cfg(test)]
            if let Some(trial) = &job.trial {
                trial.between();
            }
            if !job.board.demand().contains(ModuleDemand::TASK_VALUES) {
                return;
            }
            if !job.applying.take_state() {
                return;
            }
            state.held = true;
            if job.board.take(ModuleDemand::TASK_VALUES) {
                continue 'apply;
            }
        }
    }
}

/// The task of the timer of the post again.
static POST_RETRY: TaskKind = TaskKind {
    name: "engine.post_retry",
    run: post_retry_due,
};

/// The mark of the post again of the facade of the host that runs a conductor: taken by the task
/// of its timer, the start and the stop of the facade, never a thread of the frame. One facade
/// per process (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
static RETRY: Mutex<Option<Arc<RetryMark>>> = Mutex::new(None);

/// Whether a timer of the post again is armed, and the board its task raises.
pub(crate) struct RetryMark {
    armed: AtomicBool,
    board: Arc<ModuleBoard>,
}

/// The body of `POST_RETRY`: the mark lowered, then the work raised, which wakes the conductor;
/// the return of its lot posts again what waits.
fn post_retry_due(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    let cell = RETRY.locked();
    if let Some(mark) = cell.as_ref() {
        mark.armed.store(false, Ordering::SeqCst);
        mark.board.raise(ModuleDemand::WORK);
    }
}

/// Fixed (structure): the first timer of the post again refused in a run of refusals, which
/// raises the work at once.
const FIRST_TIMER_REFUSED: u32 = 1;
/// Fixed (structure): the second, past which the post again waits for a lot that comes for
/// another reason, said once.
const SECOND_TIMER_REFUSED: u32 = 2;

/// What a refusal of the scheduler to take a job of the facade means.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Refusal {
    /// A shelf or a reserve full, which the workers empty: posted again later.
    Passing,
    /// No worker can take it here: not posted again; what waits goes with the next change.
    Final,
    /// The scheduler stops: the stop follows.
    Stopping,
}

impl Refusal {
    fn of(error: &TaskError) -> Self {
        match error {
            TaskError::QueueFull | TaskError::PoolFull => Self::Passing,
            TaskError::Stopping => Self::Stopping,
            _ => Self::Final,
        }
    }
}

/// Fixed (structure): the word of a conductor that does not wait: its end of cycle, or its look
/// before its next wait, sorts what an emitter raised.
const NOT_WAITING: u64 = 0;

/// Fixed (structure): the word of a conductor that waits for a wake alone.
const WAITS_FOR_A_WAKE: u64 = u64::MAX;

/// What an emitter of events on another thread than the conductor's reads to decide whether it
/// wakes it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the conductor is woken only when it waits past
/// the instant the events would wait an interval, no lot in flight wakes it at its return, and
/// it does not wait without end for the next pass at rest; never while it does not wait. An
/// emitter costs no cycle the conductor makes anyway; at rest, an event waits an interval at
/// most, and an emitter without end costs about a cycle an interval.
///
/// Why no event waits for good. The conductor writes its wait (`waits`), then reads the mark
/// « something waits for the sorter » (`HostSorter::sort_at_rest`); an emitter raises the mark,
/// then reads the wait (`wake_needed`): all four in the one order of `SeqCst`. Either the
/// conductor reads the mark raised, sorts at once or does not wait past the pass; or the emitter
/// reads the wait written, and wakes the conductor when the wait goes past what the word
/// allows.
pub(crate) struct ConductorRest {
    /// `NOT_WAITING`, also while a lot in flight wakes the conductor at its return, and while a
    /// wait without end is bounded by the end of the interval of the last pass at rest; the end
    /// of the wait of the conductor less `event.sort_interval_us`, in nanoseconds of the clock of
    /// the host, while it waits until an instant; or `WAITS_FOR_A_WAKE`.
    wake_past: AtomicU64,
    /// The clock of the host, which the conductor reads.
    clock: t3dd_base::MonotonicClock,
    /// The wakes given for events, for the tests.
    #[cfg(test)]
    wakes: AtomicU64,
}

impl ConductorRest {
    /// The rest of a conductor that does not wait, on `clock`.
    pub(crate) fn new(clock: t3dd_base::MonotonicClock) -> Self {
        Self {
            wake_past: AtomicU64::new(NOT_WAITING),
            clock,
            #[cfg(test)]
            wakes: AtomicU64::new(0),
        }
    }

    /// The conductor is about to wait until `until`, a lot in flight waking it at its return
    /// when `a_return_wakes`, the interval of the last pass at rest running until `active`;
    /// `interval` read only for a wait until an instant without a lot in flight. Writes the
    /// word, and gives the bound of a wait without end while an emitter is active: the end of
    /// that interval, so that the conductor wakes by itself once an interval, and no emitter
    /// wakes it before a pass may come.
    fn waits(
        &self,
        until: Option<Nanos>,
        (a_return_wakes, active): (bool, Option<Nanos>),
        interval: impl FnOnce() -> NanoDuration,
    ) -> Option<Nanos> {
        let (word, bound) = match (until, active) {
            _ if a_return_wakes => (NOT_WAITING, None),
            (None, Some(active)) => (NOT_WAITING, Some(active)),
            (None, None) => (WAITS_FOR_A_WAKE, None),
            // Kept whatever `active`: a wait that ends past an interval from an event is
            // woken, so that an event at rest is sorted within an interval; at most a wake and a
            // cycle more before the end of the interval of the last pass.
            (Some(until), _) => (until.0.saturating_sub(interval().0), None),
        };
        self.wake_past.store(word, Ordering::SeqCst);
        bound
    }

    /// The conductor waits no more.
    fn awake(&self) {
        // Release: a stale wait read by an emitter gives at most a wake too many.
        self.wake_past.store(NOT_WAITING, Ordering::Release);
    }

    /// Whether an emitter that raised the mark wakes the conductor: it waits for a wake alone,
    /// or past an interval from now. One atomic read while it does not wait, the clock read only
    /// while it waits until an instant. Allocates nothing.
    pub(crate) fn wake_needed(&self) -> bool {
        let wake_past = self.wake_past.load(Ordering::SeqCst);
        let needed = wake_past != NOT_WAITING
            && (wake_past == WAITS_FOR_A_WAKE || wake_past > self.clock.now().0);
        #[cfg(test)]
        if needed {
            self.wakes.fetch_add(1, Ordering::Relaxed);
        }
        needed
    }

    /// The wakes given for events so far.
    #[cfg(test)]
    pub(crate) fn wakes(&self) -> u64 {
        self.wakes.load(Ordering::Relaxed)
    }
}

/// The one sorter of the events of the host the facade holds, and what decides whether an
/// emitter wakes the conductor.
pub(crate) struct FacadeSorter {
    /// The sorter, and when its next pass at rest may come.
    pub(crate) sorter: HostSorter,
    /// The wait of the conductor, as the emitters read it.
    pub(crate) rest: Arc<ConductorRest>,
}

/// The facade's service source.
pub(crate) struct FacadeServices {
    /// The host of the modules, at home between two lots of the main track: boxed once, at the
    /// start, so that lending it to a lot and taking it back allocates nothing.
    host: Option<Box<ModuleHost>>,
    board: Arc<ModuleBoard>,
    /// The main track, once added.
    pub(crate) main: Option<TrackId>,
    scheduler: Arc<Scheduler>,
    recipes: Arc<RecipeCompiler>,
    /// The end of the compilation in flight, posted by its job.
    compiled: Arc<BoundedQueue<Compiled>>,
    /// The compilation in flight, until its end is taken.
    compiling: Option<TaskHandle>,
    /// The graphs of each track: those its lot out carries, those kept after a binding refused
    /// or with their mode of authority, and newer ones that wait for its next lot. Room made
    /// for each world held, so that no lot makes it grow.
    graphs: Vec<Carried>,
    /// What the host is to be told, kept while it is lent, in order.
    fates: Vec<Fate>,
    /// The freeze of the types the host publishes with its declarations, which a reload gives the
    /// worlds: copied once, off the frame. None for a host that publishes none.
    types: Option<Arc<FrozenTypes>>,
    /// The tracks whose world waits for the new keys of a reload the host was not told yet, kept
    /// while it is lent.
    reloads: Vec<TrackId>,
    /// The tracks whose graphs could not be built for the types of a reload, and why: said to the
    /// world by the next lot of the track, which ends the reload.
    unbuilt: Vec<(TrackId, ErrorCode)>,
    /// The version of the worlds the host holds the facade last followed (`follow_worlds`).
    worlds_seen: u64,
    /// The values of `task.*` the sink deposits.
    task_values: Arc<TaskValues>,
    /// The state of the application of `task.*`, shared with its jobs.
    applying: Arc<TaskApplying>,
    /// The stop began: no application of `task.*` is posted any more.
    stopping: bool,
    /// The timer of the reading of the pressure, and what the reading carries to node S3.
    pressure: PressureTimer,
    /// The mark of the post again, shared with the cell of the process.
    retry: Arc<RetryMark>,
    /// The last timer of the post again armed: only for its disarm at the stop.
    retry_timer: Option<TimerHandle>,
    /// The trims asked, served one by one by the lots of the main track; none when the host
    /// publishes none.
    trims: Option<TrimService>,
    /// `engine.post_retry_us`, in nanoseconds, as the sink of the foundation deposits it.
    retry_delay: Arc<AtomicU64>,
    /// The timers of the post again refused since the last post accepted.
    timers_refused: u32,
    /// The passage of the pump of the scheduler, once the host has one: its facts for node S3.
    pub(crate) upkeep: Option<Arc<crate::tasks::upkeep::UpkeepOut>>,
    /// The passage of a new wait of the conductor from node S3, once the host has it.
    pub(crate) wait: Option<Arc<super::sink::WaitOut>>,
    /// The measure of the costs of the propagation, once the host has it.
    pub(crate) measure: Option<PropagationMeasure>,
    /// The measure of the saturation of the copies, once the host has it; none when the launch
    /// gives its fact.
    pub(crate) copies: Option<Arc<CopyMeasure>>,
    /// The worlds born and let go on tracks of their own, once the host has its main track
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    pub(crate) births: Option<WorldBirths>,
    /// The panics of the workers the conductor read: at each cycle, at its look at what the
    /// main track waits for, and once more at the end of the stop.
    panics: crate::tasks::upkeep::WorkerPanicWatch,
    /// The one sorter of the events of the host, taken at its birth: each lot of service sorts
    /// at its return, the conductor at rest at the end of its cycles, a run at its end, and the
    /// stop after its last look (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). `None` in the
    /// tests of the facade alone, which sort by their own.
    pub(crate) events: Option<FacadeSorter>,
    /// For the tests: the next posts and timers refused.
    #[cfg(test)]
    trial: tests::FacadeTrial,
}

impl FacadeServices {
    /// The source of a host whose host of the modules is `host`, at home; `retry_delay` the
    /// delay of the post again, in nanoseconds, which the sink of the foundation follows;
    /// `panics` the watch of the panics of the workers, counted before the waker of the host was
    /// given. The mark of the post again goes into the cell of the process.
    pub(crate) fn new(
        host: ModuleHost,
        scheduler: Arc<Scheduler>,
        recipes: Arc<RecipeCompiler>,
        task_values: Arc<TaskValues>,
        pressure: PressureTimer,
        retry_delay: Arc<AtomicU64>,
        panics: crate::tasks::upkeep::WorkerPanicWatch,
    ) -> Self {
        let board = host.board();
        let retry = Arc::new(RetryMark {
            armed: AtomicBool::new(false),
            board: Arc::clone(&board),
        });
        {
            let mut cell = RETRY.locked();
            debug_assert!(
                cell.is_none(),
                "two facades live in one process: the mark of the post again is taken"
            );
            *cell = Some(Arc::clone(&retry));
        }
        let trims = TrimService::of(&recipes.commands);
        Self {
            panics,
            board,
            host: Some(Box::new(host)),
            main: None,
            scheduler,
            compiled: Arc::new(BoundedQueue::new(ONE_PLACE)),
            compiling: None,
            graphs: Vec::with_capacity(GRAPHS_PER_TRACK),
            fates: Vec::with_capacity(GRAPHS_PER_TRACK),
            types: t3dd_command::published::<FrozenTypes>(&recipes.commands)
                .map(|types| Arc::new(types.clone())),
            reloads: Vec::new(),
            unbuilt: Vec::new(),
            worlds_seen: 0,
            task_values,
            applying: Arc::new(TaskApplying::new()),
            stopping: false,
            pressure,
            recipes,
            retry,
            retry_timer: None,
            retry_delay,
            timers_refused: 0,
            trims,
            upkeep: None,
            wait: None,
            measure: None,
            copies: None,
            births: None,
            events: None,
            #[cfg(test)]
            trial: tests::FacadeTrial::default(),
        }
    }

    /// The host of the modules, when it is at home.
    pub(crate) fn host_mut(&mut self) -> Option<&mut ModuleHost> {
        self.host.as_deref_mut()
    }

    /// The stop began: no application of `task.*` is posted any more, and the one in flight is
    /// awaited, off the frame, asleep until its job gives the state back; the reading of the
    /// pressure and the post again stopped. `played`: whether a thread plays the tasks of the
    /// service still posted — a worker of the service, or the conductor that played them all just
    /// before; when none does, the application and the pump posted are not awaited, said to the
    /// journal, since nothing would ever end them.
    pub(crate) fn stop_applying(&mut self, played: bool, help: &mut dyn FnMut() -> bool) {
        self.stopping = true;
        self.pressure.stop();
        self.stop_retry();
        if let Some(trims) = &self.trims {
            trims.asks.close();
        }
        if played {
            self.applying.stop(help);
        } else if self.applying.stop_unplayed() {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the application of task.* posted is not awaited at the stop: no thread plays the service"
            );
        }
        if self.upkeep.is_some() {
            if played {
                crate::tasks::upkeep::stop_pump(help);
            } else {
                crate::tasks::upkeep::stop_pump_unplayed();
            }
        }
    }

    /// The watch of the panics of the workers, handed over for the last look of the stop, which
    /// the common end makes once the scheduler stopped, this source let go: a panic after the
    /// last cycle — a task of the service played by the stop, posted by the stop of a module, or
    /// one that panics while the scheduler waits for its workers — asks the stop on it then, so
    /// that the exit fails for it. The watch left here counts from now: only the one handed over
    /// reads what came before, and a panic is never read by both.
    pub(crate) fn take_panic_watch(&mut self) -> crate::tasks::upkeep::WorkerPanicWatch {
        let left = crate::tasks::upkeep::WorkerPanicWatch::new(&self.scheduler);
        core::mem::replace(&mut self.panics, left)
    }

    /// The sorter of the events of the host, handed over for the end of the stop, which sorts
    /// what its last look at the panics told once this source is let go.
    pub(crate) fn take_sorter(&mut self) -> Option<HostSorter> {
        self.events.take().map(|events| events.sorter)
    }

    /// A pass of the sorter whatever the interval: at the return of a lot of service, after its
    /// last emitter, and as a run ends, what its last cycle emitted, its pass at rest perhaps not
    /// due yet. One atomic read when nothing waits.
    pub(crate) fn sort_events(&mut self) {
        if let Some(events) = self.events.as_mut() {
            events.sorter.sort(&self.recipes.commands);
        }
    }

    /// Posts the task of the pump of the scheduler, unless one is in flight or the stop began:
    /// a refusal is tried again at the next return of a lot. A rereading that ended is taken by
    /// the pump posted, or by the pump in flight; it asks a lot again only when the post was
    /// refused (`post_pump_by`).
    fn post_pump(&mut self) {
        let Some(out) = self.upkeep.as_ref().filter(|_| !self.stopping) else {
            return;
        };
        let reread = out.take_reread_wait();
        #[cfg(test)]
        let passes = if self.trial.refuse_pump() {
            crate::tasks::upkeep::post_pump_by(|| false)
        } else {
            crate::tasks::upkeep::post_pump(&self.scheduler)
        };
        #[cfg(not(test))]
        let passes = crate::tasks::upkeep::post_pump(&self.scheduler);
        if reread && !passes {
            out.reread_still_waits();
        }
    }

    /// The timer of the post again disarmed — a timer fallen disarms to nothing — and the mark
    /// taken from the cell of the process. Once is enough; again, nothing.
    fn stop_retry(&mut self) {
        if let Some(timer) = self.retry_timer.take() {
            let _ = self.scheduler.disarm_timer(timer);
        }
        let mut cell = RETRY.locked();
        if cell
            .as_ref()
            .is_some_and(|mark| Arc::ptr_eq(mark, &self.retry))
        {
            *cell = None;
        }
    }

    /// Takes the end of a compilation, when one came, at the lot of the main track, the host
    /// home: the compilation is no longer in flight; a refusal is said to the host; graphs of
    /// the main world not above the generation in force are dropped, and the graphs of a world the
    /// host no longer holds; graphs in date wait for the next lot of their track, replacing the
    /// graphs of that track that still waited, dropped; nothing to compile, nothing. `main` is the
    /// main track.
    fn take_compiled(&mut self, main: TrackId) {
        let Some(compiled) = self.compiled.pop() else {
            return;
        };
        self.compiling = None;
        let recipe = compiled.recipe;
        match compiled.end {
            CompileEnd::Refused(code) => {
                if compiled.reloads {
                    self.unbuilt.push((recipe.track().unwrap_or(main), code));
                }
                self.tell(Fate::Refused(compiled.generation, recipe, code));
            }
            CompileEnd::Graphs(graphs)
                if self
                    .host
                    .as_deref()
                    .is_some_and(|host| host.holds_world_of(recipe))
                    && !out_of_date(
                        recipe,
                        compiled.generation,
                        compiled.renews,
                        self.board.generation_in_force(),
                    ) =>
            {
                let track = recipe.track().unwrap_or(main);
                let fresh = Carried {
                    track,
                    generation: compiled.generation,
                    recipe,
                    again: false,
                    lots: 0,
                    reloads: compiled.reloads,
                    graphs: Some(graphs),
                };
                // Graphs kept or waiting are let go: the newer replace them.
                match self.graphs.iter_mut().find(|held| held.waits_on(track)) {
                    Some(older) => {
                        if older.lots > 0 {
                            // The graphs of a mode carried are let go: the board forgets them.
                            say_carried(&self.board, self.main, track, 0);
                        }
                        let dropped = core::mem::replace(older, fresh).recipe;
                        self.tell(Fate::Dropped(dropped));
                    }
                    None => self.graphs.push(fresh),
                }
            }
            // Nothing compiled — no recipe, or one out of date — or graphs out of date: the
            // host is told the recipe dropped, so that waits it held are not lost (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`);
            // with no recipe taken, the identity is the default one, which names
            // no recipe, and the host does nothing with it.
            CompileEnd::Nothing | CompileEnd::Graphs(_) => self.tell(Fate::Dropped(recipe)),
        }
    }

    /// Tells the host `fate` when it is home; kept for its return otherwise.
    fn tell(&mut self, fate: Fate) {
        match self.host.as_deref_mut() {
            Some(host) => fate.tell(host),
            None => self.fates.push(fate),
        }
    }

    /// The host is back: what it was to be told, in order; then the reloads of the types worlds
    /// wait for. A world it does not hold has no graph built: its reload is refused.
    fn tell_fates(&mut self) {
        let Some(host) = self.host.as_deref_mut() else {
            return;
        };
        for fate in self.fates.drain(..) {
            fate.tell(host);
        }
        let Some(types) = &self.types else {
            return;
        };
        for track in self.reloads.drain(..) {
            let world = (self.main != Some(track)).then_some(track);
            if !host.reload_types(world, Arc::clone(types)) {
                self.unbuilt.push((track, t3dd_ecs::codes::REKEY_REFUSED));
            }
        }
    }

    /// The host is back, and the worlds it holds changed since the facade last looked
    /// (`ModuleHost::worlds_version`): the graphs of a world it no longer holds
    /// (`ModuleHost::release_world_graph`) are dropped — its track ended —, and the room of the
    /// graphs of each world it holds is made (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). The
    /// one allocation of the graphs of a world is here, at the first return of the main lot after
    /// the world is held — the facade holds no world itself —, on the thread of the conductor,
    /// never in a step; no lot makes the lists grow after it. At rest, one comparison.
    fn follow_worlds(&mut self) {
        let Some(host) = self.host.as_deref() else {
            return;
        };
        let version = host.worlds_version();
        if version == self.worlds_seen {
            return;
        }
        self.worlds_seen = version;
        // By the world of their recipe, not its track alone: a track may be given again to
        // another world.
        self.graphs.retain(|held| host.holds_world_of(held.recipe));
        let room = host
            .worlds_held()
            .saturating_add(1)
            .saturating_mul(GRAPHS_PER_TRACK);
        // Both reserve nothing once the room is made.
        self.graphs.reserve(room.saturating_sub(self.graphs.len()));
        self.fates.reserve(room.saturating_sub(self.fates.len()));
    }

    /// Posts the compilation of the recipe node S3 built, when one waits and none is in flight,
    /// never once the stop began: its job takes the recipe, so that a post refused leaves it on
    /// the board.
    fn post_recipe(&mut self) {
        if self.stopping || self.compiling.is_some() || !self.board.take(ModuleDemand::RECIPE_READY)
        {
            return;
        }
        let job = CompileJob {
            recipes: Arc::clone(&self.recipes),
            board: Arc::clone(&self.board),
            out: Arc::clone(&self.compiled),
            #[cfg(test)]
            panics: false,
        };
        // A person waits for the graphs of the modules switched on: the waited workers.
        let posted = self.post(
            TaskTraits {
                waited: true,
                ..TaskTraits::default()
            },
            Box::new(move |_context| compile_body(job)),
        );
        match posted {
            Ok(handle) => {
                self.compiling = Some(handle);
                self.timers_refused = 0;
            }
            Err(refused) => {
                let refusal = Refusal::of(&refused);
                if refusal == Refusal::Passing {
                    self.board.raise(ModuleDemand::RECIPE_READY);
                }
                if refusal == Refusal::Final
                    && let Some(recipe) = self.board.take_recipe()
                {
                    // No worker will ever take it: the recipe goes back to the host and its
                    // graphs are said refused, for any world.
                    let fate = Fate::Refused(recipe.generation(), recipe.id(), refused.code());
                    if recipe.reloads_types()
                        && let Some(track) = recipe.id().track().or(self.main)
                    {
                        self.unbuilt.push((track, refused.code()));
                    }
                    self.board.give_recipe_back(recipe);
                    self.tell(fate);
                }
                self.after_refusal(refusal, &refused, "the compilation of a graph of steps");
            }
        }
    }

    /// Posts the preparation of the next birth of a world asked, the host home, when none is in
    /// flight, never once the stop began (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): a person waits for
    /// it, the waited workers. A post refused for a full shelf is posted again later; refused for
    /// good, the birth is said refused.
    fn post_birth(&mut self) {
        if self.stopping {
            return;
        }
        loop {
            let (Some(births), Some(host)) = (self.births.as_mut(), self.host.as_deref()) else {
                return;
            };
            let Some(job) = births.next_job(host, &self.board, &self.recipes) else {
                return;
            };
            let posted = self.post(
                TaskTraits {
                    waited: true,
                    ..TaskTraits::default()
                },
                Box::new(move |_context| job.run()),
            );
            let Err(refused) = posted else {
                return;
            };
            // The job dropped without having run posted its end, which says the birth back.
            let refusal = Refusal::of(&refused);
            let for_good = (refusal == Refusal::Final).then(|| refused.code());
            if let Some(births) = self.births.as_mut() {
                births.unposted(&self.recipes.commands, for_good);
            }
            self.after_refusal(refusal, &refused, "the preparation of a world being born");
            // Refused for good, the birth is said refused: the next one is tried, never left
            // behind it.
            if for_good.is_none() {
                return;
            }
        }
    }

    /// Posts the application of the values of `task.*` the sink deposited, at most one in flight,
    /// never once the stop began: the state taken first, then the bit.
    fn post_task_values(&mut self) {
        if self.stopping || !self.applying.begin(&self.board) {
            return;
        }
        let job = ApplyJob {
            values: Arc::clone(&self.task_values),
            control: self.scheduler.control(),
            applying: Arc::clone(&self.applying),
            board: Arc::clone(&self.board),
            topology: self.measure.as_ref().map(PropagationMeasure::follow),
            copies: self.copies.clone(),
            #[cfg(test)]
            trial: self.trial.apply.clone(),
        };
        let posted = self.post(
            // A person waits for the values of `task.*` set: the waited workers.
            TaskTraits {
                blocking: true,
                waited: true,
                ..TaskTraits::default()
            },
            Box::new(move |_context| apply_body(job)),
        );
        match posted {
            Ok(_) => self.timers_refused = 0,
            Err(refused) => {
                let refusal = Refusal::of(&refused);
                if refusal == Refusal::Passing {
                    self.board.raise(ModuleDemand::TASK_VALUES);
                }
                self.applying.state.store(IDLE, Ordering::SeqCst);
                self.after_refusal(refusal, &refused, "the values of task.*");
            }
        }
    }

    /// Posts `work` in the band of service.
    fn post(
        &mut self,
        traits: TaskTraits,
        work: Box<dyn FnOnce(&TaskContext<'_>) + Send>,
    ) -> Result<TaskHandle, TaskError> {
        #[cfg(test)]
        if self.trial.refuse_post() {
            drop(work);
            return Err(self.trial.post_refusal());
        }
        self.scheduler.spawn_boxed(Band::Service, traits, work)
    }

    /// What follows a post refused: a passing refusal posted again after
    /// `engine.post_retry_us`, without a lot; a final one said; the stop, nothing.
    fn after_refusal(&mut self, refusal: Refusal, refused: &TaskError, what: &str) {
        match refusal {
            Refusal::Passing => {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "{} was not posted, posted again later: {}",
                    what,
                    refused.to_string()
                );
                self.arm_retry();
            }
            Refusal::Final => t3dd_journal::journal!(
                error,
                crate::CHANNEL,
                "{} was not posted, and is not posted again until the next change: {}",
                what,
                refused.to_string()
            ),
            Refusal::Stopping => {}
        }
    }

    /// Arms the timer of the post again, unless one is armed: the mark says it, never its
    /// handle. A timer refused: the first of a run of refusals raises the work at once, the
    /// second waits for the next lot that comes for another reason; both said.
    fn arm_retry(&mut self) {
        // The stop disarmed the post again: none is armed after it.
        if self.stopping || self.retry.armed.swap(true, Ordering::SeqCst) {
            return;
        }
        let delay = self.retry_delay.load(Ordering::Relaxed);
        let spec = TimerSpec {
            name: "engine.post_retry",
            module: FACADE_MODULE,
            kind: &POST_RETRY,
            payload: TaskPayload::default(),
            first_due: self
                .scheduler
                .clock()
                .now()
                .saturating_add(NanoDuration(delay)),
            period: None,
            tolerance_ns: None,
        };
        #[cfg(test)]
        let armed = if self.trial.refuse_timer() {
            Err(TaskError::TimerTableFull)
        } else {
            self.scheduler.arm_timer(spec)
        };
        #[cfg(not(test))]
        let armed = self.scheduler.arm_timer(spec);
        match armed {
            Ok(timer) => self.retry_timer = Some(timer),
            Err(refused) => {
                self.retry.armed.store(false, Ordering::SeqCst);
                self.timers_refused = self.timers_refused.saturating_add(1);
                if self.timers_refused == FIRST_TIMER_REFUSED {
                    t3dd_journal::journal!(
                        warn,
                        crate::CHANNEL,
                        "the timer of the post again was refused ({}): posted again at the next lot",
                        refused.to_string()
                    );
                    self.board.raise(ModuleDemand::WORK);
                } else if self.timers_refused == SECOND_TIMER_REFUSED {
                    t3dd_journal::journal!(
                        error,
                        crate::CHANNEL,
                        t3dd_base::joined_text!(
                            "the timer of the post again was refused twice ({}): what waits is posted at the next command, fact or outcome of a preparation; the table of the timers is full, ",
                            t3dd_tasks::TaskSettings::MAX_TIMERS_NAME
                        ),
                        refused.to_string()
                    );
                }
            }
        }
    }

    /// Takes back what the lot of `bundle` left of the graphs it carried, for any track: graphs
    /// back with their mode of authority were not bound — the world still waits for its mode —,
    /// carried again as they are at each lot of the track, at the pace of the conductor, never
    /// counted as a refusal, the board told of each carry; otherwise a part still there was refused
    /// at its binding, carried again once, then said failed; an installation refused is a failure.
    /// Graphs left behind newer graphs of the track are dropped. Those of the types of a reload
    /// the world refused are gone: the host is told that the reload is over. Those of types no lot
    /// gave the world, refused for good, end the reload: its world is told at its next lot, as it
    /// is of a refusal a lot brought back unsaid.
    fn graphs_back(&mut self, bundle: &mut ServiceBundle) {
        let track = bundle.track;
        let mut at = None;
        let mut newer = false;
        for (index, held) in self.graphs.iter().enumerate() {
            if held.out_on(track) {
                at = Some(index);
            }
            newer |= held.waits_on(track);
        }
        let Some(at) = at else {
            if let Some(unsaid) = bundle.types_refused.take() {
                self.unbuilt.push((track, unsaid));
            }
            return;
        };
        if bundle.types_refused.take().is_some() {
            let Carried {
                generation, recipe, ..
            } = self.graphs.swap_remove(at);
            self.tell(Fate::TypesRefused(generation, recipe));
            return;
        }
        let refused_install = bundle.step_graph_refused.take().map(|refused| refused.code);
        let left = bundle.graphs.take().filter(|graphs| !graphs.is_empty());
        let unkeyed = left.as_deref().is_some_and(|graphs| graphs.types.is_some());
        let held = &mut self.graphs[at];
        let (generation, recipe) = (held.generation, held.recipe);
        let keyed = !unkeyed && core::mem::take(&mut held.reloads);
        let fate = match (refused_install, left) {
            (Some(code), _) => Some(Fate::Refused(generation, recipe, code)),
            (None, None) => None,
            (None, Some(_)) if newer => Some(Fate::Dropped(recipe)),
            (None, Some(left)) if left.authority.is_some() => {
                held.lots = held.lots.saturating_add(1);
                say_carried(&self.board, self.main, track, held.lots);
                held.graphs = Some(left);
                None
            }
            (None, Some(_)) if held.again => {
                Some(Fate::Refused(generation, recipe, BINDING_REFUSED))
            }
            (None, Some(left)) => {
                held.again = true;
                held.graphs = Some(left);
                None
            }
        };
        if held.graphs.is_none() {
            self.graphs.swap_remove(at);
        }
        if unkeyed && let Some(Fate::Refused(.., code)) = &fate {
            self.unbuilt.push((track, *code));
        }
        if keyed {
            self.tell(Fate::TypesInForce(recipe));
        }
        if let Some(fate) = fate {
            self.tell(fate);
        }
    }
}

/// The code a set of graphs refused at its binding twice is said failed with: the scheduler
/// refused what the lot asked.
const BINDING_REFUSED: ErrorCode = t3dd_frame::conductor::codes::SCHEDULER_REFUSED;

/// Fixed (structure): the lots in a row that may come back without the trim they carried — failed
/// or refused before it — before it is answered as lost.
const TRIM_LOTS_LOST: u32 = 8;

/// The trims asked of the host, served one at a time, so that each gets the answer of its own
/// scope.
struct TrimService {
    asks: Arc<TrimAsks>,
    serving: Option<ServedTrim>,
}

/// The trim the lots serve.
struct ServedTrim {
    ticket: Arc<TrimTicket>,
    /// What the lots that served it gave back so far, each lot once.
    report: TrimReport,
    /// The lots in a row that came back without it.
    lost: u32,
}

impl TrimService {
    /// The trims `commands` publishes, whose jobs it wakes.
    fn of(commands: &Arc<Registry>) -> Option<Self> {
        let asks = Arc::clone(t3dd_command::published::<Arc<TrimAsks>>(commands)?);
        asks.follow_registry(commands);
        Some(Self {
            asks,
            serving: None,
        })
    }

    /// Whether a trim is in service or waits: what a lot that trims is asked for. Atomic reads.
    fn asked(&self) -> bool {
        self.serving.is_some() || self.asks.waits()
    }

    /// The trim a lot that trims carries: the one in service, else the next that waits; none
    /// when nobody asked one.
    fn carry(&mut self) -> Option<Box<LotTrim>> {
        if self.serving.is_none() {
            self.serving = self.asks.next().map(|ticket| ServedTrim {
                ticket,
                report: TrimReport::new(),
                lost: 0,
            });
        }
        let served = self.serving.as_ref()?;
        Some(Box::new(LotTrim::new(served.ticket.scope())))
    }

    /// A lot of the main track came back with `trim`: its bytes are added, the ticket answered
    /// when it is done, and the demand raised again while a trim goes on or waits.
    fn back(&mut self, trim: Option<Box<LotTrim>>, commands: &Registry, board: &ModuleBoard) {
        if let Some(trim) = trim
            && let Some(mut served) = self.serving.take()
        {
            served.report.add_given_back(trim.report());
            served.lost = if trim.served() { 0 } else { served.lost + 1 };
            if trim.finished() {
                let outcome = TrimOutcome::Done {
                    report: served.report,
                    world: true,
                };
                self.asks.finish(commands, &served.ticket, outcome);
            } else if served.lost >= TRIM_LOTS_LOST {
                self.asks
                    .finish(commands, &served.ticket, TrimOutcome::Lost);
            } else {
                self.serving = Some(served);
            }
        }
        if self.asked() {
            board.raise(ModuleDemand::TRIM_LEFT);
        }
    }
}

impl ServiceSource for FacadeServices {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        // Graphs kept after a binding refused ask a lot; those kept for a mode of authority go
        // when the conductor tries the track again, never in a loop.
        let mut demand = if self.graphs.iter().any(|held| held.asks_a_lot(track)) {
            ServiceDemand::GRAPHS
        } else {
            ServiceDemand::NONE
        };
        if self.unbuilt.iter().any(|(unbuilt, _)| *unbuilt == track) {
            demand = demand.with(ServiceDemand::GRAPHS);
        }
        // The work a node of the program has for this track: one atomic load per node.
        for node in &self.recipes.service_nodes {
            if node.pending(track) {
                demand = demand.with(node.demand());
            }
        }
        if self.main != Some(track) {
            return demand;
        }
        // Reached at each cycle the main track is home, at play as at rest — a panic wakes the
        // conductor asleep —: a panic of a worker is read here, one atomic load when none came,
        // and stops the engine under `task.panic.on_system = stop` (decision of the maintainer
        // of 2026-12-10: the conductor reads it; the pump of the service may never run under a
        // load).
        self.panics.look(&self.recipes.commands, &self.scheduler);
        let word = self.board.demand();
        if word.contains(ModuleDemand::WORK) {
            demand = demand.with(ServiceDemand::MODULES);
        }
        if word.contains(ModuleDemand::FACTS)
            || self.pressure.out().facts_waiting()
            || self
                .upkeep
                .as_ref()
                .is_some_and(|out| out.facts_waiting() || out.reread_waits())
        {
            demand = demand.with(ServiceDemand::FACTS);
        }
        // The bit only wakes: lowered before the trims asked are read, so that one asked meanwhile
        // raises it again, and that no lot trims for a bit left without a trim.
        if word.contains(ModuleDemand::TRIM_LEFT) {
            self.board.take(ModuleDemand::TRIM_LEFT);
        }
        if self.trims.as_ref().is_some_and(TrimService::asked) {
            demand = demand.with(ServiceDemand::TRIM);
        }
        // The end of a compilation, of any world, is taken by the lot of the main track.
        if word.contains(ModuleDemand::COMPILED) {
            demand = demand.with(ServiceDemand::GRAPHS);
        }
        // A track asked born or removed, or a birth prepared: carried by the lot of the main
        // track.
        if word.contains(ModuleDemand::TRACKS) {
            demand = demand.with(ServiceDemand::TRACKS);
        }
        demand
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        let mut bundle = ServiceBundle::new(track, demand);
        let main = self.main == Some(track);
        // A compilation that ended, of any world, is taken by the lot of the main track, the
        // host home, first, so that graphs kept never hold it back: in date, it replaces them —
        // it was posted after them, never of an older generation.
        if main && self.board.take(ModuleDemand::COMPILED) {
            self.take_compiled(track);
        }
        // The lot of a track carries the graphs that wait for it.
        if let Some(held) = self.graphs.iter_mut().find(|held| held.waits_on(track)) {
            bundle.graphs = held.graphs.take();
        }
        // A reload whose graphs could not be built: said to the world, no graph brought by it.
        if bundle.graphs.is_none()
            && let Some(at) = self
                .unbuilt
                .iter()
                .position(|(unbuilt, _)| *unbuilt == track)
        {
            bundle.types_refused = Some(self.unbuilt.swap_remove(at).1);
        }
        if !main {
            // A track other than the main one never takes the host.
            return bundle;
        }
        // The tracks asked born or removed travel with it, to node S2 and to the conductor.
        if let Some(births) = self.births.as_mut() {
            births.take(&self.board, &self.recipes.commands, &mut bundle);
        }
        if demand.contains(ServiceDemand::TRIM)
            && let Some(trims) = self.trims.as_mut()
        {
            bundle.trim = trims.carry();
        }
        // The host leaves: lent until the return that takes it back. Only the main track takes
        // it.
        bundle.load = self.host.take().map(|host| {
            self.board.lend(true);
            host as Box<dyn core::any::Any + Send>
        });
        bundle
    }

    fn give_back(&mut self, mut bundle: ServiceBundle) {
        let host_back = match bundle
            .load
            .take()
            .and_then(|load| load.downcast::<ModuleHost>().ok())
        {
            Some(host) => {
                self.host = Some(host);
                true
            }
            None => false,
        };
        // The graphs carried by the lot of this track, whatever its world; their fate, said
        // while the host is lent, waits for the return of the main lot.
        let main_back = self.main == Some(bundle.track);
        self.graphs_back(&mut bundle);
        if main_back
            && !host_back
            && let Some(births) = self.births.as_mut()
        {
            births.back_without_host(&self.recipes.commands, &mut bundle);
        }
        if host_back {
            self.tell_fates();
            if let (Some(births), Some(host)) = (self.births.as_mut(), self.host.as_deref_mut()) {
                births.back(host, &self.recipes.commands, &mut bundle);
            }
            self.follow_worlds();
            self.post_birth();
        }
        self.post_recipe();
        self.post_task_values();
        if !self.stopping {
            self.pressure.follow(false);
            if main_back && let Some(measure) = &self.measure {
                measure.post_due(&self.scheduler);
            }
            if main_back && let Some(copies) = &self.copies {
                copies.post_due(&self.scheduler);
            }
        }
        // Before the end of the loan: a trim that goes on, that waits, or that the pressure asks
        // now, is read by the cycle that follows this return. Atomic reads when none is asked.
        if main_back && let Some(trims) = self.trims.as_mut() {
            trims.back(bundle.trim.take(), &self.recipes.commands, &self.board);
            if !self.stopping {
                trims.asks.follow_pressure(&self.recipes.commands);
            }
        }
        // At the very end of the return of the main lot: a bit raised from now on wakes the
        // conductor, one raised before is read by the cycle that follows this return — the host
        // back or not, so that a lot that lost it never leaves the wakes silenced. The return of
        // a lot of another track keeps the loan.
        if host_back {
            self.post_pump();
        }
        if main_back {
            self.board.lend(false);
        }
        // After the last emitter of the lot — its nodes, the fates told, the births taken —: what
        // it emitted is numbered at its return, and its readers woken. The pump just posted emits
        // from a worker, which wakes the conductor for a pass at rest.
        self.sort_events();
    }

    fn settings_entries(&mut self, track: TrackId, entries: &mut Vec<SettingsEntry>) {
        let out = self.pressure.out();
        let pump = self
            .upkeep
            .as_ref()
            .is_some_and(|upkeep| upkeep.facts_waiting());
        let copies = self.copies.as_ref().filter(|copies| copies.fact_waiting());
        if self.main != Some(track)
            || !(self.board.facts_pending() || out.facts_waiting() || pump || copies.is_some())
        {
            return;
        }
        let mut facts = FactSet::new();
        self.board.take_facts(&mut facts);
        out.take_facts(&mut facts);
        if let Some(upkeep) = &self.upkeep {
            upkeep.take_facts(&mut facts);
        }
        if let Some(copies) = copies {
            copies.take_fact(&mut facts);
        }
        entries.push(SettingsEntry::Facts(facts));
    }

    fn authority_waits(&mut self, track: TrackId, mode: AuthorityCheck) {
        if self.main == Some(track) {
            self.board.authority_waits(mode);
        }
    }

    fn types_wait(&mut self, track: TrackId) -> bool {
        if self.types.is_none() {
            return false;
        }
        // The lot of the main track that says it is not given back yet: the host is told at its
        // return; at once when it is home.
        self.reloads.push(track);
        self.tell_fates();
        true
    }

    fn step_graph_installed(&mut self, track: TrackId) {
        // The graphs its lot carried, else those kept for a mode, installed again; never new
        // graphs that wait for a lot and were never bound.
        let held = self
            .graphs
            .iter()
            .find(|held| held.out_on(track))
            .or_else(|| {
                self.graphs
                    .iter()
                    .find(|held| held.kept_for_a_mode_on(track))
            });
        if let Some(held) = held {
            let fate = Fate::InForce(held.generation, held.recipe);
            self.tell(fate);
        }
    }

    fn track_removed(&mut self, track: TrackId) {
        self.reloads.retain(|waiting| *waiting != track);
        self.unbuilt.retain(|(unbuilt, _)| *unbuilt != track);
        if let Some(births) = self.births.as_mut() {
            births.removed(self.host.as_deref_mut(), &self.recipes.commands, track);
        }
    }

    fn wait_change(&mut self) -> Option<WaitChange> {
        self.wait.as_deref().and_then(super::sink::WaitOut::take)
    }

    fn tracks_limit(&mut self, limit: usize) {
        if let (Some(births), Some(limit)) =
            (self.births.as_ref(), core::num::NonZeroUsize::new(limit))
        {
            births.tracks_limit(limit);
        }
    }

    fn wait_refused(&mut self) {
        if let Some(out) = self.wait.as_deref() {
            out.refuse();
        }
    }

    fn propagation_costs(&mut self) -> Option<t3dd_ecs::spatial::PropagationCosts> {
        self.measure.as_ref().and_then(PropagationMeasure::take)
    }

    fn at_cycle_end(&mut self, now: Nanos) -> Option<Nanos> {
        let events = self.events.as_mut()?;
        let commands = &self.recipes.commands;
        // One atomic read when no event waits: what a cycle that emitted nothing pays.
        match events.sorter.sort_at_rest(commands, || now) {
            RestPass::Idle => None,
            RestPass::Waiting(due) => Some(due),
            // What another thread emitted during the pass waits for the end of its interval.
            RestPass::Sorted => events.sorter.next_at_rest(commands),
        }
    }

    fn before_wait(&mut self, until: Option<Nanos>, a_return_wakes: bool) -> Option<Nanos> {
        let FacadeSorter { sorter, rest } = self.events.as_mut()?;
        let commands = &self.recipes.commands;
        let clock = rest.clock;
        let interval = || commands.event_sort_interval();
        // The wait said first, then the mark read: an emitter that raised it after this read
        // reads the wait, and wakes the conductor if it must (`ConductorRest`).
        let active = sorter.active_until(|| clock.now());
        let bound = rest.waits(until, (a_return_wakes, active), interval);
        // What a task the conductor played on its own thread emitted, which woke nobody, is
        // seen here: sorted here when its pass is due, never a cycle asked for it, so that a
        // wait that comes back with no cycle between (the drain of the stop) never turns empty.
        match sorter.sort_at_rest(commands, || clock.now()) {
            RestPass::Idle => bound,
            RestPass::Waiting(due) => Some(bound.map_or(due, |bound| bound.min(due))),
            // The interval of this pass runs from now: the wait said again with it.
            RestPass::Sorted => {
                let active = sorter.active_until(|| clock.now());
                rest.waits(until, (a_return_wakes, active), interval)
            }
        }
    }

    fn after_wait(&mut self) {
        if let Some(events) = self.events.as_ref() {
            events.rest.awake();
        }
    }

    fn run_failed(&mut self, owner: RunOwner, outcome: RunOutcome) {
        // The main track's runs, and the images of every stage of this host: a panic of the
        // image is never swallowed.
        if let RunOwner::Track(track) = owner
            && self.main != Some(track)
        {
            return;
        }
        if let Some((source, words)) = panic_that_stops(outcome) {
            stop_on_panic(&self.recipes.commands, source, words);
        }
    }
}

/// The source and the words of `engine.stopped_on_panic` for a run of the main track, or of an
/// image of a stage, that failed on a panic (`task.node_panicked`): a node of the template
/// always, a system only under `task.panic.on_system = stop` (under `suspend`, a system that
/// panics is suspended, and the run does not fail for it). `None` for any other end.
fn panic_that_stops(outcome: RunOutcome) -> Option<(PanicSource, [u64; PANIC_WORDS])> {
    let RunOutcome::Failed { node, origin, code } = outcome else {
        return None;
    };
    if code != t3dd_tasks::graph_codes::NODE_PANICKED {
        return None;
    }
    let (source, of) = match origin {
        NodeOrigin::Template => (PanicSource::TemplateNode, PANIC_OF_THE_ENGINE),
        NodeOrigin::System => (PanicSource::System, PANIC_OF_THE_APPLICATION),
    };
    let name = name_head(node);
    Some((source, [name, 0, of, 0]))
}

impl Drop for FacadeServices {
    fn drop(&mut self) {
        self.stop_retry();
        if self.upkeep.is_some() {
            // Dropped without its stop: no conductor to play the task in flight, awaited asleep.
            crate::tasks::upkeep::stop_pump(&mut || false);
        }
    }
}

#[cfg(test)]
mod tests {
    //! The tests run one at a time: the mark of the post again is one per process, as the
    //! reader of the pressure; each takes the lock of the tests of the hosts first.
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::{Arc, Condvar, Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    use t3dd_base::sync::{CondvarThroughPoison, MutexThroughPoison};
    use t3dd_base::test_support::{
        Lift, TEST_PAUSE, TEST_WAIT_LIMIT, TestFolder, held_until, until_within,
    };
    use t3dd_base::{HostKind, NanoDuration, Nanos, TrackId};
    use t3dd_ecs::settings::EcsAuthoritySettings;
    use t3dd_ecs::{AuthorityCheck, World};
    use t3dd_frame::conductor::{
        OutputId, RunOwner, ServiceBundle, ServiceDemand, ServiceSource, WaitChange, WaitMethod,
        WakeHandle,
    };
    use t3dd_frame::settings::{FrameWaitHelperSettings, FrameWaitSettings};
    use t3dd_frame::step::OwnedStepTarget;
    use t3dd_journal::IdleWakerHold;
    use t3dd_module::{ModuleDemand, ModuleHost, ServeLent, ServeReport, ServiceContext};
    use t3dd_settings::commands::SettingsService;
    use t3dd_settings::{
        Address, EntryValue, FactSet, FactValue, SettingType, SettingValue, SettingsEntry, Source,
        TrackName, VersionOut,
    };
    use t3dd_tasks::SchedulerConfig;

    use super::super::births::{WorldBirths, code_head};
    use super::super::pressure::PressureTimer;
    use super::super::sink::{CoreSink, TaskValues, WaitFollow, WaitOut, post_retry_ns};
    use super::super::start::pass_counts;
    use super::super::tests::{
        answer, answer_of, commands_of, engine_of, launch_in, run_a_little, started_parts,
    };
    use super::super::world::{
        WorldFacts, main_rate, main_rules, main_types, main_world, world_declarations,
    };
    use super::TrimAsks;
    use super::{
        ApplyJob, BINDING_REFUSED, CompileEnd, CompileJob, FacadeServices, FacadeSorter, Fate,
        IDLE, NodeOrigin, RecipeCompiler, RunOutcome, TRIM_LOTS_LOST, apply_body, compile_body,
    };
    use crate::boot::ConductorLaunch;
    use crate::engine_commands::tracks::TrackAsks;
    use crate::engine_commands::tracks::codes::{TRACK_NAME_TAKEN, TRACK_NAMES_FULL};
    use crate::engine_commands::{PANICS_READ_AT_MOST, wait_until};
    use crate::events::HostSorter;
    use crate::service_only::test_host::ONE_AT_A_TIME;
    use t3dd_frame::service::TrackBirth;

    impl FacadeServices {
        /// The graphs the lot of `track` carries: their generation, and the lots that carried
        /// them back with their mode of authority.
        fn carried(&self, track: TrackId) -> Option<(u64, u32)> {
            self.graphs
                .iter()
                .find(|held| held.out_on(track))
                .map(|held| (held.generation, held.lots))
        }

        /// Whether graphs of `track` are kept, or wait, for its next lot.
        fn kept(&self, track: TrackId) -> bool {
            self.graphs.iter().any(|held| held.waits_on(track))
        }

        /// The generation of graphs said installed while the host was lent, kept for its
        /// return.
        fn in_force_told(&self) -> Option<u64> {
            self.fates.iter().find_map(|fate| match fate {
                Fate::InForce(generation, _) => Some(*generation),
                _ => None,
            })
        }
    }

    /// Fixed (test): how long a wake or a bit that should not come is waited for.
    const NO_WAKE_WAIT: Duration = Duration::from_millis(50);
    /// Fixed (test): the margin past the delay of the post again within which the work is
    /// raised.
    const MARGIN: Duration = Duration::from_secs(1);
    /// Fixed (test): the delay of the post again a test writes first, in microseconds.
    const SHORT_RETRY_US: u64 = 1_000;
    /// Fixed (test): the delay a test writes then, the highest of the setting, in microseconds.
    const LONG_RETRY_US: u64 = 1_000_000;
    /// Fixed (test): how long a delay of a second is seen not to end.
    const HALF_SECOND: Duration = Duration::from_millis(500);
    /// Fixed (test): another track.
    const OTHER: TrackId = TrackId::from_raw(1);
    /// Fixed (test): the first output stage.
    const STAGE: OutputId = OutputId::from_raw(0);
    /// Fixed (test): the returns of lots that warm the facade before the one measured.
    const WARM_RETURNS: u32 = 2;

    /// What the tests make the facade refuse: the next posts, the next timers.
    #[derive(Default)]
    pub(super) struct FacadeTrial {
        pub(super) posts_refused: u32,
        pub(super) timers_refused: u32,
        pub(super) pumps_refused: u32,
        /// The posts refused are refused for good (no worker can take them), not for a shelf
        /// full.
        pub(super) posts_final: bool,
        pub(super) apply: Option<Arc<ApplyTrial>>,
    }

    impl FacadeTrial {
        pub(super) fn refuse_post(&mut self) -> bool {
            take_one(&mut self.posts_refused)
        }

        /// The refusal of a post refused.
        pub(super) fn post_refusal(&self) -> t3dd_tasks::TaskError {
            if self.posts_final {
                t3dd_tasks::TaskError::BlockingWithoutWorker
            } else {
                t3dd_tasks::TaskError::QueueFull
            }
        }

        pub(super) fn refuse_pump(&mut self) -> bool {
            take_one(&mut self.pumps_refused)
        }

        pub(super) fn refuse_timer(&mut self) -> bool {
            take_one(&mut self.timers_refused)
        }
    }

    /// Whether `left` still counts a refusal: one is then taken from it.
    fn take_one(left: &mut u32) -> bool {
        let refuse = *left > 0;
        *left = left.saturating_sub(1);
        refuse
    }

    /// What replaces the application of `task.*` in a test: it counts, notes the name of the
    /// thread of each application, may hold the first application until the test lets it go,
    /// may deposit values once the second is applied, and may panic.
    #[derive(Default)]
    pub(super) struct ApplyTrial {
        applied: AtomicU32,
        threads: Mutex<Vec<String>>,
        held: Mutex<bool>,
        let_go: Condvar,
        /// Deposited at the stop between the state given back and the bit read again, once the
        /// second values are applied.
        third: Option<(Arc<TaskValues>, Arc<t3dd_module::ModuleBoard>)>,
        third_done: AtomicBool,
        panics: bool,
    }

    impl ApplyTrial {
        pub(super) fn apply(&self, _config: &SchedulerConfig) {
            assert!(!self.panics, "the trial application panics");
            self.threads
                .locked()
                .push(std::thread::current().name().unwrap_or("").to_owned());
            let applied = self.applied.fetch_add(1, Ordering::SeqCst) + 1;
            if applied == 1 {
                let mut held = self.held.locked();
                while *held {
                    held = self.let_go.wait_locked(held);
                }
            }
        }

        pub(super) fn between(&self) {
            if self.applied.load(Ordering::SeqCst) == 2
                && let Some((values, board)) = &self.third
                && !self.third_done.swap(true, Ordering::SeqCst)
            {
                values_deposited(values, board);
            }
        }

        fn applied(&self) -> u32 {
            self.applied.load(Ordering::SeqCst)
        }

        /// Waits until a first application ran, within the margin.
        fn first_applied(&self) {
            wait_until(
                || self.applied() >= 1,
                "an application of the values",
                MARGIN,
            );
        }

        fn let_go(&self) {
            *self.held.locked() = false;
            self.let_go.notify_all();
        }
    }

    /// Values of `task.*` deposited in `values`, the bit that asks their application raised on
    /// `board`, as the handler of a setting of `task.*` does.
    fn values_deposited(values: &TaskValues, board: &t3dd_module::ModuleBoard) {
        values.put(SchedulerConfig::default());
        board.raise(ModuleDemand::TASK_VALUES);
    }

    /// A thread that counts its wakes: the conductor of a test.
    struct WakeCounter {
        handle: WakeHandle,
        wakes: Arc<AtomicU64>,
        done: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl WakeCounter {
        fn start() -> Self {
            let wakes = Arc::new(AtomicU64::new(0));
            let done = Arc::new(AtomicBool::new(false));
            let (sender, handle) = std::sync::mpsc::channel();
            let thread = {
                let wakes = Arc::clone(&wakes);
                let done = Arc::clone(&done);
                std::thread::spawn(move || {
                    drop(sender.send(WakeHandle::of_current_thread()));
                    loop {
                        std::thread::park();
                        if done.load(Ordering::SeqCst) {
                            return;
                        }
                        wakes.fetch_add(1, Ordering::SeqCst);
                    }
                })
            };
            let Ok(handle) = handle.recv() else {
                panic!("the counting thread gave its handle");
            };
            Self {
                handle,
                wakes,
                done,
                thread: Some(thread),
            }
        }

        /// The wakes counted once `at_least` came, or once the wait for them passed.
        fn wakes(&self, at_least: u64) -> u64 {
            let wait = if at_least == 0 { NO_WAKE_WAIT } else { MARGIN };
            let mut wakes = 0;
            let _came = until_within(wait, TEST_PAUSE, &mut || {
                wakes = self.wakes.load(Ordering::SeqCst);
                at_least > 0 && wakes >= at_least
            });
            wakes
        }
    }

    impl Drop for WakeCounter {
        fn drop(&mut self) {
            self.done.store(true, Ordering::SeqCst);
            self.handle.wake();
            if let Some(thread) = self.thread.take() {
                drop(thread.join());
            }
        }
    }

    /// The facade of a host with a conductor, without its conductor: the parts of the common
    /// start, the main world and the recipe of the launch, the board waking a thread that counts.
    /// Its fields drop in their order, the lock of the tests last.
    struct Harness {
        services: FacadeServices,
        sink: CoreSink,
        settings: SettingsService,
        world: World,
        /// The thread of the test, attached as the conductor is: the scheduler serves its
        /// band of service once a conductor is attached.
        _conductor: t3dd_tasks::AttachedThread,
        counter: WakeCounter,
        _folder: TestFolder,
        _journal_wake: IdleWakerHold,
        _alone: MutexGuard<'static, ()>,
    }

    /// Waits until the band of service of `scheduler` serves a task: its workers may be busy
    /// at their birth; the timings of a test start once they serve.
    fn serves_its_band(scheduler: &t3dd_tasks::Scheduler) {
        let served = Arc::new(AtomicBool::new(false));
        let mark = Arc::clone(&served);
        let posted = scheduler.spawn_boxed(
            t3dd_tasks::Band::Service,
            t3dd_tasks::TaskTraits::default(),
            Box::new(move |_context| mark.store(true, Ordering::SeqCst)),
        );
        assert!(posted.is_ok(), "a task of service is posted");
        wait_until(
            || served.load(Ordering::SeqCst),
            "the band of service serves",
            TEST_WAIT_LIMIT,
        );
    }

    fn harness() -> Harness {
        // The workers of service at the class `standard`: the tests read the logic of the
        // facade, which a machine loaded by other work must not starve at the lowest class.
        harness_with("\"task.service_class\" = \"standard\"\n")
    }

    /// The same, the values of the project file of the harness `values`.
    fn harness_with(values: &str) -> Harness {
        harness_of(values, &[])
    }

    /// The same, the modules `present` in the host.
    fn harness_of(
        values: &str,
        present: &'static [&'static t3dd_module::PresentModule],
    ) -> Harness {
        harness_launched(values, present, true)
    }

    /// The same, the recipe of the launch made only when `launched`: without it, the host builds
    /// no graph and holds no world.
    fn harness_launched(
        values: &str,
        present: &'static [&'static t3dd_module::PresentModule],
        launched: bool,
    ) -> Harness {
        let alone = ONE_AT_A_TIME.locked();
        let folder = TestFolder::new("t3dd-facade");
        let launch = launch_in(
            folder.path(),
            Some(&format!(
                "format = \"t3dd.settings.v1\"\n[values]\n{values}"
            )),
        );
        let conductor = ConductorLaunch {
            present,
            ..super::super::conductor_without_modules()
        };
        let parts = started_parts(&launch, &conductor);
        let crate::boot::StartParts {
            commands,
            service,
            scheduler,
            socle,
            pressure,
            memory_values,
            topology,
            resolution_ns,
            journal_wake,
            modules,
            energy,
            ..
        } = parts;
        let Some(mut host) = modules else {
            panic!("the host of the modules is born");
        };
        // What a preparation asked in play needs, as the start of the facade gives it: the
        // scheduler that posts it, and the registry of the commands it reads. No module on.
        let given = t3dd_module::test_support::PrepareGiven {
            facts: &FactSet::new(),
            settings: &[],
            clock: t3dd_base::MonotonicClock::start(),
        };
        t3dd_module::test_support::prepare(&mut host, &scheduler, &commands, &given, &|_| false)
            .unwrap_or_else(|error| panic!("the host is prepared: {}", crate::error_text(&error)));
        let board = host.board();
        let counter = WakeCounter::start();
        board.set_wake(counter.handle.clone());
        let pressure = PressureTimer::start(
            pressure,
            memory_values,
            socle.memory_facts.allowed_bytes,
            counter.handle.clone(),
            Arc::clone(&scheduler),
        );
        let registry = service.registry();
        let rate = main_rate(registry);
        let types = main_types(&world_declarations(Some(&host)), &host)
            .unwrap_or_else(|error| panic!("{error:?}"));
        let rules = main_rules(
            registry,
            &WorldFacts {
                topology: &topology,
                memory_budget_bytes: memory_values.budget_bytes,
                rate,
            },
        );
        let world = main_world(&types, &rules).unwrap_or_else(|error| panic!("{error:?}"));
        scheduler.set_target_frame_period(super::super::step_period(rate));
        let target = OwnedStepTarget {
            world: world.id(),
            types: Arc::new(types),
            authority: AuthorityCheck::Off,
            settings: pass_counts(&host, registry),
        };
        if launched {
            let recipe = host
                .launch_recipe(target, registry.set_count())
                .unwrap_or_else(|error| panic!("{error:?}"));
            let generation = recipe.generation();
            board.give_recipe_back(recipe);
            host.graphs_in_force(generation);
        }
        let recipes = Arc::new(RecipeCompiler {
            compiler: scheduler.graph_compiler(),
            commands: Arc::clone(&commands),
            cases: core::num::NonZeroU32::MIN,
            // The board of the outputs a conductor of the facade would make: woken by the counter of
            // the test, its stages and consumers none.
            outputs: t3dd_frame::conductor::OutputBoard::new(
                counter.handle.clone(),
                scheduler.clock(),
                0,
                &t3dd_frame::settings::OutputBoardSettings::default(),
            ),
            service_nodes: Vec::new(),
        });
        let task_values = Arc::new(TaskValues::new());
        let wait_out = Arc::new(WaitOut::new());
        let post_retry = Arc::new(AtomicU64::new(post_retry_ns(registry)));
        // Counted before the waker of the host is given, as the start does.
        let panics = crate::tasks::upkeep::WorkerPanicWatch::new(&scheduler);
        let upkeep = crate::tasks::upkeep::start_pump(crate::tasks::upkeep::PumpParts {
            commands: &commands,
            scheduler: &scheduler,
            settings: registry,
            topology,
            resolution_ns,
            board: Arc::clone(&board),
            wake: counter.handle.clone(),
            frame_units: Some(scheduler.control().frame_worker_units()),
            given: FactSet::new(),
        });
        let sink = CoreSink {
            copies: None,
            socle,
            commands,
            board,
            task_values: Arc::clone(&task_values),
            resolution_ns,
            journal_file: Arc::new(crate::run::journal_file::JournalFile::new(
                false,
                &scheduler,
                service.registry(),
            )),
            pressure: Arc::clone(pressure.out()),
            post_retry: Arc::clone(&post_retry),
            stop_limit: Arc::new(AtomicU64::new(0)),
            energy,
            upkeep: Arc::clone(&upkeep),
            wait: WaitFollow::new(
                WaitChange {
                    wait: crate::settings::resolved::<FrameWaitSettings>(
                        service.registry(),
                        FrameWaitSettings::DECL,
                    ),
                    helpers: FrameWaitHelperSettings::default(),
                },
                Arc::clone(&wait_out),
            ),
            followed: None,
        };
        let mut services = FacadeServices::new(
            host,
            scheduler,
            recipes,
            task_values,
            pressure,
            post_retry,
            panics,
        );
        services.main = Some(TrackId::MAIN);
        services.upkeep = Some(upkeep);
        services.wait = Some(wait_out);
        serves_its_band(&services.scheduler);
        let conductor_thread = services
            .scheduler
            .attach_current_thread(
                t3dd_tasks::AttachedRole::Conductor,
                t3dd_tasks::CoreOccupancy::Sleeping,
            )
            .unwrap_or_else(|error| panic!("the thread of the test is attached: {error}"));
        Harness {
            services,
            sink,
            settings: service,
            world,
            _conductor: conductor_thread,
            counter,
            _folder: folder,
            _journal_wake: journal_wake,
            _alone: alone,
        }
    }

    impl Harness {
        fn board(&self) -> Arc<t3dd_module::ModuleBoard> {
            Arc::clone(&self.services.board)
        }

        /// Values of `task.*` deposited, their application asked (`values_deposited`).
        fn values_deposited(&self) {
            values_deposited(&self.services.task_values, &self.services.board);
        }

        /// The application of `task.*` replaced by `trial`, then values deposited.
        fn applied_by(&mut self, trial: &Arc<ApplyTrial>) {
            self.services.trial.apply = Some(Arc::clone(trial));
            self.values_deposited();
        }

        /// The return of a lot of the main track that did not take the host.
        fn lot_back(&mut self) {
            self.services
                .give_back(ServiceBundle::new(TrackId::MAIN, ServiceDemand::NONE));
        }

        /// Node S3 builds a recipe for the mode of authority `mode`, posted on the board.
        fn recipe_for(&mut self, mode: AuthorityCheck) {
            let board = self.board();
            board.authority_waits(mode);
            let _report = self.serve_main(false);
            assert!(
                board.demand().contains(ModuleDemand::RECIPE_READY),
                "node S3 posted a recipe"
            );
        }

        /// Waits until `bits` are up on the board, within the delay of the post again and the
        /// margin; whether they came.
        fn raised(&self, bits: ModuleDemand, within: Duration) -> bool {
            until_within(within, TEST_PAUSE, &mut || {
                self.services.board.demand().contains(bits)
            })
        }

        /// The delay of the post again and the margin.
        fn retry_margin(&self) -> Duration {
            Duration::from_nanos(self.services.retry_delay.load(Ordering::Relaxed)) + MARGIN
        }

        /// The compilation in flight ended, its recipe taken: its end taken by the lot of the
        /// main track that takes the host, which comes back at once; the compilation no longer
        /// in flight. Whether it carried graphs.
        fn compilation_ended(&mut self) -> bool {
            assert!(
                self.raised(ModuleDemand::COMPILED, MARGIN),
                "the compilation ended"
            );
            assert!(
                !self
                    .services
                    .board
                    .demand()
                    .contains(ModuleDemand::RECIPE_READY),
                "its recipe was taken"
            );
            let mut bundle = self.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
            let graphs = bundle.graphs.take().is_some();
            self.services.give_back(bundle);
            assert!(
                self.services.compiling.is_none(),
                "no compilation in flight"
            );
            graphs
        }

        /// Writes `engine.post_retry_us` at `us` by the session, and tells the sink of the
        /// foundation of the sets the pass changed, as node S3 does.
        fn write_post_retry(&mut self, us: u64) {
            let changed = self.pass(t3dd_settings::test_support::named_write(
                Source::Session,
                crate::settings::foundation::EngineSettings::POST_RETRY_US_NAME,
                EntryValue::Value(SettingValue::Unsigned(us)),
            ));
            assert!(changed, "the write changed a set");
        }

        /// New facts of the machine, the system `os`, as node S3 does.
        fn facts(&mut self, os: &str) {
            let _changed = self.pass(SettingsEntry::Facts(FactSet::new().with(
                t3dd_settings::fact_names::OS,
                FactValue::Text(Box::from(os)),
            )));
        }

        /// A pass of `entry`, whose changed sets the sink of the foundation is told of, as node
        /// S3 does: whether it changed one.
        fn pass(&mut self, entry: SettingsEntry) -> bool {
            let registry = self.settings.registry_mut();
            let mut out = VersionOut::new();
            let _applied = registry.apply_entry(1, entry, &mut out);
            let _version = registry.close_pass(&mut out);
            if out.changed_sets.is_empty() {
                return false;
            }
            t3dd_module::CoreSettingsSink::sets_changed(
                &mut self.sink,
                &out.changed_sets,
                registry,
            );
            true
        }
    }

    impl Harness {
        /// What `module.status` says, through the registry of the host.
        fn module_status(&self) -> serde_json::Value {
            let Some(mut value) = answer(
                &self.sink.commands,
                t3dd_module::commands::ModuleStatusCommand::NAME,
                "{}",
            ) else {
                panic!("module.status answers at once, in JSON");
            };
            value["result"].take()
        }

        /// A number `module.status` gives, written as a number or as text.
        fn status_count(&self, field: &str) -> u64 {
            let status = self.module_status();
            status[field]
                .as_u64()
                .or_else(|| status[field].as_str().and_then(|text| text.parse().ok()))
                .unwrap_or_else(|| panic!("module.status gives {field}: {status}"))
        }

        /// The graphs of a recipe for the mode of authority `remote`, compiled and taken by a
        /// lot of the main track, which carries them with the host: the lot and the generation.
        fn graphs_carried(&mut self) -> (ServiceBundle, u64) {
            self.recipe_for(AuthorityCheck::Remote);
            self.lot_back();
            assert!(
                self.raised(ModuleDemand::COMPILED, MARGIN),
                "the compilation ended"
            );
            let bundle = self.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
            assert!(bundle.graphs.is_some(), "the lot carries graphs");
            let Some(generation) = self
                .services
                .carried(TrackId::MAIN)
                .map(|(generation, _)| generation)
            else {
                panic!("the facade knows the graphs carried");
            };
            (bundle, generation)
        }
    }

    /// Fixed (test): the length of a page of `command.list` the tests write.
    const LIST_LIMIT: usize = 2;

    /// An engine without a module started on a folder of its own, its main track never at rest;
    /// its folder, removed when dropped. Taken with the lock of the tests.
    fn engine_alone(name: &str) -> (super::super::LocalEngine, TestFolder) {
        engine_with(name, &[IN_PLAY])
    }

    /// Fixed (test): the argument that keeps the main track of an engine of a test in play.
    const IN_PLAY: &str = "--set=frame.idle.sleep=false";

    /// An engine without a module started on a folder of its own with the arguments `more`;
    /// its folder, removed when dropped. Taken with the lock of the tests.
    fn engine_with(name: &str, more: &[&str]) -> (super::super::LocalEngine, TestFolder) {
        let folder = TestFolder::new(&format!("t3dd-facade-{name}"));
        let mut launch = launch_in(folder.path(), None);
        launch
            .arguments
            .extend(more.iter().map(|argument| (*argument).to_owned()));
        (engine_of(&launch), folder)
    }

    /// The commands of a page of `command.list`, called by a person granted every class.
    fn page_length(commands: &t3dd_command::Registry) -> Option<usize> {
        answer(commands, t3dd_command::COMMAND_LIST, "{}")?["result"]["commands"]
            .as_array()
            .map(Vec::len)
    }

    /// Writes `command.list_limit` at `LIST_LIMIT` by a person: the call waits for its boundary.
    fn write_list_limit(commands: &t3dd_command::Registry) {
        let _waits = answer(
            commands,
            t3dd_settings::commands::commands::SetCommand::NAME,
            &format!(
                r#"{{"name":"{}","value":"{LIST_LIMIT}"}}"#,
                crate::settings::command::CommandSettings::LIST_LIMIT_NAME
            ),
        );
    }

    /// Runs `engine` by short runs until a page of `command.list` holds `LIST_LIMIT` commands:
    /// whether it came within `TEST_WAIT_LIMIT`.
    fn runs_until_the_limit(engine: &mut super::super::LocalEngine) -> bool {
        let commands = commands_of(engine);
        // A short run between two looks, kept in the fact waited for.
        until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            let reached = page_length(&commands) == Some(LIST_LIMIT);
            if !reached {
                run_a_little(engine);
            }
            reached
        })
    }

    /// A node of the program whose work waits when told so.
    struct WaitingNode(AtomicBool);

    /// Its task: never played here, the question alone is tried.
    struct NoTask;

    impl t3dd_tasks::ExclusiveTask for NoTask {
        fn run(
            &self,
            _context: &t3dd_tasks::TaskContext<'_>,
            _input: &mut dyn t3dd_tasks::RunInput,
        ) -> Result<t3dd_tasks::ExclusiveOutcome, t3dd_tasks::TaskFault> {
            Ok(t3dd_tasks::ExclusiveOutcome::Continue)
        }
    }

    impl t3dd_frame::service::ServiceNode for WaitingNode {
        fn place(&self) -> t3dd_frame::service::ServicePlace {
            t3dd_frame::service::ServicePlace::BeforeTrim(0)
        }

        fn name(&self) -> &'static str {
            "test.waiting"
        }

        fn owner(&self) -> t3dd_base::ModuleName {
            t3dd_base::ModuleName("test")
        }

        fn task(&self) -> Box<dyn t3dd_tasks::ExclusiveTask> {
            Box::new(NoTask)
        }

        fn demand(&self) -> ServiceDemand {
            ServiceDemand::SCENE
        }

        fn pending(&self, track: TrackId) -> bool {
            track == TrackId::MAIN && self.0.load(Ordering::Acquire)
        }
    }

    /// The work that waits for a node of the program asks a lot for its track by itself, without
    /// the demand of a module; nothing waiting, and for another track, it asks none.
    #[test]
    fn the_work_of_a_node_of_the_program_asks_its_lot() {
        let mut facade = harness();
        let node = Arc::new(WaitingNode(AtomicBool::new(false)));
        Arc::get_mut(&mut facade.services.recipes)
            .unwrap_or_else(|| panic!("no compilation holds the recipes yet"))
            .service_nodes
            .push(Arc::clone(&node) as Arc<dyn t3dd_frame::service::ServiceNode>);
        let asked = |facade: &Harness, track| {
            facade
                .services
                .pending(track)
                .contains(ServiceDemand::SCENE)
        };
        assert!(!asked(&facade, TrackId::MAIN));
        node.0.store(true, Ordering::Release);
        assert!(asked(&facade, TrackId::MAIN));
        assert!(!asked(&facade, TrackId::from_raw(7)));
    }

    /// A host with a conductor and no module applies a setting of the foundation written in
    /// play, by the one path of the foundation, node S3 of the main track handing it to the sink
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the page of `command.list` follows
    /// `command.list_limit`.
    #[test]
    fn the_facade_without_modules_applies_a_core_setting() {
        let _alone = ONE_AT_A_TIME.locked();
        let (mut engine, _folder) = engine_alone("core-setting");
        write_list_limit(&commands_of(&engine));
        let applied = runs_until_the_limit(&mut engine);
        let _report = engine.stop();
        assert!(applied, "the setting of the foundation took effect");
    }

    /// Lots of the main track that come without the host lose no set: node S3 takes the sets
    /// changed meanwhile and notes them missed; the first lot that carries the host again tells
    /// the foundation all its sets, and the setting written meanwhile takes effect (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`),
    /// played by real lots of the conductor.
    #[test]
    fn a_facade_lot_without_the_host_loses_no_set() {
        let _alone = ONE_AT_A_TIME.locked();
        let (mut engine, _folder) = engine_alone("without-host");
        let commands = commands_of(&engine);
        let before = page_length(&commands);
        let Some(host) = engine
            .running
            .as_mut()
            .and_then(|running| running.services.host.take())
        else {
            panic!("the host of the modules is at home");
        };
        write_list_limit(&commands);
        for _ in 0..4 {
            run_a_little(&mut engine);
        }
        let missed = page_length(&commands);
        if let Some(running) = engine.running.as_mut() {
            running.services.host = Some(host);
            // A lot of the main track to carry it: the work of the modules asks one.
            running.services.board.raise(ModuleDemand::WORK);
        }
        let applied = runs_until_the_limit(&mut engine);
        let _report = engine.stop();
        assert_eq!(missed, before, "without the host, the setting waits");
        assert!(applied, "the host back, the set missed is told");
    }

    /// A binding refused at node S6 — the mode set, the graphs still there — is carried again by
    /// the next lot of the main track, which asks for it, once; refused again, the generation is
    /// said failed to the host (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_refused_binding_is_carried_again_once() {
        let mut harness = harness();
        let (mut bundle, generation) = harness.graphs_carried();
        let refused_back = |bundle: &mut ServiceBundle| {
            if let Some(graphs) = bundle.graphs.as_deref_mut() {
                graphs.authority = None;
            }
        };
        refused_back(&mut bundle);
        harness.services.give_back(bundle);
        assert!(
            harness
                .services
                .pending(TrackId::MAIN)
                .contains(ServiceDemand::GRAPHS),
            "the graphs refused ask the next lot"
        );
        assert_eq!(
            harness.status_count("refused_generation"),
            0,
            "not yet failed"
        );
        let mut again = harness.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
        assert!(again.graphs.is_some(), "carried again");
        refused_back(&mut again);
        harness.services.give_back(again);
        assert!(
            !harness.services.kept(TrackId::MAIN),
            "carried again once only"
        );
        assert_eq!(
            harness.status_count("refused_generation"),
            generation,
            "refused twice: the generation failed"
        );
    }

    /// An installation the scheduler refused (`ServiceBundle::step_graph_refused`, outside a
    /// mode of authority) fails the generation at the return of the lot, with its code: the
    /// starts that wait for it fail (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_refused_installation_fails_its_starts() {
        let mut harness = harness();
        let (mut bundle, generation) = harness.graphs_carried();
        bundle.graphs = None;
        let code = t3dd_frame::conductor::codes::SCHEDULER_REFUSED;
        bundle.step_graph_refused = Some(t3dd_base::EngineError::new(
            code,
            t3dd_base::message!("the installation of the test is refused"),
        ));
        harness.services.give_back(bundle);
        assert!(
            !harness.services.kept(TrackId::MAIN),
            "nothing carried again"
        );
        let status = harness.module_status();
        assert_eq!(
            harness.status_count("refused_generation"),
            generation,
            "{status}"
        );
        // The code by the head of its hash: the registry of the harness lists no code.
        assert_eq!(
            harness.status_count("refused_code_head"),
            code_head(Some(code)),
            "{status}"
        );
    }

    /// Graphs that come back with their mode of authority — the world still bound to the graph
    /// before — are not refused: carried again as they are, without a lot asked by the facade
    /// (the conductor tries the track again at its pace), never counted as a refusal, the board
    /// told of each carry (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn graphs_back_with_their_mode_are_carried_again_uncounted() {
        let mut harness = harness();
        let (bundle, _generation) = harness.graphs_carried();
        harness.services.give_back(bundle);
        for lots in 1..=2 {
            assert!(
                !harness
                    .services
                    .pending(TrackId::MAIN)
                    .contains(ServiceDemand::GRAPHS),
                "the graphs of a mode ask no lot themselves"
            );
            assert_eq!(harness.status_count("authority_lots"), lots);
            let again = harness.services.take(TrackId::MAIN, ServiceDemand::NONE);
            assert!(again.graphs.is_some(), "carried again as they are");
            harness.services.give_back(again);
        }
        assert_eq!(
            harness.status_count("refused_generation"),
            0,
            "never counted as a refusal"
        );
        assert!(harness.services.kept(TrackId::MAIN), "still carried");
    }

    /// Graphs of a mode of authority kept never hold back a compilation that ends after them:
    /// the next lot of the main track takes the new graphs, the compilation is no longer in
    /// flight and its bit is down, so that no lot is asked for it again at each cycle.
    #[test]
    fn a_new_compilation_replaces_the_graphs_of_a_mode_kept() {
        let mut harness = harness();
        let (bundle, generation) = harness.graphs_carried();
        harness.services.give_back(bundle);
        assert!(
            harness.services.kept(TrackId::MAIN),
            "the graphs of the mode are kept"
        );
        // The world now waits for another mode: node S3 builds its recipe.
        harness.recipe_for(AuthorityCheck::Off);
        harness.lot_back();
        assert!(
            harness.raised(ModuleDemand::COMPILED, MARGIN),
            "the new compilation ended"
        );
        let mut next = harness.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
        assert!(next.graphs.take().is_some(), "the lot carries graphs");
        assert!(
            harness
                .services
                .carried(TrackId::MAIN)
                .is_some_and(|(carried, lots)| carried >= generation && lots == 0),
            "the new graphs, not the ones kept"
        );
        assert!(
            !harness.services.kept(TrackId::MAIN),
            "the graphs kept let go"
        );
        assert!(
            harness.services.compiling.is_none(),
            "the compilation is no longer in flight"
        );
        assert!(
            !harness
                .services
                .board
                .demand()
                .contains(ModuleDemand::COMPILED),
            "its bit is down"
        );
        harness.services.give_back(next);
    }

    /// Graphs of a mode of authority carried again come in force once a lot binds them and the
    /// conductor installs their graph of steps: the generation in force is theirs (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_retried_authority_graph_comes_in_force_when_installed() {
        let mut harness = harness();
        let (bundle, generation) = harness.graphs_carried();
        harness.services.give_back(bundle);
        let mut again = harness.services.take(TrackId::MAIN, ServiceDemand::NONE);
        // Bound by node S6 this time, then installed by the conductor while the host is lent.
        again.graphs = None;
        harness.services.step_graph_installed(TrackId::MAIN);
        harness.services.give_back(again);
        assert!(
            !harness.services.kept(TrackId::MAIN),
            "nothing left to carry"
        );
        assert_eq!(
            harness.services.board.generation_in_force(),
            generation,
            "the generation of the graphs retried in force"
        );
    }

    /// A track other than the main one runs no system of a module (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
    /// its lots of service carry neither the host nor the graphs the modules compiled, and
    /// the facade asks nothing for it; the main track takes them.
    #[test]
    fn a_second_track_runs_no_module_system() {
        let mut harness = harness();
        harness.recipe_for(AuthorityCheck::Remote);
        harness.lot_back();
        assert!(
            harness.raised(ModuleDemand::COMPILED, MARGIN),
            "the compilation ended"
        );
        assert_eq!(
            harness.services.pending(OTHER),
            ServiceDemand::NONE,
            "nothing asked for another track"
        );
        let other = harness.services.take(OTHER, ServiceDemand::GRAPHS);
        assert!(other.graphs.is_none(), "no graph of the modules");
        assert!(other.load.is_none(), "no host of the modules");
        harness.services.give_back(other);
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
        assert!(main.graphs.is_some(), "the main track takes them");
        harness.services.give_back(main);
    }

    impl Harness {
        /// A lot of the settings of the main track at the instant `at`, up to node S3: node S1
        /// applies what waited, then `write` when given, the pass closed; node S3 served, lent
        /// the service. Its report.
        fn settings_lot(&mut self, at: u64, write: Option<SettingsEntry>) -> ServeReport {
            let commands = Arc::clone(&self.sink.commands);
            self.settings.begin_lot(Nanos(at), &commands);
            self.settings.apply_waiting();
            if let Some(write) = write {
                let _written = self.settings.apply(0, write);
            }
            let _version = self.settings.close_pass(&commands);
            self.serve_main(true)
        }

        /// Node S3 served on the main track, lent the service of the settings with
        /// `lend_settings`. Its report.
        fn serve_main(&mut self, lend_settings: bool) -> ServeReport {
            let Some(host) = self.services.host_mut() else {
                panic!("the host is at home");
            };
            let mut ctx = ServiceContext::main(&mut self.world);
            host.serve(
                &mut ctx,
                ServeLent {
                    settings: lend_settings.then_some(&mut self.settings),
                    budget: None,
                },
            )
        }

        /// The value of the mode of authority that runs in the world of `track`.
        fn running_mode(&self, track: TrackId) -> Option<SettingValue> {
            let registry = self.settings.registry();
            let name = EcsAuthoritySettings::CHECK.name();
            let key = t3dd_settings::test_support::setting_key(registry.decl_index(), name);
            registry
                .running(key, Address::Track(TrackName::Id(track)))
                .cloned()
        }

        /// The world of `OTHER` held by the host, the mode `written` written to its track at
        /// the lot of the settings of the instant 1, and the return of the main lot that posts
        /// the compilation of its recipe, waited until it ends.
        fn world_compiled(&mut self, written: AuthorityCheck) {
            self.world_written(written, 1);
            self.lot_back();
            assert!(
                self.raised(ModuleDemand::COMPILED, MARGIN),
                "the compilation of the world ended"
            );
        }

        /// The mode `written` written to the track of the world of `OTHER` at the lot of the
        /// settings of the instant `at`, the world held at the first: its recipe built.
        fn world_written(&mut self, written: AuthorityCheck, at: u64) {
            if !self
                .services
                .host
                .as_deref()
                .is_some_and(|host| host.holds_world_graph(OTHER))
            {
                self.hold_other();
            }
            let write = t3dd_settings::test_support::session_write(
                EcsAuthoritySettings::CHECK,
                Address::Track(TrackName::Id(OTHER)),
                written.to_value(),
            );
            let report = self.settings_lot(at, Some(write));
            assert_eq!(report.world_recipes_built, 1, "{report:?}");
        }

        /// The world of `OTHER` born on its track and held by the host.
        fn hold_other(&mut self) {
            let _copies = self.settings.registry_mut().track_born(OTHER, None, None);
            // A world of its own, born on its own track: never the main world.
            let other = main_world(self.world.types(), self.world.rules())
                .unwrap_or_else(|error| panic!("{error:?}"));
            let target = OwnedStepTarget {
                world: other.id(),
                types: Arc::new(self.world.types().clone()),
                authority: AuthorityCheck::Off,
                settings: match self.services.host.as_deref() {
                    Some(host) => pass_counts(host, self.settings.registry()),
                    None => panic!("the host is at home"),
                },
            };
            if let Some(host) = self.services.host_mut()
                && let Err(error) = host.hold_world_graph(OTHER, target)
            {
                panic!("the world is held: {}", crate::error_text(&error));
            }
        }
    }

    /// The graph of steps of a world other than the main one the host holds (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
    /// its recipe, built at node S3 for a mode written to its track, is
    /// compiled at the return of the main lot; the end is taken by the main lot, which the bit
    /// asks; its graphs go to the lot of their track alone, never to a third; their
    /// installation, said while the host is lent, reaches the host at the return of the main
    /// lot, and the mode written runs in that world once node S3 says it reloaded.
    #[test]
    fn a_world_recipe_is_carried_to_its_track() {
        let mut harness = harness();
        let third = TrackId::from_raw(2);
        let written = AuthorityCheck::Remote;
        harness.world_compiled(written);
        assert!(
            harness
                .services
                .pending(TrackId::MAIN)
                .contains(ServiceDemand::GRAPHS),
            "the main lot takes the end"
        );
        assert_eq!(harness.services.pending(OTHER), ServiceDemand::NONE);
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
        assert!(main.graphs.is_none(), "no graph of the main world");
        assert_eq!(harness.services.pending(third), ServiceDemand::NONE);
        let nothing = harness.services.take(third, ServiceDemand::GRAPHS);
        assert!(nothing.graphs.is_none(), "nothing for a third track");
        harness.services.give_back(nothing);
        assert_eq!(harness.services.pending(OTHER), ServiceDemand::GRAPHS);
        let mut other = harness.services.take(OTHER, ServiceDemand::GRAPHS);
        assert!(other.load.is_none(), "no host of the modules");
        let graphs = other.graphs.take();
        assert_eq!(
            graphs.as_ref().and_then(|graphs| graphs.authority),
            Some(written),
            "the graphs of the world carry its mode"
        );
        assert!(graphs.is_some_and(|graphs| graphs.step.is_some() && graphs.service.is_none()));
        // Installed while the host is lent: told at the return of the main lot.
        harness.services.step_graph_installed(OTHER);
        harness.services.give_back(other);
        assert_eq!(harness.services.pending(OTHER), ServiceDemand::NONE);
        harness.services.give_back(main);
        assert_eq!(
            harness.running_mode(OTHER),
            Some(AuthorityCheck::Off.to_value())
        );
        // Node S3 says it reloaded; node S1 of the next lot makes the mode run.
        let _said = harness.settings_lot(2, None);
        let _applied = harness.settings_lot(3, None);
        assert_eq!(harness.running_mode(OTHER), Some(written.to_value()));
    }

    /// A recipe of a world refused for good by the scheduler (no worker can take it) goes back to
    /// the host and its graphs are said refused, as for the main world: it is posted once, never
    /// again at each lot, and the host builds the next recipe of that world from it at the next
    /// change (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Before, it stayed in the facade and
    /// was posted again at each lot, refused each time, the value waiting for ever.
    #[test]
    fn a_recipe_refused_for_good_goes_back_to_the_host() {
        let mut harness = harness();
        harness.services.trial.posts_final = true;
        harness.services.trial.posts_refused = 10;
        harness.world_written(AuthorityCheck::Remote, 1);
        for _ in 0..3 {
            harness.lot_back();
        }
        assert_eq!(harness.services.trial.posts_refused, 9, "posted once");
        // The next change builds the world again, from the recipe given back.
        harness.services.trial.posts_refused = 0;
        harness.world_written(AuthorityCheck::Off, 2);
        harness.lot_back();
        assert!(
            harness.raised(ModuleDemand::COMPILED, MARGIN),
            "the next recipe is compiled"
        );
    }

    /// The graphs of a world the host lets go — its track ended — are dropped by the facade at the
    /// return of the main lot, never carried (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_world_let_go_loses_its_graphs() {
        let mut harness = harness();
        harness.world_compiled(AuthorityCheck::Remote);
        let mut main = harness.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
        assert_eq!(harness.services.pending(OTHER), ServiceDemand::GRAPHS);
        let Some(host) = main
            .load
            .as_mut()
            .and_then(|load| load.downcast_mut::<ModuleHost>())
        else {
            panic!("the host leaves with the main lot");
        };
        host.release_world_graph(OTHER);
        harness.services.give_back(main);
        assert_eq!(
            harness.services.pending(OTHER),
            ServiceDemand::NONE,
            "nothing carried to a track whose world is let go"
        );
        assert!(!harness.services.kept(OTHER));
    }

    /// A graph of steps said installed on a track whose lot carried none — the conductor
    /// installing a graph it kept — is never taken for new graphs that wait for that track and
    /// were never bound: only graphs kept for a mode may be installed again
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn an_installation_without_a_carry_never_takes_new_graphs() {
        let mut harness = harness();
        harness.world_compiled(AuthorityCheck::Remote);
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
        assert!(
            harness.services.kept(OTHER),
            "new graphs wait for the track"
        );
        harness.services.step_graph_installed(OTHER);
        assert_eq!(
            harness.services.in_force_told(),
            None,
            "graphs never carried are not in force"
        );
        harness.services.give_back(main);
    }

    /// The system of the module of the test `graphed`: it shapes the graphs of the step, so that
    /// its switch-on waits for them; never built, the graphs being never compiled here.
    static GRAPHED_SYSTEM: t3dd_ecs::SystemDecl =
        t3dd_ecs::test_support::system_by_hand(("graphed.system", "graphed"), false, None, None);

    /// Whether the preparation of `graphed` waits for the test to let it end.
    static GRAPHED_HELD: AtomicBool = AtomicBool::new(false);

    /// A module of the tests that declares one system, prepared once the test lets it, that does
    /// nothing.
    struct Graphed;

    impl t3dd_module::ModuleDefinition for Graphed {
        fn declare(&self) -> Result<t3dd_module::ModuleDeclarations, t3dd_base::EngineError> {
            let mut declared = t3dd_module::ModuleDeclarations::new();
            declared.system(&GRAPHED_SYSTEM);
            Ok(declared)
        }

        fn prepare(
            &self,
            _context: &mut t3dd_module::PrepareContext<'_>,
        ) -> Result<Box<dyn t3dd_module::PreparedModule>, t3dd_base::EngineError> {
            // Bounded: a test that fails before it lets go never holds the worker for ever.
            let _let_go = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                !GRAPHED_HELD.load(Ordering::SeqCst)
            });
            Ok(Box::new(Graphed))
        }
    }

    impl t3dd_module::PreparedModule for Graphed {
        t3dd_module::installs_as_is!();
    }

    impl t3dd_module::RunningModule for Graphed {
        t3dd_module::trims_nothing!();

        t3dd_module::stops_nothing!();
    }

    static GRAPHED: Graphed = Graphed;
    static P_GRAPHED: t3dd_module::PresentModule = t3dd_module::PresentModule {
        initial_state: t3dd_module::InitialState {
            development: false,
            shipped: false,
        },
        ..t3dd_module::PresentModule::new(
            t3dd_base::ModuleName("graphed"),
            &[],
            t3dd_base::HostSet::of(&[HostKind::Game]),
            &GRAPHED,
        )
    };
    static WITH_GRAPHED: [&t3dd_module::PresentModule; 1] = [&P_GRAPHED];

    /// The changed promise of the main world (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, decision
    /// of the maintainer of 2026-12-10): a module switched on waits for the graphs of a recipe
    /// the scheduler then refuses for good; the recipe is posted once, never again at each lot,
    /// the switch-on fails, the refusal is said with its code, and another set is wanted. Before,
    /// the recipe stayed on the board, never posted again, and the switch-on waited for ever. The
    /// recipe is built while the module is still prepared in the background: refused before that
    /// preparation ends, the module is off once it ends, never before.
    #[test]
    fn a_switch_on_fails_when_its_recipe_is_refused_for_good() {
        for held in [false, true] {
            switch_on_refused_for_good(held);
        }
    }

    /// The test above, the preparation of the module ended after the refusal when `held`.
    fn switch_on_refused_for_good(held: bool) {
        GRAPHED_HELD.store(held, Ordering::SeqCst);
        let mut harness = harness_of("\"task.service_class\" = \"standard\"\n", &WITH_GRAPHED);
        let board = harness.board();
        let wanted = board.wanted_generation();
        let switch = t3dd_module::Switch {
            sense: t3dd_module::SwitchSense::On,
            admin: true,
            invocation: 1,
        };
        drop(board.request("graphed", switch));
        // Node S3 prepares the module, then builds the recipe of the set with it.
        // A lot of the settings between two looks, kept in the fact waited for.
        let mut at = 1;
        assert!(
            until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                let built = board.demand().contains(ModuleDemand::RECIPE_READY);
                if !built {
                    let _report = harness.settings_lot(at, None);
                    at += 1;
                }
                built
            }),
            "the recipe of the set is built"
        );
        assert!(
            board.wanted_generation() > wanted,
            "the set with the module"
        );
        let with = board.wanted_generation();
        harness.services.trial.posts_final = true;
        harness.services.trial.posts_refused = 10;
        for _ in 0..3 {
            harness.lot_back();
        }
        assert_eq!(harness.services.trial.posts_refused, 9, "posted once");
        let code = t3dd_base::HasErrorCode::code(&t3dd_tasks::TaskError::BlockingWithoutWorker);
        assert_eq!(
            harness.status_count("refused_code_head"),
            code_head(Some(code)),
            "the refusal said with its code"
        );
        if held {
            let _report = harness.settings_lot(at, None);
            at += 1;
            assert_eq!(
                board.state_of("graphed"),
                Some(t3dd_module::ModuleState::Stopping),
                "failed, its preparation running"
            );
            GRAPHED_HELD.store(false, Ordering::SeqCst);
        }
        assert!(
            until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                let _report = harness.settings_lot(at, None);
                at += 1;
                board.state_of("graphed") == Some(t3dd_module::ModuleState::Off)
            }),
            "the switch-on failed"
        );
        assert!(board.wanted_generation() > with, "another set is wanted");
    }

    /// The graphs of a world that come back from the lot of its track with their mode of
    /// authority — the world, still bound to its graph before, refused the mode — are kept and
    /// carried again at the next lot of that track, without asking one (the conductor tries the
    /// track again, never in a loop), and never said refused; once installed, the mode written
    /// runs in that world (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn world_graphs_back_with_their_mode_are_carried_again() {
        let mut harness = harness();
        let written = AuthorityCheck::Remote;
        harness.world_compiled(written);
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
        for lot in 0..2 {
            let other = harness.services.take(OTHER, ServiceDemand::GRAPHS);
            assert!(
                other
                    .graphs
                    .as_ref()
                    .is_some_and(|graphs| graphs.authority == Some(written)),
                "lot {lot}: the lot of the world carries its graphs"
            );
            // Back as they went: unbound, with their mode.
            harness.services.give_back(other);
            assert_eq!(
                harness.services.pending(OTHER),
                ServiceDemand::NONE,
                "lot {lot}: graphs kept for a mode ask no lot"
            );
        }
        let mut other = harness.services.take(OTHER, ServiceDemand::GRAPHS);
        assert!(other.graphs.take().is_some(), "carried a third time");
        harness.services.step_graph_installed(OTHER);
        harness.services.give_back(other);
        harness.services.give_back(main);
        let _said = harness.settings_lot(2, None);
        let _applied = harness.settings_lot(3, None);
        assert_eq!(harness.running_mode(OTHER), Some(written.to_value()));
    }

    /// No value of `task.*` is applied during the stop (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the
    /// stop awaits the application in flight, and no application is posted once it began.
    #[test]
    fn task_settings_never_apply_during_stop() {
        let mut harness = harness();
        let trial = Arc::new(ApplyTrial {
            held: Mutex::new(true),
            ..ApplyTrial::default()
        });
        harness.applied_by(&trial);
        harness.lot_back();
        trial.first_applied();
        assert_eq!(trial.applied(), 1, "an application in flight, held");
        // The stop, on its own thread: it waits for the application in flight.
        let applying = Arc::clone(&harness.services.applying);
        let stopped = Arc::new(AtomicBool::new(false));
        let done = Arc::clone(&stopped);
        let stopper = std::thread::spawn(move || {
            applying.stop(&mut || false);
            done.store(true, Ordering::SeqCst);
        });
        std::thread::sleep(NO_WAKE_WAIT);
        assert!(
            !stopped.load(Ordering::SeqCst),
            "the stop awaits the application in flight"
        );
        trial.let_go();
        assert!(stopper.join().is_ok(), "the stop ended");
        assert!(stopped.load(Ordering::SeqCst));
        harness.services.stop_applying(true, &mut || false);
        // Values deposited after the stop began: never applied.
        harness.values_deposited();
        harness.lot_back();
        std::thread::sleep(NO_WAKE_WAIT);
        assert_eq!(trial.applied(), 1, "nothing applied during the stop");
    }

    /// The return of a lot of another track, which does not carry the host, keeps the loan: a
    /// bit raised then wakes nobody; the return of the lot of the main track ends it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_lot_of_another_track_keeps_the_host_lent() {
        let mut harness = harness();
        let board = harness.board();
        let bundle = harness.services.take(TrackId::MAIN, ServiceDemand::NONE);
        assert!(bundle.load.is_some(), "the host leaves with the lot");
        harness
            .services
            .give_back(ServiceBundle::new(OTHER, ServiceDemand::NONE));
        let before = harness.counter.wakes(0);
        board.raise(ModuleDemand::WORK);
        assert_eq!(
            harness.counter.wakes(0),
            before,
            "a bit raised while the host is lent woke"
        );
        harness.services.give_back(bundle);
        assert!(board.take(ModuleDemand::WORK));
        board.raise(ModuleDemand::WORK);
        // At least: the pump the return posted may wake the conductor for its facts too.
        assert!(
            harness.counter.wakes(before + 1) > before,
            "a bit raised once the host is back wakes"
        );
    }

    /// A lot of the main track that comes back without the host — its load lost — ends the loan
    /// all the same: a bit raised after it wakes the conductor, never silenced for good.
    #[test]
    fn a_main_lot_back_without_the_host_ends_the_loan() {
        let mut harness = harness();
        let board = harness.board();
        let mut bundle = harness.services.take(TrackId::MAIN, ServiceDemand::NONE);
        assert!(
            bundle.load.take().is_some(),
            "the host leaves with the lot, then is lost"
        );
        harness.services.give_back(bundle);
        let _was_up = board.take(ModuleDemand::WORK);
        let before = harness.counter.wakes(0);
        board.raise(ModuleDemand::WORK);
        assert!(
            harness.counter.wakes(before + 1) > before,
            "a bit raised after the main lot came back without the host wakes"
        );
    }

    /// The lot of another track that comes back while the main lot carries graphs leaves them to
    /// the main track: their installation, said while the host is lent, is kept for the return
    /// of the main lot, and a return of another track does not take it.
    #[test]
    fn a_lot_of_another_track_keeps_the_graphs_carried() {
        let mut harness = harness();
        harness.recipe_for(AuthorityCheck::Remote);
        harness.lot_back();
        assert!(
            harness.raised(ModuleDemand::COMPILED, MARGIN),
            "the compilation ended"
        );
        let mut bundle = harness.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
        assert!(bundle.graphs.take().is_some(), "the lot carries graphs");
        let Some(carried) = harness
            .services
            .carried(TrackId::MAIN)
            .map(|(generation, _)| generation)
        else {
            panic!("the facade knows the graphs carried");
        };
        harness
            .services
            .give_back(ServiceBundle::new(OTHER, ServiceDemand::NONE));
        assert_eq!(
            harness
                .services
                .carried(TrackId::MAIN)
                .map(|(generation, _)| generation),
            Some(carried),
            "the return of another track left the graphs carried by the main lot"
        );
        harness.services.step_graph_installed(TrackId::MAIN);
        harness
            .services
            .give_back(ServiceBundle::new(OTHER, ServiceDemand::NONE));
        assert_eq!(
            harness.services.in_force_told(),
            Some(carried),
            "the installation waits for the main lot"
        );
        harness.services.give_back(bundle);
        assert_eq!(
            harness.services.in_force_told(),
            None,
            "said to the host at its return"
        );
        assert!(
            harness.services.carried(TrackId::MAIN).is_none(),
            "taken back by the main lot"
        );
    }

    /// Values of `task.*` deposited while an application runs are applied by the same job: the
    /// second while the first is held, the facade's return finding the state taken; the third at
    /// the stop between the state given back and the bit read again. The state ends at rest, the
    /// bit down (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_task_value_set_during_an_application_is_applied() {
        let mut harness = harness();
        let board = harness.board();
        let values = Arc::clone(&harness.services.task_values);
        let trial = Arc::new(ApplyTrial {
            held: Mutex::new(true),
            third: Some((Arc::clone(&values), Arc::clone(&board))),
            ..ApplyTrial::default()
        });
        harness.applied_by(&trial);
        harness.lot_back();
        trial.first_applied();
        assert_eq!(trial.applied(), 1, "the first values are applied, held");
        // The second, during the application: the return of a lot finds the state taken.
        harness.values_deposited();
        harness.lot_back();
        trial.let_go();
        wait_until(
            || {
                trial.applied() >= 3
                    && harness.services.applying.state.load(Ordering::SeqCst) == IDLE
            },
            "the second and the third values applied, the state at rest",
            MARGIN,
        );
        assert_eq!(trial.applied(), 3, "the second and the third applied");
        assert_eq!(
            harness.services.applying.state.load(Ordering::SeqCst),
            IDLE,
            "the state at rest"
        );
        assert!(
            !board.demand().contains(ModuleDemand::TASK_VALUES),
            "the bit down"
        );
    }

    /// The application of the values of `task.*` is played by the waited worker, while the one
    /// worker of service is held (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the
    /// name of its thread, noted in its body, is the waited worker's. Fault posed: the
    /// application posted without the mark `waited` — it waits for the worker of service held,
    /// never applied.
    #[test]
    fn the_application_of_task_values_runs_on_the_waited_worker() {
        let mut harness = harness_with(
            "\"task.service_class\" = \"economy\"\n\"task.service_workers\" = 1\n\"task.waited_workers\" = 1\n",
        );
        let held = Arc::new(AtomicBool::new(false));
        let freed = Arc::new(AtomicBool::new(false));
        let (holding, release) = (Arc::clone(&held), Arc::clone(&freed));
        // The service let go as the guard falls, at its place below or as the test unwinds.
        let freeing = Lift::releasing(&freed);
        let posted = harness.services.scheduler.spawn_boxed(
            t3dd_tasks::Band::Service,
            t3dd_tasks::TaskTraits::default(),
            Box::new(move |_context| {
                holding.store(true, Ordering::SeqCst);
                // Let go by the guard of the test; held across several steps of the test in a row
                // (the worker seen held, the lot back, the values applied), at most the bound of
                // a whole test, as a last resort: never by itself before the test saw what it
                // must.
                held_until(&release);
            }),
        );
        assert!(posted.is_ok(), "the task that holds the service is posted");
        wait_until(
            || held.load(Ordering::SeqCst),
            "the worker of service held",
            TEST_WAIT_LIMIT,
        );
        let trial = Arc::new(ApplyTrial::default());
        harness.applied_by(&trial);
        harness.lot_back();
        let _applied = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || trial.applied() >= 1);
        drop(freeing);
        assert!(
            held.load(Ordering::SeqCst),
            "the worker of service was held"
        );
        let threads = trial.threads.locked().clone();
        assert!(
            matches!(threads.as_slice(), [thread] if t3dd_tasks::test_support::worker_role_of(thread) == Some(t3dd_tasks::test_support::WorkerRole::Waited)),
            "the application ran on {threads:?}"
        );
    }

    /// A post refused is posted again at rest, without a lot: the work raised within the delay
    /// and the margin, the recipe still on the board, and the next return posts it. Twice in a
    /// row, each refusal taken up. Then the same for the values of `task.*` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_refused_post_is_posted_again_at_rest() {
        let mut harness = harness();
        let board = harness.board();
        harness.recipe_for(AuthorityCheck::Remote);
        harness.services.trial.posts_refused = 1;
        harness.lot_back();
        assert!(
            board.demand().contains(ModuleDemand::RECIPE_READY),
            "the recipe still waits"
        );
        assert!(
            harness.raised(ModuleDemand::WORK, harness.retry_margin()),
            "the post again raised the work"
        );
        assert!(board.take(ModuleDemand::WORK));
        harness.lot_back();
        let _graphs = harness.compilation_ended();
        // Two refusals in a row: the return of the lot of the post again refused in turn.
        harness.recipe_for(AuthorityCheck::Off);
        harness.services.trial.posts_refused = 2;
        harness.lot_back();
        assert!(
            harness.raised(ModuleDemand::WORK, harness.retry_margin()),
            "the first refusal taken up"
        );
        assert!(board.take(ModuleDemand::WORK));
        harness.lot_back();
        assert!(
            harness.raised(ModuleDemand::WORK, harness.retry_margin()),
            "the second refusal taken up"
        );
        assert!(board.take(ModuleDemand::WORK));
        harness.lot_back();
        let _graphs = harness.compilation_ended();
        // The values of `task.*`.
        let trial = Arc::new(ApplyTrial::default());
        harness.applied_by(&trial);
        harness.services.trial.posts_refused = 1;
        harness.lot_back();
        assert!(
            harness.raised(ModuleDemand::WORK, harness.retry_margin()),
            "the values taken up"
        );
        assert!(board.take(ModuleDemand::WORK));
        harness.lot_back();
        trial.first_applied();
        assert_eq!(trial.applied(), 1, "the values applied");
    }

    /// The timer of the post again refused twice in a row: the work raised once at once, then
    /// nothing for a second; the return of a lot that came for another reason posts and ends
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_refused_timer_retries_once() {
        let mut harness = harness();
        let board = harness.board();
        harness.recipe_for(AuthorityCheck::Remote);
        harness.services.trial.posts_refused = 2;
        harness.services.trial.timers_refused = 2;
        harness.lot_back();
        assert!(
            board.take(ModuleDemand::WORK),
            "the first timer refused raises the work at once"
        );
        harness.lot_back();
        assert!(
            !harness.raised(ModuleDemand::WORK, MARGIN),
            "the second timer refused raises nothing"
        );
        harness.lot_back();
        let _graphs = harness.compilation_ended();
    }

    /// `frame.wait.method` follows the system in play: new facts of the machine that change its
    /// rule — the system named another — reach node S3, which deposits the new wait, which the
    /// facade hands to the conductor at the return of the lot, once; a pass that changes
    /// neither the method nor the margin deposits nothing
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9, « next
    /// boundary »).
    #[test]
    fn a_wait_changed_in_play_goes_to_the_conductor_once() {
        let mut harness = harness();
        assert_eq!(harness.services.wait_change(), None, "nothing changed yet");
        let (other_os, method) = if std::env::consts::OS == "windows" {
            ("macos", WaitMethod::Park)
        } else {
            ("windows", WaitMethod::HelperSleep)
        };
        harness.facts(other_os);
        let change = harness.services.wait_change();
        assert_eq!(
            change.map(|change| change.wait.method),
            Some(method),
            "the new wait handed over"
        );
        assert_eq!(harness.services.wait_change(), None, "handed once");
        // The same system again: the method unchanged, no new wait.
        harness.facts(other_os);
        assert_eq!(harness.services.wait_change(), None, "the same wait");
    }

    /// A value written as its default gives it moves no value: the scheduler is still given its
    /// configuration again, which says who writes it. A set told once its bits are those of a
    /// later pass — the one of a lot that came without the host — is taken too.
    #[test]
    fn the_scheduler_is_told_of_an_origin_and_of_a_set_told_late() {
        use t3dd_module::CoreSettingsSink;
        let mut harness = harness();
        let name = t3dd_tasks::TaskPreparationSettings::IN_PLAY_MODE_NAME;
        let registry = harness.settings.registry();
        let runs = t3dd_settings::test_support::common_value(registry, name);
        let off = runs.unwrap_or_else(|| panic!("{name} is declared"));
        let write =
            t3dd_settings::test_support::project_swap(registry.decl_index(), &[(name, off)], 1);
        let _former = harness.sink.task_values.take();
        assert!(harness.pass(write), "the set is told");
        let config = harness.sink.task_values.take();
        assert_eq!(
            config.map(|config| config.preparation.in_play_mode_written),
            Some(true)
        );
        // A later pass, of another set: the bits of `task.*` are down.
        harness.write_post_retry(SHORT_RETRY_US);
        let _former = harness.sink.task_values.take();
        let registry = harness.settings.registry();
        assert_eq!(registry.changed_sets().count(), 1);
        let every: Vec<usize> = (0..registry.set_count()).collect();
        harness.sink.sets_changed(&every, registry);
        assert!(harness.sink.task_values.take().is_some());
    }

    /// `engine.post_retry_us` written while the host runs, by the path of a pass of the settings:
    /// a short delay, the work raised within the margin; the highest, not raised within half a
    /// second; the stop disarms the timer (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn the_post_retry_follows_its_setting() {
        let mut harness = harness();
        let board = harness.board();
        harness.write_post_retry(SHORT_RETRY_US);
        assert_eq!(
            harness.services.retry_delay.load(Ordering::Relaxed),
            NanoDuration::from_micros(SHORT_RETRY_US).0
        );
        harness.recipe_for(AuthorityCheck::Remote);
        harness.services.trial.posts_refused = 1;
        harness.lot_back();
        assert!(
            harness.raised(ModuleDemand::WORK, MARGIN),
            "the short delay ended"
        );
        assert!(board.take(ModuleDemand::WORK));
        harness.write_post_retry(LONG_RETRY_US);
        harness.services.trial.posts_refused = 1;
        harness.lot_back();
        assert!(
            !harness.raised(ModuleDemand::WORK, HALF_SECOND),
            "the long delay did not end"
        );
        harness.services.stop_applying(true, &mut || false);
        assert!(
            harness.services.retry_timer.is_none(),
            "the stop disarmed the timer"
        );
        assert!(
            !harness.raised(ModuleDemand::WORK, Duration::from_micros(LONG_RETRY_US)),
            "a timer disarmed raises nothing"
        );
    }

    /// A compilation with nothing to compile — a recipe not above the generation in force,
    /// then an empty place — ends with nothing: the recipe given back, the compilation no
    /// longer in flight, and the next recipe compiled (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_compilation_with_nothing_to_compile_frees_the_next() {
        let mut harness = harness();
        let board = harness.board();
        // An empty place: nothing, and the next recipe compiled.
        board.raise(ModuleDemand::RECIPE_READY);
        harness.lot_back();
        assert!(
            !harness.compilation_ended(),
            "an empty place compiles nothing"
        );
        harness.recipe_for(AuthorityCheck::Remote);
        harness.lot_back();
        assert!(harness.compilation_ended(), "the next recipe is compiled");
        // A recipe below the generation in force: given back, nothing; the next posted.
        let Some(host) = harness.services.host_mut() else {
            panic!("the host is at home");
        };
        host.graphs_in_force(board.wanted_generation().saturating_add(1));
        harness.recipe_for(AuthorityCheck::Off);
        harness.lot_back();
        assert!(
            !harness.compilation_ended(),
            "a recipe out of date compiles nothing"
        );
        board.raise(ModuleDemand::RECIPE_READY);
        harness.lot_back();
        assert!(!harness.compilation_ended(), "the next is posted");
    }

    /// A recipe node S3 builds for a mode of authority the main world waits for, at the
    /// generation in force (the set of modules unchanged), is compiled and carried, never given
    /// back as out of date.
    #[test]
    fn an_authority_recipe_of_the_generation_in_force_is_compiled() {
        let mut harness = harness();
        let board = harness.board();
        harness.recipe_for(AuthorityCheck::Remote);
        assert_eq!(board.wanted_generation(), board.generation_in_force());
        harness.lot_back();
        assert!(
            harness.compilation_ended(),
            "the graphs of the mode are carried"
        );
    }

    /// A recipe node S3 builds for what the graphs hold while the set of modules stays — here
    /// the types of the main world changed; a count of passes moved and values that wait for a
    /// new graph of steps make it the same way (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md` precision 55) —, at the
    /// generation in force, is compiled and carried, never given back as out of date.
    #[test]
    fn a_renewed_recipe_of_the_generation_in_force_is_compiled() {
        let mut harness = harness();
        let board = harness.board();
        let types = Arc::new(harness.world.types().clone());
        let Some(host) = harness.services.host_mut() else {
            panic!("the host is at home");
        };
        assert!(host.reload_types(None, types), "the main world is held");
        let mut ctx = ServiceContext::main(&mut harness.world);
        let _report = host.serve(
            &mut ctx,
            ServeLent {
                settings: None,
                budget: None,
            },
        );
        assert!(
            board.demand().contains(ModuleDemand::RECIPE_READY),
            "node S3 posted a recipe"
        );
        assert_eq!(board.wanted_generation(), board.generation_in_force());
        harness.lot_back();
        assert!(harness.compilation_ended(), "the graphs are carried");
    }

    /// The world of the main track waits for the types published: the host, lent, is told at its
    /// return, its recipe is compiled and its graphs carried with their types; the world refuses
    /// them: the host is told that the reload is over and builds nothing more for it. Fault caught:
    /// graphs refused with their types carried again, or a recipe of these types built again.
    #[test]
    fn the_graphs_of_a_reload_carry_its_types_and_end_with_its_refusal() {
        let mut harness = harness();
        let board = harness.board();
        let lent = harness.services.take(TrackId::MAIN, ServiceDemand::MODULES);
        assert!(
            harness.services.types_wait(TrackId::MAIN),
            "the facade builds them"
        );
        harness.services.give_back(lent);
        let _report = harness.serve_main(false);
        assert!(board.demand().contains(ModuleDemand::RECIPE_READY));
        harness.lot_back();
        assert!(harness.raised(ModuleDemand::COMPILED, MARGIN));
        let mut bundle = harness.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
        let brought = bundle.graphs.take();
        assert!(
            brought.is_some_and(|graphs| {
                graphs.types.is_some() && graphs.step.is_some() && graphs.service.is_some()
            }),
            "every graph, and the types"
        );
        bundle.types_refused = Some(t3dd_ecs::codes::REKEY_REFUSED);
        harness.services.give_back(bundle);
        assert!(!harness.services.kept(TrackId::MAIN), "gone");
        let _report = harness.serve_main(false);
        assert!(
            !board.demand().contains(ModuleDemand::RECIPE_READY),
            "nothing more is built"
        );
    }

    /// A reload of the world of another track brings to the lot of that track every graph it needs,
    /// its graph of service included, which no other recipe builds for it; once installed, nothing
    /// more is due. A track whose world the host does not hold has its reload refused. Faults
    /// caught: the graph of service missing, which refuses every reload of such a track; a reload
    /// of a world not held that waits for ever.
    #[test]
    fn a_reload_of_another_world_brings_its_graph_of_service() {
        let mut harness = harness();
        let board = harness.board();
        harness.hold_other();
        assert!(harness.services.types_wait(OTHER));
        let _report = harness.serve_main(true);
        harness.lot_back();
        assert!(harness.raised(ModuleDemand::COMPILED, MARGIN));
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
        assert!(main.graphs.is_none(), "no graph of the main world");
        harness.services.give_back(main);
        let mut other = harness.services.take(OTHER, ServiceDemand::GRAPHS);
        assert!(other.graphs.take().is_some_and(|graphs| {
            graphs.types.is_some() && graphs.step.is_some() && graphs.service.is_some()
        }));
        harness.services.step_graph_installed(OTHER);
        harness.services.give_back(other);
        let _report = harness.serve_main(true);
        assert!(!board.demand().contains(ModuleDemand::RECIPE_READY));
        let third = TrackId::from_raw(2);
        assert!(harness.services.types_wait(third));
        let refused = harness.services.take(third, ServiceDemand::GRAPHS);
        assert_eq!(
            refused.types_refused,
            Some(t3dd_ecs::codes::REKEY_REFUSED),
            "said at the next lot of the track"
        );
        harness.services.give_back(refused);
    }

    /// The recipe of a reload whose compilation is refused ends the reload: the next lot of the
    /// track says it to the world, once; a lot that comes back without having said it — refused, or
    /// failed before node S6 — leaves it to the next. Faults caught: a world that waits for ever for
    /// graphs that cannot be; a refusal lost with its lot.
    #[test]
    fn a_reload_whose_graphs_cannot_be_built_is_said_to_its_world() {
        let mut harness = harness();
        assert!(harness.services.types_wait(TrackId::MAIN));
        let _report = harness.serve_main(false);
        harness.services.trial.posts_final = true;
        harness.services.trial.posts_refused = 1;
        harness.lot_back();
        assert!(
            harness
                .services
                .pending(TrackId::MAIN)
                .contains(ServiceDemand::GRAPHS),
            "the next lot of the track is asked"
        );
        let lost = harness.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
        assert!(lost.types_refused.is_some() && lost.graphs.is_none());
        harness.services.give_back(lost);
        let mut bundle = harness.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
        assert!(bundle.types_refused.take().is_some(), "node S6 says it");
        harness.services.give_back(bundle);
        let again = harness.services.take(TrackId::MAIN, ServiceDemand::MODULES);
        assert!(again.types_refused.is_none(), "said once");
        harness.services.give_back(again);
    }

    /// The graphs of a reload that two lots bring back untouched are refused for good, and the
    /// reload with them: the next lot says it to the world. Fault caught: a world that waits for
    /// ever for graphs nobody carries any more.
    #[test]
    fn a_reload_whose_graphs_are_never_taken_is_said_to_its_world() {
        let mut harness = harness();
        assert!(harness.services.types_wait(TrackId::MAIN));
        let _report = harness.serve_main(false);
        harness.lot_back();
        assert!(harness.raised(ModuleDemand::COMPILED, MARGIN));
        for _ in 0..2 {
            let untouched = harness.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
            assert!(untouched.graphs.is_some() && untouched.types_refused.is_none());
            harness.services.give_back(untouched);
        }
        let told = harness.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
        assert!(told.graphs.is_none());
        assert_eq!(told.types_refused, Some(BINDING_REFUSED));
        harness.services.give_back(told);
    }

    /// A lot that failed brings the graphs of a reload back untouched, and with them the refusal of
    /// a graph of steps the scheduler kept from before: the host drops those graphs, and the next
    /// lot says the reload refused to the world. Fault caught: a world that waits for ever for
    /// graphs the host gave up.
    #[test]
    fn a_reload_given_up_with_an_installation_refused_is_said_to_its_world() {
        let mut harness = harness();
        assert!(harness.services.types_wait(TrackId::MAIN));
        let _report = harness.serve_main(false);
        harness.lot_back();
        assert!(harness.raised(ModuleDemand::COMPILED, MARGIN));
        let mut untouched = harness.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
        assert!(untouched.graphs.is_some());
        let code = t3dd_frame::track::codes::UNKNOWN_TRACK;
        untouched.step_graph_refused = Some(t3dd_base::EngineError::new(
            code,
            t3dd_base::message!("the installation of the test is refused"),
        ));
        harness.services.give_back(untouched);
        let told = harness.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
        assert!(told.graphs.is_none());
        assert_eq!(told.types_refused, Some(code));
        harness.services.give_back(told);
    }

    /// The world has its new keys, and its graph of steps comes back refused: the host builds from
    /// now on for the types the world has. Fault caught: every graph after it compiled for the
    /// types before, and refused.
    #[test]
    fn the_host_follows_the_types_of_a_world_whose_graph_of_steps_is_refused() {
        let mut harness = harness();
        assert!(harness.services.types_wait(TrackId::MAIN));
        let _report = harness.serve_main(false);
        harness.lot_back();
        assert!(harness.raised(ModuleDemand::COMPILED, MARGIN));
        let mut bundle = harness.services.take(TrackId::MAIN, ServiceDemand::GRAPHS);
        let given = bundle
            .graphs
            .as_deref_mut()
            .and_then(|graphs| graphs.types.take());
        assert!(given.is_some(), "the lot of rekey gives the types");
        harness.services.give_back(bundle);
        let published = harness.services.types.clone();
        let world = harness.world.id();
        let target = harness
            .services
            .host_mut()
            .and_then(|host| host.birth_target(world, AuthorityCheck::Off));
        assert!(
            target
                .zip(published)
                .is_some_and(|(target, types)| Arc::ptr_eq(&target.types, &types)),
            "the types of the reload"
        );
    }

    /// The return of a lot of the main track posts the pump of the scheduler; a post refused
    /// lowers its flag, so that the next return posts it again, and it runs (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_refused_upkeep_post_is_tried_again() {
        let mut harness = harness();
        harness.services.trial.pumps_refused = 1;
        let bundle = harness.services.take(TrackId::MAIN, ServiceDemand::NONE);
        harness.services.give_back(bundle);
        assert!(
            !crate::tasks::upkeep::pump_posted(),
            "a post refused leaves no task in flight"
        );
        let bundle = harness.services.take(TrackId::MAIN, ServiceDemand::NONE);
        harness.services.give_back(bundle);
        wait_until(
            || !crate::tasks::upkeep::pump_posted(),
            "the post tried again ran and ended",
            MARGIN,
        );
    }

    /// A rereading that waits for the pump asks a lot again only when the post of the pump is
    /// refused: a pump in flight passes once more and takes it (`post_pump_by`). Fault posed: a
    /// pump found in flight taken for a post refused → the rereading still asks a lot, and the
    /// conductor at rest launches a lot at each cycle until the pump runs.
    #[test]
    fn a_pump_in_flight_asks_no_lot_for_a_rereading() {
        let mut harness = harness();
        let Some(upkeep) = harness.services.upkeep.clone() else {
            panic!("the passage of the pump");
        };
        wait_until(
            || !crate::tasks::upkeep::pump_posted(),
            "the pump is free",
            MARGIN,
        );
        // A pump taken as posted, which no worker plays: in flight for the whole test.
        let _first = crate::tasks::upkeep::post_pump_by(|| true);
        upkeep.reread_still_waits();
        let bundle = harness.services.take(TrackId::MAIN, ServiceDemand::NONE);
        harness.services.give_back(bundle);
        let in_flight_asks = upkeep.take_reread_wait();
        crate::tasks::upkeep::trial_posted_ended();
        // The same rereading, the post of the pump refused.
        harness.services.trial.pumps_refused = 1;
        upkeep.reread_still_waits();
        let bundle = harness.services.take(TrackId::MAIN, ServiceDemand::NONE);
        harness.services.give_back(bundle);
        let refused_asks = upkeep.take_reread_wait();
        assert!(
            !in_flight_asks,
            "a pump in flight made the rereading ask a lot"
        );
        assert!(refused_asks, "a post refused leaves the rereading asking");
    }

    /// A topology read again that the scheduler refused goes with the values of a changed set
    /// only once node S3 found its facts settled and gave it again (`TopologyWait::Given`): the
    /// values of `task.*` applied while it stands refused leave it waiting.
    #[test]
    fn a_refused_topology_waits_for_settled_facts() {
        let harness = harness();
        crate::tasks::upkeep::trial_refused_read();
        crate::tasks::upkeep::apply_task_values(
            &harness.services.scheduler.control(),
            Some(t3dd_tasks::SchedulerConfig::default()),
        );
        assert_eq!(
            crate::tasks::upkeep::read_waits(),
            Some((true, crate::tasks::upkeep::TopologyWait::Refused)),
            "the topology refused still waits"
        );
    }

    /// A count of frame workers, 2 or 3, other than the one the scheduler of `harness` runs:
    /// applied, it changes the frame workers on any machine.
    fn other_count(harness: &Harness) -> u32 {
        // Fixed (test): two frame workers, or three when two already run.
        const TWO: u32 = 2;
        let running = harness
            .services
            .scheduler
            .control()
            .frame_worker_units()
            .len();
        if usize::try_from(TWO).ok() == Some(running) {
            TWO + 1
        } else {
            TWO
        }
    }

    /// `count` frame workers written, as the job of `task.*` applies them.
    fn frame_workers_applied(harness: &Harness, count: u32) {
        let written = t3dd_tasks::SchedulerConfig {
            frame_workers: t3dd_tasks::Count::Set(count),
            ..t3dd_tasks::SchedulerConfig::default()
        };
        crate::tasks::upkeep::apply_task_values(
            &harness.services.scheduler.control(),
            Some(written),
        );
    }

    /// The end of an application of `task.*` asks the pump again, whatever it changed: the pump
    /// posted with it may have looked before the scheduler changed its workers, and no other lot
    /// comes at rest. Fault caught: `task.workers.changed` never told, when the frame workers stay
    /// where `cpu.levels` says, or when the person gives them.
    #[test]
    fn an_application_of_task_values_asks_the_pump_again() {
        let harness = harness();
        let Some(upkeep) = harness.services.upkeep.as_ref() else {
            panic!("the passage of the pump");
        };
        let applied = |service: u32| {
            crate::tasks::upkeep::apply_task_values(
                &harness.services.scheduler.control(),
                Some(t3dd_tasks::SchedulerConfig {
                    frame_workers: t3dd_tasks::Count::Set(1),
                    service_workers: t3dd_tasks::Count::Set(service),
                    ..t3dd_tasks::SchedulerConfig::default()
                }),
            );
            let _facts = crate::tasks::upkeep::trial_take_frame_workers_pending();
            upkeep.take_reread_wait()
        };
        let _first = applied(1);
        assert!(applied(2), "the workers of service alone changed");
        assert!(!upkeep.reread_waits(), "asked once");
    }

    /// While a topology read again waits for the scheduler, an application of `task.*` that does
    /// not take it says no frame worker over its levels: the application that takes it says them
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_waiting_reread_is_not_told_over() {
        let harness = harness();
        let first = other_count(&harness);
        frame_workers_applied(&harness, first);
        assert_eq!(
            crate::tasks::upkeep::trial_take_frame_workers_pending(),
            Some(first),
            "the frame workers applied are said"
        );
        crate::tasks::upkeep::trial_waiting_read();
        frame_workers_applied(&harness, 1);
        assert_eq!(
            crate::tasks::upkeep::trial_take_frame_workers_pending(),
            None,
            "no frame worker said while the topology read waits"
        );
    }

    /// A rereading taken after one the scheduler refused, its facts not pushed yet (the passage
    /// full): its state is in the pump alone, the shared one still says the refusal; an
    /// application of `task.*` meanwhile says no frame worker over its facts (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn facts_read_again_after_a_refusal_are_not_told_over() {
        let harness = harness();
        let first = other_count(&harness);
        frame_workers_applied(&harness, first);
        let _said = crate::tasks::upkeep::trial_take_frame_workers_pending();
        crate::tasks::upkeep::trial_read_facts_after_a_refusal();
        frame_workers_applied(&harness, 1);
        assert_eq!(
            crate::tasks::upkeep::trial_take_frame_workers_pending(),
            None,
            "no frame worker said over facts read again not pushed yet"
        );
    }

    /// A topology read again that the scheduler refused may wait for ever: an application of
    /// `task.*` meanwhile says the frame workers on the topology the scheduler runs on
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_refused_reread_lets_the_frame_workers_be_told() {
        let harness = harness();
        let first = other_count(&harness);
        frame_workers_applied(&harness, first);
        let _said = crate::tasks::upkeep::trial_take_frame_workers_pending();
        crate::tasks::upkeep::trial_refused_read();
        frame_workers_applied(&harness, 1);
        assert_eq!(
            crate::tasks::upkeep::trial_take_frame_workers_pending(),
            Some(1),
            "the frame workers are said past a refused rereading"
        );
    }

    /// A rereading of the same machine leaves the frame workers of `cpu.levels` as they are: its
    /// facts carry the workers the scheduler placed, never 0 for a while (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_reread_of_the_same_machine_keeps_the_frame_workers() {
        let harness = harness();
        let units = harness.services.scheduler.control().frame_worker_units();
        let Some((levels, said)) = crate::tasks::upkeep::trial_same_machine_reread() else {
            panic!("the pump takes the rereading");
        };
        let t3dd_settings::FactValue::Levels(levels) = levels else {
            panic!("the rereading writes cpu.levels: {levels:?}");
        };
        let counted: u32 = levels.iter().map(|level| level.frame_workers).sum();
        assert_eq!(
            usize::try_from(counted).ok(),
            Some(units.len()),
            "cpu.levels keeps each frame worker"
        );
        assert_eq!(said, Some(units), "the frame workers said are kept");
    }

    /// Fixed (test): how long the facts that give means back wait to settle, in milliseconds.
    const SETTLE_MS: u64 = 600;

    /// A topology read again reaches the scheduler of a host with a conductor only once its facts
    /// are resolved and settled (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the rereading reads a
    /// machine of one unit more than the one the scheduler runs on (fed by the aid of the pump),
    /// whose facts give means back and wait `setting.fact_settle_ms`; the scheduler takes the
    /// topology read only then. The workers written, so that a machine of one more unit makes no
    /// more of them than the places reserved at the start.
    #[test]
    fn a_topology_reread_reaches_the_scheduler_once_its_facts_settle() {
        let _alone = ONE_AT_A_TIME.locked();
        let settle = format!("--set=setting.fact_settle_ms={SETTLE_MS}");
        let (mut engine, _folder) = engine_with(
            "reread-settles",
            &[
                &settle,
                "--set=task.frame_workers=1",
                "--set=task.service_workers=1",
            ],
        );
        let commands = commands_of(&engine);
        let Some(control) = engine
            .running
            .as_ref()
            .map(|running| running.scheduler.control())
        else {
            panic!("the engine runs");
        };
        let running = control.topology();
        let units = running
            .levels()
            .iter()
            .map(|level| level.units_permitted)
            .sum::<u16>();
        let label = running
            .levels()
            .first()
            .map_or("performance", |level| level.label.as_str())
            .to_owned();
        let more = t3dd_topology::CpuTopology::from_description(
            &t3dd_topology::TopologyDescription::of_levels(
                vec![t3dd_topology::LevelDescription::cores(&label, units + 1)],
                running.line_bytes(),
                running.page_bytes(),
            ),
        )
        .unwrap_or_else(|refused| panic!("the machine read: {refused}"));
        crate::tasks::upkeep::trial_next_read(more.clone());
        let asked = Instant::now();
        let reread = answer(&commands, "task.topology.reread", "{}");
        assert!(
            reread
                .as_ref()
                .is_some_and(|said| said["result"]["asked"] == true),
            "the rereading is asked: {reread:?}"
        );
        let taken = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            run_a_little(&mut engine);
            control.topology().same_machine(&more)
        });
        let waited = asked.elapsed();
        let _report = engine.stop();
        assert!(taken, "the scheduler takes the topology read");
        assert!(
            waited >= Duration::from_millis(SETTLE_MS),
            "the topology was taken after {waited:?}, before its facts settled ({SETTLE_MS} ms)"
        );
    }

    /// Once the stop began, the return of a lot posts no compilation, and arms no timer of the
    /// post again: the recipe stays on the board, nothing is left running on a scheduler that
    /// stops.
    #[test]
    fn the_stop_posts_no_compilation() {
        let mut harness = harness();
        let board = harness.board();
        harness.recipe_for(AuthorityCheck::Remote);
        harness.services.stop_applying(true, &mut || false);
        harness.lot_back();
        assert!(
            harness.services.compiling.is_none(),
            "no compilation posted at the stop"
        );
        assert!(
            board.demand().contains(ModuleDemand::RECIPE_READY),
            "the recipe stays on the board"
        );
        harness.services.arm_retry();
        assert!(
            harness.services.retry_timer.is_none(),
            "no timer of the post again armed at the stop"
        );
    }

    /// A pass of the pump that panics ends its post all the same: the next return posts it
    /// again, and the stop, which waits for the task in flight, does not wait for ever.
    #[test]
    fn a_pump_that_panics_ends_its_post() {
        let mut harness = harness();
        crate::tasks::upkeep::PUMP_PANICS_ONCE.store(true, Ordering::SeqCst);
        let bundle = harness.services.take(TrackId::MAIN, ServiceDemand::NONE);
        harness.services.give_back(bundle);
        wait_until(
            || {
                !crate::tasks::upkeep::PUMP_PANICS_ONCE.load(Ordering::SeqCst)
                    && !crate::tasks::upkeep::pump_posted()
            },
            "the pump that panicked no longer in flight",
            MARGIN,
        );
        let bundle = harness.services.take(TrackId::MAIN, ServiceDemand::NONE);
        harness.services.give_back(bundle);
        harness.services.stop_applying(true, &mut || false);
        assert!(
            !crate::tasks::upkeep::pump_posted(),
            "the stop waited for the pump posted again"
        );
    }

    /// A stop when no thread plays the service (`task.service_workers` at 0, and the conductor
    /// refused to play what is left) awaits neither the task of the pump nor the application of
    /// `task.*` it finds posted, which nothing would ever end: it says so, lowers the flag of the
    /// pump for the next host, and returns. Bounded: a stop held fails the test, then is let go.
    #[test]
    fn a_stop_that_nobody_plays_for_awaits_no_task_of_the_service() {
        let (lent, applying) = std::sync::mpsc::channel();
        let (done, ended) = std::sync::mpsc::channel();
        let _stopper = std::thread::spawn(move || {
            let mut harness = harness();
            let _sent = lent.send(Arc::clone(&harness.services.applying));
            // A task of the pump and an application of `task.*` taken as posted, which no thread
            // plays.
            let posted = crate::tasks::upkeep::post_pump_by(|| true);
            let held = harness.services.applying.take_state();
            harness.services.stop_applying(false, &mut || false);
            let _sent = done.send((posted, held, crate::tasks::upkeep::pump_posted()));
        });
        let applying = applying
            .recv_timeout(TEST_WAIT_LIMIT)
            .unwrap_or_else(|_| panic!("the facade did not start"));
        let Ok((posted, held, left)) = ended.recv_timeout(TEST_WAIT_LIMIT) else {
            // Let the stop held go, so that the tests after it run.
            applying.give_back();
            crate::tasks::upkeep::trial_posted_ended();
            panic!("the stop awaited a task nobody plays, past {TEST_WAIT_LIMIT:?}");
        };
        assert!(
            posted && held,
            "the pump and the application taken as posted"
        );
        assert!(!left, "the flag of the pump is lowered for the next host");
    }

    /// A job that gives the state back after a stop took it from the job never puts it back at
    /// rest: nothing takes it again, nothing applies after the stop.
    #[test]
    fn a_state_given_back_after_the_stop_stays_stopped() {
        let applying = super::TaskApplying::new();
        assert!(applying.take_state(), "the state taken from rest");
        assert!(applying.stop_unplayed(), "the stop took it from the job");
        applying.give_back();
        assert!(
            !applying.take_state(),
            "the state given back after the stop was taken again"
        );
    }

    /// The return of a lot of the main track that posts the pump of the scheduler allocates
    /// nothing: a task of fixed payload, its flag exchanged (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`);
    /// measured on a warm return, the pump of the first ended.
    #[test]
    fn the_upkeep_post_allocates_nothing() {
        let mut harness = harness();
        let mut returns = 0;
        let mut allocated = u64::MAX;
        while returns < WARM_RETURNS + 1 {
            let bundle = harness.services.take(TrackId::MAIN, ServiceDemand::NONE);
            wait_until(
                || !crate::tasks::upkeep::pump_posted(),
                "the pump of the return before ended",
                MARGIN,
            );
            allocated =
                allocation_counter::measure(|| harness.services.give_back(bundle)).bytes_total;
            returns += 1;
        }
        assert_eq!(allocated, 0, "the return that posts the pump allocated");
    }

    /// The return of a main lot while nobody asked a trim and the pressure does not change reads
    /// atomics alone: it allocates nothing, and does not wait for the lock of the values of the
    /// memory, held here.
    #[test]
    fn a_main_lot_back_without_a_trim_allocates_and_locks_nothing() {
        let mut harness = harness();
        let commands = Arc::clone(&harness.sink.commands);
        let asks = t3dd_command::published::<Arc<TrimAsks>>(&commands)
            .unwrap_or_else(|| panic!("the trims are published"));
        asks.follow_pressure(&commands);
        let board = Arc::clone(&harness.services.board);
        let Some(trims) = harness.services.trims.as_mut() else {
            panic!("the facade holds the trims");
        };
        let held = asks.hold_values();
        let allocated = t3dd_base::test_support::allocations_of!(|| {
            for _ in 0..100 {
                trims.back(None, &commands, &board);
                trims.asks.follow_pressure(&commands);
            }
        });
        drop(held);
        assert_eq!(allocated, 0);
        assert!(!board.demand().contains(ModuleDemand::TRIM_LEFT));
        assert!(
            trims.carry().is_none(),
            "a trim nobody asked answers nobody"
        );
    }

    /// The bit of the trims only wakes: left raised without a trim asked, no lot trims. A trim
    /// asked is demanded until its answer: a main lot that comes back without it keeps its
    /// ticket, which the next lot carries.
    #[test]
    fn a_main_lot_back_without_its_trim_keeps_the_ticket() {
        let mut harness = harness();
        harness.services.main = Some(TrackId::MAIN);
        let commands = Arc::clone(&harness.sink.commands);
        let board = Arc::clone(&harness.services.board);
        let trims_demanded = |harness: &Harness| {
            harness
                .services
                .pending(TrackId::MAIN)
                .contains(ServiceDemand::TRIM)
        };
        board.raise(ModuleDemand::TRIM_LEFT);
        assert!(!trims_demanded(&harness), "no trim is asked");

        let asks = t3dd_command::published::<Arc<TrimAsks>>(&commands)
            .unwrap_or_else(|| panic!("the trims are published"));
        let scope = t3dd_alloc::TrimScope::Buffers;
        let _ticket = asks
            .ask(&commands, scope, None)
            .unwrap_or_else(|refused| panic!("the trim is asked: {refused}"));
        for _ in 0..2 {
            assert!(trims_demanded(&harness), "the trim asked is demanded");
            let mut bundle = harness.services.take(TrackId::MAIN, ServiceDemand::TRIM);
            let carried = bundle.trim.take().map(|trim| trim.scope());
            assert_eq!(carried, Some(scope));
            harness.services.give_back(bundle);
        }
    }

    /// A trim no lot serves is answered as lost, never carried for good; one asked past the most
    /// that wait is refused, and moves no number of the arenas.
    #[test]
    fn a_trim_never_served_is_lost_and_one_too_many_is_refused() {
        let mut harness = harness();
        harness.services.main = Some(TrackId::MAIN);
        let commands = Arc::clone(&harness.sink.commands);
        let asks = t3dd_command::published::<Arc<TrimAsks>>(&commands)
            .unwrap_or_else(|| panic!("the trims are published"));
        let _ticket = asks
            .ask(&commands, t3dd_alloc::TrimScope::Buffers, None)
            .unwrap_or_else(|refused| panic!("the trim is asked: {refused}"));
        for _ in 0..TRIM_LOTS_LOST {
            assert!(
                harness
                    .services
                    .pending(TrackId::MAIN)
                    .contains(ServiceDemand::TRIM)
            );
            let bundle = harness.services.take(TrackId::MAIN, ServiceDemand::TRIM);
            assert!(bundle.trim.is_some());
            harness.services.give_back(bundle);
        }
        assert!(
            !harness
                .services
                .pending(TrackId::MAIN)
                .contains(ServiceDemand::TRIM),
            "the trim lost is carried again"
        );

        let ask = || asks.ask(&commands, t3dd_alloc::TrimScope::All, None);
        let mut before = t3dd_alloc::trim_requested_epoch();
        while ask().is_ok() {
            before = t3dd_alloc::trim_requested_epoch();
        }
        assert_eq!(t3dd_alloc::trim_requested_epoch(), before);
    }

    /// The topic `name` of `commands`, and what hears it: the events the host numbers.
    fn heard_by_the_host(
        commands: &t3dd_command::Registry,
        name: &str,
    ) -> (t3dd_command::TopicId, t3dd_command::test_support::Heard) {
        let Some(topic) = commands.topic(name) else {
            panic!("the topic is declared");
        };
        let heard = t3dd_command::test_support::Heard::sorted_by_the_host(commands, &[name])
            .unwrap_or_else(|said| panic!("{said}"));
        (topic, heard)
    }

    /// One event of `topic` emitted on `commands`, on the main track: whether it was kept.
    fn emit_one(commands: &t3dd_command::Registry, topic: t3dd_command::TopicId) -> bool {
        commands.emit(
            topic,
            TrackId::MAIN,
            t3dd_base::TickIndex(0),
            t3dd_command::InvocationId::NONE,
            [1; t3dd_command::EVENT_PAYLOAD_WORDS],
        )
    }

    /// Runs `engine` until its run ends, which must not fail.
    fn run_to_its_end(engine: &mut super::super::LocalEngine) {
        let _run = engine
            .run()
            .unwrap_or_else(|error| panic!("the run: {}", crate::error_text(&error)));
    }

    /// The stop of the engine of `commands` asked, as `engine.stop` asks it.
    fn ask_stop(commands: &t3dd_command::Registry) {
        if let Some(ask) = t3dd_command::published::<crate::engine_commands::StopAsk>(commands) {
            let _first = ask.ask(crate::ExitCause::Asked);
        }
    }

    impl Harness {
        /// The sorter of the events of `commands` taken and given to the facade, as the start of
        /// a host with a conductor gives it: the rest of the conductor it follows.
        fn facade_sorter(
            &mut self,
            commands: &t3dd_command::Registry,
        ) -> Arc<super::ConductorRest> {
            let sorter = HostSorter::taken(commands)
                .unwrap_or_else(|error| panic!("the sorter: {}", crate::error_text(&error)));
            let rest = Arc::new(super::ConductorRest::new(commands.clock()));
            self.services.events = Some(FacadeSorter {
                sorter,
                rest: Arc::clone(&rest),
            });
            rest
        }
    }

    /// The passes of the sorter each kind of sorting makes while the allocations are counted:
    /// fewer than the places of a ring (`event.ring_capacity`), so that none is let go.
    const SORTING_PASSES: usize = 4;

    /// The passes of the sorter the facade makes — at the return of a lot of service, at the end
    /// of a cycle at rest, at the look before a wait — and the word of the wait an emitter reads
    /// allocate nothing once the ring of the topic is made (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    /// Fault posed: a table made again at each pass → counted.
    #[test]
    fn the_passes_of_the_facade_allocate_nothing_once_the_ring_is_made() {
        let mut harness = harness();
        let commands = Arc::clone(&harness.services.recipes.commands);
        // Read, so that its events are kept: the test reads what the facade numbered.
        let (topic, mut heard) = heard_by_the_host(&commands, "job.finished");
        let step = commands.event_sort_interval();
        let rest = harness.facade_sorter(&commands);
        let emit = || emit_one(&commands, topic);
        // The first event makes the ring of the topic.
        assert!(emit(), "the event is emitted");
        harness.services.sort_events();
        assert_eq!(heard.all(&commands, 1).len(), 1, "the first event sorted");
        let mut now = Nanos::default();
        let passes = t3dd_base::test_support::allocations_of!(|| {
            for _ in 0..SORTING_PASSES {
                let _emitted = emit();
                // The pass the return of a lot of service makes.
                harness.services.sort_events();
                let _emitted = emit();
                // One interval later each time: the pass at rest is due.
                now = now.saturating_add(step);
                let _next = harness.services.at_cycle_end(now);
                let _emitted = emit();
                // The look before a wait without end, its end, and an emitter that reads it.
                let _bound = harness.services.before_wait(None, false);
                let _woken = rest.wake_needed();
                harness.services.after_wait();
            }
        });
        // What the last look left waiting for its interval.
        harness.services.sort_events();
        assert_eq!(
            passes, 0,
            "a pass of the facade that sorts the events of a topic whose ring is made allocates"
        );
        let sorted = 3 * SORTING_PASSES + 1;
        assert_eq!(
            heard.all(&commands, sorted).len(),
            sorted,
            "each pass numbered its event"
        );
    }

    /// The argument that sets the longest interval between two passes at rest
    /// (`event.sort_interval_us`, its highest bound): longer than the period of a step, so that
    /// a conductor in play always waits less than an interval.
    fn longest_sort_interval() -> String {
        sort_interval_argument(u64::from(
            t3dd_command::settings::bounds::EVENT_SORT_INTERVAL_US_MOST,
        ))
    }

    /// The argument that sets `event.sort_interval_us` to `us`.
    fn sort_interval_argument(us: u64) -> String {
        format!("--set=event.sort_interval_us={us}")
    }

    /// Fixed (test): how long the emitter of a test in play emits.
    const EMITTING: Duration = Duration::from_millis(200);

    /// Fixed (test): how long the emitter of a test in play waits between two events.
    const EMIT_EVERY: Duration = Duration::from_millis(1);

    /// In play, an emitter of events on another thread costs the conductor no cycle: the
    /// conductor waits less than an interval at each of its waits, and sorts at its end of
    /// cycle, so that no emitter wakes it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`); every event is sorted all the
    /// same. Fault posed: the emitter that wakes the conductor whenever it waits → woken for
    /// events, a cycle each.
    #[test]
    fn an_emitter_in_play_wakes_the_conductor_for_no_cycle() {
        let _alone = ONE_AT_A_TIME.locked();
        let (mut engine, _folder) =
            engine_with("emitter-in-play", &[IN_PLAY, &longest_sort_interval()]);
        let commands = commands_of(&engine);
        let (topic, mut heard) = heard_by_the_host(&commands, "job.progress");
        let Some(rest) = engine
            .running
            .as_ref()
            .and_then(|running| running.services.events.as_ref())
            .map(|events| Arc::clone(&events.rest))
        else {
            panic!("the facade holds the sorter");
        };
        let emitter = {
            let commands = Arc::clone(&commands);
            std::thread::spawn(move || {
                let began = Instant::now();
                let mut emitted = 0;
                while began.elapsed() < EMITTING {
                    if emit_one(&commands, topic) {
                        emitted += 1;
                    }
                    std::thread::sleep(EMIT_EVERY);
                }
                ask_stop(&commands);
                emitted
            })
        };
        run_to_its_end(&mut engine);
        let emitted = emitter
            .join()
            .unwrap_or_else(|_| panic!("the emitter ends"));
        let woken = rest.wakes();
        let sorted = heard.all(&commands, emitted).len();
        let _report = engine.stop();
        assert_eq!(woken, 0, "the emitter woke the conductor in play");
        assert_eq!(sorted, emitted, "every event emitted is sorted");
    }

    /// Fixed (test): how long a read of events of a test waits: far past the pass that serves it,
    /// so that only a read never served waits it whole.
    const EVENT_WAIT_MS: u64 = 10_000;

    /// Without a worker of service, the conductor plays the tasks of the service itself, between
    /// its cycle and its wait; what one of them emits on its thread — `task.workers.changed`, as
    /// the pump of the scheduler tells it — wakes nobody: the conductor looks at the events once
    /// more before it waits, and does not wait past their pass (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). A read
    /// of the topic that waits, the conductor at rest, is served with the event before its
    /// deadline. Fault posed: no look at the events before the wait → the conductor waits for a
    /// wake alone, the read answered at its deadline without its event; seen with the whole
    /// suite of the crate, while this test alone may have its post wake the conductor once more
    /// after the play. The look itself is proven by `a_due_of_the_facade_before_the_wait_skips_it`
    /// (`t3dd_frame`).
    #[test]
    fn an_event_a_task_played_by_the_conductor_emits_is_sorted_before_it_waits() {
        let _alone = ONE_AT_A_TIME.locked();
        let (mut engine, _folder) = engine_with("played-emits", &["--set=task.service_workers=0"]);
        let commands = commands_of(&engine);
        let (topic, _kept) = heard_by_the_host(&commands, "task.workers.changed");
        let Some((scheduler, wake)) = engine.running.as_ref().map(|running| {
            (
                Arc::clone(&running.scheduler),
                running.conductor.wake_handle(),
            )
        }) else {
            panic!("the engine runs");
        };
        let driver = {
            let commands = Arc::clone(&commands);
            std::thread::spawn(move || {
                let _asleep = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                    crate::test_support::main_asleep(
                        &commands,
                        &mut t3dd_command::test_support::interface_person(),
                    )
                });
                let mut reader = t3dd_command::test_support::interface_person();
                let after = commands.read_newest(&[topic], 1).last;
                let read = format!(
                    r#"{{"topics":["task.workers.changed"],"after":{after},"wait_ms":{EVENT_WAIT_MS}}}"#
                );
                let waits = commands
                    .call(
                        &mut reader,
                        t3dd_command::CallRequest::json(t3dd_command::EVENT_READ, &read),
                    )
                    .ready()
                    .is_some_and(|envelope| envelope.status == t3dd_command::Status::Pending);
                let asked = Instant::now();
                // A task of the service, which no worker plays: the conductor, woken by a wake that
                // asks no lot, plays it on its thread before its next wait.
                let emitter = Arc::clone(&commands);
                let posted = scheduler.spawn_boxed(
                    t3dd_tasks::Band::Service,
                    t3dd_tasks::TaskTraits::default(),
                    Box::new(move |_context| {
                        let _emitted = emit_one(&emitter, topic);
                    }),
                );
                wake.wake();
                let answer = posted.ok().and_then(|_task| {
                    let mut answer = None;
                    // Past its deadline the read is answered all the same: past twice, never.
                    let _came = until_within(
                        Duration::from_millis(EVENT_WAIT_MS).saturating_mul(2),
                        TEST_PAUSE,
                        &mut || {
                            answer = commands.service_waits(&mut reader).first().map(|envelope| {
                                t3dd_command::test_support::envelope_json(&commands, envelope)
                            });
                            answer.is_some()
                        },
                    );
                    answer
                });
                let waited = asked.elapsed();
                ask_stop(&commands);
                (waits, answer, waited)
            })
        };
        run_to_its_end(&mut engine);
        let (waits, answer, waited) = driver.join().unwrap_or_else(|_| panic!("the driver ends"));
        let _report = engine.stop();
        assert!(waits, "the read waits");
        let Some(answer) = answer else {
            panic!("the task was refused, or the read never answered");
        };
        assert_eq!(
            answer["result"]["events"].as_array().map(Vec::len),
            Some(1),
            "the read answered after {waited:?}: {answer}"
        );
        assert!(
            waited < Duration::from_millis(EVENT_WAIT_MS),
            "the read answered at its deadline: {waited:?}"
        );
    }

    /// Fixed (test): the most changes of workers a host of a test says between two looks.
    const EVENTS_AT_MOST: usize = 16;

    /// The workers of service alone change by an application of `task.*` that ends on a host at
    /// rest, the pump long gone by: `task.workers.changed` comes to who waits for it. Fault
    /// caught: the pump not asked again at the end of the application, the event kept until
    /// something else wakes the host.
    #[test]
    fn the_workers_changed_are_told_on_a_host_at_rest() {
        let _alone = ONE_AT_A_TIME.locked();
        let (mut engine, _folder) = engine_with(
            "workers-told",
            &["--set=task.frame_workers=1", "--set=task.service_workers=1"],
        );
        let commands = commands_of(&engine);
        let (_topic, mut heard) = heard_by_the_host(&commands, "task.workers.changed");
        let Some(control) = engine
            .running
            .as_ref()
            .map(|running| running.scheduler.control())
        else {
            panic!("the engine runs");
        };
        let driver = {
            let commands = Arc::clone(&commands);
            std::thread::spawn(move || {
                let asleep = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                    crate::test_support::main_asleep(
                        &commands,
                        &mut t3dd_command::test_support::interface_person(),
                    )
                });
                // What the start left to tell is told, and the pump gone by, before the change.
                let _left = until_within(HALF_SECOND, TEST_PAUSE, &mut || false);
                let _start = heard.since(&commands, EVENTS_AT_MOST);
                let _topology = crate::tasks::upkeep::apply_task_values(
                    &control,
                    Some(t3dd_tasks::SchedulerConfig {
                        frame_workers: t3dd_tasks::Count::Set(1),
                        service_workers: t3dd_tasks::Count::Set(2),
                        ..t3dd_tasks::SchedulerConfig::default()
                    }),
                );
                let told = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                    !heard.since(&commands, EVENTS_AT_MOST).is_empty()
                });
                ask_stop(&commands);
                (asleep, told)
            })
        };
        run_to_its_end(&mut engine);
        let (asleep, told) = driver.join().unwrap_or_else(|_| panic!("the driver ends"));
        let _report = engine.stop();
        assert!(asleep, "the host is at rest");
        assert!(told, "the change of the workers is told");
    }

    /// Fixed (test): how long the task of a test holds the one worker of the frame, a lot of
    /// steps out meanwhile.
    const HELD_FRAME: Duration = Duration::from_millis(200);

    /// Fixed (test): the most waits a stop of a test may skip while a lot it awaits is out:
    /// far under what a wait skipped at each turn makes in `HELD_FRAME` (hundreds of thousands),
    /// far over what a stop that waits makes.
    const STOP_SKIPS_MOST: u64 = 1_000;

    /// What the conductor of the engine of `commands` says of itself, read by the shared aid
    /// (`crate::test_support::ran_loop_look`); a loop that never ran a cycle, or a status that
    /// answers wrong, is an error that says it.
    fn look_of(commands: &t3dd_command::Registry) -> Result<crate::test_support::LoopLook, String> {
        crate::test_support::ran_loop_look(
            commands,
            &mut t3dd_command::test_support::interface_person(),
        )
    }

    /// The drain of the stop, while a lot is out and an emitter on another thread keeps the mark
    /// « something waits for the sorter » raised, waits between its turns: the pass due is made
    /// at the look before the wait, never asked of a cycle that the drain does not run
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Fault posed: the look before the wait that asks a cycle for a
    /// pass due → each turn of the drain skips its wait, a core at work until the lot is back.
    #[test]
    fn a_stop_with_a_lot_out_and_events_waiting_never_turns_empty() {
        let _alone = ONE_AT_A_TIME.locked();
        let (mut engine, _folder) =
            engine_with("drain-events", &[IN_PLAY, "--set=task.frame_workers=1"]);
        let commands = commands_of(&engine);
        let (topic, _kept) = heard_by_the_host(&commands, "job.progress");
        let Some(scheduler) = engine
            .running
            .as_ref()
            .map(|running| Arc::clone(&running.scheduler))
        else {
            panic!("the engine runs");
        };
        let ran = Arc::new(AtomicBool::new(true));
        let emitter = {
            let (commands, ran) = (Arc::clone(&commands), Arc::clone(&ran));
            std::thread::spawn(move || {
                // Runs on, the stop of the run asked, until the run returned.
                let held = Arc::new(AtomicBool::new(false));
                let holding = Arc::clone(&held);
                let posted = scheduler.spawn_boxed(
                    t3dd_tasks::Band::Frame,
                    t3dd_tasks::TaskTraits::default(),
                    Box::new(move |_context| {
                        holding.store(true, Ordering::Release);
                        std::thread::sleep(HELD_FRAME);
                    }),
                );
                assert!(posted.is_ok(), "the task that holds the worker is posted");
                let began = Instant::now();
                let _held = until_within(HELD_FRAME, TEST_PAUSE, &mut || {
                    held.load(Ordering::Acquire)
                        && look_of(&commands).is_ok_and(|look| look.in_flight() > 0)
                });
                let mut asked = false;
                while ran.load(Ordering::Acquire) {
                    if !asked && began.elapsed() >= HELD_FRAME / 4 {
                        asked = true;
                        ask_stop(&commands);
                    }
                    let _emitted = emit_one(&commands, topic);
                    std::thread::yield_now();
                }
            })
        };
        run_to_its_end(&mut engine);
        ran.store(false, Ordering::Release);
        assert!(emitter.join().is_ok(), "the emitter ends");
        let report = engine.stop();
        let Some(status) = report.conductor else {
            panic!("the conductor gave its last counts");
        };
        assert!(
            status.tally.sleeps_skipped <= STOP_SKIPS_MOST,
            "{} waits skipped: the drain turned empty",
            status.tally.sleeps_skipped
        );
    }

    /// Fixed (test): the interval between two passes at rest of a test at rest
    /// (`event.sort_interval_us`): long beside a cycle and beside the lateness of a wake of the
    /// system, so that cycles are counted in intervals.
    const REST_INTERVAL: Duration = Duration::from_millis(50);

    /// Fixed (test): how long the emitter without end of a test at rest emits: twenty intervals.
    const RELENTLESS: Duration = Duration::from_secs(1);

    /// Fixed (test): the cycles beyond one an interval a test at rest allows: the first pass,
    /// the last, a wake of the journal or of the pressure meanwhile.
    const REST_CYCLES_MARGIN: u64 = 4;

    /// Fixed (test): how long a host stays fully at rest (`crate::test_support::at_rest`), its
    /// cycles the same, before a test at rest counts: three intervals, long beside a look of the
    /// driver, so that the work the start left in flight is seen.
    const FULL_REST_QUIET: Duration = REST_INTERVAL.saturating_mul(3);

    /// Waits until the engine of `commands` rests fully, its cycles the same, for
    /// `FULL_REST_QUIET`, at most `TEST_WAIT_LIMIT`: its cycles then.
    fn cycles_at_full_rest(commands: &t3dd_command::Registry) -> Result<u64, String> {
        let began = Instant::now();
        crate::test_support::at_rest(
            commands,
            &mut t3dd_command::test_support::interface_person(),
            crate::test_support::RestWait {
                count: crate::test_support::RestCount::Cycles,
                full: true,
                quiet: FULL_REST_QUIET,
                look: TEST_PAUSE,
                spent: &mut || {
                    (began.elapsed() > TEST_WAIT_LIMIT)
                        .then(|| format!("{TEST_WAIT_LIMIT:?} spent"))
                },
            },
        )
    }

    /// At rest, an emitter on another thread that never stops costs the conductor one cycle an
    /// interval: its wait without end is bounded by the end of the interval of the last pass,
    /// and no emitter wakes it before. Fault posed: the wait left without end and the word as it
    /// was → a wake and two cycles an interval.
    ///
    /// Counted from a full rest (`cycles_at_full_rest`): what the start left in flight is not the
    /// emitter's (seen under load: the measure of the costs of the propagation ended in the
    /// count, its lot and its return with it).
    #[test]
    fn an_emitter_without_end_at_rest_costs_one_cycle_an_interval() {
        let _alone = ONE_AT_A_TIME.locked();
        let interval =
            sort_interval_argument(u64::try_from(REST_INTERVAL.as_micros()).unwrap_or(u64::MAX));
        let (mut engine, _folder) = engine_with("relentless-at-rest", &[&interval]);
        let commands = commands_of(&engine);
        let (topic, _kept) = heard_by_the_host(&commands, "job.progress");
        let driver = {
            let commands = Arc::clone(&commands);
            std::thread::spawn(move || {
                let before = match cycles_at_full_rest(&commands) {
                    Ok(cycles) => cycles,
                    Err(said) => {
                        ask_stop(&commands);
                        return Err(said);
                    }
                };
                let began = Instant::now();
                while began.elapsed() < RELENTLESS {
                    let _emitted = emit_one(&commands, topic);
                }
                let after = look_of(&commands);
                let ran = began.elapsed();
                ask_stop(&commands);
                Ok((after?.cycles() - before, ran))
            })
        };
        run_to_its_end(&mut engine);
        let counted = driver.join().unwrap_or_else(|_| panic!("the driver ends"));
        let _report = engine.stop();
        let (cycles, ran) = counted.unwrap_or_else(|said| panic!("a full rest: {said}"));
        let intervals = u64::try_from(ran.as_micros() / REST_INTERVAL.as_micros()).unwrap_or(0);
        assert!(
            cycles <= intervals + REST_CYCLES_MARGIN,
            "{cycles} cycles in {ran:?}, more than one an interval ({intervals})"
        );
    }

    /// A wait until an instant at rest, while the interval of the last pass runs, is said to the
    /// emitters as it is: an event emitted just after the look before that wait, when the wait
    /// ends past an interval from it, wakes the conductor, so that the event is sorted within
    /// an interval at rest (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Fault posed: the word « not
    /// waiting » for a wait that ends within an interval of the end of the interval of the last
    /// pass → no wake, the event sorted at the end of the wait, past an interval.
    #[test]
    fn an_event_after_the_look_before_a_wait_is_served_within_the_interval() {
        let mut harness = harness();
        let commands = Arc::clone(&harness.services.recipes.commands);
        let (topic, _kept) = heard_by_the_host(&commands, "job.finished");
        let rest = harness.facade_sorter(&commands);
        let emit = || emit_one(&commands, topic);
        // A pass at rest at the look before a wait: its interval runs from now.
        assert!(emit(), "the event is emitted");
        let Some(next) = harness.services.before_wait(None, false) else {
            panic!("the wait without end is bounded by the interval of the pass");
        };
        harness.services.after_wait();
        // A wait that ends within an interval of `next`, half an interval past it: past an
        // interval from now.
        let interval = commands.event_sort_interval();
        let until = next.saturating_add(NanoDuration(interval.0 / 2));
        assert_eq!(
            harness.services.before_wait(Some(until), false),
            None,
            "no event waits: the wait is the conductor's"
        );
        assert!(emit(), "the event is emitted");
        let woken = rest.wake_needed();
        harness.services.after_wait();
        assert!(
            woken,
            "the emitter wakes a wait that would hold its event past an interval"
        );
    }

    /// The listener of `engine.stopped_on_panic` on the registry of a harness: its registry and
    /// what it heard there (`Heard`, which fails the test on an event lost).
    struct PanicsHeard {
        commands: Arc<t3dd_command::Registry>,
        heard: t3dd_command::test_support::Heard,
    }

    impl PanicsHeard {
        /// Subscribes to `engine.stopped_on_panic` on the registry of `harness`; a topic not
        /// declared, the subscription refused or the sorter taken fails the test.
        fn of(harness: &Harness) -> Self {
            let commands = Arc::clone(&harness.services.recipes.commands);
            let heard =
                t3dd_command::test_support::Heard::of(&commands, &["engine.stopped_on_panic"])
                    .unwrap_or_else(|said| panic!("{said}"));
            Self { commands, heard }
        }

        /// What `engine.stopped_on_panic` told after `outcome` of a run of `owner` came back to
        /// the facade of `harness`, every event so far, and the cause of the stop asked, if any.
        fn after(
            &mut self,
            harness: &mut Harness,
            owner: RunOwner,
            outcome: RunOutcome,
        ) -> (Vec<t3dd_command::EventPayload>, Option<crate::ExitCause>) {
            harness.services.run_failed(owner, outcome);
            (self.told(), self.asked())
        }

        /// Every event `engine.stopped_on_panic` told so far.
        fn told(&mut self) -> Vec<t3dd_command::EventPayload> {
            self.heard
                .all(&self.commands, PANICS_READ_AT_MOST)
                .into_iter()
                .map(|(_, words)| words)
                .collect()
        }

        /// The cause of the stop asked, if any, taken.
        fn asked(&self) -> Option<crate::ExitCause> {
            t3dd_command::published::<crate::engine_commands::StopAsk>(&self.commands)
                .and_then(crate::engine_commands::StopAsk::take)
        }
    }

    /// A panic of a node of the template of the main track stops the engine: the run that
    /// failed on it, given back to the facade by the conductor, tells `engine.stopped_on_panic`
    /// with the source `template_node` and asks the stop on the panic; a run of another track,
    /// or one that failed on another fault, asks nothing (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn engine_stops_in_order_on_a_template_node_panic() {
        let mut harness = harness();
        let mut heard = PanicsHeard::of(&harness);
        let failed = |origin, code| RunOutcome::Failed {
            node: "frame.step.boundary",
            origin,
            code,
        };
        let other = heard.after(
            &mut harness,
            RunOwner::Track(OTHER),
            failed(NodeOrigin::Template, t3dd_tasks::graph_codes::NODE_PANICKED),
        );
        assert_eq!(other, (Vec::new(), None), "another track stops nothing");
        let fault = heard.after(
            &mut harness,
            RunOwner::Track(TrackId::MAIN),
            failed(NodeOrigin::Template, t3dd_tasks::codes::JOB_PANICKED),
        );
        assert_eq!(fault, (Vec::new(), None), "another fault stops nothing");
        let (told, asked) = heard.after(
            &mut harness,
            RunOwner::Track(TrackId::MAIN),
            failed(NodeOrigin::Template, t3dd_tasks::graph_codes::NODE_PANICKED),
        );
        assert_eq!(asked, Some(crate::ExitCause::StoppedOnPanic));
        assert_eq!(
            told.iter().map(|words| words[0]).collect::<Vec<_>>(),
            [crate::engine_commands::FROM_A_TEMPLATE_NODE],
            "told once, from a node of the template: {told:?}"
        );
    }

    /// A panic of a node of the template of the graph of an image of an output stage stops the
    /// engine as one of the main track does: `engine.stopped_on_panic` says the source
    /// `template_node`, and the stop on the panic is asked; a panic of the image is never
    /// swallowed (DEC-090, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn engine_stops_on_a_template_node_panic_of_an_image() {
        let mut harness = harness();
        let mut heard = PanicsHeard::of(&harness);
        let (told, asked) = heard.after(
            &mut harness,
            RunOwner::Output(STAGE),
            RunOutcome::Failed {
                node: "frame.image.publish",
                origin: NodeOrigin::Template,
                code: t3dd_tasks::graph_codes::NODE_PANICKED,
            },
        );
        assert_eq!(asked, Some(crate::ExitCause::StoppedOnPanic));
        assert_eq!(
            told.iter().map(|words| words[0]).collect::<Vec<_>>(),
            [crate::engine_commands::FROM_A_TEMPLATE_NODE],
            "told once, from a node of the template: {told:?}"
        );
    }

    /// A panic of a system of the main track under `task.panic.on_system = stop` stops the
    /// engine: its run failed on it, `engine.stopped_on_panic` says the source `system`, of the
    /// application (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn engine_stops_in_order_on_a_system_panic_when_on_system_is_stop() {
        let mut harness = harness();
        let mut heard = PanicsHeard::of(&harness);
        let (told, asked) = heard.after(
            &mut harness,
            RunOwner::Track(TrackId::MAIN),
            RunOutcome::Failed {
                node: "game.moves",
                origin: NodeOrigin::System,
                code: t3dd_tasks::graph_codes::NODE_PANICKED,
            },
        );
        assert_eq!(asked, Some(crate::ExitCause::StoppedOnPanic));
        assert_eq!(
            told.iter()
                .map(|words| (words[0], words[3]))
                .collect::<Vec<_>>(),
            [(
                crate::engine_commands::FROM_A_SYSTEM,
                crate::engine_commands::PANIC_OF_THE_APPLICATION
            )],
            "told once, from a system of the application: {told:?}"
        );
    }

    /// A panic of a worker under `task.panic.on_system = stop` wakes the conductor at rest, and
    /// its next look at what the main track waits for reads it and stops the engine: told once,
    /// from a worker, the stop on the panic asked; a look after reads nothing more. No lot comes
    /// back, so that the pump of the scheduler is never posted (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, decision
    /// of the maintainer of 2026-12-10). Faults posed: the panic not read at the look → nothing
    /// told; no wake for a panic → the conductor asleep is never woken.
    #[test]
    fn a_worker_panic_wakes_the_conductor_whose_next_look_stops_the_engine() {
        let harness = harness_with(
            "\"task.service_class\" = \"standard\"\n\"task.panic.on_system\" = \"stop\"\n",
        );
        let mut heard = PanicsHeard::of(&harness);
        let scheduler = Arc::clone(&harness.services.scheduler);
        let before = harness.counter.wakes(0);
        let panics = scheduler.stopping_worker_panic_count();
        let posted = scheduler.spawn_boxed(
            t3dd_tasks::Band::Frame,
            t3dd_tasks::TaskTraits::default(),
            Box::new(|_context| panic!("the trial panic of a worker")),
        );
        assert!(posted.is_ok(), "the task that panics is posted");
        assert!(
            harness.counter.wakes(before + 1) > before,
            "the conductor at rest is woken by the panic"
        );
        assert!(
            scheduler.stopping_worker_panic_count() > panics,
            "the panic is counted before the wake"
        );
        let _demand = harness.services.pending(TrackId::MAIN);
        let told: Vec<_> = heard.told().into_iter().map(|words| words[0]).collect();
        assert_eq!(
            told,
            [crate::engine_commands::FROM_A_WORKER],
            "told once, from a worker"
        );
        assert_eq!(heard.asked(), Some(crate::ExitCause::StoppedOnPanic));
        let _again = harness.services.pending(TrackId::MAIN);
        assert_eq!(heard.told().len(), 1, "a look after reads nothing more");
        assert!(
            !crate::tasks::upkeep::pump_posted(),
            "the pump of the scheduler was never posted"
        );
    }

    /// A panic of a worker under `task.panic.on_system = suspend` stops nothing, and leaves the
    /// conductor at rest: no wake for it, so that a task that panics at each pass never keeps
    /// the host from its rest (DEC-080); counted all the same. Fault posed: the host woken for
    /// every panic → one wake.
    #[test]
    fn a_worker_panic_under_suspend_leaves_the_conductor_at_rest() {
        let harness = harness_with(
            "\"task.service_class\" = \"standard\"\n\"task.panic.on_system\" = \"suspend\"\n",
        );
        let scheduler = Arc::clone(&harness.services.scheduler);
        let before = harness.counter.wakes(0);
        let panics = || {
            let status = scheduler.status();
            status.worker_panics_application + status.worker_panics_engine
        };
        let before_panic = panics();
        let posted = scheduler.spawn_boxed(
            t3dd_tasks::Band::Frame,
            t3dd_tasks::TaskTraits::default(),
            Box::new(|_context| panic!("the trial panic of a worker")),
        );
        assert!(posted.is_ok(), "the task that panics is posted");
        wait_until(
            || panics() != before_panic,
            "the panic of the worker",
            TEST_WAIT_LIMIT,
        );
        assert_eq!(
            harness.counter.wakes(0),
            before,
            "the conductor at rest is not woken by a panic that stops nothing"
        );
    }

    /// The body of a compilation and of an application that panic still end: the compilation
    /// posts its end (`task.job_panicked`), gives its recipe back and raises `COMPILED`; the
    /// application gives the state back, and the stop returns (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_job_that_ends_badly_still_ends() {
        let mut harness = harness();
        let board = harness.board();
        harness.recipe_for(AuthorityCheck::Remote);
        assert!(board.take(ModuleDemand::RECIPE_READY));
        let job = CompileJob {
            recipes: Arc::clone(&harness.services.recipes),
            board: Arc::clone(&board),
            out: Arc::clone(&harness.services.compiled),
            panics: true,
        };
        assert!(
            catch_unwind(AssertUnwindSafe(|| compile_body(job))).is_err(),
            "the trial compilation panicked"
        );
        assert!(board.demand().contains(ModuleDemand::COMPILED));
        let Some(compiled) = harness.services.compiled.pop() else {
            panic!("the compilation posted its end");
        };
        assert!(
            matches!(compiled.end, CompileEnd::Refused(code) if code == t3dd_tasks::codes::JOB_PANICKED),
            "the end says the panic"
        );
        // The recipe came back: node S3 builds the next.
        harness.recipe_for(AuthorityCheck::Off);
        // The application.
        let applying = Arc::clone(&harness.services.applying);
        harness.values_deposited();
        assert!(applying.begin(&board), "the state is taken");
        let job = ApplyJob {
            values: Arc::clone(&harness.services.task_values),
            control: harness.services.scheduler.control(),
            applying: Arc::clone(&applying),
            board: Arc::clone(&board),
            topology: None,
            copies: None,
            trial: Some(Arc::new(ApplyTrial {
                panics: true,
                ..ApplyTrial::default()
            })),
        };
        assert!(
            catch_unwind(AssertUnwindSafe(|| apply_body(job))).is_err(),
            "the trial application panicked"
        );
        let stopper = std::thread::spawn(move || applying.stop(&mut || false));
        wait_until(|| stopper.is_finished(), "the stop returned", MARGIN);
        drop(stopper.join());
    }

    /// Fixed (test): the most events of `world.track.*` a test reads.
    const TRACK_EVENTS_READ_AT_MOST: usize = 8;

    impl Harness {
        /// The facade makes worlds born on tracks of their own, as the start gives it: the rules
        /// of the main world, the rate of the main track.
        fn births_on(&mut self) {
            self.births_named(crate::settings::foundation::DEFAULT_TRACK_NAMES);
        }

        /// The same, the births giving at most `names` names new to the process.
        fn births_named(&mut self, names: u32) {
            let rate = main_rate(self.settings.registry());
            let name = t3dd_collections::intern("born")
                .unwrap_or_else(|refused| panic!("the name of the track: {refused:?}"));
            let spec = t3dd_frame::track::TrackSpec {
                name,
                rate,
                step_mode: t3dd_frame::clock::StepMode::Fixed,
                paused: true,
                role: t3dd_frame::track::TrackRole::Authority,
            };
            let main = t3dd_base::test_support::name_key("main");
            self.services.births = Some(WorldBirths::new(
                self.asks(),
                (*self.world.rules(), spec),
                main,
                name,
                names,
            ));
        }

        /// `births_on`, and what hears `topic` from then: the registry it hears.
        fn births_heard(
            &mut self,
            topic: &str,
        ) -> (
            Arc<t3dd_command::Registry>,
            t3dd_command::test_support::Heard,
        ) {
            self.births_on();
            let commands = Arc::clone(&self.services.recipes.commands);
            let heard = t3dd_command::test_support::Heard::of(&commands, &[topic])
                .unwrap_or_else(|said| panic!("{said}"));
            (commands, heard)
        }

        /// A birth asked under `name`, carried by the lot of the main track and placed at `place`
        /// by node S2, the lot back without the host: the host, kept out.
        fn carried_without_the_host(
            &mut self,
            name: Option<t3dd_base::NameKey>,
            place: Option<TrackId>,
        ) -> Option<Box<dyn core::any::Any + Send>> {
            assert!(self.asks().ask(None, name).is_some(), "the birth is asked");
            let mut main = self.carried();
            if let Some(birth) = main.births.first_mut() {
                birth.place = place;
            }
            let host = main.load.take();
            self.services.give_back(main);
            host
        }

        /// The host kept out by `carried_without_the_host`, back with a later lot of the main
        /// track.
        fn host_back(&mut self, host: Option<Box<dyn core::any::Any + Send>>) {
            let mut back = ServiceBundle::new(TrackId::MAIN, ServiceDemand::NONE);
            back.load = host;
            self.services.give_back(back);
        }

        /// The asks of the births of the harness.
        fn asks(&self) -> Arc<TrackAsks> {
            match t3dd_command::published::<Arc<TrackAsks>>(&self.sink.commands) {
                Some(asks) => Arc::clone(asks),
                None => panic!("a host with a conductor publishes the asks of the births"),
            }
        }

        /// A track asked by `world.track.open`, as its handler deposits it: the lot of the main
        /// track takes the request, its return posts the preparation, whose end raises the
        /// board; the next lot of the main track carries the birth, given back with `made`
        /// written to it, as node S2 and the conductor write it.
        fn born(&mut self, made: impl FnOnce(&mut TrackBirth)) {
            self.born_asked(None, None, made);
        }

        /// The same, the birth asked at `rate` and under `name`.
        fn born_asked(
            &mut self,
            rate: Option<t3dd_base::Rate>,
            name: Option<t3dd_base::NameKey>,
            made: impl FnOnce(&mut TrackBirth),
        ) {
            assert!(self.asks().ask(rate, name).is_some(), "the birth is asked");
            let mut main = self.carried();
            let Some(birth) = main.births.first_mut() else {
                panic!("the birth travels in the lot");
            };
            made(birth);
            self.services.give_back(main);
        }

        /// The lot of the main track that carries the birth asked last, prepared: taken, not
        /// given back.
        fn carried(&mut self) -> ServiceBundle {
            let main = self.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
            assert!(main.births.is_empty(), "not prepared yet");
            self.services.give_back(main);
            assert!(
                self.raised(ModuleDemand::TRACKS, MARGIN),
                "the preparation ended"
            );
            assert!(
                self.services
                    .pending(TrackId::MAIN)
                    .contains(ServiceDemand::TRACKS),
                "the lot of the main track asked"
            );
            let mut main = self.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
            assert_eq!(main.births.len(), 1, "the birth travels in the lot");
            let Some(birth) = main.births.first_mut() else {
                panic!("the birth travels in the lot");
            };
            assert!(
                birth.graphs.step.is_some() && birth.graphs.service.is_some(),
                "born with its two graphs"
            );
            main
        }

        /// A birth made at `OTHER` by node S2, its values resolved there.
        fn born_at_other(&mut self) {
            let _copies = self.settings.registry_mut().track_born(OTHER, None, None);
            self.born(|birth| birth.place = Some(OTHER))
        }

        /// Whether the host holds the world of `track`.
        fn holds(&self, track: TrackId) -> bool {
            self.services
                .host
                .as_deref()
                .is_some_and(|host| host.holds_world_graph(track))
        }

        /// The mode `written` written to the track of `track` at the lot of the settings of the
        /// instant `at`: the recipes of the worlds other than the main one node S3 built then.
        fn mode_written(&mut self, track: TrackId, written: AuthorityCheck, at: u64) -> u32 {
            let write = t3dd_settings::test_support::session_write(
                EcsAuthoritySettings::CHECK,
                Address::Track(TrackName::Id(track)),
                written.to_value(),
            );
            self.settings_lot(at, Some(write)).world_recipes_built
        }
    }

    /// A world asked by `world.track.open` is prepared in the background, carried to node S2 by
    /// the lot of the main track, and held by the host at the return of that lot
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`); `world.track.opened` says the track born.
    #[test]
    fn a_birth_is_carried_by_the_main_lot_and_held() {
        let mut harness = harness();
        let (commands, mut heard) = harness.births_heard("world.track.opened");
        harness.born_at_other();
        assert!(harness.holds(OTHER), "the world born is held");
        let told = heard_words(&mut heard, &commands);
        assert_eq!(told, vec![[1, u64::from(OTHER.to_raw()), 0, 0, 0, 0]]);
    }

    /// A world born follows the waits `step_graph` of its track: a mode written to its track
    /// builds the recipe of its graph of steps, as for any world the host holds
    /// (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md` precision 57).
    #[test]
    fn a_world_born_follows_its_step_graph_waits() {
        let mut harness = harness();
        harness.births_on();
        harness.born_at_other();
        assert_eq!(harness.mode_written(OTHER, AuthorityCheck::Remote, 1), 1);
    }

    /// A birth refused at node S2 is never held: the place it never took holds no world, and
    /// `world.track.opened` says the refusal.
    #[test]
    fn a_birth_refused_is_never_held() {
        let mut harness = harness();
        let (commands, mut heard) = harness.births_heard("world.track.opened");
        // Refused at node S2: its place stays written, never taken.
        harness.born(|birth| {
            birth.place = Some(OTHER);
            birth.refused = Some(t3dd_base::EngineError::new(
                t3dd_frame::track::codes::TRACK_LIMIT,
                t3dd_base::message!("the trial table is full"),
            ));
        });
        assert!(!harness.holds(OTHER));
        assert_eq!(
            harness
                .services
                .host
                .as_deref()
                .map(ModuleHost::worlds_held),
            Some(0)
        );
        let told: Vec<_> = heard_words(&mut heard, &commands)
            .into_iter()
            .map(|words| words[1])
            .collect();
        assert_eq!(told, vec![u64::MAX], "said refused");
    }

    /// The world of a track the conductor removed is let go by the host, at once when the host
    /// is home, at the return of the lot of the main track when it is lent
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): it builds no recipe more, so that no common value
    /// waits for its graphs and no `Reloaded` is held back for it (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md` precision 57 point 5);
    /// `world.track.closed` says it.
    #[test]
    fn a_world_removed_holds_back_no_reloaded() {
        let mut harness = harness();
        let (commands, mut heard) = harness.births_heard("world.track.closed");
        harness.born_at_other();
        assert!(harness.holds(OTHER));
        // Removed while the host is lent: let go at the return of the lot.
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
        harness.services.track_removed(OTHER);
        harness.services.give_back(main);
        assert!(!harness.holds(OTHER), "let go once the host is home");
        // A wait of its track moves nothing: no recipe is built for it.
        assert_eq!(harness.mode_written(OTHER, AuthorityCheck::Remote, 1), 0);
        let told = heard_words(&mut heard, &commands);
        assert_eq!(told, vec![[u64::from(OTHER.to_raw()), 1, 0, 0, 0, 0]]);
    }

    /// A track asked at another rate than the main track's is born at it: its description
    /// carries the rate asked, which its clock steps at (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_track_born_at_another_rate_steps_at_it() {
        let mut harness = harness();
        harness.births_on();
        let main_rate = main_rate(harness.settings.registry());
        let asked = t3dd_base::Rate::whole(main_rate.num() / main_rate.den() / 2);
        assert_ne!(asked, main_rate);
        let mut born_at = None;
        harness.born_asked(Some(asked), None, |birth| {
            born_at = Some(birth.spec.rate);
            birth.place = Some(OTHER);
        });
        assert_eq!(born_at, Some(asked), "born at the rate asked");
        // Its steps last twice the main track's, to the nanosecond each is rounded to.
        let step = t3dd_frame::clock::SimStep::of_rate(asked).duration_ns;
        let main_step = t3dd_frame::clock::SimStep::of_rate(main_rate).duration_ns;
        assert!(
            step.abs_diff(main_step * 2) <= 1,
            "its steps last {step} ns, the main track's {main_step} ns"
        );
    }

    /// A name a living track holds is refused to a new track: `world.track.opened` says the
    /// refusal and its code, and nothing is prepared for it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_name_taken_is_refused() {
        let mut harness = harness();
        let (commands, mut heard) = harness.births_heard("world.track.opened");
        let name = t3dd_base::test_support::name_key("preview");
        let _copies = harness
            .settings
            .registry_mut()
            .track_born(OTHER, Some(name), None);
        harness.born_asked(None, Some(name), |birth| birth.place = Some(OTHER));
        assert!(harness.holds(OTHER));
        // The same name again, while the track lives.
        assert!(harness.asks().ask(None, Some(name)).is_some());
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
        harness.services.give_back(main);
        assert!(
            !harness.raised(ModuleDemand::TRACKS, NO_WAKE_WAIT),
            "nothing prepared"
        );
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
        assert!(main.births.is_empty(), "no birth carried");
        harness.services.give_back(main);
        let told: Vec<_> = heard_words(&mut heard, &commands)
            .into_iter()
            .map(|words| (words[1], words[2]))
            .collect();
        let taken = code_head(Some(TRACK_NAME_TAKEN));
        assert_eq!(
            told,
            vec![(u64::from(OTHER.to_raw()), 0), (u64::MAX, taken)],
            "born, then refused by its code"
        );
    }

    /// The names new to the process the births give are bounded (`engine.track_names`): one past
    /// the bound is refused by its code, and never written in the table of names; a name known
    /// already is given all the same. The journal says the first refusal, and no other.
    #[test]
    fn a_new_name_past_the_bound_is_refused_and_never_kept() {
        let mut harness = harness();
        let (commands, mut heard) = harness.births_heard("world.track.opened");
        harness.births_named(1);
        let name_key = t3dd_base::test_support::name_key;
        let (first, past) = ("births_bound_first", "births_bound_past");
        assert_eq!(t3dd_collections::find_name(first), None);
        harness.born_asked(None, Some(name_key(first)), |birth| {
            birth.place = Some(OTHER);
        });
        assert!(t3dd_collections::find_name(first).is_some());
        let before = t3dd_journal::newest_sequence();
        // Three births asked, two under one new name more, the last under one known.
        assert!(harness.asks().ask(None, Some(name_key(past))).is_some());
        let again = "births_bound_again";
        assert!(harness.asks().ask(None, Some(name_key(again))).is_some());
        harness.born_asked(None, Some(name_key("born")), |_untouched| {});
        assert_eq!(t3dd_collections::find_name(past), None, "never kept");
        assert_eq!(t3dd_collections::find_name(again), None, "never kept");
        assert!(t3dd_journal::test_support::settle_within(
            t3dd_base::test_support::TEST_WAIT_LIMIT
        ));
        let said =
            |text| t3dd_journal::test_support::count_after(before, Some(crate::CHANNEL), text).0;
        let setting = crate::settings::foundation::EngineSettings::TRACK_NAMES_NAME;
        assert_eq!((said(past), said(setting)), (1, 1), "said once");
        // The line of every birth refused too, which names the code.
        assert_eq!(said(TRACK_NAMES_FULL.as_str()), 1, "its code said once");
        let told: Vec<_> = heard_words(&mut heard, &commands)
            .into_iter()
            .map(|words| (words[1], words[2]))
            .collect();
        assert_eq!(
            told,
            vec![
                (u64::from(OTHER.to_raw()), 0),
                (u64::MAX, code_head(Some(TRACK_NAMES_FULL))),
                (u64::MAX, code_head(Some(TRACK_NAMES_FULL)))
            ]
        );
    }

    /// The words of every event `heard` heard on `commands` since it subscribed.
    fn heard_words(
        heard: &mut t3dd_command::test_support::Heard,
        commands: &t3dd_command::Registry,
    ) -> Vec<t3dd_command::EventPayload> {
        heard
            .all(commands, TRACK_EVENTS_READ_AT_MOST)
            .into_iter()
            .map(|(_, words)| words)
            .collect()
    }

    /// Two births asked before the recipe of the launch — the host builds no graph — are both
    /// answered refused: the first refused never leaves the next one waiting (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn births_asked_before_the_launch_are_all_answered() {
        let mut harness = harness_launched("\"task.service_class\" = \"standard\"\n", &[], false);
        let (commands, mut heard) = harness.births_heard("world.track.opened");
        let unborn = "births_never_made";
        let name = t3dd_base::test_support::name_key(unborn);
        assert!(harness.asks().ask(None, None).is_some());
        assert!(harness.asks().ask(None, Some(name)).is_some());
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
        harness.services.give_back(main);
        assert_eq!(
            t3dd_collections::find_name(unborn),
            None,
            "a birth refused writes no name"
        );
        let told: Vec<_> = heard_words(&mut heard, &commands)
            .into_iter()
            .map(|words| (words[1], words[2]))
            .collect();
        let refused = (
            u64::MAX,
            code_head(Some(t3dd_module::codes::WORLD_NOT_HELD)),
        );
        assert_eq!(told, vec![refused, refused], "both answered");
    }

    /// A birth a lot refused before it ran gives back untouched — no place, no refusal — goes
    /// with the next lot of the main track, never said refused (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_birth_given_back_untouched_goes_again() {
        let mut harness = harness();
        let (commands, mut heard) = harness.births_heard("world.track.opened");
        harness.born(|_untouched| {});
        assert!(
            heard_words(&mut heard, &commands).is_empty(),
            "nothing said"
        );
        let mut main = harness.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
        assert_eq!(main.births.len(), 1, "the birth goes again");
        let _copies = harness
            .settings
            .registry_mut()
            .track_born(OTHER, None, None);
        if let Some(birth) = main.births.first_mut() {
            birth.place = Some(OTHER);
        }
        harness.services.give_back(main);
        assert!(harness.holds(OTHER));
        assert_eq!(
            heard_words(&mut heard, &commands)
                .into_iter()
                .map(|words| words[1])
                .collect::<Vec<_>>(),
            vec![u64::from(OTHER.to_raw())]
        );
    }

    /// A world held at its birth is compared once with the registry: a mode of authority its
    /// track resolves that is not the one its graphs were compiled for — a value written before
    /// it was held — makes its recipe due at the next node S3, as a count of passes moved since
    /// its target was copied would (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_world_held_at_its_birth_is_compared_once() {
        let mut harness = harness();
        harness.births_on();
        let _copies = harness
            .settings
            .registry_mut()
            .track_born(OTHER, None, None);
        // Written before the world is held: no world takes it then.
        assert_eq!(harness.mode_written(OTHER, AuthorityCheck::Remote, 1), 0);
        harness.born(|birth| birth.place = Some(OTHER));
        assert!(harness.holds(OTHER));
        assert_eq!(harness.settings_lot(2, None).world_recipes_built, 1);
        // Once: a pass more builds nothing.
        assert_eq!(harness.settings_lot(3, None).world_recipes_built, 0);
    }

    /// A preparation whose post the scheduler refuses for a while gives its birth back: it is
    /// prepared at the next post, never lost (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_preparation_refused_for_a_while_is_posted_again() {
        let mut harness = harness();
        harness.births_on();
        harness.services.trial.posts_refused = 1;
        assert!(harness.asks().ask(None, None).is_some());
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
        harness.services.give_back(main);
        assert!(
            !harness.raised(ModuleDemand::TRACKS, NO_WAKE_WAIT),
            "nothing prepared: the post was refused"
        );
        // The next return of the main lot posts it again.
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::MODULES);
        harness.services.give_back(main);
        assert!(
            harness.raised(ModuleDemand::TRACKS, MARGIN),
            "prepared at the next post"
        );
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
        assert_eq!(main.births.len(), 1);
        harness.services.give_back(main);
    }

    /// The births a lot of the main track carried, back without the host, are answered — the
    /// world born, not held — and nothing is kept for them (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn births_back_without_the_host_are_answered() {
        let mut harness = harness();
        let (commands, mut heard) = harness.births_heard("world.track.opened");
        let host = harness.carried_without_the_host(None, Some(OTHER));
        assert_eq!(
            heard_words(&mut heard, &commands)
                .into_iter()
                .map(|words| (words[1], words[2]))
                .collect::<Vec<_>>(),
            vec![(
                u64::from(OTHER.to_raw()),
                code_head(Some(t3dd_module::codes::WORLD_NOT_HELD))
            )]
        );
        // The host back with a later lot: nothing more is said, nothing held.
        harness.host_back(host);
        let after = heard_words(&mut heard, &commands);
        assert_eq!(after.len(), 1, "nothing more said: {after:?}");
        assert!(!harness.holds(OTHER));
    }

    /// A removal asked twice before it ends is handed to one lot and answered once; ended, it may
    /// be asked again (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_close_asked_twice_is_answered_once() {
        let mut harness = harness();
        let (commands, mut heard) = harness.births_heard("world.track.closed");
        let board = harness.board();
        assert!(board.ask_track_close(OTHER));
        let mut main = harness.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
        assert_eq!(main.removals.len(), 1);
        assert!(!board.ask_track_close(OTHER), "asked already, not ended");
        // The conductor refuses it: a track it does not hold.
        if let Some(removal) = main.removals.first_mut() {
            removal.refused = Some(t3dd_base::EngineError::new(
                t3dd_frame::track::codes::UNKNOWN_TRACK,
                t3dd_base::message!("no such track"),
            ));
        }
        harness.services.give_back(main);
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
        assert!(main.removals.is_empty(), "handed once");
        harness.services.give_back(main);
        assert_eq!(heard_words(&mut heard, &commands).len(), 1, "answered once");
        assert!(board.ask_track_close(OTHER), "ended: asked again");
    }

    /// A birth a lot of the main track brings back without the host, and without having
    /// reached node S2 — no place, no refusal — goes with the next lot, never said refused
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_birth_back_untouched_without_the_host_goes_again() {
        let mut harness = harness();
        let (commands, mut heard) = harness.births_heard("world.track.opened");
        let host = harness.carried_without_the_host(None, None);
        assert!(
            heard_words(&mut heard, &commands).is_empty(),
            "nothing said"
        );
        harness.host_back(host);
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
        assert_eq!(main.births.len(), 1, "the birth goes again");
        harness.services.give_back(main);
    }

    /// A track born in a lot back without the host holds its name: a birth asked under that
    /// name is refused (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_name_born_without_the_host_is_taken() {
        let mut harness = harness();
        let (commands, mut heard) = harness.births_heard("world.track.opened");
        let name = t3dd_base::test_support::name_key("preview");
        let host = harness.carried_without_the_host(Some(name), Some(OTHER));
        harness.host_back(host);
        assert!(harness.asks().ask(None, Some(name)).is_some());
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
        harness.services.give_back(main);
        let told: Vec<_> = heard_words(&mut heard, &commands)
            .into_iter()
            .map(|words| (words[1], words[2]))
            .collect();
        assert_eq!(
            told,
            vec![
                (
                    u64::from(OTHER.to_raw()),
                    code_head(Some(t3dd_module::codes::WORLD_NOT_HELD))
                ),
                (u64::MAX, code_head(Some(TRACK_NAME_TAKEN)))
            ]
        );
    }

    /// A removal a lot brings back neither accepted nor refused — a lot that never reached the
    /// look of the conductor — is handed to the next lot, never left asked for ever
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_removal_back_unlooked_at_goes_again() {
        let mut harness = harness();
        harness.births_on();
        assert!(harness.board().ask_track_close(OTHER));
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
        assert_eq!(main.removals.len(), 1);
        harness.services.give_back(main);
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
        assert_eq!(main.removals.len(), 1, "handed again");
        harness.services.give_back(main);
    }

    /// A removal asked behind a call that waits for the world of its track goes after that call: a
    /// client that moves entities out of a track, then closes it, loses none. Fault caught: the
    /// removal handed at once, the track gone with what the call was to move.
    #[test]
    fn a_close_goes_behind_a_call_that_waits_for_its_world() {
        let mut harness = harness();
        harness.births_on();
        let commands = Arc::clone(&harness.services.recipes.commands);
        let limits = t3dd_command::PlayLimits::from_values(
            t3dd_command::PlayValues::default(),
            main_rate(harness.settings.registry()),
        );
        assert!(commands.open_track(OTHER, &limits).is_ok());
        t3dd_command::test_support::wait_for_world(&commands, OTHER);
        assert!(harness.board().ask_track_close(OTHER));
        for demand in [ServiceDemand::TRACKS, ServiceDemand::NONE] {
            let main = harness.services.take(TrackId::MAIN, demand);
            assert!(main.removals.is_empty(), "the call goes first");
            harness.services.give_back(main);
            let asked = harness.board().demand();
            assert!(!asked.contains(ModuleDemand::TRACKS), "no lot for the wait");
        }
        t3dd_command::test_support::world_wait_over(&commands);
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::NONE);
        harness.services.give_back(main);
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
        assert_eq!(main.removals.len(), 1, "then the removal");
        harness.services.give_back(main);
    }

    /// The removals of tracks the conductor said while the host was lent are said in the order
    /// it said them (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn removals_are_said_in_their_order() {
        let mut harness = harness();
        let (commands, mut heard) = harness.births_heard("world.track.closed");
        let third = TrackId::from_raw(2);
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
        harness.services.track_removed(OTHER);
        harness.services.track_removed(third);
        harness.services.give_back(main);
        let told: Vec<_> = heard_words(&mut heard, &commands)
            .into_iter()
            .map(|words| words[0])
            .collect();
        assert_eq!(
            told,
            vec![u64::from(OTHER.to_raw()), u64::from(third.to_raw())]
        );
    }

    /// The removal of a track past every place the limit gave is carried by the lot of the main
    /// track, the word of the board that holds it walked. Fault caught: the walk bounded by the
    /// limit alone, so that the removal is asked and never carried.
    #[test]
    fn a_close_past_the_limit_is_carried() {
        let mut harness =
            harness_with("\"task.service_class\" = \"standard\"\n\"frame.tracks.limit\" = 64\n");
        harness.births_on();
        let far = TrackId::from_raw(64);
        let board = harness.board();
        let mut asked = false;
        let allocated =
            t3dd_base::test_support::allocations_of!(|| asked = board.ask_track_close(far));
        assert!(asked, "asked for the first time");
        assert_eq!(allocated, 0, "a removal asked allocates nothing");
        let main = harness.services.take(TrackId::MAIN, ServiceDemand::TRACKS);
        let carried: Vec<_> = main.removals.iter().map(|removal| removal.track).collect();
        assert_eq!(carried, [far]);
        harness.services.give_back(main);
    }

    /// An engine whose cycles the test plays one by one, on its own thread.
    struct Driven {
        engine: super::super::LocalEngine,
        commands: Arc<t3dd_command::Registry>,
    }

    impl Driven {
        /// The running parts of the engine.
        fn running(&mut self) -> &mut super::super::Running {
            match self.engine.running.as_mut() {
                Some(running) => running,
                None => panic!("the engine runs"),
            }
        }

        /// Cycles until `done` gives something, looked at after each cycle.
        fn cycle_until<T>(
            &mut self,
            what: &str,
            mut done: impl FnMut(&t3dd_frame::conductor::FrameConductor) -> Option<T>,
        ) -> T {
            self.cycle_until_running(what, |running| done(&running.conductor))
        }

        /// Cycles until `done` gives something of the engine that runs, looked at after each.
        fn cycle_until_running<T>(
            &mut self,
            what: &str,
            mut done: impl FnMut(&super::super::Running) -> Option<T>,
        ) -> T {
            let clock = self.running().scheduler.clock();
            let mut found = None;
            wait_until(
                || {
                    let _report = self.cycle_at(clock.now());
                    found = done(self.running());
                    found.is_some()
                },
                what,
                TEST_WAIT_LIMIT,
            );
            found.unwrap_or_else(|| panic!("{what}"))
        }

        /// One cycle at `now`, an instant the test gives: what it did.
        fn cycle_at(&mut self, now: Nanos) -> t3dd_frame::conductor::CycleReport {
            let running = self.running();
            running
                .conductor
                .cycle(&running.scheduler, &mut running.services, now)
                .unwrap_or_else(|error| panic!("a cycle: {}", crate::error_text(&error)))
        }

        /// Cycles at `now`, an instant the test gives, until every lot is home and the loop sleeps
        /// to the due the host of the modules holds, after `served` services of the module that
        /// gives dues: that due.
        fn sleeps_to_its_due(&mut self, now: Nanos, served: u32) -> Nanos {
            let (mut deadline, mut due) = (None, None);
            let sleeps = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                deadline = self.cycle_at(now).deadline;
                let host = self.running().services.host.as_deref();
                due = host.and_then(|host| host.service_due());
                DUES_SERVED.load(Ordering::Acquire) == served && due.is_some() && deadline == due
            });
            let seen = DUES_SERVED.load(Ordering::Acquire);
            match due {
                Some(due) if sleeps => due,
                _ => panic!(
                    "after the service {served}, led at {now:?}: the loop sleeps to {deadline:?}, \
                     the due of the modules is {due:?}, {seen} services came"
                ),
            }
        }

        /// Cycles until `track` lives (`lives`), or is gone.
        fn until_lives(&mut self, track: TrackId, lives: bool) {
            self.cycle_until(&format!("the track {track} lives: {lives}"), |conductor| {
                (conductor.tracks().find(track).is_ok() == lives).then_some(())
            });
        }

        /// What `world.track.close` answers for `track` — its plan alone under `dry_run` —, played
        /// at a boundary.
        fn close(&mut self, track: TrackId, dry_run: bool) -> serde_json::Value {
            let commands = Arc::clone(&self.commands);
            let args = format!("{{\"track\":{}}}", track.to_raw());
            let request = t3dd_command::CallRequest::json("world.track.close", &args);
            let request = if dry_run { request.dry_run() } else { request };
            match commands.call(&mut t3dd_command::test_support::interface_person(), request) {
                t3dd_command::CallTicket::Queued(invocation) => self
                    .cycle_until("the close is answered", |_| {
                        answer_of(&commands, t3dd_command::CallTicket::Queued(invocation))
                    }),
                ready => answer_of(&commands, ready).unwrap_or_default(),
            }
        }

        /// The world and the graphs of a track to add, made while the host is home.
        fn prepared(&mut self) -> (t3dd_ecs::World, t3dd_frame::conductor::TrackGraphs) {
            let running = self.running();
            let reserved = t3dd_ecs::WorldId::reserve();
            let Some(target) = running
                .services
                .host
                .as_deref()
                .and_then(|host| host.birth_target(reserved.id(), AuthorityCheck::Off))
            else {
                panic!("the host is home and gives the target of a world");
            };
            let mut graphs = running
                .services
                .recipes
                .compile_birth(&target)
                .unwrap_or_else(|error| panic!("the graphs: {}", crate::error_text(&error)));
            let rules = t3dd_ecs::test_support::test_rules();
            let mut world = t3dd_ecs::World::with_reserved_id(reserved, &target.types, &rules)
                .unwrap_or_else(|error| panic!("the world: {error:?}"));
            let (Some(step), Some(service)) = (graphs.step.take(), graphs.service.take()) else {
                panic!("a birth has its two graphs");
            };
            let graphs = t3dd_frame::conductor::TrackGraphs {
                step: step.bind(&mut world).unwrap_or_else(|refused| {
                    panic!("the graph is bound: {}", crate::error_text(&refused.error))
                }),
                service: service.bind(&mut world).unwrap_or_else(|refused| {
                    panic!("the graph is bound: {}", crate::error_text(&refused.error))
                }),
                more: Vec::new(),
            };
            (world, graphs)
        }

        /// A paused track added by the conductor itself, not by a birth, with what `prepared`
        /// made: its place.
        fn added(
            &mut self,
            (world, graphs): (t3dd_ecs::World, t3dd_frame::conductor::TrackGraphs),
        ) -> TrackId {
            let name = t3dd_collections::intern("added")
                .unwrap_or_else(|refused| panic!("the name of the track: {refused:?}"));
            let spec = t3dd_frame::track::TrackSpec {
                name,
                rate: t3dd_base::Rate::whole(60),
                step_mode: t3dd_frame::clock::StepMode::Fixed,
                paused: true,
                role: t3dd_frame::track::TrackRole::Authority,
            };
            let running = self.running();
            running
                .conductor
                .add_track(&running.scheduler, spec, world, graphs)
                .unwrap_or_else(|error| panic!("the track is added: {}", crate::error_text(&error)))
        }
    }

    /// A track added at a place past `frame.tracks.limit` — the free place under it held for a
    /// track removed whose values are still to be taken out — is closed by `world.track.close` as
    /// any other, and its plan closes nothing; a number past the limit no track lives at is refused
    /// at once, the one of the track closed too. Faults caught: a number compared to the limit
    /// alone, which refuses a living track; the numbers under the farthest track closed taken for
    /// living ever after.
    #[test]
    fn a_track_past_the_places_of_the_limit_is_closed() {
        let _alone = ONE_AT_A_TIME.locked();
        let folder = TestFolder::new("t3dd-close-past-the-limit");
        let engine = engine_of(&launch_in(
            folder.path(),
            Some(
                "format = \"t3dd.settings.v1\"\n[values]\n\"frame.tracks.initial\" = 2\n\"frame.tracks.limit\" = 2\n",
            ),
        ));
        let commands = commands_of(&engine);
        let mut driven = Driven {
            engine,
            commands: Arc::clone(&commands),
        };
        let prepared = driven.prepared();
        assert!(
            t3dd_command::published::<Arc<TrackAsks>>(&driven.commands)
                .is_some_and(|asks| asks.ask(None, None).is_some()),
            "the birth is asked"
        );
        driven.until_lives(OTHER, true);
        let closed = driven.close(OTHER, false);
        assert_eq!(closed["status"], "done", "{closed}");
        driven.until_lives(OTHER, false);
        let far = driven.added(prepared);
        assert_eq!(far, TrackId::from_raw(2), "the free place is held: another");
        driven.cycle_until("the board says the track", |_| Some(()));
        let Some(reader) = t3dd_command::published::<t3dd_frame::commands::StatusReader>(&commands)
        else {
            panic!("a host with a conductor publishes the board of its loop");
        };
        let mut lives = false;
        let allocated = t3dd_base::test_support::allocations_of!(|| lives = reader.lives(far));
        assert!(lives, "the board says the track past the limit");
        assert_eq!(allocated, 0, "the look at the board allocates nothing");
        let planned = driven.close(far, true);
        assert_eq!(planned["status"], "done", "{planned}");
        driven.cycle_until("the track planned closed lives on", |conductor| {
            assert!(
                conductor.tracks().find(far).is_ok(),
                "a plan closes nothing"
            );
            Some(())
        });
        let closed = driven.close(far, false);
        assert_eq!(closed["status"], "done", "{closed}");
        driven.until_lives(far, false);
        driven.cycle_until("the board says the track gone", |_| {
            (!reader.lives(far)).then_some(())
        });
        // Gone, its number is refused at once as one no track ever had, its plan too.
        for gone in [far, TrackId::from_raw(3)] {
            for refused in [driven.close(gone, false), driven.close(gone, true)] {
                assert_eq!(refused["error"]["code"], "frame.unknown_track", "{refused}");
            }
        }
        let Driven { engine, .. } = driven;
        drop(commands);
        let _report = engine.stop();
    }

    /// Fixed (test): the time from the end of a service of the module that gives dues to its next
    /// due.
    const DUE_EVERY: NanoDuration = NanoDuration(20_000_000);

    /// Fixed (test): the dues served in a row.
    const DUES: u32 = 5;

    /// The services of the module that gives dues.
    static DUES_SERVED: AtomicU32 = AtomicU32::new(0);

    /// The requester of the service of the module that gives dues.
    static DUES_REQUESTER: Mutex<Option<t3dd_module::ServiceRequester>> = Mutex::new(None);

    /// A module of the tests that gives, at the end of each service, a due `DUE_EVERY` later.
    struct GivesDues;

    /// The module that gives dues, running: its clock, and the due it gave last.
    struct GivesDuesRunning {
        clock: t3dd_base::MonotonicClock,
        due: Option<Nanos>,
    }

    impl t3dd_module::ModuleDefinition for GivesDues {
        t3dd_module::declares_nothing!();

        fn prepare(
            &self,
            context: &mut t3dd_module::PrepareContext<'_>,
        ) -> Result<Box<dyn t3dd_module::PreparedModule>, t3dd_base::EngineError> {
            *DUES_REQUESTER.locked() = Some(context.opener().service_requester());
            Ok(Box::new(GivesDuesRunning {
                clock: context.clock(),
                due: None,
            }))
        }
    }

    impl t3dd_module::PreparedModule for GivesDuesRunning {
        t3dd_module::installs_as_is!();
    }

    impl t3dd_module::RunningModule for GivesDuesRunning {
        t3dd_module::trims_nothing!();

        fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
            self.due = Some(self.clock.now().saturating_add(DUE_EVERY));
            DUES_SERVED.fetch_add(1, Ordering::Release);
        }

        fn service_due(&self) -> Option<Nanos> {
            self.due
        }

        t3dd_module::stops_nothing!();
    }

    static GIVES_DUES: t3dd_module::PresentModule = t3dd_module::PresentModule::new(
        t3dd_base::ModuleName("gives_dues"),
        &[],
        t3dd_base::HostSet::of(&[HostKind::Game]),
        &GivesDues,
    );
    static WITH_DUES: [&t3dd_module::PresentModule; 1] = [&GIVES_DUES];

    /// The settings that put out the facts the machine gives by itself, the pressure of the memory
    /// and the speed probe: each asks a lot of service, whose host reads the real clock and would
    /// serve a due the loop is not led to yet.
    const NO_FACT_BY_ITSELF: [&str; 2] = [
        "--set=memory.pressure.poll_interval_ms=0",
        "--set=task.throttle.probe=off",
    ];

    /// A due at rest is served at its instant, in simulated time: the loop is led cycle by cycle
    /// at instants the test gives, so that no load of the machine makes it late or hides a fault;
    /// the host of the modules alone reads the real clock, in the lots of service, and once at
    /// rest no lot leaves but for the request of the test and the dues (`NO_FACT_BY_ITSELF`).
    /// The main track asleep, each service of the module gives a due; the loop sleeps to that due
    /// exactly, a cycle one nanosecond before it serves nothing, and the first cycle at it
    /// launches the lot that serves the module. The lateness of a real wait is not looked at
    /// here: it is measured (`bench/prep-frame-attente`), never a bound of a test.
    ///
    /// Faults caught: a loop that sleeps past the due of the modules, or without it; a lot of
    /// service that leaves before the due, or a cycle after it.
    #[test]
    fn a_due_at_rest_is_served_at_its_instant() {
        let _alone = ONE_AT_A_TIME.locked();
        DUES_SERVED.store(0, Ordering::Release);
        let folder = TestFolder::new("t3dd-due-at-rest");
        let conductor = ConductorLaunch {
            present: &WITH_DUES,
            ..super::super::conductor_without_modules()
        };
        let mut launch = launch_in(folder.path(), None);
        launch.arguments.extend(NO_FACT_BY_ITSELF.map(String::from));
        let parts = started_parts(&launch, &conductor);
        let engine = super::super::start::with_conductor(parts)
            .unwrap_or_else(|error| panic!("the engine starts: {}", crate::error_text(&error)));
        let commands = commands_of(&engine);
        let mut driven = Driven { engine, commands };
        let clock = driven.running().scheduler.clock();
        driven.cycle_until_running("the main track sleeps, no due held", |running| {
            let host = running.services.host.as_deref()?;
            let main = running.conductor.tracks().find(TrackId::MAIN).ok()?;
            (main.state != t3dd_frame::track::TrackState::Awake
                && host.service_due().is_none()
                && DUES_REQUESTER.locked().is_some())
            .then_some(())
        });
        let mut now = clock.now();
        let served_before = DUES_SERVED.load(Ordering::Acquire);
        // Taken, so that no static keeps the board of the engine once it stopped.
        if let Some(requester) = DUES_REQUESTER.locked().take() {
            requester.request();
        }
        for served in served_before + 1..=served_before + DUES {
            let due = driven.sleeps_to_its_due(now, served);
            let just_before = Nanos(due.0 - 1);
            let _report = driven.cycle_at(just_before);
            assert_eq!(
                driven.sleeps_to_its_due(just_before, served),
                due,
                "served before its due"
            );
            // The module gave its due on the clock of the engine: that clock reaches it, however
            // late, before the loop is led there.
            wait_until(
                || clock.now() >= due,
                "the clock of the engine reaches the due",
                TEST_WAIT_LIMIT,
            );
            let report = driven.cycle_at(due);
            assert!(
                report.launched > 0,
                "the first cycle at the due launches the lot that serves it: {report:?}"
            );
            now = due;
        }
        let _due = driven.sleeps_to_its_due(now, served_before + DUES + 1);
        let Driven { engine, commands } = driven;
        drop(commands);
        let _report = engine.stop();
    }
}
