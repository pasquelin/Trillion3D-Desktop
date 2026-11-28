//! The systems the world brings itself for the types of a build (`docs/design/ecs.md`
//! amendment 31 point 17): today the propagation of the placement, when the types of the module
//! `spatial` are frozen there. The template of a step puts them first among its systems, with no
//! flag of presence; a system of the foundation added later enters every graph through this
//! one list.

use crate::registry::frozen::FrozenTypes;
use crate::spatial::{HierarchyTable, PROPAGATE, SPATIAL_TYPES};
use crate::stage::SystemDecl;

/// The systems of the foundation of a build that holds the module `spatial`, in their fixed
/// order.
static WITH_SPATIAL: [&SystemDecl; 1] = [&PROPAGATE];

/// The systems the world brings itself for the frozen types `types`, in a fixed order: the
/// propagation of the placement when every type of the module `spatial` and its table are
/// there, none otherwise. Off a frame, nothing allocated.
pub fn foundation_systems(types: &FrozenTypes) -> &'static [&'static SystemDecl] {
    let spatial = SPATIAL_TYPES
        .components
        .iter()
        .all(|decl| types.key_of_decl(decl).is_some())
        && types.resources().key_of::<HierarchyTable>().is_some();
    if spatial { &WITH_SPATIAL } else { &[] }
}

#[cfg(test)]
mod tests {
    use super::foundation_systems;
    use crate::registry::frozen::TypeRegistry;
    use crate::spatial::{PROPAGATE, SPATIAL_RESOURCES, SPATIAL_TYPES};

    #[test]
    fn the_foundation_lists_the_propagation_when_its_types_are_there() {
        let mut registry = TypeRegistry::new();
        registry.declare(&SPATIAL_TYPES);
        registry.declare_resources(&SPATIAL_RESOURCES);
        let Ok(types) = registry.freeze() else {
            panic!("the types of the module spatial freeze");
        };
        let systems = foundation_systems(&types);
        assert_eq!(systems.len(), 1);
        assert!(core::ptr::eq(systems[0], &PROPAGATE));
    }

    #[test]
    fn the_foundation_is_empty_without_them() {
        let Ok(types) = TypeRegistry::new().freeze() else {
            panic!("a registry of no module freezes");
        };
        assert!(foundation_systems(&types).is_empty());
        // The components without the table of the hierarchy: the propagation has no table to
        // read, so it is not listed.
        let mut registry = TypeRegistry::new();
        registry.declare(&SPATIAL_TYPES);
        let Ok(types) = registry.freeze() else {
            panic!("the components of the module spatial freeze");
        };
        assert!(foundation_systems(&types).is_empty());
    }
}
