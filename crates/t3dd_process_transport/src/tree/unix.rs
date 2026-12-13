//! The tree of a call under Unix: the child in a group of its own, numbered by the child
//! (`process_group(0)`), its last signal sent to the group only while the leader is not reaped.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus};

use rustix::process::{Pid, Signal, kill_process_group};

use super::Launched;

/// What the waiting thread waits for: the number of the leader alone.
pub(crate) type Leader = Pid;

/// What the waiting thread says of the end of the leader: an end, or the refusal of the system
/// to wait without reaping.
pub(crate) type LeaderEnd = io::Result<()>;

/// A tree in flight: its leader, not reaped while the group is signalled. Its destruction sends
/// the last signal and reaps, so that a thread that falls leaves no process of its tree.
pub(crate) struct TreeHeld {
    /// The leader; its number is the number of the group.
    leader: Child,
    /// The status of the leader once reaped: from then on, the group is forgotten.
    reaped: Option<ExitStatus>,
    /// The steps of the tree, in their order, for the tests.
    #[cfg(test)]
    pub(crate) probe: Option<std::sync::Arc<crate::tests::probe::Probe>>,
}

impl TreeHeld {
    /// Launches `command` in a group of its own, its error stream in a pipe.
    ///
    /// # Errors
    ///
    /// The launch refused by the system (the program missing), or a child without its pipe,
    /// stopped and reaped then.
    pub(crate) fn launch(mut command: Command) -> io::Result<Launched> {
        let mut leader = command.process_group(0).spawn()?;
        let stderr = leader.stderr.take();
        let number = Pid::from_child(&leader);
        let mut tree = Self {
            leader,
            reaped: None,
            #[cfg(test)]
            probe: None,
        };
        let Some(stderr) = stderr else {
            tree.last_signal();
            tree.reap(Ok(()))?;
            return Err(io::Error::other(
                "the child was launched without its error stream",
            ));
        };
        Ok(Launched {
            tree,
            leader: number,
            stderr,
        })
    }

    /// Sends the last signal to the whole group, while its leader is not reaped: its number, and
    /// so the group's, can aim at no other process. No one left in the group counts for a
    /// success.
    pub(crate) fn last_signal(&self) {
        if self.reaped.is_some() {
            return;
        }
        #[cfg(test)]
        if let Some(probe) = &self.probe {
            probe.step(crate::tests::probe::TreeStep::Signalled);
        }
        // `ESRCH`, no one left in the group, is a success; another refusal stops nothing more,
        // and the reaping that follows ends the number of the leader all the same.
        let _sent = kill_process_group(Pid::from_child(&self.leader), Signal::KILL);
    }

    /// Reaps the leader once ended (`end`, from the waiting thread) and forgets the group: its
    /// status, or why the end was not waited for without reaping.
    ///
    /// # Errors
    ///
    /// The refusal of the system to wait without reaping (`end`), or to reap.
    pub(crate) fn reap(&mut self, end: LeaderEnd) -> io::Result<ExitStatus> {
        let status = match self.reaped {
            Some(status) => status,
            None => {
                let status = self.leader.wait()?;
                #[cfg(test)]
                if let Some(probe) = &self.probe {
                    probe.step(crate::tests::probe::TreeStep::Reaped);
                }
                self.reaped = Some(status);
                status
            }
        };
        end.map(|()| status)
    }

    /// Reaps the leader whose end the waiting thread, fallen, never said: the leader itself is
    /// killed too, its number still held, so that one that left its group does not hold the wait.
    /// Its status, or `reason`.
    ///
    /// # Errors
    ///
    /// `reason`, or the refusal of the system to reap.
    pub(crate) fn reap_lost(&mut self, reason: io::Error) -> io::Result<ExitStatus> {
        self.kill_leader();
        self.reap(Err(reason))
    }

    /// Kills the leader alone, while it is not reaped: its number can aim at no other process.
    /// A leader ended already refuses it, which changes nothing.
    fn kill_leader(&mut self) {
        if self.reaped.is_none() {
            let _killed = self.leader.kill();
        }
    }
}

impl Drop for TreeHeld {
    fn drop(&mut self) {
        if self.reaped.is_none() {
            self.last_signal();
            // A leader that left its group would hold the reaping: killed by its own number.
            self.kill_leader();
            // A destruction has no one to tell of a refusal to reap.
            let _reaped = self.reap(Ok(()));
        }
    }
}
