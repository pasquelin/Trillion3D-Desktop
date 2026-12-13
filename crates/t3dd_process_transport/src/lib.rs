//! The transport of a command provider by a child process (docs/design/core.md, amendment 74).
//!
//! A program that federates a provider outside it (the tool `t3dd`, the editor) launches it as a
//! child process for each call: `provider_declaration` makes the provider, served by a
//! `ChildTransport` that implements `t3dd_command::ProviderTransport`.
//!
//! - **The whole tree of a call stops**: a group of its own under Unix, a job object under
//!   Windows, held before the child runs; a call cancelled, past its deadline or ended leaves no
//!   process of its tree alive. Without a group or a job, nothing is launched.
//! - **The end is awaited without polling**: `waitid` without reaping under Unix, the wait on the
//!   handle of the leader under Windows; a pause only while a freeze from outside lasts.
//! - **The event lines are read as they come**, from a pipe, by a thread of its own, and passed
//!   to the reply without allocation; the end of a call never waits for the end of that pipe.
//! - **The settings are read again at each call**, through `LaunchSource`; the crate declares
//!   none, and publishes their bounds, written once.
//!
//! Without the option `provider` (on by default), only the wait without reaping is built, which
//! the tooling takes under Unix: `wait_for_end_unreaped`.
//!
//! A crate of the tools (`kind = "tool"`): no game links it.

#[cfg(feature = "provider")]
mod bounds;
#[cfg(feature = "provider")]
mod stream;
#[cfg(feature = "provider")]
mod transport;
#[cfg(feature = "provider")]
mod tree;
#[cfg(any(unix, all(windows, feature = "provider")))]
mod wait;

#[cfg(all(test, feature = "provider"))]
mod tests;

#[cfg(feature = "provider")]
pub use bounds::{
    CALL_WAIT_MS_LEAST, CALL_WAIT_MS_MOST, ERROR_TAIL_BYTES_LEAST, ERROR_TAIL_BYTES_MOST,
    EVENT_LINE_BYTES_LEAST, EVENT_LINE_BYTES_MOST, LONGEST_CALL_WAIT, QUEUE_CAPACITY_LEAST,
    QUEUE_CAPACITY_MOST, STOPPED_LOOK_MS_LEAST, STOPPED_LOOK_MS_MOST,
};
#[cfg(feature = "provider")]
pub use transport::{
    CallSettings, ChildTransport, LaunchDescription, LaunchSource, provider_declaration,
};

/// Locks `mutex`; a lock a fallen thread left is taken all the same: what each lock of the crate
/// holds stays whole between two of its steps.
#[cfg(feature = "provider")]
pub(crate) fn locked<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
#[cfg(unix)]
pub use wait::wait_for_end_unreaped;
