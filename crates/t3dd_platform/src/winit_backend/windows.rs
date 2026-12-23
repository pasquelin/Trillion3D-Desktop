//! What winit gives of Windows alone: the owner of a window, which the system keeps under it.

use winit::event_loop::{EventLoop, EventLoopBuilder};
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowAttributes};

use crate::client::ChildRole;

/// Whether this system puts a window without a frame where it is asked, over another window: what a
/// menu or a tooltip needs.
pub(super) const FLOATS_CHILDREN: bool = true;

/// Whether a full screen has a level of its own, which the engine leaves: none is written
/// here.
pub(super) const FULL_SCREEN_HAS_ITS_LEVEL: bool = false;

/// Whether a place on the desktop is in points: Windows places them in pixels, the same for every display.
pub(super) const DESKTOP_IN_POINTS: bool = false;

/// Whether a new window is sized at the scale of a first display, then put on its own: Windows
/// scales it again as it is put on its own.
pub(super) const SIZED_BEFORE_PLACED: bool = true;

/// Whether the level of a child keeps it over its parent, written by the engine: no here, for the
/// system keeps an owned window over its owner, hides it with it, and lets every other window cover
/// both.
pub(super) const LEVEL_KEEPS_CHILDREN: bool = false;

/// No identity the system gives as a number: the name of its output says the display.
pub(super) fn identity(_monitor: &MonitorHandle) -> Option<u64> {
    None
}

/// None of X11 nor Wayland.
pub(super) fn wayland_session(_event_loop: &EventLoop<()>) -> Option<bool> {
    None
}

/// No application is put before another as the loop starts: nothing to ask.
pub(super) fn stay_behind(_builder: &mut EventLoopBuilder<()>) {}

/// The attributes of a child: owned by `parent`, never its child in the sense of the system, which
/// would cut it at the edges of the parent.
pub(super) fn under_parent(
    attributes: WindowAttributes,
    parent: Option<&Window>,
    _role: ChildRole,
) -> WindowAttributes {
    use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
    use winit::platform::windows::WindowAttributesExtWindows as _;
    let handle = parent.and_then(|parent| parent.window_handle().ok());
    match handle.map(|handle| handle.as_raw()) {
        Some(RawWindowHandle::Win32(owner)) => attributes.with_owner_window(owner.hwnd.get()),
        _ => attributes,
    }
}

/// Whether `window` is maximised.
pub(super) fn maximized(window: &Window) -> bool {
    window.is_maximized()
}

/// No mark of a document not saved on a window of this system: its title says it.
pub(super) fn document_edited(_window: &Window, _on: bool) {}
