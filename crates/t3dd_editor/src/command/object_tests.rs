//! The commands of the objects of the scene, called as a terminal or an agent calls them
//! (`009-editeur`): from their names and arguments alone, with nothing the window knows.

use t3dd_math::Vec3;

use super::scene_tests::code_of;
use crate::session::{Host, Session};
use crate::test_kit::chosen;

/// The JSON that names the entity chosen, then `more`.
fn on_chosen(session: &Session, more: &str) -> String {
    let entity = super::entity_args(chosen(session));
    format!(
        r#"{{"entity": {{"index": {}, "generation": {}}}{more}}}"#,
        entity.index, entity.generation
    )
}

/// Where the entity chosen is.
fn place(session: &mut Session) -> Vec3 {
    let entity = chosen(session);
    match session.swarm.read(entity) {
        Some(values) => values.position.at,
        None => panic!("the entity chosen is there"),
    }
}

/// A scene with a box made and chosen, saved as it stands, and where the box is.
fn with_a_box() -> (Host, Session, Vec3) {
    let (mut host, mut session) = crate::test_kit::opened(0);
    let made = code_of((&mut host, &mut session), "editor.entity.create", "{}");
    assert_eq!(made, None);
    let point = session.editor.history.point();
    session.editor.history.mark_saved(point);
    let at = place(&mut session);
    (host, session, at)
}

/// Moved by its command with no start given, an entity goes back where it was at the undo, and
/// the scene shows a change; a start given that is not the one of the world is refused, nothing
/// moved.
/// Fault seen failing: the start left out read as the origin, where the undo sent the entity.
#[test]
fn a_move_reads_where_the_entity_starts_in_the_world() {
    let (mut host, mut session, start) = with_a_box();
    let mut call =
        |session: &mut Session, name: &str, json: &str| code_of((&mut host, session), name, json);
    let to = r#", "to_x": 3.0, "to_y": 1.0, "to_z": -2.0"#;
    let wrong = on_chosen(&session, &format!(r#", "from_x": 40.0{to}"#));
    assert_eq!(
        call(&mut session, "editor.entity.move", &wrong),
        Some(t3dd_command::codes::CONFLICT)
    );
    assert_eq!(place(&mut session), start);
    assert!(!session.editor.history.unsaved());
    let json = on_chosen(&session, to);
    assert_eq!(call(&mut session, "editor.entity.move", &json), None);
    assert_eq!(place(&mut session), Vec3::new(3.0, 1.0, -2.0));
    assert!(session.editor.history.unsaved(), "a change to save");
    assert_eq!(call(&mut session, "editor.edit.undo", "{}"), None);
    assert_eq!(place(&mut session), start);
    assert!(!session.editor.history.unsaved(), "undone to the file");
}

/// `editor.position.set` alone, as an agent may call it, loses nothing: the scene shows a change,
/// and one undo puts the entity back; ended by a move, the gesture is one step.
/// Fault seen failing: the entity moved, the scene said saved, nothing to undo. Fault this
/// test is made to see: the place read in the world refused as the start of the move.
#[test]
fn a_gesture_never_ended_is_undone_and_said_not_saved() {
    let (mut host, mut session, start) = with_a_box();
    let mut call =
        |session: &mut Session, name: &str, json: &str| code_of((&mut host, session), name, json);
    let steps = session.editor.history.depths().0;
    for x in ["1.0", "2.0"] {
        let json = on_chosen(&session, &format!(r#", "x": {x}, "y": 2.0, "z": 0.0"#));
        assert_eq!(call(&mut session, "editor.position.set", &json), None);
    }
    assert!(session.editor.history.unsaved());
    assert_eq!(call(&mut session, "editor.edit.undo", "{}"), None);
    assert_eq!(place(&mut session), start, "the whole gesture at once");
    let json = on_chosen(&session, r#", "x": 1.0, "y": 2.0, "z": 0.0"#);
    assert_eq!(call(&mut session, "editor.position.set", &json), None);
    // The start an agent reads is the place of the world, not where the gesture began.
    let json = on_chosen(
        &session,
        r#", "from_x": 1.0, "to_x": 5.0, "to_y": 2.0, "to_z": 0.0"#,
    );
    assert_eq!(call(&mut session, "editor.entity.move", &json), None);
    assert_eq!(session.editor.history.depths(), (steps + 1, 0), "one step");
    assert_eq!(call(&mut session, "editor.edit.undo", "{}"), None);
    assert_eq!(place(&mut session), start);
}

/// The code of the refusal of `name`, called with `json`.
fn called(
    (host, session): &mut (Host, Session),
    name: &str,
    json: &str,
) -> Option<t3dd_base::ErrorCode> {
    code_of((host, session), name, json)
}

/// What an object asked by `args` is, or the code of the refusal.
fn read_object(
    session: &Session,
    entity: Option<super::EntityArgs>,
    name: Option<&str>,
) -> Result<super::ObjectState, t3dd_base::ErrorCode> {
    let args = super::ObjectArgs {
        entity,
        name: name.map(str::to_owned),
    };
    super::commands::object_named(session, &args)
        .and_then(|entity| super::commands::object_state(session, entity))
        .map_err(|refused| refused.code())
}

/// Made with a shape, a place and a name, an object reads back so, by its name, by its handle and
/// as the one chosen; made with nothing said, it is a cube, as the button makes it.
/// Fault seen failing: the shape asked left out, a cube made.
#[test]
fn an_object_made_reads_back_as_asked() {
    let (host, session, _) = with_a_box();
    let mut both = (host, session);
    let button = read_object(&both.1, None, None);
    assert_eq!(
        button.map(|object| object.kind),
        Ok(crate::swarm::EntityKind::Cube)
    );
    let json = r#"{"kind": "camera", "position": {"x": 2.0, "y": 1.5, "z": -3.0}, "name": "Eye"}"#;
    assert_eq!(called(&mut both, "editor.entity.create", json), None);
    let session = &both.1;
    let Ok(eye) = read_object(session, None, Some("Eye")) else {
        panic!("the object reads by its name");
    };
    assert_eq!(eye.kind, crate::swarm::EntityKind::Camera);
    let at = eye.position;
    assert_eq!((at.x, at.y, at.z), (2.0, 1.5, -3.0));
    assert!(eye.shown && eye.chosen);
    assert_eq!(read_object(session, None, None), Ok(eye.clone()));
    assert_eq!(read_object(session, Some(eye.entity), None), Ok(eye));
}

/// An object is named one way, and by a name that says which: a name unknown, a name two objects
/// have, and a handle given with a name are refused, nothing removed.
/// Fault seen failing: the first of two objects of the same name removed.
#[test]
fn a_name_that_does_not_say_which_object_is_refused() {
    let (host, session, _) = with_a_box();
    let mut both = (host, session);
    for _ in 0..2 {
        let made = called(&mut both, "editor.entity.create", r#"{"name": "Twin"}"#);
        assert_eq!(made, None);
    }
    let conflict = Some(t3dd_command::codes::CONFLICT);
    let twin = called(&mut both, "editor.entity.remove", r#"{"name": "Twin"}"#);
    assert_eq!(twin, conflict);
    let nobody = called(&mut both, "editor.entity.remove", r#"{"name": "Nobody"}"#);
    assert_eq!(nobody, Some(super::codes::UNKNOWN_NAME));
    let two_ways = on_chosen(&both.1, r#", "name": "Twin""#);
    let refused = called(&mut both, "editor.entity.remove", &two_ways);
    assert_eq!(refused, Some(t3dd_command::codes::INVALID_ARGUMENTS));
    let twins = both.1.swarm.named("Twin", both.1.names.all());
    assert_eq!(twins.len(), 2, "both are still there");
}

/// An object not chosen is removed by its name, the one chosen left there and chosen, and one
/// undo gives it back.
/// Fault seen failing: the one chosen removed in its place.
#[test]
fn an_object_is_removed_by_its_name() {
    let (host, session, _) = with_a_box();
    let mut both = (host, session);
    for name in ["Table", "Chair"] {
        let json = format!(r#"{{"name": "{name}"}}"#);
        assert_eq!(called(&mut both, "editor.entity.create", &json), None);
    }
    let chair = chosen(&both.1);
    let removed = called(&mut both, "editor.entity.remove", r#"{"name": "Table"}"#);
    assert_eq!(removed, None);
    assert_eq!(chosen(&both.1), chair);
    let gone = read_object(&both.1, None, Some("Table"));
    assert_eq!(gone, Err(super::codes::UNKNOWN_NAME));
    assert_eq!(called(&mut both, "editor.edit.undo", "{}"), None);
    assert!(read_object(&both.1, None, Some("Table")).is_ok());
}

/// What a person pastes to connect an AI: the entry a client of MCP takes, which starts the tool
/// on the project of this editor and holds nothing else, so no secret.
/// Faults this test is made to see: the project not named, a word more in the text copied.
#[test]
fn the_text_that_connects_an_ai_starts_the_tool_on_the_project() {
    for (project, words) in [
        ("My game", serde_json::json!(["mcp", "--attach", "My game"])),
        ("", serde_json::json!(["mcp"])),
    ] {
        let text = super::mcp_config(project);
        let config: serde_json::Value = match serde_json::from_str(&text) {
            Ok(config) => config,
            Err(error) => panic!("{text}: {error}"),
        };
        let program = &config["mcpServers"][t3dd_mcp::SERVER_NAME]["command"];
        let name = std::path::Path::new(program.as_str().unwrap_or_default()).file_stem();
        assert_eq!(name, Some(std::ffi::OsStr::new("t3dd")), "{text}");
        let entry = serde_json::json!({"type": "stdio", "command": program, "args": words});
        let servers = serde_json::json!({ t3dd_mcp::SERVER_NAME: entry });
        assert_eq!(config, serde_json::json!({ "mcpServers": servers }));
    }
}

/// What `editor.capture` reads of the window: the pane of the scene, unless the call asks the window; an
/// image older than the scene is never answered. The reading of the image needs a card: tested in
/// `t3dd_gpu`. Faults this test is made to see: the whole window answered for the view; the view asked
/// under another document, or a window covered, answered all the same.
#[test]
fn a_capture_takes_the_view_or_the_window_and_nothing_old() {
    use super::CaptureWhat;
    use super::commands::captured;
    use crate::display::CaptureShape;
    let pane = ([10, 20], [300, 200]);
    let shape = |view| CaptureShape {
        view,
        side_most: 1_600,
    };
    let code = |shape, what| captured(shape, what).map_err(|error| error.0.code);
    let front = Some(shape(Some(pane)));
    assert_eq!(code(front, CaptureWhat::default()), Ok((Some(pane), 1_600)));
    assert_eq!(code(front, CaptureWhat::Window), Ok((None, 1_600)));
    // Another document in front: the window alone.
    let behind = Some(shape(None));
    let refused = Err(t3dd_command::codes::UNAVAILABLE);
    assert_eq!(code(behind, CaptureWhat::View), refused);
    assert_eq!(code(behind, CaptureWhat::Window), Ok((None, 1_600)));
    // Covered or put away.
    for what in [CaptureWhat::View, CaptureWhat::Window] {
        assert_eq!(code(None, what), refused, "{what:?}");
    }
}
