//! The whole tree of processes of a call, held from its creation (docs/design/core.md, amendment
//! 74, point 7): a group of its own under Unix, a job object under Windows; its last signal, its
//! reaping, and the guard (`TreeHeld`) whose destruction stops and reaps a tree a fallen thread
//! left in flight. Without a group or a job, nothing is launched.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub(crate) use unix::{Leader, LeaderEnd, TreeHeld};
#[cfg(windows)]
pub(crate) use windows::{Leader, LeaderEnd, TreeHeld};

use std::process::ChildStderr;

/// What a launch gives: the tree held by the thread of the transport, the leader the waiting
/// thread waits for, and the read end of the pipe of its error stream.
pub(crate) struct Launched {
    /// The tree, held until its reaping.
    pub(crate) tree: TreeHeld,
    /// What the waiting thread waits for.
    pub(crate) leader: Leader,
    /// The read end of the pipe of the error stream.
    pub(crate) stderr: ChildStderr,
}
