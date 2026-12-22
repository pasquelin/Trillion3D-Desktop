//! The player of a loop: the attachment by which the thread of a loop that sleeps between two
//! turns — the conductor of the frame, the loop of a host without a track — plays the work of a
//! family without a worker (`task.frame_workers` or `task.service_workers` at 0: the work passes
//! on the caller). Written once for every such loop.
//!
//! It plays behind the frontier of a worker (§3.24 « 1 bis »): a task of the application that
//! panics never ends the loop, which has the rest of the program to run and the files of the
//! player to write.

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use t3dd_base::NanoDuration;

use super::worker::Frontier;
use super::{AttachedThread, Family, PumpReport, Scheduler, TaskError};
use crate::diagnostics::PanicSource;
use crate::threads::CoreOccupancy;

/// The attachment by which the thread of a loop plays what has no worker: a `Participant`, on the
/// place the scheduler keeps for it (`Scheduler::attach_conductor_player`), made the first time it
/// plays and kept until a panic not taken up, or until the player falls. A loop that never plays
/// takes no place, no arena.
pub struct LoopPlayer {
    /// The name of the participant, for the diagnostics.
    name: &'static str,
    /// The family `task.worker_panicked` names for a panic it caught: that of the loop, whatever
    /// the band of the task.
    family: Family,
    attached: Option<(AttachedThread, Frontier)>,
}

impl LoopPlayer {
    /// The player of a loop, not attached yet, whose participant is named `name`; a panic it
    /// catches is told as one of `family`.
    pub const fn new(name: &'static str, family: Family) -> Self {
        Self {
            name,
            family,
            attached: None,
        }
    }

    /// Plays as `AttachedThread::pump` does, over `budget`, on the calling thread, attached to
    /// `scheduler` the first time.
    ///
    /// A task that panics ends the slice, counted as one that ran, work perhaps left. The panic is
    /// counted and told as one of a worker. Taken up, the player plays on at its next slice; under
    /// `task.panic.on_system = stop`, it gives its place back, and the engine stops in order.
    ///
    /// # Errors
    ///
    /// Those of `Scheduler::attach_conductor_player`, asked again at the next call, and of
    /// `AttachedThread::pump`.
    ///
    /// # Panics
    ///
    /// A panic of the engine, or of a site no guard covers, goes on to the caller.
    pub fn pump(
        &mut self,
        scheduler: &Scheduler,
        budget: NanoDuration,
    ) -> Result<PumpReport, TaskError> {
        self.play(scheduler, |attached| attached.pump(budget))
    }

    /// `pump`, the bands of the service taken whatever workers of the service exist
    /// (`AttachedThread::pump_service`).
    ///
    /// # Errors
    ///
    /// Those of `pump`.
    ///
    /// # Panics
    ///
    /// As `pump`.
    pub fn pump_service(
        &mut self,
        scheduler: &Scheduler,
        budget: NanoDuration,
    ) -> Result<PumpReport, TaskError> {
        self.play(scheduler, |attached| attached.pump_service(budget))
    }

    /// One slice, `turn`, behind the frontier.
    fn play(
        &mut self,
        scheduler: &Scheduler,
        turn: impl FnOnce(&mut AttachedThread) -> Result<PumpReport, TaskError>,
    ) -> Result<PumpReport, TaskError> {
        let (attached, frontier) = match self.attached {
            Some(ref mut held) => held,
            None => self.attached.insert((
                scheduler.attach_conductor_player(self.name, CoreOccupancy::Sleeping)?,
                Frontier::born(),
            )),
        };
        let turned = catch_unwind(AssertUnwindSafe(|| {
            frontier.let_go();
            turn(attached)
        }));
        let payload = match turned {
            Ok(played) => return played,
            Err(payload) => payload,
        };
        if let Err((source, payload)) = attached.caught(frontier, self.family, self.name, payload) {
            // Its place given back before the panic is let go, or goes on.
            self.attached = None;
            match source {
                PanicSource::Application => crate::diagnostics::let_go_caught(payload),
                PanicSource::Engine => resume_unwind(payload),
            }
        }
        Ok(PumpReport {
            ran: 1,
            idle: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use t3dd_topology::ThreadClass;

    use super::*;
    use crate::test_support::threadless_on_one_core;
    use crate::{Band, SchedulerConfig, TaskTraits};

    /// The thread of a loop keeps its class while its player plays, and after: a host without a
    /// track never leaves its thread at the class of the conductor. Fault posed: the player
    /// attached as any participant → a class posed on the thread.
    #[test]
    fn the_player_of_a_loop_poses_no_class() -> Result<(), TaskError> {
        let scheduler = threadless_on_one_core(&SchedulerConfig::for_tests(0, 0));
        scheduler.spawn_boxed(Band::Service, TaskTraits::default(), Box::new(|_| {}))?;
        // A thread of its own, whose class nothing posed before.
        let posed = std::thread::scope(|threads| {
            threads
                .spawn(|| {
                    let mut player = LoopPlayer::new("test-loop-player", Family::Service);
                    let ran = player.pump(&scheduler, NanoDuration(u64::MAX))?.ran;
                    let posed = crate::participant::posed_class_here();
                    // The conductor's class changed on the thread: the listing follows it.
                    crate::participant::note_posed_class(ThreadClass::Economy);
                    player.pump(&scheduler, NanoDuration(u64::MAX))?;
                    let listed = scheduler
                        .thread_list()
                        .iter()
                        .find(|record| record.name == "test-loop-player")
                        .map(|record| record.requested);
                    Ok::<_, TaskError>((ran, posed, listed))
                })
                .join()
        });
        assert!(
            matches!(posed, Ok(Ok((1, None, Some(ThreadClass::Economy))))),
            "the task not played, a class posed, or listed wrong: {posed:?}"
        );
        Ok(())
    }
}
