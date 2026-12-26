//! The boxes of files of the system on the main thread.

use super::sheet::Shown;
use crate::file_dialog::{FileDialogRequest, FileDialogState};

#[cfg(target_os = "macos")]
pub(crate) mod appkit;
#[cfg(target_os = "linux")]
pub(crate) mod desktop;
#[cfg(any(windows, test))]
pub(crate) mod system_words;
#[cfg(test)]
mod tests;
#[cfg(windows)]
pub(crate) mod win32;

impl Shown for FileDialogRequest {
    const ASKED: FileDialogState = FileDialogState::Asked;
    const OPEN: FileDialogState = FileDialogState::Open;
    /// The interface draws no box of files of its own (DEC-275): one that cannot show is cancelled.
    const ABSENT: Option<FileDialogState> = None;
}
