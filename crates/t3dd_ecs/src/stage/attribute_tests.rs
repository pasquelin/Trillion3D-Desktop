//! What only the crate sees of the attributes of lot L6b: the plan of a node whose gate is
//! shut and of a node whose queries keep the entities predicted, called one by one without a
//! scheduler, so that their allocations are read exactly.

use core::sync::atomic::{AtomicBool, Ordering};

use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

use crate::World;
use crate::change::step::one_version;
use crate::change::{NodeSet, VersionRange, WorldVersion};
use crate::entity::ReflectedValues;
use crate::identity::Predicted;
use crate::query::{AccessMode, Query};
use crate::registry::decl::{Component, ComponentSet};
use crate::registry::error::EcsError;
use crate::registry::frozen::TypeRegistry;
use crate::registry::rules::{EcsFacts, EcsRules};
use crate::stage::need::{NeedBuild, NeedPlan, RunCtx, SystemNeed};
use crate::stage::node::{StageNode, StageTask};
use crate::stage::{GraphSlot, GraphSystems, SystemDecl, SystemSetup};

/// A place a client predicts.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Component)]
#[reflect(name = "gate.position")]
#[component(predicted)]
struct Position {
    x: f32,
}

static GATE: ComponentSet = crate::component_set!(gate: Position);

/// Whether the gate of the tests is open.
static OPEN: AtomicBool = AtomicBool::new(false);

/// A parameter whose gate is `OPEN`: a double of the quota of a family.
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
        let _ = (state, plan);
        OPEN.load(Ordering::Acquire)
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
    places.for_each_chunk(|view| {
        let mut places = view.split();
        places.write_tracked(|place| Position { x: place.x + 1.0 });
    })
}

/// Moves the places at each pass: predicted, without a gate.
#[crate::system(module = "gate", always, predicted)]
fn drift(mut places: Query<'_, &mut Position>) -> Result<(), EcsError> {
    places.for_each_chunk(|view| {
        let mut places = view.split();
        places.write_tracked(|place| Position { x: place.x + 1.0 });
    })
}

/// A world of the places of the tests, of chunks of one page, `count` entities in it, the even
/// ones predicted here.
fn world(count: u32) -> Result<World, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&GATE);
    let types = registry.freeze()?;
    let mut rules = EcsRules::with_rules(EcsFacts {
        l1d_bytes: Some(32 * 1024),
        page_bytes: 4 * 1024,
        allowed_bytes: 1 << 30,
        returns_to_system: true,
        memory_budget_bytes: 1 << 29,
        max_backlog_ticks: 16,
        step_nanos: 8_333_333,
    });
    rules.chunk_target_bytes = Some(1024);
    rules.chunk_min_rows = 1;
    let mut world = World::new(&types, &rules)?;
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

/// Opens a step of one node after the boundary; its version.
fn open(world: &mut World) -> Result<(VersionRange, WorldVersion), EcsError> {
    let step = one_version(world.version().0.saturating_add(1));
    world.open_step(step)?;
    Ok((step, step.start))
}

/// Closes the step `step`.
fn close(world: &mut World, step: VersionRange) {
    let mut ran = NodeSet::with_capacity(1);
    ran.insert(NodeRank(0));
    world.written_in(step, &ran);
}

#[test]
fn a_shut_gate_plans_nothing_and_allocates_nothing() -> Result<(), EcsError> {
    let mut world = world(4 * 1024)?;
    let task = bound(&mut world, &ADVANCE, false)?;
    let frame = |world: &mut World, gate_open: bool| -> Result<(u32, u64), EcsError> {
        OPEN.store(gate_open, Ordering::Release);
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
        close(world, step);
        Ok((blocks?, allocations))
    };
    // The first steps make their room.
    for _ in 0..3 {
        frame(&mut world, true)?;
    }
    for _ in 0..10 {
        // Shut: no block, whatever moved, and nothing allocated.
        assert_eq!(frame(&mut world, false)?, (0, 0));
        // Open: every block, nothing allocated either.
        let (blocks, allocations) = frame(&mut world, true)?;
        assert!(blocks > 1, "{blocks} blocks");
        assert_eq!(allocations, 0);
    }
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
        close(&mut world, step);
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
    let mut predicted = crate::query::QueryState::<&mut Position>::predicted_only(&types)?;
    let mut plain = crate::query::QueryState::<&mut Position>::new(&types)?;
    let version = world.version();
    for (at, &entity) in handles.iter().enumerate() {
        let mut query = world.query(&mut predicted, version)?;
        let written = query.get_mut(entity, |mut place| place.x = 1.0);
        // A predicted entity is written; another is refused, its switch named.
        if at % 2 == 0 {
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
        // A read is no verdict of a filter: every row is given.
        assert!(query.get(entity).is_ok());
        drop(query);
        // Without the filter, every entity is written.
        world.query(&mut plain, version)?.get_mut(entity, |_| ())?;
    }
    Ok(())
}
