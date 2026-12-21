//! The systems every world brings itself (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`): today the propagation of the
//! placement, whose types every registry declares first. The
//! template of a step puts them first among its systems, with no flag of presence; a system of
//! the foundation added later enters every graph through this one list.

use crate::spatial::PROPAGATE;
use crate::stage::SystemDecl;

/// The systems of the foundation, in their fixed order.
static FOUNDATION: [&SystemDecl; 1] = [&PROPAGATE];

/// The systems every world brings itself, in a fixed order: the propagation of the placement,
/// whose types and table every registry holds from its making (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md amendment 27
/// point 6), so the same list for every build. Off a frame, nothing allocated.
pub fn foundation_systems() -> &'static [&'static SystemDecl] {
    &FOUNDATION
}

#[cfg(test)]
mod tests {
    use super::foundation_systems;
    use crate::spatial::PROPAGATE;

    /// The module `spatial` is of the socle (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md amendment 27 point 6): every
    /// world propagates its placement.
    #[test]
    fn every_registry_brings_the_propagation() {
        let systems = foundation_systems();
        assert_eq!(systems.len(), 1);
        assert!(core::ptr::eq(systems[0], &PROPAGATE));
    }
}
