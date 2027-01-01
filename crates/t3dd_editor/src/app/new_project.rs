//! What the window does of a project to make: the page that asks for it shown, the folder it goes in
//! chosen in the box of the system, its creation played by its command where another project would
//! open, and the page shown again, as it was filled, when it could not be made.

use t3dd_project_settings::{NewProject, StartScene};

use super::*;

/// What the page of a new project waits for, and the project asked, until it is made.
#[derive(Default)]
pub(super) struct NewProjectAsks {
    /// The page to show once its window is there, filled as it was when the project was not made: its
    /// name, its folder, why.
    page_due: Option<Option<(String, String, Label)>>,
    /// The box of the folder it goes in: asked, then shown.
    box_due: bool,
    folder_box: Option<Pending<Option<std::path::PathBuf>>>,
    /// The project asked, and the folder it is to have.
    making: Option<(command::ProjectCreateArgs, String)>,
}

impl NewProjectAsks {
    /// Whether its box shows.
    pub(super) fn open(&self) -> bool {
        self.folder_box.is_some()
    }

    /// What the command that makes the project of `folder` is given, if it is the one asked and not
    /// made yet.
    pub(super) fn to_make(&self, folder: &str) -> Option<command::ProjectCreateArgs> {
        let (args, _) = self.making.as_ref().filter(|(_, made)| made == folder)?;
        Some(args.clone())
    }

    /// The project of `folder` is on the disk: it opens as any other from now on.
    pub(super) fn made(&mut self, folder: &str) {
        let _ = self.making.take_if(|(_, made)| made == folder);
    }

    /// Another project is asked: the one that was to be made is no more.
    pub(super) fn give_up(&mut self) {
        self.making = None;
    }
}

impl Running {
    /// Shows the page of a new project, in its window, filled as `again` says when one was not made.
    pub(super) fn show_new_project(&mut self, again: Option<(String, String, Label)>) {
        self.new_project.page_due = Some(again);
        self.call(
            Action::Window(WindowKind::NewDocument, true),
            Source::Button,
        );
    }

    /// Makes the project `name` in the folder `folder`, then opens it where the person set another
    /// project opens; a name or a path no system takes shows the page again.
    pub(super) fn create_project(&mut self, name: String, folder: String) {
        // As its command reads it: the folder it answers for is the one kept here.
        let folder = std::path::absolute(&folder)
            .map_or(folder, |whole| whole.to_string_lossy().into_owned());
        self.call(
            Action::Window(WindowKind::NewDocument, false),
            Source::Button,
        );
        let start = StartScene::default();
        let project = match NewProject::new(&name, folder.clone().into(), start) {
            Ok(project) => project,
            Err(refused) => {
                let why = project_change::not_made(refused.code());
                let why = why.unwrap_or(Label::RefusedProjectName);
                self.show_new_project(Some((name, folder, why)));
                return;
            }
        };
        let args = command::ProjectCreateArgs {
            name,
            folder,
            template: start.name().to_owned(),
            ..command::ProjectCreateArgs::default()
        };
        let made = project.folder().display().to_string();
        self.new_project.making = Some((args, made.clone()));
        self.open_where_set(made, Source::Button);
    }

    /// The page shows again when the project of `folder`, which this window asked to make, was not
    /// made for a reason the person can correct there: whether it does.
    pub(super) fn ask_new_project_again(&mut self, folder: &str, why: &NotStarted) -> bool {
        let refused = why.refused.as_ref();
        let Some(why) = refused.and_then(|refused| project_change::not_made(refused.code)) else {
            return false;
        };
        let asked = &mut self.new_project.making;
        let Some((args, _)) = asked.take_if(|(_, made)| made == folder) else {
            return false;
        };
        if !self.quiet {
            self.show_new_project(Some((args.name, args.folder, why)));
        }
        true
    }

    /// The box of the system is to choose the folder a new project goes in.
    pub(super) fn ask_new_project_folder(&mut self) {
        self.new_project.box_due = true;
    }

    /// Follows the page of a new project at each turn: shown once its window is there, the folder
    /// proposed, and the one the box of the system answered.
    pub(super) fn follow_new_project(&mut self) {
        let answer = self.new_project.folder_box.as_mut();
        let answer = answer.and_then(Pending::answer);
        if answer.is_some() {
            self.new_project.folder_box = None;
            self.woken = true;
        }
        let at = |window: &EditorWindow| window.kind() == WindowKind::NewDocument;
        let Some(index) = self.windows.iter().position(at) else {
            self.new_project.box_due = false;
            return;
        };
        let window = &mut self.windows[index];
        if let Some(again) = self.new_project.page_due.take() {
            window.show_new_project(again);
        }
        window.propose_folder(|| self.session.new_project_folder().display().to_string());
        if let Some(folder) = answer.flatten() {
            window.put_folder(folder.display().to_string());
        }
        if self.new_project.box_due && !self.system_box_open() {
            self.new_project.box_due = false;
            let title = Label::DocFolderField.text(self.language);
            self.new_project.folder_box = Some(asks::folder(self.box_window(), title));
        }
    }
}
