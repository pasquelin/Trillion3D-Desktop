//! The meshes built in the background: a few works share what waits, one shape per step, so that
//! none holds a worker for a whole scene.

use std::collections::VecDeque;

use t3dd_base::{ErrorCode, HasErrorCode as _, TrackId};
use t3dd_geometry::{BuildParams, BuiltMesh, build_shape};
use t3dd_module::{
    BackgroundContext, BackgroundDone, BackgroundEnd, BackgroundStep, BackgroundTicket,
    BackgroundWork, JobPriority, JobTraits,
};

use crate::scene::meshes::MeshWork;

/// Fixed (structure): the works the meshes that wait are shared among: enough to build several at
/// once, far under what a module may hold (`module.background_per_module`).
const WORKS: usize = 4;

/// A mesh to build, for the scene of a world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Asked {
    pub(super) world: TrackId,
    pub(super) work: MeshWork,
}

/// A mesh built, or the code of the refusal.
pub(super) type Built = (Asked, Result<BuiltMesh, ErrorCode>);

/// A work: its meshes, and what became of those it did.
struct BuildWork {
    params: BuildParams,
    asked: VecDeque<Asked>,
    built: Vec<Built>,
}

impl BackgroundWork for BuildWork {
    fn step(&mut self, ctx: &BackgroundContext<'_>) -> BackgroundStep {
        let _zone = t3dd_profiling::cpu_zone!("render.mesh.build");
        if ctx.is_cancelled() {
            return BackgroundStep::Done;
        }
        let Some(next) = self.asked.pop_front() else {
            return BackgroundStep::Done;
        };
        let built = build_shape(&next.work.shape.desc(), &self.params);
        self.built.push((next, built.map_err(|error| error.code())));
        if self.asked.is_empty() {
            BackgroundStep::Done
        } else {
            BackgroundStep::Continue
        }
    }

    fn name(&self) -> &'static str {
        "render.mesh_build"
    }
}

/// The builds under way, and the meshes that wait for one.
#[derive(Debug, Default)]
pub(super) struct Builds {
    waiting: VecDeque<Asked>,
    under_way: Vec<(BackgroundTicket, Vec<Asked>)>,
}

/// How many of `waiting` meshes a work takes when `free` works may still be posted.
fn share(waiting: usize, free: usize) -> usize {
    if free == 0 { 0 } else { waiting.div_ceil(free) }
}

impl Builds {
    /// The meshes `works` of the scene of `world` are to be built.
    pub(super) fn ask(&mut self, world: TrackId, works: &[MeshWork]) {
        self.waiting
            .extend(works.iter().map(|work| Asked { world, work: *work }));
    }

    /// Those not built yet.
    pub(super) fn len(&self) -> usize {
        let under_way: usize = self.under_way.iter().map(|(_, asked)| asked.len()).sum();
        self.waiting.len() + under_way
    }

    /// Posts what waits by `spawn`, which gives no ticket when it refuses. Whether some still do, no
    /// work under way being there to come back for them: the table of the works was full, and each is
    /// a mesh to build all the same.
    pub(super) fn post(
        &mut self,
        spawn: &mut dyn FnMut(Box<dyn BackgroundWork>, JobTraits) -> Option<BackgroundTicket>,
        params: &BuildParams,
    ) -> bool {
        while !self.waiting.is_empty() {
            let free = WORKS.saturating_sub(self.under_way.len());
            let taken: Vec<Asked> = self
                .waiting
                .drain(..share(self.waiting.len(), free))
                .collect();
            if taken.is_empty() {
                break;
            }
            let work = BuildWork {
                params: *params,
                asked: taken.iter().copied().collect(),
                built: Vec::with_capacity(taken.len()),
            };
            let traits = JobTraits {
                priority: JobPriority::Background,
                blocking: false,
                indivisible: false,
                preparation: false,
            };
            if let Some(ticket) = spawn(Box::new(work), traits) {
                self.under_way.push((ticket, taken));
            } else {
                self.waiting.extend(taken);
                break;
            }
        }
        !self.waiting.is_empty() && self.under_way.is_empty()
    }

    /// The meshes a work built. What it left, cancelled or interrupted, waits again.
    pub(super) fn ended(&mut self, done: BackgroundDone) -> Vec<Built> {
        let Some(rank) = self
            .under_way
            .iter()
            .position(|(ticket, _)| *ticket == done.ticket)
        else {
            return Vec::new();
        };
        let (_, asked) = self.under_way.swap_remove(rank);
        // What a scene that left asked is no more in the list: a scene made since for the same world
        // may be built under other settings.
        let awaited = |held: &Asked| asked.iter().any(|left| left.world == held.world);
        let work: Option<Box<dyn core::any::Any>> = match done.end {
            BackgroundEnd::Finished(work) | BackgroundEnd::Cancelled(work) => Some(work),
            BackgroundEnd::Interrupted => None,
        };
        let Some(work) = work.and_then(|work| work.downcast::<BuildWork>().ok()) else {
            // A panic: the shape at fault is not known, and would interrupt each work again.
            return asked
                .into_iter()
                .map(|asked| (asked, Err(crate::codes::MESH_BUILD_LOST)))
                .collect();
        };
        self.waiting.extend(work.asked.into_iter().filter(awaited));
        let mut built = work.built;
        built.retain(|(held, _)| awaited(held));
        built
    }

    /// Forgets the meshes of the scene of `world`, those being built too: what comes back for them
    /// is left out.
    pub(super) fn forget(&mut self, world: TrackId) {
        self.waiting.retain(|asked| asked.world != world);
        for (_, asked) in &mut self.under_way {
            asked.retain(|held| held.world != world);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::MeshShape;
    use crate::settings::{RenderMeshSettings, RenderMeshletSettings, build_params};

    /// Works refused leave their meshes to ask again at the next point of service, which is asked
    /// for when no work under way comes back for them. Fault to see failing: the meshes of the work
    /// refused forgotten, or the point of service not asked.
    #[test]
    fn a_build_refused_is_asked_again() {
        const MESHES: u32 = 9;
        let params = build_params(
            &RenderMeshletSettings::default(),
            &RenderMeshSettings::default(),
        );
        let mut builds = Builds::default();
        let works: Vec<MeshWork> = (0..MESHES)
            .map(|mesh| MeshWork {
                mesh,
                shape: MeshShape::sphere(1.0),
            })
            .collect();
        builds.ask(TrackId::MAIN, &works);
        assert!(builds.post(&mut |_, _| None, &params), "asked again");
        assert_eq!(builds.len(), works.len(), "none is lost");
        // One work is taken, whose end comes back for the others.
        let mut posted = 0;
        let mut spawn_one = |_, _| {
            posted += 1;
            (posted == 1).then(|| t3dd_module::test_support::ticket(0, posted))
        };
        assert!(!builds.post(&mut spawn_one, &params));
        assert_eq!(builds.len(), works.len());
        assert!(!builds.waiting.is_empty());
        let mut posted = 1;
        let mut spawn = |_, _| {
            posted += 1;
            Some(t3dd_module::test_support::ticket(0, posted))
        };
        assert!(!builds.post(&mut spawn, &params));
        assert!(builds.waiting.is_empty(), "all of them are under way");
        assert_eq!(builds.len(), works.len());
    }

    /// A scene that leaves takes the meshes being built for it with it: built under the settings of
    /// before, they never enter the scene made since for the same world. Fault to see failing: the
    /// works under way left as they are, a mesh of 124 triangles a meshlet drawn at 64.
    #[test]
    fn a_mesh_built_for_a_scene_gone_is_left_out() {
        let params = build_params(
            &RenderMeshletSettings::default(),
            &RenderMeshSettings::default(),
        );
        let work = MeshWork {
            mesh: 0,
            shape: MeshShape::sphere(1.0),
        };
        for (leaves, left) in [(false, 1), (true, 0)] {
            let mut builds = Builds::default();
            builds.ask(TrackId::MAIN, &[work]);
            let ticket = t3dd_module::test_support::ticket(0, 1);
            assert!(!builds.post(&mut |_, _| Some(ticket), &params));
            if leaves {
                builds.forget(TrackId::MAIN);
                builds.ask(TrackId::MAIN, &[work]);
            }
            let asked = Asked {
                world: TrackId::MAIN,
                work,
            };
            let ended = builds.ended(BackgroundDone {
                ticket,
                end: BackgroundEnd::Finished(Box::new(BuildWork {
                    params,
                    asked: VecDeque::new(),
                    built: vec![(asked, Err(crate::codes::MESH_BUILD_LOST))],
                })),
            });
            assert_eq!(ended.len(), left);
            assert_eq!(builds.len(), usize::from(leaves), "asked anew");
        }
    }

    /// The meshes that wait are shared among the works that may be posted, none left over; no work
    /// free, none taken. Fault to see failing: the division rounded down, which leaves the last
    /// ones for ever.
    #[test]
    fn the_works_share_every_mesh() {
        for waiting in 0..20 {
            let mut left = waiting;
            for free in (1..=WORKS).rev() {
                left -= share(left, free);
            }
            assert_eq!(left, 0, "{waiting} meshes");
        }
        assert_eq!(share(7, 0), 0);
    }
}
