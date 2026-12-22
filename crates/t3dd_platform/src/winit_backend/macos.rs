//! What winit gives of macOS alone: the identity of a display.

use winit::event_loop::EventLoop;
use winit::monitor::MonitorHandle;
use winit::window::WindowAttributes;

/// The identity of `monitor` the system gives: its number.
pub(super) fn identity(monitor: &MonitorHandle) -> Option<u64> {
    use winit::platform::macos::MonitorHandleExtMacOS as _;
    Some(u64::from(monitor.native_id()))
}

/// The attributes of a window whose header is the interface's: the title bar of the system kept,
/// for its three buttons, but transparent and without its title, the content going up to the top.
pub(super) fn under_own_header(attributes: WindowAttributes) -> WindowAttributes {
    use winit::platform::macos::WindowAttributesExtMacOS as _;
    attributes
        .with_decorations(true)
        .with_titlebar_transparent(true)
        .with_title_hidden(true)
        .with_fullsize_content_view(true)
}

/// None of X11 nor Wayland.
pub(super) fn wayland_session(_event_loop: &EventLoop<()>) -> Option<bool> {
    None
}
