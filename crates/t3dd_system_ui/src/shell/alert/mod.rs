//! The alerts of the system on the main thread.

use super::sheet::Shown;
use crate::alert::{AlertRequest, AlertState};

#[cfg(target_os = "macos")]
pub(crate) mod appkit;
#[cfg(test)]
pub(crate) mod tests;

impl Shown for AlertRequest {
    const ASKED: AlertState = AlertState::Asked;
    const OPEN: AlertState = AlertState::Open;
    const ABSENT: Option<AlertState> = Some(AlertState::Absent);

    /// A press begun before the alert shows must not end on one of its buttons.
    fn after_release(&self) -> bool {
        self.person_only
    }
}
