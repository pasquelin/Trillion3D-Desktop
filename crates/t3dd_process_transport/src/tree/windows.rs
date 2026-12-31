//! The tree of a call under Windows: the child created suspended, put in a job object that
//! permits no breakaway and kills all its processes when its last handle closes, then resumed
//! (`process-wrap`); its descendants enter the job by themselves. Under the option `held`, the
//! same tree launched once for a caller that waits for its leader.

use std::io;
use std::process::{Command, ExitStatus};

use process_wrap::std::{ChildWrapper, JobObjectChild, JobObjectHandle};

#[cfg(feature = "provider")]
use super::Launched;
use crate::job::{TREE_STOPPED_EXIT_CODE, launched_in_a_job};

/// What the waiting thread waits for: the wrapped child itself, given back with its end.
#[cfg(feature = "provider")]
pub(crate) type Leader = Box<JobObjectChild>;

/// What the waiting thread gives back at the end of the leader: the wrapped child, and the status
/// of the leader.
#[cfg(feature = "provider")]
pub(crate) type LeaderEnd = (Box<JobObjectChild>, io::Result<ExitStatus>);

/// A tree in flight: a copy of the handle of its job, kept by the thread of the transport.
/// Holding it keeps the job open: it is given back at the reaping. Its destruction terminates
/// the job, so that a thread that falls leaves no process of its tree.
///
/// Launched by [`TreeHeld::launch_held`] (option `held`), it holds its leader too, which its
/// caller waits for; the console still reaches the whole job.
pub struct TreeHeld {
    /// The copy of the handle of the job; `None` once given back.
    job: Option<JobObjectHandle>,
    /// The leader of a tree launched held, waited for by its caller; none for a call, whose
    /// leader the waiting thread holds.
    #[cfg(feature = "held")]
    leader: Option<Box<JobObjectChild>>,
    /// The number of the leader, which Windows gives no other process while its handle is held.
    #[cfg(feature = "held")]
    id: u32,
    /// The steps of the tree, in their order, for the tests.
    #[cfg(all(test, feature = "provider"))]
    pub(crate) probe: Option<std::sync::Arc<crate::tests::probe::Probe>>,
}

impl TreeHeld {
    /// Launches `command` in a job of its own, its error stream in a pipe.
    ///
    /// # Errors
    ///
    /// The launch refused by the system (the program missing), a child that is not held by its
    /// job, or a child without its pipe: killed then.
    #[cfg(feature = "provider")]
    pub(crate) fn launch(command: Command) -> io::Result<Launched> {
        let mut leader = launched_in_a_job(command)?;
        let stderr = leader.stderr().take();
        let tree = Self::of_job(&leader);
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

    /// The tree of the job that holds `leader`, just launched; the leader itself is not kept.
    fn of_job(leader: &JobObjectChild) -> Self {
        Self {
            job: Some(leader.job_handle().clone()),
            #[cfg(feature = "held")]
            leader: None,
            #[cfg(feature = "held")]
            id: leader.id(),
            #[cfg(all(test, feature = "provider"))]
            probe: None,
        }
    }

    /// Terminates every process of the job, while its handle is kept.
    pub(crate) fn last_signal(&self) {
        if let Some(job) = &self.job {
            #[cfg(all(test, feature = "provider"))]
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
    #[cfg(feature = "provider")]
    pub(crate) fn reap(&mut self, end: LeaderEnd) -> io::Result<ExitStatus> {
        let (child, status) = end;
        drop(child);
        self.give_job_back();
        status
    }

    /// Gives the copy of the handle of the job back for a leader whose end the waiting thread,
    /// fallen, never said: the wrapped child, let go with that thread, was killed with it.
    ///
    /// # Errors
    ///
    /// `reason`, always: no status was read.
    #[cfg(feature = "provider")]
    pub(crate) fn reap_lost(&mut self, reason: io::Error) -> io::Result<ExitStatus> {
        self.give_job_back();
        Err(reason)
    }

    /// Gives the copy of the handle of the job back, once.
    #[cfg(feature = "provider")]
    fn give_job_back(&mut self) {
        if self.job.take().is_some() {
            #[cfg(test)]
            if let Some(probe) = &self.probe {
                probe.step(crate::tests::probe::TreeStep::Reaped);
            }
        }
    }
}

/// The launch held (option `held`): a tree launched once for a caller that waits for its leader.
#[cfg(feature = "held")]
impl TreeHeld {
    /// Launches `command` in a job of its own, its streams as `command` says, for a caller that
    /// waits for its leader.
    ///
    /// # Errors
    ///
    /// The launch refused by the system, or a child its job does not hold, ended then.
    pub fn launch_held(command: Command) -> io::Result<Self> {
        let leader = launched_in_a_job(command)?;
        let mut tree = Self::of_job(&leader);
        tree.leader = Some(leader);
        Ok(tree)
    }

    /// The number of the leader.
    pub fn id(&self) -> u32 {
        self.id
    }

    /// What ends the whole job from another thread.
    pub fn ender(&self) -> crate::TreeEnder {
        crate::TreeEnder::of(self.job.clone())
    }

    /// Waits for the end of the leader alone, on its handle, never for the whole job: its number
    /// stays its own while the handle is held.
    ///
    /// # Errors
    ///
    /// The refusal of the system to wait, or the tree of a call, whose leader is not here.
    pub fn take_back(&mut self) -> io::Result<ExitStatus> {
        match &mut self.leader {
            Some(leader) => leader.inner_mut().wait(),
            None => Err(io::Error::other(
                "the leader of this tree is held elsewhere",
            )),
        }
    }
}

impl Drop for TreeHeld {
    fn drop(&mut self) {
        // The copy of the handle closes with the field, after the job is terminated.
        self.last_signal();
    }
}
