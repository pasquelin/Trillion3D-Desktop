//! A menu of the system opened at a point of a window, and closed from another thread.
//!
//! The menu is made by the caller, with `muda`; this module lets the system show it.

use core::num::NonZeroIsize;

use muda::ContextMenu as _;
use muda::dpi::PhysicalPosition;
use raw_window_handle::{RawWindowHandle, WindowHandle};
use t3dd_math::PAIR_PARTS;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CANCELMODE};

use crate::menu_filter::MenuFilter;

/// The window a menu is opened over, named from any thread; it does not keep the window alive.
#[derive(Clone, Copy, Debug)]
pub struct MenuOwner(NonZeroIsize);

impl MenuOwner {
    /// The one of `window`; none for a handle of another kind than Win32.
    pub fn of(window: &WindowHandle<'_>) -> Option<Self> {
        match window.as_raw() {
            RawWindowHandle::Win32(handle) => Some(Self(handle.hwnd)),
            _ => None,
        }
    }

    /// Asks the menu open over the window to close, without a choice, and returns at once: whether
    /// the system took the message. It waits in the queue of the window for a menu about to open;
    /// a window without a menu takes no notice of it but to let go of the mouse.
    pub fn close_menu(self) -> bool {
        let window = HWND(core::ptr::with_exposed_provenance_mut(
            self.0.get().cast_unsigned(),
        ));
        // SAFETY: the message holds no pointer. The system checks the number of the window, from any
        // thread: one of a window gone is refused by an error, no memory is read through it.
        unsafe { PostMessageW(Some(window), WM_CANCELMODE, WPARAM(0), LPARAM(0)) }.is_ok()
    }
}

/// Opens `menu` over `window`, its top left corner at `at_px` (pixels from the top left corner of the
/// content), and returns once it is closed: whether a row was chosen, which `muda::MenuEvent` then
/// names. The system moves it to stay on the screen.
///
/// Called on the thread of the window, which it holds until then; a paint asked of a window of this
/// thread meanwhile comes after it, a raw motion of the mouse never. A handle of another kind than Win32 opens nothing.
pub fn pop_up_menu(window: &WindowHandle<'_>, menu: &muda::Menu, at_px: [f64; PAIR_PARTS]) -> bool {
    let Some(MenuOwner(owner)) = MenuOwner::of(window) else {
        return false;
    };
    let [x, y] = at_px;
    let at = PhysicalPosition::new(x, y).into();
    let _filter = MenuFilter::new();
    // SAFETY: `owner` is the handle of a window alive: `window` borrows it for the whole call.
    unsafe { menu.show_context_menu_for_hwnd(owner.get(), Some(at)) }
}
