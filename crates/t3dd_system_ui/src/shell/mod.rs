//! What the module does with the windows of the system, on the main thread.

#[cfg(any(target_os = "macos", windows, test))]
pub(crate) mod alert;
#[cfg(target_os = "macos")]
pub(crate) mod appkit;
#[cfg(any(windows, test))]
mod cut;
#[cfg(any(windows, test))]
pub(crate) mod door;
#[cfg(any(target_os = "macos", windows, test))]
pub(crate) mod file_dialog;
#[cfg(any(target_os = "macos", test))]
pub(crate) mod header;
#[cfg(any(target_os = "macos", windows))]
pub(crate) mod line;
pub(crate) mod menu;
#[cfg(any(target_os = "macos", windows, test))]
pub(crate) mod notification;
#[cfg(any(target_os = "macos", test))]
pub(crate) mod popup;
#[cfg(any(target_os = "macos", windows, test))]
pub(crate) mod sheet;
#[cfg(windows)]
pub(crate) mod win32;

use t3dd_base::Nanos;
use t3dd_platform::{HeaderWindow, HeaderWindows, PlatformEvent, WindowId};

/// What the line of the module serves beside the headers, on the main thread.
pub(crate) trait SystemPart {
    /// The window `window` is about to close: what is attached to it goes before it.
    fn closing(&mut self, window: WindowId);
    /// The window `window` opened, or was open already.
    fn opened(&mut self, _window: WindowId) {}
    /// An event of the system, of the window `window` when it is one of ours. Allocates nothing
    /// but while a surface is open.
    fn event(&mut self, _window: Option<WindowId>, _event: &PlatformEvent<'_>) {}
    /// The header of `window` took a press, which no event tells.
    fn pressed(&mut self, _window: WindowId) {}
    /// The window `window` is gone.
    fn closed(&mut self, _window: WindowId) {}
    /// Shows `window`, a child raised again, without the focus: whether it did.
    fn show_raised(&mut self, _window: &dyn HeaderWindow) -> bool {
        false
    }
    /// A turn of the main thread.
    fn serve(&mut self, windows: &mut dyn HeaderWindows, now: Nanos);
    /// When it asks another turn; none while it waits for nothing.
    fn due(&self) -> Option<Nanos>;
    /// Whether it gave everything back, once the module stopped.
    fn ended(&self) -> bool;
}
