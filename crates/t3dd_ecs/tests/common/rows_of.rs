//! The count of the rows of one type a query of a world walks, which the tests of the worlds of
//! L6a and L6c read, written once.

use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::QueryState;
use t3dd_ecs::{Component, EcsError, World};

/// The rows of `T` a query of the world walks.
pub fn rows_of<T: Component>(world: &mut World) -> Result<u32, EcsError> {
    let mut state = QueryState::<&T>::new(world.types())?;
    let mut rows = 0_u32;
    world
        .query(&mut state, WorldVersion(0))?
        .for_each(|_| rows += 1)?;
    Ok(rows)
}
