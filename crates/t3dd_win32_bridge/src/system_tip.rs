//! The bubble of help of Windows over a window: its text, given and taken back; and where the pointer is in
//! that window. Windows draws the bubble, places it under the pointer and shows it after its own delay.

use core::marker::PhantomData;
use core::mem::offset_of;

use raw_window_handle::WindowHandle;
use t3dd_math::PAIR_PARTS;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Controls::{
    ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, TOOLTIPS_CLASSW, TTF_IDISHWND,
    TTF_SUBCLASS, TTF_TRANSPARENT, TTM_ADDTOOLW, TTM_RELAYEVENT, TTM_SETMAXTIPWIDTH,
    TTM_UPDATETIPTEXTW, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DestroyWindow, GetCursorPos, MSG, SendMessageW, WINDOW_STYLE,
    WM_MOUSEMOVE, WS_EX_TOPMOST, WS_POPUP, WindowFromPoint,
};
use windows::core::PWSTR;

use crate::box_owner::BoxOwner;
use crate::caption::{in_content, size_of_u32, word_of};
use crate::raised_window::work_area;

/// Fixed (structure): the part of the screen a bubble is at most wide of; its text then goes on under.
/// Without a width, Windows writes every text on one line, a line cut in it comprised.
const WIDTH_PART: f64 = 0.25;

/// The bubble of help of one window, shown by Windows as the pointer rests in it, until this drops.
#[derive(Debug)]
pub struct SystemTip {
    owner: HWND,
    bubble: HWND,
    /// The thread of the window alone: Windows reads its messages there.
    _on_its_thread: PhantomData<*const ()>,
}

/// `text` as Windows reads it: ended by a zero, none before.
fn wide(text: &str) -> Vec<u16> {
    let words = text.encode_utf16().filter(|word| *word != 0);
    words.chain([0]).collect()
}

/// The whole of `owner` as the part of a window the bubble belongs to, with the words `text`, which it
/// points to.
fn part_of(owner: HWND, text: &mut [u16]) -> TTTOOLINFOW {
    TTTOOLINFOW {
        // The size before the last field, which a program without a manifest for the newer controls is
        // refused with.
        cbSize: u32::try_from(offset_of!(TTTOOLINFOW, lpReserved)).unwrap_or(0),
        // Transparent: the pointer over the bubble stays in the window.
        uFlags: TTF_IDISHWND | TTF_SUBCLASS | TTF_TRANSPARENT,
        hwnd: owner,
        uId: owner.0.expose_provenance(),
        lpszText: PWSTR(text.as_mut_ptr()),
        ..TTTOOLINFOW::default()
    }
}

/// Sends `message` with the part `part` to the bubble `bubble`.
fn sends(bubble: HWND, message: u32, part: &TTTOOLINFOW) -> LRESULT {
    let part = LPARAM((&raw const *part).expose_provenance().cast_signed());
    // SAFETY: `bubble` is a bubble this thread made and did not destroy; the message reads the part, and the
    // text it points to, during the call alone, and copies both.
    unsafe { SendMessageW(bubble, message, Some(WPARAM(0)), Some(part)) }
}

impl SystemTip {
    /// The bubble of `window`, with the words `text`: shown once the pointer rests, one that rests already
    /// comprised. None when the system refuses, for a handle of another kind than Win32 too.
    pub fn over(window: &WindowHandle<'_>, text: &str) -> Option<Self> {
        let owner = BoxOwner::of(window)?.hwnd();
        let asked = INITCOMMONCONTROLSEX {
            dwSize: size_of_u32::<INITCOMMONCONTROLSEX>(),
            dwICC: ICC_BAR_CLASSES,
        };
        // SAFETY: `asked` says its size and lives through the call.
        let _there_already = unsafe { InitCommonControlsEx(&raw const asked) };
        // SAFETY: the class is a name of the system; the owner is a window alive of this thread, its handle
        // lent for the whole call. No address is given.
        let bubble = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST,
                TOOLTIPS_CLASSW,
                None,
                WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX),
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                Some(owner),
                None,
                None,
                None,
            )
        }
        .ok()?;
        // Dropped from here on, it destroys the bubble.
        let tip = Self {
            owner,
            bubble,
            _on_its_thread: PhantomData,
        };
        let mut words = wide(text);
        if sends(bubble, TTM_ADDTOOLW, &part_of(owner, &mut words)).0 == 0 {
            return None;
        }
        tip.starts();
        Some(tip)
    }

    /// Changes the words of the bubble for `text`, where it shows and before.
    pub fn says(&self, text: &str) {
        let mut words = wide(text);
        sends(
            self.bubble,
            TTM_UPDATETIPTEXTW,
            &part_of(self.owner, &mut words),
        );
    }

    /// Bounds the width of the bubble to the screen under the pointer, then tells it where the pointer is:
    /// one that rests moves no more, and Windows would wait for a move.
    fn starts(&self) {
        let Some(screen) = cursor() else {
            return;
        };
        let at = [f64::from(screen.x), f64::from(screen.y)];
        if let Some(area) = work_area(at) {
            // The cast takes a width of a screen to its whole pixel.
            let width = (area.width * WIDTH_PART) as isize;
            // SAFETY: the bubble is alive until this drops; the message holds a number.
            unsafe {
                SendMessageW(
                    self.bubble,
                    TTM_SETMAXTIPWIDTH,
                    Some(WPARAM(0)),
                    Some(LPARAM(width)),
                )
            };
        }
        let moved = MSG {
            hwnd: self.owner,
            message: WM_MOUSEMOVE,
            lParam: word_of(in_content(self.owner, screen)),
            pt: screen,
            ..MSG::default()
        };
        let moved = LPARAM((&raw const moved).expose_provenance().cast_signed());
        // SAFETY: the bubble is alive until this drops; the message reads `moved` during the call alone.
        unsafe { SendMessageW(self.bubble, TTM_RELAYEVENT, Some(WPARAM(0)), Some(moved)) };
    }
}

impl Drop for SystemTip {
    fn drop(&mut self) {
        // Gone already with its owner, it is refused: nothing is left to destroy.
        // SAFETY: the bubble was made by this thread, which alone destroys it; the system checks its number.
        let _gone = unsafe { DestroyWindow(self.bubble) };
    }
}

/// Where the pointer is on the desktop, in pixels.
fn cursor() -> Option<POINT> {
    let mut at = POINT::default();
    // SAFETY: `at` lives through the call.
    unsafe { GetCursorPos(&raw mut at) }.ok()?;
    Some(at)
}

/// Where the pointer is in `window`, in pixels of its content; none when it is out of it, or when another
/// window is between the two.
pub fn pointer_in_window(window: &WindowHandle<'_>) -> Option<[f64; PAIR_PARTS]> {
    let window = BoxOwner::of(window)?.hwnd();
    let at = cursor()?;
    // SAFETY: the call takes a point and gives a number.
    if unsafe { WindowFromPoint(at) } != window {
        return None;
    }
    let inside = in_content(window, at);
    Some([f64::from(inside.x), f64::from(inside.y)])
}
