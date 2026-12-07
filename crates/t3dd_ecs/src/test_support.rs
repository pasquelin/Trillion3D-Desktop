//! What the tests of this crate and of the crates that declare components share, and nothing the
//! crate ships (docs/regles/07-conventions-rust.md, the section on the test aids shared between
//! crates).

use crate::{ComponentSet, EcsError, FrozenTypes, TypeRegistry};

/// The types of the modules `sets`, declared in this order, frozen.
pub fn types_of(sets: &[&'static ComponentSet]) -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    for set in sets {
        registry.declare(set);
    }
    registry.freeze()
}
