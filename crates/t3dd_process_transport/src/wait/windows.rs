//! The wait for the leader under Windows: the wait of the standard library on the handle of the
//! leader alone, which does not poll.

use std::io;
use std::process::ExitStatus;

use process_wrap::std::{ChildWrapper, JobObjectChild};

/// Waits for the end of the leader of `child` alone: the wait of the standard library on its
/// handle, through the wrapper under the job (`inner_mut`), never the wait of the whole job,
/// which looks at the job at an interval. Windows gives the number of a process whose handle stays
/// open to no other process.
fn wait_leader(child: &mut JobObjectChild) -> io::Result<ExitStatus> {
    child.inner_mut().wait()
}

/// Waits for the end of the leader of a call, on its handle alone, which does not poll: no pause
/// is ever made, `_stopped_look` unread.
pub(crate) fn await_leader(
    mut leader: crate::tree::Leader,
    _stopped_look: &dyn Fn() -> std::time::Duration,
) -> crate::tree::LeaderEnd {
    let status = wait_leader(&mut leader);
    (leader, status)
}
