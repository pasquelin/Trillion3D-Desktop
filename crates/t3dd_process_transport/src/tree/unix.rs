//! The tree of a call or of a one-shot launch under Unix: the child in a group of its own,
//! numbered by the child (`process_group(0)`), its signals sent to the group only while the leader
//! is not reaped.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus};

use rustix::process::{Pid, Signal, kill_process_group};

#[cfg(feature = "provider")]
use super::Launched;

/// What the waiting thread waits for: the number of the leader alone.
#[cfg(feature = "provider")]
pub(crate) type Leader = Pid;

/// What the waiting thread says of the end of the leader: an end, or the refusal of the system
/// to wait without reaping.
pub(crate) type LeaderEnd = io::Result<()>;

/// A tree in flight: its leader, not reaped while the group is signalled. Its destruction sends
/// the last signal and reaps, so that a thread that falls leaves no process of its tree.
pub(crate) struct TreeHeld {
    /// The leader; its number is the number of the group.
    leader: Child,
    /// Whether the leader is still this tree's: once reaped, by it or by another, the group is
    /// forgotten.
    state: LeaderState,
    /// The steps of the tree, in their order, for the tests of the transport.
    #[cfg(all(test, feature = "provider"))]
    pub(crate) probe: Option<std::sync::Arc<crate::tests::probe::Probe>>,
}

/// The leader of a tree, held or not.
#[derive(Clone, Copy, Debug)]
enum LeaderState {
    /// Not reaped: its number, and so its group's, is still its own.
    Held,
    /// Reaped by the tree, with its status.
    Reaped(ExitStatus),
    /// Reaped by another (the system, for a launcher that ignores `SIGCHLD`): its number may be
    /// another's, nothing is sent to it, nothing waits for it.
    ReapedElsewhere,
}

impl TreeHeld {
    /// Launches `command` in a group of its own, its streams as `command` says.
    ///
    /// # Errors
    ///
    /// The launch refused by the system (the program missing, a folder that is not one).
    pub(crate) fn launch_alone(mut command: Command) -> io::Result<Self> {
        let leader = command.process_group(0).spawn()?;
        Ok(Self {
            leader,
            state: LeaderState::Held,
            #[cfg(all(test, feature = "provider"))]
            probe: None,
        })
    }

    /// Launches `command` in a group of its own, its error stream in a pipe.
    ///
    /// # Errors
    ///
    /// The launch refused by the system (the program missing), or a child without its pipe,
    /// stopped and reaped then.
    #[cfg(feature = "provider")]
    pub(crate) fn launch(command: Command) -> io::Result<Launched> {
        let mut tree = Self::launch_alone(command)?;
        let stderr = tree.leader.stderr.take();
        let number = tree.leader();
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

    /// The number of the leader, which is the number of its group.
    pub(crate) fn leader(&self) -> Pid {
        Pid::from_child(&self.leader)
    }

    /// Sends the last signal to the whole group, while its leader is not reaped: its number, and
    /// so the group's, can aim at no other process. No one left in the group counts for a
    /// success.
    pub(crate) fn last_signal(&self) {
        if !self.held() {
            return;
        }
        #[cfg(all(test, feature = "provider"))]
        if let Some(probe) = &self.probe {
            probe.step(crate::tests::probe::TreeStep::Signalled);
        }
        // `ESRCH`, no one left in the group, is a success; another refusal stops nothing more,
        // and the reaping that follows ends the number of the leader all the same.
        let _sent = self.signal_group(Signal::KILL);
    }

    /// Sends `signal` to the whole group, while its leader is not reaped: whether it was sent
    /// (`ESRCH`, no one left in the group, is a success).
    pub(crate) fn signal_group(&self, signal: Signal) -> bool {
        if !self.held() {
            return false;
        }
        match kill_process_group(self.leader(), signal) {
            Ok(()) | Err(rustix::io::Errno::SRCH) => true,
            Err(_) => false,
        }
    }

    /// Stops the whole tree by force: the last signal to the group, and to the leader by its own
    /// number, so that one that left its group does not hold the reaping.
    pub(crate) fn stop_whole(&mut self) {
        self.last_signal();
        self.kill_leader();
    }

    /// Reaps the leader once ended (`end`, from the waiting thread) and forgets the group: its
    /// status, or why the end was not waited for without reaping.
    ///
    /// # Errors
    ///
    /// The refusal of the system to wait without reaping (`end`), or to reap.
    pub(crate) fn reap(&mut self, end: LeaderEnd) -> io::Result<ExitStatus> {
        let status = match self.state {
            LeaderState::Reaped(status) => status,
            // Nothing waits for a number that may be another's.
            LeaderState::ReapedElsewhere => {
                return Err(end.err().unwrap_or_else(|| {
                    io::Error::from_raw_os_error(rustix::io::Errno::CHILD.raw_os_error())
                }));
            }
            LeaderState::Held => {
                let status = match self.leader.wait() {
                    Ok(status) => status,
                    Err(error) => {
                        if is_reaped_elsewhere(&error) {
                            self.state = LeaderState::ReapedElsewhere;
                        }
                        return Err(error);
                    }
                };
                #[cfg(all(test, feature = "provider"))]
                if let Some(probe) = &self.probe {
                    probe.step(crate::tests::probe::TreeStep::Reaped);
                }
                self.state = LeaderState::Reaped(status);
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
    #[cfg(feature = "provider")]
    pub(crate) fn reap_lost(&mut self, reason: io::Error) -> io::Result<ExitStatus> {
        self.kill_leader();
        self.reap(Err(reason))
    }

    /// Kills the leader alone, while it is not reaped: its number can aim at no other process.
    /// A leader ended already refuses it, which changes nothing.
    fn kill_leader(&mut self) {
        if self.held() {
            let _killed = self.leader.kill();
        }
    }

    /// Whether the leader is still this tree's: not reaped, by it or by another.
    fn held(&self) -> bool {
        matches!(self.state, LeaderState::Held)
    }

    /// Ends the tree whose leader's end could not be read (`error`): a leader no longer a child
    /// (`ECHILD`, reaped by another) is forgotten, its number may be another's; any other leader
    /// is stopped by force, its group and its number, so that the reaping does not wait for it,
    /// then reaped.
    ///
    /// # Errors
    ///
    /// `error`, or the refusal of the system to reap.
    #[cfg(feature = "runs")]
    pub(crate) fn reap_unread(&mut self, error: io::Error) -> io::Result<ExitStatus> {
        if is_reaped_elsewhere(&error) {
            self.state = LeaderState::ReapedElsewhere;
            return Err(error);
        }
        self.stop_whole();
        self.reap(Err(error))
    }
}

/// Whether `error` says the leader is no longer a child of this process (`ECHILD`): reaped by
/// another, the system for a launcher that ignores `SIGCHLD` among them.
fn is_reaped_elsewhere(error: &io::Error) -> bool {
    error.raw_os_error() == Some(rustix::io::Errno::CHILD.raw_os_error())
}

impl Drop for TreeHeld {
    fn drop(&mut self) {
        if self.held() {
            self.stop_whole();
            // A destruction has no one to tell of a refusal to reap.
            let _reaped = self.reap(Ok(()));
        }
    }
}
