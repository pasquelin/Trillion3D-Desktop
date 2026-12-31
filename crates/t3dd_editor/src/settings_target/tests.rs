//! The tests of where the window of settings keeps a value (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/005-editeur-reglages-decoupage-en-lots.md §14,
//! lot L2), each named with the fault it catches. Those that write a file start a host of their
//! own on a folder of their own (`HostTestFolder`): the host the tests share keeps its project as it
//! is.

use super::*;
use crate::engine_host::EngineHostLink;
use crate::engine_settings::{EngineSettings, Given, LineNote, Refusal};
use crate::settings::{EditorSettings, LookSettings, ProjectSettings, SettingsWindowSettings};
use crate::test_kit::{HostTestFolder, HostTurn, host_turn};
use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_command::{CallTicket, Envelope, Status};
use t3dd_engine::settings::command::HistorySettings;
use t3dd_settings::SettingKey;
use t3dd_settings::commands::FileSettings;

/// The start of every file of settings of a project.
const HEAD: &str = "format = \"t3dd.settings.v1\"\n[values]\n";

// The three settings the tests write, each by a bare name: a format string captures an identifier
// alone, never a path (`"\"{STEPS}\" = 50"`), and the files of the tests are written so.

/// A setting of the engine the session, the player's file and the project all take: a number.
const PAGE_SIZE: &str = FileSettings::LIST_PAGE_SIZE_NAME;

/// A setting of the engine the session and the project take: a number.
const STEPS: &str = HistorySettings::MAX_STEPS_NAME;

/// A preference of the editor: the player's file and the session take it, never the project.
const LOG_LINES: &str = EditorSettings::LOG_LINES_NAME;

/// A host of its own on a folder of its own, the window's settings on it: the link goes first
/// (the host stops), then the folder, then the turn.
struct Alone {
    settings: EngineSettings,
    link: EngineHostLink,
    folder: HostTestFolder,
    _turn: HostTurn,
}

impl Alone {
    /// A host on a project whose file of settings holds `values` (lines of `name = value`).
    fn on(values: &str) -> Self {
        let mut turn = host_turn();
        let folder = turn.alone_on(Some(&format!("{HEAD}{values}")));
        let (link, settings) = start(&folder);
        Self {
            settings,
            link,
            folder,
            _turn: turn,
        }
    }

    /// The host stopped, then started again on the same folder: what the files hold, nothing of the
    /// session.
    fn restart(self) -> Self {
        let Self {
            settings,
            mut link,
            folder,
            _turn,
        } = self;
        link.keep_what_a_test_wrote();
        drop(link);
        drop(settings);
        let (link, settings) = start(&folder);
        Self {
            settings,
            link,
            folder,
            _turn,
        }
    }

    /// Waits until the window has nothing in flight.
    fn quiet(&mut self) {
        let link = &mut self.link;
        assert!(
            self.settings
                .serve_until(link, |settings| !settings.waits()),
            "the host answers"
        );
    }

    /// The calls of the window sent, then served until it has nothing in flight.
    fn flush(&mut self) {
        self.settings.send_calls(&mut self.link);
        self.quiet();
    }

    /// `value` written for `name` at the level of the project, sent and served: the file of
    /// settings of the project then.
    fn written_to_project(&mut self, name: &str, value: &str) -> String {
        assert_eq!(self.settings.write(name, value), Ok(Level::Project));
        self.flush();
        self.project_file()
    }

    /// The key of `name`.
    fn key(&self, name: &str) -> SettingKey {
        match self.settings.key(name) {
            Some(key) => key,
            None => panic!("{name} has a line"),
        }
    }

    /// The value of `name` in words, as the window holds it.
    fn words(&self, name: &str) -> String {
        match self.settings.value(self.key(name)) {
            Some(SettingValue::Unsigned(number)) => number.to_string(),
            Some(SettingValue::Signed(number)) => number.to_string(),
            other => format!("{other:?}"),
        }
    }

    /// What gives the value of `name`.
    fn given(&self, name: &str) -> Given {
        self.settings
            .given(self.key(name))
            .cloned()
            .unwrap_or(Given::Other(Box::default()))
    }

    /// The file of settings of the project, as the disk holds it.
    fn project_file(&self) -> String {
        std::fs::read_to_string(self.project_path()).unwrap_or_default()
    }

    /// Where the file of settings of the project lies.
    fn project_path(&self) -> std::path::PathBuf {
        self.folder.project().join(t3dd_settings::PROJECT_FILE)
    }

    /// Every file of the person's folder (the player's file of this project), as text, together.
    fn person_files(&self) -> String {
        files_under(&self.folder.user())
            .iter()
            .filter_map(|file| std::fs::read_to_string(file).ok())
            .collect()
    }

    /// The answer of `name` with `args`, called straight on the link once the window is quiet
    /// (its end, for a call that starts a job), as JSON.
    fn call(&mut self, name: &str, args: &str) -> serde_json::Value {
        self.quiet();
        let envelope = answer_of(&mut self.link, name, args);
        self.link.json_of(&envelope)
    }

    /// How many previous versions of the file of the project are kept (`backup.list`).
    fn previous_versions(&mut self) -> usize {
        self.versions_of(&format!("project:{}", t3dd_settings::PROJECT_FILE))
    }

    /// How many previous versions of the file at the logical path `path` are kept.
    fn versions_of(&mut self, path: &str) -> usize {
        let args = serde_json::json!({ "path": path }).to_string();
        let listed = self.call("backup.list", &args);
        listed
            .pointer("/result/copies")
            .and_then(serde_json::Value::as_array)
            .map_or(0, Vec::len)
    }

    /// The file of Global the host reads, its logical path and its text, as `setting.file.list`
    /// names it.
    fn all_projects_file(&mut self) -> (String, String) {
        let listed = self.call("setting.file.list", "{}");
        let files = listed
            .pointer("/result/files")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        let found = files.iter().find(|file| {
            file.get("source").and_then(serde_json::Value::as_str) == Some("all_projects")
        });
        let path = found
            .and_then(|file| file.get("path"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned();
        // Its root `user:` is the person's folder of configuration, given to the host as a fact.
        let text = path
            .strip_prefix("user:")
            .map(|relative| self.folder.user().join(relative))
            .and_then(|file| std::fs::read_to_string(file).ok())
            .unwrap_or_default();
        (path, text)
    }
}

/// A host started on `folder`, its link and the window's settings on it, the first page read.
fn start(folder: &HostTestFolder) -> (EngineHostLink, EngineSettings) {
    let (mut link, served) = match folder.start(&[]) {
        Ok(joined) => joined,
        Err(why) => panic!("the host starts: {why}"),
    };
    let mut settings = EngineSettings::of_host(served.follows);
    // The schema the thread of the host reads at its start, as the editor takes it: read once more
    // on the calling thread, it would come again and make the lines anew in the middle of a test.
    assert!(
        settings.serve_until(&mut link, |settings| !settings.schema_pending()),
        "the schema comes"
    );
    assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
    (link, settings)
}

/// The answer of `name` with `args` on `link`: the end of its job when it starts one.
fn answer_of(link: &mut EngineHostLink, name: &str, args: &str) -> Box<Envelope> {
    let asked = match link.call(name, args) {
        CallTicket::Ready(envelope) if envelope.status != Status::Pending => return envelope,
        CallTicket::Ready(envelope) => envelope.invocation,
        CallTicket::Queued(asked) => asked,
    };
    let mut came = None;
    let answered = crate::test_kit::until(|| {
        while let Some(envelope) = link.next_answer() {
            if envelope.invocation == asked && envelope.status != Status::Pending {
                came = Some(envelope);
            }
        }
        came.is_some()
    });
    match came {
        Some(envelope) if answered => envelope,
        _ => panic!("{name} answers"),
    }
}

/// Every file under `folder`, its sub-folders included.
fn files_under(folder: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files
}

/// The lines of `after` that are not those of `before`, at their place: the lines a write changed.
fn changed_lines<'a>(before: &str, after: &'a str) -> Vec<&'a str> {
    let was: Vec<&str> = before.lines().collect();
    let now: Vec<&str> = after.lines().collect();
    let common = was.len().max(now.len());
    (0..common)
        .filter(|at| was.get(*at) != now.get(*at))
        .filter_map(|at| now.get(at).copied())
        .collect()
}

/// A host of its own on a project whose file of settings holds 50 for `STEPS`, 70 set for it in
/// the trial, sent and served.
fn with_trial_70() -> Alone {
    let mut host = Alone::on(&format!("\"{STEPS}\" = 50\n"));
    assert_eq!(host.settings.set(STEPS, "70"), Ok(()));
    host.flush();
    host
}

/// A host of its own on a project whose file of settings holds 50 for `STEPS`, the file then
/// changed on the disk by a teammate (99 for `STEPS`, a comment and another key): the host, and
/// the file the teammate wrote.
fn after_a_teammate() -> (Alone, String) {
    let host = Alone::on(&format!("\"{STEPS}\" = 50\n"));
    let teammate =
        format!("{HEAD}\"{STEPS}\" = 99\n# Theirs.\n\"engine.stop.user_files_budget_ms\" = 900\n");
    if let Err(error) = std::fs::write(host.project_path(), &teammate) {
        panic!("the teammate writes: {error}");
    }
    (host, teammate)
}

/// A host under the player's value ([`under_the_player`]), 30 foreseen for `PAGE_SIZE` and the
/// dry run sent, not yet served.
fn foreseen_page_size() -> Alone {
    let mut host = under_the_player();
    assert_eq!(host.settings.foresee(PAGE_SIZE, "30"), Ok(()));
    host.settings.send_calls(&mut host.link);
    host
}

/// A host of its own on a project whose file of settings holds 40 for `PAGE_SIZE`, the player's
/// file 12 for it, written by its command.
fn under_the_player() -> Alone {
    let mut host = Alone::on(&format!("\"{PAGE_SIZE}\" = 40\n"));
    let user = host.call(
        "setting.user.set",
        &serde_json::json!({"name": PAGE_SIZE, "value": "12"}).to_string(),
    );
    assert_eq!(user.pointer("/status"), Some(&serde_json::json!("done")));
    host
}

/// Serves `host` until the note of `PAGE_SIZE`, foreseen under the player's value
/// ([`under_the_player`]), says it is masked: stopped at the answer of the dry run, the provenance
/// it asks sent, not yet read. The key of `PAGE_SIZE`.
fn masked_before_provenance(host: &mut Alone) -> SettingKey {
    let key = host.key(PAGE_SIZE);
    let link = &mut host.link;
    assert!(host.settings.serve_until(link, |settings| {
        matches!(settings.note(key), Some(LineNote::Masked { .. }))
    }));
    key
}

/// The note of the line of `key` in `host` says the player's value 12 masks it.
fn assert_masked_by_the_player(host: &Alone, key: SettingKey) {
    let Some(LineNote::Masked { by, value, .. }) = host.settings.note(key).cloned() else {
        panic!("the warning stays: {:?}", host.settings.note(key));
    };
    assert_eq!(
        (&*by, &*value),
        ("user", "12"),
        "the value that masks it said"
    );
}

/// The window of the settings over `session`, in English, over an editor of 3000 by 2000.
fn english_window(session: &crate::session::Session) -> crate::config::Config {
    let text = crate::test_kit::loaded();
    let look = crate::test_kit::look(1.0);
    crate::config::Config::open(
        session,
        (crate::labels::Language::English, &look, &text),
        crate::ui::Rect::new(0, 0, 3000, 2000),
        None,
    )
}

/// The target placed on a line goes to the nearest level the line takes, the stronger ones first,
/// and says when it is not the one the target means. Fault caught: a value written at another level
/// in silence, or a value placed weaker than asked when a stronger level takes it.
#[test]
fn a_choice_the_line_does_not_take_goes_to_the_nearest_level_and_says_it() {
    let engine = Admits::of(["project", "user", "session"]);
    let preference = Admits::of(["user", "session"]);
    let project_alone = Admits::of(["project"]);
    let session_alone = Admits::of(["session"]);
    let placed =
        |chosen, admits| place(chosen, admits).map(|placed| (placed.level, placed.as_chosen));
    // Auto: an engine setting in the project, a preference in Global, which is not there yet: the
    // player's file of this project, said.
    assert_eq!(
        placed(WindowTarget::Auto, engine),
        Some((Level::Project, true))
    );
    assert_eq!(
        placed(WindowTarget::Auto, preference),
        Some((Level::Player, false))
    );
    // With Global: the preference goes there, as meant.
    let with_global = Admits::of(["all_projects", "user", "session"]);
    assert_eq!(
        placed(WindowTarget::Auto, with_global),
        Some((Level::AllProjects, true))
    );
    // This project: the project for the engine, the player's file for a preference, as meant.
    assert_eq!(
        placed(WindowTarget::Project, engine),
        Some((Level::Project, true))
    );
    assert_eq!(
        placed(WindowTarget::Project, preference),
        Some((Level::Player, true))
    );
    // Global asked of a setting that has it not: the nearest stronger level, said.
    assert_eq!(
        placed(WindowTarget::AllProjects, engine),
        Some((Level::Project, false))
    );
    // The trial of a setting only the project takes: never a file in its place; the line is
    // greyed for the trial.
    assert_eq!(placed(WindowTarget::Trial, project_alone), None);
    assert_eq!(
        placed(WindowTarget::Trial, engine),
        Some((Level::Trial, true))
    );
    assert_eq!(
        placed(WindowTarget::Project, session_alone),
        Some((Level::Trial, false))
    );
    // A setting no level of the window takes: none.
    assert_eq!(placed(WindowTarget::Auto, Admits::of(["platform"])), None);
}

/// A gesture keeps one call in flight, the last value waiting in its place, and is to be kept at
/// its level only once its last value is answered. Fault caught: the values queued and all sent, or
/// a line ready to keep while a value of it is still in flight (the file holding a value before the
/// last).
#[test]
fn a_gesture_keeps_one_value_in_flight_and_its_end_after_the_last() {
    let mut gesture = LineGesture::default();
    let value = |number: u64| Step::Write(Level::Trial, SettingValue::Unsigned(number));
    assert_eq!(gesture.give(value(1)), Some(value(1)), "the first is sent");
    for number in 2..10 {
        assert_eq!(gesture.give(value(number)), None, "waits");
    }
    gesture.end(Level::Project);
    assert_eq!(gesture.keeping(), Some(Level::Project));
    assert!(gesture.busy(), "not ready while a value is in flight");
    assert_eq!(gesture.answered(), Some(value(9)), "the last, alone");
    assert!(gesture.busy());
    assert_eq!(gesture.answered(), None, "once");
    assert!(!gesture.busy(), "ready to keep");
    gesture.saving();
    assert_eq!(gesture.keeping(), None, "kept once");
    assert!(gesture.busy(), "in flight with the save");
    assert_eq!(gesture.answered(), None);
    // A value taken back ends what the gesture was to keep.
    assert_eq!(gesture.give(value(1)), Some(value(1)));
    gesture.end(Level::Project);
    assert_eq!(gesture.give(Step::Clear(Level::Trial)), None);
    assert_eq!(gesture.keeping(), None, "nothing kept");
    assert_eq!(gesture.answered(), Some(Step::Clear(Level::Trial)));
    assert_eq!(gesture.answered(), None);
}

/// A value of the trial given after a gesture that was to be kept in a file starts a new gesture:
/// it is never kept in that file. Fault caught: a value of 70 « in the trial » that inherits the
/// save the gesture before left, and ends in `project.toml`.
#[test]
fn a_trial_value_after_a_gesture_never_inherits_its_save() {
    let mut gesture = LineGesture::default();
    let value = |number: u64| Step::Write(Level::Trial, SettingValue::Unsigned(number));
    assert_eq!(gesture.give(value(1)), Some(value(1)));
    gesture.end(Level::Project);
    gesture.restart();
    assert_eq!(gesture.give(value(2)), None, "waits behind the first");
    assert_eq!(gesture.answered(), Some(value(2)));
    assert_eq!(gesture.answered(), None);
    assert_eq!(gesture.keeping(), None, "nothing to keep in the project");
}

/// A step the host refused takes what followed it, and the keeping, with it; a value the person
/// gave since waits still. Fault caught: a removal from a level sent after the write in the other
/// was refused (the value lost from both), or a value kept in a file after its write was refused.
#[test]
fn a_refused_step_lets_nothing_that_followed_it_go() {
    let mut gesture = LineGesture::default();
    let write = Step::Write(Level::Project, SettingValue::Unsigned(7));
    let clear = Step::Clear(Level::AllProjects);
    assert_eq!(
        gesture.give_then(write.clone(), Some(clear.clone())),
        Some(write.clone())
    );
    gesture.refused();
    assert_eq!(gesture.answered(), None, "the removal never goes");
    // The same, the write succeeding: the removal follows it.
    assert_eq!(
        gesture.give_then(write.clone(), Some(clear.clone())),
        Some(write)
    );
    assert_eq!(gesture.answered(), Some(clear));
    assert_eq!(gesture.answered(), None);
    // A value of the trial to keep, refused: not kept.
    let value = Step::Write(Level::Trial, SettingValue::Unsigned(3));
    assert_eq!(gesture.give(value.clone()), Some(value));
    gesture.end(Level::Project);
    gesture.refused();
    assert_eq!(gesture.answered(), None);
    assert_eq!(gesture.keeping(), None, "a value refused is not kept");
    // A value of the trial refused while the person gave another since: the keeping is the
    // other's, and stays.
    let first = Step::Write(Level::Trial, SettingValue::Unsigned(4));
    let second = Step::Write(Level::Trial, SettingValue::Unsigned(5));
    assert_eq!(gesture.give(first.clone()), Some(first));
    assert_eq!(gesture.give(second.clone()), None);
    gesture.end(Level::Project);
    gesture.refused();
    assert_eq!(
        gesture.keeping(),
        Some(Level::Project),
        "the value waiting is kept"
    );
    assert_eq!(gesture.answered(), Some(second));
}

/// A dry run answered after the value it was asked for was given up (Cancel, its button) says
/// nothing: the line has a new generation of its dry runs. The order is forced: the dry run is
/// sent, the value forgotten, then the answer read. Fault caught: the note of a value masked shown
/// for a value no longer there.
#[test]
fn a_dry_run_answered_after_cancel_says_nothing() {
    let mut host = foreseen_page_size();
    host.settings.forget_foreseen(Some(PAGE_SIZE));
    host.quiet();
    assert_eq!(
        host.settings.note(host.key(PAGE_SIZE)),
        None,
        "nothing said"
    );
}

/// A schema of the host come after the window opened (the host's reading of its start, come
/// once the window has its lines) keeps what the lines hold: a gesture in flight is kept in its
/// file, a value waiting for Apply in the window waits still. The order is forced: the write is
/// sent, the schema taken, then the answers read. Fault caught: the lines made anew, a gesture
/// lost, a value waiting dropped.
#[test]
fn a_schema_come_late_keeps_the_gestures_and_the_values_waiting() {
    let mut host = Alone::on(&format!("\"{STEPS}\" = 50\n\"{PAGE_SIZE}\" = 40\n"));
    let schema = match host.link.read_schema_now() {
        Ok(schema) => schema,
        Err(why) => panic!("the schema is read again: {why}"),
    };
    let settings = std::mem::replace(&mut host.settings, crate::test_kit::settings());
    let (_host, mut session) = crate::test_kit::opened_on(settings, 0);
    let text = crate::test_kit::loaded();
    let look = crate::test_kit::look(1.0);
    let setup = (crate::labels::Language::French, &look, &text);
    let bounds = crate::ui::Rect::new(0, 0, 3000, 2000);
    let mut config = crate::config::Config::open(&session, setup, bounds, None);
    assert!(config.stage(PAGE_SIZE, "41"), "a value waits in the window");
    assert_eq!(session.settings.write(STEPS, "91"), Ok(Level::Project));
    session.settings.send_calls(&mut host.link);
    session.settings.take_schema_now(schema);
    let config = config.in_language(&session, setup, bounds);
    assert_eq!(
        config.staged_words(PAGE_SIZE).as_deref(),
        Some("41"),
        "waits still"
    );
    let link = &mut host.link;
    assert!(
        session
            .settings
            .serve_until(link, |settings| !settings.waits()),
        "the host answers"
    );
    assert!(
        host.project_file().contains(&format!("\"{STEPS}\" = 91")),
        "the gesture kept: {}",
        host.project_file()
    );
    let Some(key) = session.settings.key(STEPS) else {
        panic!("{STEPS} has a line");
    };
    assert_eq!(
        session.settings.given(key),
        Some(&Given::Level(Level::Project))
    );
}

/// Applied together, two lines kept in the project are written by one save: one write of the
/// file, one previous version. Fault caught: a save a line, as many writes and previous versions
/// as lines applied.
#[test]
fn two_lines_applied_together_write_the_project_once() {
    let mut host = Alone::on(&format!("\"{STEPS}\" = 50\n\"{PAGE_SIZE}\" = 40\n"));
    let applied = host.settings.apply(&[(STEPS, "71"), (PAGE_SIZE, "41")]);
    assert_eq!(applied, [Ok(Level::Project), Ok(Level::Project)]);
    host.flush();
    let file = host.project_file();
    assert!(file.contains(&format!("\"{STEPS}\" = 71")), "{file}");
    assert!(file.contains(&format!("\"{PAGE_SIZE}\" = 41")), "{file}");
    assert_eq!(host.given(STEPS), Given::Level(Level::Project));
    assert_eq!(host.given(PAGE_SIZE), Given::Level(Level::Project));
    assert_eq!(
        host.previous_versions(),
        1,
        "one save, one previous version"
    );
}

/// A drag gives many values to the session, then its end writes the project file once, one
/// previous version kept. Fault caught: a write of the file per value (as many previous versions,
/// the true ones pushed out).
#[test]
fn a_drag_writes_the_project_file_once_with_one_previous_version() {
    let mut host = Alone::on(&format!("\"{STEPS}\" = 50\n"));
    for steps in 60..90 {
        assert_eq!(host.settings.set(STEPS, &steps.to_string()), Ok(()));
        host.settings.send_calls(&mut host.link);
    }
    assert_eq!(host.settings.write(STEPS, "90"), Ok(Level::Project));
    host.flush();
    assert_eq!(host.words(STEPS), "90");
    assert_eq!(
        host.given(STEPS),
        Given::Level(Level::Project),
        "out of the session"
    );
    assert!(host.project_file().contains(&format!("\"{STEPS}\" = 90")));
    assert_eq!(
        host.previous_versions(),
        1,
        "one write, one previous version"
    );
}

/// Every setting but one the build fixes is written by the window, at a level its schema takes; one
/// only the project takes goes to the project file. Fault caught: a setting that takes neither the
/// session nor the player's file left without a write (greyed « only the files of the project »).
#[test]
fn every_setting_but_a_build_one_is_written_by_the_window() {
    let mut host = Alone::on("");
    let names: Vec<String> = host.settings.names().map(str::to_owned).collect();
    let mut project_alone = None;
    for name in &names {
        let key = host.key(name);
        if host.settings.greyed(key) == Some(crate::labels::Label::SetFixedByBuild) {
            assert_eq!(
                host.settings.placed(key),
                None,
                "{name}: fixed by the build"
            );
            continue;
        }
        let Some(placed) = host.settings.placed(key) else {
            // Only a platform or a scene takes it: said, never written in silence.
            assert!(host.settings.greyed(key).is_some(), "{name}");
            continue;
        };
        assert!(host.settings.settable(key), "{name} written by the window");
        if placed.level == Level::Project
            && host.settings.placed_for(key, WindowTarget::Trial).is_none()
            && host
                .settings
                .placed_for(key, WindowTarget::Project)
                .map(|placed| placed.level)
                == Some(Level::Project)
            && matches!(host.settings.value(key), Some(SettingValue::Bool(_)))
        {
            project_alone.get_or_insert_with(|| name.clone());
        }
    }
    let Some(name) = project_alone else {
        panic!("a switch only the project takes");
    };
    let Some(SettingValue::Bool(now)) = host.settings.value(host.key(&name)).cloned() else {
        panic!("{name} is a switch");
    };
    assert_eq!(
        host.settings.write(&name, &(!now).to_string()),
        Ok(Level::Project)
    );
    host.flush();
    assert!(
        host.project_file()
            .contains(&format!("\"{name}\" = {}", !now)),
        "{name} in the project: {}",
        host.project_file()
    );
}

/// « This project » for a preference of the editor writes the player's file of this project, out
/// of the project; the project's file is not touched. Fault caught: T-EDI-6 broken, a preference
/// written in the versioned project.
#[test]
fn an_editor_preference_for_one_project_never_enters_the_versioned_project() {
    let mut host = Alone::on(&format!("\"{STEPS}\" = 50\n"));
    assert_eq!(host.settings.choose_target(WindowTarget::Project), Ok(()));
    host.flush();
    assert_eq!(host.settings.target(), WindowTarget::Project);
    let before = host.project_file();
    assert_eq!(host.settings.write(LOG_LINES, "77"), Ok(Level::Player));
    host.flush();
    assert_eq!(host.words(LOG_LINES), "77");
    assert_eq!(host.given(LOG_LINES), Given::Level(Level::Player));
    assert_eq!(host.project_file(), before, "the project is not touched");
    // The player's file is written after its delay; the stop of the host writes what waits.
    let host = host.restart();
    assert_eq!(host.words(LOG_LINES), "77", "kept for this project");
    assert!(
        host.person_files().contains(LOG_LINES),
        "in the person's folder"
    );
}

/// With no target chosen, a setting of the engine goes to this project, and a preference of the
/// editor, Global not being there yet, to the player's file of this project, which its line says.
/// Fault caught: a target by default other than the maintainer's choice.
#[test]
fn an_engine_setting_goes_to_this_project_without_choosing() {
    let mut host = Alone::on("");
    assert_eq!(host.settings.target(), WindowTarget::Auto);
    assert_eq!(host.settings.write(STEPS, "321"), Ok(Level::Project));
    host.flush();
    assert!(host.project_file().contains(&format!("\"{STEPS}\" = 321")));
    assert_eq!(host.given(STEPS), Given::Level(Level::Project));
    assert!(host.settings.has_all_projects(), "the host has Global");
    let preference = host.settings.placed(host.key(LOG_LINES));
    assert_eq!(
        preference.map(|placed| (placed.level, placed.as_chosen)),
        Some((Level::AllProjects, true)),
        "a preference goes to Global"
    );
}

/// The target chosen in the window lives in the session and goes when the window closes; reopened,
/// it starts from « auto ». Fault caught: a choice of target that outlives the window.
#[test]
fn the_chosen_target_is_gone_when_the_window_closes() {
    let mut host = Alone::on("");
    assert_eq!(host.settings.choose_target(WindowTarget::Trial), Ok(()));
    host.flush();
    assert_eq!(host.settings.target(), WindowTarget::Trial);
    assert_eq!(
        host.given(SettingsWindowSettings::SAVE_TARGET_NAME),
        Given::Level(Level::Trial),
        "in the session"
    );
    host.settings.forget_target();
    host.flush();
    assert_eq!(host.settings.target(), WindowTarget::Auto);
    assert_eq!(
        host.given(SettingsWindowSettings::SAVE_TARGET_NAME),
        Given::Default
    );
}

/// A value of the trial stays in the session: no file is written, and it is gone once the editor
/// starts again. Fault caught: a trial that leaks into a file.
#[test]
fn trial_values_are_gone_after_a_restart() {
    let mut host = Alone::on(&format!("\"{STEPS}\" = 50\n"));
    assert_eq!(host.settings.choose_target(WindowTarget::Trial), Ok(()));
    host.flush();
    let before = host.project_file();
    assert_eq!(host.settings.write(STEPS, "55"), Ok(Level::Trial));
    assert_eq!(host.settings.write(LOG_LINES, "55"), Ok(Level::Trial));
    host.flush();
    assert_eq!(host.words(STEPS), "55");
    assert_eq!(host.given(STEPS), Given::Level(Level::Trial));
    assert_eq!(host.project_file(), before, "no file written");
    let host = host.restart();
    assert_eq!(host.words(STEPS), "50", "the project's value again");
    assert_eq!(host.words(LOG_LINES), "64", "its default again");
    assert!(
        !host.person_files().contains(LOG_LINES),
        "nothing in the person's file"
    );
}

/// The button of a line takes its value back from the level that gives it, one level at a time,
/// and says before which value comes back. Fault caught: a return that skips a level (every value
/// taken back at once), or that does not say which value comes back.
#[test]
fn one_click_goes_back_to_the_level_below_and_says_which() {
    let mut host = Alone::on(&format!("\"{STEPS}\" = 50\n"));
    assert_eq!(host.settings.set(STEPS, "60"), Ok(()));
    host.flush();
    assert_eq!(host.given(STEPS), Given::Level(Level::Trial));
    for (back, value, then) in [
        ("project", "50", Given::Level(Level::Project)),
        ("default", "1000", Given::Default),
    ] {
        assert_eq!(host.settings.ask_origin(STEPS), Ok(()));
        host.flush();
        let key = host.key(STEPS);
        assert_eq!(
            host.settings.would_return(key),
            Some((back, value)),
            "said before the click"
        );
        assert!(host.settings.put_back(STEPS).is_ok());
        host.flush();
        assert_eq!(host.words(STEPS), value, "one level back");
        assert_eq!(host.given(STEPS), then);
    }
    assert!(!host.project_file().contains(STEPS), "out of the project");
    assert_eq!(
        host.settings.put_back(STEPS),
        Err(Refusal::Fixed),
        "at its default"
    );
}

/// « Put in the project » moves a value of the trial to the project: one write, and the session no
/// longer holds it. Fault caught: a value moved that stays in the trial too (lost at the close all
/// the same), or a file written twice.
#[test]
fn a_trial_value_put_in_the_project_leaves_the_session() {
    let mut host = with_trial_70();
    assert_eq!(host.settings.move_to(STEPS, Level::Project), Ok(()));
    host.flush();
    assert_eq!(host.given(STEPS), Given::Level(Level::Project));
    assert!(host.project_file().contains(&format!("\"{STEPS}\" = 70")));
    assert_eq!(host.previous_versions(), 1);
}

/// A value changed in the window changes one line of the project file: its comments, its order
/// and its other lines kept. Fault caught: a file written again whole, or put in another order.
#[test]
fn a_value_changed_in_the_window_is_a_one_line_diff() {
    let mut host = Alone::on(&format!(
        "# The team's choices.\n\"{PAGE_SIZE}\" = 40\n# The history.\n\"{STEPS}\" = 50 # kept\n\"engine.stop.user_files_budget_ms\" = 900\n"
    ));
    let before = host.project_file();
    let after = host.written_to_project(PAGE_SIZE, "41");
    assert_eq!(before.lines().count(), after.lines().count(), "{after}");
    assert_eq!(
        changed_lines(&before, &after),
        [format!("\"{PAGE_SIZE}\" = 41")]
    );
}

/// The project file changed on the disk by a teammate since the host read it: a value written in
/// the window goes into the file as it is now, the teammate's lines of other keys kept, and the
/// line says the file had changed. Fault caught: a teammate's work written over from the copy read
/// before.
#[test]
fn a_project_file_changed_on_disk_is_never_overwritten() {
    let (mut host, teammate) = after_a_teammate();
    let after = host.written_to_project(PAGE_SIZE, "41");
    for theirs in teammate.lines() {
        assert!(
            after.lines().any(|line| line == theirs),
            "{theirs} kept: {after}"
        );
    }
    assert!(after.contains(&format!("\"{PAGE_SIZE}\" = 41")));
    assert_eq!(
        host.settings.note(host.key(PAGE_SIZE)),
        Some(&LineNote::ChangedOnDisk),
        "said on the line"
    );
}

/// The teammate changed on the disk the very key the window writes: the window's value is written
/// over the teammate's, which the line says (the file had changed); the teammate's other lines are
/// kept. Fault caught: a write of a key a teammate changed said nothing, or took the other keys
/// with it.
#[test]
fn a_key_a_teammate_changed_on_disk_is_written_over_and_said() {
    let (mut host, _) = after_a_teammate();
    let after = host.written_to_project(STEPS, "70");
    assert!(after.contains(&format!("\"{STEPS}\" = 70")), "{after}");
    assert!(!after.contains(&format!("\"{STEPS}\" = 99")), "{after}");
    for theirs in ["# Theirs.", "\"engine.stop.user_files_budget_ms\" = 900"] {
        assert!(
            after.lines().any(|line| line == theirs),
            "{theirs} kept: {after}"
        );
    }
    assert_eq!(
        host.settings.note(host.key(STEPS)),
        Some(&LineNote::ChangedOnDisk),
        "said on the line"
    );
}

/// The project file cannot be written (its folder read only, as a tool of versions may leave it):
/// the line says the value was not written, and the log has it too. Fault caught: a write that
/// fails in silence.
#[test]
fn a_project_file_that_cannot_be_written_says_so_on_the_line() {
    use std::os::unix::fs::PermissionsExt;
    let mut host = Alone::on(&format!("\"{STEPS}\" = 50\n"));
    let folder = host.folder.project().join(t3dd_settings::SETTINGS_FOLDER);
    let set = |mode: u32| {
        if let Err(error) = std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode))
        {
            panic!("the folder of the settings: {error}");
        }
    };
    set(0o555);
    let file = host.project_path();
    let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444));
    assert_eq!(host.settings.write(STEPS, "51"), Ok(Level::Project));
    host.flush();
    set(0o755);
    let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644));
    let note = host.settings.note(host.key(STEPS)).cloned();
    assert!(
        matches!(note, Some(LineNote::Refused(ref why)) if !why.is_empty()),
        "said on the line: {note:?}"
    );
    assert!(
        host.settings
            .take_refused()
            .any(|(name, _)| &*name == STEPS),
        "and in the log"
    );
    assert!(
        host.project_file().contains(&format!("\"{STEPS}\" = 50")),
        "the file as it was"
    );
}

/// The gestures of the window are calls of the host's commands: played again on a host on the
/// same project, they give the same files. Fault caught: a gesture that writes outside the
/// commands, and does not replay.
#[test]
fn a_session_of_settings_replays_the_same_files() {
    let values = format!("\"{STEPS}\" = 50\n\"{PAGE_SIZE}\" = 40\n");
    let (written, sent) = {
        let mut host = Alone::on(&values);
        for steps in 60..70 {
            assert_eq!(host.settings.set(STEPS, &steps.to_string()), Ok(()));
            host.settings.send_calls(&mut host.link);
        }
        assert_eq!(host.settings.write(STEPS, "70"), Ok(Level::Project));
        assert_eq!(host.settings.write(PAGE_SIZE, "42"), Ok(Level::Project));
        host.flush();
        assert!(host.settings.put_back(PAGE_SIZE).is_ok());
        host.flush();
        (host.project_file(), host.link.sent().to_vec())
    };
    assert!(written.contains(&format!("\"{STEPS}\" = 70")), "{written}");
    let mut again = Alone::on(&values);
    for (name, args) in &sent {
        let _ = answer_of(&mut again.link, name, args);
    }
    assert_eq!(again.project_file(), written);
}

/// A value written for the project under a value of the player: the dry run says it, before
/// anything is written, with the value that masks it, and its button takes that value back. Global
/// not being there yet, the player's file stands for the level over the one written. Fault caught:
/// a setting without effect in silence.
#[test]
fn a_project_value_under_a_player_value_says_so_before() {
    let mut host = under_the_player();
    let before = host.project_file();
    assert_eq!(host.settings.foresee(PAGE_SIZE, "30"), Ok(()));
    host.flush();
    assert_eq!(host.project_file(), before, "a dry run writes nothing");
    let key = host.key(PAGE_SIZE);
    let Some(LineNote::Masked {
        written, by, value, ..
    }) = host.settings.note(key).cloned()
    else {
        panic!("said before: {:?}", host.settings.note(key));
    };
    assert_eq!((written, &*by, &*value), (Level::Project, "user", "12"));
    // The window says it under the line, with the button that takes the masking value back.
    let (_, session) = crate::test_kit::opened_on(
        std::mem::replace(&mut host.settings, crate::test_kit::settings()),
        0,
    );
    let config = english_window(&session);
    let said = config.note_of(PAGE_SIZE);
    assert_eq!(
        said,
        Some((
            "Player sets 12 here: the value written will not apply.",
            "Remove it"
        )),
    );
}

/// A value applied while the provenance of what masks it is still to come keeps its note: the
/// value that masks it comes to it. The order is forced: the dry run answered, Apply, then the
/// provenance read. Fault caught: Apply moving the generation of the dry runs of a note carried
/// on, the value never said, the warning never shown.
#[test]
fn a_value_applied_before_the_provenance_keeps_its_warning() {
    let mut host = foreseen_page_size();
    let key = masked_before_provenance(&mut host);
    assert_eq!(host.settings.write(PAGE_SIZE, "30"), Ok(Level::Project));
    host.flush();
    assert_masked_by_the_player(&host, key);
}

/// « Put in the project » of a value of the trial a teammate changed since the window's own
/// write: the value the line shows goes into the project, as it is, no other writer said. Fault
/// caught: the version of an old write of the trial kept, a change before the move taken for one
/// after it.
#[test]
fn a_trial_value_a_teammate_changed_is_put_in_the_project_as_shown() {
    let mut host = with_trial_70();
    let mut teammate = match host.link.beside() {
        Ok(link) => link,
        Err(why) => panic!("a second writer: {why}"),
    };
    let _ = answer_of(
        &mut teammate,
        "setting.set",
        &serde_json::json!({"name": STEPS, "value": "75"}).to_string(),
    );
    let key = host.key(STEPS);
    let link = &mut host.link;
    assert!(host.settings.serve_until(link, |settings| {
        settings.value(key) == Some(&SettingValue::Unsigned(75))
    }));
    assert_eq!(host.settings.move_to(STEPS, Level::Project), Ok(()));
    host.flush();
    assert_eq!(host.settings.note(key), None, "no other writer said");
    assert!(host.project_file().contains(&format!("\"{STEPS}\" = 75")));
    teammate.keep_what_a_test_wrote();
}

/// The same value applied twice, a teammate's trial come and gone between: the second write of
/// the trial changes nothing (the effective value is already the window's), has no version, and is
/// kept as written. The order is forced: the teammate's two changes read before the second Apply.
/// Fault caught: the version of the first gesture's write of the trial kept, a change before the
/// second gesture taken for another writer's after it.
#[test]
fn the_same_value_applied_again_is_kept_as_written() {
    let mut host = Alone::on(&format!("\"{STEPS}\" = 50\n"));
    assert_eq!(host.settings.write(STEPS, "60"), Ok(Level::Project));
    host.flush();
    let mut teammate = match host.link.beside() {
        Ok(link) => link,
        Err(why) => panic!("a second writer: {why}"),
    };
    let key = host.key(STEPS);
    let set = serde_json::json!({"name": STEPS, "value": "65"}).to_string();
    let clear = serde_json::json!({"names": [STEPS]}).to_string();
    for (call, args, shown) in [("setting.set", &set, 65), ("setting.clear", &clear, 60)] {
        let _ = answer_of(&mut teammate, call, args);
        let link = &mut host.link;
        assert!(host.settings.serve_until(link, |settings| {
            settings.value(key) == Some(&SettingValue::Unsigned(shown))
        }));
    }
    assert_eq!(host.settings.write(STEPS, "60"), Ok(Level::Project));
    host.flush();
    assert_eq!(host.settings.note(key), None, "no other writer said");
    assert_eq!(host.given(STEPS), Given::Level(Level::Project));
    assert!(host.project_file().contains(&format!("\"{STEPS}\" = 60")));
    teammate.keep_what_a_test_wrote();
}

/// Two targets chosen one after the other, the answer of the first read while the second waits
/// behind it: the window holds the second. The order is forced: A sent, B waiting, A answered.
/// Fault caught: the host's answer of an older choice taken over the newer one.
#[test]
fn a_target_chosen_after_another_holds_while_the_first_answers() {
    let mut host = Alone::on("");
    assert_eq!(host.settings.choose_target(WindowTarget::Project), Ok(()));
    host.settings.send_calls(&mut host.link);
    assert_eq!(host.settings.choose_target(WindowTarget::Trial), Ok(()));
    let key = host.key(SettingsWindowSettings::SAVE_TARGET_NAME);
    let Some(project) = host
        .settings
        .choices(key)
        .iter()
        .position(|choice| *choice == target_words(WindowTarget::Project))
        .and_then(|rank| u16::try_from(rank).ok())
    else {
        panic!("the choice of the project");
    };
    let link = &mut host.link;
    assert!(host.settings.serve_until(link, |settings| {
        settings.value(key) == Some(&SettingValue::Choice(project))
    }));
    assert_eq!(
        host.settings.target(),
        WindowTarget::Trial,
        "the newer choice"
    );
    host.quiet();
    assert_eq!(host.settings.target(), WindowTarget::Trial);
}

/// A value kept by OK while the provenance of what masks it is still to come: the window closes,
/// what it foresaw of values never applied goes, but the note of this value kept stays, and the
/// value that masks it comes to it. The order is forced: the dry run answered, Apply and the close,
/// then the provenance read. Fault caught: the close moving the generation of the dry runs of a
/// note kept, the warning never said.
#[test]
fn a_value_kept_by_ok_before_the_provenance_keeps_its_warning() {
    let mut host = foreseen_page_size();
    let key = masked_before_provenance(&mut host);
    // OK: the values applied, then the window closed.
    assert_eq!(host.settings.write(PAGE_SIZE, "30"), Ok(Level::Project));
    host.settings.forget_foreseen(None);
    host.flush();
    assert_masked_by_the_player(&host, key);
}

/// A value the program gives (the project opened: `editor.project.path`, through the path the
/// editor's `call_setting` takes) stays in the session, whatever the target of the window: no file
/// of settings is written. Fault caught: the program's own values kept like the person's, the
/// project opened written in the person's file.
#[test]
fn a_value_the_program_gives_writes_no_file() {
    let mut host = Alone::on(&format!("\"{STEPS}\" = 50\n"));
    let before = host.project_file();
    let project = ProjectSettings::PATH_NAME;
    let folder = host.folder.project().to_string_lossy().into_owned();
    assert_eq!(
        host.settings.give_from_program(project, Some(&folder)),
        Ok(())
    );
    host.flush();
    assert_eq!(
        host.given(project),
        Given::Level(Level::Trial),
        "in the session"
    );
    assert_eq!(host.project_file(), before, "the project is not touched");
    let host = host.restart();
    assert!(
        !host.person_files().contains(project),
        "nor the person's file"
    );
}

/// The project's value wins over the person's Global one (Default < Global < Project); the button
/// of the line takes the value back one level at a time, the project's then Global's
/// (`setting.all_projects.clear`). Fault caught: a hierarchy upside down, or a button that skips
/// Global.
#[test]
fn a_project_value_beats_the_all_projects_one() {
    let mut host = Alone::on(&format!("\"{STEPS}\" = 50\n"));
    let global = host.call(
        "setting.all_projects.set",
        &serde_json::json!({"name": STEPS, "value": "80"}).to_string(),
    );
    assert_eq!(
        global.pointer("/status"),
        Some(&serde_json::json!("done")),
        "{global}"
    );
    assert_eq!(host.settings.ask_origin(STEPS), Ok(()));
    host.flush();
    assert_eq!(host.words(STEPS), "50", "the project wins");
    assert_eq!(host.given(STEPS), Given::Level(Level::Project));
    let back = host.settings.would_return(host.key(STEPS));
    assert_eq!(
        back.map(|(position, value)| (Level::of_position(position), value)),
        Some((Some(Level::AllProjects), "80")),
        "Global comes back: {back:?}"
    );
    for (value, given) in [
        ("80", Given::Level(Level::AllProjects)),
        ("1000", Given::Default),
    ] {
        assert!(host.settings.put_back(STEPS).is_ok());
        host.flush();
        assert_eq!(host.words(STEPS), value);
        assert_eq!(host.given(STEPS), given);
    }
    let (_, text) = host.all_projects_file();
    assert!(!text.contains(STEPS), "out of Global: {text}");
}

/// A value written in Global under a value of the project: the dry run says it before anything is
/// written, with the project's value, and the button of the note writes the value for this
/// project instead. Fault caught: a value of Global without effect in silence.
#[test]
fn an_all_projects_value_under_a_project_value_says_so_before() {
    let mut host = Alone::on(&format!("\"{STEPS}\" = 8\n"));
    assert_eq!(
        host.settings.choose_target(WindowTarget::AllProjects),
        Ok(())
    );
    host.flush();
    let before = host.all_projects_file().1;
    assert_eq!(host.settings.foresee(STEPS, "12"), Ok(()));
    host.flush();
    assert_eq!(
        host.all_projects_file().1,
        before,
        "a dry run writes nothing"
    );
    let key = host.key(STEPS);
    let Some(LineNote::Masked {
        written, by, value, ..
    }) = host.settings.note(key).cloned()
    else {
        panic!("said before: {:?}", host.settings.note(key));
    };
    assert_eq!(
        (written, &*by, &*value),
        (Level::AllProjects, "project", "8")
    );
    let settings = std::mem::replace(&mut host.settings, crate::test_kit::settings());
    let (_, session) = crate::test_kit::opened_on(settings, 0);
    let config = english_window(&session);
    assert_eq!(
        config.note_of(STEPS),
        Some((
            "Project sets 8 here: the value written will not apply.",
            "Write for this project"
        )),
    );
}

/// A preference of the editor applied with no target chosen goes to Global (`setting.save {to:
/// all_projects}`), and another project of the same person opens with it. Fault caught: a
/// preference to set again in every project.
#[test]
fn an_editor_preference_goes_to_all_projects_and_follows_every_project() {
    let mut host = Alone::on("");
    assert_eq!(host.settings.write(LOG_LINES, "77"), Ok(Level::AllProjects));
    host.flush();
    assert_eq!(host.given(LOG_LINES), Given::Level(Level::AllProjects));
    assert!(host.all_projects_file().1.contains(LOG_LINES), "in Global");
    assert!(
        !host.project_file().contains(LOG_LINES),
        "never in the project"
    );
    // Another project, the same person: its host reads Global.
    let Alone {
        settings,
        link,
        folder,
        _turn,
    } = host;
    drop(link);
    drop(settings);
    let other = HostTestFolder::new(None);
    let started = crate::engine_host::HostStart::begin(
        crate::engine_host::arguments(&other.project(), &[], &folder.facts()),
        (TEST_WAIT_LIMIT, TEST_WAIT_LIMIT),
        &crate::engine_settings::FOLLOWED,
        (
            crate::engine_host::HostWake::new(),
            t3dd_engine::ProgramCommands::NONE,
        ),
    )
    .join(TEST_WAIT_LIMIT);
    let (mut link, served) = match started {
        Ok(joined) => joined,
        Err(absent) => panic!("the host of the other project starts: {}", absent.why),
    };
    let mut settings = EngineSettings::of_host(served.follows);
    assert!(settings.serve_until(&mut link, |settings| {
        !settings.schema_pending() && !settings.waits()
    }));
    let Some(key) = settings.key(LOG_LINES) else {
        panic!("{LOG_LINES} has a line");
    };
    assert_eq!(settings.value(key), Some(&SettingValue::Unsigned(77)));
    assert_eq!(settings.given(key), Some(&Given::Level(Level::AllProjects)));
    drop(link);
}

/// « Put in the project » of a value of Global: written in the project, then taken out of Global,
/// two files written, each with its previous version. Fault caught: a value of Global left in
/// Global too, or a previous version lost.
#[test]
fn moving_an_all_projects_value_to_the_project_writes_two_files_each_with_its_previous_version() {
    let mut host = Alone::on(&format!("\"{PAGE_SIZE}\" = 40\n"));
    for value in ["80", "81"] {
        let global = host.call(
            "setting.all_projects.set",
            &serde_json::json!({"name": STEPS, "value": value}).to_string(),
        );
        assert_eq!(
            global.pointer("/status"),
            Some(&serde_json::json!("done")),
            "{global}"
        );
    }
    let (path, _) = host.all_projects_file();
    assert!(!path.is_empty(), "the host names the file of Global");
    let (project_before, global_before) = (host.previous_versions(), host.versions_of(&path));
    host.quiet();
    let key = host.key(STEPS);
    let link = &mut host.link;
    assert!(host.settings.serve_until(link, |settings| {
        settings.given(key) == Some(&Given::Level(Level::AllProjects))
    }));
    assert_eq!(host.settings.move_to(STEPS, Level::Project), Ok(()));
    host.flush();
    assert_eq!(host.given(STEPS), Given::Level(Level::Project));
    assert!(host.project_file().contains(&format!("\"{STEPS}\" = 81")));
    assert!(!host.all_projects_file().1.contains(STEPS), "out of Global");
    assert_eq!(
        host.previous_versions(),
        project_before + 1,
        "the project's"
    );
    assert_eq!(host.versions_of(&path), global_before + 1, "Global's");
}

/// A rate the host would refuse says why on its line before it is written, and a rate it admits
/// takes the refusal away. Fault caught: a value refused only once Apply is pressed.
#[test]
fn a_rate_the_host_would_refuse_says_why_before_it_is_written() {
    let mut host = Alone::on("");
    let rate = "frame.sim.rate_hz";
    let key = host.key(rate);
    assert_eq!(host.settings.foresee(rate, "23.976"), Ok(()));
    let link = &mut host.link;
    assert!(host.settings.serve_until(link, |settings| {
        matches!(settings.note(key), Some(LineNote::Refused(_)))
    }));
    assert_eq!(host.settings.foresee(rate, "24000/1001"), Ok(()));
    host.flush();
    assert_eq!(host.settings.note(key), None);
}

/// A refusal foreseen goes with the value that waited (Cancel). Fault caught: a line that says a
/// value is refused when none waits.
#[test]
fn a_refusal_foreseen_goes_with_its_value() {
    let mut host = Alone::on("");
    let rate = "frame.sim.rate_hz";
    let key = host.key(rate);
    assert_eq!(host.settings.foresee(rate, "1/0"), Ok(()));
    host.flush();
    assert!(matches!(
        host.settings.note(key),
        Some(LineNote::Refused(_))
    ));
    host.settings.forget_foreseen(None);
    assert_eq!(host.settings.note(key), None);
}

/// The dry run of a choice asks the host for its name, as its write does. Fault caught: its rank
/// sent, which the host refuses, said on the line of each choice made.
#[test]
fn a_choice_foreseen_is_one_the_host_takes() {
    let mut host = Alone::on("");
    let theme = LookSettings::THEME_NAME;
    let key = host.key(theme);
    for rank in ["0", "1"] {
        assert_eq!(host.settings.foresee(theme, rank), Ok(()));
        host.flush();
        assert_eq!(host.settings.note(key), None, "the choice {rank}");
    }
}
