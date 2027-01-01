//! What winit gives of the other systems (Android, iOS): no identity of a display as a number, none
//! of X11 nor Wayland, and no window over another.

use t3dd_math::PAIR_PARTS;
use winit::event::KeyEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopBuilder};
use winit::keyboard::{Key, KeyCode};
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

/// Whether winit takes the button that closes away from a window.
pub(super) const TAKES_CLOSE_AWAY: bool = true;

/// Whether a place on the desktop is in points: no window is placed here.
pub(super) const DESKTOP_IN_POINTS: bool = false;

/// Whether a new window is sized at the scale of a first display, then put on its own: no window is
/// placed here.
pub(super) const SIZED_BEFORE_PLACED: bool = false;

/// Whether the level of a child keeps it over its parent, written by the engine: no window is over
/// another here.
pub(super) const LEVEL_KEEPS_CHILDREN: bool = false;

/// Whether winit loses the key pressed after a text chosen by the mouse in the list of the method of
/// input: under macOS alone.
pub(super) const CHOICE_LOSES_A_KEY: bool = false;

/// Whether a window already out of sight is minimised, or given back, without a word of the system:
/// the engine then reads it at each turn of the loop. No window is minimised here.
pub(super) const MINIMIZES_UNTOLD: bool = false;

/// Whether the engine alone ties the menus and the tooltips to their parent, stacks them and says where
/// they went: no window is over another here.
pub(super) const FLOATING_UNMANAGED: bool = false;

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

/// No window is maximised here, or the system does not say it.
pub(super) fn maximized(_window: &Window) -> Option<bool> {
    None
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

/// No menu of a window here.
pub(super) fn has_window_menu(_window: &Window) -> Option<bool> {
    Some(false)
}

/// This system puts no window under the others.
///
/// # Errors
///
/// `window.system_refused`, always.
pub(super) fn lower(_window: &Window) -> Result<(), WindowError> {
    Err(super::system_refused(&"it puts no window under the others"))
}

/// The attributes of a window whose header is the interface's: no frame of the system.
pub(super) fn under_own_header(attributes: WindowAttributes) -> WindowAttributes {
    attributes.with_decorations(false)
}

/// Not asked here: the pointer that rests is said again.
pub(super) fn pointer_px(_window: &Window) -> Option<[f64; PAIR_PARTS]> {
    None
}

/// Not asked here: a window is where it is put as soon as it is asked.
pub(super) fn pointer_and_corner_px(_window: &Window) -> Option<[[i32; PAIR_PARTS]; PAIR_PARTS]> {
    None
}

/// Never asked here (`FLOATING_UNMANAGED`).
pub(super) fn tie_floating(_window: &Window, _parent: &Window) {}

/// Never asked here (`FLOATING_UNMANAGED`).
pub(super) fn stack_floating(_floating: &[[&Window; PAIR_PARTS]], _front: bool) {}

/// Nothing here: the end of the loop closes no window of another owner.
pub(super) fn closes_free_no_window() {}

/// Not asked here: the system tells the changes alone, or nothing of the sight of a window.
pub(super) fn occluded(_window: &Window) -> Option<bool> {
    None
}

/// winit does not say here what a key types without those held.
pub(super) fn typed_alone(_event: &KeyEvent) -> Option<Key> {
    None
}

/// The layout of the keyboard: winit says it here by the keys pressed alone.
pub(super) type Layout = ();

/// Never told here: what the keys type is learned as they are pressed.
pub(super) fn layout_changed(_layout: &mut Layout) -> bool {
    false
}

/// Never asked here.
pub(super) fn sign_of(_key: KeyCode) -> Option<String> {
    None
}
