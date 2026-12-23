//! What winit gives of the free systems of the Unix family (Linux, the BSD): the identity of a
//! display, whether the session is Wayland or X11, and what keeps a child over its parent.

use winit::event_loop::{EventLoop, EventLoopBuilder};
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowAttributes};

use crate::client::ChildRole;

/// Whether this system puts a window without a frame where it is asked, over another window: what a
/// menu or a tooltip needs. X11 does; a session of Wayland is told apart by the loop.
pub(super) const FLOATS_CHILDREN: bool = true;

/// Whether a full screen has a level of its own, which the engine leaves: X11 does not.
pub(super) const FULL_SCREEN_HAS_ITS_LEVEL: bool = false;

/// Whether a place on the desktop is in points: X11 places them in pixels, the same for every display.
pub(super) const DESKTOP_IN_POINTS: bool = false;

/// Whether a new window is sized at the scale of a first display, then put on its own: X11 scales it
/// once shown, and Wayland at its first configuration.
pub(super) const SIZED_BEFORE_PLACED: bool = false;

/// Whether the level of a child keeps it over its parent, written again by the engine as the focus
/// comes and goes (X11; Wayland takes no level).
pub(super) const LEVEL_KEEPS_CHILDREN: bool = true;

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

/// No application is put before another as the loop starts: nothing to ask.
pub(super) fn stay_behind(_builder: &mut EventLoopBuilder<()>) {}

/// The attributes of a child under X11, where winit names no parent: its kind told to the manager
/// of windows; a menu and a tooltip out of its hands, so that it never frames them, moves them, nor
/// gives them the focus. Wayland reads none of it.
pub(super) fn under_parent(
    attributes: WindowAttributes,
    _parent: Option<&Window>,
    role: ChildRole,
) -> WindowAttributes {
    use winit::platform::x11::{WindowAttributesExtX11 as _, WindowType};
    let kind = match role {
        ChildRole::Palette => WindowType::Utility,
        ChildRole::Menu => WindowType::PopupMenu,
        ChildRole::Tooltip => WindowType::Tooltip,
    };
    attributes
        .with_x11_window_type(vec![kind])
        .with_override_redirect(role.floats())
}

/// Whether `window` is maximised.
pub(super) fn maximized(window: &Window) -> bool {
    window.is_maximized()
}

/// No mark of a document not saved on a window of this system: its title says it.
pub(super) fn document_edited(_window: &Window, _on: bool) {}
