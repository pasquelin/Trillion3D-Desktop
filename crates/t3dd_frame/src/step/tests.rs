//! The step on the test's thread: a scheduler with no worker of frame, so that every node of
//! the step runs where the allocations are counted (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §6, C-2).

use core::num::{NonZeroU32, NonZeroUsize};
use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use t3dd_base::test_support::{TEST_WAIT_LIMIT, allocations_of, name_key};
use t3dd_base::{
    HostKind, HostProfile, HostSet, KnownModule, ModuleName, MonotonicClock, Rate, TickIndex,
    TrackId,
};
use t3dd_command::{CallRequest, CallSource, CallTicket};
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::query::QueryState;
use t3dd_ecs::{
    AuthorityCheck, Component, ComponentSet, EcsError, Query, ReflectedValues, TypeRegistry, World,
    WorldId, component_set, system,
};
use t3dd_settings::{
    DeclaredKey, PublishTarget, SettingValue, SettingsBatch, SettingsBuilder, SettingsPublisher,
    SettingsRegistry, TrackDelta, VersionOut,
};
use t3dd_tasks::test_support::start_without_workers;
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, CompletionPort, CoreOccupancy, NativeThreads, NodeRank,
    PortId, RunInput, RunOutcome, Scheduler, VersionBase,
};
use t3dd_topology::CpuTopology;

/// The facts of the tests, shared with the tests of integration.
#[path = "../../tests/l2_common/facts.rs"]
pub(crate) mod facts;

/// The settings of the tests and their registry, shared with the tests of integration: how the
/// commands of the boundary of the tests read a setting of a world, and the registry the tests
/// of the publication make versions with.
#[expect(
    dead_code,
    reason = "the settings of the tests of the conductor, shared whole: the tests of the crate read a setting of a world and use the registry only"
)]
#[path = "../../tests/l2_common/settings.rs"]
pub(crate) mod settings;

use settings::{as_u32, world_value};

/// What the tests of the trim share with the tests of integration: entities of one store,
/// chunks emptied, the account of the lanes of the slots.
#[path = "../../tests/l2_common/trim.rs"]
pub(crate) mod trim;

/// The commands of the tests and the entry of a file of the project, shared with the tests of
/// L3.
#[path = "../../tests/l3_cases/commands.rs"]
pub(crate) mod commands;

/// The commands of the boundary of the tests, shared with the tests of L3b.
#[expect(
    dead_code,
    reason = "the commands of the boundary of the tests, shared whole: these tests spend the budget at every boundary, and never read it spent by its value (`read_spent`)"
)]
#[path = "../../tests/l3b_cases/tally.rs"]
pub(crate) mod tally;

use super::template::FRAME_MODULE;
use super::{
    BoundaryCommands, BoundarySettingsReader, STEP_GRAPH, STEP_RESOURCES, StepSystem, StepTarget,
    StepTemplate,
};
use crate::clock::{RateAnchor, SimClock, SimStep};
use crate::conductor::{LotKind, TrackLot};
use crate::family::{Families, FamilyCadence, FamilyPasses, FamilyReads, FamilySteps, StepQuota};
use crate::ring::FrameSlot;
use crate::settings::{FrameFamilyBudgets, FrameFamilySettings};
use crate::test_support::declare_test_family;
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

pub(crate) use t3dd_tasks::test_support::{Back, KeptRuns as Keep};

use t3dd_base::test_support::Outcome;

/// A test scheduler on the test's thread: the scheduler, the thread attached, the port and
/// what the port keeps.
pub(crate) type TestScheduler = (Scheduler, AttachedThread, PortId, Arc<Keep>);

/// A scheduler whose test thread does all the work of frame.
pub(crate) fn scheduler() -> Outcome<TestScheduler> {
    // No worker starts, the test thread does the work.
    let scheduler =
        start_without_workers(&CpuTopology::given_one_level(8)?, Box::new(NativeThreads))?;
    let me = scheduler
        .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
    let keep = Arc::new(Keep::new(NonZeroUsize::MIN.saturating_add(3)));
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
    Ok(t3dd_tasks::test_support::played_lot(
        me,
        (port, keep),
        (graph, Band::Frame, base),
        input,
        TEST_WAIT_LIMIT,
    )?)
}

/// The lot of steps of the track of the tests in `world`, at 120 steps a second, with a slot,
/// and the dated queue the conductor gives a lot of steps: the queue of the track, reserved at
/// its birth to the room of its list of returns.
pub(crate) fn step_lot(world: World) -> TrackLot {
    let rate = Rate::whole(120);
    let track = TrackId::MAIN;
    let mut lot = TrackLot::new(
        track,
        world,
        crate::step::TrackBoundary::new(crate::conductor::FrameSettings::default().track_clock),
        RateAnchor::at_birth(rate),
        SimStep::of_rate(rate),
        8,
    );
    lot.queue = DatedQueue::with_capacity(lot.returns.free());
    lot.slot = Some(FrameSlot::new(track, 64));
    lot
}

/// Arms `lot` for `ticks` steps from `first`, as the conductor does at a launch.
pub(crate) fn arm(lot: &mut TrackLot, first: TickIndex, ticks: u32) {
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

/// Plays `rounds` lots of `graph` on `input`, the test thread taking part, and asserts that the
/// lots after the first two allocate nothing; `before` runs before each lot and `after` after
/// it, both off the count. Each lot runs to its end (`RunOutcome::Done`). The lot comes back.
/// Written once for the lots of steps and of service.
pub(crate) fn counted_rounds(
    test: &mut TestScheduler,
    graph: t3dd_tasks::BoundGraph,
    input: Box<dyn RunInput>,
    rounds: u32,
    before: &mut AroundLot<'_>,
    after: &mut AroundLot<'_>,
) -> Outcome<Box<dyn RunInput>> {
    counted_rounds_ending(test, graph, input, rounds, before, after, |outcome| {
        matches!(outcome, RunOutcome::Done)
    })
}

/// `counted_rounds`, each lot ending as `ends` says.
fn counted_rounds_ending(
    test: &mut TestScheduler,
    graph: t3dd_tasks::BoundGraph,
    mut input: Box<dyn RunInput>,
    rounds: u32,
    before: &mut AroundLot<'_>,
    after: &mut AroundLot<'_>,
    ends: fn(&RunOutcome) -> bool,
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
        let counted = allocations_of!(|| {
            back = Some(play(me, *port, keep, slot, base, input));
        });
        let back = back.ok_or("the lot came back")??;
        assert!(ends(&back.outcome), "{:?}", back.outcome);
        base = back.report.version_base_end;
        input = back.input;
        after(lot_in(&mut *input)?, round)?;
        if round >= 2 {
            assert_eq!(counted, 0, "a lot, round {round}");
        }
    }
    scheduler.release_graph_slot(slot)?;
    Ok(input)
}

/// Fixed (test): the steps of a lot of `counted_lots`, enough for the steps of the families of
/// several steps the tests place to come round within a lot.
const STEPS_OF_A_LOT: u32 = 8;

/// Plays lots of `STEPS_OF_A_LOT` steps of `systems` in `world`, with `template`, counted as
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
    let ticks = STEPS_OF_A_LOT;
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
        Box::new(step_lot(world)),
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
    let systems = [&LOOK].map(StepSystem::core);
    counted_lots(
        world(1_000)?,
        StepTemplate::ordinary(),
        &systems,
        &mut nothing,
        &mut nothing,
    )?;
    Ok(())
}

#[test]
fn each_step_closes_under_its_own_clock() -> Outcome {
    // Lots of `STEPS_OF_A_LOT` steps: each step the slot of its lot holds is closed under the clock
    // of that step, the first of the lot as the others, never under the clock of a step before.
    let systems = [&LOOK].map(StepSystem::core);
    let mut closed = |lot: &mut TrackLot, round: u32| -> Outcome {
        let anchor = lot.plan.anchor;
        let slot = lot.slot.as_ref().ok_or("the slot of the lot")?;
        let clocks: Vec<SimClock> = slot.step_index().iter().map(|step| step.clock).collect();
        let steps = u64::from(STEPS_OF_A_LOT);
        let first = u64::from(round) * steps;
        let expected: Vec<SimClock> = (first..first + steps)
            .map(|tick| SimClock::of_tick(anchor, TickIndex(tick)))
            .collect();
        assert_eq!(clocks, expected, "round {round}");
        Ok(())
    };
    counted_lots(
        world(1)?,
        StepTemplate::ordinary(),
        &systems,
        &mut nothing,
        &mut closed,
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
    families_with(None)
}

/// The families of the tests, the passes of the family of sub-steps read by `solve_passes`.
fn families_with(solve_passes: Option<FamilyPasses>) -> Outcome<Families> {
    let mut families = Families::new();
    for (name, cadence, passes) in [
        (
            "frame_test_crowd",
            FamilyCadence::OneIn(NonZeroU32::MIN.saturating_add(3)),
            None,
        ),
        (
            "frame_test_solve",
            FamilyCadence::SubSteps(NonZeroU32::MIN.saturating_add(1)),
            solve_passes,
        ),
    ] {
        declare_test_family(
            &mut families,
            ModuleName("frame_test"),
            name_key(name),
            cadence,
            passes,
        )?;
    }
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
        Ok(Self::of(facts::registry_of(&[(
            FRAME_MODULE.0,
            FrameFamilySettings::DECL,
        )])))
    }

    /// The versions of `registry`.
    fn of(registry: SettingsRegistry) -> Self {
        Self {
            registry,
            batch: SettingsBatch::new(),
            out: VersionOut::new(),
            made: 0,
        }
    }

    /// The copies of the world of `track`.
    fn born(&mut self, world: &mut World, track: TrackId) -> Outcome {
        let copies = settings::born(&mut self.registry, track, "crowd");
        world.install_settings(copies, self.registry.decl_index())?;
        Ok(())
    }

    /// A new value of `frame.family.quota_weight` in the file of the project: the buffer of
    /// `track`.
    fn next(&mut self, track: TrackId) -> Outcome<TrackDelta> {
        let weight = if (self.made + 1).is_multiple_of(2) {
            0.25
        } else {
            0.5
        };
        self.write(
            track,
            FrameFamilySettings::QUOTA_WEIGHT_NAME,
            SettingValue::Float(weight),
        )
    }

    /// `value` written to `name` in the file of the project: the buffer of `track`.
    fn write(&mut self, track: TrackId, name: &str, value: SettingValue) -> Outcome<TrackDelta> {
        self.made += 1;
        let entry = commands::project_write(self.registry.decl_index(), name, value, self.made);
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
    let systems = [&CROWD, &SOLVE].map(StepSystem::core);
    let track = TrackId::MAIN;
    let mut world = world(1_000)?;
    let versions = core::cell::RefCell::new(Versions::new()?);
    versions.borrow_mut().born(&mut world, track)?;
    let template = StepTemplate::ordinary().with_families(test_families()?);
    // The history of the steps and of the quotas of the track, with its hours: node 1 writes a
    // quota when it changes, in the count.
    let quotas = std::sync::Arc::new(crate::history::HistoryPost::new());
    let room = core::num::NonZeroUsize::new(64).ok_or("a room")?;
    // Each lot applies a version at its first step, made off the count and put in the mailbox,
    // which node 1 empties into the dated queue in the count; the buffer goes back after it.
    let mut before = |lot: &mut TrackLot, _: u32| -> Outcome {
        if lot.history.is_none() {
            let mut history = crate::history::StepHistory::new(
                room,
                std::sync::Arc::new(crate::history::HistoryPost::new()),
                MonotonicClock::start(),
                true,
            );
            history.with_quotas(crate::history::QuotaHistory::new(
                room,
                2,
                std::sync::Arc::clone(&quotas),
            ));
            lot.history = Some(history);
        }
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
    let mut written = 0;
    let _ = quotas.read(Some(0), 1_000, |_, _| written += 1);
    assert!(written > 0, "the quotas were written");
    Ok(())
}

/// The rows of the world of the tally of the tests of the boundary.
const TALLY_ROWS: u32 = 1_000;

/// A world of the tally of the tests of the boundary, with its rows, which declares the
/// resources of the step.
fn tally_world() -> Outcome<World> {
    let types = tally::tally_registry().freeze()?;
    let mut world = World::new(&types, &facts::test_rules())?;
    world.insert_resource(tally::Tally::default())?;
    for value in 0..TALLY_ROWS {
        world.create_now(&mut ReflectedValues(&[(
            tally::Row::DECL,
            &tally::Row { value },
        )]))?;
    }
    Ok(world)
}

/// The budget and the bounds of the tally, the budget without limit: node 2 plays the reads
/// of a step whatever the hour, the load of the machine left out.
fn unlimited_boundary(
    world: &World,
    rate: Rate,
) -> (t3dd_command::BoundaryBudget, t3dd_command::PlayLimits) {
    let (budget, limits) = (tally::TALLY_READER.read)(world, rate);
    (
        t3dd_command::BoundaryBudget {
            budget_permille: 0,
            ..budget
        },
        limits,
    )
}

/// The budget and the bounds of the tally, the budget spent as soon as a boundary begins: a
/// call after the first waits for the next boundary, and node 2 begins one read a step, whatever
/// the hour.
fn spent_boundary(
    world: &World,
    rate: Rate,
) -> (t3dd_command::BoundaryBudget, t3dd_command::PlayLimits) {
    let (budget, limits) = (tally::TALLY_READER.read)(world, rate);
    (tally::spent(budget), limits)
}

/// The steps ahead of the first step of a lot a game action of the tests is dated for: played
/// within the lot.
const ACTION_LEAD: u64 = 1;

/// A call of the tests of the boundary: the command, its arguments, and for a game action the
/// steps ahead of the first step of the lot it is dated for.
type TallyCall = (&'static str, &'static str, Option<u64>);

/// Plays lots of the systems of the tally that send, in a world of the tally with player 0, their
/// boundary read by `read`, counted as `counted_lots` does: the table opened before the first lot;
/// `calls` made before each lot, their envelopes made at the gate, off the count; the answers taken
/// back after it, as many as `answered` accepts, given their count and the round. No hook of the
/// boundary: a game action played calls none. The lot comes back.
fn tally_lots(
    read: fn(&World, Rate) -> (t3dd_command::BoundaryBudget, t3dd_command::PlayLimits),
    calls: &[TallyCall],
    answered: &dyn Fn(u32, u32) -> bool,
) -> Outcome<Box<dyn RunInput>> {
    let registry = Arc::new(tally::tally_commands());
    let reader = crate::step::BoundarySettingsReader {
        read,
        ..tally::TALLY_READER
    };
    let template = StepTemplate::ordinary().with_commands(Arc::clone(&registry), reader);
    let systems = [&tally::SEND, &tally::SEND_TOO, &tally::SEND_BY_BLOCKS].map(StepSystem::core);
    let mut world = tally_world()?;
    let (_, limits) = (tally::TALLY_READER.read)(&world, Rate::whole(120));
    let mut players = t3dd_command::PlayerTable::new(&limits).map_err(|error| error.0)?;
    players.add(true).ok_or("player 0")?;
    world.insert_resource(players)?;
    let source = core::cell::RefCell::new(CallSource::interface(9));
    let mut before = |lot: &mut TrackLot, round: u32| -> Outcome {
        if round == 0 {
            let (track, rate) = (lot.track(), lot.plan.anchor.rate);
            lot.boundary.open(track, &mut lot.world, rate)?;
        }
        assert!(lot.boundary.hook.is_none());
        for &(name, args, lead) in calls {
            let at =
                lead.map(|lead| t3dd_command::DateTarget::Tick(TickIndex(lot.plan.first.0 + lead)));
            let request = CallRequest {
                track: Some(lot.track()),
                at,
                ..CallRequest::json(name, args)
            };
            if !matches!(
                registry.call(&mut source.borrow_mut(), request),
                CallTicket::Queued(_)
            ) {
                return Err("a call queued for the boundary".into());
            }
        }
        Ok(())
    };
    let mut after = |_: &mut TrackLot, round: u32| -> Outcome {
        let mut count = 0;
        while registry.take_outbound().is_some() {
            count += 1;
        }
        assert!(answered(count, round), "{count} answered, round {round}");
        Ok(())
    };
    counted_lots(world, template, &systems, &mut before, &mut after)
}

#[test]
fn boundary_steps_allocate_nothing() -> Outcome {
    // A call of a surface, a read, and a game action dated for a step of the lot.
    let calls: [TallyCall; 3] = [
        ("tally.digit.add", r#"{"digit": 3}"#, None),
        ("tally.total.get", "{}", None),
        ("tally.action.run", r#"{"digit": 7}"#, Some(ACTION_LEAD)),
    ];
    let mut input = tally_lots(unlimited_boundary, &calls, &|count, _| count == 3)?;
    let lot = lot_in(&mut *input)?;
    // Each step played the two digits the system sent at the step before.
    assert!(lot.world.resource::<tally::Tally>()?.digits > 0);
    Ok(())
}

/// A press, as a sampler of the inputs hands it.
struct Press(t3dd_command::CommandId, t3dd_command::InputPress);

impl t3dd_command::PlayArgs for Press {
    fn command(&self) -> t3dd_command::CommandId {
        self.0
    }

    fn as_any(&self) -> &dyn core::any::Any {
        &self.1
    }
}

/// A sampler that presses once a step.
struct Pressing(t3dd_command::CommandId);

impl crate::input::BoundarySampler for Pressing {
    fn sample(
        &mut self,
        _: crate::input::BoundaryAt,
        sink: &mut dyn t3dd_command::PlayActionSink,
    ) -> crate::input::SampleReport {
        let press = Press(self.0, t3dd_command::InputPress { down: true });
        let written = sink
            .push(self.0, t3dd_command::SourceId::live(1), &press)
            .is_ok();
        crate::input::SampleReport {
            written: u32::from(written),
            refused: u32::from(!written),
        }
    }
}

#[test]
fn sampled_steps_allocate_nothing() -> Outcome {
    let registry = Arc::new(tally::tally_commands());
    let command = registry.find("tally.press.run").ok_or("the press")?;
    let reader = BoundarySettingsReader {
        read: unlimited_boundary,
        ..tally::TALLY_READER
    };
    let template = StepTemplate::ordinary().with_commands(Arc::clone(&registry), reader);
    let mut world = tally_world()?;
    let (_, limits) = (tally::TALLY_READER.read)(&world, Rate::whole(120));
    let mut players = t3dd_command::PlayerTable::new(&limits).map_err(|error| error.0)?;
    players.add(true).ok_or("player 0")?;
    world.insert_resource(players)?;
    let mut before = |lot: &mut TrackLot, round: u32| -> Outcome {
        if round == 0 {
            let (track, rate) = (lot.track(), lot.plan.anchor.rate);
            // Placed before the table opens: the opening makes its reserve.
            lot.boundary.set_sampler(Some(Box::new(Pressing(command))));
            lot.boundary.open(track, &mut lot.world, rate)?;
        }
        Ok(())
    };
    let mut after = |lot: &mut TrackLot, _: u32| -> Outcome {
        let last = lot.boundary.last_sample().ok_or("a sampling")?;
        assert_eq!((last.written, last.refused), (1, 0));
        assert!(registry.take_outbound().is_none(), "nobody waits");
        Ok(())
    };
    let mut input = counted_lots(world, template, &[], &mut before, &mut after)?;
    let lot = lot_in(&mut *input)?;
    assert!(lot.world.resource::<tally::Tally>()?.digits > 0);
    Ok(())
}

/// Fixed (test): more reads a lot than the steps of a lot of `counted_lots`, each step
/// beginning one read past its deadline: some are left in the table.
const READS_PAST_A_LOT: usize = STEPS_OF_A_LOT as usize + 1;

#[test]
fn boundary_steps_cut_by_the_budget_allocate_nothing() -> Outcome {
    // Two calls of a surface and more reads than the steps of a lot: the budget spent, the
    // second call waits for the next boundary, node 2 begins one read a step past its deadline,
    // and the others are left in the table.
    let mut calls: Vec<TallyCall> = vec![
        ("tally.digit.add", r#"{"digit": 3}"#, None),
        ("tally.digit.add", r#"{"digit": 4}"#, None),
    ];
    let applied = u32::try_from(calls.len())?;
    calls.extend([("tally.total.get", "{}", None); READS_PAST_A_LOT]);
    // Each call applied answers, one a step; each step whose node 2 finds a read in the table
    // begins one, answered at once. In the first lot the reads, queued behind the calls, reach
    // the table only once the calls are applied, one step each; from the second on, the reads
    // left by the lot before wait there from its first step.
    let answered = |count: u32, round: u32| {
        let reads_begun = if round == 0 {
            STEPS_OF_A_LOT - applied
        } else {
            STEPS_OF_A_LOT
        };
        count == applied + reads_begun
    };
    let mut input = tally_lots(spent_boundary, &calls, &answered)?;
    let lot = lot_in(&mut *input)?;
    let left = lot
        .world
        .resource::<t3dd_command::BoundaryReads>()?
        .pending_len();
    assert!(left > 0, "the reads left by the budget");
    Ok(())
}

/// The modules a registry of the commands of the tally and of `frame.*` knows.
static CONTROL_DIRECTORY: &[KnownModule] = &[
    KnownModule {
        name: ModuleName("tally"),
        extra_domains: &[],
        hosts: HostSet::ALL,
    },
    KnownModule {
        name: FRAME_MODULE,
        extra_domains: &[],
        hosts: HostSet::ALL,
    },
];

/// Fixed (test): the lots without a step of `held_steps_allocate_nothing`, each giving the end
/// of the `frame.step` held by the lot before and holding the next.
const HELD_STEP_LOTS: u32 = 6;

/// Node 1 of a lot without a step, as the conductor launches one for the end of a
/// `frame.step`, allocates nothing: the end of the call held by the lot before goes out
/// (`TrackCommands::answer_held`), and the next `frame.step` is held, handed over to a spare
/// envelope the gate made off the frame. The conductor's part — the order taken, the end
/// posted — is played by the test, off the count.
#[test]
fn held_steps_allocate_nothing() -> Outcome {
    use crate::commands::{ControlFinish, ControlState, ControlView, MemberSteps, stepped};
    let registry = Arc::new(commands::commands_on(
        None,
        CONTROL_DIRECTORY,
        &[&tally::calls::SET, &crate::commands::FRAME_SET],
    ));
    let template =
        StepTemplate::ordinary().with_commands(Arc::clone(&registry), tally::TALLY_READER);
    let mut world = tally_world()?;
    let mut test = scheduler()?;
    let compiled = template
        .assemble(&StepTarget::of(&world), &[])?
        .compile(&test.0, None)?;
    let bound = compiled
        .bind(&mut world)
        .map_err(|refused| refused.error.to_string())?;
    let mut source = CallSource::interface(9);
    // The track is paused at this step, which no lot opens.
    let at = TickIndex(0);
    let mut before = |lot: &mut TrackLot, round: u32| -> Outcome {
        arm(lot, at, 0);
        if round == 0 {
            let (track, rate) = (lot.track(), lot.plan.anchor.rate);
            lot.boundary.open(track, &mut lot.world, rate)?;
        }
        lot.control.set_view(ControlView {
            state: ControlState::Paused { at },
            grouped: false,
            idle_check: false,
            refused: None,
            served: false,
        });
        let request = CallRequest {
            track: Some(lot.track()),
            ..CallRequest::json("frame.step", r#"{"steps": 1}"#)
        };
        if !matches!(registry.call(&mut source, request), CallTicket::Queued(_)) {
            return Err("a frame.step queued for the boundary".into());
        }
        Ok(())
    };
    let mut after = |lot: &mut TrackLot, round: u32| -> Outcome {
        // The conductor's part: the order of the step taken, its end posted for the next lot.
        let order = lot
            .control
            .take_order()
            .ok_or("the order of the frame.step")?;
        let held = order.held.ok_or("the receipt of the frame.step")?;
        let posted = lot.control.post(ControlFinish {
            held,
            end: stepped(at, TickIndex(at.0 + 1), false, MemberSteps::default()),
        });
        assert!(posted, "the end of the frame.step posted");
        let mut statuses = Vec::new();
        while let Some(answer) = registry.take_outbound() {
            statuses.push(answer.status);
        }
        // The `pending` of the call held now, after the end of the one held before.
        let expected: &[t3dd_command::Status] = if round == 0 {
            &[t3dd_command::Status::Pending]
        } else {
            &[t3dd_command::Status::Done, t3dd_command::Status::Pending]
        };
        assert_eq!(statuses, expected, "round {round}");
        Ok(())
    };
    // The order of control cuts each lot at its boundary.
    counted_rounds_ending(
        &mut test,
        bound,
        Box::new(step_lot(world)),
        HELD_STEP_LOTS,
        &mut before,
        &mut after,
        |outcome| {
            matches!(
                outcome,
                RunOutcome::Ended {
                    node: "frame.step.boundary",
                    ..
                }
            )
        },
    )?;
    Ok(())
}

/// A pause and a resume played by a lot without a step say it to the registry before their
/// answers go out: the step a replay gives its lines at (`ScriptRun::step_now`), once each is
/// answered and before any step opens. Fault posed: the resume not said → the line recorded one
/// step after it is given before the step the resume lets play.
#[test]
fn a_pause_and_a_resume_say_the_step_of_the_lines_of_a_replay() -> Outcome {
    use crate::commands::{ControlState, ControlView};
    use t3dd_command::{Grants, Script, ScriptRun};
    for (name, given_at) in [("frame.pause", 1), ("frame.resume", 0)] {
        let registry = Arc::new(commands::commands_on(
            None,
            CONTROL_DIRECTORY,
            &[&tally::calls::SET, &crate::commands::FRAME_SET],
        ));
        let template =
            StepTemplate::ordinary().with_commands(Arc::clone(&registry), tally::TALLY_READER);
        let mut world = tally_world()?;
        let mut test = scheduler()?;
        let compiled = template
            .assemble(&StepTarget::of(&world), &[])?
            .compile(&test.0, None)?;
        let bound = compiled
            .bind(&mut world)
            .map_err(|refused| refused.error.to_string())?;
        let script = format!(
            r#"{{"format":"t3dd.script.v1","api_level":0,"catalog":"","modules":[],"seed":"000000000000002a","next":0}}
{{"call":"{name}","args":{{}},"track":0,"tick":0}}
{{"call":"frame.pause","args":{{}},"track":0,"tick":1}}"#
        );
        let script = Script::parse(&script).map_err(|said| said.to_string())?;
        let run = core::cell::RefCell::new(ScriptRun::new(
            script,
            1,
            Grants::interface().grant_all(),
            true,
        ));
        // The track stands paused at this step, which no lot opens.
        let at = TickIndex(0);
        let mut before = |lot: &mut TrackLot, _round: u32| -> Outcome {
            arm(lot, at, 0);
            let (track, rate) = (lot.track(), lot.plan.anchor.rate);
            assert_eq!(track, TrackId::MAIN);
            lot.boundary.open(track, &mut lot.world, rate)?;
            lot.control.set_view(ControlView {
                state: ControlState::Paused { at },
                grouped: false,
                idle_check: false,
                refused: None,
                served: false,
            });
            registry.track_paused_at(track, at);
            let mut run = run.borrow_mut();
            let now = run.step_now(&registry);
            assert!(run.submit_due(&registry, now).is_none());
            assert!(run.answers_awaited(), "{name} given");
            Ok(())
        };
        let mut after = |_lot: &mut TrackLot, _round: u32| -> Outcome {
            let mut run = run.borrow_mut();
            while let Some(answer) = registry.take_outbound() {
                run.collect(&registry, &answer);
            }
            assert!(!run.answers_awaited(), "{name} answered");
            assert!(run.stopped().is_none(), "{name}: {:?}", run.stopped());
            assert_eq!(run.step_now(&registry), TickIndex(given_at), "{name}");
            Ok(())
        };
        counted_rounds_ending(
            &mut test,
            bound,
            Box::new(step_lot(world)),
            1,
            &mut before,
            &mut after,
            |outcome| matches!(outcome, RunOutcome::Ended { .. }),
        )?;
    }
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
        settings: None,
    };
    let systems = [&LOOK].map(StepSystem::core);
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
    let systems = [&LOOK, &PUSH].map(StepSystem::core);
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
    // The systems placed — the propagation of the placement, which every world brings, among
    // them —, but the second pass, whose writes are those of the first: neither node 1, nor
    // node 10, nor the points of application.
    let look = place("frame_test.look", 0).ok_or("the reader")?;
    let propagation = place(t3dd_ecs::spatial::PROPAGATE.name, 0).ok_or("the propagation")?;
    assert_eq!(written.len(), 3);
    assert!(written.contains(propagation));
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
            world.open_step(step, step_time(0))?;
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
    let track = TrackId::MAIN;
    let mut versions = Versions::new()?;
    let (bound, mut lot) = reader_lot(&scheduler, &mut versions)?;
    let slot = scheduler.reserve_graph_slot()?;
    if scheduler.install_graph(slot, bound).is_err() {
        return Err("the graph was not installed".into());
    }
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

/// Fixed (test): the duration of a variable step a replay gives, and the one the track computed.
const REPLAYED_NS: u64 = 7_000_000;
const COMPUTED_NS: u64 = 1_000_000;

/// The reader lot with `values` given to its world, the graph installed in `scheduler`.
fn replayed_lot(
    test: &TestScheduler,
    versions: &mut Versions,
    values: &[(u64, crate::track::StepValue)],
) -> Outcome<(t3dd_tasks::GraphSlot, TrackLot)> {
    let (bound, mut lot) = reader_lot(&test.0, versions)?;
    let slot = test.0.reserve_graph_slot()?;
    if test.0.install_graph(slot, bound).is_err() {
        return Err("the graph was not installed".into());
    }
    let mut replayed = crate::track::ReplayedValues::with_capacity(values.len().max(1));
    for &(at, value) in values {
        if replayed.push(TickIndex(at), value).is_err() {
            return Err("the values have room".into());
        }
    }
    lot.world.insert_resource(replayed)?;
    Ok((slot, lot))
}

/// Arms `lot` for `ticks` steps from `first`, at a variable step of `COMPUTED_NS`.
fn arm_variable(lot: &mut TrackLot, first: u64, ticks: u32) {
    arm(lot, TickIndex(first), ticks);
    lot.plan.variable_ns = Some(COMPUTED_NS);
}

#[test]
fn replayed_duration_waits_for_the_lot_that_opens_its_step() -> Outcome {
    let mut test = scheduler()?;
    let mut versions = Versions::new()?;
    let duration = crate::track::StepValue::Duration(REPLAYED_NS);
    let (slot, mut lot) = replayed_lot(&test, &mut versions, &[(0, duration)])?;
    // A lot without a step at step 0: the duration of step 0 waits, never dropped.
    arm_variable(&mut lot, 0, 0);
    let (_, me, port, keep) = &mut test;
    let back = play(me, *port, keep, slot, VersionBase(0), Box::new(lot))?;
    let base = back.report.version_base_end;
    let mut input = back.input;
    let lot = lot_in(&mut *input)?;
    // The lot that opens step 0 plays it for the duration the replay gave.
    arm_variable(lot, 0, 1);
    let back = play(me, *port, keep, slot, base, input)?;
    assert!(
        matches!(back.outcome, RunOutcome::Done),
        "{:?}",
        back.outcome
    );
    let mut input = back.input;
    let lot = lot_in(&mut *input)?;
    assert_eq!(lot.plan.variable_ns, Some(REPLAYED_NS));
    test.0.release_graph_slot(slot)?;
    Ok(())
}

#[test]
fn replayed_duration_applies_with_a_full_queue_and_only_at_its_step() -> Outcome {
    let mut test = scheduler()?;
    let mut versions = Versions::new()?;
    let track = TrackId::MAIN;
    let duration = crate::track::StepValue::Duration(REPLAYED_NS);
    let (slot, mut lot) = replayed_lot(&test, &mut versions, &[(0, duration)])?;
    // The dated queue full of versions for a later step: no room left for the values.
    while lot.queue.free() > 0 {
        lot.queue
            .push_settings(versions.next(track)?, TickIndex(100));
    }
    arm_variable(&mut lot, 0, 1);
    let (_, me, port, keep) = &mut test;
    let back = play(me, *port, keep, slot, VersionBase(0), Box::new(lot))?;
    let base = back.report.version_base_end;
    let mut input = back.input;
    let lot = lot_in(&mut *input)?;
    // Step 0 played for the duration of the replay, the queue full or not.
    assert_eq!(lot.plan.variable_ns, Some(REPLAYED_NS));
    // A value dated at step 0 given late, at step 1: it never fixes step 1.
    let late = crate::track::StepValue::Duration(2 * REPLAYED_NS);
    if lot
        .world
        .resource_mut::<crate::track::ReplayedValues>()?
        .push(TickIndex(0), late)
        .is_err()
    {
        return Err("the values have room".into());
    }
    arm_variable(lot, 1, 1);
    let back = play(me, *port, keep, slot, base, input)?;
    let mut input = back.input;
    let lot = lot_in(&mut *input)?;
    assert_eq!(lot.plan.variable_ns, Some(COMPUTED_NS));
    test.0.release_graph_slot(slot)?;
    Ok(())
}

/// The graph of a step of the reader of the marks, bound to a world born in `versions`, and the
/// lot of steps of that world.
fn reader_lot(
    scheduler: &Scheduler,
    versions: &mut Versions,
) -> Outcome<(t3dd_tasks::BoundGraph, TrackLot)> {
    let mut world = world(1)?;
    versions.born(&mut world, TrackId::MAIN)?;
    let systems = [&LOOK].map(StepSystem::core);
    let bound = StepTemplate::ordinary()
        .assemble(&StepTarget::of(&world), &systems)?
        .compile(scheduler, None)?
        .bind(&mut world)
        .map_err(|refused| refused.error.to_string())?;
    Ok((bound, step_lot(world)))
}

/// Arms a lot of the one step `round`, as the conductor does at a launch.
fn arm_one(lot: &mut TrackLot, round: u32) -> Outcome {
    arm(lot, TickIndex(u64::from(round)), 1);
    Ok(())
}

#[test]
fn first_version_of_a_track_allocates_nothing() -> Outcome {
    let mut test = scheduler()?;
    let mut versions = Versions::new()?;
    let track = TrackId::MAIN;
    let (bound, lot) = reader_lot(&test.0, &mut versions)?;
    // Two lots warm the scheduler; the third, counted, meets the first version the track
    // receives, in its mailbox, which node 1 moves to the dated queue and applies.
    let mut delta = Some(versions.next(track)?);
    let mut before = |lot: &mut TrackLot, round: u32| -> Outcome {
        arm_one(lot, round)?;
        if round == 2 {
            let delta = delta.take().ok_or("one version")?;
            let first = lot.plan.first;
            if lot.mailbox.push(delta, first).is_err() {
                return Err("the mailbox took the buffer".into());
            }
        }
        Ok(())
    };
    let mut input = counted_rounds(
        &mut test,
        bound,
        Box::new(lot),
        3,
        &mut before,
        &mut nothing,
    )?;
    let lot = lot_in(&mut *input)?;
    assert_eq!(lot.returns.len(), 1, "the version was applied");
    Ok(())
}

#[test]
fn full_dated_queue_leaves_the_rest_in_the_mailbox() -> Outcome {
    let mut test = scheduler()?;
    let mut versions = Versions::new()?;
    let track = TrackId::MAIN;
    let (bound, mut lot) = reader_lot(&test.0, &mut versions)?;
    // The dated queue full of versions for a later step, and one more version, due now, in
    // the mailbox.
    let later = TickIndex(1_000);
    while lot.queue.free() > 0 {
        lot.queue.push_settings(versions.next(track)?, later);
    }
    let held = lot.queue.len();
    let due = versions.next(track)?;
    if lot.mailbox.push(due, TickIndex(0)).is_err() {
        return Err("the mailbox took the buffer".into());
    }
    let mut input = counted_rounds(
        &mut test,
        bound,
        Box::new(lot),
        1,
        &mut arm_one,
        &mut nothing,
    )?;
    // The queue never grew: the version waits in the mailbox for the next lot, nothing applied.
    let lot = lot_in(&mut *input)?;
    assert_eq!(lot.queue.len(), held);
    assert_eq!(lot.queue.free(), 0);
    assert_eq!(lot.mailbox.len(), 1);
    assert_eq!(lot.returns.len(), 0);
    Ok(())
}

/// The budget the module of the tests gives the key of its family `frame_test_crowd`.
const CROWD_BUDGET_PERMILLE: u32 = 150;

/// A registry of the settings of the families and of the boundary of the tests, the key of the
/// crowd given its default by its module, as the host gives it at the freeze.
fn family_registry() -> Outcome<SettingsRegistry> {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    builder.declare_keys(
        "frame_families",
        &[DeclaredKey::with_default(
            name_key("frame_test_crowd"),
            t3dd_settings::key_default!(FRAME_MODULE, CROWD_BUDGET_PERMILLE),
        )],
    );
    let tally_module = ModuleName("tally");
    for (module, set) in [
        (FRAME_MODULE, FrameFamilySettings::DECL),
        (FRAME_MODULE, FrameFamilyBudgets::DECL),
        (tally_module, tally::TallyBoundarySettings::DECL),
        (tally_module, tally::TallyPlaySettings::DECL),
    ] {
        builder.add_set(module, set)?;
    }
    Ok(builder.freeze()?.0)
}

/// A world of the families `families` and the state of their families bound, with its reads.
fn family_world(families: &Families) -> Outcome<(World, FamilyReads)> {
    let mut world = world(0)?;
    let systems = [&CROWD, &SOLVE].map(StepSystem::core);
    let graph = StepTemplate::ordinary()
        .with_families(families.clone())
        .assemble(&StepTarget::of(&world), &systems)?;
    let key = world
        .types()
        .resources()
        .key_of::<FamilySteps>()
        .ok_or("the state of the families")?;
    let steps = FamilySteps::new(families, graph.layout(), MonotonicClock::start(), &world);
    world.insert_resource(steps)?;
    Ok((world, FamilyReads::of(families, key)))
}

/// One step of `world` as node 1 and node 10 play it for the families: the boundary, the step
/// opened, the families opened, the step closed.
fn family_step(world: &mut World, reads: &FamilyReads, tick: u64) -> Outcome {
    one_step(world, tick, |world, boundary| {
        let rate = Rate::whole(120);
        let step_ns = SimStep::of_rate(rate).duration_ns;
        let clock = SimClock {
            tick: TickIndex(tick),
            start: crate::clock::SimInstant(tick * step_ns),
            end: crate::clock::SimInstant((tick + 1) * step_ns),
        };
        reads.open(world, (clock, step_ns), boundary, None);
    })
}

/// The time of the step `tick` of a track of 120 steps a second, born at instant 0: what the
/// tests that open a step themselves give the world.
fn step_time(tick: u64) -> t3dd_ecs::StepTime {
    t3dd_ecs::StepTime {
        tick: TickIndex(tick),
        anchor: RateAnchor::at_birth(Rate::whole(120)),
        variable_step: false,
    }
}

/// The step `tick` of `world`: opened one version past its boundary, `inside` given the world
/// and the version of the boundary, then closed as node 10 closes it.
pub(crate) fn one_step(
    world: &mut World,
    tick: u64,
    inside: impl FnOnce(&mut World, WorldVersion),
) -> Outcome {
    let boundary = world.version();
    let step = VersionRange {
        start: WorldVersion(boundary.0 + 1),
        end: WorldVersion(boundary.0 + 2),
    };
    world.open_step(step, step_time(tick))?;
    inside(world, boundary);
    let _ = world.written_in(step, &NodeSet::for_graph(STEP_GRAPH, 2));
    Ok(())
}

/// The budget of the crowd the state of the families of `world` holds.
fn crowd_budget(world: &World) -> Option<u32> {
    world
        .resource::<FamilySteps>()
        .ok()
        .and_then(|steps| steps.budget_permille("frame_test_crowd"))
}

#[test]
fn family_budget_follows_its_setting() -> Outcome {
    let families = test_families()?;
    let (mut world, reads) = family_world(&families)?;
    let track = TrackId::MAIN;
    // No copy: the default the module declared with its family.
    family_step(&mut world, &reads, 0)?;
    assert_eq!(
        crowd_budget(&world),
        Some(crate::family::FAMILY_BUDGET_DEFAULT_PERMILLE)
    );
    // The copies placed: the default the module gives its key.
    let mut versions = Versions::of(family_registry()?);
    versions.born(&mut world, track)?;
    family_step(&mut world, &reads, 1)?;
    assert_eq!(crowd_budget(&world), Some(CROWD_BUDGET_PERMILLE));
    // A value written for its key.
    let mut delta = versions.write(
        track,
        "frame.family.frame_test_crowd.budget_permille",
        SettingValue::Unsigned(300),
    )?;
    world.apply_delta(&mut delta);
    versions.batch.give_back(delta);
    family_step(&mut world, &reads, 2)?;
    assert_eq!(crowd_budget(&world), Some(300));
    Ok(())
}

/// The reads of the setting `n` the test of the reads of the families made.
static PASSES_READS: AtomicU32 = AtomicU32::new(0);

/// The setting `n` of the family of sub-steps of the test of the reads, counted.
fn counted_passes(_copy: &dyn t3dd_settings::SettingSetValue) -> Option<u32> {
    PASSES_READS.fetch_add(1, Ordering::Relaxed);
    Some(1)
}

#[test]
fn family_settings_read_again_only_when_copies_change() -> Outcome {
    let families = families_with(Some(FamilyPasses {
        set: tally::TallyPlaySettings::DECL,
        read: counted_passes,
    }))?;
    let (mut world, reads) = family_world(&families)?;
    let track = TrackId::MAIN;
    let mut versions = Versions::of(family_registry()?);
    versions.born(&mut world, track)?;
    // The copies placed after the binding: read once, at the first step.
    let mut tick = 0;
    let mut steps = |world: &mut World, count: u64| -> Outcome {
        for _ in 0..count {
            family_step(world, &reads, tick)?;
            tick += 1;
        }
        Ok(())
    };
    steps(&mut world, 10)?;
    assert_eq!(PASSES_READS.load(Ordering::Relaxed), 1);
    // Another set changed: its copy read, never the setting `n`.
    let mut delta = versions.next(track)?;
    world.apply_delta(&mut delta);
    versions.batch.give_back(delta);
    steps(&mut world, 3)?;
    assert_eq!(PASSES_READS.load(Ordering::Relaxed), 1);
    // The set of `n` changed: read again once.
    let mut delta = versions.write(track, "tally.play.max_per_tick", SettingValue::Unsigned(1))?;
    world.apply_delta(&mut delta);
    versions.batch.give_back(delta);
    steps(&mut world, 3)?;
    assert_eq!(PASSES_READS.load(Ordering::Relaxed), 2);
    Ok(())
}

#[test]
fn a_change_at_the_same_version_is_seen() -> Outcome {
    let track = TrackId::MAIN;
    // The families: copies placed at home and a version applied at the boundary of the next
    // step, both at the version the world holds out of a step.
    let families = test_families()?;
    let (mut world, reads) = family_world(&families)?;
    let mut versions = Versions::of(family_registry()?);
    versions.born(&mut world, track)?;
    let mut delta = versions.write(
        track,
        "frame.family.frame_test_crowd.budget_permille",
        SettingValue::Unsigned(250),
    )?;
    world.apply_delta(&mut delta);
    versions.batch.give_back(delta);
    family_step(&mut world, &reads, 0)?;
    assert_eq!(crowd_budget(&world), Some(250));
    // The boundary: its table opened, then the copies placed at home, and a version applied
    // at its step 1c, after it compared: the next boundary reads it.
    let rate = Rate::whole(120);
    let mut lot = step_lot(self::world(0)?);
    let (lot_track, reader) = (lot.track(), tally::TALLY_READER);
    // The commands a graph of steps would place at its binding.
    lot.world.insert_resource(BoundaryCommands {
        registry: Arc::new(tally::tally_commands()),
        reader,
    })?;
    lot.boundary.open(lot_track, &mut lot.world, rate)?;
    versions.born(&mut lot.world, lot_track)?;
    lot.boundary
        .follow_settings(&lot.world, &reader, rate, true);
    let mut delta = versions.write(
        lot_track,
        "tally.boundary.budget_permille",
        SettingValue::Unsigned(77),
    )?;
    lot.world.apply_delta(&mut delta);
    versions.batch.give_back(delta);
    lot.boundary.note_applied(lot.world.version());
    one_step(&mut lot.world, 0, |_, _| {})?;
    lot.boundary
        .follow_settings(&lot.world, &reader, rate, true);
    assert_eq!(
        lot.boundary.budget().map(|budget| budget.budget_permille),
        Some(77)
    );
    Ok(())
}

/// A boundary its world refuses to open — the deadline of its reads not declared — leaves no
/// table open at the registry: a call to its track is refused at the gate, never left in a queue
/// no boundary reads (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 46).
#[test]
fn a_boundary_its_world_refuses_leaves_no_table_open() -> Outcome {
    static WITHOUT_DEADLINE: t3dd_ecs::ResourceSet = t3dd_ecs::ResourceSet {
        module: FRAME_MODULE.0,
        resources: &[
            <SimClock as t3dd_ecs::Resource>::DECL,
            <crate::family::FamilySteps as t3dd_ecs::Resource>::DECL,
            <BoundaryCommands as t3dd_ecs::Resource>::DECL,
        ],
        events: &[],
    };
    let mut types = TypeRegistry::new();
    types.declare(&TEST_TYPES);
    types.declare_resources(&WITHOUT_DEADLINE);
    let types = types.freeze()?;
    let mut lot = step_lot(World::new(&types, &facts::test_rules())?);
    let registry = Arc::new(tally::tally_commands());
    lot.world.insert_resource(BoundaryCommands {
        registry: Arc::clone(&registry),
        reader: tally::TALLY_READER,
    })?;
    let track = lot.track();
    assert!(
        lot.boundary
            .open(track, &mut lot.world, Rate::whole(120))
            .is_err()
    );
    let ticket = registry.call(
        &mut CallSource::interface(9),
        CallRequest::json("tally.digit.add", r#"{"digit": 1}"#).on(track),
    );
    let CallTicket::Ready(refused) = ticket else {
        panic!("refused at the gate: no table open");
    };
    assert_eq!(
        refused.error.as_ref().map(t3dd_command::CommandError::code),
        Some(t3dd_command::codes::NOT_FOUND),
        "{refused:?}"
    );
    Ok(())
}

/// The units the family of the replay saw at each step, in order: reserved before the lots, so
/// that no push allocates in the count.
static REPLAY_SEEN: std::sync::Mutex<Vec<(u64, u32)>> = std::sync::Mutex::new(Vec::new());

/// Held by a run of the family of the replay for its whole length: the tests that run it share
/// the units seen and the speed of the machine, so they run one at a time.
static REPLAY_ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The nanoseconds the system of the family of the replay turns at each step: the speed of the
/// machine of a run.
static REPLAY_TURN_NS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Fixed (test): the room of the units seen, above the steps of `counted_lots`.
const REPLAY_SEEN_ROOM: usize = 64;

/// Fixed (test): the records of the history of the steps and the quotas of a run.
const REPLAY_HISTORY_ROOM: usize = 64;

/// Fixed (test): what the system of the replay turns at each step on the slower machine: far
/// above what it costs on any machine.
const SLOW_TURN_NS: u64 = 200_000;

/// The family of the replay: it turns as long as its machine asks, notes its units, serves them.
#[system(module = "frame_test", family = "frame_test_replay")]
fn replay_family(quota: StepQuota<'_>) {
    use t3dd_base::sync::MutexThroughPoison;
    let turn = u128::from(REPLAY_TURN_NS.load(Ordering::Acquire));
    let started = std::time::Instant::now();
    while started.elapsed().as_nanos() < turn {
        core::hint::spin_loop();
    }
    REPLAY_SEEN.locked().push((quota.tick().0, quota.units()));
    quota.served(quota.units());
}

/// The history of the steps of a run of the tests of a replay, `room` records, never read.
fn replay_history(room: NonZeroUsize) -> crate::history::StepHistory {
    crate::history::StepHistory::new(
        room,
        Arc::new(crate::history::HistoryPost::new()),
        MonotonicClock::start(),
        false,
    )
}

/// What a run of the family of the replay gave: the quotas its history recorded, the units its
/// system saw at each step, the mean duration of a unit it measured.
type QuotaRun = (Vec<crate::history::QuotaRecord>, Vec<(u64, u32)>, f64);

/// A run of the family of the replay over the lots of `counted_lots`, its system turning
/// `turn_ns` at each step, the quotas `replayed` given to its world: the allocations of node 1,
/// which takes them among the entries of the dated queue and imposes them, counted with the rest.
fn quota_run(turn_ns: u64, replayed: &[(u64, crate::track::StepValue)]) -> Outcome<QuotaRun> {
    use t3dd_base::sync::MutexThroughPoison;
    let _alone = REPLAY_ALONE.locked();
    REPLAY_TURN_NS.store(turn_ns, Ordering::Release);
    {
        let mut seen = REPLAY_SEEN.locked();
        seen.clear();
        seen.reserve(REPLAY_SEEN_ROOM);
    }
    let mut families = Families::new();
    declare_test_family(
        &mut families,
        ModuleName("frame_test"),
        name_key("frame_test_replay"),
        FamilyCadence::EveryStep,
        None,
    )?;
    let template = StepTemplate::ordinary().with_families(families);
    let mut world = world(0)?;
    let mut values = crate::track::ReplayedValues::with_capacity(replayed.len().max(1));
    for &(tick, value) in replayed {
        if values.push(TickIndex(tick), value).is_err() {
            return Err("the values have room".into());
        }
    }
    world.insert_resource(values)?;
    let quotas = Arc::new(crate::history::HistoryPost::new());
    let room = NonZeroUsize::new(REPLAY_HISTORY_ROOM).ok_or("a room")?;
    let mut before = |lot: &mut TrackLot, _: u32| -> Outcome {
        if lot.history.is_none() {
            let mut history = replay_history(room);
            history.with_quotas(crate::history::QuotaHistory::new(
                room,
                1,
                Arc::clone(&quotas),
            ));
            lot.history = Some(history);
        }
        Ok(())
    };
    let systems = [&REPLAY_FAMILY].map(StepSystem::core);
    let mut input = counted_lots(world, template, &systems, &mut before, &mut nothing)?;
    let lot = lot_in(&mut *input)?;
    let mean = lot
        .world
        .resource::<FamilySteps>()?
        .mean_ns("frame_test_replay")
        .ok_or("the family of the replay")?;
    let mut recorded = Vec::new();
    let _ = quotas.read(None, REPLAY_HISTORY_ROOM, |_, record| {
        recorded.push(record);
    });
    let seen = REPLAY_SEEN.locked().clone();
    Ok((recorded, seen, mean))
}

#[test]
fn family_quota_is_recorded_and_replayed() -> Outcome {
    // A fast machine: the quota its regulator computes, recorded when it changes.
    let (recorded, seen, fast_mean) = quota_run(0, &[])?;
    assert!(
        recorded.len() >= 2,
        "the quota changed and was recorded: {recorded:?}"
    );
    // A slower machine, given the quotas recorded: the same units at every step, in the
    // allocations of a step that computes them.
    let given: Vec<_> = recorded
        .iter()
        .map(|record| {
            let value = crate::track::StepValue::Quota {
                family: record.family,
                quota: Some(record.quota),
            };
            (record.tick, value)
        })
        .collect();
    let (replayed, replayed_seen, slow_mean) = quota_run(SLOW_TURN_NS, &given)?;
    assert!(
        slow_mean > fast_mean,
        "the second machine is slower ({slow_mean} against {fast_mean} per unit)"
    );
    assert_eq!(replayed_seen, seen, "the same units at every step");
    assert_eq!(replayed, recorded, "the same quotas recorded");
    Ok(())
}

/// Fixed (test): the quota a replay imposes on the family of the replay, and the step it gives
/// the family back to its regulator.
const IMPOSED_QUOTA: u32 = 3;
const RELEASED_AT: u64 = 12;

#[test]
fn replayed_quota_without_a_value_gives_the_family_back_to_its_regulator() -> Outcome {
    let family = 0;
    let given = [
        (
            0,
            crate::track::StepValue::Quota {
                family,
                quota: Some(IMPOSED_QUOTA),
            },
        ),
        (
            RELEASED_AT,
            crate::track::StepValue::Quota {
                family,
                quota: None,
            },
        ),
    ];
    let (_, seen, _) = quota_run(0, &given)?;
    let (imposed, computed): (Vec<_>, Vec<_>) =
        seen.iter().partition(|(tick, _)| *tick < RELEASED_AT);
    assert!(!imposed.is_empty() && !computed.is_empty(), "{seen:?}");
    assert!(
        imposed.iter().all(|(_, units)| *units == IMPOSED_QUOTA),
        "the quota of the replay until it is released: {seen:?}"
    );
    assert!(
        computed.iter().any(|(_, units)| *units != IMPOSED_QUOTA),
        "the regulator computes the quota again: {seen:?}"
    );
    Ok(())
}

/// Fixed (test): the steps between two fingerprints of the test of the history of fingerprints.
const PRINT_EVERY: u32 = 4;

/// The fingerprints the history of a track of `entities` marks kept over the lots of
/// `counted_lots`, one every `PRINT_EVERY` steps: their walk counted with the rest.
fn printed_run(entities: u64) -> Outcome<Vec<crate::history::PrintRecord>> {
    let prints = Arc::new(crate::history::HistoryPost::new());
    let room = NonZeroUsize::new(REPLAY_HISTORY_ROOM).ok_or("a room")?;
    let mut before = |lot: &mut TrackLot, _: u32| -> Outcome {
        if lot.history.is_none() {
            let mut history = replay_history(room);
            history.with_prints(crate::history::PrintHistory::new(
                room,
                PRINT_EVERY,
                Arc::clone(&prints),
            ));
            lot.history = Some(history);
        }
        Ok(())
    };
    let systems = [&LOOK].map(StepSystem::core);
    let _ = counted_lots(
        world(entities)?,
        StepTemplate::ordinary(),
        &systems,
        &mut before,
        &mut nothing,
    )?;
    let mut kept = Vec::new();
    let _ = prints.read(None, REPLAY_HISTORY_ROOM, |_, record| kept.push(record));
    Ok(kept)
}

#[test]
fn fingerprints_every_ticks_are_kept_in_the_history() -> Outcome {
    let kept = printed_run(100)?;
    let ticks: Vec<u64> = kept.iter().map(|record| record.tick).collect();
    let steps = u64::from(STEPS_OF_A_LOT) * 4;
    let expected: Vec<u64> = (0..steps).step_by(usize::try_from(PRINT_EVERY)?).collect();
    assert_eq!(ticks, expected, "a fingerprint every {PRINT_EVERY} steps");
    // The same world gives the same fingerprints; another world, others.
    assert_eq!(printed_run(100)?, kept);
    let other = printed_run(101)?;
    assert_ne!(
        other.first().map(|record| record.hash),
        kept.first().map(|record| record.hash)
    );
    Ok(())
}
