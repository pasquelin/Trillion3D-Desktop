//! The value of a component read through the reflection, as the tests read it, written once.

use t3dd_ecs::test_support::type_key;
use t3dd_ecs::{Component, EcsError, EntityHandle, World};

/// The value of the type `T` of `entity`, read through the reflection.
pub fn read<T: Component + Copy>(world: &World, entity: EntityHandle) -> Result<T, EcsError> {
    let key = type_key::<T>(world)?;
    let value = world.read_reflected(entity, key)?;
    t3dd_reflect::value_as::<T>(&*value)
        .copied()
        .ok_or(EcsError::WrongType)
}
