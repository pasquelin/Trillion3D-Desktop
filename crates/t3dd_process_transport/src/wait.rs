//! The wait for the end of the leader of a call, without polling and, under Unix, without
//! reaping: written once, for the transport and for
//! the tooling; and the grouped wait of the one-shot launches (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`, point 8 (f)).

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
