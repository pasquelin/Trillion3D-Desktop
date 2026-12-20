//! The bounds of the settings that the programs taking the transport declare, written once here
//! (`001-socle-du-moteur-et-reglages/amendements/072-le-transport-d-un-fournisseur-de-commandes-par-processus.md`, point 14), and the names of the structure of the
//! transport; under the option `runs`, the bounds of the one-shot launches (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`, point 8
//! (j)), written the same way.
//!
//! The crate declares no setting: each program declares its own (the editor its
//! `editor.dev_tools.*`, the tool `t3dd` its `cli.provider.*`) and passes them through
//! `LaunchSource`; each declaration writes its range from the pairs of constants below, which the
//! attribute of the ranges takes as numbers. Each bound names the key of the editor, its twin of
//! the tool `t3dd` reading the same constant; a bound of the one-shot launches names the key of
//! the program that declares it.

use core::time::Duration;

/// Setting bound (editor.dev_tools.call_wait_ms): the longest wait of a call of any program, one
/// hour (and its twin `cli.provider.call_wait_ms` of the tool `t3dd`). No deadline of any program
/// passes it; a call whose deadline does is answered `Failed`, nothing launched. The files of the
/// calls older than it are removed at the birth of a transport: no call lives longer.
#[cfg(feature = "provider")]
pub const LONGEST_CALL_WAIT: Duration = Duration::from_secs(60 * 60);

/// Setting bound (editor.dev_tools.call_wait_ms): the least deadline of a call (and its twin
/// `cli.provider.call_wait_ms` of the tool `t3dd`), one second: a call of the tooling launches
/// `cargo`, which takes longer to start than that.
#[cfg(feature = "provider")]
pub const CALL_WAIT_MS_LEAST: u64 = 1_000;

/// Setting bound (editor.dev_tools.call_wait_ms): the greatest deadline of a call (and its twin
/// `cli.provider.call_wait_ms` of the tool `t3dd`), [`LONGEST_CALL_WAIT`] in milliseconds, computed
/// from its whole seconds and never written twice.
#[cfg(feature = "provider")]
pub const CALL_WAIT_MS_MOST: u64 = LONGEST_CALL_WAIT.as_secs() * MILLIS_PER_SECOND;

/// Setting bound (editor.dev_tools.queue_capacity): the least capacity of the queue of a
/// transport (and its twin `cli.provider.queue_capacity` of the tool `t3dd`): one call waiting.
#[cfg(feature = "provider")]
pub const QUEUE_CAPACITY_LEAST: u32 = 1;

/// Setting bound (editor.dev_tools.queue_capacity): the greatest capacity of the queue of a
/// transport (and its twin `cli.provider.queue_capacity` of the tool `t3dd`): past it, a caller
/// asks more than a tool can serve one at a time.
#[cfg(feature = "provider")]
pub const QUEUE_CAPACITY_MOST: u32 = 4_096;

/// Setting bound (editor.dev_tools.error_tail_bytes): the least end kept of the error stream (and
/// its twin `cli.provider.error_tail_bytes` of the tool `t3dd`): none.
#[cfg(feature = "provider")]
pub const ERROR_TAIL_BYTES_LEAST: u32 = 0;

/// Setting bound (editor.dev_tools.error_tail_bytes): the greatest end kept of the error stream
/// (and its twin `cli.provider.error_tail_bytes` of the tool `t3dd`), 64 KiB: the end of a long
/// error of the compiler, never a whole log.
#[cfg(feature = "provider")]
pub const ERROR_TAIL_BYTES_MOST: u32 = 65_536;

/// Setting bound (editor.dev_tools.event_line_bytes): the shortest event line passed (and its twin
/// `cli.provider.event_line_bytes` of the tool `t3dd`), a line of today with its margin.
#[cfg(feature = "provider")]
pub const EVENT_LINE_BYTES_LEAST: u32 = 256;

/// Setting bound (editor.dev_tools.event_line_bytes): the longest event line passed (and its twin
/// `cli.provider.event_line_bytes` of the tool `t3dd`): an event line is not a document, and the
/// buffer made once per transport stays small.
#[cfg(feature = "provider")]
pub const EVENT_LINE_BYTES_MOST: u32 = 65_536;

/// Setting bound (editor.dev_tools.stopped_look_ms): the shortest pause before a child frozen from
/// outside is looked at again (and its twin `cli.provider.stopped_look_ms` of the tool `t3dd`).
#[cfg(feature = "provider")]
pub const STOPPED_LOOK_MS_LEAST: u64 = 10;

/// Setting bound (editor.dev_tools.stopped_look_ms): the longest pause before a child frozen from
/// outside is looked at again (and its twin `cli.provider.stopped_look_ms` of the tool `t3dd`).
#[cfg(feature = "provider")]
pub const STOPPED_LOOK_MS_MOST: u64 = 10_000;

/// Fixed (structure): the folder of the files of the calls, under the temporary folder of the
/// system.
#[cfg(feature = "provider")]
pub(crate) const OUTPUT_FOLDER: &str = "t3dd-provider";

/// Fixed (structure): the extension of the file that holds the standard output of a call.
#[cfg(feature = "provider")]
pub(crate) const OUTPUT_EXTENSION: &str = "out";

/// Fixed (structure): the names of output files tried in a row for one call. A name is taken only
/// by a file of this process still held (Windows) or by the rest of a process fallen under the
/// same number: a few at most, whatever the program or the machine; sixty-four in a row say a
/// folder that is not the transport's own, and the call fails with the reason rather than search
/// further. A guard against a damaged folder, nothing a person tunes.
#[cfg(feature = "provider")]
pub(crate) const OUTPUT_NAME_TRIES: u32 = 64;

/// Fixed (structure): under Windows, how long after the end of the leader the end of the error
/// stream is awaited at least, whatever the deadline: after the last signal to the job, the pipe
/// ends in a few milliseconds, the stop of a job being asynchronous; five seconds leave room to a
/// loaded machine, and bound the wait of a call whose stream a holder outside the job keeps
/// (`001-socle-du-moteur-et-reglages/amendements/072-le-transport-d-un-fournisseur-de-commandes-par-processus.md`, point 8). It plays only after a call stopped or ended,
/// nothing a person tunes.
#[cfg(all(windows, feature = "provider"))]
pub(crate) const STREAM_END_WAIT: Duration = Duration::from_secs(5);

/// Fixed (structure): the `exit` of an outcome `Failed` when nothing was launched.
#[cfg(feature = "provider")]
pub(crate) const NOT_LAUNCHED: &str = "not launched";

/// Fixed (standard): the milliseconds of a second.
#[cfg(feature = "provider")]
const MILLIS_PER_SECOND: u64 = 1_000;

/// Setting bound (shader_build.max_processes): the least capacity of a `ToolRuns`, one launch in
/// flight; the range of the setting of the number of programs launched at once reads this bound.
#[cfg(all(feature = "runs", any(unix, windows)))]
pub const RUNS_IN_FLIGHT_LEAST: u32 = 1;

/// Setting bound (shader_build.max_processes): the greatest capacity of a `ToolRuns`, past any
/// number of compilers a machine runs at once; the range of the setting of the number of programs
/// launched at once reads this bound.
#[cfg(all(feature = "runs", any(unix, windows)))]
pub const RUNS_IN_FLIGHT_MOST: u32 = 1_024;

/// Setting bound (dev.program.deadline_ms): the longest deadline of a one-shot launch, seven days;
/// a longer one ends the launch `NotLaunched`, nothing launched. The range of the setting of a
/// deadline reads this bound (`008-modules-et-compilation/amendements/052-lancer-l-editeur-ou-un-exemple-avec-la-cle-de-la-machine-dev.md`).
#[cfg(all(feature = "runs", any(unix, windows)))]
pub const RUN_DEADLINE_MOST: Duration = Duration::from_secs(7 * 24 * 60 * 60);
