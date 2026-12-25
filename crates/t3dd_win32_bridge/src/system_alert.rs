//! An alert of the system over a window, and what closes it from another thread
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`).
//!
//! The call holds its thread until the person answers: it is made on a thread of its own, never on the
//! one of the windows.

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    IDCANCEL, IDNO, IDOK, IDYES, MB_DEFBUTTON1, MB_DEFBUTTON2, MB_DEFBUTTON3, MB_ICONERROR,
    MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_OKCANCEL, MB_YESNOCANCEL, MESSAGEBOX_RESULT,
    MESSAGEBOX_STYLE, MSG, MessageBoxW, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_QUIT,
};
use windows::core::HSTRING;

use crate::BoxOwner;

/// The picture of an alert.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AlertPicture {
    /// Something to know.
    Information,
    /// Something may go wrong.
    Warning,
    /// Something went wrong.
    Error,
}

/// The buttons of an alert, whose words are those of the system, in its language.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AlertButtons {
    /// OK.
    Ok,
    /// OK, Cancel.
    OkCancel,
    /// Yes, No, Cancel.
    YesNoCancel,
}

impl AlertButtons {
    /// Their style, and what the system answers for each, in the order they are shown.
    fn parts(self) -> (MESSAGEBOX_STYLE, &'static [MESSAGEBOX_RESULT]) {
        match self {
            Self::Ok => (MB_OK, &[IDOK]),
            Self::OkCancel => (MB_OKCANCEL, &[IDOK, IDCANCEL]),
            Self::YesNoCancel => (MB_YESNOCANCEL, &[IDYES, IDNO, IDCANCEL]),
        }
    }
}

/// The thread of an alert, named from any thread.
#[derive(Clone, Copy, Debug)]
pub struct AlertThread {
    thread: u32,
    /// The window its alert is over.
    owner: BoxOwner,
}

/// Lets `owner` take the mouse and the keys again. A box of the system that a choice closes does it
/// itself; one that [`WM_QUIT`] closes leaves its window held for ever.
fn give_back(owner: BoxOwner) {
    // SAFETY: the call takes a number, which the system checks, from any thread: that of a window gone
    // changes nothing. It keeps nothing.
    let _was_held = unsafe { EnableWindow(owner.hwnd(), true) };
}

impl AlertThread {
    /// The calling thread, about to show an alert over `owner`: it may receive messages from now on.
    pub fn here(owner: BoxOwner) -> Self {
        let mut message = MSG::default();
        // SAFETY: the pointer is the one of a value of this function, alive and writable for the call,
        // which keeps nothing. No message is taken: the call makes the queue of the thread.
        let _waiting = unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_NOREMOVE) };
        // SAFETY: the call takes nothing, never fails, and gives a number.
        let thread = unsafe { GetCurrentThreadId() };
        Self { thread, owner }
    }

    /// Asks the alert this thread shows to close, without a choice, and returns at once: whether the
    /// system took the message. It waits in the queue of the thread for an alert about to open. The
    /// thread serves no window but the alert, and ends with it: nothing else hears the message.
    ///
    /// The window is given back first: the system then puts it in front as the alert goes, and not the
    /// window of another program.
    pub fn close_alert(self) -> bool {
        give_back(self.owner);
        // SAFETY: the message holds no pointer. The system checks the number of the thread: one of a
        // thread gone is refused by an error.
        unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) }.is_ok()
    }
}

/// Shows an alert over `owner` and holds the calling thread until it is closed: the place, from zero, of
/// the button pressed, in the order of `buttons`; none when the system showed nothing, or when
/// [`AlertThread::close_alert`] closed it. Enter presses the button at `enter`; Escape and the cross
/// press Cancel, or OK alone. The window `owner` takes no key and no click meanwhile.
pub fn show_alert(
    owner: BoxOwner,
    caption: &str,
    text: &str,
    picture: AlertPicture,
    buttons: AlertButtons,
    enter: usize,
) -> Option<usize> {
    let picture = match picture {
        AlertPicture::Information => MB_ICONINFORMATION,
        AlertPicture::Warning => MB_ICONWARNING,
        AlertPicture::Error => MB_ICONERROR,
    };
    let entered = match enter {
        0 => MB_DEFBUTTON1,
        1 => MB_DEFBUTTON2,
        _ => MB_DEFBUTTON3,
    };
    let (set, results) = buttons.parts();
    let (text, caption) = (HSTRING::from(text), HSTRING::from(caption));
    // SAFETY: both texts end with a zero and live until the call returns; the call keeps neither. The
    // system checks the number of the window, from any thread: one of a window gone shows nothing.
    let pressed =
        unsafe { MessageBoxW(Some(owner.hwnd()), &text, &caption, set | picture | entered) };
    // Asked to close before it opened, the alert took the window after `close_alert` gave it back.
    // Whatever the system answers then: a button pressed gave the window back already, once more
    // changes nothing.
    give_back(owner);
    results.iter().position(|result| *result == pressed)
}
