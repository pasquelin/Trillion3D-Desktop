//! The window of a surface raised over another: a list, a chooser, a bubble. It changes owner, comes in
//! front of it without the focus, and never takes the focus by a press; and what Windows says of the
//! desktop around it.
//!
//! `winit` makes the window, places it, sizes it, shows it and hides it. It gives a window its owner only
//! as it makes it, and activates a window that is pressed.

use raw_window_handle::WindowHandle;
use t3dd_math::{PAIR_PARTS, Rect};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GW_OWNER, GWL_EXSTYLE, GWLP_HWNDPARENT, GetForegroundWindow, GetWindow, GetWindowLongPtrW,
    GetWindowThreadProcessId, HWND_TOP, LWA_ALPHA, MA_NOACTIVATE, PA_NOACTIVATE, SW_PARENTOPENING,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SetLayeredWindowAttributes,
    SetWindowLongPtrW, SetWindowPos, WM_MOUSEACTIVATE, WM_NCDESTROY, WM_POINTERACTIVATE,
    WM_SHOWWINDOW, WS_EX_LAYERED,
};

use crate::box_owner::BoxOwner;

/// Fixed (format): the number of our procedure among those added to a window.
const PROCEDURE_ID: usize = 0x7433_7264;

/// Fixed (format): a window that is not seen through, as a layered one says it.
const OPAQUE: u8 = u8::MAX;

/// The number of the window that owns `window`; zero for none.
fn owner_of(window: HWND) -> isize {
    // SAFETY: the system checks the number of the window, and answers a number.
    let owner = unsafe { GetWindow(window, GW_OWNER) };
    owner.map_or(0, |owner| owner.0.expose_provenance().cast_signed())
}

/// Puts `window`, hidden or not, over `owner`: the owner alone changes, and no window takes the focus. It
/// goes from now on with `owner`: minimised, destroyed, and always in front of it. Whether Windows did it.
pub fn put_raised_over(window: &WindowHandle<'_>, owner: &WindowHandle<'_>) -> bool {
    let (Some(window), Some(owner)) = (BoxOwner::of(window), BoxOwner::of(owner)) else {
        return false;
    };
    let (window, owner) = (window.hwnd(), owner.number());
    if owner_of(window) != owner {
        // SAFETY: both windows are alive, their handles lent for the whole call. This index of a window
        // that is no child holds the number of its owner, and no address. The number before is of no use.
        let _before = unsafe { SetWindowLongPtrW(window, GWLP_HWNDPARENT, owner) };
        if owner_of(window) != owner {
            return false;
        }
    }
    let kept = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER;
    // SAFETY: the window is alive, as above; the call takes numbers alone.
    let _in_front = unsafe { SetWindowPos(window, Some(HWND_TOP), 0, 0, 0, 0, kept) };
    true
}

/// Makes `window` the window of a surface: a press in it does not activate it, and it is seen whole when
/// the pointer goes through it. Asked again, it changes nothing. Whether Windows did it: not for a window
/// of another thread.
pub fn adopt_raised(window: &WindowHandle<'_>) -> bool {
    let Some(window) = BoxOwner::of(window).map(BoxOwner::hwnd) else {
        return false;
    };
    // SAFETY: the window is alive, its handle lent for the whole call; the procedure is a function of
    // this program, whose data is a number it does not read. The system refuses a window of another
    // thread, and keeps one procedure for one number.
    let added = unsafe { SetWindowSubclass(window, Some(procedure), PROCEDURE_ID, 0) };
    // SAFETY: the window is alive, as above; the call reads a number.
    let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
    if style & WS_EX_LAYERED.0 as isize != 0 {
        // A window that lets the pointer through is a layered one, which Windows does not show before it
        // is told how much it is seen through.
        // SAFETY: the window is alive, as above; the call takes numbers alone.
        let _seen = unsafe { SetLayeredWindowAttributes(window, COLORREF(0), OPAQUE, LWA_ALPHA) };
    }
    added.as_bool()
}

/// The procedure in front of that of `winit`.
extern "system" fn procedure(
    window: HWND,
    message: u32,
    wide: WPARAM,
    long: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match message {
        // The press goes to the window all the same, that of a finger or of a pen too.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_POINTERACTIVATE => return LRESULT(PA_NOACTIVATE as isize),
        // Its owner minimised closed the surface, and Windows hid it first: given back, the owner would
        // bring back a hidden window of the pool, empty, over it.
        WM_SHOWWINDOW if long.0 == SW_PARENTOPENING.0 as isize => return LRESULT(0),
        WM_NCDESTROY => {
            // SAFETY: the window is alive until this message ends; the procedure and its number are
            // those given to it.
            let _removed = unsafe { RemoveWindowSubclass(window, Some(procedure), PROCEDURE_ID) };
        }
        _ => {}
    }
    // SAFETY: under a message the system sends to this window, handed on as it came.
    unsafe { DefSubclassProc(window, message, wide, long) }
}

/// What the bars of Windows leave of the screen at `at_px` of the desktop, in pixels; none when no screen
/// is there.
pub fn work_area(at_px: [f64; PAIR_PARTS]) -> Option<Rect> {
    let [x, y] = at_px.map(|at| at.round() as i32);
    // SAFETY: the call takes a point and a number.
    let screen = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) };
    if screen.is_invalid() {
        return None;
    }
    let mut said = MONITORINFO {
        cbSize: u32::try_from(size_of::<MONITORINFO>()).unwrap_or(0),
        ..MONITORINFO::default()
    };
    // SAFETY: the system checks the number of the screen; `said` says its size and lives through the
    // call.
    if !unsafe { GetMonitorInfoW(screen, &raw mut said) }.as_bool() {
        return None;
    }
    Some(rect_of(said.rcWork))
}

/// The rectangle the system says by its four `sides`.
pub(crate) fn rect_of(sides: RECT) -> Rect {
    Rect {
        left: f64::from(sides.left),
        top: f64::from(sides.top),
        width: f64::from(sides.right - sides.left),
        height: f64::from(sides.bottom - sides.top),
    }
}

/// Whether the person works with a window of this program, a box of the system it opened included.
pub fn program_in_use() -> bool {
    // SAFETY: the call takes nothing.
    let front = unsafe { GetForegroundWindow() };
    let mut process = 0_u32;
    // SAFETY: the system checks the number of the window, none included; `process` lives through the call.
    let _thread = unsafe { GetWindowThreadProcessId(front, Some(&raw mut process)) };
    // SAFETY: the call takes nothing.
    process == unsafe { GetCurrentProcessId() }
}
