//! What the tests on the main thread look at without showing an alert.

use objc2::rc::Retained;
use objc2_app_kit::NSAlert;

use crate::alert::AlertRequest;

/// The alert of the system `alert` asks, as it is shown, but not shown; none off the main thread.
pub fn unshown_alert(alert: &AlertRequest) -> Option<Retained<NSAlert>> {
    let main = t3dd_metal_bridge::main_thread().ok()?;
    Some(crate::shell::alert::appkit::made(alert, main))
}
