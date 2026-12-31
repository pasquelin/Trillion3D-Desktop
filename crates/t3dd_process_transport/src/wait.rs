//! The wait for the end of the leader of a call, without polling and, under Unix, without reaping
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/023-core-transport-par-processus.md`
//! point 5): written once, for the transport and for the tooling; and the grouped wait of the
//! one-shot launches
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/023-core-transport-par-processus.md`
//! point 17).

#[cfg(all(unix, feature = "runs"))]
pub(crate) mod grouped;
#[cfg(unix)]
mod unix;
#[cfg(all(windows, feature = "provider"))]
mod windows;

#[cfg(all(unix, feature = "provider"))]
pub(crate) use unix::await_leader;
#[cfg(unix)]
pub use unix::wait_for_end_unreaped;
#[cfg(all(windows, feature = "provider"))]
pub(crate) use windows::await_leader;
