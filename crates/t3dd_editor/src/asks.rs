//! What the editor asks the system to show (DEC-275, line 1): a question to confirm or cancel is
//! an alert of the system, attached to the window that asks (a sheet, on macOS); a file or a
//! folder to open is the system's box. Each is shown at once and answers later: nothing waits for it, the images
//! go on, the loop reads the answer at each of its turns ([`Pending::answer`]). While a question
//! is open, the system keeps the input of the window it is attached to.
//!
//! The rule of the maintainer: Enter never approves what loses work. The system's alert gives
//! Enter to its first button (and Escape to a button named « Cancel », in English only): the
//! first button is therefore always the one that loses nothing, the second the one that acts.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

use rfd::{AsyncFileDialog, AsyncMessageDialog, MessageButtons, MessageDialogResult, MessageLevel};
use winit::window::Window;

use t3dd_controls::widgets::DialogWords;

/// A question: its title and its message (written when it is asked, names in them), the words
/// of its two buttons: the one that acts (and loses work), the one that keeps.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Question {
    pub(crate) title: String,
    pub(crate) message: String,
    pub(crate) confirm: &'static str,
    pub(crate) cancel: &'static str,
}

impl Question {
    /// The question of `words`. Off the images: it holds its words.
    pub(crate) fn of(words: DialogWords<'static>) -> Self {
        Self {
            title: words.title.to_owned(),
            message: words.message.to_owned(),
            confirm: words.confirm,
            cancel: words.cancel,
        }
    }
}

/// An answer the system will give.
pub(crate) struct Pending<T>(Pin<Box<dyn Future<Output = T> + Send>>);

impl<T> std::fmt::Debug for Pending<T> {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("Pending")
    }
}

impl<T> Pending<T> {
    /// The answer, once the system gave it; else `None`, and it is read again at the next turn
    /// (the system's click on the alert wakes the loop: nothing is read in a loop meanwhile).
    pub(crate) fn answer(&mut self) -> Option<T> {
        let mut context = Context::from_waker(Waker::noop());
        match self.0.as_mut().poll(&mut context) {
            Poll::Ready(answer) => Some(answer),
            Poll::Pending => None,
        }
    }
}

/// Shows `question` as an alert of the system attached to `parent`: its first button, the one
/// Enter plays, keeps; its second acts. Answers `true` when the second was pressed.
pub(crate) fn alert(question: &Question, parent: &Window) -> Pending<bool> {
    let confirm = question.confirm;
    let shown = AsyncMessageDialog::new()
        .set_level(MessageLevel::Warning)
        .set_title(question.title.as_str())
        .set_description(question.message.as_str())
        .set_buttons(MessageButtons::OkCancelCustom(
            question.cancel.to_owned(),
            confirm.to_owned(),
        ))
        .set_parent(parent)
        .show();
    Pending(Box::pin(async move { acts(&shown.await, confirm) }))
}

/// Whether `answer` is the button of `confirm`, the one that acts.
fn acts(answer: &MessageDialogResult, confirm: &str) -> bool {
    matches!(answer, MessageDialogResult::Custom(pressed) if pressed == confirm)
}

/// Shows the system's box to open files, one or several, attached to `parent`, titled `title`:
/// the one function every box of files passes through (a folder has its own, [`folder`]). Answers
/// the paths chosen, or `None` when it was cancelled.
pub(crate) fn files(parent: &Window, title: &str) -> Pending<Option<Vec<PathBuf>>> {
    let dialog = AsyncFileDialog::new().set_title(title).set_parent(parent);
    let path = |chosen: &rfd::FileHandle| chosen.path().to_path_buf();
    let shown = dialog.pick_files();
    Pending(Box::pin(async move {
        shown.await.map(|all| all.iter().map(path).collect())
    }))
}

/// Shows the system's box to choose a folder, attached to `parent`, titled `title`: the folder
/// of a project to open. Answers the folder chosen, or `None` when it was cancelled.
pub(crate) fn folder(parent: &Window, title: &str) -> Pending<Option<PathBuf>> {
    let shown = AsyncFileDialog::new()
        .set_title(title)
        .set_parent(parent)
        .pick_folder();
    Pending(Box::pin(async move {
        shown.await.map(|chosen| chosen.path().to_path_buf())
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_button_that_acts_acts() {
        let confirm = "Ne pas appliquer";
        assert!(acts(
            &MessageDialogResult::Custom(confirm.to_owned()),
            confirm
        ));
        assert!(!acts(
            &MessageDialogResult::Custom("Annuler".to_owned()),
            confirm
        ));
        // A box closed by other means (none of its buttons) keeps.
        assert!(!acts(&MessageDialogResult::Cancel, confirm));
    }

    /// An alert open never holds the loop: reading its answer while none is given returns at
    /// once, turn after turn, so that the images of every turn go on; the answer, once given, is
    /// read at the next turn.
    #[test]
    fn images_go_on_while_an_alert_is_open() {
        let (given, answer) = std::sync::mpsc::channel::<bool>();
        // The system's answer: given by another thread, whenever the person clicks.
        let mut pending = Pending(Box::pin(std::future::poll_fn(move |_| {
            answer.try_recv().map_or(Poll::Pending, Poll::Ready)
        })));
        // Each turn reads no answer and returns at once: none waits for the alert.
        let started = std::time::Instant::now();
        for _ in 0..1_000 {
            assert_eq!(pending.answer(), None, "no answer yet: the turn goes on");
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(1),
            "no turn waited for the alert"
        );
        let _ = given.send(true);
        assert_eq!(pending.answer(), Some(true), "read at the next turn");
    }

    #[test]
    fn an_answer_given_is_read_at_once() {
        let mut pending = Pending(Box::pin(async { 7 }));
        assert_eq!(pending.answer(), Some(7));
    }
}
