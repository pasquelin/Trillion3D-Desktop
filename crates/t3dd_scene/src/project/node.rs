//! Node S4, « scene projection », of a track's service batch (docs/design/scene.md §3.11,
//! §3.15; frame.md §3.8 and amendment 20 point 184; core.md amendment 25 point 125): an
//! exclusive node of the template of service, at the place `BeforeTrim`, rank 1, after node S3
//! of the modules. It holds the world of its track in `&mut` while no other node runs, and does
//! the scene's work there under the budget of the node: `ecs.apply.batch_budget_fraction` of the
//! nominal step of the track. It is a node of the template, not of a module: while the module
//! `scene` is off, it leaves at once — one call per service batch.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use t3dd_base::{HasErrorCode, NanoDuration};
use t3dd_frame::conductor::TrackLot;
use t3dd_frame::service::{ServicePlace, ServiceTemplate};
use t3dd_tasks::{ExclusiveOutcome, ExclusiveTask, RunInput, TaskContext, TaskFault};

use crate::project::apply::{SCENE_OWNER, SceneService, apply_pending};
use crate::project::pending::PendingFlags;
use crate::project::resource::has_work;

/// Fixed (format): the name of node S4, as `task.graph.list` shows it.
pub const SCENE_NODE: &str = "scene.projection";

/// Fixed (structure): the rank of node S4 at the place `BeforeTrim`: after node S3 of the
/// modules, at rank 0 (core.md amendment 25 point 125).
pub const SCENE_NODE_RANK: u8 = 1;

/// Node S4 of a track's service batch.
pub struct SceneNode {
    service: Arc<dyn SceneService>,
    flags: Arc<PendingFlags>,
    switched_on: Arc<AtomicBool>,
}

impl SceneNode {
    /// The node, with what the scene asks of its host (`service`), the flags the conductor
    /// reads (`flags`), and whether the module `scene` is on (`switched_on`, written by its
    /// host).
    pub fn new(
        service: Arc<dyn SceneService>,
        flags: Arc<PendingFlags>,
        switched_on: Arc<AtomicBool>,
    ) -> Self {
        Self {
            service,
            flags,
            switched_on,
        }
    }
}

/// The template `template` with node S4 at its place: what the facade passes to the recipe of
/// the graphs of a track, the main one and the others.
#[must_use]
pub fn with_scene_node(template: ServiceTemplate, node: SceneNode) -> ServiceTemplate {
    template.with_node(
        ServicePlace::BeforeTrim(SCENE_NODE_RANK),
        SCENE_NODE,
        SCENE_OWNER,
        Box::new(node),
    )
}

impl ExclusiveTask for SceneNode {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        if !self.switched_on.load(Ordering::Acquire) {
            return Ok(ExclusiveOutcome::Continue);
        }
        let Some(lot) = input.as_any_mut().downcast_mut::<TrackLot>() else {
            return Err(TaskFault {
                code: t3dd_frame::step::codes::NODE_INPUT_NOT_LOT,
            });
        };
        let track = lot.track();
        let step_ns = lot.plan.step.duration_ns;
        let TrackLot { world, service, .. } = lot;
        if !has_work(world) {
            self.flags.lower(track);
            return Ok(ExclusiveOutcome::Continue);
        }
        let fraction = world.rules().apply_batch_budget_fraction;
        let budget = NanoDuration(t3dd_base::noise::whole_of(
            t3dd_base::noise::real(step_ns) * fraction,
        ));
        match apply_pending(track, world, budget, &*self.service) {
            Ok(progress) => {
                service.progress = service.progress.saturating_add(progress.work());
                if !progress.left {
                    self.flags.lower(track);
                }
            }
            Err(error) => {
                t3dd_journal::journal!(
                    error,
                    "scene",
                    "{}: the scene node of the track {} stopped a projection",
                    error.code(),
                    track
                );
            }
        }
        Ok(ExclusiveOutcome::Continue)
    }
}
