//! What the editor asks the system to show (DEC-275, line 1): a question to confirm or cancel is
//! an alert of the system, attached to the window that asks (a sheet, on macOS); a file or a
//! folder to open is the system's box. Each is asked at once and answers later: nothing waits for it, the images
//! go on, the loop reads the answer at each of its turns ([`Pending::answer`]). While a question
//! is open, the system keeps the input of the window it is attached to.
//!
//! The boxes are those of the module `system_ui`, which a game shows too: only what the editor asks
//! is written here. One shows at a time, whoever asked it ([`t3dd_system_ui::ProgramBoxes`]).
//!
//! The rule of the maintainer: Enter never approves what loses work. The module refuses an alert whose
//! button of Enter does.

use std::path::{Path, PathBuf};

use t3dd_controls::widgets::DialogWords;
use t3dd_system_ui::{
    AlertButton, AlertLevel, AlertRequest, AlertRole, AlertState, FileDialogKind,
    FileDialogRequest, FileDialogState,
};

use crate::desk::SystemWindow;
use crate::settings::OpenSecond;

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

/// An answer the system will give. Dropped before it, its box leaves the screen.
pub(crate) struct Pending<T>(Box<dyn FnMut() -> Option<T>>);

impl<T> std::fmt::Debug for Pending<T> {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("Pending")
    }
}

impl<T> Pending<T> {
    /// The answer, once the system gave it; else `None`, and it is read again at the next turn
    /// (the system's click on the alert wakes the loop: nothing is read in a loop meanwhile).
    pub(crate) fn answer(&mut self) -> Option<T> {
        (self.0)()
    }
}

/// What takes a box off the screen as it is let go: nothing for one answered.
struct TakenAway<F: Fn()>(F);

impl<F: Fn()> Drop for TakenAway<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// An answer given at once, without the system: what the self-test answers for the person, who
/// cannot press a box of the system.
#[cfg(feature = "self-test")]
pub(crate) fn answered_now<T: 'static>(answer: T) -> Pending<T> {
    let mut answer = Some(answer);
    Pending(Box::new(move || answer.take()))
}

/// A question the system does not show: the self-test puts its answer ([`answered_now`]) in its
/// place.
#[cfg(feature = "self-test")]
pub(crate) fn unanswered<T>() -> Pending<T> {
    Pending(Box::new(|| None))
}

/// A button of an alert, which says `words` and does as `role` says; the one of Enter when `enter`.
fn button(words: &str, role: AlertRole, enter: bool) -> AlertButton {
    AlertButton {
        words: words.to_owned(),
        role,
        enter,
    }
}

/// The alert of `title` and `message`, its buttons `answers`, each with the answer it gives. A person
/// alone answers it.
fn alert_of<T>(
    (title, message): (&str, &str),
    answers: Vec<(AlertButton, T)>,
) -> (AlertRequest, Vec<T>) {
    let (buttons, answers) = answers.into_iter().unzip();
    let alert = AlertRequest {
        parent: None,
        level: AlertLevel::Warning,
        title: title.to_owned(),
        message: message.to_owned(),
        buttons,
        person_only: true,
    };
    (alert, answers)
}

/// Shows `alert` over `parent`, answered by the one of `answers` at the place of the button pressed; by
/// that of the button that loses nothing when it is closed by other means, or cannot show.
fn shown<T: Copy + 'static>(asked: (AlertRequest, Vec<T>), parent: &SystemWindow) -> Pending<T> {
    let safe = asked.0.safe_button();
    shown_or(asked, parent, safe)
}

/// As [`shown`], answered by the button `unshown` where the system cannot show it.
fn shown_or<T: Copy + 'static>(
    (alert, answers): (AlertRequest, Vec<T>),
    parent: &SystemWindow,
    unshown: u32,
) -> Pending<T> {
    let (desk, window) = parent.asks_boxes();
    let safe = alert.safe_button();
    let answer = move |button: u32| {
        let place = usize::try_from(button).unwrap_or(usize::MAX);
        answers.get(place).copied()
    };
    let asked = desk.boxes().open_alert(window, alert);
    let request = match asked {
        Ok(request) => request,
        Err(refused) => {
            t3dd_base::say_error!("t3dd-editor: an alert does not show: {refused}");
            return Pending(Box::new(move || answer(unshown)));
        }
    };
    let boxes = desk.clone();
    let taken = TakenAway(move || boxes.boxes().close_alert(request));
    Pending(Box::new(move || {
        let _shown = &taken;
        pressed(desk.boxes().alert(request), safe, unshown).and_then(&answer)
    }))
}

/// The button an alert in `state` answers by, none yet while it waits: `unshown` where the system shows
/// none, `safe` once its answer is forgotten.
fn pressed(state: Option<AlertState>, safe: u32, unshown: u32) -> Option<u32> {
    match state {
        Some(AlertState::Answered(given)) => Some(given.button),
        Some(AlertState::Asked | AlertState::Open) => None,
        Some(AlertState::Absent) => Some(unshown),
        None => Some(safe),
    }
}

/// The alert of `question`: its first button, the one Enter plays, keeps; its second acts.
fn question_alert(question: &Question) -> (AlertRequest, Vec<bool>) {
    alert_of(
        (&question.title, &question.message),
        vec![
            (button(question.cancel, AlertRole::Cancel, true), false),
            (
                button(question.confirm, AlertRole::Destructive, false),
                true,
            ),
        ],
    )
}

/// Shows `question` as an alert of the system attached to `parent`. Answers `true` when the button
/// that acts was pressed.
pub(crate) fn alert(question: &Question, parent: &SystemWindow) -> Pending<bool> {
    shown(question_alert(question), parent)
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
    /// Whether the second loses work.
    pub(crate) discard_loses: bool,
    pub(crate) stay: &'static str,
}

/// Asks `title` and `message` over `parent`, three ways out: the first button, the one Enter plays,
/// loses nothing; the second loses work when `loses`; closed by other means, the last one, which does
/// nothing.
pub(crate) fn choose(
    (title, message): (String, String),
    [save, discard, stay]: [&'static str; KEEPS],
    discard_loses: bool,
    parent: &SystemWindow,
) -> Pending<Keep> {
    let question = SaveQuestion {
        title,
        message,
        save,
        discard: Some(discard),
        discard_loses,
        stay,
    };
    save_alert(&question, parent)
}

/// As [`choose`], losing nothing; none where the system shows no such question, so that who asks does
/// what is safe, and says it.
pub(crate) fn choose_if_shown(
    (title, message): (String, String),
    [save, discard, stay]: [&'static str; KEEPS],
    parent: &SystemWindow,
) -> Pending<Option<Keep>> {
    let question = SaveQuestion {
        title,
        message,
        save,
        discard: Some(discard),
        discard_loses: false,
        stay,
    };
    let (asked, unshown) = saying_unshown(save_question_alert(&question));
    shown_or(asked, parent, unshown)
}

/// The alert `asked`, its answers said given; and the place past its buttons, answered by none.
fn saying_unshown<T>((alert, answers): (AlertRequest, Vec<T>)) -> (Alert<Option<T>>, u32) {
    let unshown = u32::try_from(answers.len()).unwrap_or(u32::MAX);
    let answers = answers.into_iter().map(Some).chain([None]).collect();
    ((alert, answers), unshown)
}

/// An alert, with the answer of each of its buttons.
type Alert<T> = (AlertRequest, Vec<T>);

/// Fixed (structure): the ways out of a question that keeps, does without, or stays ([`Keep`]).
const KEEPS: usize = 3;

/// Fixed (structure): the ways out of the question of where another project opens.
const PLACES: usize = 4;

/// Where a person chose to open another project; nowhere when they gave it up.
pub(crate) type PlaceChosen = Option<OpenSecond>;

/// The alert that asks `title` and `message`: where another project opens, by the words `tab`, `window`
/// and `replace` of its first three buttons. Enter plays the first, which closes nothing; the last one,
/// and closed by other means, it opens nowhere.
fn place_alert(
    said: (&str, &str),
    [tab, window, replace, nowhere]: [&str; PLACES],
) -> (AlertRequest, Vec<PlaceChosen>) {
    let place = |words, enter, place| (button(words, AlertRole::Action, enter), Some(place));
    alert_of(
        said,
        vec![
            place(tab, true, OpenSecond::Tab),
            place(window, false, OpenSecond::Window),
            place(replace, false, OpenSecond::Replace),
            (button(nowhere, AlertRole::Cancel, false), None),
        ],
    )
}

/// Asks where another project opens, over `parent` ([`place_alert`]). Where the system shows no such
/// question, it opens by the button of Enter, in a tab: a project asked for never stays closed without a
/// word, and a tab closes nothing.
pub(crate) fn place(
    said: (&str, &str),
    words: [&str; PLACES],
    parent: &SystemWindow,
) -> Pending<PlaceChosen> {
    let asked = place_alert(said, words);
    let enter = asked.0.enter_button();
    shown_or(asked, parent, enter)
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

/// The alert of what an AI asks: its first button, the one Enter plays, refuses; closed by other
/// means, it refuses too.
fn accord_alert(question: &AnswerQuestion) -> (AlertRequest, Vec<Answer>) {
    let mut answers = vec![
        (
            button(question.refuse, AlertRole::Cancel, true),
            Answer::Refuse,
        ),
        (
            button(question.accept, AlertRole::Action, false),
            Answer::Accept,
        ),
    ];
    if let Some(session) = question.session {
        answers.push((
            button(session, AlertRole::Action, false),
            Answer::AcceptSession,
        ));
    }
    alert_of((&question.title, &question.message), answers)
}

/// Shows `question` as an alert of the system attached to `parent`.
pub(crate) fn answer_alert(question: &AnswerQuestion, parent: &SystemWindow) -> Pending<Answer> {
    shown(accord_alert(question), parent)
}

/// Shows a notice of `title` and `message` as an alert of the system attached to `parent`, its one
/// button said `close`: read, it answers nothing.
pub(crate) fn notice(said: (&str, &str), close: &str, parent: &SystemWindow) -> Pending<()> {
    let read = vec![(button(close, AlertRole::Action, true), ())];
    shown(alert_of(said, read), parent)
}

/// The alert of `question`, its three buttons in the order the systems give them (Save, Don't Save,
/// Cancel): the first, the one Enter plays, saves and loses nothing; closed by other means, it stays.
fn save_question_alert(question: &SaveQuestion) -> (AlertRequest, Vec<Keep>) {
    let role = if question.discard_loses {
        AlertRole::Destructive
    } else {
        AlertRole::Action
    };
    let save = button(question.save, AlertRole::Action, true);
    let discard = question
        .discard
        .map(|words| (button(words, role, false), Keep::Discard));
    let stay = button(question.stay, AlertRole::Cancel, false);
    let answers = std::iter::once((save, Keep::Save))
        .chain(discard)
        .chain(std::iter::once((stay, Keep::Stay)));
    alert_of((&question.title, &question.message), answers.collect())
}

/// Shows `question` as an alert of the system attached to `parent`.
pub(crate) fn save_alert(question: &SaveQuestion, parent: &SystemWindow) -> Pending<Keep> {
    shown(save_question_alert(question), parent)
}

/// Shows the box of files `dialog` attached to `parent`: the one function every one passes through.
/// Answers the paths chosen, or `None` when it was cancelled or cannot show.
fn chosen(parent: &SystemWindow, dialog: FileDialogRequest) -> Pending<Option<Vec<PathBuf>>> {
    let (desk, window) = parent.asks_boxes();
    let asked = desk.boxes().open_file_dialog(window, dialog);
    let request = match asked {
        Ok(request) => request,
        Err(refused) => {
            t3dd_base::say_error!("t3dd-editor: a box of files does not show: {refused}");
            return Pending(Box::new(|| Some(None)));
        }
    };
    let boxes = desk.clone();
    let taken = TakenAway(move || boxes.boxes().close_file_dialog(request));
    Pending(Box::new(move || {
        let _shown = &taken;
        match desk.boxes().file_dialog(request) {
            Some(FileDialogState::Answered(given)) => {
                Some((!given.cancelled()).then_some(given.paths))
            }
            Some(FileDialogState::Asked | FileDialogState::Open) => None,
            None => Some(None),
        }
    }))
}

/// As [`chosen`], for a box that chooses one path.
fn chosen_one(parent: &SystemWindow, dialog: FileDialogRequest) -> Pending<Option<PathBuf>> {
    let mut shown = chosen(parent, dialog);
    Pending(Box::new(move || {
        let paths = shown.answer()?;
        Some(paths.and_then(|paths| paths.into_iter().next()))
    }))
}

/// The box that names the file a scene is saved to, titled `title`, open on `folder` with `name`
/// written, what no name of a file holds replaced.
fn save_dialog(title: &str, (folder, name): (&Path, &str)) -> FileDialogRequest {
    let kept = |one: char| {
        if one.is_control() || matches!(one, '/' | '\\') {
            '-'
        } else {
            one
        }
    };
    FileDialogRequest {
        kind: FileDialogKind::Save,
        title: title.to_owned(),
        // The scene of example has no folder: the system opens on the last one used.
        start_dir: folder.is_absolute().then(|| folder.to_path_buf()),
        name: name.chars().map(kept).collect(),
        ..FileDialogRequest::default()
    }
}

/// Shows the system's box to name the file a scene is saved to, attached to `parent`
/// ([`save_dialog`]). Answers the path chosen, or `None` when it was cancelled.
pub(crate) fn save_file(
    parent: &SystemWindow,
    title: &str,
    first: (&Path, &str),
) -> Pending<Option<PathBuf>> {
    chosen_one(parent, save_dialog(title, first))
}

/// Shows the system's box to open files, one or several, attached to `parent`, titled `title`.
/// Answers the paths chosen, or `None` when it was cancelled.
pub(crate) fn files(parent: &SystemWindow, title: &str) -> Pending<Option<Vec<PathBuf>>> {
    let dialog = FileDialogRequest {
        many: true,
        title: title.to_owned(),
        ..FileDialogRequest::default()
    };
    chosen(parent, dialog)
}

/// Shows the system's box to open one file, attached to `parent`, titled `title`. Answers the path
/// chosen, or `None` when it was cancelled.
pub(crate) fn file(parent: &SystemWindow, title: &str) -> Pending<Option<PathBuf>> {
    let dialog = FileDialogRequest {
        title: title.to_owned(),
        ..FileDialogRequest::default()
    };
    chosen_one(parent, dialog)
}

/// Shows the system's box to choose a folder, attached to `parent`, titled `title`: the folder
/// of a project to open. Answers the folder chosen, or `None` when it was cancelled.
pub(crate) fn folder(parent: &SystemWindow, title: &str) -> Pending<Option<PathBuf>> {
    let dialog = FileDialogRequest {
        kind: FileDialogKind::Folder,
        title: title.to_owned(),
        ..FileDialogRequest::default()
    };
    chosen_one(parent, dialog)
}

#[cfg(test)]
mod tests {
    use t3dd_platform::conformance::{NativeLog, ReferenceNatives, one_display};

    use super::*;
    use crate::desk::Desk;

    fn question() -> Question {
        Question {
            title: "Apply?".to_owned(),
            message: String::new(),
            confirm: "Discard",
            cancel: "Cancel",
        }
    }

    /// What the button at each place answers, the one Enter presses, and the one an alert closed by
    /// other means answers.
    fn read<T: Copy>((alert, answers): &(AlertRequest, Vec<T>)) -> (Vec<T>, T, T) {
        let at = |place: u32| answers[usize::try_from(place).unwrap_or(usize::MAX)];
        assert_eq!(alert.buttons.len(), answers.len());
        assert!(alert.person_only);
        (
            answers.clone(),
            at(alert.enter_button()),
            at(alert.safe_button()),
        )
    }

    /// Enter and an alert closed by other means never lose work, nor accept what an AI asks. Fault this
    /// test is made to see: the button that acts said the safe one.
    #[test]
    fn enter_and_a_box_closed_lose_nothing() {
        let asked = question_alert(&question());
        assert_eq!(read(&asked), (vec![false, true], false, false));

        let mut save = SaveQuestion {
            title: "Close?".to_owned(),
            message: String::new(),
            save: "Save",
            discard: Some("Don't save"),
            discard_loses: true,
            stay: "Cancel",
        };
        let all = vec![Keep::Save, Keep::Discard, Keep::Stay];
        let asked = save_question_alert(&save);
        assert_eq!(read(&asked), (all, Keep::Save, Keep::Stay));
        assert_eq!(asked.0.buttons[1].role, AlertRole::Destructive);
        save.discard_loses = false;
        let asked = save_question_alert(&save);
        assert_eq!(asked.0.buttons[1].role, AlertRole::Action);
        save.discard = None;
        let asked = save_question_alert(&save);
        assert_eq!(
            read(&asked),
            (vec![Keep::Save, Keep::Stay], Keep::Save, Keep::Stay)
        );

        let mut accord = AnswerQuestion {
            title: "An AI wants to…".to_owned(),
            message: String::new(),
            refuse: "Refuse",
            accept: "Accept",
            session: Some("Accept for this session"),
        };
        let all = vec![Answer::Refuse, Answer::Accept, Answer::AcceptSession];
        let asked = accord_alert(&accord);
        assert_eq!(read(&asked), (all, Answer::Refuse, Answer::Refuse));
        accord.session = None;
        let asked = accord_alert(&accord);
        let both = vec![Answer::Refuse, Answer::Accept];
        assert_eq!(read(&asked), (both, Answer::Refuse, Answer::Refuse));
    }

    /// Another project opens in a tab, in a window or in place of the one shown, each offered by the
    /// question; Enter closes nothing, and the question closed by other means opens nothing. The system
    /// takes it. Fault this test is made to see: the place of the one shown left to the settings alone.
    #[test]
    fn the_question_of_another_project_offers_every_place() {
        let asked = place_alert(
            ("Where?", ""),
            ["In a tab", "In a window", "Replace", "Cancel"],
        );
        let (tab, window) = (Some(OpenSecond::Tab), Some(OpenSecond::Window));
        let every = vec![tab, window, Some(OpenSecond::Replace), None];
        assert_eq!(read(&asked), (every, tab, None));
        let desk = Desk::default();
        let mut natives = ReferenceNatives::new(NativeLog::default(), vec![one_display()]);
        let window = crate::desk::tests::window(&desk, &mut natives);
        let mut shown = shown(asked, &window);
        assert_eq!(shown.answer(), None, "asked, not refused");
    }

    /// Where the system shows no question of a person, another project opens in a tab; any other question
    /// keeps what it asks about. Fault this test is made to see: the button that gives up played for the
    /// place too → the project asked for does not open, and nothing says it.
    #[test]
    fn another_project_opens_in_a_tab_where_no_question_shows() {
        let (place, places) = place_alert(("Where?", ""), ["Tab", "Window", "Replace", "Cancel"]);
        let (safe, enter) = (place.safe_button(), place.enter_button());
        let at = |state| {
            let button = pressed(state, safe, enter)?;
            places.get(usize::try_from(button).ok()?).copied()
        };
        assert_eq!(at(Some(AlertState::Open)), None, "it waits");
        assert_eq!(
            at(Some(AlertState::Absent)),
            Some(Some(OpenSecond::Tab)),
            "the system shows none"
        );
        assert_eq!(at(None), Some(None), "its answer is forgotten");
    }

    /// Who asks is told where the system shows no question, apart from every button. Fault this test is
    /// made to see: the button that keeps played there → a file asked for does not open, and nothing
    /// says why.
    #[test]
    fn a_question_the_system_does_not_show_says_so() {
        let question = SaveQuestion {
            title: "Outside".to_owned(),
            message: String::new(),
            save: "Alone",
            discard: Some("Its folder"),
            discard_loses: false,
            stay: "Cancel",
        };
        let ((alert, answers), unshown) = saying_unshown(save_question_alert(&question));
        let safe = alert.safe_button();
        let at = |state| {
            let button = pressed(state, safe, unshown)?;
            answers.get(usize::try_from(button).ok()?).copied()
        };
        assert_eq!(at(Some(AlertState::Open)), None, "it waits");
        assert_eq!(at(Some(AlertState::Absent)), Some(None), "shown nowhere");
        assert_eq!(at(None), Some(Some(Keep::Stay)), "its answer is forgotten");
        assert_eq!(answers.len(), alert.buttons.len() + 1);
    }

    /// An alert never holds the loop: reading its answer while none is given returns at once, turn after
    /// turn. Its window gone, it answers what loses nothing.
    #[test]
    fn images_go_on_while_an_alert_is_open_and_its_window_gone_it_keeps() {
        let desk = Desk::default();
        let mut natives = ReferenceNatives::new(NativeLog::default(), vec![one_display()]);
        let window = crate::desk::tests::window(&desk, &mut natives);
        let mut pending = alert(&question(), &window);
        for _ in 0..1_000 {
            assert_eq!(pending.answer(), None, "no answer yet: the turn goes on");
        }
        assert!(desk.boxes().waits());
        drop(window);
        desk.apply(&mut natives);
        desk.serve_boxes(&mut natives, None);
        assert_eq!(pending.answer(), Some(false), "read at the next turn");
    }

    /// A box nobody waits for any more leaves the screen. Fault this test is made to see: it stays, and
    /// no other shows after it.
    #[test]
    fn a_question_let_go_takes_its_box_away() {
        let desk = Desk::default();
        let mut natives = ReferenceNatives::new(NativeLog::default(), vec![one_display()]);
        let window = crate::desk::tests::window(&desk, &mut natives);
        let asked = alert(&question(), &window);
        let files = files(&window, "Open");
        assert!(desk.boxes().waits());
        drop((asked, files));
        assert!(!desk.boxes().waits());
    }

    /// The name of a scene always makes the first name of a file, and a scene without a folder a box all
    /// the same.
    #[test]
    fn the_box_to_save_takes_any_name() {
        let desk = Desk::default();
        let mut natives = ReferenceNatives::new(NativeLog::default(), vec![one_display()]);
        let window = crate::desk::tests::window(&desk, &mut natives);
        let dialog = save_dialog("Save as", (Path::new(""), "Level 1/2\\a\n.scene"));
        assert_eq!(dialog.name, "Level 1-2-a-.scene");
        assert_eq!(dialog.start_dir, None);
        let mut shown = save_file(&window, "Save as", (Path::new("/tmp"), "a/b.scene"));
        assert_eq!(shown.answer(), None, "asked, not refused");
    }
}
