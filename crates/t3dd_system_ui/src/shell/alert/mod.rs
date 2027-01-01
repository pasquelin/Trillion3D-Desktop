//! The alerts of the system on the main thread.

#[cfg(any(target_os = "linux", windows, test))]
use super::cut::cut;
use super::sheet::Shown;
use crate::alert::{AlertRequest, AlertState};

#[cfg(target_os = "macos")]
pub(crate) mod appkit;
#[cfg(any(windows, test))]
mod system_words;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(windows)]
pub(crate) mod win32;
#[cfg(target_os = "linux")]
pub(crate) mod zenity;

/// The start of `words` within `lines` lines and `signs` signs, which says when words are left out; the
/// blanks around them take no room. Such a box neither scrolls nor stops at the edge of the screen: longer
/// words would push its buttons out.
#[cfg(any(target_os = "linux", windows, test))]
fn fitting(words: &str, lines: u32, signs: u32) -> String {
    let signs = usize::try_from(signs).unwrap_or(usize::MAX);
    let mut lines_left = lines;
    let (kept, mark) = cut(words.trim(), signs, |sign| {
        if sign.starts_with(['\r', '\n']) {
            lines_left = lines_left.saturating_sub(1);
        }
        // Past the last line, no sign has room.
        if lines_left == 0 { usize::MAX } else { 1 }
    });
    format!("{kept}{mark}")
}

impl Shown for AlertRequest {
    const ASKED: AlertState = AlertState::Asked;
    const OPEN: AlertState = AlertState::Open;
    const ABSENT: Option<AlertState> = Some(AlertState::Absent);

    /// A press begun before the alert shows must not end on one of its buttons.
    fn after_release(&self) -> bool {
        self.person_only
    }
}
