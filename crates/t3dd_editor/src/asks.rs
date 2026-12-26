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

use crate::desk::SystemWindow;
use rfd::{AsyncFileDialog, AsyncMessageDialog, MessageButtons, MessageDialogResult, MessageLevel};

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

/// An answer given at once, without the system: what the self-test answers for the person, who
/// cannot press a box of the system.
#[cfg(feature = "self-test")]
pub(crate) fn answered_now<T: Send + 'static>(answer: T) -> Pending<T> {
    Pending(Box::pin(std::future::ready(answer)))
}

/// A question the system does not show: the self-test puts its answer ([`answered_now`]) in its
/// place.
#[cfg(feature = "self-test")]
pub(crate) fn unanswered<T: Send + 'static>() -> Pending<T> {
    Pending(Box::pin(std::future::pending()))
}

/// Shows `question` as an alert of the system attached to `parent`: its first button, the one
/// Enter plays, keeps; its second acts. Answers `true` when the second was pressed.
pub(crate) fn alert(question: &Question, parent: &SystemWindow) -> Pending<bool> {
    let confirm = question.confirm;
    let shown = warning(
        (&question.title, &question.message),
        MessageButtons::OkCancelCustom(question.cancel.to_owned(), confirm.to_owned()),
        parent,
    );
    Pending(Box::pin(async move { acts(&shown.await, confirm) }))
}

/// Whether `answer` is the button of `confirm`, the one that acts.
fn acts(answer: &MessageDialogResult, confirm: &str) -> bool {
    matches!(answer, MessageDialogResult::Custom(pressed) if pressed == confirm)
}

/// What the person answers to the question asked before a scene with changes not saved closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Keep {
    /// Save it, then close.
    Save,
    /// Close it, its changes forgotten.
    Discard,
    /// Leave it open, nothing done.
    Stay,
}

/// The question asked before a scene with changes not saved closes: its title and its message
/// (names in them), the words of its buttons; that of the second only when there is something to do.
#[derive(Debug)]
pub(crate) struct SaveQuestion {
    pub(crate) title: String,
    pub(crate) message: String,
    pub(crate) save: &'static str,
    pub(crate) discard: Option<&'static str>,
    pub(crate) stay: &'static str,
}

/// What the person answers to what an AI asks to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    /// It is not done.
    Refuse,
    /// It is done.
    Accept,
    /// It is done, and what the same AI asks next in the project too, until the editor closes or
    /// another project opens.
    AcceptSession,
}

/// The question of what an AI asks to do: its title and its message (names in them), the words of
/// its buttons; that of the accord for the session only when the request takes it.
#[derive(Debug, PartialEq)]
pub(crate) struct AnswerQuestion {
    pub(crate) title: String,
    pub(crate) message: String,
    pub(crate) refuse: &'static str,
    pub(crate) accept: &'static str,
    pub(crate) session: Option<&'static str>,
}

/// Shows `question` as an alert of the system attached to `parent`: its first button, the one
/// Enter plays, refuses; closed by other means, it refuses too.
pub(crate) fn answer_alert(question: &AnswerQuestion, parent: &SystemWindow) -> Pending<Answer> {
    let (accept, session) = (question.accept, question.session);
    let refuse = question.refuse.to_owned();
    let buttons = match session {
        Some(session) => {
            MessageButtons::YesNoCancelCustom(refuse, accept.to_owned(), session.to_owned())
        }
        None => MessageButtons::OkCancelCustom(refuse, accept.to_owned()),
    };
    let shown = warning((&question.title, &question.message), buttons, parent);
    Pending(Box::pin(async move {
        answered_by(&shown.await, (accept, session))
    }))
}

/// Shows a notice of `title` and `message` as an alert of the system attached to `parent`, its one
/// button said `close`: read, it answers nothing.
pub(crate) fn notice(
    (title, message): (&str, &str),
    close: &str,
    parent: &SystemWindow,
) -> Pending<()> {
    let button = MessageButtons::OkCustom(close.to_owned());
    let shown = warning((title, message), button, parent);
    Pending(Box::pin(async move {
        let _closed = shown.await;
    }))
}

/// What `answer` gives, `accept` and `session` the words of the buttons that accept: any other
/// answer refuses.
fn answered_by(answer: &MessageDialogResult, (accept, session): (&str, Option<&str>)) -> Answer {
    match answer {
        MessageDialogResult::Custom(pressed) if pressed == accept => Answer::Accept,
        MessageDialogResult::Custom(pressed) if Some(pressed.as_str()) == session => {
            Answer::AcceptSession
        }
        _ => Answer::Refuse,
    }
}

/// Shows an alert of the system of `title` and `message` with `buttons`, attached to `parent`.
fn warning(
    (title, message): (&str, &str),
    buttons: MessageButtons,
    parent: &SystemWindow,
) -> impl Future<Output = MessageDialogResult> + Send + use<> {
    AsyncMessageDialog::new()
        .set_level(MessageLevel::Warning)
        .set_title(title)
        .set_description(message)
        .set_buttons(buttons)
        .set_parent(parent)
        .show()
}

/// Shows `question` as an alert of the system attached to `parent`, its three buttons in the
/// order the systems give them (Save, Don't Save, Cancel): the first, the one Enter plays, saves
/// and loses nothing; closed by other means, it stays.
pub(crate) fn save_alert(question: &SaveQuestion, parent: &SystemWindow) -> Pending<Keep> {
    let (save, discard) = (question.save, question.discard);
    let (first, last) = (save.to_owned(), question.stay.to_owned());
    let buttons = match discard {
        Some(discard) => MessageButtons::YesNoCancelCustom(first, discard.to_owned(), last),
        None => MessageButtons::OkCancelCustom(first, last),
    };
    let shown = warning((&question.title, &question.message), buttons, parent);
    Pending(Box::pin(
        async move { kept_by(&shown.await, (save, discard)) },
    ))
}

/// What `answer` asks, `save` and `discard` the words of the buttons that save and that forget.
fn kept_by(answer: &MessageDialogResult, (save, discard): (&str, Option<&str>)) -> Keep {
    match answer {
        MessageDialogResult::Custom(pressed) if pressed == save => Keep::Save,
        MessageDialogResult::Custom(pressed) if Some(pressed.as_str()) == discard => Keep::Discard,
        _ => Keep::Stay,
    }
}

/// Shows the system's box to name the file a scene is saved to, attached to `parent`, titled
/// `title`, open on `folder` with `name` written. Answers the path chosen, or `None` when it was
/// cancelled.
pub(crate) fn save_file(
    parent: &SystemWindow,
    title: &str,
    (folder, name): (&std::path::Path, &str),
) -> Pending<Option<PathBuf>> {
    let shown = AsyncFileDialog::new()
        .set_title(title)
        .set_directory(folder)
        .set_file_name(name)
        .set_parent(parent)
        .save_file();
    Pending(Box::pin(async move {
        shown.await.map(|chosen| chosen.path().to_path_buf())
    }))
}

/// Shows the system's box to open files, one or several, attached to `parent`, titled `title`:
/// the one function every box of files passes through (a folder has its own, [`folder`]). Answers
/// the paths chosen, or `None` when it was cancelled.
pub(crate) fn files(parent: &SystemWindow, title: &str) -> Pending<Option<Vec<PathBuf>>> {
    let dialog = AsyncFileDialog::new().set_title(title).set_parent(parent);
    let path = |chosen: &rfd::FileHandle| chosen.path().to_path_buf();
    let shown = dialog.pick_files();
    Pending(Box::pin(async move {
        shown.await.map(|all| all.iter().map(path).collect())
    }))
}

/// Shows the system's box to choose a folder, attached to `parent`, titled `title`: the folder
/// of a project to open. Answers the folder chosen, or `None` when it was cancelled.
pub(crate) fn folder(parent: &SystemWindow, title: &str) -> Pending<Option<PathBuf>> {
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

    /// The question before a scene closes: the button that saves saves, the one that forgets
    /// forgets, and anything else (Cancel, the box closed by other means) leaves it open.
    #[test]
    fn only_the_button_that_forgets_forgets() {
        let (save, forget) = ("Enregistrer", "Ne pas enregistrer");
        let words = (save, Some(forget));
        let pressed = |text: &str| MessageDialogResult::Custom(text.to_owned());
        assert_eq!(kept_by(&pressed(save), words), Keep::Save);
        assert_eq!(kept_by(&pressed(forget), words), Keep::Discard);
        // A question without that button.
        assert_eq!(kept_by(&pressed("Annuler"), (save, None)), Keep::Stay);
        assert_eq!(kept_by(&pressed("Annuler"), words), Keep::Stay);
        assert_eq!(kept_by(&MessageDialogResult::Cancel, words), Keep::Stay);
    }

    /// What an AI asks is done only by a button that accepts: the box closed by other means, its
    /// first button, or the word of an accord that was not offered refuse.
    #[test]
    fn only_a_button_that_accepts_accepts() {
        let (accept, session) = ("Accepter", "Accepter pour cette session");
        let pressed = |text: &str| MessageDialogResult::Custom(text.to_owned());
        let offered = (accept, Some(session));
        assert_eq!(answered_by(&pressed(accept), offered), Answer::Accept);
        assert_eq!(
            answered_by(&pressed(session), offered),
            Answer::AcceptSession
        );
        for other in [pressed("Refuser"), MessageDialogResult::Cancel] {
            assert_eq!(answered_by(&other, offered), Answer::Refuse);
        }
        assert_eq!(
            answered_by(&pressed(session), (accept, None)),
            Answer::Refuse
        );
    }

    #[test]
    fn an_answer_given_is_read_at_once() {
        let mut pending = Pending(Box::pin(async { 7 }));
        assert_eq!(pending.answer(), Some(7));
    }
}
