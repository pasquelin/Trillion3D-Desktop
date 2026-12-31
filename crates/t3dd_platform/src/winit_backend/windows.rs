//! What winit gives of Windows alone: the owner of a window, which the system keeps under it.

use t3dd_math::PAIR_PARTS;
use winit::event::KeyEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopBuilder};
use winit::keyboard::{Key, KeyCode};
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowAttributes, WindowButtons, WindowLevel};

use crate::backend::WindowError;
use crate::client::ChildRole;

/// Whether this system puts a window without a frame where it is asked, over another window: what a
/// menu or a tooltip needs.
pub(super) const FLOATS_CHILDREN: bool = true;

/// Whether a full screen has a level of its own, which the engine leaves: none is written
/// here.
pub(super) const FULL_SCREEN_HAS_ITS_LEVEL: bool = false;

/// Whether winit takes the button that closes away from a window.
pub(super) const TAKES_CLOSE_AWAY: bool = true;

/// Whether a place on the desktop is in points: Windows places them in pixels, the same for every display.
pub(super) const DESKTOP_IN_POINTS: bool = false;

/// Whether a new window is sized at the scale of a first display, then put on its own: Windows
/// scales it again as it is put on its own.
pub(super) const SIZED_BEFORE_PLACED: bool = true;

/// Whether the level of a child keeps it over its parent, written by the engine: no here, for the
/// system keeps an owned window over its owner, hides it with it, and lets every other window cover
/// both.
pub(super) const LEVEL_KEEPS_CHILDREN: bool = false;

/// Whether winit loses the key pressed after a text chosen by the mouse in the list of the method of
/// input: under macOS alone.
pub(super) const CHOICE_LOSES_A_KEY: bool = false;

/// Whether a window already out of sight is minimised, or given back, without a word of the system:
/// the engine then reads it at each turn of the loop. Windows says it with the size.
pub(super) const MINIMIZES_UNTOLD: bool = false;

/// Whether the engine alone ties the menus and the tooltips to their parent, stacks them and says where
/// they went: Windows itself ties the two.
pub(super) const FLOATING_UNMANAGED: bool = false;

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
/// would cut it at the edges of the parent. A menu or a bubble has no button in the taskbar, which `winit`
/// asks for every window otherwise, an owned one too.
pub(super) fn under_parent(
    attributes: WindowAttributes,
    parent: Option<&Window>,
    role: ChildRole,
) -> WindowAttributes {
    use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
    use winit::platform::windows::WindowAttributesExtWindows as _;
    let attributes = attributes.with_skip_taskbar(role.floats());
    let handle = parent.and_then(|parent| parent.window_handle().ok());
    match handle.map(|handle| handle.as_raw()) {
        Some(RawWindowHandle::Win32(owner)) => attributes.with_owner_window(owner.hwnd.get()),
        _ => attributes,
    }
}

/// Whether `window` is maximised.
pub(super) fn maximized(window: &Window) -> Option<bool> {
    Some(window.is_maximized())
}

/// No mark of a document not saved on a window of this system: its title says it.
pub(super) fn document_edited(_window: &Window, _on: bool) {}

/// The menu of a window opens as the button goes down.
pub(super) fn menu_on_release(_event_loop: &ActiveEventLoop) -> bool {
    false
}

/// Opens the menu of the system for `window`, at `at_px` of it.
///
/// # Errors
///
/// None here.
pub(super) fn window_menu(window: &Window, at_px: [f64; PAIR_PARTS]) -> Result<(), WindowError> {
    window.show_window_menu(winit::dpi::PhysicalPosition::new(at_px[0], at_px[1]));
    Ok(())
}

/// Every window has one.
pub(super) fn has_window_menu(_window: &Window) -> Option<bool> {
    Some(true)
}

/// Puts `window` under every other window.
///
/// # Errors
///
/// None here.
pub(super) fn lower(window: &Window) -> Result<(), WindowError> {
    // The level under all is asked, then the ordinary one, which moves no window that is not over all. One
    // maximised stays there too: `caption_buttons` tries it.
    window.set_window_level(WindowLevel::AlwaysOnBottom);
    window.set_window_level(WindowLevel::Normal);
    Ok(())
}

/// The attributes of a window whose header is the interface's: no title bar of the system, and the round
/// corners of its other windows, which Windows 11 leaves square without a frame. One of a fixed size is
/// not maximised by the button of Windows either, which `winit` leaves alive.
pub(super) fn under_own_header(mut attributes: WindowAttributes) -> WindowAttributes {
    use winit::platform::windows::{CornerPreference, WindowAttributesExtWindows as _};
    if !attributes.resizable {
        attributes.enabled_buttons.remove(WindowButtons::MAXIMIZE);
    }
    attributes
        .with_decorations(false)
        .with_corner_preference(CornerPreference::Round)
}

/// Not asked here: the system says the pointer again once a window moved under it.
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

/// What the key of `event` types with no key held.
pub(super) fn typed_alone(event: &KeyEvent) -> Option<Key> {
    use winit::platform::modifier_supplement::KeyEventExtModifierSupplement as _;
    Some(event.key_without_modifiers())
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Fault posed: the size not looked at → the window of a fixed size is red.
    #[test]
    fn a_window_of_a_fixed_size_has_no_button_that_maximises() {
        for resizable in [true, false] {
            let asked = WindowAttributes::default().with_resizable(resizable);
            let buttons = under_own_header(asked).enabled_buttons;
            assert_eq!(buttons.contains(WindowButtons::MAXIMIZE), resizable);
            assert!(buttons.contains(WindowButtons::CLOSE | WindowButtons::MINIMIZE));
        }
    }
}
