//! The entities of a world that hold a type, gathered by the programs of tests that play rounds and
//! destroy what each made: written once.

use t3dd_ecs::query::QueryState;
use t3dd_ecs::{Component, EcsError, EntityHandle, World};

/// Every entity of `world` that holds a `T`, in `found`, emptied first: those of a round, each
/// made with one.
pub fn holders_of<T: Component>(
    world: &mut World,
    state: &mut QueryState<&'static T>,
    found: &mut Vec<EntityHandle>,
) -> Result<(), EcsError> {
    found.clear();
    let since = world.version();
    world
        .query(state, since)?
        .for_each_chunk(|view| found.extend_from_slice(view.entities()))
}
