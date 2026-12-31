//! The filling of a batch off the frame (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md §3.11, step 3; §3.12, step 8): a
//! job in steps of the scheduler (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.13), which owns its inputs and its
//! outputs, never touches a world, writes one object at a time and gives way as soon as
//! `should_yield` asks, reads `is_cancelled` between two steps. Its end goes back to the track
//! by `WorkReturn`: the module (lot scene-L7) makes it an internal continuation, which the
//! boundary of the track deposits for its scene node.

use t3dd_base::{HasErrorCode, TrackId};
use t3dd_command::JobStep;
use t3dd_ecs::CreationBatch;
use t3dd_tasks::{SteppedJob, TaskContext};

use crate::load::LoadReport;
use crate::project::ProjectionError;
use crate::project::apply::FillOrder;
use crate::project::plan::{BatchFill, FillInputs};
use crate::project::resource::{FilledProjection, TrackWork};

/// How the end of a job of the scene goes back to its track.
pub trait WorkReturn: Send {
    /// Gives `work` to the track `track`: its boundary deposits it (`project::deposit`) and
    /// raises its flag (`PendingFlags::raise`).
    fn give(&mut self, track: TrackId, work: TrackWork);

    /// A loading for the track `track` ended before reaching it: refused with its report, or
    /// cancelled (`None`). Nothing reached the world; the command that asked it answers.
    fn failed(&mut self, track: TrackId, refusal: Option<(ProjectionError, LoadReport)>);
}

/// The filling of the batch of a projection whose handles are reserved.
pub struct FillJob {
    track: TrackId,
    order: Option<FillOrder>,
    batch: Option<CreationBatch>,
    fill: BatchFill,
    back: Box<dyn WorkReturn>,
}

impl FillJob {
    /// The filling of `order`, for the track `track`; its end given by `back`.
    pub fn new(track: TrackId, order: FillOrder, back: Box<dyn WorkReturn>) -> Self {
        Self {
            track,
            order: Some(order),
            batch: None,
            fill: BatchFill::new(),
            back,
        }
    }

    /// Gives back the handles of the order, unfilled: the node gives them back to the world.
    fn fail(&mut self) {
        if let Some(FillOrder { prepared, handles }) = self.order.take() {
            let (document, slice) = (prepared.document, prepared.options.reserve_chunk);
            // What it held goes before its word: the node then holds its versions alone, and
            // changes them in place.
            drop(prepared);
            self.batch = None;
            self.back.give(
                self.track,
                TrackWork::FillFailed {
                    document,
                    handles,
                    slice,
                },
            );
        }
    }

    /// One step: the batch begun, then objects filled until the scheduler asks to yield.
    /// Whether the filling is done; an error ends it in fault.
    fn advance(&mut self, ctx: &TaskContext<'_>) -> Result<bool, ProjectionError> {
        let Some(order) = self.order.as_ref() else {
            return Ok(true);
        };
        let prepared = &order.prepared;
        let batch = match &mut self.batch {
            Some(batch) => batch,
            empty @ None => empty.insert(self.fill.begin(
                &prepared.plan,
                &prepared.types,
                &order.handles,
            )?),
        };
        let inputs = FillInputs {
            plan: &prepared.plan,
            handles: &order.handles,
            resolution: &prepared.resolution,
            sources: &*prepared.sources,
            projected: prepared.projected.as_deref(),
        };
        self.fill.fill(&inputs, batch, &mut || ctx.should_yield())
    }
}

impl SteppedJob for FillJob {
    fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep {
        if ctx.is_cancelled() {
            self.fail();
            return JobStep::Done;
        }
        match self.advance(ctx) {
            Ok(false) => JobStep::Continue,
            Ok(true) => {
                if let (Some(order), Some(batch)) = (self.order.take(), self.batch.take()) {
                    let FillOrder { prepared, handles } = order;
                    // The entity of each object, known from the handles reserved in advance:
                    // made here, off the frame.
                    let made = prepared.plan.map_of(&handles);
                    self.back.give(
                        self.track,
                        TrackWork::Filled(Box::new(FilledProjection {
                            prepared,
                            handles,
                            batch,
                            dangling: self.fill.dangling(),
                            made,
                        })),
                    );
                }
                JobStep::Done
            }
            Err(error) => {
                t3dd_journal::journal!(
                    error,
                    crate::CHANNEL,
                    "{}: the filling of a projection for the track {} failed",
                    error.code(),
                    self.track
                );
                self.fail();
                JobStep::Done
            }
        }
    }

    fn name(&self) -> &'static str {
        "scene.fill"
    }
}

impl Drop for FillJob {
    /// A job dropped before its end (the scheduler stopped, a step that panicked) gives back
    /// the handles it was given: the node gives them back to the world.
    fn drop(&mut self) {
        self.fail();
    }
}
