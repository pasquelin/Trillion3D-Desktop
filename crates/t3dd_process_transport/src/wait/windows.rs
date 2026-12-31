//! The wait for the leader under Windows: the wait of the standard library on the handle of the
//! leader alone, which does not poll.

use process_wrap::std::ChildWrapper;

/// Waits for the end of the leader of a call alone: the wait of the standard library on its
/// handle, through the wrapper under the job (`inner_mut`), never the wait of the whole job,
/// which looks at the job at an interval. Windows gives the number of a process whose handle stays
/// open to no other process. It does not poll: no pause is ever made, `_stopped_look` unread.
pub(crate) fn await_leader(
    mut leader: crate::tree::Leader,
    _stopped_look: &dyn Fn() -> std::time::Duration,
) -> crate::tree::LeaderEnd {
    let status = leader.inner_mut().wait();
    (leader, status)
}
