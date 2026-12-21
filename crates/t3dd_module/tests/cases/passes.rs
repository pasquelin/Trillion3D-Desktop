//! The counts of passes of the recipes of node S3, in a host that holds `ecs.spatial.*`
//! (`004-monde-entites-et-composants` 46.2, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 3): the propagation, which
//! every world brings, keeps its count from one recipe to the next; and a new value of a setting
//! that waits for a new graph of steps, written on a running host, compiles the graph again and
//! is said reloaded once its graphs are in force (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).

use core::ops::Range;
use std::sync::Arc;
use t3dd_base::test_support::{Outcome, allocations_of};

use t3dd_base::TrackId;
use t3dd_ecs::settings::{EcsAuthoritySettings, EcsSpatialSettings};
use t3dd_ecs::spatial::PROPAGATE;
use t3dd_ecs::{AuthorityCheck, FrozenTypes, World};
use t3dd_frame::conductor::{LotChoice, TrackHook};
use t3dd_frame::service::{CompiledTrackGraphs, ServiceTemplate};
use t3dd_frame::step::{OwnedStepSettings, OwnedStepTarget, StepTemplate};
use t3dd_frame::track::FrameError;
use t3dd_module::{
    GraphRecipe, ModuleDemand, ModuleHost, ModuleState, ModuleStateSettings, PresentModule,
    RecipeId, ServeLent, ServeReport, ServiceContext, codes,
};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::test_support::{project_swap, session_write, setting_key};
use t3dd_settings::{
    Address, FactSet, SettingRef, SettingType, SettingValue, SettingsEntry, TrackName,
};
use t3dd_tasks::{GraphSpec, Scheduler};

use super::common::{
    Bench, Log, Witness, ask, launch_in_force, present, reads_track,
    scheduler_refusing_preparations, serve_only, serve_with, settings_lot, settings_service, until,
    witness, world,
};

/// The log of the module of the tests that shapes no graph.
static QUIET_LOG: Log = Log::new();
/// A module that declares no system: switched on, it raises the generation wanted without
/// changing what the graphs hold.
static QUIET: Witness = Witness {
    shapes_graphs: false,
    ..witness("quiet", &QUIET_LOG)
};
static P_QUIET: PresentModule = present("quiet", &[], &QUIET);

/// Counts the nodes of the propagation in each graph of steps it judges.
#[derive(Default)]
struct PropagationNodes(Option<usize>);

impl TrackHook for PropagationNodes {
    /// Never asked: the hook only judges the graphs the recipes compile.
    fn next_lot(&mut self, track: TrackId) -> LotChoice {
        LotChoice::NotYet { wake_on: track }
    }

    fn validate_graph(&mut self, _track: TrackId, graph: &GraphSpec) -> Result<(), FrameError> {
        let nodes = graph
            .nodes
            .iter()
            .filter(|node| node.name == PROPAGATE.name);
        self.0 = Some(nodes.count());
        Ok(())
    }
}

/// The settings service of a host that holds `ecs.spatial.*` and `ecs.authority.*`.
fn spatial_service() -> Outcome<SettingsService> {
    settings_service(
        &[
            ("ecs", EcsSpatialSettings::DECL),
            ("ecs", EcsAuthoritySettings::DECL),
            ("module", ModuleStateSettings::DECL),
        ],
        &[("modules", &[])],
        FactSet::new(),
        &[],
    )
}

/// The target of the launch for `world`, its counts of passes read in the registry of
/// `service` as the facade reads them.
fn launch_target(world: &World, service: &SettingsService) -> OwnedStepTarget {
    let registry = service.registry();
    let mut settings = OwnedStepSettings {
        index: Arc::new(registry.decl_index().clone()),
        counts: Vec::new(),
    };
    settings.read_counts(&mut core::iter::empty(), &|key| registry.common_count(key));
    OwnedStepTarget {
        world: world.id(),
        types: Arc::new(world.types().clone()),
        authority: AuthorityCheck::Off,
        settings,
    }
}

/// The nodes of the propagation in the graph of steps `recipe` compiles.
fn propagation_nodes(
    recipe: &GraphRecipe,
    scheduler: &Scheduler,
    commands: &Arc<t3dd_command::Registry>,
) -> Result<usize, FrameError> {
    let mut hook = PropagationNodes::default();
    compiled(
        recipe,
        scheduler,
        commands,
        Some((TrackId::MAIN, &mut hook)),
    )?;
    Ok(hook.0.unwrap_or(0))
}

/// The graphs `recipe` compiles on `scheduler`, the graph of service that of the main track
/// serving `commands`, judged by `hook` when given.
fn compiled(
    recipe: &GraphRecipe,
    scheduler: &Scheduler,
    commands: &Arc<t3dd_command::Registry>,
    hook: Option<(TrackId, &mut dyn TrackHook)>,
) -> Result<CompiledTrackGraphs, FrameError> {
    recipe.compile(
        &scheduler.graph_compiler(),
        StepTemplate::ordinary(),
        ServiceTemplate::main(Arc::clone(commands)),
        hook,
    )
}

/// Why a lot of the settings makes no value running, when the test says nothing more.
const NOTHING_RUNNING: &str = "no value made running";

/// The settings service a test lends node S3, and a handle on the registry of the bench, which its
/// lots begin on; everything else reads `bench.commands`.
struct LentSettings {
    service: SettingsService,
    commands: Arc<t3dd_command::Registry>,
}

impl LentSettings {
    /// Lot `at` of the settings, `said` in it (`settings_lot`): the counts of the values each
    /// `Reloaded` it applied made running.
    fn lot(&mut self, at: u64, said: Option<SettingsEntry>) -> Vec<u32> {
        settings_lot(&mut self.service, &self.commands, at, said)
    }

    /// Lot `at` of the settings, `said` in it, makes no value running, for the reason `why`.
    fn quiet_lot(&mut self, at: u64, said: Option<SettingsEntry>, why: &str) {
        assert!(self.lot(at, said).is_empty(), "lot {at}: {why}");
    }
}

/// A host launched in a registry that holds `ecs.spatial.*`, its launch compiled and in force,
/// with what it runs on: its bench, its settings, and the nodes of the propagation of the launch.
type Launched = (Bench, LentSettings, usize);

/// The host of `Launched`, the modules `present` in it, none asked on. Unlike `launch_in_force`
/// and `launched` of the common aids, whose launch reads no setting of passes and whose
/// propagation is never counted, the target of the launch reads the counts of passes of the
/// registry, as the facade reads them, and the launch is compiled — the nodes of its propagation
/// counted — and its graphs said in force.
fn passes_host(present: &[&'static PresentModule]) -> Outcome<Launched> {
    let mut bench = Bench::prepared(present, false)?;
    let mut service = spatial_service()?;
    bench.reads_settings(&mut service)?;
    let target = launch_target(&bench.world, &service);
    let launch = bench
        .host
        .launch_recipe(target, service.registry().set_count())?;
    let propagation = propagation_nodes(&launch, &bench.scheduler, &bench.commands)?;
    bench.host.graphs_in_force(launch.generation());
    bench.host.board().give_recipe_back(launch);
    let commands = Arc::clone(&bench.commands);
    let settings = LentSettings { service, commands };
    Ok((bench, settings, propagation))
}

/// A second recipe of a host that holds `ecs.spatial.*` keeps the count of the propagation:
/// its graph of steps compiles, the propagation in the declared passes, never refused for a
/// count not read (`ecs.passes_refused`).
#[test]
fn a_second_recipe_keeps_the_passes_of_the_propagation() -> Outcome {
    let (mut bench, mut settings, propagation) = passes_host(&[])?;
    let declared = usize::try_from(default_passes())?;
    assert_eq!(propagation, declared);
    let types = Arc::new(bench.world.types().clone());
    let mut ctx = ServiceContext::main(&mut bench.world);
    // The types of the main world changed: a second recipe is due.
    bench.host.types_changed(types);
    let report = serve_with(&mut bench.host, &mut ctx, &mut settings.service);
    assert!(report.recipe_built, "{report:?}");
    let second = taken(&bench.host, None)?;
    assert_eq!(
        propagation_nodes(&second, &bench.scheduler, &bench.commands)?,
        declared
    );
    bench.host.board().give_recipe_back(second);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// Node S3 lent `service`, as the facade lends it, without a budget and with nothing said in
/// force: the graphs come in force only when a test says so.
fn node_s3(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    service: &mut SettingsService,
) -> ServeReport {
    host.serve(
        ctx,
        ServeLent {
            settings: Some(service),
            budget: None,
        },
    )
}

/// Lot `at` of the settings, `said` in it, makes no value running; then node S3 serves, as in
/// `node_s3`: its report.
fn lot_served(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    settings: &mut LentSettings,
    at: u64,
    said: Option<SettingsEntry>,
) -> ServeReport {
    lot_served_quiet(host, ctx, settings, at, said, NOTHING_RUNNING)
}

/// `lot_served`, the lot making no value running for the reason `why`.
fn lot_served_quiet(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    settings: &mut LentSettings,
    at: u64,
    said: Option<SettingsEntry>,
    why: &str,
) -> ServeReport {
    settings.quiet_lot(at, said, why);
    node_s3(host, ctx, &mut settings.service)
}

/// The value of a setting that runs in a world, and the one that would.
type RunningAndEffective = (Option<SettingValue>, Option<SettingValue>);

/// The values of `ecs.authority.check`: the mode `running`, and `effective` the one that would.
fn modes(running: AuthorityCheck, effective: AuthorityCheck) -> RunningAndEffective {
    (Some(running.to_value()), Some(effective.to_value()))
}

/// The value of `setting` that runs in the world of the tests, and the one that would.
fn running_and_effective(
    service: &SettingsService,
    setting: SettingRef,
) -> Outcome<RunningAndEffective> {
    running_and_effective_in(service, setting, TrackId::MAIN)
}

/// The value of `setting` that runs in the world of `track`, and the one that would.
fn running_and_effective_in(
    service: &SettingsService,
    setting: SettingRef,
    track: TrackId,
) -> Outcome<RunningAndEffective> {
    let registry = service.registry();
    let name = setting.decl().ok_or("the setting is declared")?.name;
    let key = setting_key(registry.decl_index(), name);
    let address = Address::Track(TrackName::Id(track));
    Ok((
        registry.running(key, address).cloned(),
        registry.effective(key, address).cloned(),
    ))
}

/// After the graphs that hold a new value come in force: the next pass of node S3 says the graph
/// reloaded, node S1 of the next lot makes the value running — one `Reloaded`, one value —; no
/// recipe follows, of the main world or of another, and the lot after says nothing more. `first`
/// is the instant of the first of those lots.
fn reloaded_once(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    settings: &mut LentSettings,
    first: u64,
) {
    let mut said = Vec::new();
    for at in first..first + 3 {
        said.extend(settings.lot(at, None));
        let report = node_s3(host, ctx, &mut settings.service);
        assert!(!report.recipe_built, "lot {at}: {report:?}");
        assert_eq!(report.world_recipes_built, 0, "lot {at}: {report:?}");
    }
    assert_eq!(said, [1], "one value made running, once");
    assert_eq!(settings.service.next_due(), None, "nothing more is owed");
}

/// The count of passes of the propagation the setting declares.
fn default_passes() -> u32 {
    EcsSpatialSettings::default().depth_passes
}

/// Another count of passes, within the bounds of the setting.
fn other_passes() -> u32 {
    default_passes() / 2
}

/// The project file of `service` read again, giving `ecs.spatial.depth_passes` the count
/// `written`: how a running program gets a new value of a setting of the project.
fn passes_written(service: &SettingsService, written: u32) -> Outcome<SettingsEntry> {
    let name = EcsSpatialSettings::DEPTH_PASSES
        .decl()
        .ok_or("the setting is declared")?
        .name;
    Ok(project_swap(
        service.registry().decl_index(),
        &[(name, passes_value(written))],
        u64::from(written),
    ))
}

/// The count of passes `count`, as a value of `ecs.spatial.depth_passes`.
fn passes_value(count: u32) -> SettingValue {
    SettingValue::Unsigned(u64::from(count))
}

/// The values of `ecs.spatial.depth_passes` while `written` waits: the declared count running,
/// `written` the one that would.
fn passes_waiting(written: u32) -> RunningAndEffective {
    (
        Some(passes_value(default_passes())),
        Some(passes_value(written)),
    )
}

/// Lot `at` of `lot_served`, the project file read again in it giving
/// `ecs.spatial.depth_passes` the count `written` (`passes_written`): the report of node S3.
fn passes_served(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    settings: &mut LentSettings,
    at: u64,
    written: u32,
) -> Outcome<ServeReport> {
    let swap = passes_written(&settings.service, written)?;
    Ok(lot_served(host, ctx, settings, at, Some(swap)))
}

/// An older recipe of the main world, due for its types `types`: built by node S3 in lot `at` of
/// `lot_served`, then taken by the facade.
fn older_recipe(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    settings: &mut LentSettings,
    at: u64,
    types: Arc<FrozenTypes>,
) -> Outcome<GraphRecipe> {
    host.types_changed(types);
    assert!(lot_served(host, ctx, settings, at, None).recipe_built);
    taken(host, None)
}

/// Over the lots `lots`, each making no value running for the reason `why` and served by node S3,
/// the count of passes `written` still waits (`passes_waiting`), and no recipe, of the main world
/// or of another world held, is built in any of them.
fn passes_wait_over(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    settings: &mut LentSettings,
    lots: Range<u64>,
    why: &str,
    written: u32,
) -> Outcome {
    let setting = EcsSpatialSettings::DEPTH_PASSES;
    let waiting = passes_waiting(written);
    for at in lots {
        let report = lot_served_quiet(host, ctx, settings, at, None, why);
        assert!(!report.recipe_built, "lot {at}: {report:?}");
        assert_eq!(report.world_recipes_built, 0, "lot {at}: {report:?}");
        let values = running_and_effective(&settings.service, setting)?;
        assert_eq!(values, waiting, "lot {at}");
    }
    Ok(())
}

/// A recipe of the same generation already out to be compiled when a count of passes is
/// written: its graphs coming in force say nothing reloaded, since they do not hold the new
/// value; only the graphs of the recipe that holds it do, once, told by its identity
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). By the generation alone, the older graphs said the
/// value running before any graph held it.
#[test]
fn only_the_graphs_of_the_recipe_that_holds_the_waits_say_them_reloaded() -> Outcome {
    let (mut bench, mut settings, _) = passes_host(&[])?;
    let written = other_passes();
    let setting = EcsSpatialSettings::DEPTH_PASSES;
    let types = Arc::new(bench.world.types().clone());
    let mut ctx = ServiceContext::main(&mut bench.world);
    // An older recipe, due for the types of the main world, taken by the facade.
    let older = older_recipe(&mut bench.host, &mut ctx, &mut settings, 1, types)?;
    // Then the count is written: a newer recipe of the same generation holds it.
    assert!(passes_served(&mut bench.host, &mut ctx, &mut settings, 2, written)?.recipe_built);
    let newer = taken(&bench.host, None)?;
    assert_eq!(older.generation(), newer.generation());
    assert_ne!(older.id(), newer.id());
    assert_eq!(
        propagation_nodes(&newer, &bench.scheduler, &bench.commands)?,
        usize::try_from(written)?
    );
    // The graphs of the older recipe come in force: nothing reloaded by graphs that do not hold
    // the value, which still waits, lots after.
    in_force(&mut bench.host, older);
    passes_wait_over(
        &mut bench.host,
        &mut ctx,
        &mut settings,
        3..6,
        "nothing reloaded by graphs that do not hold the value",
        written,
    )?;
    // Those of the newer recipe: said reloaded, once.
    in_force(&mut bench.host, newer);
    reloaded_once(&mut bench.host, &mut ctx, &mut settings, 6);
    let (running, effective) = running_and_effective(&settings.service, setting)?;
    assert_eq!(running, effective);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// `ecs.spatial.depth_passes` written on a running host, by the project file read again: the
/// next recipe of node S3 compiles the propagation in the new count of passes, its graphs come
/// in force at the generation in force, and only once they are in force is the value said
/// running, by one `Reloaded`. Before `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, the value waited for ever and no graph was
/// compiled again.
#[test]
fn a_count_of_passes_written_on_a_running_host_compiles_the_graph_again() -> Outcome {
    let (mut bench, mut settings, propagation) = passes_host(&[])?;
    let (declared, written) = (default_passes(), other_passes());
    assert_eq!(propagation, usize::try_from(declared)?);
    let setting = EcsSpatialSettings::DEPTH_PASSES;
    let mut ctx = ServiceContext::main(&mut bench.world);
    let report = passes_served(&mut bench.host, &mut ctx, &mut settings, 1, written)?;
    assert!(report.recipe_built, "{report:?}");
    let recipe = taken(&bench.host, None)?;
    assert!(
        recipe.renews_graphs_in_force(),
        "not out of date at its generation"
    );
    assert_eq!(
        propagation_nodes(&recipe, &bench.scheduler, &bench.commands)?,
        usize::try_from(written)?
    );
    // Compiled, not in force yet: the value still waits, a lot after as well.
    let waiting = passes_waiting(written);
    assert_eq!(running_and_effective(&settings.service, setting)?, waiting);
    passes_wait_over(
        &mut bench.host,
        &mut ctx,
        &mut settings,
        2..3,
        NOTHING_RUNNING,
        written,
    )?;
    // Its graphs installed.
    in_force(&mut bench.host, recipe);
    reloaded_once(&mut bench.host, &mut ctx, &mut settings, 3);
    let (running, effective) = running_and_effective(&settings.service, setting)?;
    assert_eq!(running, effective);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// `ecs.authority.check` of the main world written on a running host: the next recipe of node S3
/// is built for the new mode, its graphs carry it, and the value is said running, by one
/// `Reloaded`, once they are in force. Before `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, the value waited for ever and no
/// graph was compiled again.
#[test]
fn a_mode_of_authority_written_on_a_running_host_compiles_the_graph_again() -> Outcome {
    let (mut bench, mut settings, _) = passes_host(&[])?;
    let setting = EcsAuthoritySettings::CHECK;
    let declared = EcsAuthoritySettings::default().check;
    let written = AuthorityCheck::Remote;
    assert_ne!(written, declared);
    let write = mode_written(TrackId::MAIN, written);
    let mut ctx = ServiceContext::main(&mut bench.world);
    let report = lot_served(&mut bench.host, &mut ctx, &mut settings, 1, Some(write));
    assert!(report.recipe_built, "{report:?}");
    let recipe = taken(&bench.host, None)?;
    assert_eq!(recipe.authority(), Some(written));
    // The graphs, which hold the board by their node of service, go at once.
    let carried = compiled(&recipe, &bench.scheduler, &bench.commands, None)?.authority;
    assert_eq!(carried, Some(written), "the graphs carry the new mode");
    assert_eq!(
        running_and_effective(&settings.service, setting)?,
        modes(declared, written)
    );
    in_force(&mut bench.host, recipe);
    reloaded_once(&mut bench.host, &mut ctx, &mut settings, 2);
    assert_eq!(
        running_and_effective(&settings.service, setting)?,
        modes(written, written)
    );
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// What the facade does with the recipe node S3 posted, its compilation left out: the recipe
/// taken; dropped as out of date — below the generation in force, or at it without renewing the
/// graphs —, said dropped to the host; otherwise its graphs said in force. The identity of the
/// recipe whose graphs came in force, if any.
fn facade_takes(host: &mut ModuleHost) -> Option<RecipeId> {
    let board = host.board();
    let recipe = board.take_recipe()?;
    let in_force = board.generation_in_force();
    let (generation, id) = (recipe.generation(), recipe.id());
    let out_of_date =
        generation < in_force || (generation == in_force && !recipe.renews_graphs_in_force());
    board.give_recipe_back(recipe);
    if out_of_date {
        host.recipe_dropped(id);
        return None;
    }
    host.recipe_in_force(generation, id);
    Some(id)
}

/// Over `lots` lots from the instant `first`, each lot served by node S3 and followed by the
/// facade: the counts of the values each `Reloaded` made running, and the recipes the facade
/// dropped as out of date.
fn lots_with_the_facade(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    settings: &mut LentSettings,
    first: u64,
    lots: u64,
) -> (Vec<u32>, u32) {
    let mut said = Vec::new();
    let mut dropped = 0;
    for at in first..first + lots {
        said.extend(settings.lot(at, None));
        node_s3(host, ctx, &mut settings.service);
        let posted = host.board().demand().contains(ModuleDemand::RECIPE_READY);
        if posted && facade_takes(host).is_none() {
            dropped += 1;
        }
    }
    (said, dropped)
}

/// Fixed (structure): the lots a test of the facade looks at, far more than the few a recipe
/// takes to come in force and its `Reloaded` to be applied.
const FACADE_LOTS: u64 = 12;

/// The recipe that holds a new count of passes is not lost when the generation wanted rises
/// behind it: an older recipe of the same generation, due for the types, comes in force first;
/// then a module that shapes no graph is switched on, which raises the generation wanted. The
/// recipe that holds the count stays in flight — the older one landing does not empty the
/// flight, so no shortcut raises the generation in force past it —, and a recipe of the new
/// generation holds the count; once in force, the value is said running, once. Before the
/// flight was kept by the identity of a recipe, the older graphs emptied it, the generation in
/// force rose by the shortcut, the recipe that held the count was dropped as out of date, and
/// the value waited for ever (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
#[test]
fn a_recipe_holding_the_waits_is_not_lost_behind_a_switch() -> Outcome {
    let (mut bench, mut settings, _) = passes_host(&[&P_QUIET])?;
    let setting = EcsSpatialSettings::DEPTH_PASSES;
    let written = other_passes();
    let types = Arc::new(bench.world.types().clone());
    let mut ctx = ServiceContext::main(&mut bench.world);
    let older = older_recipe(&mut bench.host, &mut ctx, &mut settings, 1, types)?;
    assert!(passes_served(&mut bench.host, &mut ctx, &mut settings, 2, written)?.recipe_built);
    in_force(&mut bench.host, older);
    ask(&bench.host, "quiet", true, 1)?;
    let (said, dropped) =
        lots_with_the_facade(&mut bench.host, &mut ctx, &mut settings, 3, FACADE_LOTS);
    // The recipe of the new generation, which holds the count, comes in force; none that holds
    // it is dropped as out of date behind a generation raised without a recipe.
    assert_eq!(dropped, 0, "no recipe dropped");
    assert_eq!(said, [1], "the count said running once");
    let (running, effective) = running_and_effective(&settings.service, setting)?;
    assert_eq!(running, Some(passes_value(written)));
    assert_eq!(running, effective);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// The recipe that holds the waits dropped by the facade as out of date: a recipe is due again,
/// which holds them, and its graphs coming in force say the value running, once.
#[test]
fn a_dropped_recipe_that_held_the_waits_makes_another_due() -> Outcome {
    let (mut bench, mut settings, _) = passes_host(&[])?;
    let setting = EcsSpatialSettings::DEPTH_PASSES;
    let written = other_passes();
    let mut ctx = ServiceContext::main(&mut bench.world);
    assert!(passes_served(&mut bench.host, &mut ctx, &mut settings, 1, written)?.recipe_built);
    let held = taken(&bench.host, None)?;
    bench.host.recipe_dropped(held.id());
    bench.host.board().give_recipe_back(held);
    let (said, dropped) =
        lots_with_the_facade(&mut bench.host, &mut ctx, &mut settings, 2, FACADE_LOTS);
    assert_eq!(dropped, 0, "the recipe due again comes in force");
    assert_eq!(said, [1], "the count said running once");
    let (running, _) = running_and_effective(&settings.service, setting)?;
    assert_eq!(running, Some(passes_value(written)));
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// The mode of authority is reached only by the graphs of the recipe built for it: an older
/// recipe of the same generation, due for the types, comes in force after the mode was written;
/// the next recipe still carries the mode, and once its graphs are in force the value is said
/// running, once. Before the identity of a recipe kept what is reached, the older graphs said
/// the mode reached, the next recipe no longer carried it, and `Reloaded` made `remote` the
/// running value of a world left `off` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
#[test]
fn only_the_recipe_built_for_a_mode_reaches_it() -> Outcome {
    let (mut bench, mut settings, _) = passes_host(&[])?;
    let setting = EcsAuthoritySettings::CHECK;
    let written = AuthorityCheck::Remote;
    let types = Arc::new(bench.world.types().clone());
    let mut ctx = ServiceContext::main(&mut bench.world);
    let older = older_recipe(
        &mut bench.host,
        &mut ctx,
        &mut settings,
        1,
        Arc::clone(&types),
    )?;
    assert_eq!(older.authority(), None);
    let write = mode_written(TrackId::MAIN, written);
    assert!(lot_served(&mut bench.host, &mut ctx, &mut settings, 2, Some(write)).recipe_built);
    // The older graphs come in force: the mode is not reached by them.
    in_force(&mut bench.host, older);
    bench.host.types_changed(types);
    assert!(lot_served(&mut bench.host, &mut ctx, &mut settings, 3, None).recipe_built);
    let newer = taken(&bench.host, None)?;
    assert_eq!(newer.authority(), Some(written), "the mode is still waited");
    in_force(&mut bench.host, newer);
    reloaded_once(&mut bench.host, &mut ctx, &mut settings, 4);
    assert_eq!(
        running_and_effective(&settings.service, setting)?,
        modes(written, written)
    );
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// Serves without the facade until node S3 builds a recipe: whether it did.
fn serve_until_built(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>) -> bool {
    until(|| serve_only(host, ctx).recipe_built)
}

static LOWER_LOG: Log = Log::new();
static LOWER_FIRST: Witness = witness("lower_first", &LOWER_LOG);
static LOWER_NEXT: Witness = witness("lower_next", &LOWER_LOG);
static P_LOWER_FIRST: PresentModule = present("lower_first", &[], &LOWER_FIRST);
static P_LOWER_NEXT: PresentModule = present("lower_next", &[], &LOWER_NEXT);

/// A recipe of a lower generation than the last built, refused, still fails the switch-on that
/// waits for its graphs, and a set without it is wanted; the switch-on of the later recipe is
/// spared. Only an older recipe of the same generation as the last built passes the refusal by
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 3b (b)): judged by the identity alone, the module
/// stayed waiting, the later recipe was compiled for nothing, and its own switch-on failed in
/// the end.
#[test]
fn a_refused_recipe_of_a_lower_generation_fails_its_starts() -> Outcome {
    let mut bench = Bench::prepared(&[&P_LOWER_FIRST, &P_LOWER_NEXT], false)?;
    launch_in_force(&mut bench.host, &bench.world)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    ask(&bench.host, "lower_first", true, 1)?;
    assert!(serve_until_built(&mut bench.host, &mut ctx));
    let first = taken(&bench.host, None)?;
    ask(&bench.host, "lower_next", true, 2)?;
    assert!(serve_until_built(&mut bench.host, &mut ctx));
    let next = taken(&bench.host, None)?;
    assert!(next.generation() > first.generation());
    bench
        .host
        .recipe_refused(first.generation(), first.id(), codes::GRAPHS_REFUSED);
    // Its switch-on failed: it goes off, through its stop while its preparation still runs.
    let failed = |name| {
        matches!(
            bench.host.board().state_of(name),
            Some(ModuleState::Off | ModuleState::Stopping)
        )
    };
    assert!(failed("lower_first"), "its switch-on failed");
    assert!(!failed("lower_next"), "the later switch-on is spared");
    assert!(
        bench.host.board().wanted_generation() > next.generation(),
        "a set without it is wanted"
    );
    bench.host.board().give_recipe_back(first);
    bench.host.board().give_recipe_back(next);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

static KEPT_LOG: Log = Log::new();
static KEPT: Witness = witness("set_kept", &KEPT_LOG);
static P_KEPT: PresentModule = present("set_kept", &[], &KEPT);

/// The graphs of an older recipe of the generation of the last built make its set the set in
/// force — every recipe of a generation holds the same set —: a module switched off, then on
/// again once those graphs are in force, gets a recipe that carries its systems, never the
/// shortcut that raises the generation without one. Judged by the identity alone, the set in
/// force stayed the one with the module, and the shortcut installed it on graphs without its
/// systems (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 3b (b)).
#[test]
fn the_set_in_force_follows_an_older_recipe_of_its_generation() -> Outcome {
    let mut bench = Bench::prepared(&[&P_KEPT], true)?;
    launch_in_force(&mut bench.host, &bench.world)?;
    let types = Arc::new(bench.world.types().clone());
    let mut ctx = ServiceContext::main(&mut bench.world);
    assert!(until(|| {
        serve_only(&mut bench.host, &mut ctx);
        bench.host.board().state_of("set_kept") == Some(ModuleState::On)
    }));
    ask(&bench.host, "set_kept", false, 1)?;
    assert!(serve_until_built(&mut bench.host, &mut ctx));
    let without = taken(&bench.host, None)?;
    bench.host.types_changed(types);
    assert!(serve_until_built(&mut bench.host, &mut ctx));
    let renewed = taken(&bench.host, None)?;
    assert_eq!(renewed.generation(), without.generation());
    // The older graphs come in force; the renewed recipe is refused.
    bench
        .host
        .recipe_in_force(without.generation(), without.id());
    bench
        .host
        .recipe_refused(renewed.generation(), renewed.id(), codes::GRAPHS_REFUSED);
    bench.host.board().give_recipe_back(without);
    bench.host.board().give_recipe_back(renewed);
    ask(&bench.host, "set_kept", true, 2)?;
    assert!(
        serve_until_built(&mut bench.host, &mut ctx),
        "a recipe that carries its systems"
    );
    let with = taken(&bench.host, None)?;
    bench.host.board().give_recipe_back(with);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

static REFUSED_POST_LOG: Log = Log::new();
static REFUSED_POST: Witness = witness("refused_post", &REFUSED_POST_LOG);
static P_REFUSED_POST: PresentModule = present("refused_post", &[], &REFUSED_POST);

/// A preparation refused at its post while the recipe that holds its module compiles: the
/// switch-on fails, and a set without the module is wanted at once, so that a recipe built
/// next — here for the types of the main world — is of a new generation, never one more recipe
/// of the generation that holds the module with a set that does not. Without it, the two
/// recipes of one generation held two sets, and the set in force followed whichever came in
/// force last (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 3b (d)).
#[test]
fn a_switch_on_failed_at_its_post_wants_another_set() -> Outcome {
    let mut bench = Bench::prepared_on(
        &[&P_REFUSED_POST],
        false,
        scheduler_refusing_preparations()?,
    )?;
    launch_in_force(&mut bench.host, &bench.world)?;
    let types = Arc::new(bench.world.types().clone());
    let mut ctx = ServiceContext::main(&mut bench.world);
    ask(&bench.host, "refused_post", true, 1)?;
    assert!(serve_until_built(&mut bench.host, &mut ctx));
    let with = taken(&bench.host, None)?;
    assert!(until(|| {
        serve_only(&mut bench.host, &mut ctx);
        bench.host.board().state_of("refused_post") == Some(ModuleState::Off)
    }));
    // The facade is done with the recipe that held it.
    let with_generation = with.generation();
    bench.host.board().give_recipe_back(with);
    bench.host.types_changed(types);
    assert!(serve_until_built(&mut bench.host, &mut ctx));
    let without = taken(&bench.host, None)?;
    assert!(
        without.generation() > with_generation,
        "a set without the module is of a new generation"
    );
    bench.host.board().give_recipe_back(without);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// Fixed (test): the track of the world other than the main one the host holds.
const OTHER: TrackId = TrackId::from_raw(1);

/// A world other than the main one, born on the track `OTHER` with its settings, held by `host`
/// with the target of its graphs as its birth compiles them: the counts of passes read in the
/// effective values of `service`.
fn held_world(host: &mut ModuleHost, service: &mut SettingsService) -> Outcome<World> {
    let mut other = world()?;
    reads_track(&mut other, service.registry_mut(), OTHER)?;
    host.hold_world_graph(OTHER, launch_target(&other, service))?;
    Ok(other)
}

/// The mode of authority `mode` written to the world of `track`, by the session.
fn mode_written(track: TrackId, mode: AuthorityCheck) -> SettingsEntry {
    session_write(
        EcsAuthoritySettings::CHECK,
        Address::Track(TrackName::Id(track)),
        mode.to_value(),
    )
}

/// The recipe in the place of the board, which must be of the world of `track` (`None`: the main
/// world).
fn taken(host: &ModuleHost, track: Option<TrackId>) -> Outcome<GraphRecipe> {
    let recipe = host.board().take_recipe().ok_or("a recipe is posted")?;
    assert_eq!(recipe.id().track(), track, "{recipe:?}");
    Ok(recipe)
}

/// The recipe given back to the board, untouched, its identity kept for what the test says of it.
fn given_back(host: &ModuleHost, recipe: GraphRecipe) -> RecipeId {
    let id = recipe.id();
    host.board().give_recipe_back(recipe);
    id
}

/// Its graphs in force, the recipe given back, as the facade does.
fn in_force(host: &mut ModuleHost, recipe: GraphRecipe) {
    host.recipe_in_force(recipe.generation(), recipe.id());
    host.board().give_recipe_back(recipe);
}

/// `ecs.authority.check` of a world other than the main one written on a running host that holds
/// it: node S3 builds the recipe of that world alone — the same kind of recipe as the main
/// world's, posted in the same place, its graphs carrying the new mode —, never the recipe of the
/// main world, and the value is said running for that world, by one `Reloaded`, once its graph is
/// in force (`004-monde-entites-et-composants` 57.1).
#[test]
fn a_wait_of_another_world_compiles_its_graph_again() -> Outcome {
    let (mut bench, mut settings, _) = passes_host(&[])?;
    let _other = held_world(&mut bench.host, &mut settings.service)?;
    let setting = EcsAuthoritySettings::CHECK;
    let declared = EcsAuthoritySettings::default().check;
    let written = AuthorityCheck::Remote;
    assert_ne!(written, declared);
    let mut ctx = ServiceContext::main(&mut bench.world);
    let write = mode_written(OTHER, written);
    let report = lot_served(&mut bench.host, &mut ctx, &mut settings, 1, Some(write));
    assert_eq!(report.world_recipes_built, 1, "{report:?}");
    assert!(!report.recipe_built, "the main world is not compiled again");
    let recipe = taken(&bench.host, Some(OTHER))?;
    assert_eq!(recipe.authority(), Some(written));
    let graphs = compiled(&recipe, &bench.scheduler, &bench.commands, None)?;
    assert_eq!(
        graphs.authority,
        Some(written),
        "its graphs carry the new mode"
    );
    assert!(graphs.service.is_none(), "its graph of steps alone");
    let waiting = modes(declared, written);
    assert_eq!(
        running_and_effective_in(&settings.service, setting, OTHER)?,
        waiting
    );
    // Compiled, not in force yet: the value still waits, a lot after as well.
    let report = lot_served(&mut bench.host, &mut ctx, &mut settings, 2, None);
    assert!(!report.recipe_built, "{report:?}");
    assert_eq!(report.world_recipes_built, 0, "{report:?}");
    assert_eq!(
        running_and_effective_in(&settings.service, setting, OTHER)?,
        waiting
    );
    in_force(&mut bench.host, recipe);
    reloaded_once(&mut bench.host, &mut ctx, &mut settings, 3);
    assert_eq!(
        running_and_effective_in(&settings.service, setting, OTHER)?,
        modes(written, written)
    );
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// `ecs.spatial.depth_passes`, a common value, written on a running host that holds another
/// world: node S3 builds the recipe of the main world, then, the place of the board free, that of
/// the other world, each with the propagation in the new count of passes; the graphs of the main
/// world in force, the value still waits, three lots long; once those of the other world are in
/// force too, it is said running, by one `Reloaded` (`004-monde-entites-et-composants` 57.1).
#[test]
fn a_common_value_is_in_force_once_every_world_is_compiled_again() -> Outcome {
    let (mut bench, mut settings, _) = passes_host(&[])?;
    let _other = held_world(&mut bench.host, &mut settings.service)?;
    let written = other_passes();
    let setting = EcsSpatialSettings::DEPTH_PASSES;
    let mut ctx = ServiceContext::main(&mut bench.world);
    let report = passes_served(&mut bench.host, &mut ctx, &mut settings, 1, written)?;
    assert!(report.recipe_built, "{report:?}");
    let main = taken(&bench.host, None)?;
    // The place free: the recipe of the other world, at the next pass.
    let report = lot_served(&mut bench.host, &mut ctx, &mut settings, 2, None);
    assert_eq!(report.world_recipes_built, 1, "{report:?}");
    let other = taken(&bench.host, Some(OTHER))?;
    let count = usize::try_from(written)?;
    assert_eq!(
        propagation_nodes(&main, &bench.scheduler, &bench.commands)?,
        count
    );
    assert_eq!(
        propagation_nodes(&other, &bench.scheduler, &bench.commands)?,
        count
    );
    // The graphs of the main world in force: the other world keeps the former count, so the
    // value still waits.
    in_force(&mut bench.host, main);
    passes_wait_over(
        &mut bench.host,
        &mut ctx,
        &mut settings,
        3..6,
        "nothing reloaded while a world keeps the former count",
        written,
    )?;
    // Those of the other world: said reloaded, once.
    in_force(&mut bench.host, other);
    reloaded_once(&mut bench.host, &mut ctx, &mut settings, 6);
    let (running, effective) = running_and_effective(&settings.service, setting)?;
    assert_eq!(running, effective);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// A common value written in a lot of the main track that came without the host (a fault of the
/// facade): the first lot that lends it compares every world held to its last recipe built, so
/// the recipe of the main world and that of the other world are built, and the value waits until
/// both are in force (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 4). Before, only the main world was
/// compiled again, and the value was said running while the other world kept its former count.
#[test]
fn a_common_value_said_without_the_host_waits_for_every_world() -> Outcome {
    let (mut bench, mut settings, _) = passes_host(&[])?;
    let _other = held_world(&mut bench.host, &mut settings.service)?;
    let written = other_passes();
    let swap = passes_written(&settings.service, written)?;
    settings.quiet_lot(1, Some(swap), NOTHING_RUNNING);
    t3dd_module::test_support::lot_without_host(&bench.host.board(), &mut settings.service);
    let mut ctx = ServiceContext::main(&mut bench.world);
    assert!(lot_served(&mut bench.host, &mut ctx, &mut settings, 2, None).recipe_built);
    let main = taken(&bench.host, None)?;
    let report = lot_served(&mut bench.host, &mut ctx, &mut settings, 3, None);
    assert_eq!(report.world_recipes_built, 1, "{report:?}");
    let other = taken(&bench.host, Some(OTHER))?;
    in_force(&mut bench.host, main);
    passes_wait_over(
        &mut bench.host,
        &mut ctx,
        &mut settings,
        4..7,
        NOTHING_RUNNING,
        written,
    )?;
    in_force(&mut bench.host, other);
    reloaded_once(&mut bench.host, &mut ctx, &mut settings, 7);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// The mode of authority a world runs follows the recipe whose graphs are installed, by its
/// identity: a recipe built for `remote`, installed after a later recipe was built, sets the
/// world in `remote` even though that later recipe is refused; the next recipe is built for
/// `remote` and carries no mode, which would make the world set a mode it already runs
/// (`004-monde-entites-et-composants` 57.4). Before, the mode followed only the last recipe
/// built, and the next recipe carried `remote` again.
#[test]
fn the_mode_of_a_world_follows_the_recipe_installed() -> Outcome {
    let (mut bench, mut settings, _) = passes_host(&[])?;
    let _other = held_world(&mut bench.host, &mut settings.service)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    let remote = mode_written(OTHER, AuthorityCheck::Remote);
    let _report = lot_served(&mut bench.host, &mut ctx, &mut settings, 1, Some(remote));
    let first_id = given_back(&bench.host, taken(&bench.host, Some(OTHER))?);
    // A count written: the main world, then the other world again.
    let mut lot = 2;
    let mut count_built = |host: &mut ModuleHost, count: u32| -> Outcome<GraphRecipe> {
        assert!(passes_served(host, &mut ctx, &mut settings, lot, count)?.recipe_built);
        host.board().give_recipe_back(taken(host, None)?);
        let _report = lot_served(host, &mut ctx, &mut settings, lot + 1, None);
        lot += 2;
        taken(host, Some(OTHER))
    };
    let second = count_built(&mut bench.host, other_passes())?;
    assert_eq!(second.authority(), Some(AuthorityCheck::Remote));
    let second_id = given_back(&bench.host, second);
    bench.host.recipe_in_force(0, first_id);
    bench
        .host
        .recipe_refused(0, second_id, codes::GRAPHS_REFUSED);
    let third = count_built(&mut bench.host, other_passes() + 1)?;
    assert_eq!(
        third.authority(),
        None,
        "the world runs the mode of the first already"
    );
    bench.host.board().give_recipe_back(third);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// The end of a wait of another world, in the lot that applies the `Reloaded` of the main world,
/// is not taken for an end that `Reloaded` made: that `Reloaded` names the main world only. The
/// other world, whose value went back to the running one, is compiled again (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
/// `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 3). Before, one flag took every end of that lot for its own, and the other
/// world kept a graph built for a value no longer wanted.
#[test]
fn an_end_of_another_world_beside_a_reloaded_moves_it() -> Outcome {
    let (mut bench, mut settings, _) = passes_host(&[])?;
    let _other = held_world(&mut bench.host, &mut settings.service)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    let remote = mode_written(OTHER, AuthorityCheck::Remote);
    let _report = lot_served(&mut bench.host, &mut ctx, &mut settings, 1, Some(remote));
    bench
        .host
        .board()
        .give_recipe_back(taken(&bench.host, Some(OTHER))?);
    let remote = mode_written(TrackId::MAIN, AuthorityCheck::Remote);
    assert!(lot_served(&mut bench.host, &mut ctx, &mut settings, 2, Some(remote)).recipe_built);
    let main = taken(&bench.host, None)?;
    in_force(&mut bench.host, main);
    let _report = lot_served(&mut bench.host, &mut ctx, &mut settings, 3, None);
    // The lot applies the `Reloaded` of the main world, and the value of the other world goes
    // back to the running one.
    let off = mode_written(OTHER, AuthorityCheck::Off);
    assert_eq!(settings.lot(4, Some(off)), [1]);
    let report = node_s3(&mut bench.host, &mut ctx, &mut settings.service);
    assert_eq!(report.world_recipes_built, 1, "{report:?}");
    let back = taken(&bench.host, Some(OTHER))?;
    assert_eq!(back.authority(), None, "built for the running mode");
    bench.host.board().give_recipe_back(back);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// A world let go — its track ended — holds back no `Reloaded`: a common value written while it
/// was held is said running once the graphs of the main world are in force, though the graph of
/// that world never came (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 1).
#[test]
fn a_world_let_go_holds_back_no_reloaded() -> Outcome {
    let (mut bench, mut settings, _) = passes_host(&[])?;
    let _other = held_world(&mut bench.host, &mut settings.service)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    assert!(
        passes_served(&mut bench.host, &mut ctx, &mut settings, 1, other_passes())?.recipe_built
    );
    let main = taken(&bench.host, None)?;
    let _report = lot_served(&mut bench.host, &mut ctx, &mut settings, 2, None);
    let other = taken(&bench.host, Some(OTHER))?;
    bench.host.release_world_graph(OTHER);
    assert!(!bench.host.holds_world_graph(OTHER));
    // Its recipe comes back, its fate reaches nothing.
    let other_id = given_back(&bench.host, other);
    bench.host.recipe_dropped(other_id);
    in_force(&mut bench.host, main);
    reloaded_once(&mut bench.host, &mut ctx, &mut settings, 3);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// A host that builds no graph — no recipe of the launch — holds no world either, and says so.
#[test]
fn a_host_without_the_launch_holds_no_world() -> Outcome {
    let mut bench = Bench::prepared(&[], false)?;
    let service = spatial_service()?;
    // A world of its own, so the refusal comes from the missing launch alone: on a host with the
    // launch, the main world is refused with the same code.
    let other = world()?;
    let refused = bench
        .host
        .hold_world_graph(OTHER, launch_target(&other, &service));
    assert_eq!(
        refused.err().map(|error| error.code),
        Some(codes::WORLD_NOT_HELD)
    );
    assert!(!bench.host.holds_world_graph(OTHER));
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// Node S3 builds the recipe of a world held without allocating, the first time and once the
/// facade gave it back: its counts and its target are copied into the room of the recipes made
/// at the launch (`004-monde-entites-et-composants` 57.7).
#[test]
fn building_a_world_recipe_allocates_nothing() -> Outcome {
    let (mut bench, mut settings, _) = passes_host(&[])?;
    let _other = held_world(&mut bench.host, &mut settings.service)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    for (at, mode) in [(1, AuthorityCheck::Remote), (2, AuthorityCheck::Off)] {
        let write = mode_written(OTHER, mode);
        settings.quiet_lot(at, Some(write), NOTHING_RUNNING);
        let mut report = ServeReport::default();
        let counted = allocations_of!(|| {
            report = node_s3(&mut bench.host, &mut ctx, &mut settings.service);
        });
        assert_eq!(report.world_recipes_built, 1, "lot {at}: {report:?}");
        assert_eq!(counted, 0, "lot {at}");
        bench
            .host
            .board()
            .give_recipe_back(taken(&bench.host, Some(OTHER))?);
    }
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// A value of the main world alone is not held back by another world whose graph is compiled
/// again for a value of its own: the mode written to the main world is said running once the
/// graphs of the main world hold it, while the graph of the other world is still to come; that
/// world says its own once its graph is in force. Only a common value, which every `Reloaded`
/// ends, waits for every world (`004-monde-entites-et-composants` 57.5).
#[test]
fn a_value_of_the_main_world_is_not_held_back_by_another_world() -> Outcome {
    let (mut bench, mut settings, _) = passes_host(&[])?;
    let _other = held_world(&mut bench.host, &mut settings.service)?;
    let setting = EcsAuthoritySettings::CHECK;
    let written = AuthorityCheck::Remote;
    let mut ctx = ServiceContext::main(&mut bench.world);
    let write = mode_written(OTHER, written);
    let report = lot_served(&mut bench.host, &mut ctx, &mut settings, 1, Some(write));
    assert_eq!(report.world_recipes_built, 1, "{report:?}");
    let other = taken(&bench.host, Some(OTHER))?;
    let write = mode_written(TrackId::MAIN, written);
    assert!(lot_served(&mut bench.host, &mut ctx, &mut settings, 2, Some(write)).recipe_built);
    let main = taken(&bench.host, None)?;
    in_force(&mut bench.host, main);
    // The graph of the other world still to come: the main world says its own.
    reloaded_once(&mut bench.host, &mut ctx, &mut settings, 3);
    let running = Some(written.to_value());
    assert_eq!(
        running_and_effective(&settings.service, setting)?.0,
        running
    );
    assert_ne!(
        running_and_effective_in(&settings.service, setting, OTHER)?.0,
        running
    );
    in_force(&mut bench.host, other);
    reloaded_once(&mut bench.host, &mut ctx, &mut settings, 6);
    assert_eq!(
        running_and_effective_in(&settings.service, setting, OTHER)?.0,
        running
    );
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// A common value whose count a world held already reads — a world born after the value was
/// written, its graph compiled with it — builds that world no recipe: nothing its graph holds
/// changes; the main world alone is compiled again, and the value is said running once its
/// graphs are in force (`004-monde-entites-et-composants` 57.3).
#[test]
fn a_common_value_rebuilds_no_world_whose_counts_hold() -> Outcome {
    let (mut bench, mut settings, _) = passes_host(&[])?;
    let swap = passes_written(&settings.service, other_passes())?;
    settings.quiet_lot(1, Some(swap), NOTHING_RUNNING);
    // Born after the write: the target of its graphs reads the count that waits.
    let _other = held_world(&mut bench.host, &mut settings.service)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    let report = node_s3(&mut bench.host, &mut ctx, &mut settings.service);
    assert!(report.recipe_built, "{report:?}");
    let main = taken(&bench.host, None)?;
    let report = lot_served(&mut bench.host, &mut ctx, &mut settings, 2, None);
    assert_eq!(report.world_recipes_built, 0, "{report:?}");
    assert!(bench.host.board().take_recipe().is_none());
    in_force(&mut bench.host, main);
    reloaded_once(&mut bench.host, &mut ctx, &mut settings, 3);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// Once the main world reached the mode of authority written for it, the next recipe — due for a
/// count of passes — is built for that mode: its graph of steps binds to the world in that mode
/// (`004-monde-entites-et-composants` 57.6). Before, the target kept the mode of the launch,
/// and the binding was refused (`AuthorityMismatch`).
#[test]
fn a_recipe_after_a_mode_reached_is_built_for_it() -> Outcome {
    let (mut bench, mut settings, _) = passes_host(&[])?;
    let written = AuthorityCheck::Remote;
    let write = mode_written(TrackId::MAIN, written);
    let mut ctx = ServiceContext::main(&mut bench.world);
    assert!(lot_served(&mut bench.host, &mut ctx, &mut settings, 1, Some(write)).recipe_built);
    let moded = taken(&bench.host, None)?;
    assert_eq!(moded.authority(), Some(written));
    in_force(&mut bench.host, moded);
    reloaded_once(&mut bench.host, &mut ctx, &mut settings, 2);
    // A count of passes written then: the recipe due for it carries no mode any more.
    assert!(
        passes_served(&mut bench.host, &mut ctx, &mut settings, 5, other_passes())?.recipe_built
    );
    let after = taken(&bench.host, None)?;
    assert_eq!(after.authority(), None);
    let graphs = compiled(&after, &bench.scheduler, &bench.commands, None)?;
    bench.host.board().give_recipe_back(after);
    // The graph of service holds the board by its node of the modules: it goes at once.
    drop(graphs.service);
    let step = graphs.step.ok_or("the graph of steps")?;
    // The world in the mode reached, as its graphs of that mode set it.
    bench.world.set_authority_check(written)?;
    let bound = step.bind(&mut bench.world);
    assert!(bound.is_ok(), "the graph is built for the mode reached");
    drop(bound);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// The recipes of a world replaced in the place of the board, four times while an older recipe of
/// that world is out — compiled, its graphs not in force yet —, never make the world forget that
/// recipe: its graphs coming in force set the mode it was built for (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
/// `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 4). Before, the replaced recipes filled the four places of the memory of
/// the modes, the recipe out was forgotten, and the world kept its former mode.
#[test]
fn replaced_recipes_never_hide_the_recipe_out() -> Outcome {
    let (mut bench, mut settings, _) = passes_host(&[])?;
    let _other = held_world(&mut bench.host, &mut settings.service)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    let write = mode_written(OTHER, AuthorityCheck::Remote);
    let _report = lot_served(&mut bench.host, &mut ctx, &mut settings, 1, Some(write));
    // Compiled, its graphs to be carried.
    let out_id = given_back(&bench.host, taken(&bench.host, Some(OTHER))?);
    let modes = [
        AuthorityCheck::Off,
        AuthorityCheck::Remote,
        AuthorityCheck::Off,
        AuthorityCheck::Remote,
    ];
    for (lot, mode) in (2..).zip(modes) {
        let write = mode_written(OTHER, mode);
        let report = lot_served(&mut bench.host, &mut ctx, &mut settings, lot, Some(write));
        assert_eq!(report.world_recipes_built, 1, "lot {lot}: {report:?}");
    }
    // The graphs of the recipe out come in force: the world runs `remote`.
    bench.host.recipe_in_force(0, out_id);
    let write = mode_written(OTHER, AuthorityCheck::Off);
    let report = lot_served(&mut bench.host, &mut ctx, &mut settings, 6, Some(write));
    assert_eq!(report.world_recipes_built, 1, "{report:?}");
    let next = taken(&bench.host, Some(OTHER))?;
    assert_eq!(
        next.authority(),
        Some(AuthorityCheck::Off),
        "the world runs `remote`: the mode `off` is carried"
    );
    bench.host.board().give_recipe_back(next);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// The main world is never held as a world other than the main one: neither on its track nor by
/// its target (`004-monde-entites-et-composants` 57.8b).
#[test]
fn the_main_world_is_never_held_as_another() -> Outcome {
    let (mut bench, mut settings, _) = passes_host(&[])?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    // Node S3 lent once: the host knows the track of the main world.
    let _report = node_s3(&mut bench.host, &mut ctx, &mut settings.service);
    let other = held_world(&mut bench.host, &mut settings.service)?;
    let refused = bench
        .host
        .hold_world_graph(TrackId::MAIN, launch_target(&other, &settings.service));
    assert_eq!(
        refused.err().map(|error| error.code),
        Some(codes::WORLD_NOT_HELD)
    );
    let refused = bench
        .host
        .hold_world_graph(OTHER, launch_target(&bench.world, &settings.service));
    assert_eq!(
        refused.err().map(|error| error.code),
        Some(codes::WORLD_NOT_HELD)
    );
    assert!(
        bench.host.holds_world_graph(OTHER),
        "the world held before stays"
    );
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}
