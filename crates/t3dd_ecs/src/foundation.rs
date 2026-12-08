//! The systems the world brings itself for the types of a build (`docs/design/ecs.md`):
//! today the propagation of the placement, whose types every registry declares first. The
//! template of a step puts them
//! first among its systems, with no flag of presence; a system of the foundation added later
//! enters every graph through this one list.

use crate::registry::frozen::FrozenTypes;
use crate::spatial::PROPAGATE;
use crate::stage::SystemDecl;

/// The systems of the foundation, in their fixed order.
static FOUNDATION: [&SystemDecl; 1] = [&PROPAGATE];

/// The systems the world brings itself for the frozen types `_types`, in a fixed order: the
/// propagation of the placement, whose types and table every registry holds from its making
/// (docs/design/ecs.md amendment 27 point 6), so the same list for every build. Off a frame,
/// nothing allocated.
pub fn foundation_systems(_types: &FrozenTypes) -> &'static [&'static SystemDecl] {
    &FOUNDATION
}

#[cfg(test)]
mod tests {
    use super::foundation_systems;
    use crate::registry::frozen::TypeRegistry;
    use crate::spatial::PROPAGATE;

    /// The module `spatial` is of the socle (docs/design/ecs.md amendment 27 point 6): a
    /// registry of no module holds its types and its table, so every world propagates.
    #[test]
    fn every_registry_brings_the_propagation() {
        let Ok(types) = TypeRegistry::new().freeze() else {
            panic!("a registry of no module freezes");
        };
        let systems = foundation_systems(&types);
        assert_eq!(systems.len(), 1);
        assert!(core::ptr::eq(systems[0], &PROPAGATE));
    }
}
