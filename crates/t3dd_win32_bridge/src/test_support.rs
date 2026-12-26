//! The hand of a person over a real window, and what Windows answers of it: for the tests of the
//! header and of the surfaces (`t3dd_system_ui`, `caption_buttons` and `window_popup`), which hold no
//! `unsafe`.

use raw_window_handle::WindowHandle;
use t3dd_math::{PAIR_PARTS, Rect};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{CLR_INVALID, ClientToScreen, GetDC, GetPixel, ReleaseDC};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GW_HWNDPREV, GW_OWNER, GetLayeredWindowAttributes, GetWindow, GetWindowRect,
    HWND_NOTOPMOST, HWND_TOPMOST, IsWindowVisible, SMTO_ABORTIFHUNG, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SendMessageTimeoutW, SetCursorPos, SetForegroundWindow, SetWindowPos, WHEEL_DELTA,
    WM_NCHITTEST,
};
use windows::core::{PCWSTR, w};

use crate::box_owner::BoxOwner;

/// Fixed (test): how long a window may take to answer a message.
const ANSWER_MS: u32 = 5_000;

/// A button of the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    /// The main one.
    Main,
    /// The second one.
    Second,
}

/// The hand over one window, from any thread.
#[derive(Clone, Copy, Debug)]
pub struct Hand(isize);

impl Hand {
    /// Over `window`; none for a handle of another kind than Win32.
    pub fn over(window: &WindowHandle<'_>) -> Option<Self> {
        BoxOwner::of(window).map(|window| Self(window.number()))
    }

    /// Over the window whose title is `title`; none when no window has it.
    pub fn over_title(title: &str) -> Option<Self> {
        let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
        // SAFETY: `title` ends with a zero and lives through the call.
        let found = unsafe { FindWindowW(None, PCWSTR(title.as_ptr())) }.ok()?;
        Some(Self(found.0.expose_provenance().cast_signed()))
    }

    fn window(self) -> HWND {
        HWND(core::ptr::with_exposed_provenance_mut(
            self.0.cast_unsigned(),
        ))
    }

    /// Puts the window before the others.
    pub fn brings_forward(self) {
        // SAFETY: the system checks the number of the window.
        let _in_front = unsafe { SetForegroundWindow(self.window()) };
    }

    /// Uncovers the window, which stays without the keyboard: unlike [`Self::brings_forward`], Windows
    /// never refuses it to a program that is not in use.
    pub fn uncovers(self) {
        let kept = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // Above every window, then the first of the ordinary ones.
        for place in [HWND_TOPMOST, HWND_NOTOPMOST] {
            // SAFETY: the system checks the number of the window; the call takes no address.
            let _uncovered = unsafe { SetWindowPos(self.window(), Some(place), 0, 0, 0, 0, kept) };
        }
    }

    /// The point `at_px` of the content, on the screen.
    fn on_screen(self, at_px: [f64; PAIR_PARTS]) -> Option<POINT> {
        let mut point = POINT {
            x: at_px[0].round() as i32,
            y: at_px[1].round() as i32,
        };
        // SAFETY: the system checks the number of the window; `point` lives through the call.
        unsafe { ClientToScreen(self.window(), &raw mut point) }
            .as_bool()
            .then_some(point)
    }

    /// Moves the pointer to `at_px`, in pixels of the content: whether the system did.
    pub fn moves(self, at_px: [f64; PAIR_PARTS]) -> bool {
        self.on_screen(at_px)
            .is_some_and(|at| points_at([f64::from(at.x), f64::from(at.y)]))
    }

    /// Presses `button` where the pointer is, or lets it go: whether the system took it.
    pub fn button(self, button: MouseButton, down: bool) -> bool {
        let flags: MOUSE_EVENT_FLAGS = match (button, down) {
            (MouseButton::Main, true) => MOUSEEVENTF_LEFTDOWN,
            (MouseButton::Main, false) => MOUSEEVENTF_LEFTUP,
            (MouseButton::Second, true) => MOUSEEVENTF_RIGHTDOWN,
            (MouseButton::Second, false) => MOUSEEVENTF_RIGHTUP,
        };
        sends(MOUSEINPUT {
            dwFlags: flags,
            ..MOUSEINPUT::default()
        })
    }

    /// What the window answers Windows of the point `at_px` of its content: the code of a part of a
    /// window (`HTMAXBUTTON` is 9). None when it does not answer.
    pub fn part_said(self, at_px: [f64; PAIR_PARTS]) -> Option<usize> {
        let at = self.on_screen(at_px)?;
        let word = (at.x & 0xFFFF) | ((at.y & 0xFFFF) << 16);
        let mut answer = 0_usize;
        // SAFETY: the message holds a point, no address; `answer` lives through the call.
        let sent = unsafe {
            SendMessageTimeoutW(
                self.window(),
                WM_NCHITTEST,
                WPARAM(0),
                LPARAM(word as isize),
                SMTO_ABORTIFHUNG,
                ANSWER_MS,
                Some(&raw mut answer),
            )
        };
        (sent.0 != 0).then_some(answer)
    }

    /// The nearest window shown in front of this one that it owns: the surface raised over it.
    pub fn surface(self) -> Option<Self> {
        let mut at = self.window();
        loop {
            // SAFETY: the system checks the number of the window, and answers a number.
            at = unsafe { GetWindow(at, GW_HWNDPREV) }.ok()?;
            // SAFETY: as above.
            let owner = unsafe { GetWindow(at, GW_OWNER) };
            // SAFETY: as above.
            let shown = unsafe { IsWindowVisible(at) }.as_bool();
            if shown && owner.is_ok_and(|owner| owner == self.window()) {
                return Some(Self(at.0.expose_provenance().cast_signed()));
            }
        }
    }

    /// How much a window that lets the pointer through is seen, up to 255; none for another window, and
    /// before it is told, when Windows does not show it.
    pub fn opacity(self) -> Option<u8> {
        let mut opacity = 0_u8;
        // SAFETY: the system checks the number of the window; `opacity` lives through the call.
        unsafe { GetLayeredWindowAttributes(self.window(), None, Some(&raw mut opacity), None) }
            .ok()?;
        Some(opacity)
    }

    /// The rectangle of the window on the screen, in pixels.
    pub fn frame(self) -> Option<Rect> {
        let mut frame = RECT::default();
        // SAFETY: the system checks the number of the window; `frame` lives through the call.
        unsafe { GetWindowRect(self.window(), &raw mut frame) }.ok()?;
        Some(Rect {
            left: f64::from(frame.left),
            top: f64::from(frame.top),
            width: f64::from(frame.right - frame.left),
            height: f64::from(frame.bottom - frame.top),
        })
    }

    /// The colours the screen shows in `place` of the content, one in `step` pixels both ways.
    pub fn colours(self, place: Rect, step: u32) -> Vec<u32> {
        let mut seen = Vec::new();
        let step = f64::from(step.max(1));
        // SAFETY: no window asks for the whole screen; the context goes back below.
        let screen = unsafe { GetDC(None) };
        let mut y = place.top;
        while y < place.top + place.height {
            let mut x = place.left;
            while x < place.right() {
                if let Some(at) = self.on_screen([x, y]) {
                    // SAFETY: the context is held; a point out of it answers `CLR_INVALID`.
                    let colour = unsafe { GetPixel(screen, at.x, at.y) };
                    if colour.0 != CLR_INVALID {
                        seen.push(colour.0);
                    }
                }
                x += step;
            }
            y += step;
        }
        // SAFETY: the context came from `GetDC` with no window.
        let _given_back = unsafe { ReleaseDC(None, screen) };
        seen
    }
}

/// Sends what the mouse did: whether the system took it.
fn sends(mouse: MOUSEINPUT) -> bool {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: mouse },
    };
    let size = i32::try_from(size_of::<INPUT>()).unwrap_or(0);
    // SAFETY: the one input is filled, of the kind it says, and its size is the one given.
    unsafe { SendInput(&[input], size) == 1 }
}

/// Moves the pointer to `at_px` of the desktop: whether the system did.
pub fn points_at(at_px: [f64; PAIR_PARTS]) -> bool {
    let [x, y] = at_px.map(|at| at.round() as i32);
    // SAFETY: the call takes two numbers.
    unsafe { SetCursorPos(x, y) }.is_ok()
}

/// Turns the wheel one notch, where the pointer is: whether the system took it.
pub fn turns_wheel() -> bool {
    sends(MOUSEINPUT {
        dwFlags: MOUSEEVENTF_WHEEL,
        mouseData: WHEEL_DELTA,
        ..MOUSEINPUT::default()
    })
}

/// Whether a menu of the system is open.
pub fn menu_open() -> bool {
    // SAFETY: the name of the class of the menus is a constant that ends with a zero.
    unsafe { FindWindowW(w!("#32768"), PCWSTR::null()) }.is_ok()
}
