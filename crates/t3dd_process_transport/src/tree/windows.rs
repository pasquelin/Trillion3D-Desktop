//! The tree of a call under Windows: the child created suspended, put in a job object that
//! permits no breakaway and kills all its processes when its last handle closes, then resumed
//! (`process-wrap`); its descendants enter the job by themselves.

use std::any::Any;
use std::io;
use std::process::{Command, ExitStatus};

use process_wrap::std::{
    ChildWrapper, CommandWrap, JobObject, JobObjectChild, JobObjectHandle, KillOnDrop,
};

use super::Launched;

/// Fixed (structure): the exit code each process of a tree stopped receives: not nil, read by no
/// caller, the outcome saying the stop already.
pub(crate) const TREE_STOPPED_EXIT_CODE: u32 = 1;

/// What the waiting thread waits for: the wrapped child itself, given back with its end.
pub(crate) type Leader = Box<JobObjectChild>;

/// What the waiting thread gives back at the end of the leader: the wrapped child, and the status
/// of the leader.
pub(crate) type LeaderEnd = (Box<JobObjectChild>, io::Result<ExitStatus>);

/// A tree in flight: a copy of the handle of its job, kept by the thread of the transport.
/// Holding it keeps the job open: it is given back at the reaping. Its destruction terminates
/// the job, so that a thread that falls leaves no process of its tree.
pub(crate) struct TreeHeld {
    /// The copy of the handle of the job; `None` once given back.
    job: Option<JobObjectHandle>,
    /// The steps of the tree, in their order, for the tests.
    #[cfg(test)]
    pub(crate) probe: Option<std::sync::Arc<crate::tests::probe::Probe>>,
}

impl TreeHeld {
    /// Launches `command` in a job of its own, its error stream in a pipe.
    ///
    /// # Errors
    ///
    /// The launch refused by the system (the program missing), a child that is not held by its
    /// job, or a child without its pipe: killed then.
    pub(crate) fn launch(command: Command) -> io::Result<Launched> {
        let mut wrapped = CommandWrap::from(command);
        wrapped.wrap(KillOnDrop).wrap(JobObject);
        let mut child = wrapped.spawn()?;
        if !(child.as_ref() as &dyn Any).is::<JobObjectChild>() {
            // Without a job, nothing runs: no call runs whose tree could not be stopped whole.
            let _killed = child.kill();
            return Err(io::Error::other(
                "the child was launched outside a job object: its tree could not be stopped",
            ));
        }
        let stderr = child.stderr().take();
        let leader = (child as Box<dyn Any>)
            .downcast::<JobObjectChild>()
            .map_err(|_| io::Error::other("the child was launched outside a job object"))?;
        let tree = Self {
            job: Some(leader.job_handle().clone()),
            #[cfg(test)]
            probe: None,
        };
        let Some(stderr) = stderr else {
            // Its job terminated by the destruction of `tree`, its last handle closed with
            // `leader`.
            return Err(io::Error::other(
                "the child was launched without its error stream",
            ));
        };
        Ok(Launched {
            tree,
            leader,
            stderr,
        })
    }

    /// Terminates every process of the job, while its handle is kept.
    pub(crate) fn last_signal(&self) {
        if let Some(job) = &self.job {
            #[cfg(test)]
            if let Some(probe) = &self.probe {
                probe.step(crate::tests::probe::TreeStep::Signalled);
            }
            // A refusal stops nothing more: closing the last handle of the job, at the reaping,
            // kills its processes (`KillOnDrop`).
            let _terminated = job.terminate(TREE_STOPPED_EXIT_CODE);
        }
    }

    /// Lets go of the child given back by the waiting thread and gives the copy of the handle of
    /// the job back: the status of the leader.
    ///
    /// # Errors
    ///
    /// The refusal of the system to wait for the leader.
    pub(crate) fn reap(&mut self, end: LeaderEnd) -> io::Result<ExitStatus> {
        let (child, status) = end;
        drop(child);
        if self.job.take().is_some() {
            #[cfg(test)]
            if let Some(probe) = &self.probe {
                probe.step(crate::tests::probe::TreeStep::Reaped);
            }
        }
        status
    }
}

impl TreeHeld {
    /// Gives the copy of the handle of the job back for a leader whose end the waiting thread,
    /// fallen, never said: the wrapped child, let go with that thread, was killed with it.
    ///
    /// # Errors
    ///
    /// `reason`, always: no status was read.
    pub(crate) fn reap_lost(&mut self, reason: io::Error) -> io::Result<ExitStatus> {
        if self.job.take().is_some() {
            #[cfg(test)]
            if let Some(probe) = &self.probe {
                probe.step(crate::tests::probe::TreeStep::Reaped);
            }
        }
        Err(reason)
    }
}

impl Drop for TreeHeld {
    fn drop(&mut self) {
        // The copy of the handle closes with the field, after the job is terminated.
        self.last_signal();
    }
}
