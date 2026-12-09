//! What winit gives of macOS alone: the identity of a display.

use winit::event_loop::EventLoop;
use winit::monitor::MonitorHandle;

/// The identity of `monitor` the system gives: its number.
pub(super) fn identity(monitor: &MonitorHandle) -> Option<u64> {
    use winit::platform::macos::MonitorHandleExtMacOS as _;
    Some(u64::from(monitor.native_id()))
}

/// None of X11 nor Wayland.
pub(super) fn wayland_session(_event_loop: &EventLoop<()>) -> Option<bool> {
    None
}
