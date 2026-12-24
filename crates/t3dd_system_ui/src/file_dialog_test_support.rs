//! What the tests on the main thread look at without showing a box of files.

use objc2::rc::Retained;
use objc2_app_kit::NSSavePanel;

use crate::file_dialog::FileDialogRequest;

/// The box of the system `dialog` asks, as it is shown, but not shown; none off the main thread.
pub fn unshown_file_dialog(dialog: &FileDialogRequest) -> Option<Retained<NSSavePanel>> {
    let main = t3dd_metal_bridge::main_thread().ok()?;
    Some(crate::shell::file_dialog::appkit::made(dialog, main))
}
