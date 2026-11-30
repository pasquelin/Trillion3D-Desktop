//! A world whose rows were made, then destroyed, as the tests of the trim make it, written once.

use t3dd_ecs::{EcsError, EntityHandle, World};

/// The rows made, then destroyed: their chunks, emptied, pass the reserve of a column by many.
pub const EMPTIED_ROWS: u16 = 10_000;

/// Makes `EMPTIED_ROWS` rows in `world`, each by `make` given its rank, then destroys them
/// all: their chunks, emptied, are what a trim gives back.
pub fn empty_after_rows(
    world: &mut World,
    make: &mut dyn FnMut(&mut World, u16) -> Result<EntityHandle, EcsError>,
) -> Result<(), EcsError> {
    let made = (0..EMPTIED_ROWS)
        .map(|at| make(world, at))
        .collect::<Result<Vec<EntityHandle>, EcsError>>()?;
    for entity in made {
        world.destroy_now(entity)?;
    }
    Ok(())
}
