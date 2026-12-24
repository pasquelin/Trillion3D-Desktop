//! What the module does with the windows of the system, on the main thread.

pub(crate) mod alert;
#[cfg(target_os = "macos")]
pub(crate) mod appkit;
#[cfg(target_os = "macos")]
pub(crate) mod bundle;
pub(crate) mod file_dialog;
pub(crate) mod header;
#[cfg(target_os = "macos")]
pub(crate) mod line;
pub(crate) mod menu;
pub(crate) mod sheet;

use t3dd_base::Nanos;
use t3dd_platform::{HeaderWindows, WindowId};

/// What the line of the module serves beside the headers, on the main thread.
pub(crate) trait SystemPart {
    /// The window `window` is about to close: what is attached to it goes before it.
    fn closing(&mut self, window: WindowId);
    /// A turn of the main thread.
    fn serve(&mut self, windows: &mut dyn HeaderWindows, now: Nanos);
    /// When it asks another turn; none while it waits for nothing.
    fn due(&self) -> Option<Nanos>;
    /// Whether it gave everything back, once the module stopped.
    fn ended(&self) -> bool;
}
