//! What the tests on the main thread look at without showing an alert or a box of files.

use objc2::rc::Retained;
use objc2_app_kit::{NSAlert, NSSavePanel};

use crate::alert::AlertRequest;
use crate::file_dialog::FileDialogRequest;

/// The alert of the system `alert` asks, as it is shown, but not shown; none off the main thread.
pub fn unshown_alert(alert: &AlertRequest) -> Option<Retained<NSAlert>> {
    let main = t3dd_metal_bridge::main_thread().ok()?;
    Some(crate::shell::alert::appkit::made(alert, main))
}

/// The box of the system `dialog` asks, as it is shown, but not shown; none off the main thread.
pub fn unshown_file_dialog(dialog: &FileDialogRequest) -> Option<Retained<NSSavePanel>> {
    let main = t3dd_metal_bridge::main_thread().ok()?;
    Some(crate::shell::file_dialog::appkit::made(dialog, main))
}
