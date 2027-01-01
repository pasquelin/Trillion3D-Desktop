//! What winit gives of macOS alone: the identity of a display, the head of a window, and what keeps
//! a child over its parent.

use t3dd_math::PAIR_PARTS;
use winit::event::KeyEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopBuilder};
use winit::keyboard::{Key, KeyCode};
use winit::monitor::MonitorHandle;
use winit::raw_window_handle::HasWindowHandle as _;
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

/// Whether winit takes the button that closes away from a window.
pub(super) const TAKES_CLOSE_AWAY: bool = true;

/// Whether a place on the desktop is in points: macOS places its windows in points, one measure for displays of different
/// scales, and winit opens a window there by the corner of its inner area.
pub(super) const DESKTOP_IN_POINTS: bool = true;

/// Whether a new window is sized at the scale of a first display, then put on its own: macOS
/// sizes it at the scale of the main display.
pub(super) const SIZED_BEFORE_PLACED: bool = true;

/// Whether the level of a child keeps it over its parent, written again by the engine as the focus
/// comes and goes: winit ties a child to its parent by an unsafe call alone.
pub(super) const LEVEL_KEEPS_CHILDREN: bool = true;

/// Whether winit loses the key pressed after a text chosen by the mouse in the list of the method of
/// input: its view under macOS alone.
pub(super) const CHOICE_LOSES_A_KEY: bool = true;

/// Whether a window already out of sight may be minimised, or given back, without a word of the system:
/// the engine then reads it at each turn of the loop, and the read is free. macOS tells a change of the
/// sight alone: it may say nothing. Often the animation of the window brings it in sight an instant, and
/// macOS says it.
pub(super) const MINIMIZES_UNTOLD: bool = true;

/// Whether the engine alone ties the menus and the tooltips to their parent, stacks them and says where
/// they went: AppKit serves every window.
pub(super) const FLOATING_UNMANAGED: bool = false;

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

/// Whether `window` is maximised; `None` for one that fills the screen, which keeps the state it had.
/// Asked of one the person can maximise alone: for another, winit changes its style to read it, then
/// puts it back, which may size its view again, at each read.
pub(super) fn maximized(window: &Window) -> Option<bool> {
    let asked = window.is_decorated() && window.is_resizable() && window.fullscreen().is_none();
    asked.then(|| window.is_maximized())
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

/// Not asked here: AppKit says the place of the pointer with each press.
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

/// The loop is about to end: winit closes every window of the application then, those it did not make
/// comprised, and none of those closes frees a window its owner still holds (the glass of a menu that
/// fades out, held by AppKit). Asked for every program, whatever modules it has, and again at each turn
/// that ends the loop.
pub(super) fn closes_free_no_window() {
    // Off the main thread there is no loop to end.
    if let Ok(main) = t3dd_metal_bridge::main_thread() {
        t3dd_metal_bridge::closes_release_no_window(main);
    }
}

/// Whether `window` is out of sight now, which winit says as it changes alone.
pub(super) fn occluded(window: &Window) -> Option<bool> {
    let main = t3dd_metal_bridge::main_thread().ok()?;
    let handle = window.window_handle().ok()?;
    let in_sight = t3dd_metal_bridge::window_in_sight(&handle, main).ok()??;
    Some(!in_sight)
}

/// Never asked here: the system says what every key types ([`sign_of`]).
pub(super) fn typed_alone(_event: &KeyEvent) -> Option<Key> {
    None
}

/// The layout of the keyboard last seen.
pub(super) type Layout = t3dd_metal_bridge::KeyLayout;

/// Whether what the keys type is to be read: at first, then as the person chooses another layout.
pub(super) fn layout_changed(layout: &mut Layout) -> bool {
    t3dd_metal_bridge::main_thread().is_ok_and(|main| layout.changed(main))
}

/// What the key `key` types alone under the layout of now.
pub(super) fn sign_of(key: KeyCode) -> Option<String> {
    use winit::platform::scancode::PhysicalKeyExtScancode as _;
    let main = t3dd_metal_bridge::main_thread().ok()?;
    let code = u16::try_from(key.to_scancode()?).ok()?;
    t3dd_metal_bridge::sign_of_key(code, main)
}
