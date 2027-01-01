//! The new keys of the types of a world in a running host
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
//! A40.4): a reload asked of a track that plays waits for its point of service, which gives the keys
//! in one lot of its own once the facade built the graphs of the track again; a reload refused — by
//! the facade, by a graph missing, by the world, by a running pair — leaves the world and its graphs
//! as they were, and is said; nothing is allocated while nothing is reloaded.
//!
//! The time is simulated: each step falls at the instant the test gives.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler, the conductor and the counts of the lots, not the probes of its test tracks"
)]
mod l2_common;

/// The host and the commands of the tests of the graph of a step, shared whole.
#[expect(
    dead_code,
    reason = "the host and the commands of the tests, shared whole: this program makes its settings service by them"
)]
#[path = "l3_cases/commands.rs"]
mod commands;
/// The worlds, systems and tracks of the tests of the graph of a step, shared whole.
#[expect(
    dead_code,
    reason = "the worlds, systems and tracks of the tests of the graph of a step, shared whole: this program takes their types and adds its own tracks"
)]
#[path = "l3_cases/trial.rs"]
mod trial;

use core::time::Duration;
use std::sync::Arc;

use t3dd_base::test_support::{TEST_WAIT_LIMIT, allocations_of, until_within};
use t3dd_base::{ErrorCode, HostKind, HostProfile, ModuleName, NanoDuration, Nanos, Rate, TrackId};
use t3dd_command::test_support::{KeptAnswers, listen, queued, result_of, test_command_settings};
use t3dd_command::{
    BoundaryBudget, CORE_SET, CallRequest, CallSource, Envelope, EventSorter, HostFacts,
    InvocationId, PlayLimits, Registry, RegistryBuilder, SourceId, TopicId,
};
use t3dd_ecs::commands::{SET, TYPES_RELOADED, TypesReloadResult, WorldTypesReloadCommand};
use t3dd_ecs::settings::{EcsRelationSettings, RELATION_KEYS, RELATION_SETS, relation_keys};
use t3dd_ecs::test_support::{reflected, type_key};
use t3dd_ecs::{
    AppliedFrom, Component, ComponentSet, EcsError, EntityHandle, FrozenTypes, KeyMap,
    OnTargetDestroyed, Query, ReflectedValues, RekeyRefusal, RekeyReport, StorageShare,
    StructureObserver, StructureRecord, TypeRegistry, World, component_set, system,
};
use t3dd_frame::clock::{SimStep, StepMode};
use t3dd_frame::conductor::{
    FrameSettings, LotKind, ServiceBundle, ServiceDemand, ServiceSource, TrackGraphs,
};
use t3dd_frame::service::{CompiledTrackGraphs, CompiledTypes, ServiceTemplate, ServiceVariant};
use t3dd_frame::step::{
    BoundarySettingsReader, CompiledStep, STEP_RESOURCES, StepSettings, StepSystem, StepTarget,
    StepTemplate, StepVariant,
};
use t3dd_reflect::Reflect;
use t3dd_settings::commands::{FileSettings, SETTING_MODULE};
use t3dd_settings::test_support::project_swap;
use t3dd_settings::{DeclIndex, SettingType, SettingsBatch, SettingsBuilder, VersionOut};
use t3dd_tasks::GraphCompiler;

use crate::commands::test_settings_service;
use crate::l2_common::facts::test_rules;
use crate::l2_common::settings::TrialTrack;
use crate::l2_common::{Rig, STEP_120, cycle_with, service_lots, spec, within, world_of};
use crate::trial::{Mark, TRIAL, bound_step, install_born, main_settings};

/// A type the worlds of the tests hold beside the marks, which no system reads.
#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "held.spare")]
struct Spare {
    /// The value.
    value: u64,
}

/// A type the reload adds.
#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "added.bonus")]
struct Bonus {
    /// The value.
    value: u64,
}

/// A link the reload adds: it declares that a source keeps its link dangling.
#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "added.ties")]
#[component(relation(
    targets = "one",
    on_target_destroyed = "keep_dangling",
    setting_key = "ties"
))]
struct Ties;

/// The types of the worlds of the tests beside those of the trial.
static HELD: ComponentSet = component_set!(held: Spare);

/// The types the reload adds.
static ADDED: ComponentSet = component_set!(added: Bonus, Ties);

/// Counts the steps in every mark: it binds the key of the marks.
#[system(module = "trial", always)]
fn count(mut marks: Query<'_, &mut Mark>) -> Result<(), EcsError> {
    marks.for_each(|mut mark| mark.value += 1)
}

/// No budget for a boundary, and its bounds at their defaults.
const READER: BoundarySettingsReader = BoundarySettingsReader {
    budget_set: TrialTrack::DECL,
    limits_set: TrialTrack::DECL,
    read: |_, rate| {
        (
            BoundaryBudget {
                budget_permille: 0,
                ..BoundaryBudget::with_defaults(SimStep::of_rate(rate).duration_ns)
            },
            PlayLimits::from_values(t3dd_command::PlayValues::default(), rate),
        )
    },
};

/// An observer that panics each time it is given new keys.
struct PanicsOnKeys;

impl StructureObserver for PanicsOnKeys {
    fn applied(&mut self, _: &mut World, _: &[StructureRecord], _: &AppliedFrom) {}

    fn rekeyed(&mut self, _: &KeyMap) {
        panic!("an observer of the test panics at its new keys");
    }
}

/// The steps within which a reload asked is over.
const A_FEW_STEPS: u64 = 12;

/// The steps played to see that something goes on, or does not happen.
const WATCHED: u64 = 4;

/// The types frozen from `sets` and the resources of the step, in this order.
fn types_of(sets: &[&'static ComponentSet]) -> TypeRegistry {
    let mut types = TypeRegistry::new();
    for set in sets {
        types.declare(set);
    }
    types.declare_resources(&STEP_RESOURCES);
    types
}

/// The template of every graph of steps of the tests.
fn steps(registry: &Arc<Registry>) -> StepTemplate {
    StepTemplate::new(StepVariant::default()).with_commands(Arc::clone(registry), READER)
}

/// What the facade of the tests answers to a world that waits for new types.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Answer {
    /// Every graph of the track, compiled for them.
    Built,
    /// It builds none (`ServiceSource::types_wait`).
    BuildsNone,
    /// It could not compile them (`ServiceBundle::types_refused`).
    CouldNot,
    /// The graph of steps is missing.
    NoSteps,
    /// The graph of service is missing.
    NoService,
    /// The other graph of the track is missing.
    NoOther,
}

/// The facade of the tests: it compiles the graphs of a track for the types of the reload as soon
/// as its world waits for them, and brings them to its next lot of service.
struct Rebuilder {
    compiler: GraphCompiler,
    registry: Arc<Registry>,
    index: Arc<DeclIndex>,
    types: Arc<FrozenTypes>,
    /// The identity of the world of each track, and its other graphs.
    worlds: Vec<(TrackId, t3dd_ecs::WorldId, t3dd_ecs::AuthorityCheck, usize)>,
    main: TrackId,
    answer: Answer,
    /// Raised, the graphs wait in the facade.
    holds: bool,
    /// The tracks told to wait, each once per reload.
    told: Vec<TrackId>,
    waiting: Vec<TrackId>,
    /// The lots of service taken for each track.
    taken: Vec<TrackId>,
    /// The lots of service whose bundle is not back: that of a track that exchanges its types comes
    /// back once its graphs are installed.
    lent: usize,
    /// The refusals the bundles came back with.
    refused: Vec<ErrorCode>,
    /// The graphs of steps said installed.
    installed: Vec<TrackId>,
}

impl Rebuilder {
    /// The graph of steps of the world of `target`, compiled.
    fn step(&self, target: &StepTarget<'_>) -> CompiledStep {
        steps(&self.registry)
            .assemble(target, &[StepSystem::core(&COUNT)])
            .and_then(|graph| graph.compile_with(&self.compiler, None))
            .unwrap_or_else(|error| panic!("the graph of steps compiles: {error}"))
    }

    /// The graphs of `track`, compiled for the types of the reload, as `answer` says.
    fn graphs(&self, track: TrackId) -> CompiledTrackGraphs {
        let Some(&(_, world, authority, others)) = self.worlds.iter().find(|of| of.0 == track)
        else {
            panic!("no world of {track}");
        };
        let target = StepTarget {
            world,
            types: &self.types,
            authority,
            settings: Some(StepSettings {
                index: &self.index,
                count: &|_| None,
            }),
        };
        let service = if track == self.main {
            ServiceTemplate::main(Arc::clone(&self.registry))
        } else {
            ServiceTemplate::track()
        };
        let service = service
            .for_world(&target)
            .compile_with(&self.compiler)
            .unwrap_or_else(|error| panic!("the graph of service compiles: {error}"));
        let others = if self.answer == Answer::NoOther {
            0
        } else {
            others
        };
        let types = CompiledTypes::new(
            Arc::clone(&self.types),
            Arc::clone(&self.index),
            &self.compiler,
        )
        .unwrap_or_else(|error| panic!("the graph of the lot of rekey compiles: {error}"))
        .with_more((0..others).map(|_| self.step(&target)).collect());
        CompiledTrackGraphs {
            step: (self.answer != Answer::NoSteps).then(|| self.step(&target)),
            service: (self.answer != Answer::NoService).then_some(service),
            authority: None,
            types: Some(types),
        }
    }
}

impl ServiceSource for Rebuilder {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        if !self.holds && self.waiting.contains(&track) {
            ServiceDemand::GRAPHS
        } else {
            ServiceDemand::NONE
        }
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        self.taken.push(track);
        self.lent += 1;
        let mut bundle = ServiceBundle::new(track, demand);
        if !self.holds
            && let Some(at) = self.waiting.iter().position(|of| *of == track)
        {
            self.waiting.swap_remove(at);
            if self.answer == Answer::CouldNot {
                bundle.types_refused = Some(t3dd_frame::track::codes::UNKNOWN_TRACK);
            } else {
                bundle.graphs = Some(Box::new(self.graphs(track)));
            }
        }
        bundle
    }

    fn give_back(&mut self, bundle: ServiceBundle) {
        assert!(bundle.graphs.is_none(), "every graph was taken or let go");
        self.lent -= 1;
        self.refused.extend(bundle.types_refused);
    }

    fn types_wait(&mut self, track: TrackId) -> bool {
        self.told.push(track);
        if self.answer == Answer::BuildsNone {
            return false;
        }
        self.waiting.push(track);
        true
    }

    fn step_graph_installed(&mut self, track: TrackId) {
        self.installed.push(track);
    }
}

/// A conductor whose main track carries the settings service, and a second track, both playing on
/// simulated time, whose host publishes other types than those of their worlds.
struct Bench {
    rig: Rig,
    facade: Rebuilder,
    main: TrackId,
    other: TrackId,
    now: Nanos,
    source: CallSource,
    answers: KeptAnswers,
    topics: Vec<TopicId>,
    sorter: EventSorter,
    heard: u64,
}

impl Bench {
    /// The bench on `workers` workers, whose host publishes the types of `reloaded`; the second
    /// track with `others` other graphs, standing for those of a pair.
    fn new(workers: u32, reloaded: &[&'static ComponentSet], others: usize) -> Self {
        Self::with(workers, reloaded, others, false)
    }

    /// The same; `fresh`, the second track waits in pause at its first step, its service able to
    /// check a pair, and a third track like it is added last.
    fn with(workers: u32, reloaded: &[&'static ComponentSet], others: usize, fresh: bool) -> Self {
        let mut rig = Rig::new(workers, &FrameSettings::default());
        let types = types_of(reloaded)
            .freeze()
            .unwrap_or_else(|error| panic!("the types of the reload freeze: {error}"));
        let registry = Arc::new(registry_publishing(&rig, types.clone()));
        assert!(rig.wake_for_calls_of(&registry));
        let (settings, index) = settings_with_rule(reloaded);
        let mut service = Box::new(test_settings_service(settings));
        let mut worlds = Vec::new();
        let mut add = |name: &str, template: ServiceTemplate, others: usize, paused: bool| {
            let mut world = world_of(&types_of(&[&TRIAL, &HELD]), &test_rules());
            let (id, authority) = (world.id(), world.authority_check());
            let system = [StepSystem::core(&COUNT)];
            let step = bound_step(&rig, &mut world, steps(&registry), &system);
            let more = (0..others)
                .map(|_| bound_step(&rig, &mut world, steps(&registry), &system))
                .collect();
            let service_graph = template
                .for_world(&StepTarget::of(&world))
                .bound(&rig.scheduler, &mut world)
                .unwrap_or_else(|error| panic!("the graph of service: {error}"));
            let graphs = TrackGraphs {
                step,
                service: service_graph,
                more,
            };
            let spec = spec(name, Rate::whole(120), StepMode::Fixed, paused);
            let track = rig
                .conductor
                .add_track(&rig.scheduler, spec, world, graphs)
                .unwrap_or_else(|error| panic!("the track was not added: {error}"));
            if let Err(error) = rig.conductor.open_boundary(track) {
                panic!("the boundary opens: {error}");
            }
            install_born(&mut rig, &mut service, track, name);
            worlds.push((track, id, authority, others));
            track
        };
        let template = ServiceTemplate::main(Arc::clone(&registry));
        let main = add("main", template, 0, false);
        let other = if fresh {
            let checked = || ServiceTemplate::track().with_variant(ServiceVariant::CheckedGroup);
            let other = add("other", checked(), others, true);
            add("third", checked(), others, true);
            other
        } else {
            add("other", ServiceTemplate::track(), others, false)
        };
        rig.conductor
            .set_settings_service(main_settings(&registry, service));
        let (topics, sorter) = listen(&registry, &[TYPES_RELOADED.name], SourceId::live(7))
            .unwrap_or_else(|said| panic!("{said}"));
        let now = rig.conductor.time();
        let mut bench = Self {
            facade: Rebuilder {
                compiler: rig.scheduler.graph_compiler(),
                registry,
                index,
                types: Arc::new(types),
                worlds,
                main,
                answer: Answer::Built,
                holds: false,
                told: Vec::new(),
                waiting: Vec::new(),
                taken: Vec::new(),
                lent: 0,
                refused: Vec::new(),
                installed: Vec::new(),
            },
            rig,
            main,
            other,
            now,
            source: CallSource::interface(9),
            answers: KeptAnswers::default(),
            topics,
            sorter,
            heard: 0,
        };
        bench.play(WATCHED);
        bench
    }

    /// The bench of the reload that adds `ADDED` before the types of the worlds.
    fn adding(workers: u32) -> Self {
        Self::new(workers, &[&ADDED, &HELD, &TRIAL], 0)
    }

    /// Plays `steps` steps, every lot taken back before the next, the exchange of the types of a
    /// track ended.
    fn play(&mut self, steps: u64) {
        self.advance(steps, |bench| bench.facade.lent == 0);
    }

    /// Plays `steps` steps, every lot taken back and `settled` before the next: an exchange that
    /// waits is left to a later step when `settled` says so.
    fn advance(&mut self, steps: u64, settled: impl Fn(&Self) -> bool) {
        for _ in 0..steps {
            self.now = self.now.saturating_add(NanoDuration(STEP_120));
            let came = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
                cycle_with(
                    &mut self.rig.conductor,
                    &self.rig.scheduler,
                    &mut self.facade,
                    self.now,
                );
                self.rig.conductor.in_flight() == 0 && settled(self)
            });
            assert!(came, "the lots never came back");
        }
    }

    /// Asks a reload of `track`, a share of its storage held as by a read under way, and plays until
    /// its exchange waits for that share, given back here.
    fn waiting_exchange(&mut self, track: TrackId) -> (InvocationId, StorageShare) {
        let share = match self.world(track).storage_binding() {
            Ok(mut binding) => binding.share(),
            Err(error) => panic!("the storage is shared: {error}"),
        };
        let call = self.ask(track);
        for _ in 0..A_FEW_STEPS {
            self.advance(1, |_| true);
            // No lot is out, and the track is: its exchange waits.
            if self.rig.conductor.in_flight_of(track) {
                return (call, share);
            }
        }
        panic!("the exchange of {track} never starts");
    }

    /// The lots of rekey of `track` launched or refused: its lots of service past those the facade
    /// served.
    fn rekeys_tried(&self, track: TrackId) -> usize {
        let kind = LotKind::Service.rank();
        let lots = self.rig.conductor.track_lots(track);
        let tried = lots.map_or(0, |(left, refused)| left[kind] + refused[kind]);
        let served = self.facade.taken.iter().filter(|of| **of == track).count();
        usize::try_from(tried).map_or(0, |tried| tried.saturating_sub(served))
    }

    /// Plays `steps` steps as `play`, but an exchange of `track` whose lot was tried past the
    /// `before` first is left to the next step: it is tried again at that instant, never at this one.
    fn play_tries(&mut self, track: TrackId, before: usize, steps: u64) {
        self.advance(steps, |bench| {
            bench.facade.lent == 0 || bench.rekeys_tried(track) > before
        });
    }

    /// The world of `track`, at home.
    fn world(&mut self, track: TrackId) -> &mut World {
        &mut self.rig.home_lot(track).world
    }

    /// Creates an entity with a mark at zero and a spare value in the world of `track`.
    fn mark(&mut self, track: TrackId) -> EntityHandle {
        let values: [(_, &dyn Reflect); 2] = [
            (Mark::DECL, &Mark { value: 0 }),
            (Spare::DECL, &Spare { value: 3 }),
        ];
        match self.world(track).create_now(&mut ReflectedValues(&values)) {
            Ok(entity) => entity,
            Err(error) => panic!("a mark: {error}"),
        }
    }

    /// The steps the mark of `entity` counted in the world of `track`.
    fn counted(&mut self, track: TrackId, entity: EntityHandle) -> u64 {
        match reflected::<Mark>(self.world(track), entity) {
            Ok(mark) => mark.value,
            Err(error) => panic!("the mark is read: {error}"),
        }
    }

    /// The steps `track` played.
    fn steps(&self, track: TrackId) -> u64 {
        match self.rig.conductor.track_steps(track) {
            Some(steps) => steps,
            None => panic!("no track {track}"),
        }
    }

    /// Calls `world.types.reload` on `track`.
    fn ask(&mut self, track: TrackId) -> InvocationId {
        let request = CallRequest {
            track: Some(track),
            ..CallRequest::json(WorldTypesReloadCommand::NAME, "{}")
        };
        queued(self.facade.registry.call(&mut self.source, request))
    }

    /// The answer to `invocation`, within a few steps.
    fn answered(&mut self, invocation: InvocationId) -> Box<Envelope> {
        for _ in 0..A_FEW_STEPS {
            self.play(1);
            if let Some(answer) = self.answers.take(&self.facade.registry, invocation) {
                return answer;
            }
        }
        panic!("the call is never answered");
    }

    /// Asks a reload of `track`, which answers that it waits for the service.
    fn scheduled(&mut self, track: TrackId) -> InvocationId {
        let call = self.ask(track);
        let result = reload_of(&self.answered(call));
        assert!(result.scheduled && !result.rekeyed, "{result:?}");
        call
    }

    /// The outcome of the last reload of `track`, once over within a few steps.
    fn outcome(&mut self, track: TrackId, call: InvocationId) -> Result<RekeyReport, EcsError> {
        for _ in 0..A_FEW_STEPS {
            self.play(1);
            let status = match self.world(track).status() {
                Ok(status) => status,
                Err(error) => panic!("the status of the world: {error}"),
            };
            if !status.types_waiting
                && let Some(outcome) = status.last_types_reload
                && outcome.invocation == call.number()
            {
                return outcome.result;
            }
        }
        panic!("the reload is never over");
    }

    /// The reloads said done or refused since the last look.
    fn said(&mut self) -> usize {
        let registry = &self.facade.registry;
        registry.sort_events(&mut self.sorter);
        let read = registry.read_events(&self.topics, self.heard, usize::MAX);
        self.heard = read.last;
        read.events.len()
    }
}

/// The registry of the commands of the tests, which publishes `types` as a host does.
fn registry_publishing(rig: &Rig, types: FrozenTypes) -> Registry {
    let mut builder = RegistryBuilder::new(&[], &test_command_settings(), HostFacts::for_tests());
    builder.with_clock(rig.scheduler.clock());
    for set in [&CORE_SET, &SET] {
        if let Err(error) = builder.add_set(set) {
            panic!("the commands of the tests: {error}");
        }
    }
    if let Err(error) = builder.publish(Box::new(types)) {
        panic!("the types are published: {error}");
    }
    match builder.freeze() {
        Ok(registry) => registry,
        Err(error) => panic!("the registry of commands freezes: {error}"),
    }
}

/// The registry of the settings of the tests, whose project file says that the link the reload
/// adds destroys its source, and its index.
fn settings_with_rule(
    reloaded: &[&'static ComponentSet],
) -> (t3dd_settings::SettingsRegistry, Arc<DeclIndex>) {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    let keys = relation_keys(reloaded).unwrap_or_else(|refused| panic!("{refused}"));
    builder.declare_keys(RELATION_KEYS, &keys);
    let sets = [
        (ModuleName("trial"), TrialTrack::DECL),
        (SETTING_MODULE, FileSettings::DECL),
    ];
    let relations = RELATION_SETS
        .iter()
        .map(|set| (t3dd_ecs::MODULE_NAME, *set));
    for (module, set) in sets.into_iter().chain(relations) {
        if let Err(error) = builder.add_set(module, set) {
            panic!("the settings of the tests: {error}");
        }
    }
    let mut registry = match builder.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the registry of settings freezes: {error}"),
    };
    if !keys.is_empty() {
        let (head, tail) =
            t3dd_settings::key_template_parts(EcsRelationSettings::ON_TARGET_DESTROYED_NAME);
        let name = format!("{head}ties{tail}");
        let rule = OnTargetDestroyed::DestroySource.to_value();
        let mut batch = SettingsBatch::new();
        batch.push(1, project_swap(registry.decl_index(), &[(&name, rule)], 1));
        let version = registry.apply_batch(&mut batch, &mut VersionOut::new());
        assert!(version.is_some(), "the rule of the project is taken");
    }
    let index = Arc::new(registry.decl_index().clone());
    (registry, index)
}

/// The result of a reload answered.
fn reload_of(answer: &Envelope) -> TypesReloadResult {
    result_of(WorldTypesReloadCommand::NAME, answer).unwrap_or_else(|said| panic!("{said}"))
}

/// A reload asked of the two tracks of a host that plays: each answers that it waits, then each
/// world has the new keys, its entities and their values kept; the system that binds the marks plays
/// every step at their new key; the reload is said once per world, and asked again it has nothing to
/// do. The same at one worker and at several. Faults caught: the reload refused while the graphs
/// are bound; the graphs before kept, whose system would be bound to the key of another type.
#[test]
fn types_reload_in_a_running_host_rekeys_at_the_service() {
    within(|| {
        let played = |workers: u32| {
            let mut bench = Bench::adding(workers);
            let tracks = [bench.main, bench.other];
            let mut reports = Vec::new();
            let marks = tracks.map(|track| {
                let (mark, from) = (bench.mark(track), bench.steps(track));
                (track, mark, from)
            });
            let key = type_key::<Mark>(bench.world(tracks[0])).ok();
            let calls = tracks.map(|track| bench.ask(track));
            for call in calls {
                let result = reload_of(&bench.answered(call));
                assert!(result.scheduled && !result.rekeyed, "{result:?}");
            }
            for (track, call) in tracks.into_iter().zip(calls) {
                match bench.outcome(track, call) {
                    Ok(report) => reports.push(report),
                    Err(error) => panic!("the reload of {track}: {error}"),
                }
            }
            bench.play(A_FEW_STEPS);
            let stamp = bench.facade.types.stamp();
            for (track, mark, from) in marks {
                let world = bench.world(track);
                assert_eq!(world.types().stamp(), stamp, "the keys of the reload");
                assert!(type_key::<Bonus>(world).is_ok(), "the type added");
                assert_ne!(type_key::<Mark>(world).ok(), key, "the marks renumbered");
                assert_eq!(
                    reflected::<Spare>(world, mark).map(|spare| spare.value),
                    Ok(3)
                );
                let played = bench.steps(track) - from;
                assert_eq!(bench.counted(track, mark), played, "every step of {track}");
            }
            assert_eq!(bench.said(), 2, "each outcome said once");
            assert_eq!(bench.facade.told.len(), 2, "each reload told once");
            assert_eq!(bench.facade.installed.len(), 2);
            assert_eq!(bench.rig.conductor.status().events.rekeys, 2);
            let again = bench.ask(tracks[1]);
            let again = reload_of(&bench.answered(again));
            assert!(!again.scheduled && !again.rekeyed, "{again:?}");
            (reports, tracks.map(|track| bench.steps(track)))
        };
        let (alone, steps) = played(1);
        let (shared, shared_steps) = played(4);
        assert_eq!(alone, shared, "the same report at one worker and at four");
        assert_eq!(steps[0], steps[1], "no track lost a step");
        assert_eq!(shared_steps[0], shared_steps[1], "no track lost a step");
    });
}

/// A reload the facade cannot serve, whose graphs are not all there, or that the world refuses — it
/// forgets a type an entity holds —, changes nothing: the keys, the graphs, the steps go on; its
/// outcome says the refusal, once, and the next reload is judged anew. Faults caught: the slots of
/// the track emptied before the refusal; a refusal without an outcome, `world.status` saying for ever
/// that the types wait.
#[test]
fn a_refused_reload_keeps_the_graphs_and_the_world_and_is_said() {
    within(|| {
        let refused_by_the_world = [&ADDED, &TRIAL];
        let refused_by_the_host: [&'static ComponentSet; 3] = [&ADDED, &HELD, &TRIAL];
        let cases: [(Answer, &[&'static ComponentSet]); 6] = [
            (Answer::BuildsNone, &refused_by_the_host),
            (Answer::CouldNot, &refused_by_the_host),
            (Answer::NoSteps, &refused_by_the_host),
            (Answer::NoService, &refused_by_the_host),
            (Answer::NoOther, &refused_by_the_host),
            (Answer::Built, &refused_by_the_world),
        ];
        for (answer, reloaded) in cases {
            let mut bench = Bench::new(2, reloaded, 1);
            bench.facade.answer = answer;
            let track = bench.other;
            let (mark, from) = (bench.mark(track), bench.steps(track));
            let stamp = bench.world(track).types().stamp();
            let call = bench.scheduled(track);
            let reason = match bench.outcome(track, call) {
                Err(EcsError::RekeyRefused { reason, .. }) => reason,
                other => panic!("{answer:?}: refused by its world: {other:?}"),
            };
            let expected = if answer == Answer::Built {
                RekeyRefusal::TypeGone
            } else {
                RekeyRefusal::GraphsNotBuilt
            };
            assert_eq!(reason, expected, "{answer:?}");
            bench.play(WATCHED);
            assert_eq!(bench.world(track).types().stamp(), stamp, "{answer:?}");
            let played = bench.steps(track) - from;
            assert!(played > WATCHED, "{answer:?}: the track plays on");
            assert_eq!(bench.counted(track, mark), played, "{answer:?}");
            assert_eq!(bench.said(), 1, "{answer:?}: said once");
            // What the facade said itself does not come back to it.
            let told = usize::from(!matches!(answer, Answer::BuildsNone | Answer::CouldNot));
            assert_eq!(bench.facade.refused.len(), told, "{answer:?}");
            assert_eq!(bench.rig.conductor.status().events.rekeys, 0, "{answer:?}");
            assert!(bench.facade.installed.is_empty(), "{answer:?}");
            // The refusal is over: a reload the host can serve goes through.
            if answer != Answer::Built {
                bench.facade.answer = Answer::Built;
                let call = bench.scheduled(track);
                let done = bench.outcome(track, call);
                assert!(done.is_ok(), "{answer:?}: {done:?}");
                bench.play(WATCHED);
                let played = bench.steps(track) - from;
                assert_eq!(bench.counted(track, mark), played, "{answer:?}");
            }
        }
    });
}

/// The track that changes its keys leaves its steps for one lot, and no other track waits for it:
/// the other track plays each step at its instant; the track catches its own up. Faults caught: the
/// exchange in the lot of the main track, which would hold every track; the exchange tried in many
/// lots.
#[test]
fn the_rekey_pause_is_one_lot_of_rekey() {
    within(|| {
        let mut bench = Bench::adding(2);
        let (main, track) = (bench.main, bench.other);
        bench.facade.taken.clear();
        let lots = service_lots(&bench.rig, track);
        let (from, main_from) = (bench.steps(track), bench.steps(main));
        bench.ask(track);
        let service = |bench: &Bench| {
            let served = bench.facade.taken.iter().filter(|of| **of == track).count();
            let launched = usize::try_from(service_lots(&bench.rig, track) - lots);
            (launched.unwrap_or(usize::MAX), served)
        };
        for played in 1..=A_FEW_STEPS {
            // Its lot of rekey once out, the next step plays, done or not: one more is counted.
            bench.advance(1, |bench| {
                let (launched, served) = service(bench);
                bench.facade.lent == 0 || launched > served
            });
            let (launched, served) = service(&bench);
            assert!(launched <= served + 1, "one lot of rekey at most");
            assert_eq!(
                bench.steps(main),
                main_from + played,
                "the main track plays"
            );
        }
        let events = bench.rig.conductor.status().events;
        assert_eq!(events.rekeys, 1, "the keys are given");
        assert_eq!(bench.steps(track), from + A_FEW_STEPS, "no step lost");
        let (launched, served) = service(&bench);
        assert_eq!(launched, served + 1, "one lot past those of service");
        assert!(
            events.rekey_pause_ns_max < A_FEW_STEPS * STEP_120,
            "{}",
            events.rekey_pause_ns_max
        );
    });
}

/// An exchange that waits — a read under way holds a share of the storage — keeps its track out,
/// without a step, and no other: it is done once the share is given back, and the track catches its
/// steps up. Faults caught: the exchange given up, or a world left half rekeyed; a wait that holds
/// the conductor.
#[test]
fn an_exchange_that_waits_holds_its_track_alone_and_ends() {
    within(|| {
        let mut bench = Bench::adding(2);
        let (main, track) = (bench.main, bench.other);
        let mark = bench.mark(track);
        let from = bench.steps(track);
        let stamp = bench.world(track).types().stamp();
        let before = bench.rekeys_tried(track);
        let (call, share) = bench.waiting_exchange(track);
        bench.play_tries(track, before, 1);
        let tried = bench.rekeys_tried(track);
        let (waits_at, main_from) = (bench.steps(track), bench.steps(main));
        bench.advance(WATCHED, |_| true);
        // Counted, not waited for: an exchange given up is red at once.
        assert!(bench.rekeys_tried(track) > tried, "tried again");
        assert_eq!(
            bench.steps(main),
            main_from + WATCHED,
            "the main track plays"
        );
        assert_eq!(bench.steps(track), waits_at, "no step at the old keys");
        assert_eq!(
            bench.world(track).types().stamp(),
            stamp,
            "nothing given yet"
        );
        assert_eq!(bench.rig.conductor.status().events.rekeys, 0);
        drop(share);
        let done = bench.outcome(track, call);
        assert!(done.is_ok(), "{done:?}");
        bench.play(WATCHED);
        let played = bench.steps(track) - from;
        assert!(played > WATCHED, "the track plays on");
        assert_eq!(
            bench.counted(track, mark),
            played,
            "every step at the new key"
        );
        assert_eq!(bench.rig.conductor.status().events.rekeys, 1);
    });
}

/// The loop that stops while the main track exchanges its types gives back what the facade lent
/// it: the modules, which then stop in order. Fault caught: the modules dropped with the world,
/// never stopped.
#[test]
fn a_stop_during_an_exchange_gives_the_modules_back() {
    within(|| {
        let mut bench = Bench::adding(2);
        let main = bench.main;
        let (_, share) = bench.waiting_exchange(main);
        assert_eq!(bench.facade.lent, 1, "the exchange keeps the bundle");
        bench.rig.conductor.stop_handle().request();
        let stopped = bench
            .rig
            .conductor
            .run(&bench.rig.scheduler, &mut bench.facade);
        assert!(stopped.is_ok(), "{:?}", stopped.err());
        assert_eq!(bench.facade.lent, 0, "the bundle is back");
        drop(share);
    });
}

/// An observer of the world that panics at its new keys fails the lot of rekey, counted, once the
/// world has them: the exchange goes on at the next lot, its outcome said and the rules of its
/// links read. Fault caught: a world that waits for ever for the types it has.
#[test]
fn a_panic_of_an_observer_at_its_new_keys_ends_the_reload_all_the_same() {
    within(|| {
        let mut bench = Bench::adding(2);
        let track = bench.other;
        bench
            .world(track)
            .add_structure_observer(Box::new(PanicsOnKeys));
        let failed = bench.rig.conductor.status().stage_failed;
        let before = bench.rekeys_tried(track);
        let call = bench.ask(track);
        // Its first lot fails in one step, the next goes in another.
        bench.play_tries(track, before, A_FEW_STEPS);
        assert_eq!(bench.facade.lent, 0, "the exchange ends");
        let done = bench.outcome(track, call);
        assert!(done.is_ok(), "{done:?}");
        assert_eq!(bench.said(), 1, "said once");
        let now_failed = bench.rig.conductor.status().stage_failed;
        assert_eq!(
            now_failed.iter().sum::<u64>(),
            failed.iter().sum::<u64>() + 1,
            "the lot failed is counted"
        );
        let world = bench.world(track);
        assert!(type_key::<Ties>(world).is_ok(), "the types added");
        bench.play(WATCHED);
    });
}

/// A pair that plays refuses a reload of either world at the call, and at its point of service when
/// the pair went on since the call: the types of its two worlds are numbered alike. Nothing waits
/// after, and the pair plays on. Fault caught: the pair not read at the point of service.
#[cfg(feature = "paired-tracks")]
#[test]
fn types_reload_is_refused_in_a_running_pair() {
    use t3dd_frame::pairing::{PairParts, PairSpec, TrackPair};
    within(|| {
        let mut bench = Bench::with(2, &[&ADDED, &HELD, &TRIAL], 0, true);
        let track = bench.other;
        let Some(&(mirror, ..)) = bench.facade.worlds.last() else {
            panic!("the mirror");
        };
        let spec = PairSpec {
            max_ticks: 4,
            queue_capacity: 16,
        };
        let parts = PairParts::new(&bench.facade.registry, spec);
        let pair = TrackPair {
            authority: track,
            mirror,
        };
        if let Err(error) = bench.rig.conductor.pair_tracks(pair, parts) {
            panic!("the pair forms: {error}");
        }
        let plays = |bench: &mut Bench, on: bool| {
            let now = bench.now;
            for side in [track, mirror] {
                let sim = bench.rig.sim_mut(side);
                if on {
                    sim.resume(now);
                } else {
                    sim.pause(now);
                }
            }
        };
        let stamp = bench.world(track).types().stamp();
        plays(&mut bench, true);
        bench.play(WATCHED);
        for side in [track, mirror] {
            let call = bench.ask(side);
            let answer = bench.answered(call);
            let code = answer.error.as_ref().map(|error| error.code().as_str());
            assert_eq!(code, Some("world.pair_running"));
            assert!(!bench.world(side).types_waiting(), "nothing waits");
        }
        // Asked of a pair in pause, its graphs kept in the facade until the pair plays again.
        plays(&mut bench, false);
        bench.play(1);
        bench.facade.holds = true;
        let call = bench.scheduled(track);
        plays(&mut bench, true);
        bench.play(1);
        bench.facade.holds = false;
        assert_eq!(bench.outcome(track, call), Err(EcsError::PairRunning));
        assert_eq!(bench.world(track).types().stamp(), stamp, "the keys kept");
        let steps = [track, mirror].map(|side| bench.steps(side));
        bench.play(A_FEW_STEPS);
        for (side, before) in [track, mirror].into_iter().zip(steps) {
            assert!(bench.steps(side) > before, "{side} plays on");
        }
    });
}

/// A type of link the reload adds takes the rule its setting holds, never the one it declares: its
/// source goes with its target, as the project file says. Fault caught: the names of the links not
/// read again after the new keys.
#[test]
fn a_link_type_added_by_a_reload_takes_its_set_rule() {
    within(|| {
        let mut bench = Bench::adding(2);
        let track = bench.other;
        let call = bench.scheduled(track);
        assert!(bench.outcome(track, call).is_ok());
        let (target, source) = (bench.mark(track), bench.mark(track));
        let world = bench.world(track);
        let linked =
            type_key::<Ties>(world).and_then(|key| world.relate_now(key, source, target, &Ties));
        assert!(linked.is_ok(), "the link is made: {linked:?}");
        assert!(world.destroy_now(target).is_ok());
        assert!(!world.contains(source), "the source goes with its target");
    });
}

/// The other graphs of a track — those a pair plays — take the new keys with it: each slot holds a
/// graph again, and nothing is missing. Fault caught: their slots left empty.
#[test]
fn every_graph_of_the_track_takes_the_new_keys() {
    within(|| {
        let mut bench = Bench::new(2, &[&ADDED, &HELD, &TRIAL], 2);
        let track = bench.other;
        let slots = match bench.rig.conductor.track_slots(track) {
            Some(slots) => slots.more.clone(),
            None => panic!("no track {track}"),
        };
        assert_eq!(slots.len(), 2);
        let call = bench.scheduled(track);
        let done = bench.outcome(track, call);
        assert!(done.is_ok(), "{done:?}");
        for slot in slots {
            let nodes = bench.rig.scheduler.graph_nodes(slot);
            assert!(
                nodes.is_ok_and(|nodes| !nodes.is_empty()),
                "a graph is back"
            );
        }
    });
}

/// While nothing is reloaded, a cycle allocates nothing for it, after a reload as before. Fault
/// caught: a list made at each cycle for the tracks that exchange their types.
#[test]
fn a_cycle_without_a_reload_allocates_nothing() {
    within(|| {
        let mut bench = Bench::adding(2);
        let track = bench.other;
        bench.play(A_FEW_STEPS);
        let before = allocations_of!(|| bench.play(A_FEW_STEPS));
        assert_eq!(before, 0, "before any reload");
        let call = bench.scheduled(track);
        assert!(bench.outcome(track, call).is_ok());
        bench.play(A_FEW_STEPS);
        let after = allocations_of!(|| bench.play(A_FEW_STEPS));
        assert_eq!(after, 0, "after a reload");
    });
}
