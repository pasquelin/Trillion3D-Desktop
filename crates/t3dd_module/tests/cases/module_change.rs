//! A module switched while a conductor plays the steps of its world
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/011-plan-de-tests-et-mesures.md`): nothing
//! moves until its graphs are compiled; at a service point, node S6 binds them and node S3 installs
//! the module once they are in force, and from there every step plays its node; stopped, no step
//! plays it any more, even when the graphs without it are refused at their binding.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{Outcome, TEST_WAIT_LIMIT, until_within};
use t3dd_base::{EngineError, NanoDuration, Nanos, Rate, TrackId};
use t3dd_command::Registry;
use t3dd_ecs::{ResourceRead, SystemDecl, TypeRegistry, World, system};
use t3dd_frame::clock::{SimClock, StepMode};
use t3dd_frame::conductor::{
    ConductorDrive, FrameConductor, FrameSettings, ParkWaiter, ServiceBundle, ServiceDemand,
    ServiceSource, TrackGraphs,
};
use t3dd_frame::service::{CompiledTrackGraphs, ServiceTemplate};
use t3dd_frame::step::{STEP_RESOURCES, StepTarget, StepTemplate};
use t3dd_frame::track::{TrackRole, TrackSpec};
use t3dd_module::{
    GraphRecipe, ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, PrepareContext,
    PreparedModule, PresentModule,
};
use t3dd_tasks::{AttachedRole, CoreOccupancy, Scheduler};

use super::common::{
    Inert, Latch, ask, closed, commands, declaring, launch_target, prepared_host, present,
    scheduler, until,
};

/// A module of the tests of one system, played at every step it is there for.
struct OneSystem {
    system: &'static SystemDecl,
    /// Its preparation waits for this latch, if any.
    held: Option<&'static Latch>,
    /// Opened by its preparation as it ends.
    prepared: Latch,
}

impl OneSystem {
    /// The module of `system`, whose preparation waits for nothing.
    const fn new(system: &'static SystemDecl) -> Self {
        Self {
            system,
            held: None,
            prepared: Latch::new(),
        }
    }
}

impl ModuleDefinition for OneSystem {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        declaring(|declared| declared.system(self.system))
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        if let Some(held) = self.held {
            held.pass()?;
        }
        self.prepared.signal();
        Ok(Box::new(Inert))
    }
}

/// The steps the system of the module played, in their order.
static PLAYED: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// Writes the step it plays.
#[system(module = "switched", always)]
fn witness_steps(clock: ResourceRead<'_, SimClock>) {
    PLAYED.locked().push(clock.tick.0);
}

static SWITCHED_MODULE: OneSystem = OneSystem::new(&WITNESS_STEPS);

static SWITCHED: PresentModule = present("switched", &[], &SWITCHED_MODULE);

/// The steps the system of the module left on played, in their order.
static STEADY: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// Writes the step it plays.
#[system(module = "steady", always)]
fn steady_steps(clock: ResourceRead<'_, SimClock>) {
    STEADY.locked().push(clock.tick.0);
}

/// The latch the preparation of the module left on waits for.
static STEADY_HELD: Latch = Latch::new();

/// The module left on: it keeps the track awake whatever the other becomes.
static STEADY_MODULE: OneSystem = OneSystem {
    held: Some(&STEADY_HELD),
    ..OneSystem::new(&STEADY_STEPS)
};

static STEADY_ON: PresentModule = present("steady", &[], &STEADY_MODULE);

/// Fixed (structure): the steps a second of the track.
const STEPS_HZ: u32 = 120;

/// Fixed (structure): the simulated nanoseconds between two turns: one step.
const TURN: NanoDuration = NanoDuration(8_333_334);

/// Fixed (structure): the turns played where nothing may move, or where the module plays; never a
/// wait for what another thread does (`Loop::turns_until`).
const TURNS: u64 = 12;

/// The facade of the tests: it lends the host to each lot of service of the main track, with the
/// graphs it is given, and keeps those a binding refused.
struct Facade {
    host: Option<ModuleHost>,
    graphs: Option<Box<CompiledTrackGraphs>>,
    asked: bool,
    /// The graphs the last lot gave back unbound.
    unbound: Option<Box<CompiledTrackGraphs>>,
}

impl ServiceSource for Facade {
    fn pending(&self, _track: TrackId) -> ServiceDemand {
        if self.asked {
            ServiceDemand::MODULES.with(ServiceDemand::GRAPHS)
        } else {
            ServiceDemand::NONE
        }
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        self.asked = false;
        let mut bundle = ServiceBundle::new(track, demand);
        bundle.graphs = self.graphs.take();
        bundle.load = self
            .host
            .take()
            .map(|host| Box::new(host) as Box<dyn core::any::Any + Send>);
        bundle
    }

    fn give_back(&mut self, bundle: ServiceBundle) {
        self.host = bundle
            .load
            .and_then(|load| load.downcast::<ModuleHost>().ok())
            .map(|host| *host);
        self.unbound = bundle.graphs.filter(|graphs| !graphs.is_empty());
    }
}

/// A conductor whose one track, at play, lends the host of its module to its lots of service.
struct Loop {
    conductor: FrameConductor,
    scheduler: Scheduler,
    commands: Arc<Registry>,
    facade: Facade,
    track: TrackId,
    now: Nanos,
}

impl Loop {
    /// The loop of a host launched without its `modules`, the graphs of the launch in force.
    fn new(modules: &[&'static PresentModule]) -> Outcome<Self> {
        let scheduler = scheduler()?;
        let commands = commands()?;
        let mut host = prepared_host(modules, false, &scheduler, &commands)?;
        let mut world = step_world()?;
        let recipe = host.launch_recipe(launch_target(&world)?, 0)?;
        let compiled = compile(&recipe, &scheduler, &commands)?;
        host.graphs_in_force(recipe.generation());
        host.board().give_recipe_back(recipe);
        let step = compiled.step.ok_or("the graph of steps")?;
        let service = compiled.service.ok_or("the graph of service")?;
        let graphs = TrackGraphs {
            step: step.bind(&mut world).map_err(|refused| refused.error)?,
            service: service.bind(&mut world).map_err(|refused| refused.error)?,
            more: Vec::new(),
        };
        let settings = FrameSettings::default();
        let window = NonZeroUsize::new(settings.wait_precision_window).ok_or("a window")?;
        let attached =
            scheduler.attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)?;
        let waiter = Box::new(ParkWaiter::new(scheduler.clock(), NanoDuration(0), window));
        let mut conductor = FrameConductor::new(
            &settings,
            waiter,
            attached,
            &scheduler,
            ConductorDrive::Owned,
        )?;
        let spec = TrackSpec {
            name: t3dd_collections::intern("test.switched")?,
            rate: Rate::whole(STEPS_HZ),
            step_mode: StepMode::Fixed,
            paused: false,
            role: TrackRole::Authority,
        };
        let track = conductor.add_track(&scheduler, spec, world, graphs)?;
        let now = conductor.time();
        Ok(Self {
            conductor,
            scheduler,
            commands,
            facade: Facade {
                host: Some(host),
                graphs: None,
                asked: false,
                unbound: None,
            },
            track,
            now,
        })
    }

    /// The host, home between two turns.
    fn host(&mut self) -> Outcome<&mut ModuleHost> {
        Ok(self.facade.host.as_mut().ok_or("the host is home")?)
    }

    /// The state of the module.
    fn state(&mut self) -> Outcome<Option<ModuleState>> {
        Ok(self.host()?.board().state_of("switched"))
    }

    /// The loop over, its host closed.
    fn close(self) -> Outcome {
        let Self {
            conductor,
            scheduler,
            mut facade,
            ..
        } = self;
        let host = facade.host.take().ok_or("the host is home")?;
        drop(conductor);
        scheduler.stop();
        assert!(closed(host), "the host kept its board");
        Ok(())
    }

    /// The number of the next step of the track: past those played and those slept through.
    fn steps(&self) -> u64 {
        let played = self.conductor.track_steps(self.track).unwrap_or_default();
        played + self.conductor.steps_slept(self.track).unwrap_or_default()
    }

    /// One turn: the steps due, then a lot of service lent the host. The number of the next step
    /// before it and after it.
    fn turn(&mut self) -> Outcome<(u64, u64)> {
        let before = self.steps();
        self.lots_home()?;
        self.facade.asked = true;
        self.lots_home()?;
        self.now = self.now.saturating_add(TURN);
        Ok((before, self.steps()))
    }

    /// Turns until `done` holds after one, what `what` names.
    fn turns_until(&mut self, what: &str, mut done: impl FnMut(&Self) -> bool) -> Outcome {
        let mut failed = None;
        let came = until(|| {
            failed = self.turn().err();
            failed.is_some() || done(self)
        });
        match failed {
            Some(error) => Err(error),
            None if came => Ok(()),
            None => Err(format!("never came: {what}").into()),
        }
    }

    /// Turns until the module `name` is on: its graphs in force, its preparation ends when a worker
    /// of the service played it, and the next lot installs it.
    fn turns_until_on(&mut self, name: &str) -> Outcome {
        self.turns_until("the module on", |play| {
            let host = play.facade.host.as_ref();
            host.is_some_and(|host| host.board().state_of(name) == Some(ModuleState::On))
        })
    }

    /// Cycles at the instant of the turn until every lot due is back.
    fn lots_home(&mut self) -> Outcome {
        let mut failed = None;
        let back = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            let cycled = self
                .conductor
                .cycle(&self.scheduler, &mut self.facade, self.now);
            failed = cycled.err();
            failed.is_some() || (!self.facade.asked && self.conductor.in_flight() == 0)
        });
        if let Some(error) = failed {
            return Err(error.into());
        }
        if !back {
            return Err("the lots never came back".into());
        }
        Ok(())
    }

    /// Turns until the host posts a recipe, which it gives.
    fn recipe(&mut self) -> Outcome<GraphRecipe> {
        let mut posted = None;
        self.turns_until("a recipe posted", |play| {
            let host = play.facade.host.as_ref();
            posted = host.and_then(|host| host.board().take_recipe());
            posted.is_some()
        })?;
        posted.ok_or_else(|| "no recipe was posted".into())
    }

    /// The graphs of `recipe` compiled, carried by a lot to node S6, which binds them, then said
    /// in force.
    fn graphs_carried(&mut self, recipe: GraphRecipe) -> Outcome {
        let graphs = compile(&recipe, &self.scheduler, &self.commands)?;
        self.turn_with(graphs)?;
        assert!(self.facade.unbound.is_none(), "node S6 bound the graphs");
        let generation = recipe.generation();
        self.host()?.graphs_in_force(generation);
        self.host()?.board().give_recipe_back(recipe);
        Ok(())
    }

    /// A turn whose lot carries `graphs`.
    fn turn_with(&mut self, graphs: CompiledTrackGraphs) -> Outcome<(u64, u64)> {
        self.facade.graphs = Some(Box::new(graphs));
        self.turn()
    }
}

/// An empty world that declares the resources of the step.
fn step_world() -> Outcome<World> {
    let mut types = TypeRegistry::new();
    types.declare_resources(&STEP_RESOURCES);
    Ok(t3dd_ecs::test_support::test_world(types)?)
}

/// The graphs `recipe` compiles.
fn compile(
    recipe: &GraphRecipe,
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
) -> Outcome<CompiledTrackGraphs> {
    Ok(recipe.compile(
        &scheduler.graph_compiler(),
        StepTemplate::ordinary(),
        ServiceTemplate::main(Arc::clone(commands)),
        None,
    )?)
}

/// A module switched on waits for its graphs, and for its preparation when its graphs come first,
/// as on a loaded machine whose worker of the service is kept off its core; then it is installed.
/// Faults caught: a module installed before its graphs; the end of a preparation that asks no lot
/// for its installation.
#[test]
fn module_change_waits_for_graphs() -> Outcome {
    let mut play = Loop::new(&[&SWITCHED, &STEADY_ON])?;
    // Dropped before the loop: opened as the test ends, even on a failure.
    let steady_held = STEADY_HELD.held();
    // The module left on, installed first: it plays every step from then on.
    ask(play.host()?, "steady", true, 3)?;
    let recipe = play.recipe()?;
    play.graphs_carried(recipe)?;
    for _ in 0..TURNS {
        play.turn()?;
        assert_eq!(
            play.host()?.board().state_of("steady"),
            Some(ModuleState::Starting),
            "on before its preparation ended"
        );
        assert!(STEADY.locked().is_empty(), "its node played uninstalled");
    }
    drop(steady_held);
    play.turns_until_on("steady")?;
    // Switched on: prepared, its graphs asked, and nothing else while they compile.
    ask(play.host()?, "switched", true, 1)?;
    let recipe = play.recipe()?;
    SWITCHED_MODULE.prepared.reached()?;
    let in_force = play.host()?.board().generation_in_force();
    for _ in 0..TURNS {
        play.turn()?;
        assert_eq!(play.state()?, Some(ModuleState::Starting));
    }
    assert_eq!(play.host()?.board().generation_in_force(), in_force);
    assert!(
        PLAYED.locked().is_empty(),
        "its node played before its graphs"
    );
    // Compiled: a lot carries them to node S6, and the module is installed by node S3.
    play.graphs_carried(recipe)?;
    let from = play.steps();
    assert!(PLAYED.locked().is_empty(), "its node played uninstalled");
    play.turns_until_on("switched")?;
    let installed_by = play.steps();
    for _ in 0..TURNS {
        play.turn()?;
    }
    // Switched off, the graphs without it refused at their binding: compiled for another world.
    ask(play.host()?, "switched", false, 2)?;
    let (stopped_from, stopped_by) = play.turn()?;
    assert_eq!(play.state()?, Some(ModuleState::Off));
    let other = step_world()?;
    let refused = StepTemplate::ordinary()
        .assemble(&StepTarget::of(&other), &[])?
        .compile(&play.scheduler, None)?;
    play.turn_with(CompiledTrackGraphs {
        step: Some(refused),
        service: None,
        authority: None,
        types: None,
    })?;
    assert!(play.facade.unbound.take().is_some(), "node S6 refused them");
    for _ in 0..TURNS {
        play.turn()?;
    }
    assert!(play.steps() > stopped_by, "the track plays on");
    // From its installation to its stop, every step and no other.
    let played = core::mem::take(&mut *PLAYED.locked());
    let (Some(&first), Some(&last)) = (played.first(), played.last()) else {
        return Err("its node never played".into());
    };
    assert!(
        (from..=installed_by).contains(&first),
        "from the step {first}"
    );
    assert!(
        (stopped_from..=stopped_by).contains(&(last + 1)),
        "to the step {last}, stopped in {stopped_from}..={stopped_by}"
    );
    assert_eq!(
        played,
        (first..=last).collect::<Vec<_>>(),
        "no step forgotten"
    );
    let steady = core::mem::take(&mut *STEADY.locked());
    let since = steady.first().copied().ok_or("the module left on plays")?;
    assert_eq!(
        steady,
        (since..play.steps()).collect::<Vec<_>>(),
        "no step without the module left on"
    );
    play.close()
}

/// The runs of the system of the module that reacts to changes.
static REACTED: AtomicU64 = AtomicU64::new(0);

/// Counts its runs: it reads nothing that changes, so it runs at its first step only.
#[system(module = "reactive")]
fn count_reactions() {
    REACTED.fetch_add(1, Ordering::Relaxed);
}

static REACTIVE_MODULE: OneSystem = OneSystem::new(&COUNT_REACTIONS);

static REACTIVE: PresentModule = present("reactive", &[], &REACTIVE_MODULE);

/// A module whose one system runs on a change only, switched on while the track sleeps: the system
/// plays its first step, once, as on a track that never sleeps, and the track sleeps again.
#[test]
fn a_module_of_a_system_on_change_plays_once_on_a_sleeping_track() -> Outcome {
    let mut play = Loop::new(&[&REACTIVE])?;
    for _ in 0..TURNS {
        play.turn()?;
    }
    let played = |play: &Loop| play.conductor.track_steps(play.track);
    let before = played(&play);
    for _ in 0..TURNS {
        play.turn()?;
    }
    assert_eq!(played(&play), before, "the track sleeps, served or not");
    ask(play.host()?, "reactive", true, 1)?;
    let recipe = play.recipe()?;
    play.graphs_carried(recipe)?;
    play.turns_until_on("reactive")?;
    for _ in 0..TURNS {
        play.turn()?;
    }
    assert_eq!(REACTED.load(Ordering::Relaxed), 1, "its first step, once");
    let after = played(&play);
    for _ in 0..TURNS {
        play.turn()?;
    }
    assert_eq!(played(&play), after, "the track sleeps again");
    play.close()
}
