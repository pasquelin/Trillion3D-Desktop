//! The systems the world brings itself for its types, in the graph of a step
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` §3.7): the propagation of the placement enters the graph of every
//! world, whose types all hold the module `spatial` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 6), once, first
//! among the systems of its phase.

use t3dd_ecs::TypeRegistry;
use t3dd_ecs::spatial::PROPAGATE;
use t3dd_frame::step::{StepSystem, StepVariant};

use super::STEP_RESOURCES;
use super::trial::node_names;
use super::trial::{SECOND, THIRD, TRIAL, assemble, trial_world};
use crate::l2_common::facts::test_rules;
use crate::l2_common::{within, world_of};

#[test]
fn foundation_systems_lead_their_phase() {
    within(|| {
        let mut types = TypeRegistry::new();
        types.declare(&TRIAL);
        types.declare_resources(&STEP_RESOURCES);
        let placed = world_of(&types, &test_rules());
        // A system of the simulation and one of the reactions, the phase of the propagation.
        let systems = [StepSystem::core(&SECOND), StepSystem::core(&THIRD)];
        let nodes = node_names(&assemble(&placed, &systems, StepVariant::default()));
        let at = |name: &str| nodes.iter().position(|node| *node == name);
        let propagate = PROPAGATE.name;
        assert_eq!(
            nodes.iter().filter(|node| **node == propagate).count(),
            1,
            "{nodes:?}"
        );
        // After the phase before it, before the systems of the modules of its own phase.
        let (Some(second), Some(propagation), Some(third)) =
            (at(SECOND.name), at(propagate), at(THIRD.name))
        else {
            panic!("the three systems are in the graph: {nodes:?}");
        };
        assert!(second < propagation, "{nodes:?}");
        assert!(propagation < third, "{nodes:?}");
        // No world is without the types of the placement any more: the trial world too has
        // its propagation, once.
        let nodes = node_names(&assemble(&trial_world(), &systems, StepVariant::default()));
        assert_eq!(
            nodes.iter().filter(|node| **node == propagate).count(),
            1,
            "{nodes:?}"
        );
    });
}
