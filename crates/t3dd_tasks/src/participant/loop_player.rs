//! The player of a loop: the attachment by which the thread of a loop that sleeps between two
//! turns — the conductor of the frame, the loop of a host without a track — plays the work of a
//! family without a worker (`task.frame_workers` or `task.service_workers` at 0: the work passes
//! on the caller). Written once for every such loop.

use super::{AttachedThread, Scheduler, TaskError};
use crate::threads::CoreOccupancy;

/// The attachment by which the thread of a loop plays what has no worker: a `Participant`, on the
/// place the scheduler keeps for it (`Scheduler::attach_conductor_player`), made the first time it
/// is asked and kept until the player falls. A loop that never plays takes no place, no arena.
pub struct LoopPlayer {
    /// The name of the participant, for the diagnostics.
    name: &'static str,
    attached: Option<AttachedThread>,
}

impl LoopPlayer {
    /// The player of a loop, not attached yet, whose participant is named `name`.
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            attached: None,
        }
    }

    /// Its attachment to `scheduler`, made now by the calling thread the first time.
    ///
    /// # Errors
    ///
    /// Those of `Scheduler::attach_conductor_player`; asked again at the next call.
    pub fn attached_to(&mut self, scheduler: &Scheduler) -> Result<&mut AttachedThread, TaskError> {
        let attached = match self.attached.take() {
            Some(attached) => attached,
            None => scheduler.attach_conductor_player(self.name, CoreOccupancy::Sleeping)?,
        };
        Ok(self.attached.insert(attached))
    }
}
