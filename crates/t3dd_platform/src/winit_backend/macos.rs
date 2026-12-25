//! What winit gives of macOS alone: the identity of a display, the head of a window, and what keeps
//! a child over its parent.

use t3dd_math::PAIR_PARTS;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopBuilder};
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowAttributes};

use super::no_window_menu;
use crate::backend::WindowError;
use crate::client::ChildRole;

/// Whether this system puts a window without a frame where it is asked, over another window: what a
/// menu or a tooltip needs.
pub(super) const FLOATS_CHILDREN: bool = true;

/// Whether a full screen has a level of its own, which the engine leaves: macOS may
/// put it over everything.
pub(super) const FULL_SCREEN_HAS_ITS_LEVEL: bool = true;

/// Whether a place on the desktop is in points: macOS places its windows in points, one measure for displays of different
/// scales, and winit opens a window there by the corner of its inner area.
pub(super) const DESKTOP_IN_POINTS: bool = true;

/// Whether a new window is sized at the scale of a first display, then put on its own: macOS
/// sizes it at the scale of the main display.
pub(super) const SIZED_BEFORE_PLACED: bool = true;

/// Whether the level of a child keeps it over its parent, written again by the engine as the focus
/// comes and goes: winit ties a child to its parent by an unsafe call alone.
pub(super) const LEVEL_KEEPS_CHILDREN: bool = true;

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

/// Leaves the application the person works in before this one as the loop starts.
pub(super) fn stay_behind(builder: &mut EventLoopBuilder<()>) {
    use winit::platform::macos::EventLoopBuilderExtMacOS as _;
    builder.with_activate_ignoring_other_apps(false);
}

/// The attributes of a child: a menu and a tooltip without the shadow of the system, whose dark edge
/// would double the one the interface draws.
pub(super) fn under_parent(
    attributes: WindowAttributes,
    _parent: Option<&Window>,
    role: ChildRole,
) -> WindowAttributes {
    use winit::platform::macos::WindowAttributesExtMacOS as _;
    attributes.with_has_shadow(!role.floats())
}

/// Whether `window` is maximised. Asked of one the person can maximise alone: for another, winit changes
/// its style to read it, then puts it back, which may size its view again, at each read.
pub(super) fn maximized(window: &Window) -> bool {
    window.is_decorated() && window.is_resizable() && window.is_maximized()
}

/// Puts the mark of a document not saved in the button that closes `window`, or takes it off.
pub(super) fn document_edited(window: &Window, on: bool) {
    use winit::platform::macos::WindowExtMacOS as _;
    window.set_document_edited(on);
}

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

/// Not asked here: AppKit says the place of the pointer with each press.
pub(super) fn pointer_px(_window: &Window) -> Option<[f64; PAIR_PARTS]> {
    None
}
