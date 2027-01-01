//! What the editor says of the change of its project
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md):
//! where it is, from the folder asked to the engine that serves it, or why it did not come to its
//! end. The state alone, read by the status bar, the view and `editor.project.get_change`; the
//! window plays the change ([`crate::app`]).

use t3dd_base::{BuiltDetail, ErrorMessage, NoNames};
use t3dd_command::{StoragePath, StorageRoot};
use t3dd_project_settings::{NewProject, VcsSettings};

use crate::engine_host::NotStarted;
use crate::history::Point;
use crate::labels::{self, Label, Language};

/// Where a change of project is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ChangeStep {
    /// None is under way: the last one, if any, came to its end.
    #[default]
    Ready,
    /// The folder of the project is read, the engine of the one before still serving.
    Reading,
    /// The engine of the project before stops.
    Stopping,
    /// The engine of the project starts.
    Starting,
    /// The project did not open.
    Failed,
    /// The project open is asked to close, its engine still serving.
    Closing,
    /// No project is open: the window of the projects shows.
    Closed,
}

impl ChangeStep {
    /// Its name, as `editor.project.get_change` says it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Reading => "reading",
            Self::Stopping => "stopping",
            Self::Starting => "starting",
            Self::Failed => "failed",
            Self::Closing => "closing",
            Self::Closed => "closed",
        }
    }

    /// Whether a change is under way: another is refused.
    pub(crate) fn under_way(self) -> bool {
        matches!(
            self,
            Self::Reading | Self::Stopping | Self::Starting | Self::Closing
        )
    }

    /// What the status bar says while a change is under way: from the reading of the folder on, the
    /// view still the one of the project before.
    pub(crate) fn task(self) -> Option<Label> {
        match self {
            Self::Reading => Some(Label::ProjectStarting),
            step => step.said(),
        }
    }

    /// What the view says while no engine draws the scene for a change; nothing at any other step.
    pub(crate) fn said(self) -> Option<Label> {
        match self {
            Self::Stopping => Some(Label::ProjectStopping),
            Self::Starting => Some(Label::ProjectStarting),
            Self::Ready | Self::Reading | Self::Failed | Self::Closing | Self::Closed => None,
        }
    }
}

/// Fixed (format): what a change waits for, in `waits_for` of `editor.project.get_change`: nothing.
pub(crate) const NOTHING: &str = "";
/// Fixed (format): a box or a question of the system the person has not answered yet.
pub(crate) const A_BOX: &str = "box";
/// Fixed (format): a world being made, or a scene being read.
pub(crate) const A_WORLD: &str = "world";

/// The file of the project whose fault kept it from opening, as the engine refused it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct FaultyFile {
    /// Its whole path.
    pub(crate) path: String,
    /// The line and the column of the fault, from 1; zeros when it could not be read at all.
    pub(crate) line: u32,
    pub(crate) column: u32,
    /// The fault alone.
    fault: String,
    /// Whether a newer editor wrote it: nothing to correct.
    newer: bool,
}

/// The change of project asked last.
#[derive(Debug, Default)]
pub(crate) struct ProjectChange {
    step: ChangeStep,
    /// The folder asked.
    project: String,
    /// The folder of the project whose engine served last: where the editor goes back to.
    served: String,
    /// Why it failed.
    error: NotStarted,
    /// Whether no engine serves the editor: the same project asked again starts one.
    no_engine: bool,
    /// How many were asked since the launch: what tells one from another, the numbers of the calls
    /// starting again with each engine.
    asked: u64,
    /// What holds it while the folder is read already, as `editor.project.get_change` says it.
    waits_for: &'static str,
    /// The number of the call that asked it; zero for the project of the launch.
    invocation: u64,
    /// The state of the scene the call admitted: changes made after it are asked about.
    admitted: Option<Point>,
    /// Whether no project is open: closed, until the engine of another serves.
    closed: bool,
    /// Whether the project asked opens in an editor of its own: this one stays as it is.
    apart: bool,
}

/// A project to make on the disk before its folder is read, prepared for git as `git` says when
/// given.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ToMake {
    pub(crate) project: NewProject,
    pub(crate) git: Option<VcsSettings>,
}

impl ToMake {
    /// Whether its folder is `folder`.
    pub(crate) fn is_at(&self, folder: &str) -> bool {
        self.project.folder() == std::path::Path::new(folder)
    }

    /// Makes it, whole or not at all, off the images.
    pub(crate) fn make(&self) -> Result<(), t3dd_base::EngineError> {
        let made = self.project.create(self.git.as_ref());
        made.map(|_| ()).map_err(|refused| refused.error())
    }
}

impl ProjectChange {
    /// The engine of `project` serves the editor, or none does (`no_engine`).
    pub(crate) fn serves(&mut self, project: String, no_engine: bool) {
        *self = Self {
            project: project.clone(),
            served: project,
            no_engine,
            invocation: self.invocation,
            asked: self.asked,
            ..Self::default()
        };
    }

    /// The project of `folder` is asked by the call `invocation`, the scene standing at `admitted`.
    pub(crate) fn ask(&mut self, folder: String, admitted: Point, invocation: u64) {
        self.invocation = invocation;
        self.asked += 1;
        self.waits_for = NOTHING;
        self.step = ChangeStep::Reading;
        self.project = folder;
        self.error = NotStarted::default();
        self.admitted = Some(admitted);
        self.apart = false;
    }

    /// The project of `folder` is asked by the call `invocation`, to open in an editor of its own.
    pub(crate) fn ask_apart(&mut self, folder: String, admitted: Point, invocation: u64) {
        self.ask(folder, admitted, invocation);
        self.apart = true;
    }

    /// Whether the folder `folder`, read, opens in an editor of its own.
    pub(crate) fn opens_apart(&self, folder: &str) -> bool {
        self.apart && self.reads(folder)
    }

    /// The project asked opens in an editor of its own: nothing changed here.
    pub(crate) fn opened_apart(&mut self) {
        self.give_up_close();
        if self.closed {
            self.step = ChangeStep::Closed;
        }
    }

    /// The project open is asked to close by the call `invocation`, the scene standing at
    /// `admitted`.
    pub(crate) fn ask_close(&mut self, admitted: Point, invocation: u64) {
        let open = std::mem::take(&mut self.project);
        self.ask(open, admitted, invocation);
        self.step = ChangeStep::Closing;
    }

    /// The close asked is given up: the project stays open.
    pub(crate) fn give_up_close(&mut self) {
        self.step = ChangeStep::Ready;
        self.waits_for = NOTHING;
        self.project.clone_from(&self.served);
    }

    /// No project is open any more, no engine serves the editor.
    pub(crate) fn close(&mut self) {
        self.goes_on(ChangeStep::Closed);
        self.closed = true;
    }

    /// Whether no project is open: what edits a project has nothing to act on.
    pub(crate) fn closed(&self) -> bool {
        self.closed
    }

    /// The change goes on to `step`, no engine serving the editor.
    pub(crate) fn goes_on(&mut self, step: ChangeStep) {
        self.step = step;
        self.no_engine = true;
        self.waits_for = NOTHING;
    }

    /// The change ends without its project, for `why`.
    pub(crate) fn fail(&mut self, why: NotStarted) {
        self.step = ChangeStep::Failed;
        self.waits_for = NOTHING;
        self.error = why;
    }

    /// The project of the launch did not open, for `why`, no engine serving the editor: `before`, the
    /// one opened last before it, empty when none is known, is where the editor goes back to.
    pub(crate) fn fail_at_launch(&mut self, project: String, before: String, why: NotStarted) {
        self.serves(project, true);
        self.served = before;
        self.fail(why);
    }

    /// Whether the folder `folder`, read, is the one this change waits for: a folder read again
    /// before it was asked is not.
    pub(crate) fn reads(&self, folder: &str) -> bool {
        self.step == ChangeStep::Reading && self.project == folder
    }

    /// The engine stopped by itself.
    pub(crate) fn engine_stopped(&mut self) {
        self.no_engine = true;
    }

    pub(crate) fn step(&self) -> ChangeStep {
        self.step
    }

    pub(crate) fn project(&self) -> &str {
        &self.project
    }

    /// The folder of the project whose engine served last.
    pub(crate) fn served(&self) -> &str {
        &self.served
    }

    pub(crate) fn error(&self) -> &str {
        &self.error.text
    }

    /// The code of the refusal of the engine; empty when it gave none.
    pub(crate) fn error_code(&self) -> &str {
        let refused = self.error.refused.as_ref();
        refused.map_or("", |refused| refused.code.as_str())
    }

    /// What the engine says to do about its refusal; empty when it gave none.
    pub(crate) fn remedy(&self) -> String {
        let mut said = String::new();
        if let Some(refused) = &self.error.refused {
            // Writing into a `String` cannot fail.
            let _written = refused.message.write_hint(&NoNames, &mut said);
        }
        said
    }

    /// The file whose fault kept the project from opening, when that is why.
    pub(crate) fn faulty_file(&self) -> Option<FaultyFile> {
        faulty_file(&self.error, &self.project)
    }

    /// Why it failed, as the person reads it in `language` ([`said`]).
    pub(crate) fn error_said(&self, language: Language) -> String {
        said(&self.error, &self.project, language)
    }

    /// Which one it is among those asked since the launch.
    pub(crate) fn asked(&self) -> u64 {
        self.asked
    }

    /// The folder read, the change waits for `what` ([`NOTHING`], [`A_BOX`], [`A_WORLD`]).
    pub(crate) fn wait_for(&mut self, what: &'static str) {
        self.waits_for = what;
    }

    pub(crate) fn waits_for(&self) -> &'static str {
        self.waits_for
    }

    /// The number of the call that asked it.
    pub(crate) fn invocation(&self) -> u64 {
        self.invocation
    }

    pub(crate) fn no_engine(&self) -> bool {
        self.no_engine
    }

    /// Whether the scene at `point`, with changes not saved or not, may close: nothing is lost that
    /// the call did not admit.
    pub(crate) fn admits(&self, unsaved: bool, point: Point) -> bool {
        !unsaved || self.admitted == Some(point)
    }
}

/// The file, or the folder, whose fault kept the project of the folder `project` from opening, when
/// `why` names one.
fn faulty_file(why: &NotStarted, project: &str) -> Option<FaultyFile> {
    let refused = why.refused.as_ref()?;
    let ErrorMessage::Built(built) = &refused.message else {
        return None;
    };
    let mut file = None;
    let mut rest = FaultyFile::default();
    for (name, detail) in &built.details {
        match (*name, detail) {
            (t3dd_engine::FILE_DETAIL, BuiltDetail::Text(path)) => file = Some(path),
            (t3dd_engine::FAULT_DETAIL, BuiltDetail::Text(fault)) => {
                rest.fault.clone_from(fault);
            }
            (t3dd_engine::NEWER_DETAIL, BuiltDetail::Bool(newer)) => rest.newer = *newer,
            (t3dd_engine::LINE_DETAIL, BuiltDetail::Unsigned(line)) => {
                rest.line = u32::try_from(*line).unwrap_or(u32::MAX);
            }
            (t3dd_engine::COLUMN_DETAIL, BuiltDetail::Unsigned(column)) => {
                rest.column = u32::try_from(*column).unwrap_or(u32::MAX);
            }
            _ => {}
        }
    }
    let file = file?;
    rest.path = match StoragePath::parse(file) {
        Some(path) if path.root == StorageRoot::Project => {
            // Its parts one by one, so that each system writes them its own way.
            let mut inside = std::path::PathBuf::from(project);
            inside.extend(path.relative.split('/'));
            inside.display().to_string()
        }
        _ => file.clone(),
    };
    Some(rest)
}

/// `why` the project of the folder `project` did not open, as the person reads it in `language`: the
/// file to correct and the place of its fault, or what cannot be read, when that is why.
pub(crate) fn said(why: &NotStarted, project: &str, language: Language) -> String {
    let filled = |label: Label, words: &[&str]| labels::filled(label.text(language), words);
    match faulty_file(why, project) {
        Some(file) if file.newer => filled(Label::ProjectFileNewer, &[&file.path]),
        Some(file) if file.line > 0 => {
            let (line, column) = (file.line.to_string(), file.column.to_string());
            let words = [file.path.as_str(), &line, &column, &file.fault];
            filled(Label::ProjectFileFaulty, &words)
        }
        Some(file) => filled(Label::ProjectFileUnread, &[&file.path, &file.fault]),
        None => match why
            .refused
            .as_ref()
            .and_then(|refused| not_made(refused.code))
        {
            Some(label) => label.text(language).to_owned(),
            None => why.text.clone(),
        },
    }
}

/// What the person reads of a project that was not made, refused with `code`; none for the refusal
/// of anything else, or one whose own words say more.
pub(crate) fn not_made(code: t3dd_base::ErrorCode) -> Option<Label> {
    let ours = t3dd_project_settings::codes::LIST.number_of(code) != 0;
    ours.then(|| crate::command::refusal_label(code)).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::History;

    /// A project closed leaves none open until the engine of another serves, a failure between the two
    /// comprised; a close given up leaves it open. Faults posed: a failure that forgets the project
    /// closed → commands play on a project that is not there; a close given up under way → nothing
    /// opens any more.
    #[test]
    fn a_project_closed_leaves_none_open_until_another_serves() {
        let point = History::new(1).point();
        let mut change = ProjectChange::default();
        change.serves("/one".to_owned(), false);
        change.ask_close(point, 1);
        assert_eq!(change.step().name(), "closing");
        assert!(change.step().under_way() && !change.closed());
        change.give_up_close();
        assert!(!change.step().under_way() && !change.no_engine());
        assert_eq!(change.project(), "/one");
        change.ask_close(point, 2);
        change.close();
        assert_eq!(change.step().name(), "closed");
        assert!(change.closed() && change.no_engine() && !change.step().under_way());
        change.ask("/two".to_owned(), point, 3);
        change.fail("the disk".to_owned().into());
        assert!(change.closed(), "still none");
        change.serves("/two".to_owned(), false);
        assert!(!change.closed());
    }

    /// A change goes from its call to the engine that serves, or fails and says why; another is
    /// refused meanwhile. Faults posed: a failure that keeps the step under way → no way to try
    /// again; the project served forgotten → nothing to go back to.
    #[test]
    fn a_change_says_where_it_is_and_what_it_goes_back_to() {
        let point = History::new(1).point();
        let mut change = ProjectChange::default();
        change.serves("/one".to_owned(), false);
        assert!(!change.step().under_way() && !change.no_engine());
        change.ask("/two".to_owned(), point, 7);
        assert_eq!(change.step().name(), "reading");
        assert!(change.step().said().is_none(), "the engine still draws");
        assert!(change.step().task().is_some(), "the status bar says it");
        for step in [ChangeStep::Stopping, ChangeStep::Starting] {
            change.goes_on(step);
            assert!(change.step().under_way() && change.no_engine());
            assert!(change.step().said().is_some(), "{step:?}");
        }
        change.fail("the disk".to_owned().into());
        assert!(!change.step().under_way(), "asked again");
        assert_eq!(
            (change.project(), change.served(), change.error()),
            ("/two", "/one", "the disk")
        );
        let asked = change.asked();
        change.wait_for(A_BOX);
        change.ask("/one".to_owned(), point, 7);
        assert_eq!(change.error(), "", "the error of before gone");
        assert_ne!(
            change.asked(),
            asked,
            "another, its call of the same number"
        );
        assert_eq!(change.waits_for(), NOTHING, "nothing holds the new one yet");
        change.serves("/one".to_owned(), false);
        assert_eq!(change.invocation(), 7, "its caller knows its end");
        assert_ne!(change.asked(), asked, "told from it once served too");
        assert_eq!(change.step(), ChangeStep::Ready);
    }

    /// The folder of the project open, read again, answers after another project was asked: it is not
    /// the one the change waits for, nor is any folder once the engine stops. Fault posed: any
    /// reading taken while a change is under way → the engine started again on the project before.
    #[test]
    fn a_folder_read_before_the_change_does_not_end_it() {
        let mut change = ProjectChange::default();
        change.serves("/one".to_owned(), false);
        change.ask("/two".to_owned(), History::new(1).point(), 1);
        assert!(!change.reads("/one"));
        assert!(change.reads("/two"));
        change.wait_for(A_WORLD);
        change.goes_on(ChangeStep::Stopping);
        assert!(!change.reads("/two"), "read already");
        assert_eq!(change.waits_for(), NOTHING, "nothing holds it any more");
    }

    /// A project made for an editor of its own leaves this one as it was, closed comprised. Fault posed:
    /// always ready after → commands play on a project that is not there.
    #[test]
    fn a_project_opened_apart_changes_nothing_here() {
        let point = History::new(1).point();
        let mut change = ProjectChange::default();
        change.serves("/one".to_owned(), false);
        change.ask_apart("/two".to_owned(), point, 4);
        assert!(change.opens_apart("/two") && change.step().under_way());
        change.opened_apart();
        assert_eq!(
            (change.project(), change.step()),
            ("/one", ChangeStep::Ready)
        );
        assert_eq!(change.invocation(), 4, "its caller knows its end");
        change.close();
        change.ask_apart("/two".to_owned(), point, 5);
        change.opened_apart();
        assert_eq!(change.step(), ChangeStep::Closed);
        change.ask("/two".to_owned(), point, 6);
        assert!(!change.opens_apart("/two"), "the next one opens here");
    }

    /// Changes made after the call admitted it are asked about, never lost. Fault posed: any point
    /// admitted once called → a change made while the folder is read lost.
    #[test]
    fn changes_made_after_the_call_are_not_admitted() {
        let mut history = History::new(1);
        let mut change = ProjectChange::default();
        change.ask("/two".to_owned(), history.point(), 1);
        assert!(change.admits(true, history.point()), "those it forgets");
        history.reset();
        let later = history.point();
        assert!(!change.admits(true, later));
        assert!(change.admits(false, later), "nothing to lose");
    }

    /// A project of the launch that did not open is a change that failed: its file is named whole, in
    /// the language of the person, and the editor goes back to the one opened before it.
    #[test]
    fn a_launch_that_failed_names_the_file_to_correct() {
        let mut details = vec![
            (
                t3dd_engine::FILE_DETAIL,
                BuiltDetail::Text("project:settings/project.toml".to_owned()),
            ),
            (
                t3dd_engine::FAULT_DETAIL,
                BuiltDetail::Text("key with no value".to_owned()),
            ),
            (t3dd_engine::LINE_DETAIL, BuiltDetail::Unsigned(3)),
            (t3dd_engine::COLUMN_DETAIL, BuiltDetail::Unsigned(6)),
        ];
        static HINT: t3dd_base::MessageTemplate =
            t3dd_base::MessageTemplate::checked("{what}", &["what"], Some("correct it"), None);
        let refused = t3dd_base::EngineError::built(
            t3dd_engine::FILE_REFUSED,
            &HINT,
            "refused".to_owned(),
            details.clone(),
        );
        let mut change = ProjectChange::default();
        change.fail_at_launch("one".to_owned(), "two".to_owned(), refused.into());
        assert_eq!(change.step(), ChangeStep::Failed);
        assert_eq!((change.project(), change.served()), ("one", "two"));
        assert!(change.no_engine());
        assert_eq!(change.error_code(), "engine.file_refused");
        assert_eq!(change.remedy(), "correct it");
        let file = std::path::Path::new("one")
            .join("settings")
            .join("project.toml");
        let file = file.display().to_string();
        for language in [Language::French, Language::English] {
            let said = change.error_said(language);
            for word in [&file, "3", "6", "key with no value"] {
                assert!(said.contains(word), "{said}");
            }
        }
        // Written by a newer editor, it is sound: nobody is told to correct it.
        details.push((t3dd_engine::NEWER_DETAIL, BuiltDetail::Bool(true)));
        let (code, text) = (t3dd_engine::FILE_REFUSED, "refused".to_owned());
        let newer = t3dd_base::EngineError::built(code, &HINT, text, details.clone());
        change.fail(newer.into());
        let said = change.error_said(Language::English);
        assert!(
            said.contains(&file) && said.contains("not damaged"),
            "{said}"
        );
        // Not read at all: the whole path and why, in the words of the language.
        details.truncate(1);
        details.push((
            t3dd_engine::FAULT_DETAIL,
            BuiltDetail::Text("permission denied".to_owned()),
        ));
        let (code, text) = (t3dd_engine::FILE_REFUSED, "refused".to_owned());
        let unread = t3dd_base::EngineError::built(code, &HINT, text, details);
        let folder = t3dd_engine::project_unreadable("two", "permission denied");
        for (why, path) in [(unread, file.as_str()), (folder, "two")] {
            change.fail(why.into());
            assert_eq!(
                change.faulty_file().map(|file| file.path),
                Some(path.to_owned())
            );
            for (language, words) in [
                (Language::French, "ne peut pas être lu"),
                (Language::English, "cannot be read"),
            ] {
                let said = change.error_said(language);
                for word in [path, "permission denied", words] {
                    assert!(said.contains(word), "{said}");
                }
                assert!(!said.contains("project:"), "{said}");
            }
        }
        change.ask("two".to_owned(), History::new(1).point(), 1);
        assert_eq!((change.error_code(), change.faulty_file()), ("", None));
    }
}
