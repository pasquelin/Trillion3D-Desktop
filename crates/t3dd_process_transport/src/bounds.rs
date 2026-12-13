//! The bounds of the settings that the programs taking the transport declare, written once here
//! (docs/design/core.md, amendment 74, point 14), and the names of the structure of the
//! transport.
//!
//! The crate declares no setting: each program declares its own (the editor its
//! `editor.dev_tools.*`, the tool `t3dd` its `cli.provider.*`) and passes them through
//! `LaunchSource`; each declaration writes its range from the pairs of constants below, which the
//! attribute of the ranges takes as numbers.

use core::time::Duration;

/// Fixed (bound): the longest wait of a call of any program, one hour. No deadline of any program
/// passes it; a call whose deadline does is answered `Failed`, nothing launched. The files of the
/// calls older than it are removed at the birth of a transport: no call lives longer.
pub const LONGEST_CALL_WAIT: Duration = Duration::from_secs(60 * 60);

/// Fixed (bound): the least deadline of a call, one second: a call of the tooling launches
/// `cargo`, which takes longer to start than that.
pub const CALL_WAIT_MS_LEAST: u64 = 1_000;

/// Fixed (bound): the greatest deadline of a call, [`LONGEST_CALL_WAIT`] in milliseconds,
/// computed from it and never written twice.
pub const CALL_WAIT_MS_MOST: u64 = duration_millis(LONGEST_CALL_WAIT);

/// Fixed (bound): the least capacity of the queue of a transport: one call waiting.
pub const QUEUE_CAPACITY_LEAST: u32 = 1;

/// Fixed (bound): the greatest capacity of the queue of a transport: past it, a caller asks more
/// than a tool can serve one at a time.
pub const QUEUE_CAPACITY_MOST: u32 = 4_096;

/// Fixed (bound): the least end kept of the error stream: none.
pub const ERROR_TAIL_BYTES_LEAST: u32 = 0;

/// Fixed (bound): the greatest end kept of the error stream, 64 KiB: the end of a long error of
/// the compiler, never a whole log.
pub const ERROR_TAIL_BYTES_MOST: u32 = 65_536;

/// Fixed (bound): the shortest event line passed, a line of today with its margin.
pub const EVENT_LINE_BYTES_LEAST: u32 = 256;

/// Fixed (bound): the longest event line passed: an event line is not a document, and the buffer
/// made once per transport stays small.
pub const EVENT_LINE_BYTES_MOST: u32 = 65_536;

/// Fixed (bound): the shortest pause before a child frozen from outside is looked at again.
pub const STOPPED_LOOK_MS_LEAST: u64 = 10;

/// Fixed (bound): the longest pause before a child frozen from outside is looked at again.
pub const STOPPED_LOOK_MS_MOST: u64 = 10_000;

/// Fixed (structure): the folder of the files of the calls, under the temporary folder of the
/// system.
pub(crate) const OUTPUT_FOLDER: &str = "t3dd-provider";

/// Fixed (structure): the extension of the file that holds the standard output of a call.
pub(crate) const OUTPUT_EXTENSION: &str = "out";

/// Fixed (structure): the `exit` of an outcome `Failed` when nothing was launched.
pub(crate) const NOT_LAUNCHED: &str = "not launched";

/// The whole milliseconds of `duration`, at compile time; a duration past `u64::MAX`
/// milliseconds is held at that.
const fn duration_millis(duration: Duration) -> u64 {
    let Some(whole) = duration.as_secs().checked_mul(MILLIS_PER_SECOND) else {
        return u64::MAX;
    };
    whole.saturating_add(duration.subsec_millis() as u64)
}

/// Fixed (standard): the milliseconds of a second.
const MILLIS_PER_SECOND: u64 = 1_000;
