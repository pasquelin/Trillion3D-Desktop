//! What the module does with the windows of the system, on the main thread.

#[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
pub(crate) mod alert;
#[cfg(target_os = "macos")]
pub(crate) mod appkit;
#[cfg(any(target_os = "linux", windows, test))]
mod cut;
#[cfg(any(windows, test))]
pub(crate) mod door;
pub(crate) mod file_dialog;
#[cfg(any(target_os = "macos", test))]
pub(crate) mod header;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
pub(crate) mod line;
#[cfg(any(target_os = "macos", windows, test))]
pub(crate) mod menu;
#[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
pub(crate) mod notification;
#[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
pub(crate) mod popup;
pub(crate) mod sheet;
#[cfg(any(target_os = "macos", windows, test))]
pub(crate) mod tips;
#[cfg(windows)]
pub(crate) mod win32;

use t3dd_base::Nanos;
use t3dd_math::PAIR_PARTS;
use t3dd_platform::{HeaderWindow, HeaderWindows, PlatformEvent, WindowId, WindowKeepAlive};

/// What the line of the module serves beside the headers, on the main thread.
pub(crate) trait SystemPart {
    /// The window `id` is about to close: what is attached to it, or kept on it, goes before it.
    fn closing(&mut self, _id: WindowId, _window: &dyn HeaderWindow) {}
    /// The window `window` opened, or was open already.
    fn opened(&mut self, _window: WindowId) {}
    /// An event of the system, of the window `window` when it is one of ours. Allocates nothing
    /// but while a surface is open.
    fn event(&mut self, _window: Option<WindowId>, _event: &PlatformEvent<'_>) {}
    /// The header of `window` took a press, which no event tells.
    fn pressed(&mut self, _window: WindowId) {}
    /// The header of the window `id` asks its menu, by a second click at `second_click_px` (pixels of the
    /// window) or by its icon: whether this part opens it.
    fn window_menu(&mut self, _id: WindowId, _second_click_px: Option<[f64; PAIR_PARTS]>) -> bool {
        false
    }
    /// The window `window` is gone.
    fn closed(&mut self, _window: WindowId) {}
    /// Puts `window`, a child about to be raised again, over `over`, which the system ties it to: whether
    /// it did.
    fn put_over(&mut self, _window: &dyn HeaderWindow, _over: &WindowKeepAlive) -> bool {
        false
    }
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
