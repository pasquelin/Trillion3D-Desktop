//! An alert of the system over a window
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`).
//!
//! The call holds its thread until the person answers: it is made on a thread of its own, never on the
//! one of the windows.

use windows::Win32::UI::WindowsAndMessaging::{
    IDCANCEL, IDNO, IDOK, IDYES, MB_DEFBUTTON1, MB_DEFBUTTON2, MB_DEFBUTTON3, MB_ICONERROR,
    MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_OKCANCEL, MB_YESNOCANCEL, MESSAGEBOX_RESULT,
    MESSAGEBOX_STYLE, MessageBoxW,
};
use windows::core::HSTRING;

use crate::BoxOwner;
use crate::box_thread::give_back;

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

/// Shows an alert over `owner` and holds the calling thread until it is closed: the place, from zero, of
/// the button pressed, in the order of `buttons`; none when the system showed nothing, or when
/// [`BoxThread::close_box`](crate::BoxThread::close_box) closed it. Enter presses the button at `enter`; Escape and the cross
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
    // Asked to close before it opened, the alert took the window after `close_box` gave it back.
    // Whatever the system answers then: a button pressed gave the window back already, once more
    // changes nothing.
    give_back(owner);
    results.iter().position(|result| *result == pressed)
}
