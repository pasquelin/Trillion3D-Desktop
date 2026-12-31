//! The exclusive nodes of the world inside the graph of a step (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` §3.7,
//! `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `003-architecture-crates-identites-et-stockage.md` precision 22 point 9): the world's own nodes (a point of application, an
//! exclusive system) take the world as the input of their run, while a lot of steps carries
//! the whole `TrackLot`; `OnWorld` hands them the world of the lot. One downcast and one call.

use core::any::Any;

use t3dd_tasks::{BindError, ExclusiveOutcome, ExclusiveTask, RunInput, TaskContext, TaskFault};

use super::codes;
use crate::conductor::TrackLot;

/// An exclusive node of the world, run on the world of the lot of its track.
pub struct OnWorld(pub Box<dyn ExclusiveTask>);

impl ExclusiveTask for OnWorld {
    fn run(
        &self,
        ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let lot = lot_of(input)?;
        self.0.run(ctx, &mut lot.world)
    }

    fn bind(&mut self, binding: &mut dyn Any) -> Result<(), BindError> {
        self.0.bind(binding)
    }
}

/// The lot of a track, in the input of a run.
#[inline]
pub(crate) fn lot_of(input: &mut dyn RunInput) -> Result<&mut TrackLot, TaskFault> {
    input
        .as_any_mut()
        .downcast_mut::<TrackLot>()
        .ok_or(TaskFault {
            code: codes::NODE_INPUT_NOT_LOT,
        })
}
