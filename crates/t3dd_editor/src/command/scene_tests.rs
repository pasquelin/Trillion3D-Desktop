//! The commands of the document of the scene, called as a terminal calls them
//! (`009-editeur`): open, save, save under a name, read its state,
//! and the refusals of what would lose changes not saved.

use super::codes;
use crate::closing::CloseStep;
use crate::scene_file::{Saving, SceneKeeper, SceneObject};
use crate::session::{Host, Session};

/// The code `name` answers `json` with, sent as a terminal sends them, once applied (a reading,
/// at once); none when it is done.
pub(super) fn code_of(
    (host, session): (&mut Host, &mut Session),
    name: &str,
    json: &str,
) -> Option<t3dd_base::ErrorCode> {
    if let Some(answered) = host.call_json(name, json) {
        return answered.error_code();
    }
    host.boundary(session);
    let Some(envelope) = host.answer() else {
        panic!("{name} answers");
    };
    let code = envelope.error_code();
    host.give_back(envelope);
    code
}

/// A session on a project in a folder of the tests.
fn opened_in(folder: &std::path::Path) -> (Host, Session) {
    let (host, mut session) = crate::test_kit::opened(0);
    session.editor.scene.in_project(folder.to_path_buf());
    (host, session)
}

/// What the window does with the savings asked: each written by a keeper, the scene saved at
/// its point once written, its file from then on.
fn write_asked(session: &mut Session, keeper: &mut SceneKeeper) {
    for ask in std::mem::take(&mut session.editor.scene.save_asked) {
        let objects: Vec<SceneObject> = ask
            .values
            .into_iter()
            .map(|values| SceneObject::named(values, &ask.given))
            .collect();
        let key = crate::swarm::test_id(1001);
        assert_eq!(keeper.apply(&objects, key), Ok(()));
        assert_eq!(keeper.write(&ask.path, Saving::DURABLE, key), Ok(None));
        session.editor.scene.last_save = None;
        session.editor.history.mark_saved(ask.point);
        session.editor.scene.shows(Some(ask.path));
    }
}

/// The scene as its world holds it: what a saving writes, sorted by identity.
fn scene_of(session: &mut Session) -> Vec<SceneObject> {
    let still = match session.swarm.still() {
        Ok(still) => still,
        Err(why) => panic!("{why}"),
    };
    let mut objects: Vec<SceneObject> = still
        .into_iter()
        .map(|(_, values)| SceneObject::named(values, session.names.all()))
        .collect();
    objects.sort_by_key(|object| object.values.identity.id());
    for object in &mut objects {
        // The number of a name in the table of the names given is the world's own.
        object.values.naming = crate::swarm::Naming::default();
    }
    objects
}

/// Open a project, change its scene (a box placed, one moved, one removed), save it under a name,
/// open it again: the same world. The mark of changes not saved rises with each edit and falls
/// once the file is written, rises again with an undo past the point saved and falls back with
/// the redo.
#[test]
fn a_scene_changed_saved_and_opened_again_is_the_same_world() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let project = folder.project();
    let (mut host, mut session) = opened_in(&project);
    let state = |session: &Session| session.editor.history.unsaved();
    assert!(!state(&session), "the scene of example, as it opened");
    assert_eq!(
        code_of((&mut host, &mut session), "editor.scene.save", "{}"),
        Some(codes::NO_FILE),
        "the example has no file yet"
    );
    assert_eq!(
        code_of((&mut host, &mut session), "editor.entity.create", "{}"),
        None
    );
    assert!(state(&session), "a box placed: changed");
    let entity = super::entity_args(crate::test_kit::chosen(&session));
    let moved = format!(
        r#"{{"entity": {{"index": {}, "generation": {}}}, "from_x": 0.0, "from_y": 2.0, "from_z": 0.0, "to_x": 3.0, "to_y": 0.5, "to_z": -2.0}}"#,
        entity.index, entity.generation
    );
    assert_eq!(
        code_of((&mut host, &mut session), "editor.entity.move", &moved),
        None
    );
    // The camera of the example removed.
    let (camera, _) =
        crate::test_kit::first_entity(&mut session, "the example has a camera", |seen| {
            seen.kind == crate::swarm::EntityKind::Camera
        });
    let camera = super::entity_args(camera);
    let chosen = format!(
        r#"{{"index": {}, "generation": {}}}"#,
        camera.index, camera.generation
    );
    assert_eq!(
        code_of((&mut host, &mut session), "editor.selection.set", &chosen),
        None
    );
    assert_eq!(
        code_of((&mut host, &mut session), "editor.entity.remove", "{}"),
        None
    );
    let path = r#"{"path": "Scenes/Hall"}"#;
    assert!(std::fs::create_dir_all(project.join("Scenes")).is_ok());
    assert_eq!(
        code_of((&mut host, &mut session), "editor.scene.save_as", path),
        None
    );
    let file = project.join("Scenes/Hall.scene.toml");
    assert_eq!(
        session
            .editor
            .scene
            .save_asked
            .first()
            .map(|ask| ask.path.clone()),
        Some(file.clone()),
        "in the project, the end of a scene added"
    );
    assert!(state(&session), "not written yet: still changed");
    let mut keeper = match SceneKeeper::new() {
        Ok(keeper) => keeper,
        Err(why) => panic!("{why}"),
    };
    keeper.begin(crate::swarm::test_id(1000));
    write_asked(&mut session, &mut keeper);
    assert!(!state(&session), "written: the mark falls");
    assert_eq!(session.editor.scene.name, "Hall");
    assert_eq!(session.editor.scene.file_words, "Scenes/Hall.scene.toml");
    assert_eq!(
        code_of((&mut host, &mut session), "editor.edit.undo", "{}"),
        None
    );
    assert!(state(&session), "undone past the point saved: changed");
    assert_eq!(
        code_of((&mut host, &mut session), "editor.edit.redo", "{}"),
        None
    );
    assert!(!state(&session), "redone back to it: saved");
    let saved = scene_of(&mut session);
    // Opened again: what the window does with an opening asked, by the keeper of a new thread.
    let open = r#"{"path": "Scenes/Hall.scene.toml"}"#;
    assert_eq!(
        code_of((&mut host, &mut session), "editor.scene.open", open),
        None
    );
    assert_eq!(session.editor.scene.open_asked, Some(Some(file.clone())));
    let mut reader = match SceneKeeper::new() {
        Ok(keeper) => keeper,
        Err(why) => panic!("{why}"),
    };
    let (entities, names, remarks) = match reader.read(&file, u64::MAX) {
        Ok(read) => read,
        Err(why) => panic!("{why}"),
    };
    assert_eq!(remarks, 0);
    let (world, _) = match crate::swarm::Swarm::carrying(&entities, 0, Some(60)) {
        Ok(made) => made,
        Err(why) => panic!("{why}"),
    };
    session.swarm = world;
    session.names = names;
    assert_eq!(scene_of(&mut session), saved, "the same world");
    assert_eq!(saved.len(), 5, "the example, a box more, its camera less");
}

/// What would lose changes not saved is refused while they are there (`editor.unsaved`): closing
/// the tab of the scene, opening another, closing the editor; with `discard`, it is done, and the
/// scene closed forgetting them is read again from its file (the example made again without
/// one). A file that is not a scene is refused (`editor.not_a_scene`), and nothing named
/// (`editor.no_name`).
#[test]
fn what_would_lose_changes_not_saved_is_refused_unless_asked_to_forget_them() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let (mut host, mut session) = opened_in(&folder.project());
    let mut code =
        |session: &mut Session, name: &str, json: &str| code_of((&mut host, session), name, json);
    assert_eq!(code(&mut session, "editor.scene.get", "{}"), None);
    assert_eq!(
        code(
            &mut session,
            "editor.scene.open",
            r#"{"path": "Notes.txt"}"#
        ),
        Some(codes::NOT_A_SCENE)
    );
    assert_eq!(
        code(&mut session, "editor.scene.open", r#"{"path": "  "}"#),
        Some(codes::NO_NAME)
    );
    assert_eq!(
        code(&mut session, "editor.scene.save_as", r#"{"path": ""}"#),
        Some(codes::NO_NAME)
    );
    assert_eq!(code(&mut session, "editor.entity.create", "{}"), None);
    let close_tab = r#"{"tab": 0}"#;
    assert_eq!(
        code(&mut session, "editor.document.close", close_tab),
        Some(codes::UNSAVED)
    );
    assert_eq!(session.editor.kept().documents.count(), 1, "the tab stays");
    let other = r#"{"path": "Scenes/Other.scene.toml"}"#;
    assert_eq!(
        code(&mut session, "editor.scene.open", other),
        Some(codes::UNSAVED)
    );
    assert_eq!(session.editor.scene.open_asked, None, "nothing asked");
    assert_eq!(
        code(&mut session, "editor.app.close", "{}"),
        Some(codes::UNSAVED)
    );
    assert!(session.editor.close.is_none(), "the editor stays");
    // Asked to forget them: done.
    assert_eq!(
        code(
            &mut session,
            "editor.document.close",
            r#"{"tab": 0, "discard": true}"#
        ),
        None
    );
    assert_eq!(session.editor.kept().documents.count(), 0, "the welcome");
    assert_eq!(
        session.editor.scene.open_asked,
        Some(None),
        "the example made again: its changes forgotten"
    );
    // While the window reads it, every edit and opening waits (`editor.making`).
    assert_eq!(
        code(&mut session, "editor.scene.open", other),
        Some(codes::MAKING)
    );
    // Taken by the window.
    session.editor.scene.open_asked = None;
    assert_eq!(
        code(
            &mut session,
            "editor.scene.open",
            r#"{"path": "Scenes/Other.scene.toml", "discard": true}"#
        ),
        None
    );
    assert_eq!(
        session.editor.kept().documents.shown(),
        Some(crate::documents::SCENE),
        "the tab of the scene opened again, in front"
    );
    assert_eq!(
        code(&mut session, "editor.app.close", r#"{"discard": true}"#),
        None
    );
    assert!(session.editor.close.is_some());
    // The other scene is read.
    session.editor.scene.open_asked = None;
    // A saving under way holds it: the close is given up, or asked again without waiting.
    session.editor.scene.saving = 1;
    assert_eq!(session.editor.close_step(), CloseStep::Stay);
    assert_eq!(code(&mut session, "editor.app.cancel_close", "{}"), None);
    assert!(session.editor.close.is_none() && session.editor.close_given_up);
    assert_eq!(code(&mut session, "editor.entity.create", "{}"), None);
    let unwaited = |discard: bool| format!(r#"{{"unwaited": true, "discard": {discard}}}"#);
    assert_eq!(
        code(&mut session, "editor.app.close", &unwaited(false)),
        Some(codes::UNSAVED),
        "no change is lost without a word"
    );
    assert_eq!(
        code(&mut session, "editor.app.close", &unwaited(true)),
        None
    );
    assert_eq!(session.editor.close_step(), CloseStep::Exit);
}

/// A dry run of each command of the document plans what its call refuses, and changes nothing.
#[test]
fn the_plans_of_the_commands_of_the_scene_refuse_what_their_calls_refuse() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let (mut host, mut session) = opened_in(&folder.project());
    assert_eq!(
        code_of((&mut host, &mut session), "editor.entity.create", "{}"),
        None
    );
    for (name, json, refused) in [
        ("editor.scene.save", "{}", Some(codes::NO_FILE)),
        ("editor.app.close", "{}", Some(codes::UNSAVED)),
        (
            "editor.document.close",
            r#"{"tab": 0}"#,
            Some(codes::UNSAVED),
        ),
        (
            "editor.scene.open",
            r#"{"path": "A.scene.toml"}"#,
            Some(codes::UNSAVED),
        ),
        ("editor.scene.save_as", r#"{"path": "A"}"#, None),
    ] {
        let planned = match host.dry_json(name, json) {
            Some(refused) => refused.error_code(),
            None => {
                host.boundary(&mut session);
                match host.answer() {
                    Some(envelope) => {
                        let code = envelope.error_code();
                        host.give_back(envelope);
                        code
                    }
                    None => panic!("{name} answers its dry run"),
                }
            }
        };
        assert_eq!(planned, refused, "{name} {json}");
    }
    assert!(
        session.editor.scene.save_asked.is_empty(),
        "a dry run asks nothing"
    );
}

/// A file named as a folder is refused (`editor.no_name`): « Scenes/ » never writes
/// « Scenes/.scene.toml ». A saving into the file of a saving under a name not yet written goes to
/// that file. A close that forgets the changes is refused by its plan while a world is made, as by
/// its call.
#[test]
fn a_saving_names_a_file_and_follows_the_last_one_asked() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let project = folder.project();
    let (mut host, mut session) = opened_in(&project);
    assert_eq!(
        code_of(
            (&mut host, &mut session),
            "editor.scene.save_as",
            r#"{"path": "Scenes/"}"#
        ),
        Some(codes::NO_NAME)
    );
    assert!(session.editor.scene.save_asked.is_empty());
    assert_eq!(
        code_of(
            (&mut host, &mut session),
            "editor.scene.save_as",
            r#"{"path": "Scenes/Hall"}"#
        ),
        None
    );
    assert_eq!(
        code_of((&mut host, &mut session), "editor.scene.save", "{}"),
        None,
        "the example: into the file of the saving under a name asked"
    );
    let paths: Vec<_> = session
        .editor
        .scene
        .save_asked
        .iter()
        .map(|ask| (ask.id, ask.path.clone()))
        .collect();
    let hall = project.join("Scenes/Hall.scene.toml");
    assert_eq!(paths, [(0, hall.clone()), (1, hall)]);
    assert_eq!(
        code_of((&mut host, &mut session), "editor.entity.create", "{}"),
        None
    );
    session.editor.making = Some(0);
    let close = r#"{"tab": 0, "discard": true}"#;
    let planned = match host.dry_json("editor.document.close", close) {
        Some(refused) => refused.error_code(),
        None => {
            host.boundary(&mut session);
            host.answer().and_then(|envelope| envelope.error_code())
        }
    };
    assert_eq!(planned, Some(codes::MAKING));
    assert_eq!(
        code_of((&mut host, &mut session), "editor.document.close", close),
        Some(codes::MAKING)
    );
}

/// A measure, not a test (`--ignored --nocapture`, in release): the time a saving takes on the
/// thread of the images, its call applied at a boundary, with a million boxes in the swarm (the
/// image of the scene taken in one walk of the world; its names written by the thread of the
/// files). The longest image during a saving is this boundary.
#[test]
#[ignore]
fn the_image_of_a_saving_with_a_large_swarm_measured() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let (mut host, mut session) = crate::test_kit::opened(1_000_000);
    session.editor.scene.in_project(folder.project());
    let mut times = Vec::new();
    for _ in 0..9 {
        session.editor.scene.save_asked.clear();
        session.editor.scene.last_save = None;
        assert!(
            host.call_json("editor.scene.save_as", r#"{"path": "Large"}"#)
                .is_none()
        );
        let began = std::time::Instant::now();
        host.boundary(&mut session);
        times.push(began.elapsed().as_secs_f64() * crate::readout::MILLI);
        if let Some(envelope) = host.answer() {
            assert_eq!(envelope.error_code(), None);
            host.give_back(envelope);
        }
    }
    times.sort_by(f64::total_cmp);
    eprintln!(
        "a saving's boundary, a million boxes: median {:.2} ms, worst {:.2} ms",
        times[times.len() / 2],
        times[times.len() - 1]
    );
}

/// A last element `.` or `..` names a folder, never a file: refused (`editor.no_name`).
#[test]
fn a_saving_into_a_point_names_no_file() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let (mut host, mut session) = opened_in(&folder.project());
    for path in [
        r#"{"path": "Scenes/."}"#,
        r#"{"path": "Scenes/.."}"#,
        r#"{"path": ".."}"#,
    ] {
        assert_eq!(
            code_of((&mut host, &mut session), "editor.scene.save_as", path),
            Some(codes::NO_NAME),
            "{path}"
        );
    }
    assert!(session.editor.scene.save_asked.is_empty());
}

/// In a project, a file out of its folder is refused (`editor.outside_project`) by the opening
/// and the saving under a name: by `..` from a path in it, or absolute elsewhere; a path in the
/// project is taken, `..` resolved; without a project, any path is taken.
#[test]
fn a_file_out_of_the_project_is_refused() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let project = folder.project().join("Game");
    let (mut host, mut session) = opened_in(&project);
    let elsewhere = folder.project().join("Elsewhere/Hall.scene.toml");
    let absolute = format!(r#"{{"path": "{}"}}"#, elsewhere.display());
    for (name, json) in [
        (
            "editor.scene.open",
            r#"{"path": "../Other/Hall.scene.toml"}"#,
        ),
        ("editor.scene.save_as", r#"{"path": "Scenes/../../Hall"}"#),
        ("editor.scene.open", absolute.as_str()),
        ("editor.scene.save_as", absolute.as_str()),
    ] {
        assert_eq!(
            code_of((&mut host, &mut session), name, json),
            Some(codes::OUTSIDE_PROJECT),
            "{name} {json}"
        );
    }
    assert!(
        session.editor.scene.open_asked.is_none() && session.editor.scene.save_asked.is_empty()
    );
    assert_eq!(
        code_of(
            (&mut host, &mut session),
            "editor.scene.save_as",
            r#"{"path": "Scenes/../Levels/Hall"}"#
        ),
        None
    );
    assert_eq!(
        session
            .editor
            .scene
            .save_asked
            .first()
            .map(|ask| ask.path.clone()),
        Some(project.join("Levels/Hall.scene.toml")),
        "in the project, `..` resolved"
    );
    // Without a project: any path.
    let (mut host, mut session) = opened_in(std::path::Path::new(""));
    assert_eq!(
        code_of((&mut host, &mut session), "editor.scene.save_as", &absolute),
        None
    );
}

/// A rescue copy of the project in the folder `project`, written then offered: its file.
pub(super) fn offer_rescue(session: &mut Session, project: &std::path::Path) -> std::path::PathBuf {
    offer_rescue_of(session, project, None)
}

/// [`offer_rescue`], of the scene of `file`.
fn offer_rescue_of(
    session: &mut Session,
    project: &std::path::Path,
    file: Option<&std::path::Path>,
) -> std::path::PathBuf {
    let copies = project.join("rescue");
    let copy = copies.join("a.rescue");
    // The one offered before lets go of its lock.
    session.editor.rescue.offered = None;
    let written = crate::rescue::write(&copy, (project, file), "a scene");
    assert_eq!(written, Ok(crate::kept_files::Locking::Held));
    session.editor.rescue.offered =
        crate::rescue::find(&copies, project, crate::test_kit::rescue_bounds()).offer;
    copy
}

/// The rescue copy offered is read, restored and removed by the commands, refused when there is
/// none, or when restoring would lose changes not saved; their plans refuse the same. The fault:
/// only the question of the window could restore it, or it took the place of changes.
#[test]
fn a_rescue_copy_is_restored_and_removed_by_the_commands() {
    use crate::rescue::Asked;
    let folder = crate::test_kit::HostTestFolder::new(None);
    let project = folder.project();
    let (mut host, mut session) = opened_in(&project);
    for name in ["get", "restore", "remove"] {
        let name = format!("editor.rescue.{name}");
        let refused = code_of((&mut host, &mut session), &name, "{}");
        assert_eq!(refused, Some(codes::NO_RESCUE), "{name}");
    }
    let copy = offer_rescue(&mut session, &project);
    let mut code =
        |session: &mut Session, name: &str, json: &str| code_of((&mut host, session), name, json);
    assert_eq!(code(&mut session, "editor.rescue.get", "{}"), None);
    assert_eq!(code(&mut session, "editor.rescue.restore", "{}"), None);
    let restored = Some(Asked::Restore { by_person: false });
    assert_eq!(session.editor.rescue.asked.take(), restored);
    assert_eq!(code(&mut session, "editor.rescue.remove", "{}"), None);
    assert_eq!(session.editor.rescue.asked.take(), Some(Asked::Remove));
    assert_eq!(code(&mut session, "editor.entity.create", "{}"), None);
    let restore = "editor.rescue.restore";
    assert_eq!(code(&mut session, restore, "{}"), Some(codes::UNSAVED));
    assert_eq!(session.editor.rescue.asked, None);
    assert_eq!(code(&mut session, restore, r#"{"discard": true}"#), None);
    assert!(copy.is_file(), "the window does it, off the images");
}

/// Plays `editor.rescue.restore`, called by the person in the question of the window (`by_person`), or
/// by a command as she answered by another call; the file of the scene that comes back.
fn restored_by(
    (host, session): (&mut Host, &mut Session),
    by_person: bool,
) -> Option<std::path::PathBuf> {
    let restore = "editor.rescue.restore";
    let args = crate::command::RescueArgs::default();
    let Ok(call) = host.lend_queued(restore, &args) else {
        panic!("{restore} waits for the boundary");
    };
    let other = t3dd_command::InvocationId::NONE;
    session.editor.rescue.persons_call = Some(if by_person { call } else { other });
    host.boundary(session);
    let answer = host.answer().and_then(|envelope| envelope.error_code());
    assert_eq!(answer, None);
    let Some(crate::rescue::Asked::Restore { by_person }) = session.editor.rescue.asked.take()
    else {
        panic!("the copy is to be restored");
    };
    session.editor.scene.alone = None;
    let (file, _) = session.editor.restoring(by_person)?;
    session.editor.scene.shows(file.clone());
    file
}

/// A scene out of the project, restored from its rescue copy: saved in its place when the person
/// restores it herself; restored by a command, its saving is refused, and the person is asked. Faults
/// posed: the right given whoever restores → a program writes out of the project without an accord;
/// never given → the person is asked again about what she agreed to.
#[test]
fn a_scene_restored_out_of_the_project_is_saved_there_when_the_person_restores_it() {
    use crate::scene_file::within_project;
    let folder = crate::test_kit::HostTestFolder::new(None);
    let project = folder.project().join("Game");
    let hall = folder.project().join("Hall.scene.toml");
    assert!(std::fs::create_dir_all(&project).is_ok());
    let (mut host, mut session) = opened_in(&project);
    // As a copy may hold it: its `..` taken back.
    let named = project.join("../Hall.scene.toml");
    offer_rescue_of(&mut session, &project, Some(&named));
    for by_person in [true, false] {
        let file = restored_by((&mut host, &mut session), by_person);
        assert_eq!(file.as_ref(), Some(&hall));
        let bounds = session.editor.scene.bounds_of(file.as_deref());
        assert_eq!(bounds.is_none(), by_person);
        let refused = within_project(&hall, bounds.as_deref()).err();
        let asks = refused.map(|why| session.editor.asks_to_save_outside(&hall, &why));
        assert_eq!(asks, (!by_person).then_some(true));
    }
    let editor = &session.editor;
    let full = "the disk is full";
    assert!(!editor.asks_to_save_outside(&hall, full), "another refusal");
}

/// The file a rescue copy names is checked as any other before the person's right to write out of the
/// project comes back: one of the project needs none, a link of the project that leads out gives none,
/// nor does what is no scene. Fault posed: the path taken as written → a file reached by a link of
/// the project is written out of it.
#[cfg(unix)]
#[test]
fn a_rescue_copy_gives_no_right_to_a_file_a_link_leads_out_of_the_project() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let (project, kept) = (folder.project().join("Game"), folder.project().join("Kept"));
    for made in [&project, &kept] {
        assert!(std::fs::create_dir_all(made).is_ok());
    }
    assert!(std::os::unix::fs::symlink(&kept, project.join("Linked")).is_ok());
    let (mut host, mut session) = opened_in(&project);
    let linked = project.join("Linked/Hall.scene.toml");
    for named in [
        project.join("Hall.scene.toml"),
        linked.clone(),
        kept.join("../Game/Linked/Hall.scene.toml"),
        kept.join("notes.txt"),
    ] {
        offer_rescue_of(&mut session, &project, Some(&named));
        let file = restored_by((&mut host, &mut session), true);
        let bounds = session.editor.scene.bounds_of(file.as_deref());
        assert_eq!(bounds.as_ref(), Some(&project), "{}", named.display());
    }
    let refused = crate::scene_file::within_project(&linked, Some(&project));
    assert!(refused.is_err_and(|why| crate::scene_file::refused_outside(&why)));
}

/// A saving and a restoring asked together: the saving goes first, and nothing edits nor opens a
/// scene that the copy is about to replace. The fault: the copy was read first, and the saving wrote
/// the scene of before into its document; or an edit made meanwhile was lost without a word.
#[test]
fn a_saving_goes_before_the_restoring_asked_with_it() {
    use crate::session::FilesAsk;
    let folder = crate::test_kit::HostTestFolder::new(None);
    let project = folder.project();
    let (mut host, mut session) = opened_in(&project);
    offer_rescue(&mut session, &project);
    let mut code = |name: &str, json: &str| code_of((&mut host, &mut session), name, json);
    assert_eq!(code("editor.entity.create", "{}"), None);
    let hall = r#"{"path": "Hall.scene.toml"}"#;
    assert_eq!(code("editor.scene.save_as", hall), None);
    let restore = "editor.rescue.restore";
    assert_eq!(code(restore, r#"{"discard": true}"#), None);
    assert_eq!(code("editor.entity.create", "{}"), Some(codes::MAKING));
    let open = r#"{"path": "Hall.scene.toml", "discard": true}"#;
    assert_eq!(code("editor.scene.open", open), Some(codes::MAKING));
    let asked = session.editor.take_files_asked();
    assert!(
        matches!(asked[..], [FilesAsk::Save(_), FilesAsk::Rescue]),
        "{asked:?}"
    );
}

/// Changes made between the gate, which found nothing to lose, and the call applied are kept: the
/// call that forgets them is refused, for each command that does, and says to call again. Fault
/// posed: `discard` alone read by the command → the changes lost, nobody asked.
#[test]
fn changes_made_as_a_call_comes_are_kept() {
    use t3dd_command::{CallRequest, CallTicket, Effect, Grants};
    let folder = crate::test_kit::HostTestFolder::new(None);
    let calls = [
        ("editor.document.close", r#"{"tab": 0, "discard": true}"#),
        ("editor.app.close", r#"{"discard": true}"#),
        (
            "editor.scene.open",
            r#"{"path": "Other.scene.toml", "discard": true}"#,
        ),
        (
            "editor.project.open",
            r#"{"folder": "/work/Forest", "discard": true}"#,
        ),
        (
            "editor.project.create",
            r#"{"name": "Forest", "folder": "/work", "discard": true}"#,
        ),
        ("editor.rescue.restore", r#"{"discard": true}"#),
    ];
    let (mut host, mut session) = opened_in(&folder.project());
    offer_rescue(&mut session, &folder.project());
    let grants = Grants::NONE
        .grant(Effect::Control)
        .under_confirmation(Effect::Destroy);
    for (name, json) in calls {
        let registry = std::sync::Arc::clone(host.shared_registry());
        let wake = crate::engine_host::HostWake::new();
        let agent = crate::engine_host::local_source(&registry, grants, &wake);
        let mut agent = agent.unwrap_or_else(|why| panic!("{why}"));
        // Nothing to lose yet: the gate lets the call pass, and the changes come first.
        let ticket = agent.call(&registry, CallRequest::json(name, json));
        assert!(matches!(ticket, CallTicket::Queued(_)), "{name}");
        session.editor.history.mark_unsaved();
        host.boundary(&mut session);
        let answer = agent.next_answer(&registry);
        let code = answer.as_ref().and_then(|answer| answer.error_code());
        assert_eq!(code, Some(codes::UNSAVED), "{name}");
        // Called again, a person is asked.
        let ticket = agent.call(&registry, CallRequest::json(name, json));
        let CallTicket::Ready(asked) = ticket else {
            panic!("{name} asks");
        };
        assert_eq!(
            asked.error_code(),
            Some(t3dd_command::codes::NEEDS_CONFIRMATION),
            "{name}"
        );
        assert!(session.editor.close.is_none() && session.editor.scene.open_asked.is_none());
        assert_eq!(session.editor.rescue.asked, None);
        session.editor.history.reset();
        host.say_unsaved_work(&session);
    }
}

/// What a plan says when its call loses the changes not saved of the scene.
const SAID_LOST: &str = "are lost: this cannot be undone";

/// The plan a dry run of the call `json` of `name` answers.
fn planned((host, session): (&mut Host, &mut Session), name: &str, json: &str) -> String {
    let answered = host.dry_json(name, json).or_else(|| {
        host.boundary(session);
        host.answer()
    });
    let plan = answered.as_ref().and_then(|each| each.result_as());
    let Some(t3dd_command::Plan { summary, .. }) = plan else {
        panic!("{name} plans");
    };
    summary.clone()
}

/// The plan shown to the person who agrees to the call `json` of `name`, made by a program whose
/// every change waits for her.
fn shown_plan((host, session): (&mut Host, &mut Session), name: &str, json: &str) -> String {
    use t3dd_command::{CallRequest, CallTicket, Effect, Grants};
    host.say_unsaved_work(session);
    let registry = std::sync::Arc::clone(host.shared_registry());
    let grants = Grants::NONE
        .under_confirmation(Effect::Control)
        .under_confirmation(Effect::Destroy);
    let wake = crate::engine_host::HostWake::new();
    let mut agent = crate::engine_host::local_source(&registry, grants, &wake)
        .unwrap_or_else(|why| panic!("{why}"));
    let CallTicket::Ready(asked) = agent.call(&registry, CallRequest::json(name, json)) else {
        panic!("{name} asks");
    };
    let plan = &asked.json_value(&registry)["error"]["details"]["plan"];
    let Some(plan) = plan.as_str() else {
        panic!("{name} shows its plan");
    };
    plan.to_owned()
}

/// The call `json` of `name`, which forgets the changes not saved of the scene, says that they are
/// lost before anything is done, to a dry run and to the person who agrees; it says nothing of it
/// when there are none.
fn assert_says_what_is_lost(name: &str, json: &str) {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let (mut host, mut session) = opened_in(&folder.project());
    offer_rescue(&mut session, &folder.project());
    for unsaved in [false, true] {
        if unsaved {
            session.editor.history.mark_unsaved();
        }
        for plan_of in [planned, shown_plan] {
            let plan = plan_of((&mut host, &mut session), name, json);
            assert!(!plan.is_empty(), "{name} says what it does");
            assert_eq!(plan.contains(SAID_LOST), unsaved, "{name}: {plan}");
        }
    }
}

/// The fault: a plan of nothing.
#[test]
fn closing_the_editor_says_what_is_lost() {
    assert_says_what_is_lost("editor.app.close", r#"{"discard": true}"#);
}

/// The fault: the plan said the scene read alone.
#[test]
fn opening_a_scene_says_what_is_lost() {
    let json = r#"{"path": "Other.scene.toml", "discard": true}"#;
    assert_says_what_is_lost("editor.scene.open", json);
}

/// The fault: the plan said the copy shown alone.
#[test]
fn restoring_a_rescue_copy_says_what_is_lost() {
    assert_says_what_is_lost("editor.rescue.restore", r#"{"discard": true}"#);
}

/// The fault: the plan said the tab closed alone. The tab of another document loses nothing.
#[test]
fn closing_the_tab_of_the_scene_says_what_is_lost() {
    let name = "editor.document.close";
    assert_says_what_is_lost(name, r#"{"tab": 0, "discard": true}"#);
    let (mut host, mut session) = crate::test_kit::opened(0);
    let view = r#"{"name": "idle-core"}"#;
    let at = (&mut host, &mut session);
    assert_eq!(code_of(at, "editor.calibrator.open", view), None);
    session.editor.history.mark_unsaved();
    let at = (&mut host, &mut session);
    let plan = planned(at, name, r#"{"tab": 1, "discard": true}"#);
    assert!(!plan.contains(SAID_LOST), "{plan}");
}

/// More boxes or fewer say what the swarm made again loses, only when it does; a dry run that would
/// be refused is. The fault: a plan of nothing.
#[test]
fn changing_the_swarm_says_what_is_lost() {
    let (mut host, mut session) = crate::test_kit::opened(crate::swarm::BASE_ENTITIES);
    for name in ["editor.swarm.add", "editor.swarm.remove"] {
        let plan = planned((&mut host, &mut session), name, "{}");
        assert!(plan.starts_with("the swarm is made again with "), "{plan}");
        assert!(!plan.contains(SAID_LOST), "nothing changed: {plan}");
        // The gate does not know the scene.
        let plan = shown_plan((&mut host, &mut session), name, "{}");
        assert!(plan.contains("; if ") && plan.contains(SAID_LOST), "{plan}");
    }
    crate::test_kit::box_made(&mut host, &mut session);
    let plan = planned((&mut host, &mut session), "editor.swarm.add", "{}");
    assert!(plan.contains("; if "), "an object made is kept: {plan}");
    let at = (&mut host, &mut session);
    assert_eq!(code_of(at, "editor.entity.remove", "{}"), None);
    for name in ["editor.swarm.add", "editor.swarm.remove"] {
        let plan = planned((&mut host, &mut session), name, "{}");
        assert!(
            !plan.contains("; if ") && plan.contains(SAID_LOST),
            "{plan}"
        );
    }
}

/// The fault: a plan of nothing.
#[test]
fn clearing_the_history_says_it_is_for_good() {
    const FOR_GOOD: &str = "is forgotten: this cannot be undone";
    let name = "editor.history.clear";
    let (mut host, mut session) = crate::test_kit::opened(0);
    crate::test_kit::box_made(&mut host, &mut session);
    for plan_of in [planned, shown_plan] {
        let plan = plan_of((&mut host, &mut session), name, "{}");
        assert!(plan.contains(FOR_GOOD), "{plan}");
    }
}

/// The fault: the plan said the engine changed alone. The project already open loses nothing.
#[test]
fn opening_a_project_says_what_is_lost() {
    let name = "editor.project.open";
    let json = r#"{"folder": "/work/Forest", "discard": true}"#;
    assert_says_what_is_lost(name, json);
    let (mut host, mut session) = opened_in(std::path::Path::new("/work/Forest"));
    session
        .editor
        .change
        .serves("/work/Forest".to_owned(), false);
    session.editor.history.mark_unsaved();
    let plan = planned((&mut host, &mut session), name, json);
    assert!(plan.contains("already open"), "{plan}");
    assert!(!plan.contains(SAID_LOST), "{plan}");
}
