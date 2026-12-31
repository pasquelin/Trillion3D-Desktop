//! A window of Windows, named by its number: the one a menu or a box of the system is opened over, or
//! whose buttons are the system's.

use core::num::NonZeroIsize;

use raw_window_handle::{RawWindowHandle, WindowHandle};
use windows::Win32::Foundation::HWND;

/// The window a menu, an alert or a box of files is opened over, named from any thread; it does not keep
/// the window alive.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BoxOwner(NonZeroIsize);

impl BoxOwner {
    /// The one of `window`; none for a handle of another kind than Win32.
    pub fn of(window: &WindowHandle<'_>) -> Option<Self> {
        match window.as_raw() {
            RawWindowHandle::Win32(handle) => Some(Self(handle.hwnd)),
            _ => None,
        }
    }

    /// Its number.
    pub(crate) fn number(self) -> isize {
        self.0.get()
    }

    /// Its number, as the calls of the system take it.
    pub(crate) fn hwnd(self) -> HWND {
        HWND(core::ptr::with_exposed_provenance_mut(
            self.0.get().cast_unsigned(),
        ))
    }
}
