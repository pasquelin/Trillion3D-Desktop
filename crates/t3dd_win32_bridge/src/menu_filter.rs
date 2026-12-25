//! The messages kept from the windows while a menu of the system holds their thread.
//!
//! The loop of the menu hands them to `winit`, which cannot serve them before the menu closes:
//! - a paint it cannot hand over yet, it asks for again at once: the loop never rests, and takes a whole
//!   core. A paint asked while nothing is to be painted waits here for the end of the menu;
//! - a raw motion of the mouse, it keeps, without a bound, and hands all of them over at the end: the
//!   view of a game would jump. The motions made in a menu are the menu's, and go no further.

use core::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetUpdateRect, RDW_INTERNALPAINT, RedrawWindow};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DefWindowProcW, HHOOK, MSG, MSGF_MENU, SetWindowsHookExW, UnhookWindowsHookEx,
    WH_MSGFILTER, WM_INPUT, WM_PAINT,
};

/// Fixed (format of Windows): the answer that keeps a message from its window.
const KEPT: LRESULT = LRESULT(1);

thread_local! {
    /// The windows whose paint waits.
    static PAINTS: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
}

/// Filters, on this thread, the messages of the loop of a menu; asks the paints that waited again,
/// once a window, as it drops.
pub(crate) struct MenuFilter(Option<HHOOK>);

impl MenuFilter {
    /// Filters them from now on. A hook the system refuses filters nothing: the menu opens all the same.
    pub(crate) fn new() -> Self {
        // SAFETY: the call takes nothing and only reads the number of this thread.
        let thread = unsafe { GetCurrentThreadId() };
        // SAFETY: `filter` has the signature of a hook of this kind and lives as long as the program. A
        // hook on one thread of the program takes no module.
        let hook = unsafe { SetWindowsHookExW(WH_MSGFILTER, Some(filter), None, thread) };
        Self(hook.ok())
    }
}

impl Drop for MenuFilter {
    fn drop(&mut self) {
        if let Some(hook) = self.0.take() {
            // SAFETY: the hook is the one `new` placed, taken away once.
            let _gone = unsafe { UnhookWindowsHookEx(hook) };
        }
        for window in PAINTS.take() {
            // SAFETY: no rectangle and no region is given. The system checks the number of the window:
            // one gone is refused.
            let _asked = unsafe { RedrawWindow(Some(window), None, None, RDW_INTERNALPAINT) };
        }
    }
}

/// What the system asks before it hands a message of the loop of a menu to its window.
unsafe extern "system" fn filter(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if u32::try_from(code) == Ok(MSGF_MENU) {
        let message = core::ptr::with_exposed_provenance::<MSG>(lparam.0.cast_unsigned());
        // SAFETY: with this code, the system gives the address of the message, alive for the call.
        let message = unsafe { *message };
        if keeps(&message) {
            return KEPT;
        }
    }
    // SAFETY: the arguments are those the system gave to this hook, passed on as they came.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Whether `message` is kept from its window.
fn keeps(message: &MSG) -> bool {
    let window = message.hwnd;
    match message.message {
        WM_PAINT if !has_to_paint(window) => {
            PAINTS.with_borrow_mut(|paints| {
                if !paints.contains(&window) {
                    paints.push(window);
                }
            });
            true
        }
        WM_INPUT => {
            // SAFETY: the message goes, as it came, to the default answer of the system, which frees
            // what the message holds: Windows asks it of whoever takes such a message.
            let _freed =
                unsafe { DefWindowProcW(window, WM_INPUT, message.wParam, message.lParam) };
            true
        }
        _ => false,
    }
}

/// Whether a part of `window` is to be painted; the menu itself has one when the system paints it.
fn has_to_paint(window: HWND) -> bool {
    // SAFETY: no rectangle is written: none is given. The system checks the number of the window.
    unsafe { GetUpdateRect(window, None, false) }.as_bool()
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::WM_MOUSEMOVE;

    use super::*;

    fn kept(message: u32) -> bool {
        keeps(&MSG {
            message,
            ..MSG::default()
        })
    }

    #[test]
    fn a_raw_motion_and_an_empty_paint_are_kept_and_the_menu_has_the_others() {
        assert!(kept(WM_INPUT));
        assert!(!kept(WM_MOUSEMOVE), "the pointer moves in the menu");
        assert!(kept(WM_PAINT));
        assert!(kept(WM_PAINT));
        assert_eq!(PAINTS.take().len(), 1, "asked again once");
    }
}
