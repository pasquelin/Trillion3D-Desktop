//! The systems of a track, read and switched by the commands `system.*`
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A40.1): the table of
//! the graph in force joined with what the scheduler reads, a switch in force from the step of
//! its boundary and kept by a graph compiled again, what a system switched on catches up, the sleep
//! of a track whose systems are switched off, and the refusals that keep two worlds alike.

#[expect(
    dead_code,
    reason = "the helpers of the conductor's tests, shared whole: this program uses their scheduler, their conductor and their graph of service"
)]
mod l2_common;

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use t3dd_base::test_support::{TEST_WAIT_LIMIT, allocations_of, until_within};
use t3dd_base::{ModuleName, Nanos, Rate, TrackId};
use t3dd_command::test_support::{KeptAnswers, listen, queued, result_of, test_registry};
use t3dd_command::{
    BoundaryBudget, CallRequest, CallSource, Envelope, Plan, PlayLimits, Registry, SourceId,
};
use t3dd_ecs::{
    AuthorityCheck, Component, ComponentSet, DeferredWriter, EcsError, FingerprintForm, Query,
    ReflectedValues, Resource, ResourceRead, ResourceSet, ResourceWrite, TypeRegistry, WakeAt,
    World, component_set, system,
};
use t3dd_frame::clock::{SimStep, StepMode};
use t3dd_frame::commands::{
    FRAME_SET, FramePauseCommand, FrameResumeCommand, StepSystems, SwitchRefused,
    SystemDescribeCommand, SystemDescription, SystemDisableCommand, SystemEnableCommand,
    SystemList, SystemListCommand, SystemRow, SystemSwitched,
};
use t3dd_frame::conductor::{
    FrameConductor, FrameSettings, NoServices, ServiceBundle, ServiceDemand, ServiceSource,
    TrackGraphs,
};
use t3dd_frame::service::CompiledTrackGraphs;
use t3dd_frame::step::{
    BoundarySettingsReader, CompiledStep, STEP_RESOURCES, SideNodes, StepSystem, StepTarget,
    StepTemplate, StepVariant,
};
use t3dd_frame::track::TrackState;
use t3dd_reflect::Reflect;
use t3dd_tasks::test_support::exclusive_node;
use t3dd_tasks::{
    AttachedRole, BoundGraph, CoreOccupancy, ExclusiveOutcome, NodeRank, NodeSpec, Scheduler,
    SchedulerHandle, SuspendedSystem,
};

use l2_common::facts::test_rules;
use l2_common::settings::TrialTrack;
use l2_common::{Rig, STEP_120, cycle_with, idle_service, main_graph, spec, within, world_of};

/// What `feed` raises, up to `FEED_TOP`.
#[derive(Clone, Copy, Default, Reflect, Resource)]
#[reflect(name = "switches.feed_level")]
struct FeedLevel {
    value: u64,
}

/// What `follow` saw of the level, and how many times it ran.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect, Resource)]
#[reflect(name = "switches.seen")]
struct Seen {
    value: u64,
    runs: u64,
}

/// How many times `ring` was called back.
#[derive(Clone, Copy, Default, Reflect, Resource)]
#[reflect(name = "switches.rung")]
struct Rung {
    times: u64,
}

/// What `grow` raises at each step.
#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "switches.height")]
struct Height {
    value: u64,
}

static TYPES: ComponentSet = component_set!(switches: Height);

static RESOURCES: ResourceSet = ResourceSet {
    module: "switches",
    resources: &[FeedLevel::DECL, Seen::DECL, Rung::DECL],
    events: &[],
};

/// The level `feed` stops at: past it, it writes nothing.
const FEED_TOP: u64 = 6;

/// The level `stumble` panics at: past the top, so that only a test writes it.
const PANIC_LEVEL: u64 = 2 * FEED_TOP;

/// The steps a sleep is watched for: past every deadline of the tests.
const LONG_AFTER: u64 = 100;

/// The steps a switch is watched for.
const WATCHED: u64 = 3;

#[system(module = "switches", always)]
fn feed(mut level: ResourceWrite<'_, FeedLevel>) {
    if level.value < FEED_TOP {
        level.value += 1;
    }
}

/// Runs when the level changed.
#[system(module = "switches", after = "switches.feed")]
fn follow(level: ResourceRead<'_, FeedLevel>, mut seen: ResourceWrite<'_, Seen>) {
    seen.value = level.value;
    seen.runs += 1;
}

#[system(module = "switches", always)]
fn grow(mut rows: Query<'_, &mut Height>) -> Result<(), EcsError> {
    rows.for_each_chunk(|view| {
        let mut heights = view.split();
        heights.write_tracked(|height| Height {
            value: height.value + 1,
        });
    })
}

/// Records changes of any type: only the authority runs it.
#[system(module = "switches", always)]
fn breed(_changes: &mut DeferredWriter<'_>) {}

#[system(module = "switches", always, predicted, phase = "react")]
fn guess() {}

#[system(module = "switches", always, cosmetic, phase = "react")]
fn sparkle() {}

/// Panics at the level of `PANIC_LEVEL`.
#[system(module = "switches", phase = "publish")]
fn stumble(level: ResourceRead<'_, FeedLevel>) {
    assert!(level.value != PANIC_LEVEL, "the panic of the test");
}

/// The steps `ring` asks to be called back after.
const RING_AFTER: u32 = 4;

/// Called back at a deadline, and asks the next.
#[system(module = "switches")]
fn ring(mut wake: WakeAt<'_>, mut rung: ResourceWrite<'_, Rung>) {
    rung.times += 1;
    wake.after(RING_AFTER);
}

/// Runs at each step, and panics at the level of `PANIC_LEVEL`.
#[system(module = "switches", always, phase = "publish")]
fn stagger(level: ResourceRead<'_, FeedLevel>) {
    assert!(level.value != PANIC_LEVEL, "the panic of the test");
}

/// Whether `toll` panics at its next call. Not a value of its world: a value written would call
/// it back by itself, and hide a deadline lost.
static TOLL_PANICS: AtomicBool = AtomicBool::new(false);

/// Called back at a deadline, by nothing else, and asks the next; panics before it asks when
/// `TOLL_PANICS`.
#[system(module = "switches")]
fn toll(mut wake: WakeAt<'_>, mut rung: ResourceWrite<'_, Rung>) {
    assert!(
        !TOLL_PANICS.swap(false, Ordering::AcqRel),
        "the panic of the test"
    );
    wake.after(RING_AFTER);
    rung.times += 1;
}

/// The systems of the tests.
fn systems() -> [StepSystem; 7] {
    [&FEED, &FOLLOW, &GROW, &BREED, &GUESS, &SPARKLE, &STUMBLE].map(StepSystem::core)
}

/// A world of the tests, of one row.
fn world() -> World {
    let mut types = TypeRegistry::new();
    types.declare(&TYPES);
    types.declare_resources(&STEP_RESOURCES);
    types.declare_resources(&RESOURCES);
    let mut world = world_of(&types, &test_rules());
    let height = Height::default();
    let placed = world
        .insert_resource(FeedLevel::default())
        .and_then(|()| world.insert_resource(Seen::default()))
        .and_then(|()| world.insert_resource(Rung::default()))
        .and_then(|()| world.create_now(&mut ReflectedValues(&[(Height::DECL, &height)])));
    assert!(placed.is_ok(), "the world is filled");
    world
}

/// No budget for a boundary, and its bounds at their defaults, whatever the copies say: the calls
/// queued together are played together. The budget is counted on the clock of the machine: past it, a
/// thread interrupted leaves the second call to the next boundary, one step later.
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

/// A conductor whose tracks play the commands of the loop, on simulated time, its scheduler
/// published as the engine does.
struct Bench {
    conductor: FrameConductor,
    scheduler: Arc<Scheduler>,
    registry: Arc<Registry>,
    source: CallSource,
    answers: KeptAnswers,
    now: u64,
    /// The systems of its graphs.
    systems: Vec<StepSystem>,
}

impl Bench {
    fn new() -> Self {
        Self::of(systems().into())
    }

    /// A bench whose graphs hold `systems`.
    fn of(systems: Vec<StepSystem>) -> Self {
        let Rig {
            conductor,
            scheduler,
            ..
        } = Rig::new(2, &FrameSettings::default());
        let scheduler = Arc::new(scheduler);
        let published = vec![Box::new(SchedulerHandle::new(&scheduler)) as _];
        let registry =
            test_registry(&[&FRAME_SET], published).unwrap_or_else(|said| panic!("{said}"));
        Self {
            now: conductor.time().0,
            conductor,
            scheduler,
            registry: Arc::new(registry),
            source: CallSource::interface(9),
            answers: KeptAnswers::default(),
            systems,
        }
    }

    /// The graph of the steps of `target`, with the nodes `side` beside its systems.
    fn compiled(&self, target: &StepTarget<'_>, side: Vec<NodeSpec>) -> CompiledStep {
        let variant = StepVariant {
            side_nodes: SideNodes(side),
            ..StepVariant::default()
        };
        StepTemplate::new(variant)
            .with_commands(Arc::clone(&self.registry), READER)
            .assemble(target, &self.systems)
            .and_then(|graph| graph.compile(&self.scheduler, None))
            .unwrap_or_else(|error| panic!("the step compiles: {error}"))
    }

    /// The graph of the steps of `world`, with the nodes `side`, compiled and bound to it.
    fn bound_with(&self, world: &mut World, side: Vec<NodeSpec>) -> BoundGraph {
        self.compiled(&StepTarget::of(world), side)
            .bind(world)
            .unwrap_or_else(|refused| panic!("the step is bound: {}", refused.error))
    }

    /// The graph of the steps of `world`, compiled and bound to it.
    fn bound(&self, world: &mut World) -> BoundGraph {
        self.bound_with(world, Vec::new())
    }

    /// Adds a track `name` of `world`.
    fn track_of(&mut self, name: &str, mut world: World) -> TrackId {
        let graphs = TrackGraphs {
            step: self.bound(&mut world),
            service: main_graph(idle_service(&self.scheduler)),
            more: Vec::new(),
        };
        let spec = spec(name, Rate::whole(120), StepMode::Fixed, false);
        let track = self
            .conductor
            .add_track(&self.scheduler, spec, world, graphs)
            .unwrap_or_else(|error| panic!("the track was not added: {error}"));
        if let Err(error) = self.conductor.open_boundary(track) {
            panic!("the boundary opens: {error}");
        }
        track
    }

    fn track(&mut self, name: &str) -> TrackId {
        self.track_of(name, world())
    }

    /// Plays `steps` steps of each track, each taken back before the next.
    fn play(&mut self, steps: u64) {
        for _ in 0..steps {
            let now = Nanos(self.now);
            let back = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
                cycle_with(&mut self.conductor, &self.scheduler, &mut NoServices, now);
                self.conductor.in_flight() == 0
            });
            assert!(back, "the lots never came back");
            self.now += STEP_120;
        }
    }

    /// How many times the closing node of the steps of `track` ran.
    fn closed(&self, track: TrackId) -> u64 {
        let Some(slots) = self.conductor.track_slots(track) else {
            panic!("the slots of the track");
        };
        let nodes = self
            .scheduler
            .graph_nodes(slots.step)
            .unwrap_or_else(|error| panic!("the nodes: {error}"));
        match nodes.iter().find(|node| node.name == "frame.step.close") {
            Some(node) => node.activity.runs,
            None => panic!("the closing node"),
        }
    }

    /// Launches the step `track` owes and waits for its end, its lot not taken back.
    fn launch_and_close(&mut self, track: TrackId) {
        let before = self.closed(track);
        cycle_with(
            &mut self.conductor,
            &self.scheduler,
            &mut NoServices,
            Nanos(self.now),
        );
        assert_eq!(self.conductor.in_flight(), 1, "the step left");
        let closed = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            self.closed(track) > before
        });
        assert!(closed, "the step never ended");
    }

    /// Queues `name` with `args` for the next boundary of `track`.
    fn queue(&mut self, track: TrackId, name: &str, args: &str) -> t3dd_command::InvocationId {
        let request = CallRequest {
            track: Some(track),
            ..CallRequest::json(name, args)
        };
        queued(self.registry.call(&mut self.source, request))
    }

    /// The answer to `name` called with `args` on `track`, played with its next step.
    fn call(&mut self, track: TrackId, name: &str, args: &str) -> Box<Envelope> {
        let invocation = self.queue(track, name, args);
        for _ in 0..WATCHED {
            self.play(1);
            if let Some(answer) = self.answers.take(&self.registry, invocation) {
                return answer;
            }
        }
        panic!("no answer to {name}");
    }

    /// The result of `name` called with `args` on `track`.
    fn done<T: Reflect + Clone>(&mut self, track: TrackId, name: &str, args: &str) -> T {
        let answer = self.call(track, name, args);
        result_of(name, &answer).unwrap_or_else(|said| panic!("{said}"))
    }

    /// The code `name` is refused with, called with `args` on `track`.
    fn refusal(&mut self, track: TrackId, name: &str, args: &str) -> &'static str {
        match &self.call(track, name, args).error {
            Some(error) => error.code().as_str(),
            None => panic!("{name} is refused"),
        }
    }

    fn switch(&mut self, track: TrackId, system: &str, on: bool) -> SystemSwitched {
        let name = if on {
            SystemEnableCommand::NAME
        } else {
            SystemDisableCommand::NAME
        };
        self.done(track, name, &named(system))
    }

    /// The rows of `system` that `system.describe` gives.
    fn row(&mut self, track: TrackId, system: &str) -> SystemRow {
        let said: SystemDescription = self.done(track, SystemDescribeCommand::NAME, &named(system));
        match said.nodes.as_slice() {
            [row] => row.clone(),
            rows => panic!("one node of {system}: {rows:?}"),
        }
    }

    /// The world of `track`, at home.
    fn world(&mut self, track: TrackId) -> &mut World {
        match self.conductor.track_lot(track) {
            Some(lot) => &mut lot.world,
            None => panic!("the track {track} is home"),
        }
    }

    fn seen(&mut self, track: TrackId) -> Seen {
        match self.world(track).resource::<Seen>() {
            Ok(seen) => *seen,
            Err(error) => panic!("what `follow` saw: {error}"),
        }
    }

    /// How many times `ring` was called back in the world of `track`.
    fn rung(&mut self, track: TrackId) -> u64 {
        match self.world(track).resource::<Rung>() {
            Ok(rung) => rung.times,
            Err(error) => panic!("what `ring` counts: {error}"),
        }
    }

    fn state(&self, track: TrackId) -> TrackState {
        match self.conductor.tracks().get(track) {
            Some(sim) => sim.state,
            None => panic!("no track {track}"),
        }
    }

    /// Writes `value` in the level of `track`, at home.
    fn set_level(&mut self, track: TrackId, value: u64) {
        match self.world(track).resource_mut::<FeedLevel>() {
            Ok(mut level) => level.value = value,
            Err(error) => panic!("the level: {error}"),
        }
    }

    /// The one system the scheduler holds suspended after a panic.
    fn suspended(&self) -> SuspendedSystem {
        match self.scheduler.suspended_systems().as_slice() {
            [system] => *system,
            systems => panic!("one system is suspended: {systems:?}"),
        }
    }

    /// Resumes the one system suspended, as `task.system.resume` does, from out of the track.
    fn resume(&self) {
        let system = self.suspended();
        if let Err(error) = self.scheduler.resume_system(system.slot, system.node) {
            panic!("the system is resumed: {error}");
        }
    }

    /// `track` stays awake and plays every step.
    fn plays_every_step(&mut self, track: TrackId) {
        let played = self.conductor.track_steps(track).unwrap_or(0);
        self.play(LONG_AFTER);
        assert_eq!(self.state(track), TrackState::Awake);
        assert_eq!(self.conductor.track_steps(track), Some(played + LONG_AFTER));
    }

    /// `track` sleeps with nothing to wake it, and plays no step however long.
    fn sleeps_for_good(&mut self, track: TrackId) {
        self.play(WATCHED);
        let state = self.state(track);
        assert!(
            matches!(state, TrackState::Asleep { until: None, .. }),
            "{state:?}"
        );
        let played = self.conductor.track_steps(track);
        self.play(LONG_AFTER);
        assert_eq!(self.conductor.track_steps(track), played);
    }

    /// Whether the scheduler holds the node of `system` of `track` switched off, read off a step.
    fn held_off(&self, track: TrackId, system: &str) -> bool {
        let slot = self
            .conductor
            .track_slots(track)
            .map(|slots| slots.step)
            .unwrap_or_else(|| panic!("the slots of the track"));
        let nodes = self
            .scheduler
            .graph_nodes(slot)
            .unwrap_or_else(|error| panic!("the nodes: {error}"));
        nodes
            .iter()
            .any(|node| node.name == system && node.activity.switched_off)
    }

    /// Installs a graph of the same systems, compiled again, by a lot of service, as node S6
    /// brings it.
    fn compile_again(&mut self, track: TrackId) {
        self.compile_again_with(track, Vec::new());
    }

    /// `compile_again`, the graph with the nodes `side`.
    fn compile_again_with(&mut self, track: TrackId, side: Vec<NodeSpec>) {
        let mut lot_world = core::mem::replace(self.world(track), world());
        let bound = self.bound_with(&mut lot_world, side);
        let Some(lot) = self.conductor.track_lot(track) else {
            panic!("the track is home");
        };
        lot.world = lot_world;
        lot.service.next_step_graph = Some(bound);
        lot.wants_service = true;
    }
}

/// A node that runs on an attached thread gone: the scheduler installs no graph that holds it.
fn refused_node(scheduler: &Scheduler) -> NodeSpec {
    let gone = std::thread::scope(|scope| {
        let attached = scope.spawn(|| {
            scheduler
                .attach_current_thread(
                    AttachedRole::Participant("test.gone"),
                    CoreOccupancy::Sleeping,
                )
                .ok()
                .and_then(|attached| attached.id())
        });
        attached.join().ok().flatten()
    });
    assert!(gone.is_some(), "an attached thread had a place");
    let mut node = exclusive_node("test.unplaced", ModuleName("switches"), |_, _| {
        Ok(ExclusiveOutcome::Continue)
    });
    node.affinity = gone;
    node
}

/// Hands graphs to `track` once, and drops those given back.
struct GraphsOnce {
    track: TrackId,
    graphs: Option<Box<CompiledTrackGraphs>>,
}

impl ServiceSource for GraphsOnce {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        if self.track == track && self.graphs.is_some() {
            ServiceDemand::GRAPHS
        } else {
            ServiceDemand::NONE
        }
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        let mut bundle = ServiceBundle::new(track, demand);
        if self.track == track {
            bundle.graphs = self.graphs.take();
        }
        bundle
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}
}

/// The arguments that name `system`.
fn named(system: &str) -> String {
    format!(r#"{{"name":"{system}"}}"#)
}

#[test]
fn system_list_reads_the_graphs_of_its_track() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("systems.list");
        bench.play(WATCHED);
        // By a call, on the share of the storage at node 2.
        let all: SystemList = bench.done(track, SystemListCommand::NAME, "{}");
        let ours: Vec<&SystemRow> = all
            .systems
            .iter()
            .filter(|row| row.module == "switches")
            .collect();
        let names: Vec<&str> = ours.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "switches.feed",
                "switches.follow",
                "switches.grow",
                "switches.breed",
                "switches.guess",
                "switches.sparkle",
                "switches.stumble"
            ],
            "in the order of their ranks"
        );
        assert!(ours.windows(2).all(|pair| pair[0].rank < pair[1].rank));
        let slot = bench.conductor.track_slots(track).map(|it| it.step.index());
        for row in &ours {
            assert_eq!((row.state.as_str(), row.in_graph), ("on", true), "{row:?}");
            assert_eq!(row.graph, slot);
            // Node 2 reads during a step that did not reach the systems yet.
            assert_eq!(row.runs, Some(WATCHED), "{row:?}");
            assert!(row.last_plan_version.is_some());
        }
        assert_eq!(ours[0].policy.as_deref(), Some("always"));
        assert_eq!(ours[1].policy.as_deref(), Some("on_change"));
        assert!(ours[3].authority_only && !ours[2].authority_only);
        assert_eq!(ours[0].phase.as_deref(), Some("simulate"));
        assert!(ours[4].predicted && !ours[4].cosmetic);
        assert!(ours[5].cosmetic && !ours[5].predicted);

        // The pages of a filter, end to end.
        let mut paged = Vec::new();
        let mut cursor = String::new();
        loop {
            let args = format!(r#"{{"module":"switches","limit":2{cursor}}}"#);
            let page: SystemList = bench.done(track, SystemListCommand::NAME, &args);
            assert!(page.systems.len() <= 2);
            assert_eq!(page.more, page.next.is_some());
            paged.extend(page.systems.into_iter().map(|row| row.name));
            match page.next {
                Some(next) => cursor = format!(r#","cursor":"{next}""#),
                None => break,
            }
        }
        assert_eq!(paged, names);
        let react: SystemList = bench.done(
            track,
            SystemListCommand::NAME,
            r#"{"module":"switches","phase":"react"}"#,
        );
        assert_eq!(react.systems.len(), 2, "{react:?}");

        // Paused, on the world itself: node 1 of a lot of no step plays the reads.
        let _paused = bench.call(track, FramePauseCommand::NAME, "{}");
        let still: SystemList = bench.done(track, SystemListCommand::NAME, "{}");
        assert_eq!(still.systems.len(), all.systems.len());
        let _resumed = bench.call(track, FrameResumeCommand::NAME, "{}");

        // One of them, whole.
        let feed: SystemDescription =
            bench.done(track, SystemDescribeCommand::NAME, &named("switches.feed"));
        assert_eq!(feed.writes, ["switches.feed_level"]);
        assert_eq!(feed.followers, ["switches.follow"]);
        assert_eq!(feed.conflicts, ["switches.follow"]);
        let follow: SystemDescription = bench.done(
            track,
            SystemDescribeCommand::NAME,
            &named("switches.follow"),
        );
        assert_eq!(follow.after, ["switches.feed"]);
        assert!(follow.followers.is_empty());

        // A node of the template is no system.
        for name in ["frame.step.boundary", "switches.nothing"] {
            assert_eq!(
                bench.refusal(track, SystemDescribeCommand::NAME, &named(name)),
                "frame.unknown_system"
            );
            assert_eq!(
                bench.refusal(track, SystemDisableCommand::NAME, &named(name)),
                "frame.unknown_system"
            );
        }
    });
}

#[test]
fn a_system_of_the_authority_left_out_is_listed() {
    within(|| {
        let mut bench = Bench::new();
        let mut remote = world();
        assert!(remote.set_authority_check(AuthorityCheck::Remote).is_ok());
        let track = bench.track_of("systems.remote", remote);
        let all: SystemList = bench.done(track, SystemListCommand::NAME, "{}");
        let row = all.systems.iter().find(|row| row.name == "switches.breed");
        let Some(row) = row else {
            panic!("the system left out is listed: {all:?}");
        };
        assert!(!row.in_graph && row.authority_only, "{row:?}");
        assert_eq!((row.module.as_str(), row.rank), ("switches", None));
    });
}

#[test]
fn a_system_switched_off_plans_nothing_from_the_next_step() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("systems.off");
        bench.play(1);
        let (topics, mut sorter) = listen(
            &bench.registry,
            &["system.disabled", "system.enabled"],
            SourceId::live(7),
        )
        .unwrap_or_else(|said| panic!("{said}"));
        // The step of the boundary the call is played at runs without it.
        let off = bench.switch(track, "switches.feed", false);
        assert_eq!(off.state, "off");
        assert!(off.changed);
        assert_eq!(off.followers, ["switches.follow"]);
        assert_eq!(bench.seen(track), Seen { value: 1, runs: 1 });
        bench.play(WATCHED);
        assert_eq!(bench.seen(track), Seen { value: 1, runs: 1 });
        let row = bench.row(track, "switches.feed");
        assert_eq!((row.state.as_str(), row.runs), ("off", Some(1)));
        // The others run on.
        let grow = bench.row(track, "switches.grow");
        assert!(grow.runs > Some(WATCHED), "{grow:?}");
        // Off already: nothing changes, and nothing is said.
        assert!(!bench.switch(track, "switches.feed", false).changed);
        let on = bench.switch(track, "switches.feed", true);
        assert_eq!((on.state.as_str(), on.changed), ("on", true));
        assert_eq!(bench.seen(track).value, 2);
        bench.registry.sort_events(&mut sorter);
        let events = bench.registry.read_events(&topics, 0, usize::MAX).events;
        let mut said: Vec<_> = events
            .iter()
            .map(|event| (event.topic, event.payload[0], event.payload[1]))
            .collect();
        let words = |topic: t3dd_command::TopicId| {
            (
                topic.0,
                t3dd_collections::name_head("switches.feed"),
                t3dd_collections::name_head("switches"),
            )
        };
        // Read topic by topic.
        let mut expected = [words(topics[0]), words(topics[1])];
        said.sort_unstable();
        expected.sort_unstable();
        assert_eq!(said, expected);
    });
}

#[test]
fn a_switch_survives_a_new_graph() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("systems.again");
        bench.play(1);
        bench.switch(track, "switches.feed", false);
        let before = bench.seen(track);
        bench.compile_again(track);
        bench.play(WATCHED);
        assert_eq!(bench.conductor.status().events.step_graphs_refused, 0);
        let row = bench.row(track, "switches.feed");
        // A new graph, whose counts start again, and in which the system never ran.
        assert_eq!((row.state.as_str(), row.runs), ("off", Some(0)));
        assert!(bench.held_off(track, "switches.feed"));
        assert!(!bench.held_off(track, "switches.grow"));
        assert_eq!(bench.seen(track).value, before.value);
        assert!(bench.switch(track, "switches.feed", true).changed);
        assert_eq!(bench.seen(track).value, before.value + 1);
        // On again, it stays on in the next graph.
        bench.compile_again(track);
        bench.play(WATCHED);
        assert!(!bench.held_off(track, "switches.feed"));
        assert!(bench.seen(track).value > before.value + 1);
    });
}

/// The scheduler refuses a new graph and the graph before stays: its systems are still read, and
/// switch. Fault caught: the table left on the graph refused, every switch refused for good.
#[test]
fn a_graph_refused_leaves_the_systems_of_the_graph_before() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("systems.refused");
        bench.play(1);
        bench.switch(track, "switches.feed", false);
        let side = refused_node(&bench.scheduler);
        bench.compile_again_with(track, vec![side]);
        bench.play(WATCHED);
        assert_eq!(bench.conductor.status().events.step_graphs_refused, 1);
        let row = bench.row(track, "switches.feed");
        assert_eq!((row.state.as_str(), row.runs), ("off", Some(1)));
        let before = bench.seen(track);
        assert!(bench.switch(track, "switches.feed", true).changed);
        assert_eq!(bench.seen(track).value, before.value + 1);
        // The next graph the scheduler takes is the one read.
        bench.switch(track, "switches.feed", false);
        bench.compile_again(track);
        bench.play(WATCHED);
        assert_eq!(bench.row(track, "switches.feed").runs, Some(0));
        assert!(bench.held_off(track, "switches.feed"));
    });
}

/// The slot of steps is emptied for a new mode of authority, its graph not bound yet: a switch is
/// refused to be tried again, and the systems are still listed. Fault caught: the switch refused
/// `task.unknown_graph`, as if the track had no systems.
#[test]
fn a_switch_waits_for_the_graph_of_a_new_mode_of_authority() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("systems.mode");
        bench.play(1);
        bench.switch(track, "switches.sparkle", false);
        let step = {
            let world = core::mem::replace(bench.world(track), world());
            let mut target = StepTarget::of(&world);
            target.authority = AuthorityCheck::Remote;
            let step = bench.compiled(&target, Vec::new());
            *bench.world(track) = world;
            step
        };
        // The graph of service of the bench binds nothing: the graphs come back with their mode.
        let mut source = GraphsOnce {
            track,
            graphs: Some(Box::new(CompiledTrackGraphs {
                step: Some(step),
                service: None,
                authority: Some(AuthorityCheck::Remote),
                types: None,
            })),
        };
        let now = Nanos(bench.now);
        let back = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            cycle_with(&mut bench.conductor, &bench.scheduler, &mut source, now);
            source.graphs.is_none() && bench.conductor.in_flight() == 0
        });
        assert!(back, "the graphs never came back");
        let scheduler = Arc::clone(&bench.scheduler);
        let Ok(mut table) = bench.world(track).resource_mut::<StepSystems>() else {
            panic!("the table of the systems");
        };
        assert!(matches!(
            table.switch(&scheduler, "switches.feed", false, false),
            Err(SwitchRefused::NotInstalled)
        ));
        assert!(table.is_switched_off("switches.sparkle"));
        assert!(!table.is_switched_off("switches.feed"));
    });
}

#[test]
fn a_system_switched_on_sees_what_changed_while_off() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("systems.catch_up");
        bench.play(1);
        bench.switch(track, "switches.follow", false);
        // The level reaches its top, then no longer moves.
        bench.play(FEED_TOP + WATCHED);
        assert_eq!(bench.seen(track), Seen { value: 1, runs: 1 });
        bench.switch(track, "switches.follow", true);
        let caught_up = Seen {
            value: FEED_TOP,
            runs: 2,
        };
        assert_eq!(bench.seen(track), caught_up);
        // Once: nothing changed since.
        bench.play(WATCHED);
        assert_eq!(bench.seen(track), caught_up);
    });
}

/// A track kept awake by two systems sleeps once both are off, not before; the one switched on
/// again wakes it and keeps it awake. Fault caught: the sleep that never reads the switches.
#[test]
fn a_system_switched_off_never_keeps_its_track_awake() {
    within(|| {
        let mut bench = Bench::of([&FEED, &FOLLOW, &SPARKLE].map(StepSystem::core).into());
        let track = bench.track("systems.sleep");
        bench.play(FEED_TOP + WATCHED);
        assert_eq!(bench.state(track), TrackState::Awake);
        bench.switch(track, "switches.feed", false);
        // The other still keeps it awake: it plays every step.
        let played = bench.conductor.track_steps(track).unwrap_or(0);
        bench.play(LONG_AFTER);
        assert_eq!(bench.state(track), TrackState::Awake);
        assert_eq!(
            bench.conductor.track_steps(track),
            Some(played + LONG_AFTER)
        );
        bench.switch(track, "switches.sparkle", false);
        bench.sleeps_for_good(track);
        // On again: awake from the step of the call on.
        assert!(bench.switch(track, "switches.sparkle", true).changed);
        let played = bench.conductor.track_steps(track).unwrap_or(0);
        bench.play(LONG_AFTER);
        assert_eq!(bench.state(track), TrackState::Awake);
        assert_eq!(
            bench.conductor.track_steps(track),
            Some(played + LONG_AFTER)
        );
    });
}

/// Off, a system on change misses what moves; its track, asleep since, is woken by the switch,
/// the system runs once on what changed, and the track sleeps again.
#[test]
fn a_system_switched_on_wakes_its_track_and_catches_up_once() {
    within(|| {
        let mut bench = Bench::of([&FEED, &FOLLOW].map(StepSystem::core).into());
        let track = bench.track("systems.wake");
        bench.play(1);
        bench.switch(track, "switches.follow", false);
        bench.play(FEED_TOP + WATCHED);
        bench.switch(track, "switches.feed", false);
        bench.sleeps_for_good(track);
        assert_eq!(bench.seen(track), Seen { value: 1, runs: 1 });
        bench.switch(track, "switches.follow", true);
        bench.sleeps_for_good(track);
        let caught_up = Seen {
            value: FEED_TOP,
            runs: 2,
        };
        assert_eq!(bench.seen(track), caught_up);
    });
}

/// The deadline of a system switched off wakes nothing, nor keeps the track awake once its step
/// has passed; switched on, the system is called back at once, once, then at its deadlines.
/// Fault caught: the deadline passed that keeps the track awake for as long as the system is off.
#[test]
fn the_deadline_of_a_system_switched_off_wakes_nothing() {
    within(|| {
        let mut bench = Bench::of([&RING].map(StepSystem::core).into());
        let track = bench.track("systems.deadline");
        bench.play(LONG_AFTER);
        let rung = bench.rung(track);
        assert!(rung > 1, "called back {rung} times");
        bench.switch(track, "switches.ring", false);
        let rung = bench.rung(track);
        bench.sleeps_for_good(track);
        assert_eq!(bench.rung(track), rung);
        bench.switch(track, "switches.ring", true);
        assert_eq!(bench.rung(track), rung + 1, "due at once");
        bench.play(u64::from(RING_AFTER));
        assert_eq!(bench.rung(track), rung + 2, "then at its next deadline");
    });
}

/// A graph compiled again keeps the systems switched off, and they keep nothing awake there
/// either. Fault caught: the new graph born with its systems on for the sleep alone.
#[test]
fn a_new_graph_sleeps_without_the_systems_switched_off() {
    within(|| {
        let mut bench = Bench::of([&FEED, &FOLLOW, &RING].map(StepSystem::core).into());
        let track = bench.track("systems.sleep_again");
        bench.play(FEED_TOP + WATCHED);
        for system in ["switches.feed", "switches.ring"] {
            bench.switch(track, system, false);
        }
        bench.sleeps_for_good(track);
        bench.compile_again(track);
        // A call wakes the track, and its lot of service installs the graph.
        let row = bench.row(track, "switches.feed");
        assert_eq!((row.state.as_str(), row.runs), ("off", Some(0)));
        bench.sleeps_for_good(track);
        assert!(bench.switch(track, "switches.feed", true).changed);
        bench.play(LONG_AFTER);
        assert_eq!(bench.state(track), TrackState::Awake);
    });
}

#[test]
fn switching_a_predicted_system_in_a_running_pair_is_refused() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("systems.pair");
        bench.play(1);
        // No pair runs: every system switches.
        assert!(bench.switch(track, "switches.guess", false).changed);
        assert!(bench.switch(track, "switches.guess", true).changed);
        bench.world(track).set_pair_running(true);
        for system in ["switches.guess", "switches.breed"] {
            for command in [SystemDisableCommand::NAME, SystemEnableCommand::NAME] {
                assert_eq!(
                    bench.refusal(track, command, &named(system)),
                    "frame.system_switch_diverges",
                    "{command} {system}"
                );
            }
            assert!(!bench.held_off(track, system));
        }
        // What is local to each machine switches everywhere.
        assert!(bench.switch(track, "switches.sparkle", false).changed);
        assert!(bench.held_off(track, "switches.sparkle"));
    });
}

#[test]
fn switching_allocates_nothing() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("systems.allocation");
        bench.play(1);
        let scheduler = Arc::clone(&bench.scheduler);
        let names = ["switches.feed", "switches.grow", "switches.sparkle"];
        let Ok(mut table) = bench.world(track).resource_mut::<StepSystems>() else {
            panic!("the table of the systems");
        };
        let mut changed = 0;
        let counted = allocations_of!(|| {
            for on in [false, true, false] {
                for name in names {
                    changed +=
                        u32::from(table.switch(&scheduler, name, on, false).is_ok_and(|it| it));
                }
            }
        });
        assert_eq!(counted, 0, "a switch allocated");
        assert_eq!(changed, 9);
        assert!(names.iter().all(|name| table.is_switched_off(name)));
        assert!(matches!(
            table.switch(&scheduler, "frame.step.close", false, false),
            Err(SwitchRefused::Unknown)
        ));
    });
}

#[test]
fn a_system_suspended_after_a_panic_is_not_resumed_by_a_switch() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("systems.suspended");
        bench.play(1);
        bench.set_level(track, PANIC_LEVEL);
        bench.play(1);
        assert_eq!(bench.row(track, "switches.stumble").state, "suspended");
        assert_eq!(bench.switch(track, "switches.stumble", false).state, "off");
        assert_eq!(bench.row(track, "switches.stumble").state, "off");
        let on = bench.switch(track, "switches.stumble", true);
        assert_eq!((on.state.as_str(), on.changed), ("suspended", true));
        assert_eq!(bench.row(track, "switches.feed").state, "on");
    });
}

/// A system suspended after a panic keeps nothing awake; resumed, with no call on its track, it
/// wakes the track and keeps it awake again. Faults caught: the sleep that never reads the
/// suspensions, and the resume that leaves its track asleep.
#[test]
fn a_system_suspended_never_keeps_its_track_awake() {
    within(|| {
        let mut bench = Bench::of([&STAGGER].map(StepSystem::core).into());
        let track = bench.track("systems.suspended_sleep");
        bench.play(WATCHED);
        assert_eq!(bench.state(track), TrackState::Awake);
        bench.set_level(track, PANIC_LEVEL);
        bench.sleeps_for_good(track);
        assert_eq!(bench.suspended().name, "switches.stagger");
        bench.set_level(track, 0);
        bench.resume();
        bench.plays_every_step(track);
        // Suspended again, then switched off and on: still suspended, it keeps nothing awake.
        bench.set_level(track, PANIC_LEVEL);
        bench.play(1);
        bench.switch(track, "switches.stagger", false);
        bench.sleeps_for_good(track);
        assert_eq!(
            bench.switch(track, "switches.stagger", true).state,
            "suspended"
        );
        bench.sleeps_for_good(track);
        // Resumed while it is off: its track wakes to look, and sleeps again.
        bench.switch(track, "switches.stagger", false);
        bench.set_level(track, 0);
        bench.resume();
        bench.sleeps_for_good(track);
        bench.switch(track, "switches.stagger", true);
        bench.plays_every_step(track);
    });
}

/// A resume that comes once node 10 decided the sleep of its track, before the conductor takes the
/// lot back: the track plays the step it owes. The level still panics, so each step suspends the
/// system again and writes nothing. Fault caught: what is suspended read again when the lot is
/// back, which loses the resume.
#[test]
fn a_resume_that_crosses_the_decision_to_sleep_is_not_lost() {
    within(|| {
        let mut bench = Bench::of([&STAGGER].map(StepSystem::core).into());
        let track = bench.track("systems.suspended_crossed");
        bench.play(1);
        bench.set_level(track, PANIC_LEVEL);
        bench.sleeps_for_good(track);
        let played = bench.conductor.track_steps(track).unwrap_or(0);
        bench.resume();
        bench.launch_and_close(track);
        bench.resume();
        bench.sleeps_for_good(track);
        assert_eq!(bench.conductor.track_steps(track), Some(played + 2));
        assert_eq!(bench.suspended().name, "switches.stagger");
    });
}

/// The deadline of a system suspended wakes nothing, nor keeps the track awake once its step has
/// passed; resumed, the system is called back at once, then at its deadlines.
#[test]
fn the_deadline_of_a_system_suspended_wakes_nothing() {
    within(|| {
        let mut bench = Bench::of([&TOLL].map(StepSystem::core).into());
        let track = bench.track("systems.suspended_deadline");
        bench.play(LONG_AFTER);
        let rung = bench.rung(track);
        assert!(rung > 1, "called back {rung} times");
        TOLL_PANICS.store(true, Ordering::Release);
        bench.play(2 * u64::from(RING_AFTER));
        assert_eq!(bench.suspended().name, "switches.toll");
        let rung = bench.rung(track);
        bench.sleeps_for_good(track);
        bench.resume();
        bench.play(1);
        assert_eq!(bench.rung(track), rung + 1, "due at once");
        bench.play(u64::from(RING_AFTER));
        assert_eq!(bench.rung(track), rung + 2, "then at its next deadline");
    });
}

/// A graph compiled again runs the system suspended in the one before: it wakes its track, asleep
/// since, and keeps it awake.
#[test]
fn a_new_graph_wakes_the_track_of_a_system_suspended() {
    within(|| {
        let mut bench = Bench::of([&STAGGER].map(StepSystem::core).into());
        let track = bench.track("systems.suspended_again");
        bench.play(1);
        bench.set_level(track, PANIC_LEVEL);
        bench.sleeps_for_good(track);
        bench.set_level(track, 0);
        bench.compile_again(track);
        // The lot of service that installs the graph.
        bench.play(WATCHED);
        bench.plays_every_step(track);
    });
}

#[test]
fn enable_and_disable_are_twins() {
    within(|| {
        let mut bench = Bench::new();
        let switched = bench.track("systems.twin");
        let untouched = bench.track("systems.untouched");
        bench.play(1);
        // Both at one boundary: the step sees the system on, as if nothing was asked.
        let off = bench.queue(
            switched,
            SystemDisableCommand::NAME,
            &named("switches.grow"),
        );
        let on = bench.queue(switched, SystemEnableCommand::NAME, &named("switches.grow"));
        bench.play(WATCHED);
        for invocation in [off, on] {
            let Some(answer) = bench.answers.take(&bench.registry, invocation) else {
                panic!("the switch was answered");
            };
            let said: SystemSwitched =
                result_of("a switch", &answer).unwrap_or_else(|said| panic!("{said}"));
            assert!(said.changed);
        }
        assert!(!bench.held_off(switched, "switches.grow"));
        let mut prints = [switched, untouched].map(|track| {
            match bench.world(track).fingerprint(FingerprintForm::Layout) {
                Ok(print) => print,
                Err(error) => panic!("the fingerprint: {error}"),
            }
        });
        assert_eq!(prints[0], prints[1]);
        // The print does see the system: off for a while, the worlds part.
        bench.switch(switched, "switches.grow", false);
        bench.play(1);
        if let Ok(print) = bench.world(switched).fingerprint(FingerprintForm::Layout) {
            prints[0] = print;
        }
        if let Ok(print) = bench.world(untouched).fingerprint(FingerprintForm::Layout) {
            prints[1] = print;
        }
        assert_ne!(prints[0], prints[1]);
    });
}

#[test]
fn a_dry_run_switches_nothing() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("systems.dry");
        bench.play(1);
        let args = named("switches.feed");
        let request = CallRequest {
            track: Some(track),
            dry_run: true,
            ..CallRequest::json(SystemDisableCommand::NAME, &args)
        };
        let asked = queued(bench.registry.call(&mut bench.source, request));
        bench.play(WATCHED);
        let Some(answer) = bench.answers.take(&bench.registry, asked) else {
            panic!("the plan was answered");
        };
        assert!(
            answer.dry_run && answer.error.is_none(),
            "{:?}",
            answer.error
        );
        let plan: Plan = result_of("the plan", &answer).unwrap_or_else(|said| panic!("{said}"));
        assert_eq!(
            plan.summary,
            "the system switches.feed would be off from the next step"
        );
        assert!(!bench.held_off(track, "switches.feed"));
        // The slot and the rank the switch would take are those of the scheduler.
        let rank = bench.row(track, "switches.feed").rank.unwrap_or(u32::MAX);
        let slot = bench.conductor.track_slots(track).map(|slots| slots.step);
        assert!(slot.is_some_and(|slot| {
            matches!(
                bench.scheduler.switch_system(slot, NodeRank(rank), true),
                Ok(false)
            )
        }));
    });
}
