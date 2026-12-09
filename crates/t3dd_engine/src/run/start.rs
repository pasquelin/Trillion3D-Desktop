//! The branch of a host with a conductor (`docs/design/core.md` §3.7 steps 7 and 8, amendment
//! 28 point 2 (d), amendment 29 point 1): on the parts of the common start, the conductor made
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
use std::sync::atomic::{AtomicBool, AtomicU64};

use t3dd_base::{EngineError, ModuleName, NameKey};
use t3dd_command::ServiceWaker;
use t3dd_ecs::AuthorityCheck;
use t3dd_frame::conductor::{
    ConductorDrive, FrameConductor, FrameSettings, NoServices, TrackGraphs, WaitChange, WakeHandle,
};
use t3dd_frame::service::MainSettings;
use t3dd_frame::settings::{
    FrameClockSourceSettings, FrameConductorSettings, FrameLockstepSettings, FrameMailboxSettings,
    FrameOutputSettings, FramePacingSettings, FramePipelineSettings, FrameSimSettings,
    FrameTimeSettings, FrameTracksSettings, FrameVariableStepSettings, FrameWaitHelperSettings,
    FrameWaitSettings,
};
use t3dd_frame::step::{OwnedStepSettings, OwnedStepTarget};
use t3dd_frame::track::{TrackRole, TrackSpec};
use t3dd_module::{ModuleHost, PrepareInputs};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{Address, FactSet, Lookup, SettingKey, SettingsRegistry};
use t3dd_tasks::{AttachedRole, CoreOccupancy, Scheduler};

use super::costs::PropagationMeasure;
use super::pressure::PressureTimer;
use super::role::{self, RoleMeans};
use super::sink::{CoreSink, TaskValues, WaitFollow, WaitOut, post_retry_ns};
use super::source::{FacadeServices, RecipeCompiler};
use super::world::{WorldFacts, main_rate, main_rules, main_types, main_world};
use super::{ExitCause, LocalEngine, Running};
use crate::boot::{StartParts, apply_facts, error};
use crate::engine_commands::StopAsk;
use crate::settings::foundation::EngineSettings;
use crate::settings::resolved;
use crate::tasks::upkeep::PumpParts;

/// Fixed (format): the name of the main track, under which its settings per world resolve; the
/// name of the main output is the same word.
const MAIN_TRACK_NAME: &str = "main";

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

/// The registry of commands wakes the conductor: a call waits for its service.
struct ConductorWaker(WakeHandle);

impl ServiceWaker for ConductorWaker {
    fn wake(&self) {
        self.0.wake();
    }
}

/// Whether the module `module` starts on: `module.<name>.initial_state`, as the registry resolved
/// it for the launch.
pub(super) fn initially_on(registry: &SettingsRegistry, module: ModuleName) -> bool {
    let name = format!("module.{}.initial_state", module.0);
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
/// count the registry resolved for each setting of passes a system of a module names. Node S3
/// reads them again for every later recipe.
pub(super) fn pass_counts(host: &ModuleHost, registry: &SettingsRegistry) -> OwnedStepSettings {
    let index = Arc::new(registry.decl_index().clone());
    let mut counts: Vec<(SettingKey, u32)> = Vec::new();
    for (_, declared) in host.declarations() {
        for system in declared.systems() {
            // A setting of passes refused is said by the compilation of the recipe.
            let Ok(Some(key)) = system.passes_setting(&index) else {
                continue;
            };
            if counts.iter().any(|(held, _)| *held == key) {
                continue;
            }
            if let Some(count) = registry.common_count(key) {
                counts.push((key, count));
            }
        }
    }
    OwnedStepSettings { index, counts }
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
                "engine",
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
        resolution_ns,
        memory_values,
        journal_wake,
        energy,
        modules,
        status_board,
        pressure,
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
    let registry = service.registry();
    // The role first: a role the program cannot play makes nothing of the conductor.
    let role = resolved::<EngineSettings>(registry, EngineSettings::DECL).role;
    role::judge(
        role,
        &RoleMeans::of(&commands, host.declarations().map(|(module, _)| module)),
    )?;
    let sets = conductor_sets(registry);
    let settings = FrameSettings::read(&sets)?;
    let helpers = resolved::<FrameWaitHelperSettings>(registry, FrameWaitHelperSettings::DECL);
    let waiter = sets.wait.make_waiter(&helpers, &scheduler)?;
    let attached = scheduler
        .attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)
        .map_err(|refused| error::scheduler(&refused))?;
    let conductor = on_refusal.hold(FrameConductor::new(
        &settings,
        waiter,
        attached,
        &scheduler,
        ConductorDrive::Owned,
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
    let _first = commands.set_service_waker(Box::new(ConductorWaker(conductor.wake_handle())));
    host.attach_commands(Arc::clone(&commands));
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
    // The reading of the pressure: a timer of the scheduler, not the conductor's.
    let mut pressure = PressureTimer::start(
        pressure,
        memory_values,
        socle.memory_facts.allowed_bytes,
        conductor.wake_handle(),
        Arc::clone(&scheduler),
    );
    pressure.follow(true);
    // The sink of the foundation: node S3 is the one taker of the sets a pass changed.
    let task_values = Arc::new(TaskValues::new());
    let wait_out = Arc::new(WaitOut::new());
    let journal_file = Arc::new(AtomicBool::new(socle.holds_journal_file()));
    let post_retry = Arc::new(AtomicU64::new(post_retry_ns(service.registry())));
    // The pump of the scheduler: a task of the service, posted at the return of the lots of
    // service of the main track (`core.md` amendment 30 point 2 (c)).
    let upkeep = crate::tasks::upkeep::start_pump(PumpParts {
        commands: &commands,
        scheduler: &scheduler,
        settings: service.registry(),
        topology: topology.clone(),
        resolution_ns,
        board: Arc::clone(&board),
        wake: conductor.wake_handle(),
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
        energy,
        upkeep: Arc::clone(&upkeep),
        wait: WaitFollow::new(
            WaitChange {
                wait: sets.wait.clone(),
                helpers,
            },
            Arc::clone(&wait_out),
        ),
    }));
    // The main world, and the recipe of generation 1 for it, compiled and bound off the frame.
    let registry = service.registry();
    let rate = main_rate(registry);
    let types = main_types(&host)?;
    let rules = main_rules(
        registry,
        &WorldFacts {
            topology: &topology,
            memory_budget_bytes: memory_values.budget_bytes,
            rate,
        },
    );
    let mut world = main_world(&types, &rules)?;
    // The costs of the propagation on this machine, when the main world propagates: the measure
    // the process keeps, or one posted on the workers of the frame now, off every step.
    let measure = if PropagationMeasure::wanted(&types) {
        Some(PropagationMeasure::start(
            registry,
            (rules, &topology),
            Arc::clone(&board),
            &scheduler,
        )?)
    } else {
        t3dd_journal::journal!(
            info,
            "engine",
            "the costs of the propagation are not measured: the main world holds no placement"
        );
        None
    };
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
        paused: false,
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
    // Born with the graphs of generation 1 bound: in force at once (point 146).
    host.graphs_in_force(generation);
    let key =
        NameKey::new(MAIN_TRACK_NAME).map_err(|refused| error::part("the main track", &refused))?;
    let copies = service.registry_mut().track_born(main, Some(key), None);
    // The lines of its files their sets refused: the journal says them, as at the birth of
    // any other track.
    copies.journal_refused();
    conductor
        .track_lot(main)
        .ok_or_else(|| error::part("the main track", &"its lot is out at its birth"))?
        .world
        .install_settings(copies)
        .map_err(|refused| error::part("the copies of the main world", &refused))?;
    conductor.open_boundary(main)?;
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
    );
    services.upkeep = Some(upkeep);
    services.wait = Some(wait_out);
    services.measure = measure;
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
        journal_file,
        journal_closed_by: None,
        cause: ExitCause::Asked,
        _journal_wake: journal_wake,
    })
}
