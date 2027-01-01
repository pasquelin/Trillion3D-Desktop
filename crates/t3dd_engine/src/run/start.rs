//! The branch of a host with a conductor (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md` §3.7 steps 7 and 8):
//! on the parts of the common start, the conductor made
//! on this thread, attached to the scheduler as its conductor, with the wait and the values the
//! registry resolved; the board of the modules told how to wake it, before any preparation; the
//! modules prepared, rank by rank, the facts each rank published taken before the next; the main
//! world; the recipe of generation 1 compiled and bound, its main track added with the rate
//! resolved, its graphs said in force, its copies of the settings installed and its boundary
//! opened; then the board of the loop, the settings of the main track, the sink of the
//! foundation.

use std::cell::RefCell;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use t3dd_base::{EngineError, ModuleName, NameKey};
use t3dd_command::ServiceWaker;
use t3dd_ecs::{AuthorityCheck, FrozenTypes};
use t3dd_frame::conductor::{
    ConductorDrive, FrameConductor, FrameSettings, NoServices, OutputBoard, OutputBoardDoor,
    TrackGraphs, WaitChange, WakeHandle,
};
use t3dd_frame::service::MainSettings;
use t3dd_frame::settings::{
    FrameChannelSettings, FrameClockSourceSettings, FrameConductorSettings, FrameConsumerSettings,
    FrameLockstepSettings, FrameMailboxSettings, FrameOutputSettings, FramePacingSettings,
    FramePipelineSettings, FrameSimSettings, FrameTimeSettings, FrameTracksSettings,
    FrameVariableStepSettings, FrameWaitHelperSettings, FrameWaitSettings, OutputBoardSettings,
};
use t3dd_frame::step::{OwnedStepSettings, OwnedStepTarget};
use t3dd_frame::track::{TrackRole, TrackSpec};
use t3dd_module::{ModuleHost, PrepareInputs};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{Address, FactSet, Lookup, SettingsRegistry};
use t3dd_tasks::{AttachedRole, CoreOccupancy, Scheduler};

use super::births::WorldBirths;
use super::costs::PropagationMeasure;
use super::journal_file::JournalFile;
use super::loading::LoadingTopics;
use super::pressure::PressureTimer;
use super::role::{self, RoleMeans};
use super::sink::{CoreSink, TaskValues, WaitFollow, WaitOut, post_retry_ns};
use super::source::{ConductorRest, FacadeServices, FacadeSorter, RecipeCompiler};
use super::world::{WorldFacts, main_rate, main_rules, main_world, world_seed};
use super::{ExitCause, LocalEngine, Running};
use crate::boot::facts::{LevelsGiven, frame_worker_facts};
use crate::boot::{StartParts, apply_facts, error};
use crate::engine_commands::StopAsk;
use crate::engine_commands::tracks::{PairAsk, TrackAsks};
use crate::events::HostSorter;
use crate::settings::foundation::{EngineSettings, RoleChoice};
use crate::settings::resolved;
use crate::tasks::upkeep::PumpParts;

/// Fixed (format): the name of the main track, under which its settings per world resolve; the
/// name of the main output is the same word.
const MAIN_TRACK_NAME: &str = "main";

/// Fixed (format): the name a track born without one shows in the table of the tracks; its
/// settings are resolved under no name.
const UNNAMED_TRACK_NAME: &str = "track";

/// The values of the conductor, as the frozen registry resolved them.
fn conductor_sets(registry: &SettingsRegistry) -> FrameConductorSettings {
    FrameConductorSettings {
        time: resolved::<FrameTimeSettings>(registry, FrameTimeSettings::DECL),
        tracks: resolved::<FrameTracksSettings>(registry, FrameTracksSettings::DECL),
        pipeline: resolved::<FramePipelineSettings>(registry, FramePipelineSettings::DECL),
        sim: resolved::<FrameSimSettings>(registry, FrameSimSettings::DECL),
        variable: resolved::<FrameVariableStepSettings>(registry, FrameVariableStepSettings::DECL),
        lockstep: resolved::<FrameLockstepSettings>(registry, FrameLockstepSettings::DECL),
        mailbox: resolved::<FrameMailboxSettings>(registry, FrameMailboxSettings::DECL),
        clock_source: resolved::<FrameClockSourceSettings>(
            registry,
            FrameClockSourceSettings::DECL,
        ),
        output: resolved::<FrameOutputSettings>(registry, FrameOutputSettings::DECL),
        pacing: resolved::<FramePacingSettings>(registry, FramePacingSettings::DECL),
        wait: resolved::<FrameWaitSettings>(registry, FrameWaitSettings::DECL),
    }
}

/// The registry of commands wakes the conductor: a call waits for its service. An emitter of
/// events on another thread wakes it only when it waits past an interval from now
/// (`ConductorRest`): a conductor that does not wait sorts at the end of its cycle, or at its
/// look before its next wait; one that wakes within the interval sorts then. The wake raises no
/// mark: the cycle it brings launches no lot for the events (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
struct ConductorWaker {
    /// The wake of the conductor.
    handle: WakeHandle,
    /// The wait of the conductor, as the emitters read it.
    rest: Arc<ConductorRest>,
}

impl ServiceWaker for ConductorWaker {
    fn wake(&self) {
        self.handle.wake();
    }

    fn wake_for_events(&self) {
        if self.rest.wake_needed() {
            self.handle.wake();
        }
    }
}

/// The template of `module.*.initial_state`, by its declaration, around the name of the module.
const INITIAL_STATE_PARTS: (&str, &str) =
    t3dd_settings::key_template_parts(t3dd_module::ModuleStateSettings::INITIAL_STATE_NAME);

/// Whether the module `module` starts on: `module.<name>.initial_state`, as the registry resolved
/// it for the launch.
pub(crate) fn initially_on(registry: &SettingsRegistry, module: ModuleName) -> bool {
    let name = format!(
        "{head}{module}{tail}",
        head = INITIAL_STATE_PARTS.0,
        module = module.0,
        tail = INITIAL_STATE_PARTS.1
    );
    match registry.decl_index().lookup(&name) {
        Lookup::Found { key, .. } => registry
            .effective(key, Address::Common)
            .is_none_or(|value| *value == t3dd_module::InitialChoice::On.value()),
        Lookup::ModuleAbsent(_) | Lookup::Unknown => true,
    }
}

/// Prepares the modules `initially_on` says to start, rank by rank: each given the facts of the
/// registry, the clock of the engine and the copies of its own sets; between two ranks, the facts
/// the rank published applied to the registry, so that the next rank reads them.
fn prepare_modules(
    host: &mut ModuleHost,
    service: &mut SettingsService,
    parts: &PrepareParts<'_>,
    conductor: &mut FrameConductor,
) -> Result<(), EngineError> {
    let declared_sets: Vec<(ModuleName, Vec<&'static t3dd_settings::SettingSetDecl>)> = host
        .declarations()
        .map(|(module, declared)| (module, declared.setting_sets().to_vec()))
        .collect();
    let service = RefCell::new(service);
    let on = |module: ModuleName| initially_on(service.borrow().registry(), module);
    let mut inputs = |module: ModuleName| {
        let held = service.borrow();
        let registry = held.registry();
        let mut inputs = PrepareInputs::new(
            Arc::clone(parts.commands),
            registry.facts().clone(),
            parts.clock,
        );
        let sets = declared_sets
            .iter()
            .find(|(declared, _)| *declared == module)
            .map(|(_, sets)| sets.as_slice())
            .unwrap_or_default();
        for set in sets {
            if let Some(values) = registry.current(set, None) {
                inputs = inputs.with_settings(values.clone_set());
            }
        }
        inputs
    };
    let mut between_ranks = |board: &t3dd_module::ModuleBoard| {
        if board.facts_pending() {
            let mut facts = FactSet::new();
            board.take_facts(&mut facts);
            apply_facts(service.borrow_mut().registry_mut(), facts);
        }
    };
    // The wait is cooperative (§3.7): the conductor plays the preparations no worker took yet,
    // on its own attachment.
    let mut help = super::helping(
        conductor,
        parts.scheduler,
        "the start waits for its preparations",
    );
    host.prepare_all(
        &parts.scheduler.job_spawner(),
        &parts.scheduler.task_opener(),
        &on,
        &mut inputs,
        &mut between_ranks,
        &mut help,
    )
}

/// The settings the counts of passes of generation 1 are read in: the index of the build, and the
/// count the registry resolved for each setting of passes a system every world brings itself or a
/// system of a module names (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 46 point 2). Node S3 reads them again
/// for every later recipe.
pub(super) fn pass_counts(host: &ModuleHost, registry: &SettingsRegistry) -> OwnedStepSettings {
    let mut settings = OwnedStepSettings {
        index: Arc::new(registry.decl_index().clone()),
        counts: Vec::new(),
    };
    let mut systems = host
        .declarations()
        .flat_map(|(_, declared)| declared.systems().iter().copied());
    settings.read_counts(&mut systems, &|key| registry.common_count(key));
    settings
}

/// The pump of a start still on its way: dropped while raised — a start refused once the pump is
/// in its cell —, the pump is stopped, so that no hold of the scheduler and of the registry of
/// the refused start stays in the cell of the process. Lowered once the facade holds the pump.
struct PumpOnRefusal(bool);

impl Drop for PumpOnRefusal {
    fn drop(&mut self) {
        if self.0 {
            // No conductor left to play it: the task in flight is awaited asleep.
            crate::tasks::upkeep::stop_pump(&mut || false);
        }
    }
}

/// The conductor of a start still on its way. A start refused once it is made gives back what it
/// took in the scheduler, as the stop of a host does: the conductor closed — its port of end and
/// the slots of the graphs of its tracks given back —, then the scheduler stopped from this thread
/// (`Scheduler::stop_here`), which lets go of the bodies of the graphs retired, which hold the
/// registry of commands. Without it, those bodies keep the registry, and the workers keep them.
struct ConductorOnRefusal {
    conductor: Option<FrameConductor>,
    scheduler: Arc<Scheduler>,
}

impl ConductorOnRefusal {
    /// Holds `conductor` until the start is done.
    fn hold(&mut self, conductor: FrameConductor) -> &mut FrameConductor {
        self.conductor.insert(conductor)
    }

    /// The start is done: the conductor goes to the engine.
    fn started(&mut self) -> Result<FrameConductor, EngineError> {
        self.conductor
            .take()
            .ok_or_else(|| error::part("the conductor", &"it was given up during the start"))
    }
}

impl Drop for ConductorOnRefusal {
    fn drop(&mut self) {
        let Some(conductor) = self.conductor.take() else {
            return;
        };
        if let Err(refused) = conductor.close(&self.scheduler, &mut NoServices) {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the conductor of a refused start did not give back all it held: {}",
                refused.to_string()
            );
        }
        let _stopped = self.scheduler.stop_here();
    }
}

/// What the preparation of the modules lends them.
struct PrepareParts<'a> {
    commands: &'a Arc<t3dd_command::Registry>,
    scheduler: &'a t3dd_tasks::Scheduler,
    clock: t3dd_base::MonotonicClock,
}

/// The branch of a host with a conductor, on the parts of the common start.
///
/// # Errors
///
/// A value of the conductor out of its bounds, a wait the target does not carry
/// (`frame.wait_method_unavailable`), the thread already attached, a preparation that failed, the
/// graphs of generation 1 refused, the main track refused.
pub(crate) fn with_conductor(parts: StartParts) -> Result<LocalEngine, EngineError> {
    let StartParts {
        clock,
        commands,
        mut service,
        saves,
        scheduler,
        socle,
        record,
        global,
        topology,
        given,
        resolution_ns,
        memory_values,
        journal_wake,
        energy,
        modules,
        status_board,
        pressure,
        signals,
        state,
        threads,
        followed,
        paused,
        ..
    } = parts;
    // Declared before the host of the modules and every part made below, so that a start refused
    // lets them go first, then closes the conductor and stops the scheduler.
    let mut on_refusal = ConductorOnRefusal {
        conductor: None,
        scheduler: Arc::clone(&scheduler),
    };
    let mut host = modules.ok_or_else(|| {
        error::part(
            "the host of the modules",
            &"a host with a conductor starts without it",
        )
    })?;
    // The frame workers of each level, from the plan the scheduler applied, in `cpu.levels` before
    // any module reads the facts or the main world is made (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md).
    // Frame workers the person gives in `cpu.levels` (one level at least with
    // `frame_workers` above 0) win: none is written; levels given without them are filled, on
    // those levels (`LevelsGiven`, docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md).
    let levels_given = LevelsGiven::of(&given);
    let frame_units = match levels_given {
        LevelsGiven::WithFrameWorkers => None,
        LevelsGiven::None | LevelsGiven::Levels(_) => {
            Some(scheduler.control().frame_worker_units())
        }
    };
    if let Some(units) = &frame_units {
        let mut workers = FactSet::new();
        frame_worker_facts(&mut workers, &topology, units, levels_given.to_fill());
        apply_facts(service.registry_mut(), workers);
    }
    let registry = service.registry();
    // The role first: a role the program cannot play makes nothing of the conductor.
    let role = resolved::<EngineSettings>(registry, EngineSettings::DECL).role;
    role::judge(
        role,
        &RoleMeans::of(&commands, host.declarations().map(|(module, _)| module)),
    )?;
    // The one sorter of the events of the host, taken by its service at its birth.
    let sorter = HostSorter::taken(&commands)?;
    let sets = conductor_sets(registry);
    let settings = FrameSettings::read(&sets)?;
    let helpers = resolved::<FrameWaitHelperSettings>(registry, FrameWaitHelperSettings::DECL);
    let waiter = sets.wait.make_waiter(&helpers, &scheduler)?;
    let attached = scheduler
        .attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)
        .map_err(|refused| error::scheduler(&refused))?;
    // The queues and the registry of the board are reserved with it: its settings are read before.
    let outputs = OutputBoard::under(
        waiter.wake_handle(),
        scheduler.clock(),
        0,
        (
            &resolved(registry, OutputBoardSettings::DECL),
            resolved(registry, FrameConsumerSettings::DECL),
            &resolved(registry, FrameChannelSettings::DECL),
        ),
    );
    // `frame.output.*`, `frame.consumer.list` and `frame.channel.list` read it from here.
    if let Some(door) = t3dd_command::published::<OutputBoardDoor>(&commands) {
        door.open(&outputs);
    }
    // `frame.output_activity_released` goes to the links the host serves.
    outputs.send_events_to(Arc::clone(&commands));
    let conductor = on_refusal.hold(FrameConductor::with_output_board(
        &settings,
        waiter,
        attached,
        &scheduler,
        ConductorDrive::Owned,
        outputs,
    )?);
    // `engine.stop` stops the loop of the conductor.
    if let Some(ask) = t3dd_command::published::<StopAsk>(&commands) {
        ask.follow_conductor(conductor.stop_handle());
    }
    // The journal wakes the conductor at rest, by its handle, until the hold of its waker is
    // let go: the first record written in an empty ring while the loop rests.
    journal_wake.set_waker(conductor.wake_handle().to_waker());
    // Before any preparation is posted: a module that publishes or asks wakes the conductor.
    let board = host.board();
    board.set_wake(conductor.wake_handle());
    let rest = Arc::new(ConductorRest::new(commands.clock()));
    let _first = commands.set_service_waker(Box::new(ConductorWaker {
        handle: conductor.wake_handle(),
        rest: Arc::clone(&rest),
    }));
    host.attach_commands(Arc::clone(&commands));
    // The panics of the workers the facade reads, counted from here, before the waker of the
    // host is given: a panic from now on — a task of a preparation, which the conductor may play
    // itself, or of the measure of the propagation below — is read at its first cycle.
    let panics = crate::tasks::upkeep::WorkerPanicWatch::new(&scheduler);
    prepare_modules(
        &mut host,
        &mut service,
        &PrepareParts {
            commands: &commands,
            scheduler: &scheduler,
            clock,
        },
        conductor,
    )?;
    // The reading of the pressure: a timer of the scheduler, not the conductor's. Made before the
    // first window, which gives the window of preparation the memory it reads.
    let mut pressure = PressureTimer::start(
        pressure,
        memory_values,
        socle.memory_facts.allowed_bytes,
        conductor.wake_handle(),
        Arc::clone(&scheduler),
    );
    // The first window of loading, of the kind `LoadingScreen`: it opens once every module of the
    // start is installed, and closes once every module that holds it said it done
    // (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    let modules: Vec<ModuleName> = host.declarations().map(|(module, _)| module).collect();
    host.open_first_loading(Box::new(LoadingTopics::new(
        Arc::clone(&commands),
        service.registry(),
        modules.into_iter(),
        (Arc::clone(&scheduler), Arc::clone(pressure.out())),
    )));
    pressure.follow(true);
    // The sink of the foundation: node S3 is the one taker of the sets a pass changed.
    let task_values = Arc::new(TaskValues::new());
    let wait_out = Arc::new(WaitOut::new());
    let journal_file = Arc::new(JournalFile::new(
        socle.holds_journal_file(),
        &scheduler,
        service.registry(),
    ));
    let post_retry = Arc::new(AtomicU64::new(post_retry_ns(service.registry())));
    let track_names =
        resolved::<EngineSettings>(service.registry(), EngineSettings::DECL).track_names;
    let stop_limit = Arc::new(AtomicU64::new(
        crate::stop::user_files_budget(service.registry()).0,
    ));
    // The pump of the scheduler: a task of the service, posted at the return of the lots of
    // service of the main track (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    let upkeep = crate::tasks::upkeep::start_pump(PumpParts {
        commands: &commands,
        scheduler: &scheduler,
        settings: service.registry(),
        topology: topology.clone(),
        resolution_ns,
        board: Arc::clone(&board),
        wake: conductor.wake_handle(),
        frame_units,
        given,
    });
    // Until the facade holds the pump: a start refused from here takes it from its cell, with its
    // holds of the scheduler and of the registry.
    let mut pump_held = PumpOnRefusal(true);
    host.set_core_settings(Box::new(CoreSink {
        socle,
        commands: Arc::clone(&commands),
        board: Arc::clone(&board),
        task_values: Arc::clone(&task_values),
        resolution_ns,
        journal_file: Arc::clone(&journal_file),
        pressure: Arc::clone(pressure.out()),
        post_retry: Arc::clone(&post_retry),
        stop_limit: Arc::clone(&stop_limit),
        energy,
        upkeep: Arc::clone(&upkeep),
        wait: WaitFollow::new(
            WaitChange {
                wait: sets.wait.clone(),
                helpers,
            },
            Arc::clone(&wait_out),
        ),
        followed: followed.map(|sets| (sets, state)),
    }));
    // The main world, and the recipe of generation 1 for it, compiled and bound off the frame.
    let registry = service.registry();
    let rate = main_rate(registry);
    // The freeze the facade published with the declarations of the types of the world, made once
    // at the start: the main world and `world.types.reload` start from the same list
    // (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md).
    let types = t3dd_command::published::<FrozenTypes>(&commands)
        .cloned()
        .ok_or_else(|| {
            error::part(
                "the main world",
                &"the facade published no freeze of the types of the world",
            )
        })?;
    let rules = main_rules(
        registry,
        &WorldFacts {
            topology: &topology,
            memory_budget_bytes: memory_values.budget_bytes,
            rate,
        },
    );
    let mut world = main_world(&types, &rules)?;
    world
        .set_world_seed(world_seed(commands.host().session_seed, 0))
        .map_err(|refused| error::part("the main world", &refused))?;
    // The costs of the propagation on this machine, every main world propagating (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
    // `007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 6): the measure the process keeps, or one posted on the workers of the
    // frame now, off every step.
    let measure =
        PropagationMeasure::start(registry, (rules, &topology), Arc::clone(&board), &scheduler)?;
    let target = OwnedStepTarget {
        world: world.id(),
        types: Arc::new(types),
        authority: AuthorityCheck::Off,
        settings: pass_counts(&host, registry),
    };
    let recipe = host.launch_recipe(target, registry.set_count())?;
    let cases = u32::try_from(scheduler.participant_slots())
        .ok()
        .and_then(NonZeroU32::new)
        .unwrap_or(NonZeroU32::MIN);
    let recipes = Arc::new(RecipeCompiler {
        compiler: scheduler.graph_compiler(),
        commands: Arc::clone(&commands),
        cases,
        outputs: conductor.output_board(),
    });
    let compiled = recipes.compile(&recipe);
    let generation = recipe.generation();
    board.give_recipe_back(recipe);
    let mut compiled = compiled?;
    let step = compiled
        .step
        .take()
        .ok_or_else(|| error::part("the main track", &"the recipe gave no graph of steps"))?
        .bind(&mut world)
        .map_err(|refused| refused.error)?;
    let service_graph = compiled
        .service
        .take()
        .ok_or_else(|| error::part("the main track", &"the recipe gave no graph of service"))?
        .bind(&mut world)
        .map_err(|refused| refused.error)?;
    let name = t3dd_collections::intern(MAIN_TRACK_NAME)
        .map_err(|refused| error::part("the main track", &refused))?;
    let spec = TrackSpec {
        name,
        rate,
        step_mode: sets.sim.step_mode,
        // A pair forms before the first step: it plays once it is formed.
        paused: paused || role == RoleChoice::LocalPair,
        role: TrackRole::Authority,
    };
    let main = conductor.add_track(
        &scheduler,
        spec,
        world,
        TrackGraphs {
            step,
            service: service_graph,
            more: Vec::new(),
        },
    )?;
    // The number of the track of the program, when it asked for one: kept before any other track
    // can be born, so that no track of the conductor ever takes it.
    if let Some(program) = commands.program_track() {
        let aside = conductor.set_aside_track()?;
        if aside != program {
            return Err(error::part(
                "the track of the program",
                &format!("the conductor kept the number {aside}, the commands go to {program}"),
            ));
        }
    }
    // Born with the graphs of generation 1 bound: in force at once.
    host.graphs_in_force(generation);
    let key =
        NameKey::new(MAIN_TRACK_NAME).map_err(|refused| error::part("the main track", &refused))?;
    let copies = service.registry_mut().track_born(main, Some(key), None);
    // The lines of its files their sets refused: the journal says them, as at the birth of
    // any other track.
    copies.journal_refused();
    let world = &mut conductor
        .track_lot(main)
        .ok_or_else(|| error::part("the main track", &"its lot is out at its birth"))?
        .world;
    world
        .install_settings(copies, service.registry().decl_index())
        .map_err(|refused| error::part("the copies of the main world", &refused))?;
    // As at the birth of any other world, its seed and its settings placed.
    world
        .make_resources()
        .map_err(|refused| error::part("the resources of the main world", &refused))?;
    conductor.open_boundary(main)?;
    // The board says the topics of the loop in the registry of the commands.
    let status_board = status_board.map(|mut board| {
        board.with_topics(Arc::clone(&commands));
        board
    });
    conductor.set_status_board(status_board);
    let global_record = record.ok_or_else(|| {
        error::part(
            "the global commands",
            &"the registry keeps no record of them",
        )
    })?;
    conductor.set_settings_service(MainSettings {
        service: Box::new(service),
        global_record,
        global,
        saves,
        fanout: None,
    });
    let mut services = FacadeServices::new(
        host,
        Arc::clone(&scheduler),
        recipes,
        task_values,
        pressure,
        post_retry,
        panics,
    );
    services.upkeep = Some(upkeep);
    services.wait = Some(wait_out);
    services.measure = Some(measure);
    services.events = Some(FacadeSorter { sorter, rest });
    // Every world born on a track of its own is made with the rules of the main world, on a
    // track of the step mode of the main track, at its rate unless the birth asks another
    // (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    if let Some(asks) = t3dd_command::published::<Arc<TrackAsks>>(&commands) {
        let unnamed = t3dd_collections::intern(UNNAMED_TRACK_NAME)
            .map_err(|refused| error::part("the tracks born", &refused))?;
        services.births = Some(WorldBirths::new(
            Arc::clone(asks),
            (rules, spec),
            key,
            unnamed,
            track_names,
        ));
        if role == RoleChoice::LocalPair {
            // The queue is empty at the start.
            let _ticket = asks.ask_pair(PairAsk { resume: !paused });
        }
    }
    pump_held.0 = false;
    services.main = Some(main);
    let conductor = on_refusal.started()?;
    Ok(LocalEngine {
        running: Some(Running {
            conductor,
            services,
            scheduler,
            commands,
        }),
        main,
        threads,
        journal_file,
        stop_limit,
        journal_closed_by: None,
        cause: ExitCause::Asked,
        run_said_a_panic: false,
        signals,
        _journal_wake: journal_wake,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_base::test_support::TestFolder;
    use t3dd_settings::Lookup;

    use super::super::tests::{launch_in, started_parts};
    use super::{pass_counts, with_conductor};
    use crate::service_only::test_host::ONE_AT_A_TIME;

    /// Fixed (test): a count of passes of the propagation other than its declared default.
    const PASSES: u32 = 5;

    /// The host inscribes `ecs.spatial.*`, and the counts of the launch hold the one of the
    /// propagation, which every world brings, as the registry resolves it: the graph of the
    /// main track compiles it in that many passes, never refused (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 46 point 2).
    #[test]
    fn the_counts_of_the_launch_hold_the_passes_of_the_propagation() {
        let _alone = ONE_AT_A_TIME.locked();
        let folder = TestFolder::new("t3dd-passes");
        // Written by the project, the one source the setting takes.
        let project = format!(
            "format = \"t3dd.settings.v1\"\n[values]\n\"ecs.spatial.depth_passes\" = {PASSES}\n"
        );
        let launch = launch_in(folder.path(), Some(&project));
        let parts = started_parts(&launch, &super::super::conductor_without_modules());
        let registry = parts.service.registry();
        let Lookup::Found { key, .. } = registry
            .decl_index()
            .lookup(t3dd_ecs::settings::EcsSpatialSettings::DEPTH_PASSES_NAME)
        else {
            panic!("the host inscribes the settings of the placement");
        };
        let Some(host) = parts.modules.as_ref() else {
            panic!("the host of the modules is born");
        };
        assert_eq!(pass_counts(host, registry).count(key), Some(PASSES));
        let engine = with_conductor(parts)
            .unwrap_or_else(|error| panic!("the engine starts: {}", crate::error_text(&error)));
        drop(engine);
    }

    /// The board of the outputs of a host has the registry its events go to: a holder let go is
    /// told to the links (`frame.output_activity_released`). Fault to see failing: a board the host
    /// gives no registry, whose event never leaves.
    #[test]
    fn the_board_of_the_outputs_sends_its_events_to_the_registry_of_the_host() {
        let _alone = ONE_AT_A_TIME.locked();
        let folder = TestFolder::new("t3dd-output-events");
        let launch = launch_in(folder.path(), None);
        let parts = started_parts(&launch, &super::super::conductor_without_modules());
        let commands = Arc::clone(&parts.commands);
        assert!(commands.topic("frame.output_activity_released").is_some());
        let engine = with_conductor(parts)
            .unwrap_or_else(|error| panic!("the engine starts: {}", crate::error_text(&error)));
        let Some(running) = engine.running.as_ref() else {
            panic!("the engine runs");
        };
        let taken = running.conductor.output_board().send_events_to(commands);
        assert!(!taken, "a registry was given already, and is kept");
        drop(engine);
    }
}
