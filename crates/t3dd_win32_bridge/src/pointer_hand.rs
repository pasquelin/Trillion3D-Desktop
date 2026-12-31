//! What Windows says of the hand of the person: the time of a double click, and the width of the edges
//! that resize a window. Read, never written.

use raw_window_handle::WindowHandle;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::WindowsAndMessaging::{SM_CXPADDEDBORDER, SM_CXSIZEFRAME};

use crate::box_owner::BoxOwner;

/// The hand of the person, for one window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PointerHand {
    /// The longest time between the two presses of a double click, in milliseconds.
    pub double_click_ms: u32,
    /// How wide the edges that resize the window are, in its pixels.
    pub border_px: u32,
}

/// The hand of the person over `window`, at the scale of its screen; none for a handle of another kind
/// than Win32, a window gone, or an answer that is no width.
pub fn pointer_hand(window: &WindowHandle<'_>) -> Option<PointerHand> {
    let window = BoxOwner::of(window)?.hwnd();
    // SAFETY: the call reads the scale of a window, whose handle the system checks: 0 for one gone.
    let dpi = unsafe { GetDpiForWindow(window) };
    if dpi == 0 {
        return None;
    }
    // SAFETY: the call takes two numbers and gives one.
    let frame = unsafe { GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) };
    // SAFETY: as above.
    let padded = unsafe { GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) };
    // SAFETY: the call takes nothing and gives a number.
    let double_click_ms = unsafe { GetDoubleClickTime() };
    let border_px = u32::try_from(frame.saturating_add(padded)).ok()?;
    (border_px > 0 && double_click_ms > 0).then_some(PointerHand {
        double_click_ms,
        border_px,
    })
}
