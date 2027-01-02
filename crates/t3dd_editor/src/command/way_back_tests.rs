//! How what a command of the editor takes away comes back: what its answer names, played as a
//! terminal plays it, puts it back.

use super::{codes, entity_args};
use crate::session::{Host, Session};

/// The answer of `name` to `json`, applied at the next boundary and done.
fn done((host, session): (&mut Host, &mut Session), name: &str, json: &str) -> serde_json::Value {
    if let Some(refused) = host.call_json(name, json) {
        panic!("{name} {json}, refused at once: {:?}", refused.status);
    }
    host.boundary(session);
    let Some(envelope) = host.answer() else {
        panic!("{name} answers");
    };
    assert_eq!(envelope.error_code(), None, "{name} {json}");
    let answer = envelope.json_value(host.shared_registry());
    host.give_back(envelope);
    answer
}

/// Plays the command `answer` names as what undoes its call: the answer of that one.
fn undone(
    host_session: (&mut Host, &mut Session),
    answer: &serde_json::Value,
) -> serde_json::Value {
    let back = &answer["way_back"];
    let Some(command) = back["command"].as_str() else {
        panic!("a command undoes it: {answer}");
    };
    done(host_session, command, &back["args"].to_string())
}

/// What a person sees of the scene: each object, its values and its name, without the handles, which
/// a removal undone changes.
fn seen(session: &mut Session) -> Vec<String> {
    let mut seen = Vec::new();
    let walked = session.swarm.visit(|_, one| seen.push(format!("{one:?}")));
    assert!(walked.is_ok());
    seen.sort();
    seen
}

/// Each edit of an object names `editor.edit.undo`, which puts the scene back; that one names
/// `editor.edit.redo`, which makes the edit again. Faults this test is made to see: the step not said
/// by a command; a redo named by the redo.
#[test]
fn an_edit_of_an_object_is_undone_by_what_its_answer_names() {
    let (mut host, mut session) = crate::test_kit::opened(0);
    let of = |session: &Session, more: &str| {
        let entity = entity_args(crate::test_kit::chosen(session));
        format!(
            r#"{{"entity": {{"index": {}, "generation": {}}}{more}}}"#,
            entity.index, entity.generation
        )
    };
    done((&mut host, &mut session), "editor.entity.create", "{}");
    for (name, more) in [
        (
            "editor.entity.move",
            r#", "to_x": 1.0, "to_y": 2.0, "to_z": 3.0"#,
        ),
        ("editor.position.set", r#", "x": 4.0, "y": 1.0, "z": 0.0"#),
        ("editor.rotation.set", r#", "y": 45.0"#),
        ("editor.scale.set", r#", "x": 2.0"#),
        ("editor.colour.set", r#", "red": 1, "green": 2, "blue": 3"#),
        (
            "editor.colour_shown.set",
            r#", "red": 9, "green": 8, "blue": 7"#,
        ),
        ("editor.entity_name.set", r#", "name": "Lamp""#),
        ("editor.visibility.set", r#", "shown": false"#),
        ("editor.entity.remove", ""),
    ] {
        let before = seen(&mut session);
        let json = of(&session, more);
        let answer = done((&mut host, &mut session), name, &json);
        let after = seen(&mut session);
        assert_ne!(before, after, "{name} changes the scene");
        assert_eq!(answer["way_back"]["command"], "editor.edit.undo", "{name}");
        let again = undone((&mut host, &mut session), &answer);
        assert_eq!(seen(&mut session), before, "{name} undone");
        assert_eq!(again["way_back"]["command"], "editor.edit.redo", "{name}");
        let made = undone((&mut host, &mut session), &again);
        assert_eq!(seen(&mut session), after, "{name} made again");
        assert_eq!(made["way_back"]["command"], "editor.edit.undo", "{name}");
        done((&mut host, &mut session), "editor.edit.undo", "{}");
    }
}

/// An edit that changes nothing names no undo: the one before would be undone in its place. Fault
/// this test is made to see: the undo named whatever the call did.
#[test]
fn an_edit_that_changes_nothing_names_no_undo() {
    let (mut host, mut session) = crate::test_kit::opened(0);
    done((&mut host, &mut session), "editor.entity.create", "{}");
    let entity = entity_args(crate::test_kit::chosen(&session));
    let json = format!(
        r#"{{"entity": {{"index": {}, "generation": {}}}, "shown": true}}"#,
        entity.index, entity.generation
    );
    let answer = done((&mut host, &mut session), "editor.visibility.set", &json);
    assert!(answer["way_back"].is_null(), "{answer}");
}

/// A step of the history chosen names the row the scene stood on. Fault this test is made to see: the
/// row asked named.
#[test]
fn a_step_of_the_history_chosen_names_the_row_left() {
    let (mut host, mut session) = crate::test_kit::opened(0);
    for _ in 0..3 {
        done((&mut host, &mut session), "editor.entity.create", "{}");
    }
    let before = seen(&mut session);
    let answer = done(
        (&mut host, &mut session),
        "editor.history_step.set",
        r#"{"row": 1}"#,
    );
    assert_ne!(seen(&mut session), before);
    undone((&mut host, &mut session), &answer);
    assert_eq!(seen(&mut session), before);
}

/// A scene opened names the one it replaces, and says that nothing brings back the changes not saved
/// it forgot. Faults this test is made to see: the file opened named; the loss not said.
#[test]
fn a_scene_opened_names_the_one_before_or_says_what_is_lost() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let project = folder.project();
    let (mut host, mut session) = crate::test_kit::opened(0);
    session.editor.scene.in_project(project.clone());
    let first = project.join("First.scene.toml");
    session.editor.scene.shows(Some(first.clone()));
    let open = r#"{"path": "Second.scene.toml", "discard": true}"#;
    let answer = done((&mut host, &mut session), "editor.scene.open", open);
    assert_eq!(answer["way_back"]["command"], "editor.scene.open");
    assert_eq!(
        answer["way_back"]["args"]["path"],
        first.display().to_string()
    );
    // The scene asked for is not read in a test, and no other opens meanwhile.
    session.editor.scene.open_asked = None;
    session.editor.history.mark_unsaved();
    host.say_unsaved_work(&session);
    let answer = done((&mut host, &mut session), "editor.scene.open", open);
    assert_eq!(answer["way_back"]["loses_work"], true, "{answer}");
    session.editor.scene.open_asked = None;
    let answer = done(
        (&mut host, &mut session),
        "editor.app.close",
        r#"{"discard": true}"#,
    );
    assert_eq!(answer["way_back"]["loses_work"], true, "{answer}");
}

/// The close of the editor is given up by what its answer names, and a tab closed opens again. Fault
/// this test is made to see: a tab named by its place in the band.
#[test]
fn a_close_names_what_opens_again() {
    let (mut host, mut session) = crate::test_kit::opened(0);
    let answer = done((&mut host, &mut session), "editor.app.close", "{}");
    assert!(session.editor.close.is_some());
    undone((&mut host, &mut session), &answer);
    assert!(session.editor.close.is_none());
    done(
        (&mut host, &mut session),
        "editor.document.open",
        r#"{"document": 2}"#,
    );
    let documents = |session: &Session| {
        let kept = &session.editor.kept().documents;
        let mut open: Vec<_> = (0..kept.count())
            .filter_map(|tab| kept.document(tab))
            .collect();
        open.sort_unstable();
        open
    };
    let before = documents(&session);
    let tab = r#"{"tab": 1}"#;
    let answer = done((&mut host, &mut session), "editor.document.close", tab);
    assert_ne!(documents(&session), before);
    undone((&mut host, &mut session), &answer);
    assert_eq!(documents(&session), before);
}

/// A project opened, or closed, names the one shown before. Faults this test is made to see: the
/// project opened named; the loss not said.
#[test]
fn a_project_opened_or_closed_names_the_one_before() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let project = folder.project();
    for (name, json) in [
        (
            "editor.project.open",
            r#"{"folder": "/games/Other", "discard": true}"#,
        ),
        ("editor.project.close", r#"{"discard": true}"#),
    ] {
        for unsaved in [false, true] {
            let (mut host, mut session) = crate::test_kit::opened(0);
            session.editor.scene.in_project(project.clone());
            if unsaved {
                session.editor.history.mark_unsaved();
                host.say_unsaved_work(&session);
            }
            if let Some(refused) = host.call_json(name, json) {
                panic!("{name}: {:?}", refused.status);
            }
            host.boundary(&mut session);
            let Some(envelope) = host.answer() else {
                panic!("{name} answers");
            };
            let back = envelope.json_value(host.shared_registry())["way_back"].clone();
            host.give_back(envelope);
            if unsaved {
                assert_eq!(back["loses_work"], true, "{name}: {back}");
            } else {
                assert_eq!(back["command"], "editor.project.open", "{name}: {back}");
                let shown = project.display().to_string();
                assert_eq!(back["args"]["folder"], shown, "{name}");
            }
        }
    }
}

/// A shortcut given is given back; keys taken from another action say that nothing gives them back in
/// one call. Faults this test is made to see: the keys given named; the other action forgotten.
#[test]
fn a_shortcut_given_is_given_back() {
    let (mut host, mut session) = crate::test_kit::opened(0);
    let held = session.shortcuts.written();
    let give =
        |keys: &str| format!(r#"{{"action": "editor.edit.undo", "slot": 0, "keys": "{keys}"}}"#);
    let answer = done(
        (&mut host, &mut session),
        "editor.shortcut.set",
        &give("⌘U"),
    );
    assert_ne!(session.shortcuts.written(), held);
    undone((&mut host, &mut session), &answer);
    assert_eq!(session.shortcuts.written(), held);
    done(
        (&mut host, &mut session),
        "editor.shortcut.set",
        &give("⌘U"),
    );
    let held = session.shortcuts.written();
    let answer = done((&mut host, &mut session), "editor.shortcut.set", &give(""));
    undone((&mut host, &mut session), &answer);
    assert_eq!(session.shortcuts.written(), held);
    let other = r#"{"action": "editor.edit.redo", "slot": 0, "keys": "⌘U"}"#;
    let answer = done((&mut host, &mut session), "editor.shortcut.set", other);
    assert_eq!(answer["way_back"]["loses_work"], false, "{answer}");
}

/// More boxes are taken back by fewer, until one of them is changed. Fault this test is made to see:
/// the other command named over a change lost.
#[test]
fn more_boxes_are_taken_back_by_fewer_until_one_is_changed() {
    let (mut host, mut session) = crate::test_kit::opened(crate::swarm::BASE_ENTITIES);
    let answer = done((&mut host, &mut session), "editor.swarm.add", "{}");
    assert_eq!(answer["way_back"]["command"], "editor.swarm.remove");
    session.editor.asked_world = None;
    let (object, _) = crate::test_kit::first_entity(&mut session, "a box of the swarm", |_| true);
    let object = entity_args(object);
    let json = format!(
        r#"{{"entity": {{"index": {}, "generation": {}}}}}"#,
        object.index, object.generation
    );
    done((&mut host, &mut session), "editor.entity.remove", &json);
    let answer = done((&mut host, &mut session), "editor.swarm.add", "{}");
    assert_eq!(answer["way_back"]["loses_work"], false, "{answer}");
    let code = super::scene_tests::code_of((&mut host, &mut session), "editor.swarm.add", "{}");
    assert_eq!(code, Some(codes::MAKING), "one world at a time");
}

/// A saving names what puts back the version it replaces, with its number, and that call names its
/// own; the scene that shows the file put back has changes not saved; without copies kept, the answer
/// says that nothing undoes it. Faults this test is made to see: a saving said to take nothing away;
/// the scene said saved though its file holds another version.
#[test]
fn a_saving_names_what_puts_back_the_version_it_replaces() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let (mut host, mut session) = crate::test_kit::opened(0);
    session
        .editor
        .scene
        .in_project(folder.project().to_path_buf());
    let hall = r#"{"path": "Hall"}"#;
    let answer = done((&mut host, &mut session), "editor.scene.save_as", hall);
    let back = &answer["way_back"];
    assert_eq!(back["command"], "editor.scene_file.restore", "{answer}");
    assert_eq!(back["args"]["save"], answer["result"]["save"], "{answer}");
    let Some(ask) = session.editor.scene.save_asked.pop() else {
        panic!("the saving is asked");
    };
    session.editor.written(ask.id, (&ask.path, ask.point), None);
    assert!(!session.editor.history.unsaved());
    let restored = undone((&mut host, &mut session), &answer);
    assert_eq!(
        restored["way_back"]["args"]["save"], restored["result"]["save"],
        "{restored}"
    );
    let Some(asked) = session.editor.scene.save_asked.pop() else {
        panic!("the version before is asked");
    };
    assert_eq!((asked.back, &asked.path), (Some(ask.id), &ask.path));
    let note = crate::scene_file::SavedNote::PutBack;
    session
        .editor
        .written(asked.id, (&asked.path, asked.point), Some(&note));
    assert!(session.editor.history.unsaved(), "its file holds another");
    // Answered: one copy of the file is kept, that of the last saving; a saving that replaced
    // nothing is known no more.
    let scene = &mut session.editor.scene;
    assert_eq!(scene.written.len(), 2);
    scene.copy_known(asked.id, &asked.path, Some(1));
    assert_eq!(scene.written, [(asked.id, asked.path.clone())]);
    // A saving of that file asked and not written yet takes the place of its one copy.
    assert!(!scene.copy_goes(asked.id, &asked.path, 1));
    scene.written.push((scene.next_save, asked.path.clone()));
    scene.next_save += 1;
    scene.saving = 1;
    assert!(scene.copy_goes(asked.id, &asked.path, 1), "one copy kept");
    assert!(!scene.copy_goes(asked.id, &asked.path, 2), "room for both");
    (scene.saving, scene.next_save) = (0, scene.next_save - 1);
    scene.written.truncate(1);
    scene.copy_known(asked.id, &asked.path, None);
    let args = restored["way_back"]["args"].to_string();
    assert!(
        host.call_json("editor.scene_file.restore", &args).is_none(),
        "asked at the boundary"
    );
    host.boundary(&mut session);
    assert_eq!(
        host.answer().and_then(|answer| answer.error_code()),
        Some(t3dd_command::codes::UNKNOWN_COPY),
        "refused at once, never in the log alone"
    );
    assert!(session.editor.scene.save_asked.is_empty());
    assert_eq!(session.editor.scene.file.as_ref(), Some(&ask.path));
}
