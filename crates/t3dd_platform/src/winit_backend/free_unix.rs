//! What winit gives of the free systems of the Unix family (Linux, the BSD): the identity of a
//! display, and whether the session is Wayland or X11.

use winit::event_loop::EventLoop;
use winit::monitor::MonitorHandle;

/// The identity of `monitor` the system gives: its number, under X11 as under Wayland (the same
/// call reads either).
pub(super) fn identity(monitor: &MonitorHandle) -> Option<u64> {
    use winit::platform::x11::MonitorHandleExtX11 as _;
    Some(u64::from(monitor.native_id()))
}

/// Whether the loop `event_loop` runs on Wayland rather than X11, read once.
pub(super) fn wayland_session(event_loop: &EventLoop<()>) -> Option<bool> {
    use winit::platform::wayland::EventLoopExtWayland as _;
    Some(event_loop.is_wayland())
}
