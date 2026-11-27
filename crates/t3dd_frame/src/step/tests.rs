//! The step on the test's thread: a scheduler with no worker of frame, so that every node of
//! the step runs where the allocations are counted (`docs/design/frame.md` §6, C-2).

use core::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::Instant;

use t3dd_base::{NameKey, NanoDuration, Rate, TickIndex, TrackId};
use t3dd_collections::BoundedQueue;
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::query::QueryState;
use t3dd_ecs::{
    AuthorityCheck, Component, ComponentSet, EcsError, Query, ReflectedValues, TypeRegistry, World,
    WorldId, component_set, system,
};
use t3dd_settings::{
    PublishTarget, SettingValue, SettingsBatch, SettingsRegistry, TrackDelta, VersionOut,
};
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, CompletionPort, CoreOccupancy, Count, NodeRank, PortId,
    RunInput, RunOutcome, RunReport, Scheduler, SchedulerConfig, VersionBase,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

/// The facts of the tests, shared with the tests of integration.
#[path = "../../tests/l2_common/facts.rs"]
pub(crate) mod facts;

/// The commands of the tests and the entry of a file of the project, shared with the tests of
/// L3.
#[path = "../../tests/l3_cases/commands.rs"]
pub(crate) mod commands;

use super::template::FRAME_MODULE;
use super::{STEP_GRAPH, STEP_RESOURCES, StepSystem, StepTarget, StepTemplate};
use crate::clock::{RateAnchor, SimClock, SimStep};
use crate::conductor::{LotKind, TrackLot};
use crate::family::{Families, FamilyCadence, FamilySteps, StepQuota, SystemFamily};
use crate::ring::FrameSlot;
use crate::settings::FrameFamilySettings;
use crate::track::DatedQueue;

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

/// A world of the test's types that declares the resources of the step, with `entities`
/// marks.
pub(crate) fn world(entities: u64) -> Outcome<World> {
    let mut types = TypeRegistry::new();
    types.declare(&TEST_TYPES);
    types.declare_resources(&STEP_RESOURCES);
    let types = types.freeze()?;
    let mut world = World::new(&types, &facts::test_rules())?;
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

/// Gives `lot` the dated queue the conductor gives a lot of steps: the queue of the track,
/// reserved at its birth to the room of its list of returns.
fn track_queue(lot: &mut TrackLot) {
    lot.queue = DatedQueue::with_capacity(lot.returns.free());
}

/// Arms `lot` for `ticks` steps from `first`, as the conductor does at a launch.
fn arm(lot: &mut TrackLot, first: TickIndex, ticks: u32) {
    lot.prepare(LotKind::Step, true);
    lot.plan.first = first;
    lot.plan.ticks = ticks;
    if let Some(slot) = lot.slot.as_mut() {
        slot.restart(first);
    }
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
pub(crate) type AroundLot<'a> = dyn FnMut(&mut TrackLot, u32) -> Outcome + 'a;

/// Plays lots of `ticks` steps of `systems` in `world`, with `template`, and asserts that the
/// lots after the first two allocate nothing; `before` runs before each lot, `after` after
/// A test scheduler on the test's thread: the scheduler, the thread attached, the port and
/// what the port keeps.
pub(crate) type TestScheduler = (Scheduler, AttachedThread, PortId, Arc<Keep>);

/// Plays `rounds` lots of `graph` on `input`, the test thread taking part, and asserts that the
/// lots after the first two allocate nothing; `before` runs before each lot and `after` after
/// it, both off the count. The lot comes back. Written once for the lots of steps and of
/// service (amendment 13 point 87).
pub(crate) fn counted_rounds(
    test: &mut TestScheduler,
    graph: t3dd_tasks::BoundGraph,
    mut input: Box<dyn RunInput>,
    rounds: u32,
    before: &mut AroundLot<'_>,
    after: &mut AroundLot<'_>,
) -> Outcome<Box<dyn RunInput>> {
    let (scheduler, me, port, keep) = test;
    let slot = scheduler.reserve_graph_slot()?;
    if scheduler.install_graph(slot, graph).is_err() {
        return Err("the graph was not installed".into());
    }
    let mut base = VersionBase(0);
    for round in 0..rounds {
        before(lot_in(&mut *input)?, round)?;
        let mut back = None;
        let counted = allocation_counter::measure(|| {
            back = Some(play(me, *port, keep, slot, base, input));
        });
        let back = back.ok_or("the lot came back")??;
        assert!(
            matches!(back.outcome, RunOutcome::Done),
            "{:?}",
            back.outcome
        );
        base = back.report.version_base_end;
        input = back.input;
        after(lot_in(&mut *input)?, round)?;
        if round >= 2 {
            assert_eq!(counted.count_total, 0, "a lot, round {round}");
        }
    }
    scheduler.release_graph_slot(slot)?;
    Ok(input)
}

/// Plays lots of `ticks` steps of `systems` in `world`, with `template`, counted as
/// `counted_rounds` does; `before` and `after` are given the lot and the first step of each.
fn counted_lots(
    world: World,
    template: StepTemplate,
    systems: &[StepSystem],
    before: &mut AroundLot<'_>,
    after: &mut AroundLot<'_>,
) -> Outcome<Box<dyn RunInput>> {
    let mut test = scheduler()?;
    let mut world = world;
    let compiled = template
        .assemble(&StepTarget::of(&world), systems)?
        .compile(&test.0, None)?;
    let bound = compiled
        .bind(&mut world)
        .map_err(|refused| refused.error.to_string())?;
    let rate = Rate::whole(120);
    let track = TrackId::from_raw(0);
    let ticks = 8;
    let mut lot = TrackLot::new(
        track,
        world,
        RateAnchor::at_birth(rate),
        SimStep::of_rate(rate),
        8,
    );
    track_queue(&mut lot);
    lot.slot = Some(FrameSlot::new(track, 64));
    let first_of = |round: u32| TickIndex(u64::from(round) * u64::from(ticks));
    let mut armed = |lot: &mut TrackLot, round: u32| -> Outcome {
        arm(lot, first_of(round), ticks);
        before(lot, round)
    };
    let mut played = |lot: &mut TrackLot, round: u32| -> Outcome {
        // Every step of the lot played.
        assert_eq!(lot.plan.ticks, 0);
        assert_eq!(lot.plan.first, first_of(round + 1));
        after(lot, round)
    };
    let rounds = 4;
    let mut input = counted_rounds(
        &mut test,
        bound,
        Box::new(lot),
        rounds,
        &mut armed,
        &mut played,
    )?;
    let lot = lot_in(&mut *input)?;
    // Each step closed: the world out of a step, its clock at the last step played.
    assert!(lot.world.step().is_none());
    let clock = *lot.world.resource::<SimClock>()?;
    assert_eq!(clock.tick, TickIndex(first_of(rounds).0 - 1));
    Ok(input)
}

/// Nothing to do around a lot.
pub(crate) fn nothing(_: &mut TrackLot, _: u32) -> Outcome {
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
        Ok(Self {
            registry: facts::registry_of(&[(FRAME_MODULE.0, FrameFamilySettings::DECL)]),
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
        let entry = commands::project_write(
            self.registry.decl_index(),
            "frame.family.quota_weight",
            SettingValue::Float(weight),
            self.made,
        );
        self.batch.push(self.made, entry);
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
    // Each lot applies a version at its first step, made off the count and put in the mailbox,
    // which node 1 empties into the dated queue in the count; the buffer goes back after it.
    let mut before = |lot: &mut TrackLot, _: u32| -> Outcome {
        let delta = versions.borrow_mut().next(track)?;
        let first = lot.plan.first;
        if lot.mailbox.push(delta, first).is_err() {
            return Err("the mailbox took the buffer".into());
        }
        Ok(())
    };
    let mut after = |lot: &mut TrackLot, _: u32| -> Outcome {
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
    let mut born = World::with_reserved_id(reserved, &types, &facts::test_rules())?;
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

#[test]
fn full_returns_fail_the_boundary() -> Outcome {
    let (scheduler, mut me, port, keep) = scheduler()?;
    let track = TrackId::from_raw(0);
    let mut world = world(1)?;
    let mut versions = Versions::new()?;
    versions.born(&mut world, track)?;
    let systems = [StepSystem {
        decl: &LOOK,
        presence: None,
    }];
    let bound = StepTemplate::ordinary()
        .assemble(&StepTarget::of(&world), &systems)?
        .compile(&scheduler, None)?
        .bind(&mut world)
        .map_err(|refused| refused.error.to_string())?;
    let slot = scheduler.reserve_graph_slot()?;
    if scheduler.install_graph(slot, bound).is_err() {
        return Err("the graph was not installed".into());
    }
    let rate = Rate::whole(120);
    let mut lot = TrackLot::new(
        track,
        world,
        RateAnchor::at_birth(rate),
        SimStep::of_rate(rate),
        8,
    );
    track_queue(&mut lot);
    lot.slot = Some(FrameSlot::new(track, 64));
    arm(&mut lot, TickIndex(0), 1);
    // The list of returns full, and a version due at the step.
    while lot.returns.free() > 0 {
        let delta = versions.next(track)?;
        if lot.returns.push(delta).is_err() {
            return Err("the list of returns took the buffer".into());
        }
    }
    let due = versions.next(track)?;
    if lot.mailbox.push(due, TickIndex(0)).is_err() {
        return Err("the mailbox took the buffer".into());
    }
    let back = play(&mut me, port, &keep, slot, VersionBase(0), Box::new(lot))?;
    // Node 1 fails, never puts the version off; nothing was applied, the step never opened.
    assert!(
        matches!(back.outcome, RunOutcome::Failed { code, .. } if code == super::codes::RETURNS_FULL),
        "{:?}",
        back.outcome
    );
    let mut input = back.input;
    let lot = lot_in(&mut *input)?;
    assert!(lot.world.step().is_none());
    assert_eq!(lot.queue.len(), 1);
    scheduler.release_graph_slot(slot)?;
    Ok(())
}

/// Plays `lots` lots of one step of `bound` on `input` from step `first`, the test thread
/// taking part; the allocations of the last lot, and the input back.
fn play_lots(
    test: &mut TestScheduler,
    slot: t3dd_tasks::GraphSlot,
    mut input: Box<dyn RunInput>,
    first: u64,
    lots: u64,
    before_last: &mut dyn FnMut(&mut TrackLot) -> Outcome,
) -> Outcome<(Box<dyn RunInput>, u64)> {
    let (_, me, port, keep) = test;
    let mut base = VersionBase(0);
    let mut last = 0;
    for lot in 0..lots {
        let at = lot_in(&mut *input)?;
        arm(at, TickIndex(first + lot), 1);
        if lot + 1 == lots {
            before_last(at)?;
        }
        let mut back = None;
        let counted = allocation_counter::measure(|| {
            back = Some(play(me, *port, keep, slot, base, input));
        });
        let back = back.ok_or("the lot came back")??;
        assert!(
            matches!(back.outcome, RunOutcome::Done),
            "{:?}",
            back.outcome
        );
        base = back.report.version_base_end;
        input = back.input;
        last = counted.count_total;
    }
    Ok((input, last))
}

/// A lot of steps of the reader of the marks in a world born in `versions`, its graph installed
/// in a slot of `test`.
fn reader_lot(
    test: &TestScheduler,
    versions: &mut Versions,
) -> Outcome<(t3dd_tasks::GraphSlot, Box<dyn RunInput>)> {
    let track = TrackId::from_raw(0);
    let mut world = world(1)?;
    versions.born(&mut world, track)?;
    let systems = [StepSystem {
        decl: &LOOK,
        presence: None,
    }];
    let bound = StepTemplate::ordinary()
        .assemble(&StepTarget::of(&world), &systems)?
        .compile(&test.0, None)?
        .bind(&mut world)
        .map_err(|refused| refused.error.to_string())?;
    let slot = test.0.reserve_graph_slot()?;
    if test.0.install_graph(slot, bound).is_err() {
        return Err("the graph was not installed".into());
    }
    let rate = Rate::whole(120);
    let mut lot = TrackLot::new(
        track,
        world,
        RateAnchor::at_birth(rate),
        SimStep::of_rate(rate),
        8,
    );
    track_queue(&mut lot);
    lot.slot = Some(FrameSlot::new(track, 64));
    Ok((slot, Box::new(lot)))
}

#[test]
fn first_version_of_a_track_allocates_nothing() -> Outcome {
    let mut test = scheduler()?;
    let mut versions = Versions::new()?;
    let track = TrackId::from_raw(0);
    let (slot, input) = reader_lot(&test, &mut versions)?;
    // Two lots warm the scheduler; the third meets the first version the track receives, in
    // its mailbox, which node 1 moves to the dated queue and applies: nothing allocated.
    let delta = std::cell::RefCell::new(Some(versions.next(track)?));
    let mut deposit = |lot: &mut TrackLot| -> Outcome {
        let delta = delta.borrow_mut().take().ok_or("one version")?;
        let first = lot.plan.first;
        if lot.mailbox.push(delta, first).is_err() {
            return Err("the mailbox took the buffer".into());
        }
        Ok(())
    };
    let (mut input, counted) = play_lots(&mut test, slot, input, 0, 3, &mut deposit)?;
    assert_eq!(counted, 0, "the first version of a track");
    let lot = lot_in(&mut *input)?;
    assert_eq!(lot.returns.len(), 1, "the version was applied");
    test.0.release_graph_slot(slot)?;
    Ok(())
}

#[test]
fn full_dated_queue_leaves_the_rest_in_the_mailbox() -> Outcome {
    let mut test = scheduler()?;
    let mut versions = Versions::new()?;
    let track = TrackId::from_raw(0);
    let (slot, mut input) = reader_lot(&test, &mut versions)?;
    // The dated queue full of versions for a later step, and one more version, due now, in
    // the mailbox.
    let later = TickIndex(1_000);
    let lot = lot_in(&mut *input)?;
    while lot.queue.free() > 0 {
        lot.queue.push_settings(versions.next(track)?, later);
    }
    let held = lot.queue.len();
    let due = versions.next(track)?;
    if lot.mailbox.push(due, TickIndex(0)).is_err() {
        return Err("the mailbox took the buffer".into());
    }
    let (mut input, _) = play_lots(&mut test, slot, input, 0, 1, &mut |_| Ok(()))?;
    // The queue never grew: the version waits in the mailbox for the next lot, nothing applied.
    let lot = lot_in(&mut *input)?;
    assert_eq!(lot.queue.len(), held);
    assert_eq!(lot.queue.free(), 0);
    assert_eq!(lot.mailbox.len(), 1);
    assert_eq!(lot.returns.len(), 0);
    test.0.release_graph_slot(slot)?;
    Ok(())
}
