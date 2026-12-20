//! The tree held under Windows: a job object.

use std::io;
use std::process::{Command, ExitStatus};

use process_wrap::std::{ChildWrapper, JobObjectChild, JobObjectHandle};

use crate::job::{TREE_STOPPED_EXIT_CODE, launched_in_a_job};

/// A program launched in a job object of its own, held open: Windows gives its number to no other
/// process meanwhile. Its destruction closes the job, which ends every process left in it.
pub struct HeldTree {
    leader: Box<JobObjectChild>,
}

impl HeldTree {
    /// Launches `command` in a job object of its own.
    ///
    /// # Errors
    ///
    /// The launch refused by the system, or a child its job does not hold, ended then.
    pub fn launch(command: Command) -> io::Result<Self> {
        launched_in_a_job(command).map(|leader| Self { leader })
    }

    /// The number of the leader.
    pub fn id(&self) -> u32 {
        self.leader.id()
    }

    /// What ends the whole job from another thread.
    pub fn ender(&self) -> TreeEnder {
        TreeEnder {
            job: self.leader.job_handle().clone(),
        }
    }

    /// Waits for the end of the leader alone, on its handle, never for the whole job.
    ///
    /// # Errors
    ///
    /// The refusal of the system to wait.
    pub fn take_back(&mut self) -> io::Result<ExitStatus> {
        self.leader.inner_mut().wait()
    }
}

/// Ends the whole job of a [`HeldTree`].
pub struct TreeEnder {
    job: JobObjectHandle,
}

impl TreeEnder {
    /// Ends every process of the job at once, those whose parent ended included. Whether the
    /// system took the end; a refusal stops nothing more: the job closing ends its processes.
    pub fn end_all(&self) -> bool {
        self.job.terminate(TREE_STOPPED_EXIT_CODE).is_ok()
    }
}
