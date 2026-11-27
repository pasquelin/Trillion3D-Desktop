//! The step on the test's thread: a scheduler with no worker of frame, so that every node of
//! the step runs where the allocations are counted (`docs/design/frame.md` §6, C-2).

use core::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::Instant;

use t3dd_base::{HostKind, HostProfile, NameKey, NanoDuration, Rate, TickIndex, TrackId};
use t3dd_collections::{BoundedQueue, ContentHash};
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::query::QueryState;
use t3dd_ecs::{
    AuthorityCheck, Component, ComponentSet, EcsError, EcsFacts, EcsRules, Query, ReflectedValues,
    TypeRegistry, World, WorldId, component_set, system,
};
use t3dd_settings::{
    EntryValue, FileLayer, FileOrigin, FilePosition, ParsedSettingsFile, PublishTarget,
    SettingValue, SettingsBatch, SettingsBuilder, SettingsEntry, SettingsRegistry, SourceSnapshot,
    TrackDelta, VersionOut, prepare_source,
};
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, CompletionPort, CoreOccupancy, Count, NodeRank, PortId,
    RunInput, RunOutcome, RunReport, Scheduler, SchedulerConfig, VersionBase,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

use super::template::FRAME_MODULE;
use super::{STEP_GRAPH, STEP_RESOURCES, StepSystem, StepTarget, StepTemplate};
use crate::clock::{RateAnchor, SimClock, SimStep};
use crate::conductor::{LotKind, TrackLot};
use crate::family::{Families, FamilyCadence, FamilySteps, StepQuota, SystemFamily};
use crate::ring::FrameSlot;
use crate::settings::FrameFamilySettings;

/// A value the system of the test reads.
#[derive(Clone, Copy, Default, t3dd_reflect::Reflect, Component)]
#[reflect(name = "frame_test.mark")]
struct Mark {
    value: u64,
}

/// The types of the test.
static TEST_TYPES: ComponentSet = component_set!(frame_test: Mark);

/// Reads the marks: after its first run, nothing it reads changes.
#[system(module = "frame_test")]
fn look(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

/// The bound of time of the test: a lot that never comes back fails it, never a success.
const LIMIT: core::time::Duration = core::time::Duration::from_secs(60);

/// What a lot gave back.
pub(crate) struct Back {
    pub(crate) input: Box<dyn RunInput>,
    pub(crate) report: RunReport,
    pub(crate) outcome: RunOutcome,
}

/// A port of end that keeps what comes back.
pub(crate) struct Keep(BoundedQueue<Back>);

impl CompletionPort for Keep {
    fn finish(&self, input: Box<dyn RunInput>, report: &RunReport, outcome: RunOutcome) {
        let _ = self.0.push(Back {
            input,
            report: *report,
            outcome,
        });
    }
}

/// What a test gives back.
pub(crate) type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// A scheduler whose test thread does all the work of frame.
pub(crate) fn scheduler() -> Outcome<(Scheduler, AttachedThread, PortId, Arc<Keep>)> {
    let mut config = SchedulerConfig::default();
    config.throttle.probe = false;
    config.frame_workers = Count::Set(0);
    config.service_workers = Count::Set(0);
    config.max_participants = Count::Set(1);
    config.stack_bytes_frame = 256 << 10;
    config.stack_bytes_service = 256 << 10;
    config.arena_initial_bytes = Some(64 << 10);
    let description = TopologyDescription::of_levels(
        vec![LevelDescription::cores("Performance", 8)],
        128,
        16_384,
    );
    let topology = CpuTopology::from_description(&description)?;
    let scheduler = Scheduler::start(&config, &topology)?;
    let me = scheduler
        .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
    let keep = Arc::new(Keep(BoundedQueue::new(NonZeroUsize::MIN.saturating_add(3))));
    let port = scheduler.register_port(Arc::clone(&keep) as Arc<dyn CompletionPort>)?;
    Ok((scheduler, me, port, keep))
}

/// The rules of the worlds of the tests.
fn test_rules() -> EcsRules {
    EcsRules::with_rules(EcsFacts {
        l1d_bytes: Some(128 * 1024),
        page_bytes: 4 * 1024,
        allowed_bytes: 16 << 30,
        returns_to_system: true,
        memory_budget_bytes: 8 << 30,
        max_backlog_ticks: 16,
        step_nanos: 8_333_333,
    })
}

/// A world of the test's types that declares the resources of the step, with `entities`
/// marks.
pub(crate) fn world(entities: u64) -> Outcome<World> {
    let mut types = TypeRegistry::new();
    types.declare(&TEST_TYPES);
    types.declare_resources(&STEP_RESOURCES);
    let types = types.freeze()?;
    let mut world = World::new(&types, &test_rules())?;
    for value in 0..entities {
        world.create_now(&mut ReflectedValues(&[(Mark::DECL, &Mark { value })]))?;
    }
    Ok(world)
}

/// Plays one lot of `graph` from `base` with `input`, the test thread taking part.
pub(crate) fn play(
    me: &mut AttachedThread,
    port: PortId,
    keep: &Keep,
    graph: t3dd_tasks::GraphSlot,
    base: VersionBase,
    input: Box<dyn RunInput>,
) -> Outcome<Back> {
    let started = Instant::now();
    if me
        .run_graph_owned(graph, Band::Frame, base, input, port)
        .is_err()
    {
        return Err("the lot was refused".into());
    }
    loop {
        if let Some(back) = keep.0.pop() {
            return Ok(back);
        }
        let _ = me.pump(NanoDuration(1_000_000));
        if started.elapsed() > LIMIT {
            return Err("the lot never came back".into());
        }
    }
}

/// Makes the lot of `ticks` steps from `first`, with a slot started there.
fn arm(input: &mut dyn RunInput, first: TickIndex, ticks: u32) -> Outcome {
    let lot = lot_in(input)?;
    lot.prepare(LotKind::Step, true);
    lot.plan.first = first;
    lot.plan.ticks = ticks;
    if let Some(slot) = lot.slot.as_mut() {
        slot.restart(first);
    }
    Ok(())
}

/// The lot of a track, in an input.
pub(crate) fn lot_in(input: &mut dyn RunInput) -> Outcome<&mut TrackLot> {
    input
        .as_any_mut()
        .downcast_mut::<TrackLot>()
        .ok_or_else(|| "the input of a lot of steps".into())
}

/// What runs around a lot of a test, off the count: the versions of the settings its node 1
/// applies, made before it, given back after it.
type AroundLot<'a> = dyn FnMut(&mut TrackLot, TickIndex) -> Outcome + 'a;

/// Plays lots of `ticks` steps of `systems` in `world`, with `template`, and asserts that the
/// lots after the first two allocate nothing; `before` runs before each lot, `after` after
/// it, both off the count. The lot comes back.
fn counted_lots(
    world: World,
    template: StepTemplate,
    systems: &[StepSystem],
    before: &mut AroundLot<'_>,
    after: &mut AroundLot<'_>,
) -> Outcome<Box<dyn RunInput>> {
    let (scheduler, mut me, port, keep) = scheduler()?;
    let mut world = world;
    let compiled = template
        .assemble(&StepTarget::of(&world), systems)?
        .compile(&scheduler, None)?;
    let bound = compiled
        .bind(&mut world)
        .map_err(|refused| refused.error.to_string())?;
    let slot = scheduler.reserve_graph_slot()?;
    if scheduler.install_graph(slot, bound).is_err() {
        return Err("the graph was not installed".into());
    }
    let rate = Rate::whole(120);
    let track = TrackId::from_raw(0);
    let ticks = 8;
    // Its plan: the anchor and the step of the rate; `arm` sets its steps before each lot.
    let mut lot = TrackLot::new(
        track,
        world,
        RateAnchor::at_birth(rate),
        SimStep::of_rate(rate),
        8,
    );
    lot.slot = Some(FrameSlot::new(track, 64));
    let mut input: Box<dyn RunInput> = Box::new(lot);
    let mut base = VersionBase(0);
    let mut first = TickIndex(0);
    // Warm: the first lots reserve what they keep; the next allocate nothing.
    for round in 0..4 {
        arm(&mut *input, first, ticks)?;
        before(lot_in(&mut *input)?, first)?;
        let mut back = None;
        let counted = allocation_counter::measure(|| {
            back = Some(play(&mut me, port, &keep, slot, base, input));
        });
        let back = back.ok_or("the lot came back")??;
        assert!(
            matches!(back.outcome, RunOutcome::Done),
            "{:?}",
            back.outcome
        );
        assert_eq!(back.report.steps + 1, ticks);
        base = back.report.version_base_end;
        input = back.input;
        after(lot_in(&mut *input)?, first)?;
        first = TickIndex(first.0 + u64::from(ticks));
        if round >= 2 {
            assert_eq!(counted.count_total, 0, "a lot of steps, round {round}");
        }
    }
    let lot = lot_in(&mut *input)?;
    // Each step closed: the world out of a step, its clock at the last step played.
    assert!(lot.world.step().is_none());
    let clock = *lot.world.resource::<SimClock>()?;
    assert_eq!(clock.tick, TickIndex(first.0 - 1));
    assert_eq!(lot.plan.ticks, 0);
    scheduler.release_graph_slot(slot)?;
    Ok(input)
}

/// Nothing to do around a lot.
fn nothing(_: &mut TrackLot, _: TickIndex) -> Outcome {
    Ok(())
}

#[test]
fn steps_where_nothing_changes_allocate_nothing() -> Outcome {
    let systems = [StepSystem {
        decl: &LOOK,
        presence: None,
    }];
    counted_lots(
        world(1_000)?,
        StepTemplate::ordinary(),
        &systems,
        &mut nothing,
        &mut nothing,
    )?;
    Ok(())
}

/// Serves the marks due at this step, in a family of one step in four.
#[system(module = "frame_test", family = "frame_test_crowd")]
fn crowd(quota: StepQuota<'_>, mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    let mut served = 0;
    marks.for_each_chunk(|view| {
        for &entity in view.entities() {
            served += u32::from(quota.is_due(entity));
        }
    })?;
    quota.served(served);
    Ok(())
}

/// Two passes of a family of sub-steps.
#[system(module = "frame_test", family = "frame_test_solve")]
fn solve(quota: StepQuota<'_>) {
    quota.served(quota.units().min(quota.passes()));
}

/// The families of the tests: one step in four, and two sub-steps.
fn test_families() -> Outcome<Families> {
    let mut families = Families::new();
    families.declare(SystemFamily {
        name: NameKey::new("frame_test_crowd")?,
        cadence: FamilyCadence::OneIn(NonZeroU32::MIN.saturating_add(3)),
        default_budget_permille: 100,
        passes: None,
    })?;
    families.declare(SystemFamily {
        name: NameKey::new("frame_test_solve")?,
        cadence: FamilyCadence::SubSteps(NonZeroU32::MIN.saturating_add(1)),
        default_budget_permille: 100,
        passes: None,
    })?;
    Ok(families)
}

/// The settings of the tests, `frame.family.*`, which make a version per lot.
struct Versions {
    registry: SettingsRegistry,
    batch: SettingsBatch,
    out: VersionOut,
    made: u64,
}

impl Versions {
    fn new() -> Outcome<Self> {
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        builder.add_set(FRAME_MODULE, FrameFamilySettings::DECL)?;
        let (registry, _) = builder.freeze().map_err(|error| error.to_string())?;
        Ok(Self {
            registry,
            batch: SettingsBatch::new(),
            out: VersionOut::new(),
            made: 0,
        })
    }

    /// The copies of the world of `track`.
    fn born(&mut self, world: &mut World, track: TrackId) -> Outcome {
        let copies = self
            .registry
            .track_born(track, Some(NameKey::new("crowd")?), None);
        world.install_settings(copies)?;
        Ok(())
    }

    /// A new value of `frame.family.quota_weight` in the file of the project: the buffer of
    /// `track`.
    fn next(&mut self, track: TrackId) -> Outcome<TrackDelta> {
        self.made += 1;
        let weight = if self.made.is_multiple_of(2) {
            0.25
        } else {
            0.5
        };
        let mut file = ParsedSettingsFile::new(FileOrigin {
            layer: FileLayer::Project,
            path: Box::from("settings/project.toml"),
            content: ContentHash::of(&self.made.to_le_bytes()),
        });
        file.push_value(
            self.registry.decl_index(),
            "frame.family.quota_weight",
            EntryValue::Value(SettingValue::Float(weight)),
            FilePosition { line: 1, column: 1 },
        );
        let prepared = prepare_source(&SourceSnapshot::default(), file);
        self.batch
            .push(self.made, SettingsEntry::SwapSource(Box::new(prepared)));
        let mut version = self
            .registry
            .apply_batch(&mut self.batch, &mut self.out)
            .ok_or("a version")?;
        let delta = version
            .take_delta(PublishTarget::Track(track))
            .ok_or("a buffer for the track")?;
        self.batch.give_back_version(version);
        Ok(delta)
    }
}

#[test]
fn families_and_versions_applied_allocate_nothing() -> Outcome {
    let systems = [
        StepSystem {
            decl: &CROWD,
            presence: None,
        },
        StepSystem {
            decl: &SOLVE,
            presence: None,
        },
    ];
    let track = TrackId::from_raw(0);
    let mut world = world(1_000)?;
    let versions = core::cell::RefCell::new(Versions::new()?);
    versions.borrow_mut().born(&mut world, track)?;
    let template = StepTemplate::ordinary().with_families(test_families()?);
    // Each lot applies a version at its first step, made off the count, and gives the buffer
    // back after it.
    let mut before = |lot: &mut TrackLot, first: TickIndex| -> Outcome {
        let delta = versions.borrow_mut().next(track)?;
        lot.queue.push_settings(delta, first);
        Ok(())
    };
    let mut after = |lot: &mut TrackLot, _: TickIndex| -> Outcome {
        let mut back = 0;
        while let Some(delta) = lot.returns.pop() {
            versions.borrow_mut().batch.give_back(delta);
            back += 1;
        }
        assert_eq!(back, 1, "the version applied goes back");
        Ok(())
    };
    let mut input = counted_lots(world, template, &systems, &mut before, &mut after)?;
    let lot = lot_in(&mut *input)?;
    let steps = lot.world.resource::<FamilySteps>()?;
    // The fourth version, read by node 1.
    assert_eq!(steps.quota_weight(), 0.25);
    assert_eq!(steps.passes("frame_test_solve"), Some(2));
    Ok(())
}

#[test]
fn step_graph_compiles_for_a_reserved_world() -> Outcome {
    let (scheduler, _me, _port, _keep) = scheduler()?;
    let existing = world(0)?;
    let types = existing.types().clone();
    let reserved = WorldId::reserve();
    // Compiled before the world is made: its identity reserved, its types, its mode.
    let target = StepTarget {
        world: reserved.id(),
        types: &types,
        authority: AuthorityCheck::Off,
    };
    let systems = [StepSystem {
        decl: &LOOK,
        presence: None,
    }];
    let compiled = StepTemplate::ordinary()
        .assemble(&target, &systems)?
        .compile(&scheduler, None)?;
    // A world of another identity refuses the graph.
    let mut other = world(0)?;
    let refused = match compiled.bind(&mut other) {
        Ok(_) => return Err("a world of another identity took the graph".into()),
        Err(refused) => refused,
    };
    // The world made then, of the identity reserved, takes it.
    let mut born = World::with_reserved_id(reserved, &types, &test_rules())?;
    if let Err(refused) = refused.step.bind(&mut born) {
        return Err(refused.error.to_string().into());
    }
    Ok(())
}

/// Writes the marks, in a family of two passes.
#[system(module = "frame_test", family = "frame_test_solve")]
fn push(mut marks: Query<'_, &mut Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[test]
fn written_set_holds_only_system_ranks() -> Outcome {
    let systems = [
        StepSystem {
            decl: &LOOK,
            presence: None,
        },
        StepSystem {
            decl: &PUSH,
            presence: None,
        },
    ];
    let probe = world(1)?;
    let graph = StepTemplate::ordinary()
        .with_families(test_families()?)
        .assemble(&StepTarget::of(&probe), &systems)?;
    let count = u32::try_from(graph.spec().nodes.len())?;
    let place = |name: &str, nth: usize| {
        graph
            .spec()
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.name == name)
            .nth(nth)
            .and_then(|(at, _)| u32::try_from(at).ok().map(NodeRank))
    };
    let first_pass = place("frame_test.push", 0).ok_or("the first pass")?;
    let second_pass = place("frame_test.push", 1).ok_or("the second pass")?;
    let written = graph.closing_set();
    // The systems placed, but the second pass, whose writes are those of the first: neither
    // node 1, nor node 10, nor the points of application.
    let look = place("frame_test.look", 0).ok_or("the reader")?;
    assert_eq!(written.len(), 2);
    assert!(written.contains(look));
    assert!(written.contains(first_pass));
    assert!(!written.contains(second_pass));
    assert!(!written.contains(NodeRank(0)));
    assert!(!written.contains(NodeRank(count - 1)));
    let mut ran = NodeSet::for_graph(STEP_GRAPH, count);
    for rank in 0..count {
        ran.insert(NodeRank(rank));
    }
    // A step where a pass writes, or where none does: the summary over the nodes of the
    // template says what the summary over every node that ran says.
    for writer in [None, Some(first_pass), Some(second_pass)] {
        let mut said = Vec::new();
        for set in [written, &ran] {
            let mut world = world(1)?;
            // The same graph, assembled for this world.
            let mine = StepTemplate::ordinary()
                .with_families(test_families()?)
                .assemble(&StepTarget::of(&world), &systems)?;
            world.prepare_systems(STEP_GRAPH, mine.systems())?;
            let start = world.version().0 + 1;
            let step = VersionRange {
                start: WorldVersion(start),
                end: WorldVersion(start + u64::from(count)),
            };
            world.open_step(step)?;
            if let Some(rank) = writer {
                // The version of the node of rank r: the boundary's, before the step, plus r.
                world.enter_node(WorldVersion(start - 1 + u64::from(rank.0)))?;
                let mut state = QueryState::<&mut Mark>::new(world.types())?;
                let since = world.version();
                world
                    .query(&mut state, since)?
                    .for_each(|mut mark| mark.value += 1)?;
            }
            said.push(world.written_in(step, set));
        }
        assert_eq!(said, vec![writer.is_some(); 2], "writer {writer:?}");
    }
    Ok(())
}
