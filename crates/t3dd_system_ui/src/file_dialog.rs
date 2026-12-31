//! The boxes of files of the system
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/406-fenetre-boites-de-fichiers/001-fenetre-boites-de-fichiers.md`):
//! a person chooses files to open, a file to save to, or a folder, in the box the system draws over a
//! window. Here are the request, its checks and its answers; the main thread shows it
//! (`shell::file_dialog`).
//!
//! The box only chooses: it reads and writes no file. No command chooses in it: a command reads the
//! answer or closes the box, which chooses nothing. A program that knows its path needs no box, and
//! gives the path to the command that opens or saves.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use t3dd_base::{EngineError, ErrorCode, ErrorMessage};
use t3dd_platform::WindowId;

use crate::asked::{AnswerOrigin, Asked, AskedShared, Kept};
use crate::codes;
use crate::state::SystemUi;

/// What a person chooses in a box of files.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FileDialogKind {
    /// A file that exists, or several.
    #[default]
    Open,
    /// The name and the place of a file to write. The system itself asks before the name of a file
    /// that exists is taken.
    Save,
    /// A folder.
    Folder,
}

impl FileDialogKind {
    /// Fixed (structure): every kind.
    pub const ALL: [Self; 3] = [Self::Open, Self::Save, Self::Folder];

    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Save => "save",
            Self::Folder => "folder",
        }
    }

    /// The kind its name in a command gives.
    pub(crate) fn of_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

/// A kind of files a person may choose.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct FileFilter {
    /// Its words, already in the language of the person. macOS shows none: it greys the other files.
    /// Linux and Windows list them, and the person takes one filter at a time.
    pub name: String,
    /// The ends of its files, without the point: `png`.
    pub extensions: Vec<String>,
}

/// A box of files to show.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct FileDialogRequest {
    /// The window it is attached to; none for the window in use, else that of the last alert
    /// that waits, else of the last box of files, else the first one a person sees.
    pub parent: Option<WindowId>,
    /// What is chosen.
    pub kind: FileDialogKind,
    /// Whether several files may be chosen; for `Open` alone.
    pub many: bool,
    /// What the choice is for, in a few words; empty, the system shows its own words alone.
    pub title: String,
    /// The files that may be chosen; none for every file. Not for `Folder`.
    pub filters: Vec<FileFilter>,
    /// The folder shown first, by its whole path; none for the last one the person used.
    pub start_dir: Option<PathBuf>,
    /// The name written first, for `Save` alone; empty for the one of the system.
    pub name: String,
}

/// Whether `extension` is the end of a file, without its point.
fn is_extension(extension: &str) -> bool {
    !extension.is_empty()
        && !extension
            .chars()
            .any(|one| one.is_whitespace() || one.is_control() || ".*?/\\:;".contains(one))
}

/// Whether `name` is the name of a file, and no path.
fn is_file_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!(parts.next(), Some(Component::Normal(_)))
        && parts.next().is_none()
        && !name
            .chars()
            .any(|one| one.is_control() || "/\\".contains(one))
}

impl FileDialogRequest {
    /// Checks that it makes a box of files. Reads nothing on the disk.
    pub(crate) fn checked(&self) -> Result<(), EngineError> {
        let refused = |why: ErrorMessage| Err(EngineError::new(codes::FILE_DIALOG_INVALID, why));
        if self.many && self.kind != FileDialogKind::Open {
            return refused(
                t3dd_base::message!("several files are chosen to open alone";
                hint = "give many with the kind open, or leave it out"),
            );
        }
        if !self.name.is_empty() && self.kind != FileDialogKind::Save {
            return refused(t3dd_base::message!("a first name is given to save alone";
                hint = "give name with the kind save, or leave it out"));
        }
        if !self.name.is_empty() && !is_file_name(&self.name) {
            return refused(
                t3dd_base::message!("the first name is not the name of a file";
                hint = "give the name alone, and its folder in start_dir"),
            );
        }
        if !self.filters.is_empty() && self.kind == FileDialogKind::Folder {
            return refused(t3dd_base::message!("a folder is chosen without filters";
                hint = "leave filters out"));
        }
        for filter in &self.filters {
            let ends = &filter.extensions;
            if ends.is_empty() || !ends.iter().all(|end| is_extension(end)) {
                return refused(t3dd_base::message!("a filter needs the ends of its files";
                        hint = "give each one without a point or a star, such as png"));
            }
        }
        let whole = |folder: &PathBuf| {
            folder.is_absolute() && !folder.as_os_str().as_encoded_bytes().contains(&0)
        };
        if !self.start_dir.as_ref().is_none_or(whole) {
            return refused(t3dd_base::message!("the first folder is not a whole path";
                hint = "give start_dir from the root of the disk, or leave it out"));
        }
        Ok(())
    }
}

/// The answer to a box of files.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileDialogAnswer {
    /// The paths chosen, whole; none when nothing was.
    pub paths: Vec<PathBuf>,
    /// Who gave it. Paths come from a person alone.
    pub origin: AnswerOrigin,
    /// Why the system showed no box, or ended it itself, where it says so (Linux).
    pub refusal: Option<ErrorCode>,
}

impl FileDialogAnswer {
    /// Whether nothing was chosen.
    pub fn cancelled(&self) -> bool {
        self.paths.is_empty()
    }
}

/// Where a box of files stands.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FileDialogState {
    /// It waits for its turn: another box is on its window, or the main thread has not come yet.
    Asked,
    /// The system has the box; a first folder on a computer that does not answer can keep it off the
    /// screen for a while.
    Open,
    /// Answered, and closed.
    Answered(FileDialogAnswer),
}

impl FileDialogState {
    /// The answer, once it is given.
    pub fn answer(&self) -> Option<&FileDialogAnswer> {
        match self {
            Self::Answered(answer) => Some(answer),
            Self::Asked | Self::Open => None,
        }
    }

    /// Fixed (format): its name in a command.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Asked => "asked",
            Self::Open => "open",
            Self::Answered(answer) if answer.cancelled() => "cancelled",
            Self::Answered(_) => "answered",
        }
    }
}

/// A box of files kept.
#[derive(Clone, Debug)]
pub struct FileDialogView {
    /// The number of the request.
    pub request: u64,
    /// Where it stands.
    pub state: FileDialogState,
    /// The window it is attached to.
    pub parent: Option<WindowId>,
    /// What was asked.
    pub dialog: Arc<FileDialogRequest>,
    /// What it was asked of last: `portal` or `zenity` (Linux); none before, and where the system has
    /// one way alone.
    pub way: Option<&'static str>,
}

impl Asked for FileDialogRequest {
    /// The paths; or why there is no box to choose in.
    type Choice = Result<Vec<PathBuf>, ErrorCode>;
    type Answer = FileDialogAnswer;
    type State = FileDialogState;

    fn answer(&self, choice: Option<Self::Choice>, origin: AnswerOrigin) -> FileDialogAnswer {
        let (paths, refusal) = match choice {
            Some(Ok(paths)) => (paths, None),
            Some(Err(refusal)) => (Vec::new(), Some(refusal)),
            None => (Vec::new(), None),
        };
        FileDialogAnswer {
            paths,
            origin,
            refusal,
        }
    }

    fn answered(answer: FileDialogAnswer) -> FileDialogState {
        FileDialogState::Answered(answer)
    }

    fn waits(state: &FileDialogState) -> bool {
        state.answer().is_none()
    }
}

/// What the threads share of the boxes of files.
pub(crate) type FileDialogShared = AskedShared<FileDialogRequest>;

/// The refusal of a request that is not kept.
pub(crate) fn unknown_file_dialog() -> EngineError {
    EngineError::new(
        codes::FILE_DIALOG_UNKNOWN,
        t3dd_base::message!("no box of files of this request is kept";
            hint = "read the boxes that wait by system_ui.file_dialog.list"),
    )
}

impl SystemUi {
    /// Whether the system shows a box of files here: a sheet under macOS, a box over the window under
    /// Windows, the box of the desktop under Linux.
    pub fn file_dialogs_available(&self) -> bool {
        self.file_dialogs_refusal().is_none()
    }

    /// Why the system shows no box of files here; none where it does. `system_ui.unavailable`: its part is
    /// not written yet; `system_ui.file_dialog.no_desktop_box`: this desktop of Linux has no box that
    /// `system_ui.os_dialog.linux_file_box` lets take.
    ///
    /// Under Linux a thread looks at the desktop as the module starts; until it said what it found, a box
    /// is taken for one that shows, and its answer says what the desktop had.
    pub fn file_dialogs_refusal(&self) -> Option<ErrorCode> {
        #[cfg(target_os = "linux")]
        {
            let chosen = self.shared.values.load().os_dialog.linux_file_box;
            let lack = self.shared.file_ways.lack(chosen);
            lack.then_some(codes::FILE_DIALOG_NO_DESKTOP_BOX)
        }
        #[cfg(not(target_os = "linux"))]
        {
            (!self.available && !cfg!(windows)).then_some(codes::UNAVAILABLE)
        }
    }

    /// The check of a box that cannot show: the refusals of [`Self::open_file_dialog`] before its own.
    /// Under Linux the desktop is looked at again: the next box finds what was installed meanwhile.
    pub(crate) fn refused_file_dialog(
        &self,
        dialog: &FileDialogRequest,
    ) -> Result<(), EngineError> {
        self.checked_file_dialog(dialog, false)?;
        #[cfg(target_os = "linux")]
        {
            self.shared.file_ways.look_again();
            self.windows.wake_loop();
        }
        Ok(())
    }

    /// Asks a box of files and returns at once: the number of the request. The system shows it over
    /// its window at a next turn of the main thread, one at a time for a window, the others after it.
    /// The surfaces raised over the windows and the menu of the right click close as it is asked.
    ///
    /// Read [`SystemUi::file_dialog`] at each turn of the loop, which an answer wakes: the images and
    /// the simulation go on meanwhile. The interface draws no box in its place.
    ///
    /// # Errors
    ///
    /// Those of [`SystemUi::file_dialogs_refusal`]; `system_ui.unavailable` once the module is off;
    /// `system_ui.file_dialog.invalid`; `system_ui.busy`; the refusals of
    /// `WindowClient::window`.
    pub fn open_file_dialog(&self, dialog: FileDialogRequest) -> Result<u64, EngineError> {
        if let Some(refusal) = self.file_dialogs_refusal() {
            self.refused_file_dialog(&dialog)?;
            return Err(EngineError::new(
                refusal,
                t3dd_base::message!("no box of files shows on this system";
                    hint = "give the path to the command that opens or saves; under Linux, install xdg-desktop-portal or zenity"),
            ));
        }
        self.ask_file_dialog(dialog)
    }

    /// As [`Self::open_file_dialog`], where [`Self::file_dialogs_refusal`] refused nothing.
    pub(crate) fn ask_file_dialog(&self, dialog: FileDialogRequest) -> Result<u64, EngineError> {
        let parent = self.checked_file_dialog(&dialog, true)?;
        let state = FileDialogState::Asked;
        let request =
            self.file_dialogs
                .ask(parent, dialog, state, &self.shared.values.load().os_dialog)?;
        self.box_opened(crate::popup::SystemBoxKind::Files);
        self.windows.wake_loop();
        Ok(request)
    }

    /// The checks of [`SystemUi::open_file_dialog`] but whether the system shows it, which `shows` says,
    /// nothing asked: the window it would be attached to.
    pub(crate) fn checked_file_dialog(
        &self,
        dialog: &FileDialogRequest,
        shows: bool,
    ) -> Result<Option<WindowId>, EngineError> {
        self.running()?;
        dialog.checked()?;
        let queue = self.shared.values.load().os_dialog.queue;
        self.file_dialogs.has_room(queue)?;
        let parent = self.parent_of(dialog.parent)?;
        if parent.is_none() && shows {
            return Err(EngineError::new(
                codes::FILE_DIALOG_INVALID,
                t3dd_base::message!("no window is open to attach the box of files to";
                    hint = "create one by window.create"),
            ));
        }
        Ok(parent)
    }

    /// Where the box of files `request` stands; none when its answer is no longer kept
    /// (`system_ui.os_dialog.answers_kept`).
    pub fn file_dialog(&self, request: u64) -> Option<FileDialogState> {
        self.file_dialogs.view(request).map(|kept| kept.state)
    }

    /// The boxes of files that wait for an answer, the oldest first.
    pub fn file_dialogs(&self) -> Vec<FileDialogView> {
        let view = |kept: Kept<FileDialogRequest>| FileDialogView {
            request: kept.request,
            state: kept.state,
            parent: kept.parent,
            dialog: kept.asked,
            way: kept.way,
        };
        self.file_dialogs.pending().into_iter().map(view).collect()
    }

    /// Closes the box of files `request`: nothing is chosen. Nothing when it is answered already.
    ///
    /// # Errors
    ///
    /// `system_ui.file_dialog.unknown`.
    pub fn close_file_dialog(&self, request: u64) -> Result<(), EngineError> {
        if self.file_dialogs.close(request) {
            Ok(())
        } else {
            Err(unknown_file_dialog())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(dialog: &FileDialogRequest) -> Option<t3dd_base::ErrorCode> {
        dialog.checked().err().map(|error| error.code)
    }

    fn filter(extensions: &[&str]) -> Vec<FileFilter> {
        vec![FileFilter {
            name: "Images".to_owned(),
            extensions: extensions.iter().map(|&end| end.to_owned()).collect(),
        }]
    }

    #[test]
    fn a_box_of_files_that_makes_no_sense_is_refused() {
        let with = |kind| FileDialogRequest {
            kind,
            ..FileDialogRequest::default()
        };
        let (open, save, folder) = (
            with(FileDialogKind::Open),
            with(FileDialogKind::Save),
            with(FileDialogKind::Folder),
        );
        let named = |name: &str| FileDialogRequest {
            name: name.to_owned(),
            ..save.clone()
        };
        let filtered = |ends: &[&str]| FileDialogRequest {
            filters: filter(ends),
            ..open.clone()
        };
        let from = |folder: PathBuf| FileDialogRequest {
            start_dir: Some(folder),
            ..open.clone()
        };
        let many = |of: &FileDialogRequest| FileDialogRequest {
            many: true,
            ..of.clone()
        };
        for right in [
            open.clone(),
            save.clone(),
            folder.clone(),
            many(&open),
            named("level 1.t3dd"),
            filtered(&["png", "jpg"]),
            from(std::env::temp_dir()),
        ] {
            assert_eq!(refused(&right), None, "{right:?}");
        }
        let mut wrong = vec![
            many(&save),
            many(&folder),
            FileDialogRequest {
                name: "level".to_owned(),
                ..open.clone()
            },
            FileDialogRequest {
                filters: filter(&["png"]),
                ..folder
            },
            from(PathBuf::from("levels")),
        ];
        wrong.extend(["../level", "a/level", "a\\level", "..", "a\0"].map(named));
        let ends: [&[&str]; 6] = [&[], &[""], &[".png"], &["*"], &["png", "a/b"], &["png;jpg"]];
        wrong.extend(ends.map(filtered));
        for wrong in wrong {
            assert_eq!(
                refused(&wrong),
                Some(codes::FILE_DIALOG_INVALID),
                "{wrong:?}"
            );
        }
    }

    /// The paths a person chose say so; a box closed by a command or by its window gives none.
    #[test]
    fn file_dialog_answer_carries_its_origin() {
        let asked = FileDialogRequest::default();
        let path = PathBuf::from("level.t3dd");
        let chosen = asked.answer(Some(Ok(vec![path.clone()])), AnswerOrigin::Person);
        assert_eq!(
            (chosen.paths.as_slice(), chosen.origin),
            ([path].as_slice(), AnswerOrigin::Person)
        );
        assert_eq!(FileDialogState::Answered(chosen).name(), "answered");
        for origin in [AnswerOrigin::Command, AnswerOrigin::System] {
            let closed = asked.answer(None, origin);
            assert!(closed.cancelled());
            assert_eq!(closed.origin, origin);
            assert_eq!(FileDialogState::Answered(closed).name(), "cancelled");
        }
        // A box the desktop could not show says why, and is cancelled as the others.
        let why = codes::FILE_DIALOG_NO_DESKTOP_BOX;
        let refused = asked.answer(Some(Err(why)), AnswerOrigin::System);
        assert_eq!((refused.cancelled(), refused.refusal), (true, Some(why)));
    }
}
