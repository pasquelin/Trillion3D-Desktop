//! Node S4, « scene projection », of a track's service batch (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md §3.11,
//! §3.15; docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md
//! §3.8; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
//! (A16.142)): an exclusive node of the template of service, at the place `BeforeTrim`, rank 1,
//! after node S3 of the modules. It holds the world of its track in `&mut` while no other node
//! runs, and does the scene's work there under the budget of the node:
//! `ecs.apply.batch_budget_fraction` of the nominal step of the track. It is a node of the
//! template, not of a module: while the module `scene` is off, it leaves at once — one call per
//! service batch.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use t3dd_base::{HasErrorCode, ModuleName, TrackId};
use t3dd_ecs::World;
use t3dd_frame::conductor::{ServiceDemand, TrackLot};
use t3dd_frame::service::{ServiceNode, ServicePlace};
use t3dd_tasks::{ExclusiveOutcome, ExclusiveTask, RunInput, TaskContext, TaskFault};

use crate::project::apply::{SCENE_OWNER, SceneService, apply_pending};
use crate::project::pending::{PendingFlags, has_pending};
use crate::project::resource::has_work;

/// Fixed (format): the name of node S4, as `task.graph.list` shows it.
pub const SCENE_NODE: &str = "scene.projection";

/// Fixed (structure): the rank of node S4 at the place `BeforeTrim`: after node S3 of the modules,
/// at rank 0
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// (A16.142)).
pub(crate) const SCENE_NODE_RANK: u8 = 1;

/// Node S4 of a track's service batch. The facade lays it in the graph of service of every track
/// (`ServiceNode`): each graph holds a copy that shares the same host, flags and switch.
#[derive(Clone)]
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

impl ServiceNode for SceneNode {
    fn place(&self) -> ServicePlace {
        ServicePlace::BeforeTrim(SCENE_NODE_RANK)
    }

    fn name(&self) -> &'static str {
        SCENE_NODE
    }

    fn owner(&self) -> ModuleName {
        SCENE_OWNER
    }

    fn task(&self) -> Box<dyn ExclusiveTask> {
        Box::new(self.clone())
    }

    fn demand(&self) -> ServiceDemand {
        ServiceDemand::SCENE
    }

    /// Off, the module asks for no lot: what waits keeps its flag, and is served once it is on
    /// again.
    fn pending(&self, track: TrackId) -> bool {
        has_pending(track, &self.flags) && self.switched_on.load(Ordering::Acquire)
    }
}

impl SceneNode {
    /// The work of the node on the world of `track`: what the service batch counts. The flag
    /// of the track is lowered once nothing is left for the node: the conductor no longer asks
    /// a service batch for it.
    pub(crate) fn serve(&self, track: TrackId, world: &mut World) -> u32 {
        if !has_work(world) {
            self.flags.lower(track);
            return 0;
        }
        // Off, the node does nothing; the flag stays raised while work waits, so that the work
        // deposited before the module went off goes on once it is on again.
        if !self.switched_on.load(Ordering::Acquire) {
            return 0;
        }
        let budget = world.batch_budget();
        match apply_pending(track, world, budget, &*self.service) {
            Ok(progress) => {
                if !progress.left {
                    self.flags.lower(track);
                }
                progress.work()
            }
            Err(error) => {
                t3dd_journal::journal!(
                    error,
                    crate::CHANNEL,
                    "{}: the scene node of the track {} found no state of the scene in its world",
                    error.code(),
                    track
                );
                self.flags.lower(track);
                0
            }
        }
    }
}

impl ExclusiveTask for SceneNode {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let Some(lot) = input.as_any_mut().downcast_mut::<TrackLot>() else {
            return Err(TaskFault {
                code: t3dd_frame::step::codes::NODE_INPUT_NOT_LOT,
            });
        };
        let track = lot.track();
        let TrackLot { world, service, .. } = lot;
        let work = self.serve(track, world);
        service.progress = service.progress.saturating_add(work);
        Ok(ExclusiveOutcome::Continue)
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;
    use t3dd_ecs::TypeRegistry;

    use super::*;
    use crate::document::DocumentKey;
    use crate::load::{LoadReport, LoadRequest};
    use crate::project::apply::ProjectionFinished;
    use crate::project::error::ProjectionError;
    use crate::project::feed::FillOrder;
    use crate::project::resource::{SCENE_RESOURCES, install};

    /// A host that is never asked anything at rest.
    struct Idle;

    impl SceneService for Idle {
        fn fill(&self, _: TrackId, _: FillOrder) {}
        fn prepare(&self, _: TrackId, _: LoadRequest) {}
        fn finished(&self, _: TrackId, _: &ProjectionFinished, _: &LoadReport) {}
        fn cancelled(&self, _: TrackId, _: &ProjectionFinished) {}
        fn failed(&self, _: TrackId, _: DocumentKey, _: ProjectionError) {}
        fn removed(&self, _: TrackId, _: DocumentKey, _: u32) {}
    }

    /// At rest, the node does nothing, allocates nothing, and lowers the flag of its track;
    /// switched off, it lowers it too, so that the conductor stops asking for it.
    #[test]
    fn the_node_at_rest_costs_nothing_and_lowers_its_flag() -> Outcome {
        let mut registry = TypeRegistry::new();
        registry.declare_resources(&SCENE_RESOURCES);
        let mut world = t3dd_ecs::test_support::test_world(registry)?;
        install(&mut world)?;
        let flags = Arc::new(PendingFlags::new());
        let switched_on = Arc::new(AtomicBool::new(true));
        let node = SceneNode::new(Arc::new(Idle), Arc::clone(&flags), Arc::clone(&switched_on));
        let track = TrackId::from_raw(3);
        flags.raise(track);
        assert_eq!(node.serve(track, &mut world), 0);
        assert!(!has_pending(track, &flags));
        let mut work = 0_u32;
        let counted = t3dd_base::test_support::allocations_of!(|| {
            for _ in 0..1_000 {
                work = work.saturating_add(node.serve(track, &mut world));
            }
        });
        assert_eq!(counted, 0);
        assert_eq!(work, 0);
        switched_on.store(false, Ordering::Release);
        flags.raise(track);
        assert_eq!(node.serve(track, &mut world), 0);
        assert!(!has_pending(track, &flags));
        // Work deposited before the module went off keeps its flag, and is done once on.
        crate::project::deposit(
            &mut world,
            crate::project::TrackWork::Unload(DocumentKey(t3dd_base::StableId::from_bits(1))),
        )?;
        flags.raise(track);
        assert_eq!(node.serve(track, &mut world), 0);
        assert!(has_pending(track, &flags), "the work waits for the module");
        assert!(!node.pending(track), "no lot is asked for a module off");
        switched_on.store(true, Ordering::Release);
        assert!(node.pending(track));
        assert_eq!(node.serve(track, &mut world), 1, "its end said");
        assert!(!has_pending(track, &flags));
        Ok(())
    }
}
