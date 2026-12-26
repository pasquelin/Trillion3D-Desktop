//! The menu Windows gives a window (restore, move, close…), with the menus of the application at its top.
//!
//! The menus of the application are made by the caller, with `muda`. They are lent to the menu of the
//! window for the time it is open, then taken out: `muda` keeps them, and the menu Windows opens by
//! itself is never another one.

use muda::{ContextMenu as _, MenuItemKind};
use raw_window_handle::WindowHandle;
use t3dd_math::{PAIR_PARTS, Rect};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::{
    EnableMenuItem, GetSystemMenu, HMENU, InsertMenuW, MF_BYCOMMAND, MF_BYPOSITION, MF_ENABLED,
    MF_GRAYED, MF_POPUP, MF_SEPARATOR, MSG, PM_NOREMOVE, PM_REMOVE, PeekMessageW, PostMessageW,
    RemoveMenu, SC_MAXIMIZE, SC_MOVE, SC_RESTORE, SC_SIZE, SendMessageW, SetForegroundWindow,
    TPM_RETURNCMD, TrackPopupMenu, WM_COMMAND, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_SYSCOMMAND,
};
use windows::core::{HSTRING, PCWSTR};

use crate::box_owner::BoxOwner;
use crate::caption::point_of;

/// Fixed (format): the commands of the system start there; those of `muda` stay below.
const SYSTEM_COMMANDS: usize = 0xF000;

/// What the window lets its menu do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WindowMenuState {
    /// It takes the work area of its screen: it is given back, not moved nor resized.
    pub maximized: bool,
    /// It takes the whole screen: only minimised or closed.
    pub full_screen: bool,
    /// A person may resize it.
    pub resizable: bool,
}

impl WindowMenuState {
    /// The rows of the system that depend on it, and whether each is to choose.
    fn rows(self) -> impl IntoIterator<Item = (u32, bool)> {
        let free = !self.maximized && !self.full_screen;
        [
            (SC_RESTORE, self.maximized && !self.full_screen),
            (SC_MOVE, free),
            (SC_SIZE, free && self.resizable),
            (SC_MAXIMIZE, free && self.resizable),
        ]
    }
}

/// Opens the menu of the window `window`, the menus at the top of `menus` before its own rows, its top
/// left corner at `at_px` (pixels from the top left corner of the content), and returns once it is
/// closed: whether a row of `menus` was chosen, which `muda::MenuEvent` then names. A row of Windows is
/// done by Windows. The system moves the menu to stay on the screen.
///
/// Called on the thread of the window, which it holds until then. A handle of another kind than Win32
/// opens nothing.
pub fn pop_up_window_menu(
    window: &WindowHandle<'_>,
    menus: &muda::Menu,
    at_px: [f64; PAIR_PARTS],
    state: WindowMenuState,
) -> bool {
    let Some(owner) = BoxOwner::of(window) else {
        return false;
    };
    let hwnd = owner.hwnd();
    // SAFETY: `window` borrows a window alive for the whole call; the menu given is the copy of this
    // window, which the system frees with it.
    let menu = unsafe { GetSystemMenu(hwnd, false) };
    if menu.is_invalid() {
        return false;
    }
    for (command, on) in state.rows() {
        let grey = if on { MF_ENABLED } else { MF_GRAYED };
        // SAFETY: `menu` is alive as the window is; a command it has not is refused by the answer.
        let _before = unsafe { EnableMenuItem(menu, command, MF_BYCOMMAND | grey) };
    }
    let lent = lend(menu, menus);
    // SAFETY: the window is alive for the whole call, and `menus`, whose address `muda` keeps, until
    // the call below takes it back.
    unsafe { menus.attach_menu_subclass_for_hwnd(owner.number()) };
    let chosen = track(hwnd, menu, at_px);
    let ours = (1..SYSTEM_COMMANDS).contains(&chosen);
    if ours {
        // SAFETY: the message holds a number, no address; `muda` reads it on this thread, by the
        // procedure added above.
        let _done = unsafe { SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(chosen)), None) };
    } else if chosen != 0 {
        // Posted, as the system posts it: a move and a resize hold the thread in their turn.
        // SAFETY: the message holds a number, no address.
        let _refused =
            unsafe { PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(chosen), LPARAM(0)) };
    }
    // SAFETY: the window is alive for the whole call; the procedure is the one added above.
    unsafe { menus.detach_menu_subclass_from_hwnd(owner.number()) };
    for _ in 0..lent {
        // SAFETY: `menu` is alive as the window is; its first rows are those lent. The menus that hang
        // from them are not freed by this call: they stay those of `muda`.
        let _refused = unsafe { RemoveMenu(menu, 0, MF_BYPOSITION) };
    }
    ours
}

/// Puts the menus at the top of `menus` before the rows of `menu`, a line after them: how many rows it
/// put.
fn lend(menu: HMENU, menus: &muda::Menu) -> u32 {
    let mut put = 0;
    for item in menus.items() {
        let MenuItemKind::Submenu(one) = item else {
            continue;
        };
        let grey = if one.is_enabled() {
            MF_ENABLED
        } else {
            MF_GRAYED
        };
        let words = HSTRING::from(one.text());
        // SAFETY: `menu` is alive as its window is; the menu that hangs from the row is one of `muda`,
        // alive as `menus` is, and is taken out before it goes; `words` lives through the call, which
        // copies it.
        let done = unsafe {
            InsertMenuW(
                menu,
                put,
                MF_BYPOSITION | MF_POPUP | grey,
                one.hpopupmenu().cast_unsigned(),
                PCWSTR(words.as_ptr()),
            )
        };
        put += u32::from(done.is_ok());
    }
    if put > 0 {
        // SAFETY: as above; a line has no words.
        let done =
            unsafe { InsertMenuW(menu, put, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null()) };
        put += u32::from(done.is_ok());
    }
    put
}

/// Shows `menu` over `window` until it closes: the command chosen, 0 without one.
fn track(window: HWND, menu: HMENU, at_px: [f64; PAIR_PARTS]) -> usize {
    // The cast stops at the ends of the numbers of 32 bits.
    let mut at = POINT {
        x: at_px[0].round() as i32,
        y: at_px[1].round() as i32,
    };
    // SAFETY: the window is alive: its caller holds it; `at` lives through the call.
    if !unsafe { ClientToScreen(window, &raw mut at) }.as_bool() {
        return 0;
    }
    // In front, or a click elsewhere would not close the menu; refused, the menu opens all the same.
    // SAFETY: the window is alive, as above.
    let _in_front = unsafe { SetForegroundWindow(window) };
    // SAFETY: the window and its menu are alive, as above; no rectangle is given.
    let chosen = unsafe { TrackPopupMenu(menu, TPM_RETURNCMD, at.x, at.y, None, window, None) };
    usize::try_from(chosen.0).unwrap_or(0)
}

/// Takes out of the queue of `window` the press of the main button that waits there, if it is in
/// `place`, in pixels of the content: the click that closed a menu, over what opened it, which would
/// open it again.
pub fn drop_press_in(window: &WindowHandle<'_>, place: Rect) {
    let Some(owner) = BoxOwner::of(window) else {
        return;
    };
    let mut message = MSG::default();
    for remove in [PM_NOREMOVE, PM_REMOVE] {
        // SAFETY: the window is alive for the whole call, on this thread; `message` lives through it.
        let there = unsafe {
            PeekMessageW(
                &raw mut message,
                Some(owner.hwnd()),
                WM_LBUTTONDOWN,
                WM_LBUTTONDBLCLK,
                remove,
            )
        };
        let at = point_of(message.lParam);
        let pressed = matches!(message.message, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK);
        if !there.as_bool() || !pressed || !place.contains([f64::from(at.x), f64::from(at.y)]) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The commands to choose in `state`.
    fn on(maximized: bool, full_screen: bool, resizable: bool) -> Vec<u32> {
        let state = WindowMenuState {
            maximized,
            full_screen,
            resizable,
        };
        let rows = state.rows().into_iter();
        rows.filter(|(_, on)| *on).map(|(row, _)| row).collect()
    }

    /// Fault posed: the size not looked at, or the full screen: red.
    #[test]
    fn the_rows_of_a_window_are_those_it_can_do() {
        assert_eq!(on(false, false, true), [SC_MOVE, SC_SIZE, SC_MAXIMIZE]);
        assert_eq!(on(false, false, false), [SC_MOVE], "of a fixed size");
        assert_eq!(on(true, false, true), [SC_RESTORE]);
        assert_eq!(on(false, true, true), [0_u32; 0], "in full screen");
    }
}
