//! The filling of a batch off the frame (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md §3.11, step 3; §3.12, step 8): a
//! job in steps of the scheduler (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.13), which owns its inputs and its
//! outputs, never touches a world, writes one object at a time and gives way as soon as
//! `should_yield` asks, reads `is_cancelled` between two steps. Its end goes back to the track
//! by `WorkReturn`: the module (lot scene-L7) makes it an internal continuation, which the
//! boundary of the track deposits for its scene node.

use t3dd_base::TrackId;
use t3dd_command::JobStep;
use t3dd_tasks::{SteppedJob, TaskContext};

use crate::document::DocumentKey;
use crate::load::LoadReport;
use crate::project::ProjectionError;
use crate::project::feed::{FillOrder, FillStep};
use crate::project::resource::TrackWork;

/// How the end of a job of the scene goes back to its track.
pub trait WorkReturn: Send {
    /// Gives `work` to the track `track`: its boundary deposits it (`project::deposit`) and
    /// raises its flag (`PendingFlags::raise`).
    fn give(&mut self, track: TrackId, work: TrackWork);

    /// A loading for the track `track` ended before reaching it: refused with its report, or
    /// cancelled (`None`). Nothing reached the world; the command that asked it answers.
    fn failed(&mut self, track: TrackId, refusal: Option<(ProjectionError, LoadReport)>);

    /// The filling for the track `track` waits for handles the node has not reserved yet: its
    /// job ended with nothing to deposit, the node starts another (`SceneService::fill`).
    fn parked(&mut self, track: TrackId) {
        let _ = track;
    }
}

/// The filling of the batch of a projection, from its first handles reserved.
pub struct FillJob {
    track: TrackId,
    document: DocumentKey,
    /// The filling between two steps: the one under way has it, and a step that panics loses it.
    order: Option<FillOrder>,
    /// Whether its end is said.
    ended: bool,
    back: Box<dyn WorkReturn>,
}

impl FillJob {
    /// The filling of `order`, for the track `track`; its end given by `back`.
    pub fn new(track: TrackId, order: FillOrder, back: Box<dyn WorkReturn>) -> Self {
        Self {
            track,
            document: order.document(),
            order: Some(order),
            ended: false,
            back,
        }
    }

    /// Says, unless its end is said, that the filling does not go on: the node gives its handles
    /// back to the world.
    fn fail(&mut self) {
        // What it held goes before its word (`FillOrder::refused`).
        self.order = None;
        if !core::mem::replace(&mut self.ended, true) {
            let document = self.document;
            self.back
                .give(self.track, TrackWork::FillFailed { document });
        }
    }
}

impl SteppedJob for FillJob {
    fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep {
        if ctx.is_cancelled() {
            self.fail();
            return JobStep::Done;
        }
        let Some(order) = self.order.take() else {
            return JobStep::Done;
        };
        match order.advance(&mut || ctx.should_yield()) {
            FillStep::Yielded(order) => {
                self.order = Some(order);
                JobStep::Continue
            }
            FillStep::Ended(work) => {
                self.ended = true;
                self.back.give(self.track, work);
                JobStep::Done
            }
            FillStep::Parked => {
                self.ended = true;
                self.back.parked(self.track);
                JobStep::Done
            }
        }
    }

    fn name(&self) -> &'static str {
        "scene.fill"
    }
}

impl Drop for FillJob {
    /// A job dropped before its end (the scheduler stopped, a step that panicked) still says it
    /// ended: the node that waits for it would wait for ever.
    fn drop(&mut self) {
        self.fail();
    }
}
