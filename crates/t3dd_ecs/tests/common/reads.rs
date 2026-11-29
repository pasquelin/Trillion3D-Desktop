//! The reads of a world the tests of the switches make, written once.

use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::{Component, ComponentKey, EcsError, World};

/// The key of the type `T` in `world`.
pub fn key<T: Component>(world: &World) -> Result<ComponentKey, EcsError> {
    world.types().key_of::<T>().ok_or(EcsError::UnknownType)
}

/// The rows of the type of `key` marked after `since`, as `changed_rows` reads them.
pub fn changed(world: &World, key: ComponentKey, since: WorldVersion) -> Result<u64, EcsError> {
    Ok(world
        .changed_rows(key, since)
        .for_each(&mut |_, _| {})?
        .rows_read)
}
