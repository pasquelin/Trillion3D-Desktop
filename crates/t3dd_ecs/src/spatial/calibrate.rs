//! The calibration of the propagation (docs/design/ecs.md §3.12): on the machine where the
//! world runs, out of a frame, the cost of one node by each form, timed on a synthetic
//! hierarchy, so that the choice between them at each step follows this machine and no
//! threshold written for another. A pure function of the types and the rules of a world: a
//! task of the frame workers runs it, before the first batch and again when the topology of
//! the machine changes, and the world receives the costs (`World::set_propagation_costs`).

use t3dd_base::MonotonicClock;
use t3dd_math::{AXES, Quat, Vec3, WorldPosition};

use crate::entity::ReflectedValues;
use crate::entity::world::World;
use crate::registry::decl::Component;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::registry::rules::EcsRules;
use crate::spatial::keeper::SpatialKeys;
use crate::spatial::placement::{GlobalPlacement, ParentLink, Placement};
use crate::spatial::propagate::{PropagationForm, Ran, Run, Stores, Work};
use crate::spatial::table::{HierarchyTable, PropagationCosts};

/// The synthetic hierarchy the calibration times: one tree of `nodes` nodes, each parent with
/// `children` children (a complete tree, its depth the logarithm of `nodes` in base
/// `children`), each form timed `rounds` times after one run that writes every row, the
/// fastest kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CalibrationShape {
    /// The nodes of the tree.
    pub nodes: u32,
    /// The children of each parent.
    pub children: u32,
    /// The timed runs of each form.
    pub rounds: u32,
}

/// The cost of one node by each form of the propagation on this machine, timed on a world of
/// the types `types` made with `rules` (they must hold the module `spatial`), shaped by
/// `shape`. Out of a frame: it makes a world of its own, then drops it.
///
/// # Errors
///
/// The types do not hold the module `spatial` (`UnknownType`), the shape is empty
/// (`NoSuchRow`), or the world could not be made.
pub fn calibrate_propagation(
    types: &FrozenTypes,
    rules: &EcsRules,
    shape: CalibrationShape,
) -> Result<PropagationCosts, EcsError> {
    if shape.nodes == 0 || shape.children == 0 || shape.rounds == 0 {
        return Err(EcsError::NoSuchRow);
    }
    let keys = SpatialKeys::of(types).ok_or(EcsError::UnknownType)?;
    let mut world = World::new(types, rules)?;
    world.keep_hierarchy()?;
    let mut made = Vec::with_capacity(usize::try_from(shape.nodes).unwrap_or(0));
    for node in 0..shape.nodes {
        let placement = Placement {
            position: WorldPosition::from_array([f64::from(node); AXES]),
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        };
        let global = GlobalPlacement::default();
        let parent = node
            .checked_sub(1)
            .map(|before| before / shape.children)
            .and_then(|parent| made.get(usize::try_from(parent).ok()?).copied());
        let entity = match parent {
            Some(parent) => world.create_now(&mut ReflectedValues(&[
                (Placement::DECL, &placement),
                (GlobalPlacement::DECL, &global),
                (ParentLink::DECL, &ParentLink { parent }),
            ]))?,
            None => world.create_now(&mut ReflectedValues(&[
                (Placement::DECL, &placement),
                (GlobalPlacement::DECL, &global),
            ]))?,
        };
        made.push(entity);
    }
    let table = world.resource::<HierarchyTable>()?;
    let run = Run {
        cells: &world.cells,
        keys,
        version: world.version().0,
        since: 0,
        table: &table,
    };
    let stores = Stores::borrow(&run)?;
    let mut work = Work::default();
    let clock = MonotonicClock::start();
    let mut fastest = |form: PropagationForm| -> Result<u64, EcsError> {
        work.mark_all(&table);
        let mut ran = Ran::default();
        work.trees(&run, &stores, form, &mut ran)?;
        let mut best = u64::MAX;
        for _ in 0..shape.rounds {
            let start = clock.now();
            work.trees(&run, &stores, form, &mut ran)?;
            best = best.min(clock.now().saturating_since(start).0);
        }
        Ok(best)
    };
    let dirty = fastest(PropagationForm::DirtyTrees)?;
    let levels = fastest(PropagationForm::Levels)?;
    let per_node =
        |nanos: u64| f64::from(u32::try_from(nanos).unwrap_or(u32::MAX)) / f64::from(shape.nodes);
    Ok(PropagationCosts {
        dirty_trees_ns: per_node(dirty),
        levels_ns: per_node(levels),
    })
}

impl World {
    /// Gives the world the costs of the propagation calibrated on this machine
    /// (`calibrate_propagation`): the choice of its form reads them from its next run.
    pub fn set_propagation_costs(&mut self, costs: PropagationCosts) -> Result<(), EcsError> {
        self.resource_mut::<HierarchyTable>()?.costs = Some(costs);
        Ok(())
    }
}
