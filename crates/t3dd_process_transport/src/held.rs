//! A program launched once, waited for by its caller, whose whole tree is held from its creation
//! (option `held`): a timed build of the tooling, which its caller may stop at any time.
//!
//! - **Unix**: the program leads a group of processes of its own, which every process it starts
//!   inherits; one whose parent ended, given to the first process of the system, stays in it.
//! - **Windows**: the program runs in a job object, which every process it starts enters; one
//!   whose parent ended stays in it.
//!
//! A tree never outlives the program that holds it by a stop of that program. Under Unix, a group
//! of its own no longer gets what the terminal sends to the group of the launcher: the signals
//! that stop the launcher (`SIGINT`, `SIGTERM`, `SIGHUP`, `SIGQUIT`, each unless its own launcher
//! ignores it) end every group held, then act on the launcher as they would have; `SIGTSTP`
//! freezes them, and the launcher resumed resumes them. Under Windows, the console still reaches
//! the tree, and the last handle of the job closing ends it. A launcher ended by force
//! (`SIGKILL`) leaves its tree under Unix. Another system holds the leader alone.

#[cfg(not(any(unix, windows)))]
mod other;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(any(unix, windows))]
pub use crate::tree::TreeHeld;
#[cfg(not(any(unix, windows)))]
pub use other::{TreeEnder, TreeHeld};
#[cfg(unix)]
pub use unix::TreeEnder;
#[cfg(unix)]
pub(crate) use unix::{let_go, spawn_relayed};
#[cfg(windows)]
pub use windows::TreeEnder;
