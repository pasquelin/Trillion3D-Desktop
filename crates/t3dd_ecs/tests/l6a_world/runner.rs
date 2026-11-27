//! What only the tests of the lot L6a ask of the bench of the step (`common/runner.rs`): the
//! scheduler waited for until it settles, a graph of two phases, a graph built again between
//! two lots, and a lot that must fail.

use std::time::Instant;

use t3dd_base::{ErrorCode, NanoDuration};
use t3dd_ecs::{EcsError, SystemDecl, World};
use t3dd_tasks::RunOutcome;

use crate::runner::{Machine, Runner, Shape, install, wait_for, world_back};

impl Runner {
    /// Takes part in the work of the scheduler, the tasks of service with it (a body of graph
    /// given back is freed by one), until `done` says so.
    pub fn settle(
        &mut self,
        mut done: impl FnMut() -> Result<bool, EcsError>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        wait_for(
            &mut self.me,
            Instant::now(),
            NanoDuration(1_000_000),
            "the scheduler never settled",
            |_| Ok(done()?.then_some(())),
        )
    }
}

impl<'r> Machine<'r> {
    /// `new`, the systems of `react` after the point of application of `simulate`, with their
    /// own point after them.
    pub fn with_phases(
        runner: &'r mut Runner,
        world: World,
        simulate: &[&'static SystemDecl],
        react: &[&'static SystemDecl],
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::with_shape(
            runner,
            world,
            Shape {
                react,
                ..Shape::of(simulate)
            },
        )
    }

    /// The graph of `decls` built again, the world prepared again for it, then bound and
    /// installed in the same slot, between two lots: as a reload of the game code does. The
    /// nodes are new; the readers of their inboxes are those of the same ranks and names.
    pub fn rebuild(
        &mut self,
        decls: &[&'static SystemDecl],
    ) -> Result<(), Box<dyn std::error::Error>> {
        let input = self.world.as_mut().ok_or("the world is in a lot")?;
        let world = world_back(&mut **input)?;
        let (played, until) = install(self.runner, self.slot, world, Shape::of(decls))?;
        self.played = played;
        self.until = until;
        Ok(())
    }

    /// Plays `steps` steps in one lot, which must fail with the code `code`.
    pub fn play_failing(
        &mut self,
        steps: u64,
        code: ErrorCode,
    ) -> Result<(), Box<dyn std::error::Error>> {
        match self.play_to_end(steps)? {
            RunOutcome::Failed { code: failed, .. } if failed == code => Ok(()),
            other => Err(format!("the lot did not fail with {code}: {other:?}").into()),
        }
    }
}
