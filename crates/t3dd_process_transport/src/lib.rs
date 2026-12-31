//! The transport of a command provider by a child process (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/023-core-transport-par-processus.md`).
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
//! The option `runs` adds the one-shot launches of a program (`ToolRuns`,
//! `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/023-core-transport-par-processus.md`
//! point 17): a compiler of shaders, a program launched in the foreground; over the same tree and
//! wait, each launch returns at once, its whole tree stopped at its deadline, at its cancel, at the
//! end of its leader and with its owner, its end seen by one thread for every end.
//!
//! The option `held` adds a program launched once and waited for by its caller, its whole tree held
//! (`TreeHeld::launch_held`): a timed build of the tooling.
//!
//! Without an option, only the wait without reaping (`wait_for_end_unreaped`, under Unix) and the
//! search of a program in the path (`programs_on_path`,
//! `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/023-core-transport-par-processus.md`
//! point 18) are built. The tooling takes the option `held`, whose tree waits without reaping by
//! `TreeHeld::wait_unreaped`.
//!
//! A crate of the tools (`kind = "tool"`): no game links it.

#[cfg(any(feature = "provider", all(feature = "runs", any(unix, windows))))]
mod bounds;
#[cfg(feature = "held")]
mod held;
#[cfg(all(windows, any(feature = "provider", feature = "held")))]
mod job;
#[cfg(feature = "provider")]
mod stream;
#[cfg(feature = "provider")]
mod transport;
#[cfg(any(
    feature = "provider",
    all(unix, feature = "runs"),
    all(feature = "held", any(unix, windows))
))]
mod tree;
#[cfg(any(unix, all(windows, feature = "provider")))]
mod wait;

mod path_search;
#[cfg(all(feature = "runs", any(unix, windows)))]
mod runs;

#[cfg(test)]
mod tests;

#[cfg(feature = "provider")]
pub use bounds::{
    CALL_WAIT_MS_LEAST, CALL_WAIT_MS_MOST, ERROR_TAIL_BYTES_LEAST, ERROR_TAIL_BYTES_MOST,
    EVENT_LINE_BYTES_LEAST, EVENT_LINE_BYTES_MOST, LONGEST_CALL_WAIT, QUEUE_CAPACITY_LEAST,
    QUEUE_CAPACITY_MOST, STOPPED_LOOK_MS_LEAST, STOPPED_LOOK_MS_MOST,
};
#[cfg(all(feature = "runs", any(unix, windows)))]
pub use bounds::{RUN_DEADLINE_MOST, RUNS_IN_FLIGHT_LEAST, RUNS_IN_FLIGHT_MOST};
#[cfg(feature = "held")]
pub use held::{TreeEnder, TreeHeld};
pub use path_search::programs_on_path;
#[cfg(all(feature = "runs", any(unix, windows)))]
pub use runs::{
    RunDeadline, RunOutputs, StopAsk, ToolLaunch, ToolRunEnd, ToolRunId, ToolRunRefused, ToolRuns,
};
#[cfg(feature = "provider")]
pub use transport::{
    CallSettings, ChildTransport, LaunchDescription, LaunchSource, provider_declaration,
};

#[cfg(unix)]
pub use wait::wait_for_end_unreaped;
