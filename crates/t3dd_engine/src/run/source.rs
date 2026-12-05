//! The facade's side of the service point of a host with a conductor (`docs/design/core.md`
//! §3.7, amendment 25 points 116, 117, 121, 123, 147, 149 and 156): the host of the modules lent
//! to each lot of the main track alone, and taken back on its return; the recipes node S3 builds
//! compiled in the background, one set in flight, an older result dropped; the graphs carried to
//! the next lot of the main track, a binding refused carried again once; the generation in force
//! said to the host once its graph of steps is installed; the values of `task.*` the sink of the
//! foundation deposits applied by a job of the background, at most one in flight, never during
//! the stop. The conductor reads one atomic word per cycle where the main track is at home.

use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use t3dd_base::{ErrorCode, MonotonicClock, TrackId};
use t3dd_collections::BoundedQueue;
use t3dd_command::Registry;
use t3dd_ecs::AuthorityCheck;
use t3dd_frame::conductor::{ServiceBundle, ServiceDemand, ServiceSource};
use t3dd_frame::service::{CompiledTrackGraphs, ServiceTemplate};
use t3dd_frame::step::StepTemplate;
use t3dd_frame::track::FrameError;
use t3dd_module::{GraphRecipe, ModuleBoard, ModuleDemand, ModuleHost};
use t3dd_settings::{FactSet, SettingsEntry};
use t3dd_tasks::{Band, GraphCompiler, Scheduler, TaskHandle, TaskTraits};
use t3dd_topology::CpuTopology;

use super::pressure::PressureTimer;
use super::sink::TaskValues;
use super::world::MAIN_BOUNDARY;

/// Fixed (structure): one place in each passage between the threads (point 123): one set of
/// graphs in flight, the last values of `task.*` win.
const ONE_PLACE: NonZeroUsize = NonZeroUsize::MIN;

/// A set of graphs compiled in the background: its generation, and the graphs or the refusal.
pub(crate) struct Compiled {
    generation: u64,
    graphs: Result<CompiledTrackGraphs, FrameError>,
}

/// What a lot of the main track carried of the graphs: their generation, and whether they are
/// already carried again after a binding refused.
#[derive(Clone, Copy)]
struct Carried {
    generation: u64,
    again: bool,
}

/// What compiles the recipes of the modules, off the frame: the compiler of the scheduler, the
/// templates the graphs of the main track are made of, and the passage of the result.
pub(crate) struct RecipeCompiler {
    pub(crate) compiler: GraphCompiler,
    pub(crate) commands: Arc<Registry>,
    pub(crate) clock: MonotonicClock,
    /// The cases of the publication of a step: the places of the participants of the scheduler.
    pub(crate) cases: NonZeroU32,
}

impl RecipeCompiler {
    /// Compiles `recipe` for the main track, as every set of graphs of the modules is made.
    pub(crate) fn compile(&self, recipe: &GraphRecipe) -> Result<CompiledTrackGraphs, FrameError> {
        recipe.compile(
            &self.compiler,
            StepTemplate::ordinary()
                .with_commands(Arc::clone(&self.commands), MAIN_BOUNDARY)
                .publish_cases(self.cases),
            ServiceTemplate::main(Arc::clone(&self.commands), self.clock),
            None,
        )
    }
}

/// The end of an application of `task.*`: set by its job, which then wakes the thread of the
/// facade, the one that may wait for it at the stop.
struct AppliedFlag {
    ended: AtomicBool,
    facade: std::thread::Thread,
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
    /// The result of the compilation in flight, posted by its job.
    compiled: Arc<BoundedQueue<Compiled>>,
    /// The compilation in flight.
    compiling: Option<TaskHandle>,
    /// The graphs the lot out carries.
    carried: Option<Carried>,
    /// The graphs a binding refused, carried again at the next lot, once.
    kept: Option<(Carried, Box<CompiledTrackGraphs>)>,
    /// The generation whose graph of steps was installed while the host was lent.
    in_force: Option<u64>,
    /// The values of `task.*` the sink deposits, and the topology they are applied on.
    task_values: Arc<TaskValues>,
    topology: CpuTopology,
    /// The application of `task.*` in flight: set once it ended.
    applying: Option<Arc<AppliedFlag>>,
    /// The stop began: no application of `task.*` is posted any more.
    stopping: bool,
    /// The timer of the reading of the pressure, and what the reading carries to node S3.
    pressure: PressureTimer,
}

impl FacadeServices {
    /// The source of a host whose host of the modules is `host`, at home.
    pub(crate) fn new(
        host: ModuleHost,
        scheduler: Arc<Scheduler>,
        recipes: Arc<RecipeCompiler>,
        task_values: Arc<TaskValues>,
        topology: CpuTopology,
        pressure: PressureTimer,
    ) -> Self {
        Self {
            board: host.board(),
            host: Some(Box::new(host)),
            main: None,
            scheduler,
            recipes,
            compiled: Arc::new(BoundedQueue::new(ONE_PLACE)),
            compiling: None,
            carried: None,
            kept: None,
            in_force: None,
            task_values,
            topology,
            applying: None,
            stopping: false,
            pressure,
        }
    }

    /// The host of the modules, when it is at home.
    pub(crate) fn host_mut(&mut self) -> Option<&mut ModuleHost> {
        self.host.as_deref_mut()
    }

    /// The stop began: no application of `task.*` is posted any more, and the one in flight is
    /// awaited (point 162), off the frame, asleep until its job wakes this thread.
    pub(crate) fn stop_applying(&mut self) {
        self.stopping = true;
        self.pressure.stop();
        if let Some(applied) = self.applying.take() {
            while !applied.ended.load(Ordering::Acquire) {
                std::thread::park();
            }
        }
    }

    /// Takes the result of a compilation, when one came: a refusal is said to the host, at home
    /// before the lot; graphs not above the generation in force are dropped (point 227).
    fn take_compiled(&mut self) -> Option<(Carried, Box<CompiledTrackGraphs>)> {
        let compiled = self.compiled.pop()?;
        self.compiling = None;
        match compiled.graphs {
            Err(refused) => {
                if let Some(host) = self.host.as_mut() {
                    host.graphs_refused(compiled.generation, refused.code);
                }
                None
            }
            Ok(_) if compiled.generation <= self.board.generation_in_force() => None,
            Ok(graphs) => Some((
                Carried {
                    generation: compiled.generation,
                    again: false,
                },
                Box::new(graphs),
            )),
        }
    }

    /// Posts the compilation of the recipe node S3 built, when one waits and none is in flight;
    /// a recipe not above the generation in force is given back at once.
    fn post_recipe(&mut self) {
        if self.compiling.is_some() || !self.board.take(ModuleDemand::RECIPE_READY) {
            return;
        }
        let Some(recipe) = self.board.take_recipe() else {
            return;
        };
        if recipe.generation() <= self.board.generation_in_force() {
            self.board.give_recipe_back(recipe);
            return;
        }
        let (recipes, board, out) = (
            Arc::clone(&self.recipes),
            Arc::clone(&self.board),
            Arc::clone(&self.compiled),
        );
        let posted = self.scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(move |_context| {
                let compiled = Compiled {
                    generation: recipe.generation(),
                    graphs: recipes.compile(&recipe),
                };
                board.give_recipe_back(recipe);
                // The last result wins: one set is in flight.
                if let Err(refused) = out.push(compiled) {
                    let _older = out.pop();
                    let _ = out.push(refused);
                }
                board.raise(ModuleDemand::COMPILED);
            }),
        );
        match posted {
            Ok(handle) => self.compiling = Some(handle),
            Err(refused) => {
                // Asked again at the next return of a lot of the main track.
                self.board.raise(ModuleDemand::RECIPE_READY);
                t3dd_journal::journal!(
                    warn,
                    "engine",
                    "the compilation of the graphs of the modules was not posted: {}",
                    refused.to_string()
                );
            }
        }
    }

    /// Posts the application of the values of `task.*` the sink deposited, at most one in flight,
    /// never once the stop began.
    fn post_task_values(&mut self) {
        if self.stopping {
            return;
        }
        if self
            .applying
            .as_ref()
            .is_some_and(|applied| !applied.ended.load(Ordering::Acquire))
        {
            return;
        }
        self.applying = None;
        if !self.board.take(ModuleDemand::TASK_VALUES) {
            return;
        }
        let applied = Arc::new(AppliedFlag {
            ended: AtomicBool::new(false),
            facade: std::thread::current(),
        });
        let (values, control, topology, ended) = (
            Arc::clone(&self.task_values),
            self.scheduler.control(),
            self.topology.clone(),
            Arc::clone(&applied),
        );
        let posted = self.scheduler.spawn_boxed(
            Band::Service,
            TaskTraits {
                blocking: true,
                ..TaskTraits::default()
            },
            Box::new(move |_context| {
                if let Some(config) = values.take()
                    && let Err(refused) = control.apply(&config, &topology)
                {
                    t3dd_journal::journal!(
                        warn,
                        "engine",
                        "the scheduler kept its configuration: {}",
                        refused.to_string()
                    );
                }
                ended.ended.store(true, Ordering::Release);
                ended.facade.unpark();
            }),
        );
        match posted {
            Ok(_) => self.applying = Some(applied),
            Err(refused) => {
                self.board.raise(ModuleDemand::TASK_VALUES);
                t3dd_journal::journal!(
                    warn,
                    "engine",
                    "the values of task.* were not posted: {}",
                    refused.to_string()
                );
            }
        }
    }

    /// Takes back what the lot of `carried` left of its graphs: a part still there was refused
    /// at its binding, carried again once, then said failed; an installation refused is a
    /// failure.
    fn graphs_back(&mut self, carried: Carried, bundle: &mut ServiceBundle) {
        let refused_install = bundle.step_graph_refused.take().map(|refused| refused.code);
        let left = bundle.graphs.take().filter(|graphs| !graphs.is_empty());
        let Some(host) = self.host.as_mut() else {
            return;
        };
        if let Some(code) = refused_install {
            host.graphs_refused(carried.generation, code);
            return;
        }
        if let Some(left) = left {
            if carried.again {
                host.graphs_refused(carried.generation, BINDING_REFUSED);
            } else {
                self.kept = Some((
                    Carried {
                        again: true,
                        ..carried
                    },
                    left,
                ));
            }
        }
    }
}

/// The code a set of graphs refused at its binding twice is said failed with: the scheduler
/// refused what the lot asked.
const BINDING_REFUSED: ErrorCode = t3dd_frame::conductor::codes::SCHEDULER_REFUSED;

impl ServiceSource for FacadeServices {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        if self.main != Some(track) {
            return ServiceDemand::NONE;
        }
        let word = self.board.demand();
        let mut demand = ServiceDemand::NONE;
        if word.contains(ModuleDemand::WORK) {
            demand = demand.with(ServiceDemand::MODULES);
        }
        if word.contains(ModuleDemand::FACTS) || self.pressure.out().facts_waiting() {
            demand = demand.with(ServiceDemand::FACTS);
        }
        if word.contains(ModuleDemand::TRIM_LEFT) {
            demand = demand.with(ServiceDemand::TRIM);
        }
        if word.contains(ModuleDemand::COMPILED) || self.kept.is_some() {
            demand = demand.with(ServiceDemand::GRAPHS);
        }
        demand
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        let mut bundle = ServiceBundle::new(track, demand);
        if self.main != Some(track) {
            return bundle;
        }
        let graphs = match self.kept.take() {
            Some(kept) => Some(kept),
            None if self.board.take(ModuleDemand::COMPILED) => self.take_compiled(),
            None => None,
        };
        if let Some((carried, graphs)) = graphs {
            self.carried = Some(carried);
            bundle.graphs = Some(graphs);
        }
        bundle.load = self
            .host
            .take()
            .map(|host| host as Box<dyn core::any::Any + Send>);
        bundle
    }

    fn give_back(&mut self, mut bundle: ServiceBundle) {
        if let Some(host) = bundle
            .load
            .take()
            .and_then(|load| load.downcast::<ModuleHost>().ok())
        {
            self.host = Some(host);
        }
        if let Some(carried) = self.carried.take() {
            self.graphs_back(carried, &mut bundle);
        }
        if let (Some(generation), Some(host)) = (self.in_force, self.host.as_mut()) {
            self.in_force = None;
            host.graphs_in_force(generation);
        }
        self.post_recipe();
        self.post_task_values();
        if !self.stopping {
            self.pressure.follow(false);
        }
    }

    fn settings_entries(&mut self, track: TrackId, entries: &mut Vec<SettingsEntry>) {
        let out = self.pressure.out();
        if self.main != Some(track) || !(self.board.facts_pending() || out.facts_waiting()) {
            return;
        }
        let mut facts = FactSet::new();
        self.board.take_facts(&mut facts);
        out.take_facts(&mut facts);
        entries.push(SettingsEntry::Facts(facts));
    }

    fn authority_waits(&mut self, track: TrackId, mode: AuthorityCheck) {
        if self.main == Some(track) {
            self.board.authority_waits(mode);
        }
    }

    fn step_graph_installed(&mut self, track: TrackId) {
        if self.main != Some(track) {
            return;
        }
        let Some(carried) = self
            .carried
            .or(self.kept.as_ref().map(|(carried, _)| *carried))
        else {
            return;
        };
        match self.host.as_mut() {
            Some(host) => host.graphs_in_force(carried.generation),
            None => self.in_force = Some(carried.generation),
        }
    }
}
