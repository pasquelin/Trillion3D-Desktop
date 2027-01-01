//! The hand of a person over a real window, and what Windows answers of it: for the tests of the
//! header and of the surfaces (`t3dd_system_ui`, `caption_buttons` and `window_popup`), which hold no
//! `unsafe`.

use core::time::Duration;

use raw_window_handle::WindowHandle;
use t3dd_math::{PAIR_PARTS, Rect};
use windows::Win32::Foundation::{FILETIME, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CLR_INVALID, ClientToScreen, GetDC, GetPixel, InvalidateRect, ReleaseDC,
};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::Controls::TOOLTIPS_CLASSW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GW_HWNDNEXT, GW_HWNDPREV, GW_OWNER, GetLayeredWindowAttributes,
    GetMenuItemCount, GetMenuState, GetMenuStringW, GetWindow, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, HMENU, HWND_NOTOPMOST, HWND_TOPMOST, IsWindowVisible, MF_BYPOSITION,
    MF_GRAYED, MN_GETHMENU, PostMessageW, SMTO_ABORTIFHUNG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SendMessageTimeoutW, SetCursorPos, SetForegroundWindow, SetWindowPos, WHEEL_DELTA, WM_KEYDOWN,
    WM_KEYUP, WM_NCHITTEST, WM_SYSKEYDOWN, WM_SYSKEYUP,
};
use windows::core::{PCWSTR, w};

use crate::box_owner::BoxOwner;
use crate::raised_window::rect_of;

/// Fixed (test): how long a window may take to answer a message.
const ANSWER_MS: u32 = 5_000;

/// A button of the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    /// The main one.
    Main,
    /// The second one.
    Second,
    /// The one of the middle.
    Middle,
}

/// A key, as a keyboard of Windows says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// The left Alt.
    Alt,
    /// The space bar.
    Space,
    /// `F10`.
    F10,
    /// A letter: `W`.
    W,
    /// The arrow up.
    Up,
    /// The arrow down.
    Down,
    /// The key that validates.
    Enter,
    /// The key that closes a menu.
    Escape,
}

impl Key {
    /// Fixed (format): its number for Windows, and its place on the keyboard.
    const fn codes(self) -> (usize, isize) {
        match self {
            Self::Alt => (0x12, 0x38),
            Self::Space => (0x20, 0x39),
            Self::F10 => (0x79, 0x44),
            Self::W => (0x57, 0x11),
            Self::Up => (0x26, 0x148),
            Self::Down => (0x28, 0x150),
            Self::Enter => (0x0D, 0x1C),
            Self::Escape => (0x1B, 0x01),
        }
    }
}

/// The words of the bubble of help Windows shows for a window of this program; none while it shows none.
pub fn bubble_shown() -> Option<String> {
    /// Fixed (test): the longest words read, in units of 16 bits.
    const WORDS_MOST: usize = 512;
    let mut after = None;
    loop {
        // SAFETY: the class is a name of the system; the call takes numbers beside it.
        let bubble = unsafe { FindWindowExW(None, after, TOOLTIPS_CLASSW, PCWSTR::null()) }.ok()?;
        after = Some(bubble);
        let mut program = 0;
        // SAFETY: the system checks the number of the window; `program` lives through the call.
        unsafe { GetWindowThreadProcessId(bubble, Some(&raw mut program)) };
        // SAFETY: the call reads a number, which the system checks.
        let shown = unsafe { IsWindowVisible(bubble) }.as_bool();
        if program == std::process::id() && shown {
            let mut words = [0; WORDS_MOST];
            // SAFETY: the system writes in `words` alone, whose length it is given, during the call.
            let read = unsafe { GetWindowTextW(bubble, &mut words) };
            let read = usize::try_from(read).unwrap_or(0);
            return Some(String::from_utf16_lossy(words.get(..read)?));
        }
    }
}

/// The time of the processor this program took since it started; none when the system does not say it.
pub fn processor_time() -> Option<Duration> {
    /// Fixed (unit): the nanoseconds of one step of a time of Windows.
    const STEP_NS: u64 = 100;
    let [mut made, mut left, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: the call gives a number that stands for this program, valid while it runs.
    let own = unsafe { GetCurrentProcess() };
    // SAFETY: the four times live through the call, which writes in them alone.
    unsafe {
        GetProcessTimes(
            own,
            &raw mut made,
            &raw mut left,
            &raw mut kernel,
            &raw mut user,
        )
    }
    .ok()?;
    let steps = |time: FILETIME| {
        (u64::from(time.dwHighDateTime) << u32::BITS) | u64::from(time.dwLowDateTime)
    };
    Some(Duration::from_nanos(
        (steps(kernel) + steps(user)) * STEP_NS,
    ))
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

    /// Asks the system to have the whole window painted again: whether it does.
    pub fn repaints(self) -> bool {
        // SAFETY: the system checks the number of the window; no rectangle is given.
        unsafe { InvalidateRect(Some(self.window()), None, false) }.as_bool()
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
            (MouseButton::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
            (MouseButton::Middle, false) => MOUSEEVENTF_MIDDLEUP,
        };
        sends(MOUSEINPUT {
            dwFlags: flags,
            ..MOUSEINPUT::default()
        })
    }

    /// Hands the window the message of `key` pressed or let go, Alt held or not, whichever window has the
    /// keyboard: whether the system took it.
    pub fn key(self, key: Key, down: bool, with_alt: bool) -> bool {
        /// Fixed (format): the bits of the message of a key: where its place starts, Alt held, the key
        /// down before, let go.
        const PLACE: u32 = 16;
        const WITH_ALT: isize = 1 << 29;
        const LET_GO: isize = (1 << 30) | (1 << 31);
        let (number, place) = key.codes();
        let system = with_alt || matches!(key, Key::Alt | Key::F10);
        let message = match (system, down) {
            (true, true) => WM_SYSKEYDOWN,
            (true, false) => WM_SYSKEYUP,
            (false, true) => WM_KEYDOWN,
            (false, false) => WM_KEYUP,
        };
        let mut word = 1 | (place << PLACE);
        if with_alt {
            word |= WITH_ALT;
        }
        if !down {
            word |= LET_GO;
        }
        // SAFETY: the message holds numbers, no address; the system checks the number of the window.
        unsafe { PostMessageW(Some(self.window()), message, WPARAM(number), LPARAM(word)) }.is_ok()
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

    /// Whether the window is over another one of this program that is on the screen.
    pub fn over_another(self) -> bool {
        let mut at = self.window();
        loop {
            // SAFETY: the system checks the number of the window, and answers a number; none after the last.
            let Ok(under) = (unsafe { GetWindow(at, GW_HWNDNEXT) }) else {
                return false;
            };
            at = under;
            let mut program = 0;
            // SAFETY: the system checks the number of the window; `program` lives through the call.
            unsafe { GetWindowThreadProcessId(at, Some(&raw mut program)) };
            // SAFETY: the system checks the number of the window.
            let shown = unsafe { IsWindowVisible(at) }.as_bool();
            if shown && program == std::process::id() {
                return true;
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
        Some(rect_of(frame))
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

/// The window of the menu of the system open now.
fn menu_window() -> Option<HWND> {
    // SAFETY: the name of the class of the menus is a constant that ends with a zero.
    unsafe { FindWindowW(w!("#32768"), PCWSTR::null()) }.ok()
}

/// Whether a menu of the system is open.
pub fn menu_open() -> bool {
    menu_window().is_some()
}

/// The rows of the menu open now, from the top: the words of each, empty for a line, and whether it is
/// greyed. None when no menu is open, or when it does not answer.
pub fn menu_rows() -> Vec<(String, bool)> {
    let mut menu = 0_usize;
    let asked = menu_window().is_some_and(|window| {
        // SAFETY: the message holds no address; `menu` lives through the call.
        let sent = unsafe {
            SendMessageTimeoutW(
                window,
                MN_GETHMENU,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                ANSWER_MS,
                Some(&raw mut menu),
            )
        };
        sent.0 != 0 && menu != 0
    });
    if !asked {
        return Vec::new();
    }
    let menu = HMENU(core::ptr::with_exposed_provenance_mut(menu));
    // SAFETY: the system checks the number of the menu, closed meanwhile or not.
    let count = unsafe { GetMenuItemCount(Some(menu)) };
    let row = |at: u32| {
        let mut words = [0_u16; 128];
        // SAFETY: as above; the words are written in the room given.
        let long = unsafe { GetMenuStringW(menu, at, Some(&mut words), MF_BYPOSITION) };
        // SAFETY: as above.
        let state = unsafe { GetMenuState(menu, at, MF_BYPOSITION) };
        let long = usize::try_from(long).unwrap_or(0);
        let words = String::from_utf16_lossy(&words[..long]);
        (words, state & MF_GRAYED.0 != 0)
    };
    (0..u32::try_from(count).unwrap_or(0)).map(row).collect()
}
