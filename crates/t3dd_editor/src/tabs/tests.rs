use std::path::{Path, PathBuf};

use super::*;
use crate::command::codes;
use crate::history::Point;
use crate::scene_file::{Answer, Job, SceneFiles};
use crate::scene_thread::SceneThread;
use crate::session::{FilesAsk, Host};
use crate::test_kit::{box_made, chosen, opened, played, until};

const RATE_HZ: u32 = 60;
const CASTLE: &str = "/work/Castle";
const FOREST: &str = "/work/Forest";

/// The session of the project `folder`, its engine serving.
fn on(folder: &str) -> (Host, Session) {
    let (host, mut session) = opened(0);
    session.editor.scene.in_project(PathBuf::from(folder));
    session.editor.change.serves(folder.to_owned(), false);
    (host, session)
}

/// Calls `name` with `args` by the registry: the code of its refusal, and what it says.
fn call(host: &mut Host, session: &mut Session, name: &str, args: &str) -> serde_json::Value {
    let answer = host.call_json(name, args).or_else(|| {
        host.boundary(session);
        host.answer()
    });
    let written = answer.map(|answer| answer.to_json(host.shared_registry()));
    serde_json::from_str(&written.unwrap_or_default()).unwrap_or_default()
}

/// The change asked goes to its end: the project `folder` read, shown, its engine serving.
fn goes_to(session: &mut Session, folder: &str) -> bool {
    let came = match change_to(session, Path::new(folder), RATE_HZ) {
        Ok(came) => came,
        Err(why) => panic!("{why}"),
    };
    session.editor.change.engine_stopped();
    session.editor.change.serves(folder.to_owned(), false);
    let _ = session.editor.tabs.settled();
    came
}

/// The changes not saved of the scene shown.
fn point(session: &Session) -> Option<Point> {
    session.editor.history.unsaved_point()
}

/// Two projects in tabs, each with changes not saved, gone from one to the other and back: each has
/// its entities, its choice, its camera, its edits to undo and its changes as they were left, and what
/// one undoes never touches the other. Faults posed: the history of the project shown not swapped →
/// the undo of a project edits the other; the place not kept → its changes lost without a word.
#[test]
fn two_projects_with_changes_not_saved_go_and_come_back_without_a_loss() {
    let (mut host, mut session) = on(CASTLE);
    let kept = box_made(&mut host, &mut session);
    let (castle, entities) = (point(&session), session.swarm.entities());
    let (undo, camera) = (
        session.editor.history.depths(),
        session.editor.camera.target(),
    );
    assert!(castle.is_some(), "a change not saved");
    let answer = call(
        &mut host,
        &mut session,
        "editor.project.open",
        r#"{"folder": "/work/Forest", "tab": true}"#,
    );
    assert_eq!(answer["status"], "pending", "nothing to forget: {answer}");
    assert!(goes_to(&mut session, FOREST), "a scene of its own");
    assert_eq!(point(&session), None, "nothing changed there");
    assert_eq!(session.editor.history.depths(), (0, 0), "nothing to undo");
    for _ in 0..2 {
        let _made = box_made(&mut host, &mut session);
    }
    let forest = (point(&session), session.swarm.entities());
    let forest_count = session.editor.kept().selection.changes();

    let back = r#"{"folder": "/work/Castle"}"#;
    let answer = call(&mut host, &mut session, "editor.project.open", back);
    assert_eq!(answer["status"], "pending", "its tab keeps it: {answer}");
    assert!(goes_to(&mut session, CASTLE));
    assert_eq!(chosen(&session), kept, "the choice");
    let count = session.editor.kept().selection.changes();
    assert!(count > forest_count, "what shows the choice reads it again");
    assert_eq!(
        (point(&session), session.swarm.entities()),
        (castle, entities)
    );
    assert_eq!(session.editor.history.depths(), undo);
    assert_eq!(session.editor.camera.target(), camera);
    let undone = played(&mut host, &mut session, crate::command::Action::Undo);
    assert_eq!(undone, Some(t3dd_command::Status::Done));
    assert_eq!(point(&session), None, "back to the scene opened");

    let answer = call(&mut host, &mut session, "editor.project.open_next", "{}");
    assert_eq!(answer["status"], "pending", "{answer}");
    assert!(goes_to(&mut session, FOREST));
    assert_eq!((point(&session), session.swarm.entities()), forest);
    assert_eq!(
        session.editor.tabs.folders(),
        [CASTLE, FOREST].map(PathBuf::from)
    );
}

/// What a person agrees to lose is named by the projects it is of: the same changes, another project
/// shown, are another state, and she is asked again. A tab with changes counts though the project
/// shown has none, as the system closes the editor. Faults posed: the state made of the numbers of
/// the changes alone → an agreement given for a project loses those of the one shown since; the
/// project shown alone looked at.
#[test]
fn the_changes_a_person_agrees_to_lose_are_those_of_the_project_shown_then() {
    let (mut host, mut session) = on(CASTLE);
    assert_eq!(unsaved_state(&session.editor), None);
    let _made = box_made(&mut host, &mut session);
    let castle = unsaved_state(&session.editor);
    let exact = 1 << (f64::MANTISSA_DIGITS - 1);
    assert!(castle.is_some_and(|state| state < exact), "{castle:?}");
    let open = r#"{"folder": "/work/Forest", "tab": true}"#;
    let _ = call(&mut host, &mut session, "editor.project.open", open);
    assert!(goes_to(&mut session, FOREST));
    let parked = unsaved_state(&session.editor);
    assert!(parked.is_some(), "of a tab not shown");
    assert_ne!(parked, castle, "another project shown");
    let _made = box_made(&mut host, &mut session);
    assert_ne!(unsaved_state(&session.editor), parked, "one change more");
    let back = r#"{"folder": "/work/Castle"}"#;
    let _ = call(&mut host, &mut session, "editor.project.open", back);
    let both = unsaved_state(&session.editor);
    assert!(goes_to(&mut session, CASTLE));
    assert_ne!(unsaved_state(&session.editor), both, "the other one shown");
}

/// A tab closed asks for its changes, and leaves nothing behind however many times one opens and
/// closes: no place kept, one place at a time for the window to end. A program finds which tabs are
/// open and which have changes. Faults posed: the changes of a tab not shown lost by its close without
/// a word; the places closed kept → the memory of each stays.
#[test]
fn ten_tabs_opened_and_closed_leave_nothing_and_changes_are_asked_for() {
    const TIMES: usize = 10;
    const CLOSE: &str = "editor.project.close";
    let (mut host, mut session) = on(CASTLE);
    let open = r#"{"folder": "/work/Forest", "tab": true}"#;
    for _ in 0..TIMES {
        let _ = call(&mut host, &mut session, "editor.project.open", open);
        assert!(goes_to(&mut session, FOREST));
        let _made = box_made(&mut host, &mut session);
        let _ = call(
            &mut host,
            &mut session,
            "editor.project.open",
            r#"{"folder": "/work/Castle"}"#,
        );
        assert!(goes_to(&mut session, CASTLE));
        let of = r#"{"folder": "/work/Forest"}"#;
        let refused = call(&mut host, &mut session, CLOSE, of);
        assert_eq!(
            refused["error"]["code"],
            codes::UNSAVED.as_str(),
            "{refused}"
        );
        let forgets = r#"{"folder": "/work/Forest", "discard": true}"#;
        let closed = call(&mut host, &mut session, CLOSE, forgets);
        assert_eq!(closed["status"], "done", "{closed}");
        assert_eq!(session.editor.tabs.take_left().len(), 1, "ended once");
        assert!(
            session.editor.tabs.folders().is_empty(),
            "one project alone"
        );
        assert!(session.editor.tabs.take_parked().is_empty());
    }
}

/// A project that was not read, or not made, changes nothing of the one shown, whose engine serves
/// still: the next one opened in a tab keeps it in its own. Fault posed: the step of the change alone
/// looked at → the project shown closes without a word, its tab gone.
#[test]
fn a_project_not_made_leaves_the_one_shown_its_tab() {
    let (mut host, mut session) = on(CASTLE);
    let create = r#"{"name": "Taken", "folder": "/work", "tab": true}"#;
    let asked = call(&mut host, &mut session, "editor.project.create", create);
    assert_eq!(asked["status"], "pending", "{asked}");
    let taken = crate::engine_host::NotStarted::default();
    session.editor.change.fail(taken);
    let create = r#"{"name": "Forest", "folder": "/work", "tab": true}"#;
    let asked = call(&mut host, &mut session, "editor.project.create", create);
    assert_eq!(asked["status"], "pending", "{asked}");
    assert!(goes_to(&mut session, FOREST), "a scene of its own");
    assert_eq!(
        session.editor.tabs.folders(),
        [CASTLE, FOREST].map(PathBuf::from)
    );
}

/// The window, for a test without one: what the commands asked of the files of the scenes goes to
/// their thread, by the functions of the editor, and its answers take their place in the session.
struct Files {
    scenes: SceneThread,
}

impl Files {
    /// Does what is asked of the files of the scenes, to its end.
    fn follow(&mut self, session: &mut Session) {
        for asked in session.editor.take_files_asked() {
            let job = match asked {
                FilesAsk::Save(ask) => {
                    session.editor.scene.saving += 1;
                    self.scenes.save_job(session, ask)
                }
                FilesAsk::Rescue => continue,
                FilesAsk::Open { path, forgetting } => {
                    let boxes = session.swarm.swarm();
                    session.editor.making = Some(boxes);
                    Job::Open {
                        project: session.editor.scene.bounds_of(path.as_deref()),
                        path,
                        key: session.ids.next(),
                        most_bytes: session.settings.followed().scene_file.now().most_bytes,
                        boxes,
                        rate_hz: RATE_HZ,
                        forgetting,
                        rescue: None,
                    }
                }
            };
            assert!(self.scenes.give(job, || SceneFiles::start(|| {})).is_ok());
            let mut came = None;
            assert!(until(|| {
                came = self.scenes.take();
                came.is_some()
            }));
            match came {
                Some(Ok(Answer::Opened { path, opened, .. })) => {
                    session.editor.making = None;
                    let opened = opened.unwrap_or_else(|why| panic!("{path:?}: {why}"));
                    let scenes = &mut self.scenes;
                    crate::world_swap::scene_opened(session, scenes, path, *opened, RATE_HZ)
                        .unwrap_or_else(|why| panic!("{why}"));
                }
                Some(Ok(Answer::Saved {
                    id,
                    path,
                    point,
                    written,
                    ..
                })) => {
                    session.editor.scene.saving -= 1;
                    assert_eq!(written, Ok(None), "{}", path.display());
                    let _ = session.editor.saved(id, &path, point);
                }
                _ => panic!("the answer of the job given"),
            }
        }
    }
}

/// A program goes the whole way by commands alone: it makes a project, which opens on its first
/// scene, empty; puts an entity in it, is refused the close while it is not saved, saves, closes the
/// project, opens it again, and the entity is there. The window is played by the functions it calls;
/// no engine and no window. Faults posed: the first scene not asked → the entity goes in the scene of
/// example, without a file, and its saving is refused; the scene not written → the project comes back
/// empty.
#[test]
fn a_program_makes_edits_saves_closes_and_opens_a_project_by_commands_alone() {
    const OPEN: &str = "editor.scene.open";
    let place = crate::test_kit::HostTestFolder::new(None);
    let shown = place.project().display().to_string();
    let (mut host, mut session) = on(&shown);
    let mut files = Files {
        scenes: SceneThread::default(),
    };
    let first = serde_json::json!({ "path": t3dd_project_settings::FIRST_SCENE }).to_string();
    let scene = |session: &Session| (session.swarm.entities(), session.editor.history.unsaved());

    let create = serde_json::json!({ "name": "Castle", "folder": shown }).to_string();
    let asked = call(&mut host, &mut session, "editor.project.create", &create);
    assert_eq!(asked["status"], "pending", "{asked}");
    let make = session.editor.make_asked.take();
    assert!(make.is_some_and(|make| make.make().is_ok()));
    let folder = place.project().join("Castle");
    let castle = folder.display().to_string();
    let found = crate::panels::project_found(&folder, crate::test_kit::WHOLE_WALK);
    let scenes = found.map(|found| found.scenes).unwrap_or_default();
    assert_eq!(scenes.len(), 1);
    assert!(!goes_to(&mut session, &castle), "in place of the one shown");
    session.editor.scene.in_project(folder.clone());
    let opened = call(&mut host, &mut session, OPEN, &first);
    assert!(opened["error"].is_null(), "{opened}");
    files.follow(&mut session);
    assert_eq!(scene(&session), (0, false), "an empty scene");

    let _made = box_made(&mut host, &mut session);
    let with_one = session.swarm.entities();
    assert_eq!(with_one, 1);
    let refused = call(&mut host, &mut session, "editor.project.close", "{}");
    assert_eq!(refused["error"]["code"], codes::UNSAVED.as_str());
    let saved = call(&mut host, &mut session, "editor.scene.save", "{}");
    assert!(saved["error"].is_null(), "{saved}");
    files.follow(&mut session);
    assert!(!session.editor.history.unsaved(), "saved");

    let closed = call(&mut host, &mut session, "editor.project.close", "{}");
    assert_eq!(closed["status"], "pending", "{closed}");
    session.editor.change.engine_stopped();
    session.editor.change.close();
    session.editor.scene.open_asked = Some(None);
    files.follow(&mut session);
    let refused = call(&mut host, &mut session, "editor.entity.create", "{}");
    assert_eq!(refused["error"]["code"], codes::NO_PROJECT.as_str());

    let again = serde_json::json!({ "folder": castle }).to_string();
    let asked = call(&mut host, &mut session, "editor.project.open", &again);
    assert_eq!(asked["status"], "pending", "{asked}");
    assert!(!goes_to(&mut session, &castle));
    let opened = call(&mut host, &mut session, OPEN, &first);
    assert!(opened["error"].is_null(), "{opened}");
    files.follow(&mut session);
    assert_eq!(scene(&session), (with_one, false), "as it was saved");
    let second = call(&mut host, &mut session, "editor.project.create", &create);
    assert_eq!(second["error"]["code"], "project.already_exists");
}

/// The tab shown closed, the one beside it takes its place as it was left; the last one closed, no
/// project is open. Fault posed: the project shown kept in a tab as its close goes to the next one.
#[test]
fn closing_the_tab_shown_shows_the_one_beside_it() {
    let (mut host, mut session) = on(CASTLE);
    let _made = box_made(&mut host, &mut session);
    let castle = point(&session);
    let open = r#"{"folder": "/work/Forest", "tab": true}"#;
    let _ = call(&mut host, &mut session, "editor.project.open", open);
    assert!(goes_to(&mut session, FOREST));
    let closed = call(&mut host, &mut session, "editor.project.close", "{}");
    assert_eq!(closed["status"], "pending", "{closed}");
    assert!(session.editor.tabs.closes());
    assert!(goes_to(&mut session, CASTLE));
    assert_eq!(point(&session), castle);
    assert!(session.editor.tabs.folders().is_empty());
    assert_eq!(session.editor.tabs.take_left().len(), 1, "the one closed");
}

/// What a program asks of a project whose tab is not shown is refused, and the refusal names the
/// command that shows it. Fault posed: the refusal of any file out of the project → the program does
/// not learn that the project is open.
#[test]
fn a_program_that_aims_at_a_tab_not_shown_reads_how_to_show_it() {
    let (mut host, mut session) = on(CASTLE);
    let open = r#"{"folder": "/work/Forest", "tab": true}"#;
    let _ = call(&mut host, &mut session, "editor.project.open", open);
    assert!(goes_to(&mut session, FOREST));
    let file = r#"{"path": "/work/Castle/Hall.scene.toml"}"#;
    let refused = call(&mut host, &mut session, "editor.scene.open", file);
    let said = refused["error"].to_string();
    assert!(said.contains("editor.project.open"), "{refused}");
    assert!(said.contains("show it first"), "{refused}");
    assert!(said.contains(CASTLE), "{refused}");
}

/// The editor asked to quit is refused while a tab not shown has changes nobody agreed to lose. Fault
/// posed: the scene shown alone looked at → the changes of the others lost without a word.
#[test]
fn the_editor_does_not_quit_on_changes_of_a_tab_not_shown() {
    let (mut host, mut session) = on(CASTLE);
    let _made = box_made(&mut host, &mut session);
    let open = r#"{"folder": "/work/Forest", "tab": true}"#;
    let _ = call(&mut host, &mut session, "editor.project.open", open);
    assert!(goes_to(&mut session, FOREST));
    assert!(
        !session.editor.history.unsaved(),
        "nothing in the one shown"
    );
    let refused = call(&mut host, &mut session, "editor.app.close", "{}");
    assert_eq!(
        refused["error"]["code"],
        codes::UNSAVED.as_str(),
        "{refused}"
    );
    session.editor.tabs.agree(Path::new(CASTLE), true);
    let closes = call(&mut host, &mut session, "editor.app.close", "{}");
    assert!(closes["error"].is_null(), "agreed to: {closes}");
}
