//! The wait for the end of the leader of a call, without polling and, under Unix, without
//! reaping (docs/design/core.md, amendment 74, point 5): written once, for the transport and for
//! the tooling.

#[cfg(unix)]
mod unix;
#[cfg(all(windows, feature = "provider"))]
mod windows;

#[cfg(unix)]
pub use unix::wait_for_end_unreaped;
#[cfg(all(unix, feature = "provider"))]
pub(crate) use unix::wait_number_unreaped;
#[cfg(all(windows, feature = "provider"))]
pub(crate) use windows::wait_leader;
