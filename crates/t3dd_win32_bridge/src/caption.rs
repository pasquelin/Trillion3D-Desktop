//! The buttons of a window whose header is ours: those Windows draws through the transparent part of
//! the image, or the place of the one of ours that maximises, over which Windows opens its menu of
//! places.
//!
//! The window has no title bar already: its content is the whole of it, which `winit` does. This
//! module reads the messages of the window before `winit` does, by a procedure added in front.
//!
//! What each window asks is kept in a table of the thread, never behind a pointer handed to the
//! system: a window gone has no entry, and nothing is asked of it any more.

use core::cell::RefCell;
use core::marker::PhantomData;

use raw_window_handle::{RawWindowHandle, WindowHandle};
use t3dd_math::{PAIR_PARTS, Rect};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_BUTTON_BOUNDS, DwmDefWindowProc, DwmExtendFrameIntoClientArea,
    DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, HTCLOSE, HTMAXBUTTON, HTMINBUTTON, IsZoomed, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP,
    WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WM_NCRBUTTONDBLCLK, WM_NCRBUTTONDOWN, WM_NCRBUTTONUP,
    WM_RBUTTONDOWN, WM_RBUTTONUP,
};

/// Fixed (format): the number of our procedure among those added to a window.
const PROCEDURE_ID: usize = 0x7433_6464;

/// Fixed (structure): the band of the frame kept under a window whose buttons are ours, in pixels: the
/// least there is, by which Windows gives the window its shadow. Not a setting: any more would show
/// nothing else, the image covering it.
const SHADOW_BAND_PX: i32 = 1;

/// Who draws the three buttons of a window.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CaptionForm {
    /// Windows, in the band `header_px` high at the top of the window, where the image is
    /// transparent.
    System {
        /// The height of the header, in pixels.
        header_px: u32,
    },
    /// The interface.
    Drawn {
        /// Where the button that maximises is, in pixels of the window: Windows opens its menu of
        /// places over it. None, and no button does.
        maximize_px: Option<Rect>,
    },
}

impl CaptionForm {
    /// How far the frame of the system goes over the content: from the top, and from the bottom.
    fn bands(self) -> [i32; PAIR_PARTS] {
        match self {
            Self::System { header_px } => [i32::try_from(header_px).unwrap_or(i32::MAX), 0],
            Self::Drawn { .. } => [0, SHADOW_BAND_PX],
        }
    }
}

/// Windows refused the form asked: why, in its words.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CaptionRefused(pub String);

impl CaptionRefused {
    fn of(error: &windows::core::Error) -> Self {
        Self(error.to_string())
    }
}

/// What the procedure reads of one window.
#[derive(Clone, Copy)]
struct Asked {
    window: isize,
    form: CaptionForm,
    /// Whether the pointer is over our button that maximises, which Windows takes for its own.
    over_maximize: bool,
}

thread_local! {
    /// The windows of this thread whose messages are read.
    static ASKED: RefCell<Vec<Asked>> = const { RefCell::new(Vec::new()) };
}

/// The number of `window` in the table.
fn number(window: HWND) -> isize {
    window.0.expose_provenance().cast_signed()
}

/// What `window` asks; none once it is gone. Never held over a call of the system, which may send
/// another message.
fn asked(window: HWND) -> Option<Asked> {
    let number = number(window);
    ASKED.with_borrow(|all| all.iter().find(|one| one.window == number).copied())
}

/// Changes what `window` asks, by `change`: whether it is there still.
fn change(window: HWND, change: impl FnOnce(&mut Asked)) -> bool {
    let number = number(window);
    ASKED.with_borrow_mut(|all| {
        let one = all.iter_mut().find(|one| one.window == number);
        one.map(change).is_some()
    })
}

/// The buttons of one window, kept as asked until this drops, on the thread of the window.
#[derive(Debug)]
pub struct Caption {
    window: HWND,
    /// The thread of the window alone: the table is its own.
    _on_its_thread: PhantomData<*const ()>,
}

impl Caption {
    /// Reads the messages of `window` from now on, its buttons drawn by the interface.
    ///
    /// # Errors
    ///
    /// The handle is of another kind than Win32, the window is of another thread, or already read.
    pub fn of(window: &WindowHandle<'_>) -> Result<Self, CaptionRefused> {
        let RawWindowHandle::Win32(handle) = window.as_raw() else {
            return Err(CaptionRefused("no window of Win32".to_owned()));
        };
        let window = HWND(core::ptr::with_exposed_provenance_mut(
            handle.hwnd.get().cast_unsigned(),
        ));
        if asked(window).is_some() {
            return Err(CaptionRefused("the window is read already".to_owned()));
        }
        // SAFETY: the handle is of a window alive, lent for the whole call; the procedure is a
        // function of this program, whose data is a number it does not read. The system refuses a
        // window of another thread.
        let added = unsafe { SetWindowSubclass(window, Some(procedure), PROCEDURE_ID, 0) };
        if !added.as_bool() {
            return Err(CaptionRefused(
                "the window is not one of this thread".to_owned(),
            ));
        }
        let form = CaptionForm::Drawn { maximize_px: None };
        ASKED.with_borrow_mut(|all| {
            all.push(Asked {
                window: number(window),
                form,
                over_maximize: false,
            });
        });
        // Refused, the window has no shadow, and is whole all the same.
        let _refused = extend(window, form.bands());
        Ok(Self {
            window,
            _on_its_thread: PhantomData,
        })
    }

    /// The buttons are `form` from now on. Nothing asked of the system when only the place of our
    /// button changes.
    ///
    /// # Errors
    ///
    /// The window is gone, or the system refuses to draw in it: the form before stays.
    pub fn show(&self, form: CaptionForm) -> Result<(), CaptionRefused> {
        let Some(before) = asked(self.window) else {
            return Err(CaptionRefused("the window is gone".to_owned()));
        };
        if form.bands() != before.form.bands() {
            extend(self.window, form.bands())?;
        }
        let _there = change(self.window, |one| one.form = form);
        Ok(())
    }

    /// Where Windows draws its three buttons, in pixels of the content of the window; none when it
    /// draws none, or the window is gone.
    pub fn system_buttons_px(&self) -> Option<Rect> {
        asked(self.window)?;
        system_place(self.window)
    }
}

/// Where Windows draws its three buttons in `window`, in pixels of its content.
fn system_place(window: HWND) -> Option<Rect> {
    let mut bounds = RECT::default();
    // SAFETY: `window` is alive: its callers read its entry in the table, which goes as it does, or
    // answer a message to it. The attribute is a `RECT`, and the size given is that of `bounds`,
    // which lives through the call.
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CAPTION_BUTTON_BOUNDS,
            (&raw mut bounds).cast::<core::ffi::c_void>(),
            size_of_u32::<RECT>(),
        )
    }
    .ok()?;
    if bounds.left >= bounds.right || bounds.top >= bounds.bottom {
        return None;
    }
    // The system counts from the corner of the window, which a window maximised has out of the
    // screen; its content starts further.
    let mut frame = RECT::default();
    // SAFETY: the window is alive, as above; `frame` lives through the call.
    unsafe { GetWindowRect(window, &raw mut frame) }.ok()?;
    let mut content = POINT::default();
    // SAFETY: the window is alive, as above; `content` lives through the call.
    if !unsafe { ClientToScreen(window, &raw mut content) }.as_bool() {
        return None;
    }
    let (left, top) = (content.x - frame.left, content.y - frame.top);
    Some(Rect {
        left: f64::from(bounds.left - left),
        // Maximised, the system says them that much too high, and draws them from the top of the
        // content (seen on the Windows of GitHub, 2026-12-25).
        top: f64::from((bounds.top - top).max(0)),
        width: f64::from(bounds.right - bounds.left),
        height: f64::from(bounds.bottom - bounds.top),
    })
}

/// Which button of the system is at `point` of the content of `window`, by its code: the three share
/// their place evenly, the one that closes last.
fn system_button_at(window: HWND, point: POINT) -> Option<u32> {
    /// Fixed (format): the codes of the three, from the left, and where each ends, in parts of the
    /// whole.
    const ENDS: [(u32, f64); 3] = [
        (HTMINBUTTON, 1.0 / 3.0),
        (HTMAXBUTTON, 2.0 / 3.0),
        (HTCLOSE, 1.0),
    ];
    let place = system_place(window).filter(|place| holds(Some(*place), point))?;
    let along = (f64::from(point.x) - place.left) / place.width;
    let mut ends = ENDS.iter();
    ends.find(|(_, end)| along < *end).map(|(code, _)| *code)
}

impl Drop for Caption {
    fn drop(&mut self) {
        if asked(self.window).is_none() {
            return;
        }
        // Refused, the frame stays under an image that covers it.
        let _refused = extend(self.window, [0, 0]);
        // SAFETY: the window is alive: its entry goes as it does. The procedure and its number are
        // those given to it, on this thread.
        let _removed = unsafe { RemoveWindowSubclass(self.window, Some(procedure), PROCEDURE_ID) };
        forget(self.window);
    }
}

/// Takes `window` out of the table.
fn forget(window: HWND) {
    let number = number(window);
    ASKED.with_borrow_mut(|all| all.retain(|one| one.window != number));
}

/// Extends the frame of the system over the content of `window`: `[top, bottom]`, in pixels.
fn extend(window: HWND, [top, bottom]: [i32; PAIR_PARTS]) -> Result<(), CaptionRefused> {
    let margins = MARGINS {
        cyTopHeight: top,
        cyBottomHeight: bottom,
        ..MARGINS::default()
    };
    // SAFETY: `window` is alive: its callers read its entry in the table, which goes as it does, on
    // this thread. `margins` lives through the call.
    unsafe { DwmExtendFrameIntoClientArea(window, &raw const margins) }
        .map_err(|error| CaptionRefused::of(&error))
}

/// The size of `T` as the system asks for it.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the structures of the system take some tens of bytes"
)]
const fn size_of_u32<T>() -> u32 {
    size_of::<T>() as u32
}

/// The point the word `long` of a message holds: two signed halves.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the system packs two halves of 16 bits in the word"
)]
fn point_of(long: LPARAM) -> POINT {
    POINT {
        x: i32::from(long.0 as i16),
        y: i32::from((long.0 >> 16) as i16),
    }
}

/// The word of a message that holds `point`: what [`point_of`] reads.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the system packs two halves of 16 bits in the word"
)]
fn word_of(point: POINT) -> LPARAM {
    let (low, high) = (point.x as u16, point.y as u16);
    LPARAM((u32::from(low) | (u32::from(high) << 16)) as isize)
}

/// Whether `place` holds `point`.
fn holds(place: Option<Rect>, point: POINT) -> bool {
    place.is_some_and(|place| place.contains([f64::from(point.x), f64::from(point.y)]))
}

/// Hands a message to the procedure after ours: that of `winit`.
fn next(window: HWND, message: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    // SAFETY: called by our procedure alone, under a message the system sends to this window; the
    // messages made here are of the pointer, whose words hold no address.
    unsafe { DefSubclassProc(window, message, wide, long) }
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
    if message == WM_NCDESTROY {
        forget(window);
        // SAFETY: the window is alive until this message ends; the procedure and its number are
        // those given to it.
        let _removed = unsafe { RemoveWindowSubclass(window, Some(procedure), PROCEDURE_ID) };
        return next(window, message, wide, long);
    }
    let Some(Asked {
        form,
        over_maximize,
        ..
    }) = asked(window)
    else {
        return next(window, message, wide, long);
    };
    if over_maximize && leaves_ours(form, message, long) {
        let _there = change(window, |one| one.over_maximize = false);
        let _done = next(window, WM_MOUSELEAVE, WPARAM(0), LPARAM(0));
    }
    let answer = match form {
        CaptionForm::System { .. } => by_system(window, message, wide, long),
        CaptionForm::Drawn { maximize_px } => by_ours(window, message, (wide, long), maximize_px),
    };
    answer.unwrap_or_else(|| next(window, message, wide, long))
}

/// Whether `message` says that the pointer, over our button that maximises until then, is there no more:
/// `winit` hears it then, whoever draws the buttons since, for it asks to be told of the next leave only
/// as the pointer enters.
fn leaves_ours(form: CaptionForm, message: u32, long: LPARAM) -> bool {
    match (message, form) {
        // Back on the content. With the button held down, the moves over our button come here too.
        (WM_MOUSEMOVE, CaptionForm::Drawn { maximize_px }) => !holds(maximize_px, point_of(long)),
        (WM_MOUSEMOVE, CaptionForm::System { .. }) | (WM_NCMOUSELEAVE, _) => true,
        _ => false,
    }
}

/// What the compositor answers of its own buttons: it reads each message first. Over those of a window
/// maximised it answers nothing (seen on the Windows of GitHub, 2026-12-25): said here, the system does
/// the rest.
fn by_system(window: HWND, message: u32, wide: WPARAM, long: LPARAM) -> Option<LRESULT> {
    let mut answer = LRESULT::default();
    // SAFETY: the system gives these values for this window; `answer` lives through the call.
    let handled = unsafe { DwmDefWindowProc(window, message, wide, long, &raw mut answer) };
    if handled.as_bool() {
        return Some(answer);
    }
    // SAFETY: the call reads the state of a window, which the system checks.
    if message != WM_NCHITTEST || !unsafe { IsZoomed(window) }.as_bool() {
        return None;
    }
    let code = system_button_at(window, in_content(window, point_of(long)))?;
    Some(LRESULT(code as isize))
}

/// What is answered over our button that maximises, at `maximize_px`: Windows is told it is one, for
/// its menu of places, and `winit` hears the pointer there as over any other point of the window.
fn by_ours(
    window: HWND,
    message: u32,
    (wide, long): (WPARAM, LPARAM),
    maximize_px: Option<Rect>,
) -> Option<LRESULT> {
    /// Fixed (format): the answer of a message handled.
    const DONE: LRESULT = LRESULT(0);
    let on_button = wide.0 == HTMAXBUTTON as usize;
    let as_content = |message| {
        let at = word_of(in_content(window, point_of(long)));
        let _done = next(window, message, WPARAM(0), at);
        Some(DONE)
    };
    match message {
        WM_NCHITTEST => holds(maximize_px, in_content(window, point_of(long)))
            .then_some(LRESULT(HTMAXBUTTON as isize)),
        WM_NCMOUSEMOVE if on_button => {
            let _there = change(window, |one| one.over_maximize = true);
            let done = as_content(WM_MOUSEMOVE);
            // After it: as the pointer enters, `winit` asks to be told of a leave of the content, which
            // replaces what was asked before.
            tell_leave(window);
            done
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if on_button => as_content(WM_LBUTTONDOWN),
        WM_NCLBUTTONUP if on_button => as_content(WM_LBUTTONUP),
        WM_NCRBUTTONDOWN | WM_NCRBUTTONDBLCLK if on_button => as_content(WM_RBUTTONDOWN),
        WM_NCRBUTTONUP if on_button => as_content(WM_RBUTTONUP),
        // The pointer left what the system takes for the content: it is over our button all the same.
        WM_MOUSELEAVE if asked(window).is_some_and(|asked| asked.over_maximize) => Some(DONE),
        _ => None,
    }
}

/// `point` of the screen, in pixels of the content of `window`.
fn in_content(window: HWND, mut point: POINT) -> POINT {
    // SAFETY: `window` is alive: the system sends it a message; `point` lives through the call.
    // Refused, the point stays the one of the screen.
    let _done = unsafe { ScreenToClient(window, &raw mut point) };
    point
}

/// Asks to be told when the pointer leaves our button.
fn tell_leave(window: HWND) {
    let mut track = TRACKMOUSEEVENT {
        cbSize: size_of_u32::<TRACKMOUSEEVENT>(),
        dwFlags: TME_LEAVE | TME_NONCLIENT,
        hwndTrack: window,
        dwHoverTime: 0,
    };
    // SAFETY: `window` is alive: the system sends it a message; `track` is filled, says its size, and
    // lives through the call.
    let _refused = unsafe { TrackMouseEvent(&raw mut track) };
}
