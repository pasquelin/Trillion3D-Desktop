//! The motion the tests of the publication play, shared by the tests of the crate and those of
//! integration: a component that moves its entity on the first axis, and the system that moves
//! it at every step.

use t3dd_ecs::spatial::Placement;
use t3dd_ecs::{Component, ComponentSet, EcsError, Query, component_set, system};
use t3dd_math::WorldPosition;

/// How far an entity that drifts moves at each step.
#[derive(Clone, Copy, Default, t3dd_reflect::Reflect, Component)]
#[reflect(name = "publish_test.drift")]
pub(crate) struct Drift {
    pub(crate) metres: f64,
}

/// The types of the motion.
pub(crate) static DRIFT_TYPES: ComponentSet = component_set!(publish_test: Drift);

/// Moves each entity that drifts by its distance on the first axis, at every step.
#[system(module = "publish_test", always)]
pub(crate) fn drift(mut rows: Query<'_, (&Drift, &mut Placement)>) -> Result<(), EcsError> {
    rows.for_each_chunk(|view| {
        let (drifts, mut placements) = view.split();
        placements.write_tracked_with(drifts, |placement, drift| {
            let [x, y, z] = placement.position.to_array();
            Placement {
                position: WorldPosition::from_array([x + drift.metres, y, z]),
                ..*placement
            }
        });
    })
}
