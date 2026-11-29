//! The rows of a type marked in a world, as the tests count them, written once.

use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::{ComponentKey, EcsError, World};

/// The rows of the type of `key` marked after `since`, as `changed_rows` reads them.
pub fn changed(world: &World, key: ComponentKey, since: WorldVersion) -> Result<u64, EcsError> {
    Ok(world
        .changed_rows(key, since)
        .for_each(&mut |_, _| {})?
        .rows_read)
}
