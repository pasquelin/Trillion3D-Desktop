//! What the window does of the projects open in its tabs ([`crate::tabs`]): the questions it asks the
//! person first, the project shown again, the places closed ended, and the file out of the project.
//! The change of engine itself is that of any project ([`super::engine_change`]).

use std::path::{Path, PathBuf};

use super::*;
use crate::project_change::ChangeStep;
use crate::project_strip::StripAsk;
use crate::settings::OutsideFile;
use crate::tabs::Place;

/// A file out of the project to open, and what asks for it.
type OutsideFileAsked = (PathBuf, OutsideFor);

/// What asks about a file out of the project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OutsideFor {
    /// The person chose it.
    Chosen,
    /// A command names it.
    Called,
    /// The scene shown is to be saved there, and the person agreed to nothing: a command restored it
    /// from its rescue copy.
    Saving,
}

/// What the window waits for, or asks, before it closes or changes a project.
#[derive(Default)]
pub(super) struct TabAsks {
    /// What leaves the engine that has work under way, until the question can show; the question;
    /// then what waits for the work to end, for the change asked last when it began to wait.
    work_due: Option<(Leaving, bool, Source)>,
    work_ask: Option<(Pending<asks::Keep>, (Leaving, bool, Source))>,
    work_waits: Option<(Leaving, Source, u64)>,
    /// Whether what leaves the engine next stops its work: the person said so.
    pub(super) work_stops: bool,
    /// The changes not saved of a project not shown, to ask about, and what asks.
    tab_due: Option<TabAsk>,
    tab_ask: Option<(Pending<asks::Keep>, TabAsk)>,
    /// What goes on once the project of this folder is shown.
    after_shown: Option<(PathBuf, Action)>,
    /// The projects whose changes the person agreed to lose, the editor quitting.
    quit_agreed: Vec<PathBuf>,
    /// The call that quits, which these agreements are for.
    quit_call: Option<t3dd_command::InvocationId>,
    /// The box that names a file to open: asked, then shown.
    file_due: bool,
    file_box: Option<Pending<Option<PathBuf>>>,
    /// The file out of the project to open or save, and what asks for it, until the question can show;
    /// then the question.
    outside_due: Option<OutsideFileAsked>,
    outside_ask: Option<(Pending<Option<asks::Keep>>, OutsideFileAsked)>,
    /// The file to open once the project of its folder is shown.
    pub(super) scene_after: Option<(PathBuf, PathBuf)>,
    /// Whether one project alone ran at the last turn; what says what several cost, until it can show
    /// and while it does.
    one_ran: Option<bool>,
    all_run_due: bool,
    all_run: Option<Pending<()>>,
}

/// The changes not saved of the project of `folder`, not shown, which `action` would lose; whether it
/// forgets those of the project shown too.
struct TabAsk {
    folder: PathBuf,
    action: Action,
    discard: bool,
}

impl TabAsks {
    /// Whether one of its boxes or questions shows.
    pub(super) fn open(&self) -> bool {
        self.work_ask.is_some()
            || self.tab_ask.is_some()
            || self.file_box.is_some()
            || self.outside_ask.is_some()
            || self.all_run.is_some()
    }

    /// Whether one shows, or is about to, whose answer is for the project shown: a change of project
    /// waits for it. The changes a person agrees to lose are never those of a project shown since.
    pub(super) fn holds(&self) -> bool {
        self.work_due.is_some()
            || self.work_ask.is_some()
            || self.tab_due.is_some()
            || self.tab_ask.is_some()
            || self.file_box.is_some()
            || self.outside_ask.is_some()
    }
}

/// Whether `leaving` leaves the engine of the project shown.
fn leaves_engine(session: &Session, leaving: &Leaving) -> bool {
    match leaving {
        Leaving::Project(folder) | Leaving::Tab(folder) => {
            command::commands::changes_project(&session.editor, folder)
        }
        Leaving::CloseProject => true,
        _ => false,
    }
}

impl Running {
    /// Whether `leaving` waits: a question about the work under way in the engine it leaves is asked
    /// first, or, the editor quitting, about the changes of a project not shown. Asked by `source`, the
    /// changes of the scene shown forgotten or not (`discard`).
    pub(super) fn leaving_waits(
        &mut self,
        leaving: &Leaving,
        discard: bool,
        source: Source,
    ) -> bool {
        if self.quiet {
            // Nobody answers: what is lost was agreed to by who runs it.
            self.tab_asks.work_stops = true;
            return false;
        }
        if leaving.quits() {
            let agreed = &self.tab_asks.quit_agreed;
            let tabs = &mut self.session.editor.tabs;
            for folder in agreed {
                tabs.agree(folder, true);
            }
            let Some(folder) = tabs.unsaved().map(|(folder, _)| folder.to_path_buf()) else {
                return false;
            };
            tabs.keep_all();
            self.tab_asks.tab_due = Some(TabAsk {
                folder,
                action: Action::Quit,
                discard,
            });
            self.woken = true;
            return true;
        }
        let left = leaves_engine(&self.session, leaving)
            && !self.tab_asks.work_stops
            && self.host.shared_registry().jobs_under_way() > 0;
        if left {
            self.tab_asks.work_due = Some((leaving.clone(), discard, source));
            self.woken = true;
        }
        left
    }

    /// The window sent the call `call`, which quits.
    pub(super) fn quit_sent(&mut self, call: t3dd_command::InvocationId) {
        self.tab_asks.quit_call = Some(call);
    }

    /// The person asks to quit: what she agreed to lose at an earlier time is asked again.
    pub(super) fn quit_begins(&mut self) {
        self.tab_asks.quit_agreed.clear();
    }

    /// Follows the tabs at each turn: the places closed ended, the band as they are, the questions
    /// asked and answered, and what waited for a project to show or for a work to end.
    pub(super) fn follow_tabs(&mut self) {
        self.end_places_left();
        self.follow_strip();
        let editor = &mut self.session.editor;
        let quits = self.tab_asks.quit_call;
        if editor.close.is_none() && quits.is_none_or(|call| !self.leaves.follows(call)) {
            self.tab_asks.quit_call = None;
            editor.tabs.keep_all();
        }
        self.follow_work_ask();
        self.follow_tab_ask();
        self.follow_shown();
        self.follow_dropped();
        self.follow_file_box();
        self.follow_outside_ask();
        self.follow_one_at_a_time();
    }

    /// When the loop looks again at a work waited for, at the latest: nothing wakes it at its end.
    pub(super) fn work_due_at(&self, now: Instant) -> Option<Instant> {
        self.tab_asks.work_waits.as_ref()?;
        let every = self.session.settings.followed().project.now().turn_look_ms;
        Some(now + Duration::from_millis(u64::from(every)))
    }

    /// Ends the worlds of the projects closed off the images, and what they held of the rescue copies:
    /// that of a scene whose changes are forgotten is removed, one only offered stays.
    fn end_places_left(&mut self) {
        for mut place in self.session.editor.tabs.take_left() {
            let (offered, restored) = place.editor.take_offers();
            if let Some(offer) = offered {
                let release = crate::scene_file::CopyJob::Release(Box::new(offer));
                let job = crate::scene_file::Job::RescueCopy(release);
                self.give_scene_job(job, Label::RescueRestore);
            }
            if let Some(offer) = restored {
                self.remove_rescue(offer);
            }
            let Place { swarm, .. } = place;
            end_world(swarm);
        }
    }

    /// The band of the tabs shows the projects as they are.
    fn follow_strip(&mut self) {
        let editor = &self.session.editor;
        let shown = editor.scene.project.as_path();
        let unsaved = |folder: &Path| {
            let place = (folder != shown)
                .then(|| editor.tabs.place(folder))
                .flatten();
            place.map_or_else(|| editor.history.unsaved(), Place::unsaved)
        };
        let projects = (editor.tabs.folders(), shown);
        if self.inputs.project_tabs.follow(projects, unsaved) {
            self.layer_stale = true;
            self.woken = true;
        }
    }

    /// Does what the band of the tabs of the projects means, by the commands.
    pub(super) fn take_strip(&mut self, ask: StripAsk) {
        let folder = |tab: usize| self.session.editor.tabs.folders().get(tab).cloned();
        match ask {
            StripAsk::None => return,
            StripAsk::Changed => {}
            StripAsk::Show(tab) => {
                if let Some(folder) = folder(tab) {
                    self.open_project(folder.display().to_string(), Source::Mouse);
                }
            }
            StripAsk::Close(tab) => {
                if let Some(folder) = folder(tab) {
                    self.close_tab(folder);
                }
            }
        }
        self.layer_stale = true;
        self.woken = true;
    }

    /// Closes the project of `folder`, open in a tab: the person asked first when it has changes not
    /// saved.
    fn close_tab(&mut self, folder: PathBuf) {
        match self.session.editor.tabs.place(&folder) {
            None => self.close_project(Source::Mouse),
            Some(place) if place.unsaved() => {
                self.tab_asks.tab_due = Some(TabAsk {
                    folder,
                    action: Action::ProjectClose,
                    discard: false,
                });
            }
            Some(_) => self.send_close_tab(&folder, false),
        }
    }

    /// Closes the project of `folder`, not shown, by its command.
    fn send_close_tab(&mut self, folder: &Path, discard: bool) {
        let args = command::ProjectCloseArgs {
            folder: folder.display().to_string(),
            discard,
            stop_work: false,
        };
        let name = command::commands::ProjectCloseCommand::REF.name;
        self.send(name, &args, Source::Window);
    }

    /// Puts the project `project`, read, in place of the one shown, for the change under way: its
    /// scene from its tab, or one of example, the project before kept in its own. Whether the scene
    /// shown is that of the project now ([`crate::tabs::change_to`]).
    pub(super) fn change_tab(&mut self, project: &Path) -> Result<bool, String> {
        // The gestures under way given up: the world they edit goes.
        let _ = self.give_up_edits();
        let shown = self.session.editor.scene.project.clone();
        let came = crate::tabs::change_to(&mut self.session, project, self.host.rate_hz())?;
        if !came || shown == self.session.editor.scene.project {
            return Ok(came);
        }
        self.scenes.forget_document();
        self.scene_named();
        self.view_kept.forget();
        self.moved_outside = true;
        self.layer_stale = true;
        self.end_places_left();
        Ok(true)
    }

    /// Asks what becomes of the work under way in the engine a change leaves, and does it: finished
    /// first, stopped, or the project stays.
    fn follow_work_ask(&mut self) {
        if let Some((answer, (leaving, discard, source))) = answered(&mut self.tab_asks.work_ask) {
            self.woken = true;
            match answer {
                asks::Keep::Save => {
                    let asked = self.session.editor.change.asked();
                    self.tab_asks.work_waits = Some((leaving, source, asked));
                }
                asks::Keep::Discard => {
                    self.tab_asks.work_stops = true;
                    self.leave_now(leaving, discard, source);
                }
                asks::Keep::Stay => {
                    if let Some(folder) = leaving.opens() {
                        self.new_project_stays(folder);
                    }
                }
            }
        }
        if let Some((_, _, asked)) = &self.tab_asks.work_waits
            && (*asked != self.session.editor.change.asked()
                || self.host.shared_registry().jobs_under_way() == 0)
            && let Some((leaving, source, asked)) = self.tab_asks.work_waits.take()
            && asked == self.session.editor.change.asked()
        {
            // The scene may have changed since: its changes are asked about anew.
            if let Some(leaving) = self.ask_before_leaving(leaving) {
                self.leave_now(leaving, false, source);
            }
        }
        if self.tab_asks.work_due.is_none() || self.system_box_open() {
            return;
        }
        if let Some(due) = self.tab_asks.work_due.take() {
            let words = [Label::WorkFinish, Label::WorkStop, Label::SetCancel];
            let said = [Label::WorkTitle, Label::WorkMessage];
            let [title, message] = said.map(|label| label.text(self.language).to_owned());
            let words = words.map(|label| label.text(self.language));
            let shown = asks::choose((title, message), words, true, self.box_window());
            self.tab_asks.work_ask = Some((shown, due));
        }
    }

    /// Asks what becomes of the changes not saved of a project not shown, and does it: shown to save
    /// them, lost, or nothing.
    fn follow_tab_ask(&mut self) {
        if let Some((answer, asked)) = answered(&mut self.tab_asks.tab_ask) {
            self.woken = true;
            self.tab_answered(answer, asked);
        }
        if self.tab_asks.tab_due.is_none() || self.system_box_open() {
            return;
        }
        if let Some(due) = self.tab_asks.tab_due.take() {
            let language = self.language;
            let name = Project::named(&due.folder).name;
            let title = labels::filled(Label::TabUnsavedTitle.text(language), &[&name]);
            let message = Label::TabUnsavedMessage.text(language).to_owned();
            let words = [Label::TabShow, Label::SceneDontSave, Label::SetCancel];
            let words = words.map(|label| label.text(language));
            let shown = asks::choose((title, message), words, true, self.box_window());
            self.tab_asks.tab_ask = Some((shown, due));
        }
    }

    /// Does what the person answered about the changes of a project not shown.
    fn tab_answered(&mut self, answer: asks::Keep, asked: TabAsk) {
        let TabAsk {
            folder,
            action,
            discard,
        } = asked;
        let quits = matches!(action, Action::Quit);
        match answer {
            asks::Keep::Save => {
                if quits && discard {
                    let shown = self.session.editor.scene.project.clone();
                    self.tab_asks.quit_agreed.push(shown);
                }
                let named = folder.display().to_string();
                self.tab_asks.after_shown = Some((folder, action));
                self.open_project(named, Source::Window);
            }
            asks::Keep::Discard if quits => {
                self.tab_asks.quit_agreed.push(folder);
                self.leave_now(Leaving::Quit, discard, Source::Window);
            }
            asks::Keep::Discard => self.send_close_tab(&folder, true),
            asks::Keep::Stay => self.tab_asks.quit_agreed.clear(),
        }
    }

    /// Goes on with what waited for a project to show, once its engine serves; given up when it did
    /// not open.
    fn follow_shown(&mut self) {
        let editor = &self.session.editor;
        let (step, project) = (editor.change.step(), editor.scene.project.clone());
        if step == ChangeStep::Failed {
            self.tab_asks.after_shown = None;
            self.tab_asks.scene_after = None;
        }
        if step != ChangeStep::Ready
            || editor.change.no_engine()
            || editor.edits_refused().is_some()
        {
            return;
        }
        let same = |folder: &Path| command::commands::same_folder(folder, &project);
        // The person kept the project shown, or another way out was taken: nothing waits any more, or
        // it would be played the day she shows that project again.
        let asks = &mut self.tab_asks;
        let asked = asks.work_due.is_some() || asks.work_ask.is_some() || asks.work_waits.is_some();
        if !asked && self.change_asked.is_none() && self.leaves.idle() {
            let _ = asks.after_shown.take_if(|(folder, _)| !same(folder));
            let _ = asks.scene_after.take_if(|(folder, _)| !same(folder));
        }
        if let Some((_, action)) = self
            .tab_asks
            .after_shown
            .take_if(|(folder, _)| same(folder))
        {
            let leaving = match action {
                Action::Quit => Leaving::Quit,
                _ => Leaving::CloseProject,
            };
            if let Some(leaving) = self.ask_before_closing(leaving) {
                self.leave_now(leaving, false, Source::Window);
            }
        }
        if let Some((_, file)) = self
            .tab_asks
            .scene_after
            .take_if(|(folder, _)| same(folder))
        {
            self.open_scene_file(&file);
        }
    }

    /// Opens the file of a scene `file` in the project shown, by its command: asked first when the scene
    /// shown has changes not saved.
    fn open_scene_file(&mut self, file: &Path) {
        let opening = Leaving::Open(file.display().to_string());
        if let Some(leaving) = self.ask_before_closing(opening) {
            self.leave_now(leaving, false, Source::Menu);
        }
    }

    /// File › Open: the system's box of files is asked.
    pub(super) fn ask_file(&mut self) {
        self.tab_asks.file_due = true;
        self.woken = true;
    }

    /// Shows the box of files asked, once no other shows, and opens the file chosen.
    fn follow_file_box(&mut self) {
        if let Some(answer) = self.tab_asks.file_box.as_mut().and_then(Pending::answer) {
            self.tab_asks.file_box = None;
            self.woken = true;
            if let Some(file) = answer {
                self.open_file(file);
            }
        }
        if self.tab_asks.file_due && !self.system_box_open() {
            self.tab_asks.file_due = false;
            let title = Label::MenuOpenFile.text(self.language);
            self.tab_asks.file_box = Some(asks::file(self.box_window(), title));
        }
    }

    /// Opens the file `file` the person chose or dropped: a scene of the project shown opens in it, one of another
    /// project open in a tab shows that project first, another is out of the project; what is no scene
    /// is refused in the log.
    pub(super) fn open_file(&mut self, file: PathBuf) {
        if !crate::scene_file::is_scene(&file) {
            let why = labels::filled(
                Label::RefusedNotAScene.text(self.language),
                &[&file.display().to_string()],
            );
            self.log_scene_refused(Label::MenuOpenFile, &why);
            return;
        }
        let editor = &self.session.editor;
        let project = editor.scene.in_a_project();
        if !editor.change.closed() && project.is_some_and(|project| file.starts_with(project)) {
            self.open_scene_file(&file);
        } else if let Some(tab) = editor.tabs.holding(&file).map(Path::to_path_buf) {
            self.open_with_folder(file, tab);
        } else {
            self.tab_asks.outside_due = Some((file, OutsideFor::Chosen));
            self.woken = true;
        }
    }

    /// Opens the project of `folder` in a tab, the one shown staying in its own, then the file `file`
    /// in it.
    fn open_with_folder(&mut self, file: PathBuf, folder: PathBuf) {
        let named = folder.display().to_string();
        self.tab_asks.scene_after = Some((folder, file));
        if self.session.editor.change.no_engine() {
            self.open_project(named, Source::Menu);
        } else {
            self.leave_now(Leaving::Tab(named), false, Source::Menu);
        }
    }

    /// The scene shown is not saved into `file`, its file, out of the project: the person is asked
    /// about it, once at a time.
    pub(super) fn ask_saving_outside(&mut self, file: PathBuf) {
        if self.tab_asks.outside_due.is_none() && self.tab_asks.outside_ask.is_none() {
            self.tab_asks.outside_due = Some((file, OutsideFor::Saving));
            self.woken = true;
        }
    }

    /// Saves the scene shown into `file`, its file out of the project: the person agreed to it.
    fn save_alone(&mut self, file: PathBuf) {
        let scene = &mut self.session.editor.scene;
        // Another scene took its place while the question showed.
        if scene.file.as_ref() != Some(&file) {
            return;
        }
        scene.alone = Some(file);
        let name = command::commands::SceneSaveCommand::REF.name;
        self.send(name, &t3dd_command::NoArgs::default(), Source::Window);
    }

    /// Opens the file `file`, out of the project, as the person chose; asked about to save the scene
    /// shown, alone saves it there.
    fn open_outside(&mut self, (file, asked): OutsideFileAsked, chosen: OutsideOpens) {
        match chosen {
            OutsideOpens::Alone if asked == OutsideFor::Saving => self.save_alone(file),
            OutsideOpens::Alone => self.open_alone(file),
            OutsideOpens::ItsFolder => self.open_its_folder(file),
        }
    }

    /// Opens the file `file`, out of the project, alone: the person agreed to it.
    fn open_alone(&mut self, file: PathBuf) {
        self.session.editor.scene.alone = Some(file.clone());
        self.open_scene_file(&file);
    }

    /// Asks how a file out of the project opens ([`how_outside`]), and does it: alone, its folder as
    /// the project, or nothing. Without a project open, its folder is the project.
    fn follow_outside_ask(&mut self) {
        if let Some(file) = self.session.editor.outside_asked.take() {
            self.tab_asks.outside_due = Some((file, OutsideFor::Called));
        }
        if let Some((answer, (file, asked))) = answered(&mut self.tab_asks.outside_ask) {
            self.woken = true;
            let (opens, why) = outside_answered(answer, asked);
            if let Some(why) = why {
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                let why = labels::filled(why.text(self.language), &[&name]);
                let heading = Label::MenuOpenFile.text(self.language);
                self.log
                    .noted([heading, &why, ""], (LogLevel::Warning, LogTopic::Document));
            }
            if let Some(chosen) = opens {
                self.open_outside((file, asked), chosen);
            }
        }
        if self.tab_asks.outside_due.is_none() || self.system_box_open() {
            return;
        }
        let Some((file, asked)) = self.tab_asks.outside_due.take() else {
            return;
        };
        // Another scene, or no project, took the place of the one to save.
        if asked == OutsideFor::Saving && self.session.editor.scene.file.as_ref() != Some(&file) {
            return;
        }
        let kept = self.session.settings.followed().project.now().outside_file;
        match how_outside(kept, asked, self.session.editor.change.closed()) {
            Some(chosen) => self.open_outside((file, asked), chosen),
            // Nobody is there to say it.
            None if self.quiet => {
                let why = Label::RefusedOutsideProject.text(self.language);
                self.log_scene_refused(Label::MenuOpenFile, why);
            }
            None => {
                let language = self.language;
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                let title = labels::filled(Label::OutsideTitle.text(language), &[&name]);
                let message = Label::OutsideMessage.text(language).to_owned();
                let words = [Label::OutsideAlone, Label::OutsideFolder, Label::SetCancel];
                let words = words.map(|label| label.text(language));
                let shown = asks::choose_if_shown((title, message), words, self.box_window());
                self.tab_asks.outside_ask = Some((shown, (file, asked)));
            }
        }
    }

    /// Opens the folder of the file `file` as a project, then the file.
    fn open_its_folder(&mut self, file: PathBuf) {
        if let Some(folder) = its_folder(&file) {
            self.open_with_folder(file, folder);
        }
    }

    /// Says what several projects running at once cost, once the person turns
    /// `editor.project.one_at_a_time` off.
    fn follow_one_at_a_time(&mut self) {
        if let Some(shown) = self.tab_asks.all_run.as_mut()
            && shown.answer().is_some()
        {
            self.tab_asks.all_run = None;
            self.woken = true;
        }
        let one = self.session.settings.followed().project.now().one_at_a_time;
        let before = self.tab_asks.one_ran.replace(one);
        self.tab_asks.all_run_due |= turned_off(before, one) && !self.quiet;
        self.tab_asks.all_run_due &= !one;
        if !self.tab_asks.all_run_due || self.system_box_open() {
            return;
        }
        self.tab_asks.all_run_due = false;
        let words = [Label::AllRunTitle, Label::AllRunMessage, Label::SetOk];
        let [title, message, close] = words.map(|label| label.text(self.language));
        self.log
            .noted([title, message, ""], (LogLevel::Warning, LogTopic::Project));
        self.tab_asks.all_run = Some(asks::notice((title, message), close, self.box_window()));
    }
}

/// How a file out of the project opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OutsideOpens {
    /// Alone, the project shown staying.
    Alone,
    /// With its folder, as the project.
    ItsFolder,
}

/// How a file out of the project opens, `kept` the choice kept (`editor.project.outside_file`); none,
/// the person is asked: always about one she did not choose herself (`asked`).
/// Without a project open (`closed`), its folder is the project.
fn how_outside(kept: OutsideFile, asked: OutsideFor, closed: bool) -> Option<OutsideOpens> {
    if closed {
        return Some(OutsideOpens::ItsFolder);
    }
    let chosen = asked == OutsideFor::Chosen;
    match kept {
        OutsideFile::Alone if chosen => Some(OutsideOpens::Alone),
        OutsideFile::ItsFolder if chosen => Some(OutsideOpens::ItsFolder),
        OutsideFile::Ask | OutsideFile::Alone | OutsideFile::ItsFolder => None,
    }
}

/// How the file asked about opens, by the button the person pressed ([`asks::choose_if_shown`]): alone
/// the first, with its folder the second; none, it stays closed. Where the system shows no question,
/// what is said of it too: one the person chose opens alone, which closes nothing; one a command names
/// stays closed, as she agreed to nothing; one to save is not written, which the refusal of the saving
/// said (`asked`).
fn outside_answered(
    answer: Option<asks::Keep>,
    asked: OutsideFor,
) -> (Option<OutsideOpens>, Option<Label>) {
    match answer {
        Some(asks::Keep::Save) => (Some(OutsideOpens::Alone), None),
        Some(asks::Keep::Discard) => (Some(OutsideOpens::ItsFolder), None),
        Some(asks::Keep::Stay) => (None, None),
        None => match asked {
            OutsideFor::Chosen => (Some(OutsideOpens::Alone), Some(Label::OutsideNotShown)),
            OutsideFor::Called => (None, Some(Label::OutsideNotShownCalled)),
            OutsideFor::Saving => (None, None),
        },
    }
}

/// The folder the file `file` opens with as a project.
fn its_folder(file: &Path) -> Option<PathBuf> {
    file.parent().map(Path::to_path_buf)
}

/// Whether a switch at `before` the last time, none known yet, was turned off since.
fn turned_off(before: Option<bool>, now: bool) -> bool {
    before == Some(true) && !now
}

#[cfg(test)]
mod tests {
    use super::*;

    /// While the editor asks about the changes of a tab, as it quits or closes it, no command changes
    /// the project shown: the answer would lose the changes of another one. Fault posed: only the boxes
    /// of files hold the change → a program shows a project between the question and its answer.
    #[test]
    fn a_question_about_a_tab_holds_a_change_of_project() {
        let mut asks = TabAsks::default();
        assert!(!asks.holds());
        asks.tab_due = Some(TabAsk {
            folder: PathBuf::from("/work/Castle"),
            action: Action::Quit,
            discard: true,
        });
        assert!(asks.holds());
        asks.tab_due = None;
        asks.work_due = Some((Leaving::Quit, true, Source::Window));
        assert!(asks.holds());
    }

    /// A file out of the project that a command names is asked about whatever choice is kept; one the
    /// person chose follows it. Fault posed: the choice kept read for a command too → a program reads
    /// any scene of the disk without a word.
    #[test]
    fn a_file_out_of_the_project_that_a_command_names_is_always_asked_about() {
        let (alone, folder) = (Some(OutsideOpens::Alone), Some(OutsideOpens::ItsFolder));
        for (kept, opens) in [
            (OutsideFile::Ask, None),
            (OutsideFile::Alone, alone),
            (OutsideFile::ItsFolder, folder),
        ] {
            assert_eq!(how_outside(kept, OutsideFor::Called, false), None);
            assert_eq!(how_outside(kept, OutsideFor::Saving, false), None);
            assert_eq!(how_outside(kept, OutsideFor::Chosen, false), opens);
            let closed = how_outside(kept, OutsideFor::Called, true);
            assert_eq!(closed, folder, "no project open");
        }
    }

    /// `editor.project.outside_file` acts as it is written: the person is asked, or the file she chose
    /// opens as its line says. Fault posed: the setting not read → its line changes nothing.
    #[test]
    fn the_setting_of_a_file_out_of_the_project_changes_how_it_opens() {
        let (_turn, _host, mut session, mut link) = crate::test_kit::opened_on_host(0);
        let name = crate::settings::ProjectSettings::OUTSIDE_FILE_NAME;
        for (kept, opens) in [
            (OutsideFile::Alone, Some(OutsideOpens::Alone)),
            (OutsideFile::ItsFolder, Some(OutsideOpens::ItsFolder)),
            (OutsideFile::Ask, None),
        ] {
            // The window writes a choice by its rank.
            let rank = (kept as usize).to_string();
            let written =
                crate::test_kit::write_setting(&mut session, &mut link, name, Some(&rank));
            assert!(written.is_ok(), "{written:?}");
            let kept = session.settings.followed().project.now().outside_file;
            assert_eq!(how_outside(kept, OutsideFor::Chosen, false), opens);
        }
    }

    /// The person asked about a file out of the project opens it alone, or with its folder, by the
    /// button that says so, and closed by other means the question opens nothing. Alone, that file is
    /// admitted out of the project shown, and no other. Faults posed: the two buttons exchanged → the
    /// project shown leaves for a file; every file admitted once one is → a program reads the disk.
    #[test]
    fn the_person_opens_a_file_out_of_the_project_alone_or_with_its_folder() {
        let (file, beside) = (Path::new("/kept/Hall.scene.toml"), Path::new("/kept/b"));
        let answers = [asks::Keep::Save, asks::Keep::Discard, asks::Keep::Stay];
        let (alone, folder) = (Some(OutsideOpens::Alone), Some(OutsideOpens::ItsFolder));
        let by_button = answers.map(|answer| outside_answered(Some(answer), OutsideFor::Chosen));
        assert_eq!(by_button, [(alone, None), (folder, None), (None, None)]);

        let (_host, mut session) = crate::test_kit::opened(0);
        let scene = &mut session.editor.scene;
        let castle = PathBuf::from("/work/Castle");
        scene.in_project(castle.clone());
        assert_eq!(scene.bounds_of(Some(file)), Some(castle.clone()));
        scene.alone = Some(file.to_path_buf());
        assert_eq!(scene.bounds_of(Some(file)), None, "agreed to");
        assert_eq!(scene.bounds_of(Some(beside)), Some(castle.clone()));
        assert_eq!(scene.in_a_project(), Some(castle), "the project stays");
        assert_eq!(its_folder(file), Some(PathBuf::from("/kept")));
    }

    /// Where the system shows no question, a file out of the project that the person chose opens alone,
    /// one a command names stays closed, and each is said. Faults posed: nothing said → the person
    /// sees a file that does not open, without a reason; the command's opened too → a program reads
    /// the disk without an accord.
    #[test]
    fn a_file_out_of_the_project_is_said_where_no_question_shows() {
        let alone = (Some(OutsideOpens::Alone), Some(Label::OutsideNotShown));
        assert_eq!(outside_answered(None, OutsideFor::Chosen), alone);
        let closed = (None, Some(Label::OutsideNotShownCalled));
        assert_eq!(outside_answered(None, OutsideFor::Called), closed);
        assert_eq!(outside_answered(None, OutsideFor::Saving), (None, None));
    }

    /// The warning comes when the setting goes off, never at the launch nor twice. Fault posed: the
    /// first value read counted as a change.
    #[test]
    fn several_projects_at_once_are_warned_of_when_the_switch_goes_off() {
        assert!(turned_off(Some(true), false));
        assert!(!turned_off(None, false), "off since the launch");
        assert!(!turned_off(Some(false), false), "said already");
        assert!(!turned_off(Some(true), true) && !turned_off(Some(false), true));
    }
}
