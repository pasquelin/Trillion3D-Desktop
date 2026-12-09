//! What winit gives of the other systems (Windows, Android, iOS): no identity of a display as a
//! number (Windows gives the name of its output, which the name of the display says already), and
//! none of X11 nor Wayland.

use winit::event_loop::EventLoop;
use winit::monitor::MonitorHandle;

/// No identity the system gives as a number: the name says the display.
pub(super) fn identity(_monitor: &MonitorHandle) -> Option<u64> {
    None
}

/// None of X11 nor Wayland.
pub(super) fn wayland_session(_event_loop: &EventLoop<()>) -> Option<bool> {
    None
}
