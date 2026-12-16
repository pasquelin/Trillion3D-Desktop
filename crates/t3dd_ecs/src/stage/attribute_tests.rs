//! What only the crate sees of the attributes of lot L6b: the plan of a node whose gate is
//! shut and of a node whose queries keep the entities predicted, called one by one without a
//! scheduler, so that their allocations are read exactly; the deadline a shut gate keeps.

use t3dd_base::{SimInstant, TickIndex, tick_start};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

use crate::World;
use crate::change::WorldVersion;
use crate::entity::ReflectedValues;
use crate::identity::Predicted;
use crate::query::{AccessMode, Query};
use crate::registry::decl::{Component, ComponentSet};
use crate::registry::error::EcsError;
use crate::registry::frozen::TypeRegistry;
use crate::registry::rules::small_page_rules;
use crate::resource::ResourceSet;
use crate::stage::need::{NeedBuild, NeedPlan, RunCtx, SystemNeed, WakeAt};
use crate::stage::node::{StageNode, StageTask};
use crate::stage::tests::{open, open_in_mode, track_tick};
use crate::stage::{GraphSlot, GraphSystems, SystemDecl, SystemSetup};
use crate::test_support::close_step;

/// A place a client predicts.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Component)]
#[reflect(name = "gate.position")]
#[component(predicted)]
struct Position {
    x: f32,
}

static GATE: ComponentSet = crate::component_set!(gate: Position);

/// Whether the gate of the tests is open: a resource of the world, as the quota of a family.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Resource)]
#[reflect(name = "gate.lamp")]
struct Lamp {
    open: bool,
    /// Shut by a cadence, the instant from which the end of a step reopens it, in nanoseconds
    /// of simulated time; 0 when shut for another reason, as a quota of zero.
    reopens_ns: u64,
}

static GATE_RESOURCES: ResourceSet = ResourceSet {
    module: "gate",
    resources: &[<Lamp as crate::Resource>::DECL],
    events: &[],
};

/// A parameter whose gate reads the lamp of the world in its plan: a double of the quota of a
/// family.
struct Door;

impl SystemNeed for Door {
    type State = ();
    type Item<'a, 'b>
        = Door
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        let _ = need;
        Ok(())
    }

    fn gate(state: &Self::State, plan: &NeedPlan<'_>) -> bool {
        let _ = state;
        plan.share()
            .resource_read::<Lamp>()
            .is_ok_and(|lamp| lamp.open)
    }

    fn reopens_at(state: &Self::State, plan: &NeedPlan<'_>) -> Option<SimInstant> {
        let _ = state;
        plan.share()
            .resource_read::<Lamp>()
            .ok()
            .filter(|lamp| !lamp.open && lamp.reopens_ns > 0)
            .map(|lamp| SimInstant(lamp.reopens_ns))
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        let _ = (state, ctx);
        Ok(Door)
    }
}

/// Moves the places, behind a door, at each pass: predicted.
#[crate::system(module = "gate", always, predicted, family = "gate_move")]
fn advance(_door: Door, mut places: Query<'_, &mut Position>) -> Result<(), EcsError> {
    step_places(&mut places)
}

/// Moves the places at each pass: predicted, without a gate.
#[crate::system(module = "gate", always, predicted)]
fn drift(mut places: Query<'_, &mut Position>) -> Result<(), EcsError> {
    step_places(&mut places)
}

/// Moves each place one step: the work of `advance` and of `drift`. Out of a system, the
/// guard of predicted systems against the maths of the platform does not see it: it adds
/// only, as a predicted system may.
fn step_places(places: &mut Query<'_, &mut Position>) -> Result<(), EcsError> {
    places.for_each_chunk(|view| {
        let mut places = view.split();
        places.write_tracked(|place| Position { x: place.x + 1.0 });
    })
}

/// Asks to be called back two steps from now, behind a door: a member of a family whose
/// cadence may shut it past its deadline.
#[crate::system(module = "gate", family = "gate_doze")]
fn doze(_door: Door, mut wake: WakeAt<'_>, _places: Query<'_, &Position>) -> Result<(), EcsError> {
    wake.after(2);
    Ok(())
}

/// A world of the places of the tests, of chunks of one page, `count` entities in it, the even
/// ones predicted here; the lamp shut.
fn world(count: u32) -> Result<World, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&GATE);
    registry.declare_resources(&GATE_RESOURCES);
    let types = registry.freeze()?;
    let mut world = World::new(&types, &small_page_rules())?;
    world.insert_resource(Lamp {
        open: false,
        reopens_ns: 0,
    })?;
    let switch = types.key_of::<Predicted>().ok_or(EcsError::UnknownType)?;
    for at in 0..count {
        let made = world.create_now(&mut ReflectedValues(&[
            (Position::DECL, &Position { x: 0.0 }),
            (Predicted::DECL, &Predicted),
        ]))?;
        world.set_enabled_now(made, switch, at % 2 == 0)?;
    }
    Ok(world)
}

/// The parallel node of `decl` for `world` at rank 0, built for a resimulation when `resim`
/// says so, the world prepared and the node bound.
fn bound(
    world: &mut World,
    decl: &'static SystemDecl,
    resim: bool,
) -> Result<Box<dyn StageTask>, EcsError> {
    let types = world.types().clone();
    let setup = SystemSetup::new(world.id(), &types, NodeRank(0)).with_resim(resim);
    let built = decl.build_for(&setup)?;
    let mut systems = GraphSystems::new(world.id(), &types);
    systems.add(NodeRank(0), decl, &built)?;
    world.prepare_systems(GraphSlot(0), &systems)?;
    let StageNode::Parallel(mut task) = built.node else {
        return Err(EcsError::WrongType);
    };
    let mut binding = world.storage_binding()?;
    task.bind_to(&mut binding)?;
    drop(binding);
    Ok(task)
}

/// Opens or shuts the lamp, out of a step.
fn light(world: &mut World, open: bool) -> Result<(), EcsError> {
    world.resource_mut::<Lamp>()?.open = open;
    Ok(())
}

#[test]
fn a_shut_gate_plans_nothing_and_allocates_nothing() -> Result<(), EcsError> {
    let mut world = world(4 * 1024)?;
    let task = bound(&mut world, &ADVANCE, false)?;
    let frame = |world: &mut World, gate_open: bool| -> Result<(u32, u64), EcsError> {
        light(world, gate_open)?;
        let (step, version) = open(world)?;
        let mut blocks: Result<u32, EcsError> = Ok(0);
        let allocations = allocation_counter::measure(|| {
            blocks = (|| {
                let plan = task.plan_at(version).blocks;
                task.run_blocks(0, 0..plan)?;
                Ok(plan)
            })();
        })
        .count_total;
        close_step(world, step);
        Ok((blocks?, allocations))
    };
    // The first steps make their room.
    for _ in 0..3 {
        frame(&mut world, true)?;
    }
    for _ in 0..10 {
        // Shut by the resource its gate reads: no block, whatever moved, and nothing
        // allocated.
        assert_eq!(frame(&mut world, false)?, (0, 0));
        // Open: every block, nothing allocated either.
        let (blocks, allocations) = frame(&mut world, true)?;
        assert!(blocks > 1, "{blocks} blocks");
        assert_eq!(allocations, 0);
    }
    Ok(())
}

/// The steps between two openings of the cadence of the test of the reopening.
const CADENCE_PERIOD: u64 = 4;

/// Sets the lamp of `world` for its next step as a cadence of `CADENCE_PERIOD` steps does: open
/// at each step of a multiple of it; shut otherwise, reopening at the next such step, the
/// instant given one nanosecond into that step, which its end passes.
fn on_cadence(world: &mut World) -> Result<(), EcsError> {
    let tick = track_tick(world) + 1;
    let reopens = tick.next_multiple_of(CADENCE_PERIOD);
    let anchor = crate::change::step::test_time(0).anchor;
    *world.resource_mut::<Lamp>()? = Lamp {
        open: tick.is_multiple_of(CADENCE_PERIOD),
        reopens_ns: tick_start(anchor, TickIndex(reopens)).0 + 1,
    };
    Ok(())
}

#[test]
fn a_gate_shut_by_a_cadence_gives_the_step_it_reopens_at() -> Result<(), EcsError> {
    let mut world = world(4)?;
    let task = bound(&mut world, &DOZE, false)?;
    let frame = |world: &mut World| -> Result<u32, EcsError> {
        on_cadence(world)?;
        let (step, version) = open(world)?;
        let plan = task.plan_at(version).blocks;
        task.run_blocks(0, 0..plan)?;
        close_step(world, step);
        Ok(plan)
    };
    // Its first run, at the first opening, asks to be called back two steps on, where the
    // cadence is shut.
    while frame(&mut world)? == 0 {}
    let first = track_tick(&world);
    assert!(first.is_multiple_of(CADENCE_PERIOD));
    let reopens = first + CADENCE_PERIOD;
    // From the step past its deadline, the end of the step reads the step the cadence reopens
    // at, never the next one: a track would sleep until it.
    for _ in 1..CADENCE_PERIOD {
        assert_eq!(frame(&mut world)?, 0);
        let now = track_tick(&world);
        let deadline = if now < first + 2 { first + 2 } else { reopens };
        assert_eq!(
            world.next_deadline(GraphSlot(0)),
            Some(TickIndex(deadline)),
            "at {now}"
        );
    }
    // There, it runs, and asks again.
    assert_eq!(frame(&mut world)?, 1);
    assert_eq!(track_tick(&world), reopens);
    Ok(())
}

/// The steps from the first run of the test of the change of rate to the instant its family
/// reopens at, at the rate of the tests.
const REOPENS_AFTER_STEPS: u64 = 12;

/// The rate the track takes while the system of the test of the change of rate waits for its
/// family: half the rate of the tests, so that the step its family reopens at comes sooner.
const SLOWER_RATE: t3dd_base::Rate = t3dd_base::Rate::whole(60);

/// Opens the next step of `world` under `anchor`, at a fixed step, the lamp set as a cadence of
/// simulated time does: open once the end of the step reaches `reopens`; shut before, saying
/// so. Its version.
fn open_under(
    world: &mut World,
    anchor: t3dd_base::RateAnchor,
    reopens: SimInstant,
) -> Result<(crate::change::VersionRange, crate::change::WorldVersion), EcsError> {
    let tick = TickIndex(track_tick(world) + 1);
    let end = tick_start(anchor, TickIndex(tick.0 + 1));
    *world.resource_mut::<Lamp>()? = Lamp {
        open: end >= reopens,
        reopens_ns: reopens.0,
    };
    let step = crate::change::VersionRange::after(world.version(), 1);
    world.open_step(
        step,
        crate::StepTime {
            tick,
            anchor,
            variable_step: false,
        },
    )?;
    Ok((step, step.start))
}

#[test]
fn a_reopening_follows_a_change_of_rate_while_its_track_sleeps() -> Result<(), EcsError> {
    let mut world = world(4)?;
    let task = bound(&mut world, &DOZE, false)?;
    let frame = |world: &mut World,
                 anchor: t3dd_base::RateAnchor,
                 reopens: SimInstant|
     -> Result<u32, EcsError> {
        let (step, version) = open_under(world, anchor, reopens)?;
        let plan = task.plan_at(version).blocks;
        task.run_blocks(0, 0..plan)?;
        close_step(world, step);
        Ok(plan)
    };
    let first_anchor = crate::change::step::test_time(0).anchor;
    // Its first run, its family open, asks to be called back two steps on; its family shuts
    // until an instant `REOPENS_AFTER_STEPS` steps on, one nanosecond into that step.
    assert_eq!(frame(&mut world, first_anchor, SimInstant(0))?, 1);
    let first = track_tick(&world);
    let reopens =
        SimInstant(tick_start(first_anchor, TickIndex(first + REOPENS_AFTER_STEPS)).0 + 1);
    // Past its deadline, the end of the step reads the step its family reopens at under the
    // anchor of the tests.
    while track_tick(&world) < first + 2 {
        assert_eq!(frame(&mut world, first_anchor, reopens)?, 0);
    }
    assert_eq!(
        world.next_deadline(GraphSlot(0)),
        Some(TickIndex(first + REOPENS_AFTER_STEPS))
    );
    // The track takes a slower rate from its next step: the instant its family reopens at is
    // reached by a sooner step, the first whose end reaches it.
    let from = TickIndex(track_tick(&world) + 1);
    let slower = t3dd_base::RateAnchor {
        tick: from,
        instant: tick_start(first_anchor, from),
        rate: SLOWER_RATE,
    };
    let opens_at = (from.0..)
        .find(|&tick| tick_start(slower, TickIndex(tick + 1)) >= reopens)
        .unwrap_or(u64::MAX);
    assert!(opens_at < first + REOPENS_AFTER_STEPS);
    // The step the cell kept, found under the anchor before, is due at once: its node finds
    // its gate shut and gives the step its family reopens at under the new one.
    assert_eq!(frame(&mut world, slower, reopens)?, 0);
    assert_eq!(world.next_deadline(GraphSlot(0)), Some(TickIndex(opens_at)));
    // It runs there, not a step later, and not before.
    while track_tick(&world) + 1 < opens_at {
        assert_eq!(frame(&mut world, slower, reopens)?, 0);
    }
    assert_eq!(frame(&mut world, slower, reopens)?, 1);
    assert_eq!(track_tick(&world), opens_at);
    Ok(())
}

#[test]
fn a_gate_shut_without_a_reopening_keeps_its_deadline_in_its_node() -> Result<(), EcsError> {
    let mut world = world(4)?;
    let task = bound(&mut world, &DOZE, false)?;
    let frame = |world: &mut World| -> Result<u32, EcsError> {
        let (step, version) = open(world)?;
        let plan = task.plan_at(version).blocks;
        task.run_blocks(0, 0..plan)?;
        close_step(world, step);
        Ok(plan)
    };
    // Its first run asks to be called back two steps on.
    light(&mut world, true)?;
    assert_eq!(frame(&mut world)?, 1);
    let asked = track_tick(&world) + 2;
    assert_eq!(world.next_deadline(GraphSlot(0)), Some(TickIndex(asked)));
    // Shut past its deadline without a step it reopens at (a quota of zero, a module off):
    // the end of the step reads the deadline until it passes, then nothing, never a step gone
    // by, which would keep its track awake for nothing; its node no longer compares it at each
    // step.
    light(&mut world, false)?;
    for _ in 0..5 {
        assert_eq!(frame(&mut world)?, 0);
        let now = track_tick(&world);
        let pending = (now < asked).then_some(TickIndex(asked));
        assert_eq!(world.next_deadline(GraphSlot(0)), pending, "at {now}");
    }
    // Open again, the deadline its node kept is due: it runs, though nothing it reads moved,
    // and asks again.
    light(&mut world, true)?;
    assert_eq!(frame(&mut world)?, 1);
    assert_eq!(
        world.next_deadline(GraphSlot(0)),
        Some(TickIndex(track_tick(&world) + 2))
    );
    // Not yet due: nothing.
    assert_eq!(frame(&mut world)?, 0);
    Ok(())
}

/// The wait `wait_behind_a_door` asks for at each run: 30 ms, three to four steps at the rate
/// of the tests.
const DOOR_WAIT_NS: u64 = 30 * t3dd_base::NS_PER_MS;

/// Asks, at each run, to be called back 30 ms of simulated time on, behind a door.
#[crate::system(module = "gate", family = "gate_wait")]
fn wait_behind_a_door(
    _door: Door,
    mut wake: WakeAt<'_>,
    _places: Query<'_, &Position>,
) -> Result<(), EcsError> {
    wake.after_duration(DOOR_WAIT_NS);
    Ok(())
}

/// The steps of each step mode of the test of the wait, played in turn.
const STEPS_PER_MODE: u32 = 8;

/// The steps of the test of the wait.
const WAIT_STEPS: u32 = 64;

/// The plan and the run of a system that waits a duration allocate nothing, at fixed steps and
/// at variable ones, its gate open or shut: the plan that compares its deadline, the deadline a
/// shut gate keeps, and `after_duration` when it runs.
#[test]
fn a_node_that_waits_a_duration_allocates_nothing() -> Result<(), EcsError> {
    let mut world = world(4)?;
    let task = bound(&mut world, &WAIT_BEHIND_A_DOOR, false)?;
    let mut ran = [0_u32; 2];
    for at in 0..WAIT_STEPS {
        let variable_step = (at / STEPS_PER_MODE) % 2 == 1;
        light(&mut world, at % 3 != 2)?;
        let (step, version) = open_in_mode(&mut world, variable_step)?;
        let mut blocks: Result<u32, EcsError> = Ok(0);
        let allocations = allocation_counter::measure(|| {
            blocks = (|| {
                let plan = task.plan_at(version).blocks;
                task.run_blocks(0, 0..plan)?;
                Ok(plan)
            })();
        })
        .count_total;
        close_step(&mut world, step);
        if blocks? > 0 {
            ran[usize::from(variable_step)] += 1;
        }
        // The first steps make their room.
        if at > 2 {
            assert_eq!(allocations, 0, "step {at}");
        }
    }
    // It ran under both step modes, and waited between its runs.
    assert!(
        ran.iter().all(|&runs| runs > 1 && runs < WAIT_STEPS / 2),
        "{ran:?}"
    );
    Ok(())
}

#[test]
fn a_resimulation_walks_the_predicted_rows_only_and_allocates_nothing() -> Result<(), EcsError> {
    let mut world = world(4 * 1024)?;
    let task = bound(&mut world, &DRIFT, true)?;
    let types = world.types().clone();
    let switch = types.key_of::<Predicted>().ok_or(EcsError::UnknownType)?;
    let mut reads = Vec::new();
    DRIFT
        .build_for(&SystemSetup::new(world.id(), &types, NodeRank(1)).with_resim(true))?
        .accesses
        .iter()
        .for_each(|access| reads.push((access.key, access.mode)));
    assert!(reads.contains(&(crate::AccessKey::Component(switch), AccessMode::Read)));
    let mut allocations = Vec::new();
    for _ in 0..8 {
        let (step, version) = open(&mut world)?;
        allocations.push(
            allocation_counter::measure(|| {
                let plan = task.plan_at(version).blocks;
                assert!(task.run_blocks(0, 0..plan).is_ok());
            })
            .count_total,
        );
        close_step(&mut world, step);
    }
    // After the first steps, nothing allocated.
    assert!(
        allocations.iter().skip(3).all(|&count| count == 0),
        "{allocations:?}"
    );
    // Only the rows of the entities predicted here moved: the even ones, eight times.
    let mut moved = crate::query::QueryState::<&Position>::new(&types)?;
    let mut places = Vec::new();
    world
        .query(&mut moved, WorldVersion(0))?
        .for_each(|place| places.push(place.x))?;
    assert!(places.iter().step_by(2).all(|&x| x == 8.0));
    assert!(places.iter().skip(1).step_by(2).all(|&x| x == 0.0));
    Ok(())
}

#[test]
fn a_query_of_the_predicted_rows_writes_no_other_by_its_handle() -> Result<(), EcsError> {
    let mut world = world(0)?;
    let types = world.types().clone();
    let switch = types.key_of::<Predicted>().ok_or(EcsError::UnknownType)?;
    let mut handles = Vec::new();
    for at in 0..4_u32 {
        let made = world.create_now(&mut ReflectedValues(&[
            (Position::DECL, &Position { x: 0.0 }),
            (Predicted::DECL, &Predicted),
        ]))?;
        world.set_enabled_now(made, switch, at % 2 == 0)?;
        handles.push(made);
    }
    // A place received, without `Predicted`.
    let received = world.create_now(&mut ReflectedValues(&[(
        Position::DECL,
        &Position { x: 0.0 },
    )]))?;
    handles.push(received);
    let mut predicted = crate::query::QueryState::<&mut Position>::predicted_only(&types)?;
    let mut plain = crate::query::QueryState::<&mut Position>::new(&types)?;
    let version = world.version();
    for (at, &entity) in handles.iter().enumerate() {
        let mut query = world.query(&mut predicted, version)?;
        let written = query.get_mut(entity, |mut place| place.x = 1.0);
        // A predicted entity is written; another, switched off or received, is refused, its
        // switch named.
        if at % 2 == 0 && entity != received {
            assert_eq!(written, Ok(()));
        } else {
            assert!(
                matches!(
                    written,
                    Err(EcsError::QueryRefused {
                        ty: "identity.predicted",
                        ..
                    })
                ),
                "{written:?}"
            );
        }
        drop(query);
        // Without the filter, every entity is written.
        world.query(&mut plain, version)?.get_mut(entity, |_| ())?;
    }
    // Its handle allocates nothing, the entity written or refused, once warmed up.
    if let [kept, off, ..] = handles[..] {
        let mut query = world.query(&mut predicted, version)?;
        let mut write = |entity| {
            let mut written = Ok(());
            let allocations = allocation_counter::measure(|| {
                written = query.get_mut(entity, |mut place| place.x = 1.0);
            })
            .count_total;
            (written, allocations)
        };
        for _ in 0..3 {
            assert!(write(kept).0.is_ok());
            assert!(write(off).0.is_err());
        }
        assert_eq!(write(kept), (Ok(()), 0));
        let (refused, allocations) = write(off);
        assert!(
            matches!(refused, Err(EcsError::QueryRefused { .. })),
            "{refused:?}"
        );
        assert_eq!(allocations, 0);
    }
    // An entity the query would not hold anyway, without `Predicted`, is not one of its rows:
    // no word of the filter of the engine.
    let bare = world.create_now(&mut ReflectedValues(&[]))?;
    let mut query = world.query(&mut predicted, version)?;
    assert_eq!(query.get_mut(bare, |_| ()), Err(EcsError::NoComponent));
    // Its `get` gives what the archetype holds, not what the switch says: the entity switched
    // off is read, the one received is not one of its rows.
    if let [_, off, ..] = handles[..] {
        assert!(query.get(off).is_ok());
    }
    assert_eq!(query.get(received).err(), Some(EcsError::NoComponent));
    drop(query);
    // An author's own `With<Predicted>` is the author's: an entity without it is not one of the
    // rows of the author's query, and no word of the filter of the engine.
    let mut with_switch =
        crate::query::QueryState::<&mut Position, crate::query::With<Predicted>>::predicted_only(
            &types,
        )?;
    let mut query = world.query(&mut with_switch, version)?;
    assert_eq!(query.get_mut(received, |_| ()), Err(EcsError::NoComponent));
    drop(query);
    // A query of a system `predicted` that only reads sees every entity, by its walk and by
    // its handle alike.
    let mut reads = crate::query::QueryState::<&Position>::predicted_only(&types)?;
    let query = world.query(&mut reads, version)?;
    for &entity in &handles {
        assert!(query.get(entity).is_ok());
    }
    let mut walked = 0_usize;
    drop(query);
    world
        .query(&mut reads, version)?
        .for_each(|_| walked += 1)?;
    assert_eq!(walked, handles.len());
    Ok(())
}
