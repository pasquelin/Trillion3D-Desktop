//! The wait without reaping under Unix: `waitid` with `EXITED` and `NOWAIT`.

use std::io;
use std::process::Child;
use std::thread;
use std::time::Duration;

use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};

/// Waits for the end of `child`, a child of this process, without reaping it: its number stays
/// its own, and the system gives it to no other process, until its owner reaps it
/// (`Child::wait`). A child frozen by a signal is looked at again after a pause of
/// `stopped_look`, the only poll, while a freeze from outside lasts.
///
/// # Errors
///
/// The error of the system when it refuses to wait so: the caller then reaps first.
pub fn wait_for_end_unreaped(child: &Child, stopped_look: Duration) -> io::Result<()> {
    wait_number_unreaped(Pid::from_child(child), &|| stopped_look)
}

/// Waits for the end of the child numbered `pid` without reaping it (`waitid`, `EXITED` and
/// `NOWAIT`), made again when the system interrupts it. An answer counts for an end only when the
/// child `exited`, was `killed` or `dumped`: macOS answers such a wait for a child frozen by a
/// signal too. Any other answer is followed by a pause of `stopped_look()`, read again at each
/// pause, then the wait starts again: the only poll, while a freeze from outside lasts.
fn wait_number_unreaped(pid: Pid, stopped_look: &dyn Fn() -> Duration) -> io::Result<()> {
    loop {
        let answer = rustix::io::retry_on_intr(|| {
            waitid(
                WaitId::Pid(pid),
                WaitIdOptions::EXITED | WaitIdOptions::NOWAIT,
            )
        })
        .map_err(io::Error::from)?;
        if answer.is_some_and(|status| status.exited() || status.killed() || status.dumped()) {
            return Ok(());
        }
        thread::sleep(stopped_look());
    }
}

/// Waits for the end of the leader of a call, without reaping it, `stopped_look()` read at each
/// pause before a frozen child is looked at again.
#[cfg(feature = "provider")]
pub(crate) fn await_leader(
    leader: crate::tree::Leader,
    stopped_look: &dyn Fn() -> Duration,
) -> crate::tree::LeaderEnd {
    wait_number_unreaped(leader, stopped_look)
}
