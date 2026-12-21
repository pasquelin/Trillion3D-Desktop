//! The hierarchy changed by deferred changes, recorded by a system of the phase that
//! simulates during a step: the keeper follows them at the point of application, and the
//! propagation of the phase that reacts finds the trees as they are, the same to the bit in
//! both forms and on any count of workers.

use std::sync::OnceLock;
use t3dd_base::test_support::Outcome;

use t3dd_ecs::spatial::{GlobalPlacement, PROPAGATE, ParentLink, PropagationCosts, SPATIAL_TYPES};
use t3dd_ecs::{
    Component, ComponentKey, ComponentSet, DeferredWriter, EcsError, EntityHandle, Query,
    TestWorld, World, component_set, system,
};
use t3dd_reflect::Reflect;

use crate::runner::{Machine, Runner};
use crate::support::{
    DIRTY_TREES, LEVELS, exact, forest, links, place, placement, reacting, same_everywhere, spawn,
    world_of,
};

/// An order to the system `rearrange`: what to do to its entity at the next step.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect, Component)]
#[reflect(name = "rearrange.order", default)]
pub struct Order {
    /// 0: attach under `other`; 1: detach; 2: destroy; 3: move under `other`, the link taken
    /// off and given again in one application; 4: attach under `other`, and destroy `other`,
    /// in one application.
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

/// The systems of the phase that simulates in the graphs of these tests.
static SIMULATE: [&t3dd_ecs::SystemDecl; 1] = [&REARRANGE];

/// The keys of `ParentLink` and of `Order`, read once by the test before the steps.
static KEYS: OnceLock<(ComponentKey, ComponentKey)> = OnceLock::new();

/// Carries out the orders by deferred changes: a link given or taken off, an entity destroyed;
/// the order taken off. Each row the view gives says itself: the records of a row are keyed by
/// it (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md amendment 35 point 1).
#[system(module = "rearrange", always)]
pub fn rearrange(
    mut orders: Query<'_, &Order>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let &(parent_key, order_key) = KEYS.get().ok_or(EcsError::UnknownType)?;
    orders.for_each_chunk(|view| {
        let rows = view.rows();
        for ((_, entity), order) in rows.zip(view.split()) {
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
                4 => {
                    deferred.insert(
                        entity,
                        ParentLink {
                            parent: order.other,
                        },
                    );
                    deferred.destroy(order.other);
                    deferred.remove(entity, order_key);
                }
                _ => deferred.destroy(entity),
            }
        }
    })
}

/// A world of the module `spatial` and of the orders, keeping its hierarchy, by `costs`.
fn world(costs: PropagationCosts) -> Outcome<World> {
    Ok(test_world(costs)?.into_world())
}

/// `world`, as a test world.
fn test_world(costs: PropagationCosts) -> Outcome<TestWorld> {
    let mut world = world_of(&[&SPATIAL_TYPES, &ORDERS])?;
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
/// forms compared after attachments, detachments and destructions (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md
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
        let mut machine = Machine::with_shape(&mut runner, world, reacting(&SIMULATE))?;
        machine.play(1)?;
        let before = machine.world()?.hierarchy_status()?;
        // Attach some roots under others made before them, detach some, destroy some. A link
        // written over a link held is no change of structure the world records: only the roots
        // are attached.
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
            globals.push(exact(world, entity)?);
        }
        seen.push(globals);
        machine.release()?;
    }
    same_everywhere(&seen);
    Ok(())
}

/// X, the only child of P1, moved under P2, an entity alone, by a link taken off and given
/// again in one application: its links are the same bits (its node number kept, no sibling
/// nor child), its placement did not move, nor did the global
/// placement of P2; its link to its parent did, and it is computed again. The form by depths
/// proves it; in series, P2 gains links of its own and its subtree is computed whatever the
/// link, so that round proves only that the result is exact. Then P2 destroyed: X becomes a
/// root and keeps its own child; its depth changes, and it is computed again.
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
        let before = links(&mut world, child)?.ok_or("the links of the child")?;
        order(&mut world, child, 3, second)?;
        world.run(&REARRANGE)?;
        assert_eq!(world.parent_of(child)?, Some(second));
        assert_eq!(links(&mut world, child)?, Some(before));
        world.run(&PROPAGATE)?;
        exact(&mut world, child)?;
        let grandchild = spawn(
            &mut world,
            placement([0.0, 1.0, 0.0], 0.1, [1.0; 3]),
            Some(child),
        )?;
        world.run(&PROPAGATE)?;
        world.destroy_now(second)?;
        assert_eq!(world.parent_of(child)?, None);
        world.run(&PROPAGATE)?;
        exact(&mut world, child)?;
        exact(&mut world, grandchild)?;
    }
    Ok(())
}

/// An entity attached by a system under a parent the same system destroys, in one application:
/// a detachment, not a refusal (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md amendment 29 point 7): nothing counted, the
/// entity alone, its global placement its own; in both forms.
#[test]
fn a_child_of_a_parent_destroyed_in_the_same_application_is_not_refused() -> Outcome {
    for costs in [DIRTY_TREES, LEVELS] {
        let mut world = test_world(costs)?;
        let parent = spawn(&mut world, placement([10.0, 0.0, 0.0], 0.3, [1.0; 3]), None)?;
        let child = spawn(&mut world, placement([1.0, 2.0, 3.0], 0.2, [1.0; 3]), None)?;
        world.run(&PROPAGATE)?;
        order(&mut world, child, 4, parent)?;
        world.run(&REARRANGE)?;
        assert!(!world.contains(parent));
        assert_eq!(world.parent_of(child)?, None);
        assert_eq!(world.hierarchy_status()?.links_refused, 0);
        world.run(&PROPAGATE)?;
        exact(&mut world, child)?;
    }
    Ok(())
}
