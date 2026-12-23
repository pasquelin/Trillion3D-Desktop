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
    let mut call = |session: &mut Session, name: &str, json: &str| {
        code_of((&mut host, session), name, json)
    };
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
/// Fault seen failing: the entity moved, the scene said saved, nothing to undo.
#[test]
fn a_gesture_never_ended_is_undone_and_said_not_saved() {
    let (mut host, mut session, start) = with_a_box();
    let mut call = |session: &mut Session, name: &str, json: &str| {
        code_of((&mut host, session), name, json)
    };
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
    let json = on_chosen(&session, r#", "to_x": 5.0, "to_y": 2.0, "to_z": 0.0"#);
    assert_eq!(call(&mut session, "editor.entity.move", &json), None);
    assert_eq!(session.editor.history.depths(), (steps + 1, 0), "one step");
    assert_eq!(call(&mut session, "editor.edit.undo", "{}"), None);
    assert_eq!(place(&mut session), start);
}
