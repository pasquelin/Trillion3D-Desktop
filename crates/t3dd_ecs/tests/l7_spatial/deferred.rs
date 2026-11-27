//! The hierarchy changed by deferred changes, recorded by a system of the phase that
//! simulates during a step: the keeper follows them at the point of application, and the
//! propagation of the phase that reacts finds the trees as they are, the same to the bit in
//! both forms and on any count of workers.

use std::sync::OnceLock;

use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::QueryState;
use t3dd_ecs::spatial::{
    GlobalPlacement, HierarchyLinks, PROPAGATE, ParentLink, PropagationCosts, SPATIAL_RESOURCES,
    SPATIAL_TYPES,
};
use t3dd_ecs::{
    Component, ComponentKey, ComponentSet, DeferredWriter, EcsError, EntityHandle, Query,
    TestWorld, World, component_set, system,
};
use t3dd_reflect::Reflect;

use crate::machine;
use crate::runner::{Machine, Runner, Shape};
use crate::support::{
    DIRTY_TREES, LEVELS, Outcome, forest, global, place, placement, recursive, same_bits, spawn,
};

/// An order to the system `rearrange`: what to do to its entity at the next step.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect, Component)]
#[reflect(name = "rearrange.order", default)]
pub struct Order {
    /// 0: attach under `other`; 1: detach; 2: destroy; 3: move under `other`, the link taken
    /// off and given again in one application.
    pub kind: u8,
    /// The parent to attach under.
    pub other: EntityHandle,
}

impl Default for Order {
    fn default() -> Self {
        Self {
            kind: 0,
            other: EntityHandle::DANGLING,
        }
    }
}

/// The types of the orders.
pub static ORDERS: ComponentSet = component_set!(rearrange: Order);

/// The keys of `ParentLink` and of `Order`, read once by the test before the steps.
static KEYS: OnceLock<(ComponentKey, ComponentKey)> = OnceLock::new();

/// Carries out the orders by deferred changes: a link given or taken off, an entity destroyed;
/// the order taken off.
#[system(module = "rearrange", always)]
pub fn rearrange(
    mut orders: Query<'_, &Order>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let &(parent_key, order_key) = KEYS.get().ok_or(EcsError::UnknownType)?;
    orders.for_each_chunk(|view| {
        for (&entity, order) in view.entities().iter().zip(view.split()) {
            match order.kind {
                0 => {
                    deferred.insert(
                        entity,
                        ParentLink {
                            parent: order.other,
                        },
                    );
                    deferred.remove(entity, order_key);
                }
                1 => {
                    deferred.remove(entity, parent_key);
                    deferred.remove(entity, order_key);
                }
                3 => {
                    deferred.remove(entity, parent_key);
                    deferred.insert(
                        entity,
                        ParentLink {
                            parent: order.other,
                        },
                    );
                    deferred.remove(entity, order_key);
                }
                _ => deferred.destroy(entity),
            }
        }
    })
}

/// A world of the module `spatial` and of the orders, keeping its hierarchy, by `costs`.
fn world(costs: PropagationCosts) -> Result<World, Box<dyn std::error::Error>> {
    Ok(test_world(costs)?.into_world())
}

/// `world`, as a test world.
fn test_world(costs: PropagationCosts) -> Result<TestWorld, Box<dyn std::error::Error>> {
    let mut world = TestWorld::new(
        &[&SPATIAL_TYPES, &ORDERS],
        &[&SPATIAL_RESOURCES],
        &machine::rules_with_chunk(1024, 1),
    )?;
    world.keep_hierarchy()?;
    world.set_propagation_costs(costs)?;
    let types = world.types();
    let keys = (
        types.key_of::<ParentLink>().ok_or(EcsError::UnknownType)?,
        types.key_of::<Order>().ok_or(EcsError::UnknownType)?,
    );
    let held = *KEYS.get_or_init(|| keys);
    assert_eq!(held, keys);
    Ok(world)
}

/// Gives `entity` the order `kind` about `other`.
fn order(world: &mut World, entity: EntityHandle, kind: u8, other: EntityHandle) -> Outcome {
    world.insert_now(entity, Order { kind, other })?;
    Ok(())
}

/// A forest rearranged by a system during the steps — attachments, detachments, entities
/// destroyed — then moved: the keeper follows, and the global placements are those of the
/// recursive computation, the same to the bit by both forms and on 1 and 4 workers. The two
/// forms compared after attachments, detachments and destructions (docs/design/ecs.md
/// amendment 27): see also `propagation_forms_agree`.
#[test]
fn deferred_changes_in_a_step_keep_the_hierarchy() -> Outcome {
    let mut seen: Vec<Vec<GlobalPlacement>> = Vec::new();
    for (costs, workers) in [
        (DIRTY_TREES, 1_u32),
        (LEVELS, 1),
        (DIRTY_TREES, 4),
        (LEVELS, 4),
    ] {
        let mut runner = Runner::start(workers)?;
        let mut world = world(costs)?;
        let entities = forest(&mut world, 11, 6, 200)?;
        let mut machine = Machine::with_shape(
            &mut runner,
            world,
            Shape {
                simulate: &[&REARRANGE],
                passes: 1,
                react: &[&PROPAGATE],
                resim: false,
            },
        )?;
        machine.play(1)?;
        let before = machine.world()?.hierarchy_status()?;
        // Attach some roots under others made before them, detach some, destroy some. A link
        // written over a link held is no change of structure until the world records it
        // (`ecs-L7b`): only the roots are attached.
        let mut attached = Vec::new();
        for (at, &entity) in entities.iter().enumerate().skip(1) {
            let world = machine.world()?;
            match at % 9 {
                0 | 3 | 6 if (at / 2) % 9 != 7 && world.parent_of(entity)?.is_none() => {
                    order(world, entity, 0, entities[at / 2])?;
                    attached.push(at);
                }
                4 => order(world, entity, 1, entity)?,
                7 => order(world, entity, 2, entity)?,
                _ => {}
            }
        }
        machine.play(2)?;
        // Then some of those left move, roots and children alike.
        for (at, &entity) in entities.iter().enumerate().step_by(5) {
            let world = machine.world()?;
            if world.contains(entity) {
                let moved = placement([at as f64, 2.0, -1.0], 0.4, [1.0, 1.5, 0.5]);
                place(world, entity, moved)?;
            }
        }
        machine.play(1)?;
        let world = machine.world()?;
        let after = world.hierarchy_status()?;
        assert!(after.applications > before.applications);
        assert!(attached.len() > 2, "{attached:?}");
        let mut globals = Vec::new();
        for (at, &entity) in entities.iter().enumerate() {
            if at % 9 == 7 && at > 0 {
                assert!(!world.contains(entity));
                continue;
            }
            if attached.contains(&at) {
                assert_eq!(world.parent_of(entity)?, Some(entities[at / 2]));
            } else if at % 9 == 4 {
                assert_eq!(world.parent_of(entity)?, None);
            }
            let held = global(world, entity)?;
            assert!(same_bits(&held, &recursive(world, entity)?));
            globals.push(held);
        }
        seen.push(globals);
        machine.release()?;
    }
    for other in &seen[1..] {
        assert_eq!(other.len(), seen[0].len());
        for (a, b) in seen[0].iter().zip(other) {
            assert!(same_bits(a, b));
        }
    }
    Ok(())
}

/// The links of the hierarchy of `entity`.
fn links(world: &mut World, entity: EntityHandle) -> Result<HierarchyLinks, EcsError> {
    let mut state = QueryState::<&HierarchyLinks>::new(world.types())?;
    Ok(*world.query(&mut state, WorldVersion(0))?.get(entity)?)
}

/// X, the only child of P1, moved under P2, an entity alone, by a link taken off and given
/// again in one application: its links are the same bits (the same tree number taken again,
/// the same rank, no sibling nor child), its placement did not move, nor did the global
/// placement of P2; its link to its parent did, and it is computed again, in both forms.
#[test]
fn a_child_moved_under_another_parent_is_recomputed() -> Outcome {
    for costs in [DIRTY_TREES, LEVELS] {
        let mut world = test_world(costs)?;
        let first = spawn(&mut world, placement([10.0, 0.0, 0.0], 0.3, [1.0; 3]), None)?;
        let child = spawn(
            &mut world,
            placement([1.0, 2.0, 3.0], 0.2, [1.0, 2.0, 1.0]),
            Some(first),
        )?;
        let second = spawn(&mut world, placement([-5.0, 4.0, 0.0], 0.7, [2.0; 3]), None)?;
        world.run(&PROPAGATE)?;
        let before = links(&mut world, child)?;
        order(&mut world, child, 3, second)?;
        world.run(&REARRANGE)?;
        assert_eq!(world.parent_of(child)?, Some(second));
        assert_eq!(links(&mut world, child)?, before);
        world.run(&PROPAGATE)?;
        let held = global(&mut world, child)?;
        assert!(same_bits(&held, &recursive(&mut world, child)?));
    }
    Ok(())
}
