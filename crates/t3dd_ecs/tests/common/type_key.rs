//! The key of a type in a world, as the tests read it, written once.

use t3dd_ecs::{Component, ComponentKey, EcsError, World};

/// The key of the type `T` in `world`.
pub fn key<T: Component>(world: &World) -> Result<ComponentKey, EcsError> {
    world.types().key_of::<T>().ok_or(EcsError::UnknownType)
}
