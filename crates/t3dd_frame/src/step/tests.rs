//! The step on the test's thread: a scheduler with no worker of frame, so that every node of
//! the step runs where the allocations are counted (`docs/design/frame.md` §6, C-2).

use core::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Instant;

use t3dd_base::{NanoDuration, Rate, TickIndex, TrackId};
use t3dd_collections::BoundedQueue;
use t3dd_ecs::{
    Component, ComponentSet, EcsError, EcsFacts, EcsRules, Query, ReflectedValues, TypeRegistry,
    World, component_set, system,
};
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, CompletionPort, CoreOccupancy, Count, PortId, RunInput,
    RunOutcome, RunReport, Scheduler, SchedulerConfig, VersionBase,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

use super::{STEP_RESOURCES, StepSystem, StepTemplate};
use crate::clock::{LotPlan, RateAnchor, SimClock, SimStep};
use crate::conductor::{LotKind, TrackLot};
use crate::ring::FrameSlot;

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
    let rules = EcsRules::with_rules(EcsFacts {
        l1d_bytes: Some(128 * 1024),
        page_bytes: 4 * 1024,
        allowed_bytes: 16 << 30,
        returns_to_system: true,
        memory_budget_bytes: 8 << 30,
        max_backlog_ticks: 16,
        step_nanos: 8_333_333,
    });
    let mut world = World::new(&types, &rules)?;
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

#[test]
fn steps_where_nothing_changes_allocate_nothing() -> Outcome {
    let (scheduler, mut me, port, keep) = scheduler()?;
    let mut world = world(1_000)?;
    let systems = [StepSystem {
        decl: &LOOK,
        presence: None,
    }];
    let compiled = StepTemplate::ordinary()
        .assemble(&world, &systems)?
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
    let mut lot = TrackLot::new(
        track,
        world,
        RateAnchor::at_birth(rate),
        SimStep::of_rate(rate),
        8,
    );
    lot.plan = LotPlan {
        first: TickIndex(0),
        ticks,
        anchor: RateAnchor::at_birth(rate),
        step: SimStep::of_rate(rate),
        variable_ns: None,
        dropped: None,
    };
    lot.slot = Some(FrameSlot::new(track, 64));
    let mut input: Box<dyn RunInput> = Box::new(lot);
    let mut base = VersionBase(0);
    let mut first = TickIndex(0);
    // Warm: the first lots reserve what they keep; the next allocate nothing.
    for round in 0..4 {
        arm(&mut *input, first, ticks)?;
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
        first = TickIndex(first.0 + u64::from(ticks));
        if round >= 2 {
            assert_eq!(
                counted.count_total, 0,
                "a lot of steps where nothing changes"
            );
        }
    }
    let lot = lot_in(&mut *input)?;
    // Each step closed: the world out of a step, its clock at the last step played.
    assert!(lot.world.step().is_none());
    let clock = *lot.world.resource::<SimClock>()?;
    assert_eq!(clock.tick, TickIndex(first.0 - 1));
    assert_eq!(lot.plan.ticks, 0);
    scheduler.release_graph_slot(slot)?;
    Ok(())
}
