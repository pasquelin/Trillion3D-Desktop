//! The engine of the editor takes the project opened
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md):
//! the one that serves is stopped to its end, threads, files, link and graphics card, then another
//! is started on the project, by the same start and the same stop as those of the launch and of the
//! close. The loop of the editor and its windows stay: nothing here waits, each turn looks.

use std::path::Path;
use std::sync::Arc;

use t3dd_engine::{FileRefused, MainThreadEngine};

use super::*;
use crate::asks::Keep;
use crate::engine_host::{
    EDITOR_BESIDE, EngineHostLink, HostEnd, HostStart, HostWake, NotStarted, Served,
};
use crate::link::{EntryValues, OwnEntry};
use crate::project_change::ChangeStep;

/// The change under way: what must end, then what starts.
pub(super) struct EngineChange {
    phase: Phase,
    /// Whether nothing starts after: the project closes.
    closes: bool,
    /// When its phase is given up.
    until: Instant,
}

/// What takes the place of the project that serves.
pub(super) enum Next {
    /// The project of this folder.
    Project(std::path::PathBuf),
    /// No project: the engine stops, nothing starts.
    Nothing,
}

enum Phase {
    /// What must end before another engine starts, beside the engine the loop served.
    Stopping(Vec<HostEnd>),
    Starting(HostStart),
}

/// What a look at a change says.
enum Look {
    /// Nothing yet.
    Waits,
    /// Nothing runs any more of the engine before but the end of its entry point, which it never waits
    /// for: the next host starts.
    Starts,
    /// Nothing runs any more, and nothing starts: the project is closed.
    Closes,
    /// The next host serves.
    Serves(Box<(EngineHostLink, Served)>),
    /// It is given up, with what is still to end: an end that did not come in time, or, when a start
    /// failed, why.
    Fails(Vec<HostEnd>, Option<NotStarted>),
}

impl EngineChange {
    /// The change that waits for the end of `ends` until `until`; nothing starts after when it
    /// `closes`.
    fn after(ends: Vec<HostEnd>, until: Instant, closes: bool) -> Self {
        Self {
            phase: Phase::Stopping(ends),
            closes,
            until,
        }
    }

    /// Looks at it, `over` saying that the engine the loop served ended: the next host started by
    /// `start`, given `wait`, once nothing of the one before runs. Waits for nothing; over once it
    /// serves or fails.
    fn look(&mut self, over: bool, start: impl FnOnce() -> HostStart, wait: Duration) -> Look {
        let now = Instant::now();
        match &mut self.phase {
            Phase::Stopping(ends) => {
                ends.retain_mut(|end| !end.over());
                if over && ends.is_empty() && self.closes {
                    Look::Closes
                } else if over && ends.is_empty() {
                    self.phase = Phase::Starting(start());
                    self.until = now + wait;
                    Look::Starts
                } else if now >= self.until {
                    Look::Fails(std::mem::take(ends), None)
                } else {
                    Look::Waits
                }
            }
            Phase::Starting(start) => match start.look(self.until, wait) {
                None => Look::Waits,
                Some(Ok(joined)) => Look::Serves(Box::new(joined)),
                Some(Err(absent)) => {
                    Look::Fails(absent.end.into_iter().collect(), Some(absent.why))
                }
            },
        }
    }

    /// What is still to end of a change left as the editor closes.
    pub(super) fn into_ends(self) -> Vec<HostEnd> {
        match self.phase {
            Phase::Stopping(ends) => ends,
            Phase::Starting(start) => start.into_end().into_iter().collect(),
        }
    }
}

/// The entry point of the editor while no engine serves it, and what it opens with.
#[derive(Default)]
pub(super) struct OwnLink {
    pub(super) entry: Option<OwnEntry>,
    /// What the last engine opened its own with; none before the first one, or without the module
    /// `link`: no entry point opens then.
    values: Option<EntryValues>,
    /// Those of the last engine that opened one: what the agents of the next one are allowed at
    /// most.
    last: Option<EntryValues>,
}

impl OwnLink {
    /// That of an engine whose entry point opens with `values`.
    pub(super) fn of(values: Option<EntryValues>) -> Self {
        Self {
            entry: None,
            last: values.clone(),
            values,
        }
    }

    /// Whether the entry point is open.
    pub(super) fn serves(&self) -> bool {
        self.entry.as_ref().is_some_and(OwnEntry::serves)
    }

    /// Closes it, if it is open: another may take its name in the private folder. What the person
    /// accepted for the session of the agents goes with it: another project is asked, or the editor
    /// closes.
    pub(super) fn close(&mut self) {
        if let Some(entry) = self.entry.as_mut() {
            entry.close();
        }
    }

    /// Opens it on `registry`, the editor's own, woken by `wake`; nothing without the values of a
    /// first engine.
    fn open(
        &mut self,
        registry: &Arc<t3dd_command::Registry>,
        wake: &Arc<HostWake>,
    ) -> Result<(), String> {
        let Some(values) = &self.values else {
            return Ok(());
        };
        let entry = match self.entry.take().filter(|entry| entry.is_of(registry)) {
            Some(entry) => entry,
            None => OwnEntry::of(registry, wake)?,
        };
        // Kept when it does not open: the registry takes one doorbell, which the next try rings.
        self.entry.insert(entry).open(values, wake)
    }
}

impl App {
    /// A wake of the loop from the threads of a host.
    pub(super) fn host_wake(proxy: &WakeSender) -> Arc<HostWake> {
        let wake = HostWake::new();
        let proxy = proxy.clone();
        wake.aim(Box::new(move || {
            proxy.send(Wake::EngineHost);
        }));
        wake
    }

    /// The facts every host of this editor is given beside its project: the folders of the person,
    /// in a self-test.
    pub(super) fn host_facts(&self) -> Vec<String> {
        #[cfg(feature = "self-test")]
        let facts = self
            .person
            .as_ref()
            .map(self_test_loop::SelfTestFolders::facts)
            .unwrap_or_default();
        #[cfg(not(feature = "self-test"))]
        let facts = Vec::new();
        facts
    }

    /// Begins the change to the project the window read, if one was: the editor lets go of its
    /// engine, whose loop is then asked to stop. Whether it did.
    pub(super) fn leave_for_another(&mut self) -> bool {
        let Some(running) = self.running.as_mut() else {
            return false;
        };
        let Some(next) = running.change_asked.take() else {
            return false;
        };
        let factor = running
            .session
            .settings
            .followed()
            .engine_host
            .now()
            .restart_wait_factor;
        let bound = running.session.settings.stop_bound_now() * factor;
        let ends = running.leave_engine_for_another();
        let closes = match next {
            Next::Project(project) => {
                self.options.open_project(project);
                false
            }
            Next::Nothing => true,
        };
        self.change = Some(EngineChange::after(ends, Instant::now() + bound, closes));
        true
    }

    /// Looks at the change under way, `over` saying that the engine the loop served ended. What the
    /// loop serves from now on, once: an engine, or none for a host that serves the settings alone.
    pub(super) fn follow_change(&mut self, over: bool) -> Option<Option<MainThreadEngine>> {
        // Closed meanwhile: what is left of the change ends with the editor.
        let running = self.running.as_ref()?;
        let mut change = self.change.take()?;
        let start = || {
            let hands = (Arc::clone(&running.wake), EDITOR_BESIDE);
            let project = &self.options.project;
            begin_host(&self.options, project, &self.host_facts(), hands)
        };
        let look = change.look(over, start, self.options.host_wait());
        let running = self.running.as_mut()?;
        match look {
            Look::Waits => self.change = Some(change),
            Look::Starts => {
                running.change_goes_on(ChangeStep::Starting);
                self.change = Some(change);
            }
            Look::Closes => running.project_closed(),
            Look::Serves(joined) => {
                self.system_stop.follow_next_host();
                return running.join_next(*joined);
            }
            Look::Fails(ends, why) => {
                running.host_ends.extend(ends);
                let why = why.unwrap_or_else(|| {
                    let label = Label::EngineHostNotStopped;
                    NotStarted::from(label.text(running.language).to_owned())
                });
                if change.closes {
                    // Closed all the same: the editor waits for no engine to leave a project.
                    running.log_project_refused(&why.text);
                    running.project_closed();
                    return None;
                }
                running.change_failed(why);
            }
        }
        None
    }

    /// When the loop looks at the change under way at the latest: an end or a start wakes it before.
    pub(super) fn change_due(&self) -> Option<Instant> {
        self.change.as_ref().map(|change| change.until)
    }
}

/// The window the boxes and the questions of the system open over: `main`, or, among `windows`, that
/// of the projects while no project is open (`alone`), the main one hidden.
pub(super) fn box_window_of<'a>(
    windows: &'a [EditorWindow],
    alone: bool,
    main: &'a SystemWindow,
) -> &'a SystemWindow {
    let projects = |window: &&EditorWindow| alone && window.kind() == WindowKind::Projects;
    let projects = windows.iter().find(projects);
    projects.map_or(main, |window| &window.pane.window)
}

/// Asks the scene `project` opens with ([`first_scene`]), when `due`, once nothing refuses it any
/// more: the scene of the project before may still be closing. A file opened meanwhile (one the
/// person double-clicked in the system) stays: only a scene the setting names takes its place.
fn open_first_scene_once(
    due: &mut bool,
    host: &mut Host,
    (editor, start, project): (&crate::session::Editor, &str, &Project),
) {
    if *due && editor.edits_refused().is_none() {
        *due = false;
        if start.is_empty() && editor.scene.file.is_some() {
            return;
        }
        open_scene_at_start(host, first_scene(start, project).unwrap_or_default());
    }
}

/// The scene `project` opens with: `start`, the one the setting names; else the first scene of a
/// project made by the editor, when it has it.
pub(super) fn first_scene<'a>(start: &'a str, project: &Project) -> Option<&'a str> {
    if !start.is_empty() {
        return Some(start);
    }
    let first = t3dd_project_settings::FIRST_SCENE;
    let has = project.scenes.iter().any(|scene| scene.path == first);
    has.then_some(first)
}

/// Asks the scene a project opens with (`editor.scene_file.open_at_start`, `--scene`), if it names
/// one, by its command: refused as a call is.
pub(super) fn open_first_scene(host: &mut Host, session: &Session) {
    let start = &session.settings.followed().scene_file.now().open_at_start;
    open_scene_at_start(host, start);
}

/// Asks the scene `start`, if it names one.
fn open_scene_at_start(host: &mut Host, start: &str) {
    if start.is_empty() {
        return;
    }
    let args = command::SceneOpenArgs {
        path: start.to_owned(),
        discard: false,
        outside: false,
    };
    if let Some(refused) = host.lend(command::commands::SceneOpenCommand::REF.name, &args) {
        t3dd_base::say_error!("t3dd-editor: the scene {start} is not opened at the launch");
        host.give_back(refused);
    }
}

/// The log says what the start of a host refused of the files of settings, `refused`, and went on
/// without.
pub(super) fn log_files_refused(log: &mut Log, language: Language, refused: &[FileRefused]) {
    let title = Label::SettingsFileRefused.text(language);
    for file in refused {
        log.noted(
            [title, &file.path, &file.why],
            (LogLevel::Warning, LogTopic::Project),
        );
    }
}

/// The project of the launch, which `editor` says open, did not open, for `why`: a change that
/// failed, said in `log`, the project opened last before it the one to go back to.
pub(super) fn launch_failed(
    (editor, log): (&mut crate::session::Editor, &mut Log),
    language: Language,
    why: NotStarted,
) {
    let project = editor.change.project().to_owned();
    // The folder of the launch keeps the words of the command line, a `..` or a last `/` comprised.
    let another = |known: &&String| {
        !command::commands::same_folder(Path::new(known.as_str()), Path::new(&project))
    };
    let before = editor.kept().recent_projects.iter().find(another).cloned();
    editor
        .change
        .fail_at_launch(project, before.unwrap_or_default(), why);
    let said = editor.change.error_said(language);
    log.noted(
        [Label::ProjectOpen.text(language), &said, ""],
        (LogLevel::Error, LogTopic::Project),
    );
}

/// Serves `session` and `host` with the host of `link` from now on: its registry, then its settings,
/// the agents allowed no more than the last entry point, of `before`, allowed them.
/// The entry point of the editor, closed, with what the next one of its own opens with; why the
/// host cannot be joined otherwise.
fn serve_with(
    (host, session): (&mut Host, &mut Session),
    (link, served): (&mut EngineHostLink, &mut Served),
    (wake, before): (&Arc<HostWake>, &OwnLink),
    language: Language,
) -> Result<OwnLink, String> {
    let track = served
        .track
        .take()
        .ok_or_else(|| Label::EngineHostAbsent.text(language).to_owned())?;
    // Read by the bridge once the track is taken, which joining the host does.
    if let (Some(values), Some(before)) = (&served.entry, &before.last) {
        values.keep_within(before);
    }
    host.join_engine(session, track, wake)?;
    let settings = &mut session.settings;
    settings.serve_on(Arc::clone(&served.follows), served.system_ui_on);
    settings.serve(link);
    let values = served.entry.take();
    Ok(OwnLink {
        last: values.clone().or_else(|| before.last.clone()),
        ..OwnLink::of(values)
    })
}

impl Running {
    /// Goes on alone for the time of a change: the calls that waited played and answered, then
    /// everything held of the engine let go of. What of it is still to end.
    fn leave_engine_for_another(&mut self) -> Vec<HostEnd> {
        self.play_calls_waiting();
        self.own_link.close();
        self.leave_consent();
        self.engine_window = None;
        if let Err(why) = self.let_go_of_engine() {
            // Its registry refuses every call; the next one takes its place all the same.
            t3dd_base::say_error!("t3dd-editor: the editor has no commands for now: {why}");
        }
        crate::answering::run_apart();
        let why = Label::ProjectStopping.text(self.language).to_owned();
        self.session.settings.leave_host(why);
        let link = self.host_link.take();
        let mut ends = std::mem::take(&mut self.host_ends);
        ends.extend(link.and_then(EngineHostLink::into_end));
        self.change_goes_on(ChangeStep::Stopping);
        ends
    }

    /// Plays the calls that wait on the track, within `editor.engine_host.close_boundaries`, and
    /// reads the answers of the window's.
    fn play_calls_waiting(&mut self) {
        let turns = self
            .session
            .settings
            .followed()
            .engine_host
            .now()
            .close_boundaries;
        // What is left past them is answered by the end of the track.
        let _left = self.host.play_waiting(&mut self.session, turns);
        self.read_answers();
    }

    /// The change goes on to `step`: the view and the status bar say it.
    fn change_goes_on(&mut self, step: ChangeStep) {
        self.session.editor.change.goes_on(step);
        self.show_change();
    }

    /// Shows the step of the change in the view and in the status bar.
    pub(super) fn show_change(&mut self) {
        let said = self.session.editor.change.step().said();
        self.inputs.documents.wait_for(said);
        self.sync_front();
        self.layer_stale = true;
        self.overlays_stale = true;
        self.woken = true;
    }

    /// The editor serves with the host of `link` from now on: its registry, its settings, its window
    /// lent again, then the project shown and its first scene opened. What the loop serves; nothing
    /// when the host cannot be joined, the change failed.
    fn join_next(
        &mut self,
        (mut link, mut served): (EngineHostLink, Served),
    ) -> Option<Option<MainThreadEngine>> {
        self.play_calls_waiting();
        let engine = served.engine.take();
        let files_refused = std::mem::take(&mut served.files_refused);
        let joined = serve_with(
            (&mut self.host, &mut self.session),
            (&mut link, &mut served),
            (&self.wake, &self.own_link),
            self.language,
        );
        match joined {
            Ok(own_link) => self.own_link = own_link,
            Err(why) => {
                self.host_ends.extend(link.into_end());
                drop(served);
                if let Some(engine) = engine {
                    // It never ran.
                    let _report = engine.stop();
                }
                self.change_failed(why.into());
                return None;
            }
        }
        log_files_refused(&mut self.log, self.language, &files_refused);
        self.window_ask = engine.as_ref().map(|_| WindowAsk::new(served.system_ui_on));
        self.not_lent = None;
        self.host_link = Some(link);
        self.ask_engine_window();
        self.leave_consent();
        self.debugging.try_again();
        let project = self.session.editor.change.project().to_owned();
        self.session.editor.change.serves(project.clone(), false);
        self.show_change();
        self.note_project_open(project);
        // The scene that came back with its tab is the first one.
        self.first_scene_due =
            !self.session.editor.tabs.returned() && self.tab_asks.scene_after.is_none();
        self.follow_engine_window();
        Some(engine)
    }

    /// The project did not open, for `why`: said in the log and in a question, the editor going on
    /// without an engine; a program reads it at the entry point the editor opens itself.
    fn change_failed(&mut self, why: NotStarted) {
        self.session.settings.leave_host(why.text.clone());
        self.first_scene_due = false;
        self.session.editor.change.fail(why);
        let said = self.session.editor.change.error_said(self.language);
        self.log_project_refused(&said);
        self.change_ask_due = !self.quiet;
        self.go_on_without_engine();
    }

    /// The entry point the editor opens itself serves the programs, no engine doing so any more.
    fn go_on_without_engine(&mut self) {
        let registry = self.host.shared_registry();
        if let Err(why) = self.own_link.open(registry, &self.wake) {
            t3dd_base::say_error!("t3dd-editor: the editor opens no entry point: {why}");
        }
        self.follow_link();
        self.show_change();
    }

    /// The engine of the project closed ended: no project is open. The window of the projects takes
    /// the place of the main one ([`Self::follow_no_project`]), or the editor quits
    /// (`editor.project.after_last_close`); never at the launch, which nothing closed.
    fn project_closed(&mut self) {
        let followed = self.session.settings.followed().project.now();
        let next = ways_out::after_last_close(followed.after_last_close, self.opens_on_none);
        let why = Label::RefusedNoProject.text(self.language).to_owned();
        self.session.settings.leave_host(why);
        self.first_scene_due = false;
        self.session.editor.change.close();
        self.project = Project::named(std::path::Path::new(""));
        self.stale_panel(PanelId::Files);
        self.go_on_without_engine();
        if let Some(quits) = next {
            self.call(quits, Source::Window);
        }
        self.opens_on_none = false;
    }

    /// The close of the project asked goes on once nothing holds it ([`Self::holds_change`]): its
    /// scene closes, then its engine is left at the end of the turn. A change made since it was asked
    /// gives it up, and the person is asked what becomes of it.
    pub(super) fn follow_project_close(&mut self) {
        let editor = &self.session.editor;
        if editor.change.step() != ChangeStep::Closing || self.change_asked.is_some() {
            return;
        }
        let holds = self.holds_change();
        let editor = &mut self.session.editor;
        editor.change.wait_for(holds);
        if holds != crate::project_change::NOTHING {
            return;
        }
        let (unsaved, point) = (editor.history.unsaved(), editor.history.point());
        if !editor.change.admits(unsaved, point) {
            editor.change.give_up_close();
            self.close_project(Source::Window);
            return;
        }
        editor.scene.open_asked = Some(None);
        editor.scene.forgetting = true;
        self.change_asked = Some(Next::Nothing);
        self.woken = true;
    }

    /// Shows the window of the projects in place of the main one while no project is open, and the
    /// main one again, over the others, once a project is.
    pub(super) fn follow_no_project(&mut self) {
        let alone = self.opens_on_none || self.session.editor.change.closed();
        if self.alone != alone {
            self.alone = alone;
            if self.shown {
                self.window.set_visible(!alone);
            }
            if self.session.editor.kept().windows[WindowKind::Projects.rank()] != alone {
                self.call(Action::Window(WindowKind::Projects, alone), Source::Window);
            }
            if !alone {
                bring_front(&self.window, self.quiet);
            }
            self.layer_stale = true;
            self.woken = true;
        }
        if self.hide_example_due && self.host_link.is_some() {
            self.hide_example_due = false;
            self.apply_settings(&[(
                crate::settings::ProjectSettings::SHOW_EXAMPLE_NAME.to_owned(),
                false.to_string(),
            )]);
        }
    }

    /// The window the boxes and the questions of the system open over ([`box_window_of`]).
    pub(super) fn box_window(&self) -> &SystemWindow {
        box_window_of(&self.windows, self.alone, &self.window)
    }

    /// Asks the first scene of the project, when it is due.
    pub(super) fn follow_first_scene(&mut self) {
        let start = &self
            .session
            .settings
            .followed()
            .scene_file
            .now()
            .open_at_start;
        let scene = (&self.session.editor, start.as_str(), &self.project);
        open_first_scene_once(&mut self.first_scene_due, &mut self.host, scene);
    }

    /// Asks the person what follows a project that did not open, once no other box or question of
    /// the system is open, and does it: open it again, go back to the project before, or go on
    /// without an engine. When the engine of the project before still serves, only says it.
    pub(super) fn follow_change_ask(&mut self) {
        if self
            .change_notice
            .as_mut()
            .and_then(Pending::answer)
            .is_some()
        {
            self.change_notice = None;
            self.woken = true;
        }
        if let Some((answer, asked)) = answered(&mut self.change_ask) {
            self.woken = true;
            let change = &self.session.editor.change;
            // A program asked another project under the question.
            if change.step() != ChangeStep::Failed || change.asked() != asked {
                return;
            }
            let folder = match answer {
                Keep::Save => change.project(),
                Keep::Discard => change.served(),
                Keep::Stay => return,
            };
            self.open_project(folder.to_owned(), Source::Menu);
            return;
        }
        if !self.change_ask_due || self.system_box_open() {
            return;
        }
        self.change_ask_due = false;
        let change = &self.session.editor.change;
        // Another was asked meanwhile.
        if change.step() != ChangeStep::Failed {
            return;
        }
        let language = self.language;
        let filled = |label: Label, word: &str| labels::filled(label.text(language), &[word]);
        let title = filled(
            Label::ProjectFailedTitle,
            &Project::named(std::path::Path::new(change.project())).name,
        );
        if !change.no_engine() {
            let close = Label::SetOk.text(language);
            let said = change.error_said(language);
            let said = (title.as_str(), said.as_str());
            self.change_notice = Some(asks::notice(said, close, self.box_window()));
            return;
        }
        let question = asks::SaveQuestion {
            title,
            message: filled(Label::ProjectFailedMessage, &change.error_said(language)),
            save: Label::TryAgain.text(language),
            // A first launch knows no project to go back to.
            discard: (!change.served().is_empty()).then(|| Label::ProjectBack.text(language)),
            discard_loses: false,
            stay: Label::ProjectStay.text(language),
        };
        let asked = change.asked();
        self.change_ask = Some((asks::save_alert(&question, self.box_window()), asked));
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::Weak;
    use std::sync::mpsc::{Receiver, Sender, channel};

    use t3dd_base::Nanos;
    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT};
    use t3dd_command::{Registry, Status};
    use t3dd_math::PAIR_PARTS;
    use t3dd_platform::conformance::{NativeLog, ReferenceBackend, one_display};
    use t3dd_platform::{
        HeaderMoment, LoopTraits, NativeWindowId, NativeWindows, PumpHost, WindowBackend,
    };

    use super::super::hosted::Module;
    use super::*;
    use crate::engine_host::arguments;
    use crate::engine_settings::EngineSettings;
    use crate::link::tests::{
        announced_whole, announcement_under, answered_by, answered_on, answered_to_agent,
        client_held_to, client_of,
    };
    use crate::session::StepRate;
    use crate::swarm::BASE_ENTITIES;
    use crate::test_kit::{HostTestFolder, WHOLE_WALK, box_made, chosen, host_turn, played, until};

    /// Fixed (test): the rate of the steps of the session.
    const RATE_HZ: u32 = 60;

    /// What the thread of the test tells the loop.
    pub(in crate::app) enum Told {
        /// Open the project of this folder, its host given these facts.
        Open(std::path::PathBuf, Vec<String>),
        /// Open the project of this folder in a tab, or show it again; the one shown is kept in its
        /// own, or its tab closes (false).
        Tab(std::path::PathBuf, Vec<String>, bool),
        /// Close the project open, the loop going on.
        CloseProject,
        /// Draw this many images of the view of the project shown, a step of its world each, and say the
        /// microseconds the middle one took.
        Draw(usize, Sender<u128>),
        Close,
    }

    /// What the loop says of itself: the registry it serves, or why a project did not open.
    pub(in crate::app) enum Said {
        Serves(Weak<Registry>, bool),
        Failed(String),
        Closed,
    }

    /// Whether the registry of an engine that is over is let go of by all. A host never waits for the
    /// thread of its entry point (`RunningModule::stop`): asked to stop, it closes its connections and
    /// removes its files, then lets go of the registry, a moment after the engine is over.
    fn let_go(registry: &Weak<Registry>) -> bool {
        until(|| registry.strong_count() == 0)
    }

    /// The loop of the editor less its windows: its session, the engine it serves, the change of its
    /// project, by the same steps as [`App`].
    struct Program {
        module: Module,
        host: Host,
        session: Session,
        link: Option<EngineHostLink>,
        change: Option<EngineChange>,
        asked: (std::path::PathBuf, Vec<String>),
        own_link: OwnLink,
        wake: Arc<HostWake>,
        told: Receiver<Told>,
        said: Sender<Said>,
        closes: bool,
        /// The entity made before the first change: the session outlives every engine.
        made: t3dd_ecs::EntityHandle,
        /// Whether that entity stood, not saved, as the loop closed.
        kept: bool,
        /// How many turns the loop took while a change was under way, its commands answered.
        turns_of_changes: u64,
    }

    impl Program {
        /// Leaves the engine, for another project or, when it `closes`, for none.
        fn leave(&mut self, closes: bool) -> Result<(), String> {
            self.own_link.close();
            if let Some(alone) = self.host.leave_engine(&self.wake)? {
                self.host.go_on_alone(&mut self.session, alone);
            }
            crate::answering::run_apart();
            self.session.settings.leave_host("a change".to_owned());
            let end = self.link.take().and_then(EngineHostLink::into_end);
            let until = Instant::now() + TEST_WAIT_LIMIT;
            self.change = Some(EngineChange::after(
                end.into_iter().collect(),
                until,
                closes,
            ));
            self.module.ask_stop();
            Ok(())
        }

        fn follow(&mut self) -> Result<(), String> {
            let over = self.module.is_over();
            let Some(mut change) = self.change.take() else {
                return Ok(());
            };
            // The editor answers its own commands meanwhile, whatever the engine does.
            let asked = played(&mut self.host, &mut self.session, Action::ChooseNone);
            assert!(asked.is_some_and(|status| status != Status::Failed));
            self.turns_of_changes += 1;
            let start = || {
                HostStart::begin(
                    arguments(&self.asked.0, &[], &self.asked.1),
                    (TEST_WAIT_LIMIT, TEST_WAIT_LIMIT),
                    &crate::engine_settings::FOLLOWED,
                    (Arc::clone(&self.wake), EDITOR_BESIDE),
                )
            };
            match change.look(over, start, TEST_WAIT_LIMIT) {
                Look::Waits | Look::Starts => self.change = Some(change),
                Look::Closes => {
                    self.own_link
                        .open(self.host.shared_registry(), &self.wake)?;
                    self.session.editor.change.close();
                    let _sent = self.said.send(Said::Closed);
                }
                Look::Serves(joined) => {
                    let (mut link, mut served) = *joined;
                    let engine = served.engine.take();
                    self.own_link = serve_with(
                        (&mut self.host, &mut self.session),
                        (&mut link, &mut served),
                        (&self.wake, &self.own_link),
                        Language::English,
                    )?;
                    self.link = Some(link);
                    let registry = Arc::downgrade(self.host.shared_registry());
                    let _sent = self.said.send(Said::Serves(registry, engine.is_some()));
                    self.module.serve_engine(engine);
                }
                Look::Fails(ends, why) => {
                    assert!(ends.into_iter().all(HostEnd::finish), "nothing left");
                    self.own_link
                        .open(self.host.shared_registry(), &self.wake)?;
                    let why = why.unwrap_or_default();
                    let asked = self.asked.0.display().to_string();
                    let change = &mut self.session.editor.change;
                    change.fail_at_launch(asked, String::new(), why.clone());
                    let _sent = self.said.send(Said::Failed(why.text));
                }
            }
            Ok(())
        }
    }

    impl PumpHost for Program {
        fn on_event(&mut self, _: &PlatformEvent<'_>, _: Nanos) {}

        fn take_requests(&mut self, out: &mut dyn NativeWindows) {
            self.wake.lower();
            while let Ok(told) = self.told.try_recv() {
                match told {
                    Told::Open(folder, facts) => {
                        self.asked = (folder, facts);
                        self.leave(false).unwrap_or_else(|why| panic!("{why}"));
                    }
                    Told::Tab(folder, facts, parks) => {
                        self.session.editor.tabs.asked(parks, !parks);
                        let session = &mut self.session;
                        crate::tabs::change_to(session, &folder, RATE_HZ)
                            .unwrap_or_else(|why| panic!("{why}"));
                        session.editor.scene.in_project(folder.clone());
                        drop(session.editor.tabs.take_left());
                        self.asked = (folder, facts);
                        self.leave(false).unwrap_or_else(|why| panic!("{why}"));
                    }
                    Told::Draw(images, took) => {
                        let _sent = took.send(middle_image(&mut self.session, images));
                    }
                    Told::CloseProject => {
                        self.leave(true).unwrap_or_else(|why| panic!("{why}"));
                    }
                    Told::Close => {
                        // Read while the last engine serves. The choice was let go of by the
                        // commands of the changes: the entity is chosen again.
                        let choose = Action::Choose(self.made);
                        let _chosen = played(&mut self.host, &mut self.session, choose);
                        self.kept = chosen(&self.session) == self.made
                            && self.session.editor.history.unsaved();
                        self.closes = true;
                    }
                }
            }
            self.module.follow();
            self.module.serve(|host| host.take_requests(out));
            let _left = self.module.leave_when_asked(out);
            if let Some(link) = self.link.as_mut() {
                self.session.settings.serve(link);
            }
            self.host.boundary(&mut self.session);
            while let Some(answer) = self.host.answer() {
                self.host.give_back(answer);
            }
            self.follow().unwrap_or_else(|why| panic!("{why}"));
        }

        fn header_moment(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId, _: HeaderMoment) {
        }

        fn header_pointer(
            &mut self,
            _: &mut dyn NativeWindows,
            _: NativeWindowId,
            _: Option<[f64; PAIR_PARTS]>,
        ) {
        }

        fn header_pressed(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId) -> bool {
            false
        }

        fn header_released(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId) {}

        fn header_second(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId, _: bool) -> bool {
            false
        }

        fn displays_notified(&mut self) {}

        /// Looked at without a rest: the turns of the loop are what the test counts.
        fn next_turn_due(&self) -> Option<Nanos> {
            let pause = t3dd_base::NanoDuration::from_duration(TEST_PAUSE);
            Some(self.module.now().saturating_add(pause))
        }

        fn now(&self) -> Nanos {
            self.module.now()
        }

        fn leave_asked(&self) -> bool {
            self.closes
        }

        fn exiting(&mut self, out: &mut dyn NativeWindows) {
            self.module.leave(out);
        }
    }

    /// Runs the loop of a [`Program`] on its thread, without an engine at first; `act` tells it what
    /// to open and hears what it says, on the thread of the test. What the loop leaves: whether the
    /// entity made at first stands, not saved, and the turns its changes took.
    pub(in crate::app) fn in_a_loop(
        act: impl FnOnce(&Sender<Told>, &Receiver<Said>),
    ) -> (bool, u64) {
        let (tell, told) = channel();
        let (says, said) = channel();
        let ran = std::thread::spawn(move || {
            let displays = vec![one_display()];
            let backend = Box::new(ReferenceBackend::new(NativeLog::default(), displays).0);
            let traits = LoopTraits::of(&*backend);
            let (wake, waker) = (HostWake::new(), traits.waker());
            wake.aim(Box::new(move || waker.wake()));
            let swarm = Swarm::new(BASE_ENTITIES, Some(RATE_HZ))
                .unwrap_or_else(|error| panic!("a world: {error}"));
            let rate = StepRate {
                hz: RATE_HZ,
                follows_assumed: false,
            };
            let settings = EngineSettings::without_host("not yet".to_owned());
            let (mut host, mut session) = Host::open(swarm, (rate, settings), None, &wake)
                .unwrap_or_else(|why| panic!("the session: {why}"));
            let made = box_made(&mut host, &mut session);
            let mut program = Program {
                module: Module::new(traits, None),
                host,
                session,
                link: None,
                change: None,
                asked: (std::path::PathBuf::new(), Vec::new()),
                own_link: OwnLink::default(),
                wake,
                told,
                said: says,
                closes: false,
                made,
                kept: false,
                turns_of_changes: 0,
            };
            assert!(backend.run(&mut program).is_ok(), "the loop ran");
            if let Some(link) = program.link.take() {
                assert!(link.stop_within(TEST_WAIT_LIMIT), "the last host ends");
            }
            assert_eq!(program.module.finish(), Ok(()), "the last engine ends well");
            (program.kept, program.turns_of_changes)
        });
        act(&tell, &said);
        let _told = tell.send(Told::Close);
        match ran.join() {
            Ok(left) => left,
            Err(failed) => std::panic::resume_unwind(failed),
        }
    }

    /// The registry of the engine that serves, once it does.
    pub(in crate::app) fn serves(said: &Receiver<Said>) -> Weak<Registry> {
        match said.recv_timeout(TEST_WAIT_LIMIT) {
            Ok(Said::Serves(registry, engine)) => {
                assert!(engine, "a conductor beside the editor");
                registry
            }
            Ok(Said::Failed(why)) => panic!("the project opens: {why}"),
            Ok(Said::Closed) => panic!("the project opens, not closes"),
            Err(error) => panic!("the loop says it: {error}"),
        }
    }

    /// A project made by the editor has an engine as any other, which reads its settings without a
    /// refusal, and its first scene is the one it opens with, unless the setting names another. Faults
    /// posed: a file of settings without its format → the engine does not start; the first scene not
    /// looked for → a new project opens on the scene of example.
    #[test]
    fn a_project_made_opens_with_an_engine_on_its_first_scene() {
        use t3dd_project_settings::{FIRST_SCENE, NewProject, StartScene};
        let mut turn = host_turn();
        let place = turn.alone();
        let made = NewProject::new("Castle", place.project(), StartScene::Empty)
            .unwrap_or_else(|why| panic!("{why:?}"));
        assert!(made.create(None).is_ok());
        let (kept, _) = in_a_loop(|tell, said| {
            let _told = tell.send(Told::Open(made.folder(), place.facts_with_runtime()));
            let _engine = serves(said);
        });
        assert!(kept, "the session as it was");
        let found = panels::project_found(&made.folder(), WHOLE_WALK)
            .unwrap_or_else(|why| panic!("{why:?}"));
        assert_eq!(first_scene("", &found), Some(FIRST_SCENE));
        assert_eq!(
            first_scene("Hall.scene.toml", &found),
            Some("Hall.scene.toml")
        );
        assert_eq!(first_scene("", &Project::named(&made.folder())), None);
    }

    /// Several projects are opened one after the other in one loop: each engine is over before the
    /// next serves, its registry let go of whole and its entry point gone soon after; the loop turns and
    /// answers its commands meanwhile; the session, what is not saved comprised, outlives them all.
    /// Faults posed: the graphs the stop left kept as the thread of the loop detaches → the registry
    /// never let go; the next host started before the end of the one before → refused by the facade.
    #[test]
    fn projects_opened_in_turn_leave_nothing_of_the_engines_before() {
        const OPENED: usize = 10;
        let mut turn = host_turn();
        let folders: Vec<HostTestFolder> = (0..OPENED).map(|_| turn.alone()).collect();
        let (kept, turns) = in_a_loop(|tell, said| {
            let mut before: Option<(Weak<Registry>, &Path)> = None;
            let runtimes: Vec<_> = folders.iter().map(HostTestFolder::runtime).collect();
            for (folder, runtime) in folders.iter().zip(&runtimes) {
                let _told = tell.send(Told::Open(folder.project(), folder.facts_with_runtime()));
                let registry = serves(said);
                assert!(
                    until(|| announcement_under(runtime).is_some()),
                    "its entry point opens"
                );
                if let Some((left, runtime)) = before.replace((registry, runtime)) {
                    assert!(let_go(&left), "nothing holds the one before");
                    assert!(
                        until(|| announcement_under(runtime).is_none()),
                        "its files gone"
                    );
                }
            }
        });
        assert!(kept, "the session as it was");
        assert!(turns > u64::try_from(OPENED).unwrap_or(u64::MAX), "{turns}");
    }

    /// Three projects open in tabs, one engine at any time: the registry of each engine before is let
    /// go of whole once the next serves, a conductor beside each; the first, shown again, has its entity
    /// not saved. Then a tab opened and closed ten times leaves no engine, and the memory the tags count
    /// no higher than after the first ones. Faults posed: the scene of the project shown not kept in
    /// its tab → its entity gone at the return; the places closed kept → the memory rises each time.
    #[test]
    fn three_projects_in_tabs_have_one_engine_and_ten_tabs_leave_no_memory() {
        const PROJECTS: usize = 3;
        const TIMES: usize = 10;
        /// Fixed (test): the times after which what is made once is made.
        const WARM: usize = 3;
        let mut turn = host_turn();
        let folders: Vec<HostTestFolder> = (0..PROJECTS).map(|_| turn.alone()).collect();
        let (kept, _) = in_a_loop(|tell, said| {
            let mut before: Option<Weak<Registry>> = None;
            let mut shows = |folder: &HostTestFolder, parks: bool| {
                let (project, facts) = (folder.project(), folder.facts_with_runtime());
                let _told = tell.send(Told::Tab(project, facts, parks));
                let registry = serves(said);
                if let Some(left) = before.replace(registry) {
                    assert!(let_go(&left), "one engine alone");
                }
            };
            for folder in &folders {
                shows(folder, true);
            }
            let [first, _, last] = &folders[..] else {
                panic!("three projects");
            };
            shows(first, true);
            let mut held = Vec::new();
            for _ in 0..TIMES {
                shows(last, true);
                shows(first, false);
                held.push(t3dd_alloc::tagged_bytes());
            }
            assert_memory_falls_back(&held, WARM);
        });
        assert!(kept, "the first project as it was left");
    }

    /// The time, in microseconds, the middle one of `images` images of the world of `session` takes: its
    /// step, and the whole view of a full screen the processor draws, off the screen.
    fn middle_image(session: &mut Session, images: usize) -> u128 {
        /// Fixed (test): the size of the view, that of a full screen, two pixels to the point.
        const VIEW: (u32, u32) = (3840, 2160);
        let pixels = t3dd_controls::canvas::pixel_count(VIEW.0, VIEW.1);
        let mut canvas = t3dd_controls::canvas::Canvas::with_capacity(pixels);
        canvas.resize(VIEW.0, VIEW.1);
        let view = Rect::new(0, 0, i64::from(VIEW.0), i64::from(VIEW.1));
        let mut space = Space::new(pixels, &crate::settings::ViewSettings::default());
        let camera = space::Camera::start();
        let shot = Shot {
            camera: &camera,
            grid_step: crate::theme::chart().grid_step,
            chosen: None,
            others: &[],
            rectangle: None,
            towards_light: None,
            handles: None,
            lit: None,
        };
        let mut times: Vec<u128> = (0..images)
            .map(|_| {
                let from = Instant::now();
                let stepped = session.swarm.step_and_draw(|_| Ok(()));
                assert_eq!(stepped, Ok(()));
                let drawn = space.draw(&mut canvas, view, 2.0, &mut session.swarm, &shot);
                assert_eq!(drawn, Ok(()));
                from.elapsed().as_micros()
            })
            .collect();
        times.sort_unstable();
        times[times.len() / 2]
    }

    /// The images a second the processor can make of the project shown, alone, then with two others
    /// kept in their tabs: the same but for the noise, one engine running in both. The view is the one
    /// the processor draws, off the screen: neither the card nor the pace of a screen is in it. A
    /// measure, run by its name in calm, built for release.
    #[test]
    #[ignore = "a measure, built for release: cargo test --release -p t3dd_editor --lib --config profile.release.package.t3dd_base.debug-assertions=true _costs_the_ -- --ignored --nocapture"]
    fn an_image_costs_the_same_with_three_projects_open() {
        /// Fixed (test): the projects open at the end.
        const PROJECTS: usize = 3;
        /// Fixed (test): the images of each figure.
        const IMAGES: usize = 301;
        let mut turn = host_turn();
        let folders: Vec<HostTestFolder> = (0..PROJECTS).map(|_| turn.alone()).collect();
        in_a_loop(|tell, said| {
            let shows = |folder: &HostTestFolder| {
                let (project, facts) = (folder.project(), folder.facts_with_runtime());
                let _told = tell.send(Told::Tab(project, facts, true));
                let _engine = serves(said);
            };
            let image = |projects: usize| {
                let (says, drawn) = channel();
                let _told = tell.send(Told::Draw(IMAGES, says));
                let Ok(took) = drawn.recv_timeout(TEST_WAIT_LIMIT) else {
                    panic!("the images are drawn");
                };
                let rate = 1_000_000 / took.max(1);
                println!("{projects} open: {took} µs an image, {rate} images a second");
            };
            shows(&folders[0]);
            image(1);
            for folder in &folders[1..] {
                shows(folder);
            }
            // The same project as before, the others kept.
            shows(&folders[0]);
            image(PROJECTS);
        });
    }

    /// The time a tab whose engine was stopped takes to be served again, and the memory each project
    /// kept in its tab holds, which the tags count: the median, the least and the most of
    /// [`RETURNS`] returns. The window, its panels and its first image are not in it. A measure, run
    /// by its name in calm, built for release.
    #[test]
    #[ignore = "a measure, built for release: cargo test --release -p t3dd_editor --lib --config profile.release.package.t3dd_base.debug-assertions=true _costs_the_ -- --ignored --nocapture"]
    fn a_return_to_a_tab_costs_the_start_of_an_engine() {
        /// Fixed (test): the projects open.
        const PROJECTS: usize = 4;
        /// Fixed (test): the returns measured.
        const RETURNS: usize = 20;
        let mut turn = host_turn();
        let folders: Vec<HostTestFolder> = (0..PROJECTS).map(|_| turn.alone()).collect();
        in_a_loop(|tell, said| {
            let shows = |folder: &HostTestFolder| {
                let (project, facts) = (folder.project(), folder.facts_with_runtime());
                let from = Instant::now();
                let _told = tell.send(Told::Tab(project, facts, true));
                let _engine = serves(said);
                from.elapsed().as_micros()
            };
            let mut held = Vec::new();
            for folder in &folders {
                shows(folder);
                held.push(t3dd_alloc::tagged_bytes());
            }
            let mut times: Vec<u128> = folders.iter().cycle().take(RETURNS).map(shows).collect();
            times.sort_unstable();
            let (least, middle, most) = (times[0], times[RETURNS / 2], times[RETURNS - 1]);
            println!("return: {middle} µs, from {least} to {most}");
            println!("bytes counted, one project more each time: {held:?}");
            println!("entities a project keeps: {BASE_ENTITIES}");
            // The loop closes on the project its entity was made in.
            shows(&folders[0]);
        });
    }

    /// The memory the tags count comes back to no more than the most of the first `warm` readings of
    /// `held`. Awaited, not read once: the stop of an engine waits for no worker of service at rest,
    /// which gives its arena back as it leaves, at the first core it gets. What is kept for good never
    /// comes back.
    fn assert_memory_falls_back(held: &[u64], warm: usize) {
        let most = held[..warm].iter().max().copied();
        assert!(
            until(|| Some(t3dd_alloc::tagged_bytes()) <= most),
            "the memory rises: {held:?}"
        );
    }

    /// The threads of this program, as the system counts them.
    #[cfg(target_os = "macos")]
    fn threads() -> usize {
        let own = std::process::id().to_string();
        let listed = std::process::Command::new("/bin/ps")
            .args(["-M", "-p", &own])
            .output();
        let listed = listed.unwrap_or_else(|why| panic!("the threads are listed: {why}"));
        // Its first line names the columns.
        let count = String::from_utf8_lossy(&listed.stdout).lines().count();
        assert!(count > 1, "this program has a thread");
        count - 1
    }

    /// A project opened and closed ten times leaves no thread and no memory: no more of each than
    /// after the first times. Fault posed: a thread left waiting at each close of the entry point
    /// the editor opens itself → a thread more each time.
    #[cfg(target_os = "macos")]
    #[test]
    fn ten_projects_opened_and_closed_leave_no_thread_and_no_memory() {
        const TIMES: usize = 10;
        /// Fixed (test): the times after which what is made once is made.
        const WARM: usize = 3;
        let mut turn = host_turn();
        let folder = turn.alone();
        let (kept, _) = in_a_loop(|tell, said| {
            let mut held = Vec::new();
            for _ in 0..TIMES {
                let _told = tell.send(Told::Open(folder.project(), folder.facts_with_runtime()));
                let engine = serves(said);
                let _told = tell.send(Told::CloseProject);
                assert!(matches!(
                    said.recv_timeout(TEST_WAIT_LIMIT),
                    Ok(Said::Closed)
                ));
                assert!(let_go(&engine), "the engine is over");
                held.push((threads(), t3dd_alloc::tagged_bytes()));
            }
            println!("threads and bytes after each close: {held:?}");
            let most = held[..WARM].iter().map(|(threads, _)| *threads).max();
            // A thread asked to stop ends a moment after.
            assert!(until(|| Some(threads()) <= most), "threads rise: {held:?}");
            let held: Vec<_> = held.iter().map(|(_, bytes)| *bytes).collect();
            assert_memory_falls_back(&held, WARM);
        });
        assert!(kept, "the session as it was");
    }

    /// A project closed, as many times as another opens: its engine is over, its registry let go of,
    /// no host starts after it; the loop goes on, a program reads `closed`, lists the projects, is
    /// refused what edits one, and another project opens from there. Faults posed: a host started
    /// again after the close → an engine runs for nobody; the edits not refused → a program works on
    /// a project that is not there.
    #[test]
    fn a_project_closed_leaves_no_engine_and_another_opens() {
        const CLOSED: usize = 10;
        let mut turn = host_turn();
        let folder = turn.alone();
        let runtime = folder.runtime();
        let (kept, _) = in_a_loop(|tell, said| {
            for _ in 0..CLOSED {
                let _told = tell.send(Told::Open(folder.project(), folder.facts_with_runtime()));
                let engine = serves(said);
                let _told = tell.send(Told::CloseProject);
                match said.recv_timeout(TEST_WAIT_LIMIT) {
                    Ok(Said::Closed) => {}
                    Ok(_) => panic!("nothing starts after a close"),
                    Err(error) => panic!("the loop says it: {error}"),
                }
                assert!(let_go(&engine), "the engine is over");
                assert!(until(|| announced_whole(&runtime).is_some()));
                let own = announced_whole(&runtime).unwrap_or_default();
                let change = answered_by(&own, "editor.project.get_change", "{}");
                assert_eq!(change["result"]["state"], "closed", "{change}");
                let listed = answered_by(&own, "editor.project.list", "{}");
                assert!(listed["result"]["projects"].is_array(), "{listed}");
                let refused = answered_by(&own, "editor.entity.create", "{}");
                assert_eq!(refused["error"]["code"], "editor.no_project", "{refused}");
            }
        });
        assert!(kept, "the session as it was");
    }

    /// An entry point of the editor that cannot open its files does so at the next try, on the same
    /// registry. Fault posed: the entry let go of when it does not open → its doorbell taken for ever.
    #[test]
    fn an_entry_point_that_did_not_open_opens_at_the_next_try() {
        let folder = t3dd_base::test_support::TestFolder::new("ol");
        let taken = folder.path().join("taken");
        assert!(std::fs::write(&taken, "a file").is_ok());
        let values = |dir: &Path| Some(EntryValues::in_folder(dir.display().to_string()));
        let registry = crate::session::own_registry(RATE_HZ).unwrap_or_else(|why| panic!("{why}"));
        let wake = HostWake::new();
        let mut own = OwnLink::of(values(&taken));
        assert!(own.open(&registry, &wake).is_err(), "a file, not a folder");
        assert!(!own.serves());
        own.values = values(&folder.path().join("run"));
        assert_eq!(own.open(&registry, &wake), Ok(()));
        assert!(own.serves());
        own.close();
    }

    /// A project whose engine does not start leaves the loop alive, says why, and lets a program read
    /// it and the person open another: the entry point the editor opens itself answers
    /// `editor.project.get_change`, and is gone once the next engine serves; what the person took
    /// back from the agents while the engine served stays taken back there; nothing holds the engine
    /// before, though none took its place. Faults posed: the service of its header kept → its
    /// registry held until another engine starts; the end of the thread of its entry point not
    /// waited for → at times, it removes the files of the next one; no entry point of its own → nothing answers; its values those of the start of the engine → an agent
    /// has its scopes again.
    #[test]
    fn a_project_that_does_not_start_is_said_and_another_opens() {
        let mut turn = host_turn();
        let (good, bad) = (turn.alone(), turn.alone());
        let runtime = good.runtime();
        let (kept, _) = in_a_loop(|tell, said| {
            let _told = tell.send(Told::Open(good.project(), good.facts_with_runtime()));
            let first = serves(said);
            assert!(until(|| announced_whole(&runtime).is_some()));
            let served = announced_whole(&runtime).unwrap_or_default();
            let reads = |at: &Path| {
                let read = answered_to_agent(at, "editor.project.get_change", "{}");
                read["result"].is_object()
            };
            assert!(reads(&served), "an agent reads");
            let taken_back = r#"{"name":"link.grants","value":"[]"}"#;
            let set = answered_by(&served, "setting.set", taken_back);
            assert_eq!(set["status"], "done", "{set}");
            assert!(until(|| !reads(&served)), "the engine follows");
            let missing = bad.project().join("no-such-folder");
            // Tried again too: what the first failure opened serves the second.
            for _ in 0..2 {
                let _told = tell.send(Told::Open(missing.clone(), bad.facts_with_runtime()));
                match said.recv_timeout(TEST_WAIT_LIMIT) {
                    Ok(Said::Failed(why)) => assert!(why.contains("no-such-folder"), "{why}"),
                    Ok(Said::Serves(..) | Said::Closed) => panic!("the start is refused"),
                    Err(error) => panic!("the loop says it: {error}"),
                }
                assert!(let_go(&first), "the one before is over");
                assert!(until(|| announced_whole(&runtime).is_some()));
                let own = announced_whole(&runtime).unwrap_or_default();
                let change = answered_by(&own, "editor.project.get_change", "{}");
                assert_eq!(change["result"]["state"], "failed", "{change}");
                assert_ne!(change["result"]["error"], "", "{change}");
                assert!(!reads(&own), "taken back without an engine too");
            }
            let _told = tell.send(Told::Open(good.project(), good.facts_with_runtime()));
            let _again = serves(said);
            assert!(until(|| announced_whole(&runtime).is_some()));
            let next = announced_whole(&runtime).unwrap_or_default();
            let settings = answered_by(&next, "setting.list", r#"{"limit":1}"#);
            assert!(settings["result"].is_object(), "the engine's: {settings}");
            assert!(!reads(&next), "taken back in the engine after it too");
        });
        assert!(kept, "the session as it was");
    }

    /// A project whose file of settings is no TOML does not open on the defaults in silence: the
    /// change fails, a program reads the code, the file, the place of the fault and what to do, the
    /// file stays as the person left it, and the project opens once it is corrected. Faults posed:
    /// the start only warns of a file refused whole → the project opens on the defaults, state
    /// `ready`; the refusal carried as its text alone → no code, no file, no line.
    #[test]
    fn a_project_whose_settings_are_damaged_is_not_opened_and_its_fault_is_said() {
        const DAMAGED: &str = "this is no TOML\n";
        let mut turn = host_turn();
        let (good, bad) = (turn.alone(), turn.alone());
        let file = bad.project().join(t3dd_settings::PROJECT_FILE);
        let written = std::fs::write(&file, DAMAGED);
        assert!(written.is_ok(), "{written:?}");
        let runtime = good.runtime();
        let (kept, _) = in_a_loop(|tell, said| {
            let _told = tell.send(Told::Open(good.project(), good.facts_with_runtime()));
            let _first = serves(said);
            let _told = tell.send(Told::Open(bad.project(), bad.facts_with_runtime()));
            match said.recv_timeout(TEST_WAIT_LIMIT) {
                Ok(Said::Failed(why)) => assert!(why.contains("line 1"), "{why}"),
                Ok(Said::Serves(..) | Said::Closed) => panic!("opened on the defaults"),
                Err(error) => panic!("the loop says it: {error}"),
            }
            assert!(until(|| announced_whole(&runtime).is_some()));
            let own = announced_whole(&runtime).unwrap_or_default();
            let change = answered_by(&own, "editor.project.get_change", "{}");
            let read = &change["result"];
            assert_eq!(read["state"], "failed", "{change}");
            assert_eq!(read["error_code"], "engine.file_refused", "{change}");
            let named = read["file"].as_str().map(Path::new);
            assert_eq!(named, Some(file.as_path()), "{change}");
            assert_eq!(read["line"], 1, "{change}");
            assert_ne!(read["column"], 0, "{change}");
            let remedy = read["remedy"].as_str().unwrap_or_default();
            assert!(remedy.contains("correct the file"), "{change}");
            let left = std::fs::read_to_string(&file).ok();
            assert_eq!(left.as_deref(), Some(DAMAGED), "never written");
            assert!(std::fs::write(&file, "").is_ok(), "corrected");
            let _told = tell.send(Told::Open(bad.project(), bad.facts_with_runtime()));
            let _again = serves(said);
        });
        assert!(kept, "the session as it was");
    }

    /// A launch on a project whose settings are damaged goes on without an engine: by the start and
    /// the join of the launch, the file is named with its place, in the question and in the log; the
    /// project to go back to is another than its own, under whatever words the command line named
    /// it. Faults posed: the refusal lost at the join → no line; the folders compared as written →
    /// the editor goes back to the project that did not open.
    #[test]
    fn a_launch_on_damaged_settings_names_the_file_and_another_project() {
        let mut turn = host_turn();
        let folder = turn.alone_on(Some("format = \"t3dd.settings.v1\"\n[values\n"));
        let written = folder.project().join("settings").join("..");
        let named = ["--project".into(), written.into_os_string()];
        let Ok(crate::args::Parsed::Run(mut options)) = crate::args::parse(named) else {
            panic!("a launch on a project");
        };
        let hands = (HostWake::new(), EDITOR_BESIDE);
        let start = begin_host(&options, &options.launch_project(), &folder.facts(), hands);
        let joined = join_host(start, &options);
        options.adopt(&joined.settings);
        assert!(!options.host_project_differs(), "no other project instead");
        let Some(why) = joined.absent else {
            panic!("opened on the defaults");
        };
        let swarm = Swarm::new(BASE_ENTITIES, Some(RATE_HZ))
            .unwrap_or_else(|error| panic!("a world: {error}"));
        let rate = StepRate {
            hz: RATE_HZ,
            follows_assumed: false,
        };
        let (_host, mut session) =
            Host::open(swarm, (rate, joined.settings), None, &HostWake::new())
                .unwrap_or_else(|why| panic!("the session: {why}"));
        let text = |path: &Path| path.display().to_string();
        let (own, other) = (text(&folder.project()), "/work/Castle".to_owned());
        session.editor.restore_kept().recent_projects = vec![own, other.clone()];
        session.editor.change.serves(text(&options.project), true);
        let mut log = Log::of(session.settings.editor());
        launch_failed((&mut session.editor, &mut log), Language::French, why);
        let change = &session.editor.change;
        assert_eq!(change.step(), ChangeStep::Failed);
        assert_eq!(change.served(), other, "never the one that did not open");
        assert_eq!(change.error_code(), "engine.file_refused");
        let Some(file) = change.faulty_file() else {
            panic!("the file to correct");
        };
        let read = std::fs::read_to_string(&file.path);
        assert!(read.is_ok_and(|text| text.ends_with("[values\n")), "whole");
        assert_eq!(file.line, 2, "{file:?}");
        assert!(change.error_said(Language::French).contains(&file.path));
    }

    /// What the person took back from the agents for the session stays taken back in the engine of
    /// the next project, from the first agent its entry point serves on, and in its settings; what
    /// she added is not passed on. Faults posed: the values of the engine before not read → the agent
    /// writes again; the grants of the engine before passed on as they are → the class added is
    /// granted; the settings of the engine not told → they say the scopes of its launch.
    #[test]
    fn the_agents_are_allowed_no_more_in_the_next_project() {
        let mut turn = host_turn();
        let (first, second) = (turn.alone(), turn.alone());
        let names = r#"{"names":["link.grants","link.confirm_classes"]}"#;
        let (kept, _) = in_a_loop(|tell, said| {
            let _told = tell.send(Told::Open(first.project(), first.facts_with_runtime()));
            let _first = serves(said);
            assert!(until(|| announced_whole(&first.runtime()).is_some()));
            let served = announced_whole(&first.runtime()).unwrap_or_default();
            for (name, value) in [
                // `control`, `edit` and `persist` taken back, `external` added.
                ("link.grants", r#"["observe","external"]"#),
                ("link.confirm_classes", r#"["persist","destroy"]"#),
            ] {
                let args = serde_json::json!({ "name": name, "value": value }).to_string();
                let set = answered_by(&served, "setting.set", &args);
                assert_eq!(set["status"], "done", "{set}");
            }
            let writes = |at: &Path| {
                let args = r#"{"name":"setting.list_page_size","value":"50"}"#;
                answered_to_agent(at, "setting.set", args)["status"] != "failed"
            };
            assert!(until(|| !writes(&served)), "the engine follows");
            let _told = tell.send(Told::Open(second.project(), second.facts_with_runtime()));
            let _second = serves(said);
            assert!(until(|| announced_whole(&second.runtime()).is_some()));
            let next = announced_whole(&second.runtime()).unwrap_or_default();
            assert!(!writes(&next), "from the first agent on");
            let read = answered_to_agent(&next, "setting.get", names);
            let values: Vec<_> = read["result"]["states"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|state| (state["value"].as_str(), state["position"].as_str()))
                .collect();
            let said = [
                (Some(r#"["observe"]"#), Some("session")),
                (
                    Some(r#"["persist", "destroy", "external"]"#),
                    Some("session"),
                ),
            ];
            assert_eq!(values, said, "{read}");
        });
        assert!(kept, "the session as it was");
    }

    /// What the person accepted for the session of an agent ends with its project: the same agent is
    /// asked again in the next one, whether its engine starts or not. Faults posed: the accords of
    /// every registry kept together → an accord of the first project serves in the second; the entry
    /// point of the editor closed with its accords kept → one given without an engine serves in the
    /// project tried after.
    #[test]
    fn an_accord_for_the_session_ends_with_its_project() {
        let mut turn = host_turn();
        let (first, second) = (turn.alone(), turn.alone());
        let runtime = first.runtime();
        let (_, _) = in_a_loop(|tell, said| {
            let announced = || {
                assert!(until(|| announced_whole(&runtime).is_some()));
                announced_whole(&runtime).unwrap_or_default()
            };
            let opens = r#"{"panel":0,"open":true}"#;
            let needs = t3dd_command::codes::NEEDS_CONFIRMATION.as_str();
            let asks = |at: &Path| {
                let mut agent = client_of("secret", at);
                answered_on(&mut agent, "editor.panel.set", opens)["error"]["code"] == needs
            };
            let accept = |at: &Path| {
                // Held until the person answered: a request goes with its connection.
                let mut agent = client_of("secret", at);
                let asked = answered_on(&mut agent, "editor.panel.set", opens);
                assert_eq!(asked["error"]["code"], needs, "asked first: {asked}");
                let token = &asked["error"]["details"]["token"];
                let args = serde_json::json!({ "token": token, "session": true }).to_string();
                let approved = answered_by(at, "confirmation.approve", &args);
                assert_eq!(approved["error"], serde_json::Value::Null, "{approved}");
                assert!(!asks(at), "accepted for the session");
            };
            let _told = tell.send(Told::Open(first.project(), first.facts_with_runtime()));
            let _first = serves(said);
            let served = announced();
            for (name, value) in [
                ("link.confirm_classes", r#"["control"]"#),
                ("link.grants", r#"["observe"]"#),
            ] {
                let args = serde_json::json!({ "name": name, "value": value }).to_string();
                let set = answered_by(&served, "setting.set", &args);
                assert_eq!(set["status"], "done", "{set}");
            }
            assert!(until(|| asks(&served)), "the engine follows");
            accept(&served);
            let _told = tell.send(Told::Open(second.project(), first.facts_with_runtime()));
            let _second = serves(said);
            accept(&announced());
            let missing = second.project().join("no-such-folder");
            for _ in 0..2 {
                let _told = tell.send(Told::Open(missing.clone(), first.facts_with_runtime()));
                match said.recv_timeout(TEST_WAIT_LIMIT) {
                    Ok(Said::Failed(_)) => accept(&announced()),
                    Ok(Said::Serves(..) | Said::Closed) => panic!("the start is refused"),
                    Err(error) => panic!("the loop says it: {error}"),
                }
            }
        });
    }

    /// The call of an agent held to `scopes` — none: a direct link — that forgets changes not saved
    /// asks a person first, for each command that does; refused, the scene keeps them; accepted, it
    /// is done.
    fn asks_before_it_loses_the_scene(scopes: Option<t3dd_command::Grants>) {
        let mut turn = host_turn();
        let folder = turn.alone();
        let runtime = folder.runtime();
        let other = folder.project().join("other").display().to_string();
        let other = serde_json::json!({ "folder": other, "discard": true }).to_string();
        let calls = [
            ("editor.project.open", other.as_str()),
            ("editor.document.close", r#"{"tab":0,"discard":true}"#),
            ("editor.app.close", r#"{"discard":true}"#),
            ("editor.rescue.restore", r#"{"discard":true}"#),
            (
                "editor.scene.open",
                r#"{"path":"a.scene.toml","discard":true}"#,
            ),
        ];
        let needs = t3dd_command::codes::NEEDS_CONFIRMATION.as_str();
        // The arguments of her answer to what was `asked`.
        let to_answer = |asked: &serde_json::Value| {
            serde_json::json!({ "token": asked["error"]["details"]["token"] }).to_string()
        };
        in_a_loop(|tell, said| {
            let _told = tell.send(Told::Open(folder.project(), folder.facts_with_runtime()));
            let _served = serves(said);
            assert!(until(|| announced_whole(&runtime).is_some()));
            let at = announced_whole(&runtime).unwrap_or_default();
            let unsaved = || {
                let read = answered_by(&at, "editor.scene.get", "{}");
                read["result"]["modified"].as_bool()
            };
            assert_eq!(unsaved(), Some(true), "the entity made at first");
            let mut unasked = Vec::new();
            for (name, args) in calls {
                // Kept until she answers: a program that leaves takes its request back.
                let mut agent = client_held_to(scopes, &at);
                let asked = answered_on(&mut agent, name, args);
                if asked["error"]["code"] != needs {
                    unasked.push(name);
                    continue;
                }
                let refused = answered_by(&at, "confirmation.reject", &to_answer(&asked));
                assert_eq!(refused["status"], "done", "{refused}");
            }
            assert!(unasked.is_empty(), "nobody asked: {unasked:?}");
            assert_eq!(unsaved(), Some(true), "the scene as it was");
            // A person at a terminal is asked too: she typed the command, not the loss.
            let [.., (open, args)] = calls;
            let typed = answered_by(&at, open, args);
            assert_eq!(typed["error"]["code"], needs, "{typed}");
            // Accepted, it is done.
            let mut agent = client_held_to(scopes, &at);
            let asked = answered_on(&mut agent, open, args);
            let approved = answered_by(&at, "confirmation.approve", &to_answer(&asked));
            assert_eq!(approved["status"], "done", "{approved}");
            // Nothing reads the scene asked here: what would open another waits for it.
            let opening = || {
                let read = answered_by(&at, open, r#"{"path":"a.scene.toml"}"#);
                read["error"]["code"] == crate::command::codes::MAKING.as_str()
            };
            assert!(until(opening), "the scene agreed to opens");
        });
    }

    /// The classes that change the project granted, as `http.grants` gives them, what destroys under
    /// confirmation.
    fn granted_changes() -> t3dd_command::Grants {
        use t3dd_command::{Effect, Grants};
        [Effect::Control, Effect::Edit, Effect::Persist]
            .into_iter()
            .fold(Grants::NONE.grant(Effect::Observe), Grants::grant)
            .under_confirmation(Effect::Destroy)
    }

    /// By MCP, its changes granted or not. Faults posed: the class of the command alone judged, and
    /// `discard` alone read by the command → the scene opened, its changes lost; the state of the
    /// scene not told to the gate → nobody asked, the call refused.
    #[test]
    fn mcp_never_loses_the_scene_without_a_person() {
        use t3dd_command::Effect;
        let mcp = t3dd_mcp::McpSettings::default();
        asks_before_it_loses_the_scene(Some(mcp.grants()));
        let changes = [Effect::Control, Effect::Edit, Effect::Persist];
        let trusted = mcp.with_grants(&changes, false, &[Effect::Destroy]);
        asks_before_it_loses_the_scene(Some(trusted.grants()));
    }

    /// By HTTP and UTCP, whose tool is held to `http.*`. Same faults posed.
    #[test]
    fn http_and_utcp_never_lose_the_scene_without_a_person() {
        asks_before_it_loses_the_scene(Some(granted_changes()));
    }

    /// By the direct link, of an agent and of a terminal. Same faults posed.
    #[test]
    fn a_direct_link_never_loses_the_scene_without_a_person() {
        asks_before_it_loses_the_scene(None);
    }

    /// The first scene of a project waits for the scene of the one before to close, then is asked.
    /// Fault posed: the scene asked at once → refused (`editor.making`), and never asked again.
    #[test]
    fn the_first_scene_waits_for_the_one_before_to_close() {
        let swarm = Swarm::new(BASE_ENTITIES, Some(RATE_HZ))
            .unwrap_or_else(|error| panic!("a world: {error}"));
        let rate = StepRate {
            hz: RATE_HZ,
            follows_assumed: false,
        };
        let settings = EngineSettings::without_host("not yet".to_owned());
        let (mut host, mut session) = Host::open(swarm, (rate, settings), None, &HostWake::new())
            .unwrap_or_else(|why| panic!("the session: {why}"));
        let mut due = true;
        let none = Project::named(Path::new(""));
        for making in [Some(1), None] {
            session.editor.making = making;
            let scene = (&session.editor, "first.scene.toml", &none);
            open_first_scene_once(&mut due, &mut host, scene);
            host.boundary(&mut session);
            let asked = session.editor.scene.open_asked.is_some();
            assert_eq!((due, asked), (making.is_some(), making.is_none()));
        }
    }

    /// The first scene a project has takes the place of the scene of example, never of a file opened
    /// before it is asked: the one the person double-clicked, read while the folder of the project
    /// was. Fault posed: the file open not looked at → the scene double-clicked closes at once.
    #[test]
    fn the_first_scene_never_takes_the_place_of_a_file_opened() {
        use t3dd_project_settings::{FIRST_SCENE, NewProject, StartScene};
        let place = HostTestFolder::new(None);
        let made = NewProject::new("Castle", place.project(), StartScene::Empty)
            .unwrap_or_else(|why| panic!("{why:?}"));
        assert!(made.create(None).is_ok());
        let root = made.folder();
        let project =
            panels::project_found(&root, WHOLE_WALK).unwrap_or_else(|why| panic!("{why:?}"));
        for (file, asked) in [(Some("Hall.scene.toml"), None), (None, Some(FIRST_SCENE))] {
            let (mut host, mut session) = crate::test_kit::opened(0);
            session.editor.scene.in_project(root.clone());
            session.editor.scene.shows(file.map(|file| root.join(file)));
            let mut due = true;
            let scene = (&session.editor, "", &project);
            open_first_scene_once(&mut due, &mut host, scene);
            host.boundary(&mut session);
            assert!(!due);
            let opens = session.editor.scene.open_asked.take().flatten();
            assert_eq!(opens, asked.map(|asked| root.join(asked)), "{file:?}");
        }
    }
}
