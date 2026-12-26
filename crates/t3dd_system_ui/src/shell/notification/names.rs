//! The names of the notifications of one run of the program.

use std::time::{SystemTime, UNIX_EPOCH};

/// Fixed (format): what the system gives back when a person presses the button of a notification.
#[cfg(any(target_os = "linux", windows, test))]
pub(crate) const BUTTON: &str = "t3dd.action";
/// Fixed (format): what it gives back for a press on the body.
#[cfg(any(target_os = "linux", windows, test))]
pub(crate) const BODY: &str = "t3dd.body";

/// The names of the notifications of one run of the program: the centre keeps those of the runs
/// before, whose numbers are the same.
#[derive(Clone, Debug)]
pub(crate) struct Names(String);

impl Names {
    /// Those of this run, by its process and the time of the clock.
    pub(crate) fn of_this_run() -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.map_or(0, |now| now.as_nanos());
        Self(format!("t3dd.{}.{now}.", std::process::id()))
    }

    pub(crate) fn name(&self, request: u64) -> String {
        format!("{}{request}", self.0)
    }

    /// The request `name` names; none for one of another run.
    #[cfg(any(target_os = "macos", target_os = "linux", test))]
    pub(crate) fn request(&self, name: &str) -> Option<u64> {
        name.strip_prefix(&self.0)?.parse().ok()
    }
}
