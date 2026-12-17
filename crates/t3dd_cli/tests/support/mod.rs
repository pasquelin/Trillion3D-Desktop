//! Aids of the tests of the crate: the waits of a test for a process or a file, and the processes
//! a test made, stopped when it ends.

#[cfg(unix)]
use std::path::Path;
#[cfg(unix)]
use std::process::{Command, Stdio};
use std::time::Duration;

use t3dd_base::test_support::{TEST_WAIT_LIMIT, until_within};

/// Fixed (test): the pause between two looks of a test that waits for a process or a file.
const LOOK_EVERY: Duration = Duration::from_millis(10);

/// Whether `look` holds within the wait of a test, looked at every [`LOOK_EVERY`].
pub fn seen(look: &mut dyn FnMut() -> bool) -> bool {
    until_within(TEST_WAIT_LIMIT, LOOK_EVERY, look)
}

/// Whether the process `pid` still lives (a signal 0 reaches it).
#[cfg(unix)]
pub fn alive(pid: &str) -> bool {
    Command::new("kill")
        .args(["-0", pid])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Whether the process `pid` is gone within the wait of a test, or only waits for the system to
/// reap it.
#[cfg(unix)]
pub fn gone(pid: &str) -> bool {
    seen(&mut || !alive(pid))
}

/// A process a test made, stopped when the test ends, whatever it gives: a test that fails leaves
/// nothing running behind it.
#[cfg(unix)]
pub struct StoppedAtTheEnd(pub String);

#[cfg(unix)]
impl Drop for StoppedAtTheEnd {
    fn drop(&mut self) {
        if !self.0.is_empty() && alive(&self.0) {
            let _stopped = Command::new("kill")
                .args(["-KILL", &self.0])
                .stderr(Stdio::null())
                .status();
        }
    }
}

/// The number of the process `pid_file` names, once it is written within the wait of a test:
/// stopped when the test ends.
#[cfg(unix)]
pub fn pid_written(pid_file: &Path) -> Option<StoppedAtTheEnd> {
    let mut pid = String::new();
    let written = seen(&mut || {
        pid = std::fs::read_to_string(pid_file)
            .unwrap_or_default()
            .trim()
            .to_owned();
        !pid.is_empty()
    });
    written.then_some(StoppedAtTheEnd(pid))
}
