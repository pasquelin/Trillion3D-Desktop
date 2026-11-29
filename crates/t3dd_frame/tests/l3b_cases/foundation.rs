//! The systems the world brings itself for its types, in the graph of a step
//! (`docs/design/frame.md` §3.7): the propagation of the placement enters the graph of a world
//! whose types hold the module `spatial`, once, first among the systems of its phase; a world
//! without them has none.

use t3dd_ecs::TypeRegistry;
use t3dd_ecs::spatial::{PROPAGATE, SPATIAL_RESOURCES, SPATIAL_TYPES};
use t3dd_frame::step::{StepGraph, StepVariant};

use super::STEP_RESOURCES;
use super::trial::{SECOND, THIRD, TRIAL, assemble, core, trial_world};
use crate::l2_common::facts::test_rules;
use crate::l2_common::{within, world_of};

/// The names of the nodes of `graph`, in their order.
fn names(graph: &StepGraph) -> Vec<&'static str> {
    graph.spec().nodes.iter().map(|node| node.name).collect()
}

#[test]
fn foundation_systems_lead_their_phase() {
    within(|| {
        let mut types = TypeRegistry::new();
        types.declare(&TRIAL);
        types.declare_resources(&STEP_RESOURCES);
        types.declare(&SPATIAL_TYPES);
        types.declare_resources(&SPATIAL_RESOURCES);
        let placed = world_of(&types, &test_rules());
        // A system of the simulation and one of the reactions, the phase of the propagation.
        let systems = [core(&SECOND), core(&THIRD)];
        let nodes = names(&assemble(&placed, &systems, StepVariant::default()));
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
        // A world without the types of the placement: no propagation.
        let nodes = names(&assemble(&trial_world(), &systems, StepVariant::default()));
        assert!(!nodes.contains(&propagate), "{nodes:?}");
    });
}
