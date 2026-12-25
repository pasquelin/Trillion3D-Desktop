//! What winit gives of the other systems (Android, iOS): no identity of a display as a number, none
//! of X11 nor Wayland, and no window over another.

use t3dd_math::PAIR_PARTS;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopBuilder};
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowAttributes};

use super::no_window_menu;
use crate::backend::WindowError;
use crate::client::ChildRole;

/// Whether this system puts a window without a frame where it is asked, over another window: what a
/// menu or a tooltip needs.
pub(super) const FLOATS_CHILDREN: bool = false;

/// Whether a full screen has a level of its own, which the engine leaves: no level is
/// written here.
pub(super) const FULL_SCREEN_HAS_ITS_LEVEL: bool = false;

/// Whether a place on the desktop is in points: no window is placed here.
pub(super) const DESKTOP_IN_POINTS: bool = false;

/// Whether a new window is sized at the scale of a first display, then put on its own: no window is
/// placed here.
pub(super) const SIZED_BEFORE_PLACED: bool = false;

/// Whether the level of a child keeps it over its parent, written by the engine: no window is over
/// another here.
pub(super) const LEVEL_KEEPS_CHILDREN: bool = false;

/// No identity the system gives as a number: the name says the display.
pub(super) fn identity(_monitor: &MonitorHandle) -> Option<u64> {
    None
}

/// None of X11 nor Wayland.
pub(super) fn wayland_session(_event_loop: &EventLoop<()>) -> Option<bool> {
    None
}

/// No application is put before another as the loop starts: nothing to ask.
pub(super) fn stay_behind(_builder: &mut EventLoopBuilder<()>) {}

/// A child is a window as another here.
pub(super) fn under_parent(
    attributes: WindowAttributes,
    _parent: Option<&Window>,
    _role: ChildRole,
) -> WindowAttributes {
    attributes
}

/// Whether `window` is maximised.
pub(super) fn maximized(window: &Window) -> bool {
    window.is_maximized()
}

/// No mark of a document not saved on a window of this system: its title says it.
pub(super) fn document_edited(_window: &Window, _on: bool) {}

/// No menu of a window waits for the button here.
pub(super) fn menu_on_release(_event_loop: &ActiveEventLoop) -> bool {
    false
}

/// No menu of a window here.
///
/// # Errors
///
/// `window.menu_unavailable`, always.
pub(super) fn window_menu(_window: &Window, _at_px: [f64; PAIR_PARTS]) -> Result<(), WindowError> {
    Err(no_window_menu("this system has none"))
}

/// The attributes of a window whose header is the interface's: no frame of the system.
pub(super) fn under_own_header(attributes: WindowAttributes) -> WindowAttributes {
    attributes.with_decorations(false)
}

/// Not asked here: the pointer that rests is said again.
pub(super) fn pointer_px(_window: &Window) -> Option<[f64; PAIR_PARTS]> {
    None
}
