//! The whole tree of processes of a call, held from its creation
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/023-core-transport-par-processus.md`
//! point 7): a group of its own under Unix, a job object under Windows; its last signal, its
//! reaping, and the guard (`TreeHeld`) whose destruction stops and reaps a tree a fallen thread
//! left in flight. Without a group or a job, nothing is launched. The one-shot launches of the
//! option `runs` take the same tree under Unix
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/023-core-transport-par-processus.md`
//! point 17); under Windows, theirs is the job of `process-wrap` over `tokio` (`crate::runs`).

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use unix::TreeHeld;
#[cfg(all(unix, feature = "runs"))]
pub(crate) use unix::is_reaped_elsewhere;
#[cfg(all(unix, feature = "provider"))]
pub(crate) use unix::{Leader, LeaderEnd};
#[cfg(windows)]
pub use windows::TreeHeld;
#[cfg(all(windows, feature = "provider"))]
pub(crate) use windows::{Leader, LeaderEnd};

#[cfg(feature = "provider")]
use std::process::ChildStderr;

/// What a launch gives: the tree held by the thread of the transport, the leader the waiting
/// thread waits for, and the read end of the pipe of its error stream.
#[cfg(feature = "provider")]
pub(crate) struct Launched {
    /// The tree, held until its reaping.
    pub(crate) tree: TreeHeld,
    /// What the waiting thread waits for.
    pub(crate) leader: Leader,
    /// The read end of the pipe of the error stream.
    pub(crate) stderr: ChildStderr,
}
