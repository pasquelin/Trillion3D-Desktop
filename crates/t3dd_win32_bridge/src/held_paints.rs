//! The paints asked again and again while a menu of the system holds the thread of the windows.
//!
//! `winit` answers a paint it cannot hand over yet by asking for it again at once. The loop of the menu
//! then never rests: it takes a whole core. A paint asked while nothing is to be painted waits here for
//! the end of the menu.

use core::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetUpdateRect, RDW_INTERNALPAINT, RedrawWindow};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HHOOK, MSG, MSGF_MENU, SetWindowsHookExW, UnhookWindowsHookEx, WH_MSGFILTER,
    WM_PAINT,
};

thread_local! {
    /// The windows whose paint waits.
    static HELD: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
}

/// Holds, on this thread, the paints asked of its windows while a menu is open; asks for them again,
/// once a window, as it drops.
pub(crate) struct HeldPaints(Option<HHOOK>);

impl HeldPaints {
    /// Holds them from now on. A hook the system refuses holds nothing: the menu opens all the same.
    pub(crate) fn new() -> Self {
        // SAFETY: the call takes nothing and only reads the number of this thread.
        let thread = unsafe { GetCurrentThreadId() };
        // SAFETY: `hold` has the signature of a hook of this kind and lives as long as the program. A
        // hook on one thread of the program takes no module.
        let hook = unsafe { SetWindowsHookExW(WH_MSGFILTER, Some(hold), None, thread) };
        Self(hook.ok())
    }
}

impl Drop for HeldPaints {
    fn drop(&mut self) {
        if let Some(hook) = self.0.take() {
            // SAFETY: the hook is the one `new` placed, taken away once.
            let _gone = unsafe { UnhookWindowsHookEx(hook) };
        }
        for window in HELD.take() {
            // SAFETY: no rectangle and no region is given. The system checks the number of the window:
            // one gone is refused.
            let _asked = unsafe { RedrawWindow(Some(window), None, None, RDW_INTERNALPAINT) };
        }
    }
}

/// What the system asks before it hands a message of the loop of a menu to its window: one is kept from
/// it by an answer other than zero.
unsafe extern "system" fn hold(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if u32::try_from(code) == Ok(MSGF_MENU) {
        let message = core::ptr::with_exposed_provenance::<MSG>(lparam.0.cast_unsigned());
        // SAFETY: with this code, the system gives the address of the message, alive for the call.
        let MSG { hwnd, message, .. } = unsafe { *message };
        if message == WM_PAINT && !has_to_paint(hwnd) {
            HELD.with_borrow_mut(|held| {
                if !held.contains(&hwnd) {
                    held.push(hwnd);
                }
            });
            return LRESULT(1);
        }
    }
    // SAFETY: the arguments are those the system gave to this hook, passed on as they came.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Whether a part of `window` is to be painted; the menu itself has one when the system paints it.
fn has_to_paint(window: HWND) -> bool {
    // SAFETY: no rectangle is written: none is given. The system checks the number of the window.
    unsafe { GetUpdateRect(window, None, false) }.as_bool()
}
