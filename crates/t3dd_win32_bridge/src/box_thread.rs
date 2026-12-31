//! What closes a box of the system, an alert or a box of files, from another thread than the one it holds
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`).

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_QUIT,
};

use crate::BoxOwner;

/// The thread of a box, named from any thread.
#[derive(Clone, Copy, Debug)]
pub struct BoxThread {
    thread: u32,
    /// The window its box is over.
    owner: BoxOwner,
}

/// Lets `owner` take the mouse and the keys again. A box of the system that a choice closes does it
/// itself; one that [`WM_QUIT`] closes leaves its window held for ever.
pub(crate) fn give_back(owner: BoxOwner) {
    // SAFETY: the call takes a number, which the system checks, from any thread: that of a window gone
    // changes nothing. It keeps nothing.
    let _was_held = unsafe { EnableWindow(owner.hwnd(), true) };
}

impl BoxThread {
    /// The calling thread, about to show a box over `owner`: it may receive messages from now on.
    pub fn here(owner: BoxOwner) -> Self {
        let mut message = MSG::default();
        // SAFETY: the pointer is the one of a value of this function, alive and writable for the call,
        // which keeps nothing. No message is taken: the call makes the queue of the thread.
        let _waiting = unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_NOREMOVE) };
        // SAFETY: the call takes nothing, never fails, and gives a number.
        let thread = unsafe { GetCurrentThreadId() };
        Self { thread, owner }
    }

    /// Asks the box this thread shows to close, without a choice, and returns at once: whether the
    /// system took the message. It waits in the queue of the thread for a box about to open, and ends
    /// the question a box of files asks over itself too. The thread serves no window but the box, and
    /// ends with it: nothing else hears the message.
    ///
    /// The window is given back first: the system then puts it in front as the box goes, and not the
    /// window of another program.
    pub fn close_box(self) -> bool {
        give_back(self.owner);
        // SAFETY: the message holds no pointer. The system checks the number of the thread: one of a
        // thread gone is refused by an error.
        unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) }.is_ok()
    }
}
