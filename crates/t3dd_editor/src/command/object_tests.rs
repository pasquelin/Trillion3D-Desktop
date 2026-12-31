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

/// `editor.position.set` said `ongoing` and never ended loses nothing: the scene shows a change,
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
        let json = on_chosen(
            &session,
            &format!(r#", "x": {x}, "y": 2.0, "z": 0.0, "ongoing": true"#),
        );
        assert_eq!(call(&mut session, "editor.position.set", &json), None);
    }
    assert!(session.editor.history.unsaved());
    assert_eq!(call(&mut session, "editor.edit.undo", "{}"), None);
    assert_eq!(place(&mut session), start, "the whole gesture at once");
    let json = on_chosen(
        &session,
        r#", "x": 1.0, "y": 2.0, "z": 0.0, "ongoing": true"#,
    );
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

/// Called alone, with nothing said of a gesture, `editor.position.set` and `editor.colour_shown.set`
/// are a whole step each: the state between two of them comes back at the undo, whatever was done
/// meanwhile, even nothing.
/// Fault seen failing: the second call joined to the first, the state between them lost.
#[test]
fn a_call_that_says_no_gesture_is_a_whole_step() {
    for between in [None, Some("editor.entity_name.set")] {
        for (name, first, second) in [
            (
                "editor.position.set",
                r#", "x": 1.0, "y": 2.0, "z": 0.0"#,
                r#", "x": 5.0, "y": 2.0, "z": 0.0"#,
            ),
            (
                "editor.colour_shown.set",
                r#", "red": 10, "green": 2, "blue": 3"#,
                r#", "red": 20, "green": 2, "blue": 3"#,
            ),
        ] {
            let (host, session, _) = with_a_box();
            let entity = Some(super::entity_args(chosen(&session)));
            let on = |more| on_chosen(&session, more);
            let (first, second, named) = (on(first), on(second), on(r#", "name": "Table""#));
            let mut both = (host, session);
            let before = both.1.editor.history.depths().0;
            assert_eq!(called(&mut both, name, &first), None);
            assert!(both.1.editor.history.unsaved(), "{name}: a change to save");
            if let Some(other) = between {
                assert_eq!(called(&mut both, other, &named), None);
            }
            let middle = read_object(&both.1, entity, None);
            assert_eq!(called(&mut both, name, &second), None);
            let steps = before + 2 + usize::from(between.is_some());
            assert_eq!(both.1.editor.history.depths(), (steps, 0), "{name}");
            assert_eq!(called(&mut both, "editor.edit.undo", "{}"), None);
            assert_eq!(read_object(&both.1, entity, None), middle, "{name}");
        }
    }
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
        (
            "/work/My game",
            serde_json::json!(["mcp", "--attach", "/work/My game"]),
        ),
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
        wait_ms: 100,
    };
    let code = |shape, what| captured(shape, what).map_err(|error| error.code());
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

/// A colour shown `ongoing` by a program and never given marks the scene changed and is one step
/// to undo; given then, it is still one step.
/// Fault seen failing: the colour shown with no step, lost at the close.
#[test]
fn a_colour_shown_and_never_given_is_not_lost() {
    let (host, mut session, _) = with_a_box();
    let entity = chosen(&session);
    let point = session.editor.history.point();
    session.editor.history.mark_saved(point);
    let (before, _) = session.editor.history.depths();
    let tint = |session: &Session| session.swarm.look(entity).map(|values| values.tint);
    let first = tint(&session);
    let mut both = (host, session);
    for red in [10, 20] {
        let args = on_chosen(
            &both.1,
            &format!(r#", "red": {red}, "green": 2, "blue": 3, "ongoing": true"#),
        );
        let shown = called(&mut both, "editor.colour_shown.set", &args);
        assert_eq!(shown, None);
    }
    assert!(both.1.editor.history.unsaved(), "the scene is changed");
    assert_eq!(both.1.editor.history.depths().0, before + 1);
    let args = on_chosen(&both.1, r#", "red": 20, "green": 2, "blue": 3"#);
    assert_eq!(called(&mut both, "editor.colour.set", &args), None);
    assert_eq!(both.1.editor.history.depths().0, before + 1, "one step");
    assert_eq!(called(&mut both, "editor.edit.undo", "{}"), None);
    assert_eq!(tint(&both.1), first);
}

/// A box that moves is read by the name the tree shows, as by its number.
/// Fault seen failing: the name found no object.
#[test]
fn a_box_that_moves_is_read_by_its_name() {
    let (_host, mut session) = crate::test_kit::opened(crate::swarm::BASE_ENTITIES);
    let mut moving = None;
    let walked = session.swarm.visit(|entity, seen| {
        if seen.moves {
            moving = Some((entity, seen.naming));
        }
    });
    let (Ok(()), Some((entity, naming))) = (walked, moving) else {
        panic!("a box that moves");
    };
    let mut name = String::new();
    crate::panels::write_name(&mut name, naming, session.names.all());
    let read = read_object(&session, None, Some(&name)).map(|object| object.entity);
    assert_eq!(read, Ok(super::entity_args(entity)));
}

/// How the entity `entity` stands.
fn stands(session: &Session, entity: t3dd_ecs::EntityHandle) -> crate::pose::Pose {
    match session.swarm.look(entity) {
        Some(values) => values.pose(),
        None => panic!("the entity is there"),
    }
}

/// Turned and scaled by their commands, an entity keeps the axes left out, reads back in the state
/// of an object, and each is one step of undo; a scale no entity may have is refused. Fault posed:
/// an axis left out read as zero.
#[test]
fn an_entity_is_turned_and_scaled_by_a_command_each() {
    let (mut host, mut session, start) = with_a_box();
    let entity = chosen(&session);
    let mut call =
        |session: &mut Session, name: &str, json: &str| code_of((&mut host, session), name, json);
    let steps = session.editor.history.depths().0;
    for (name, more) in [
        ("editor.rotation.set", r#", "y": 30.0"#),
        ("editor.rotation.set", r#", "x": 10.0"#),
        ("editor.scale.set", r#", "x": 2.0, "y": 2.0, "z": 2.0"#),
        ("editor.scale.set", r#", "z": 0.5"#),
    ] {
        let json = on_chosen(&session, more);
        assert_eq!(call(&mut session, name, &json), None, "{name} {more}");
    }
    let pose = stands(&session, entity);
    let angles = pose.value(crate::pose::PoseWay::Turn);
    assert!(
        (angles - Vec3::new(10.0, 30.0, 0.0)).length() < 1e-3,
        "{angles:?}"
    );
    assert_eq!(pose.scale, Vec3::new(2.0, 2.0, 0.5));
    assert_eq!(pose.at, start, "it stays where it is");
    assert_eq!(session.editor.history.depths().0, steps + 4);
    for wrong in [r#", "x": 0.0"#, r#", "x": -1.0"#] {
        let json = on_chosen(&session, wrong);
        assert!(
            call(&mut session, "editor.scale.set", &json).is_some(),
            "{wrong}"
        );
    }
    for _ in 0..4 {
        assert_eq!(call(&mut session, "editor.edit.undo", "{}"), None);
    }
    let back = stands(&session, entity);
    assert_eq!(
        (back.turn, back.scale),
        (t3dd_math::Quat::IDENTITY, Vec3::ONE)
    );
}

/// The calls of a gesture that each say one axis keep what the ones before gave the others, and are
/// one step of undo. Fault posed: an axis left out put back as the gesture began.
#[test]
fn a_gesture_keeps_the_axes_its_calls_leave_out() {
    use crate::pose::PoseWay;
    let (mut host, mut session, _) = with_a_box();
    let entity = chosen(&session);
    let steps = session.editor.history.depths().0;
    for (rank, name, way, axes, wanted) in [
        (
            1,
            "editor.rotation.set",
            PoseWay::Turn,
            [("y", 30.0), ("x", 10.0)],
            Vec3::new(10.0, 30.0, 0.0),
        ),
        (
            2,
            "editor.scale.set",
            PoseWay::Scale,
            [("y", 3.0), ("x", 2.0)],
            Vec3::new(2.0, 3.0, 1.0),
        ),
    ] {
        for ((axis, value), more) in axes.into_iter().zip([r#", "ongoing": true"#, ""]) {
            let json = on_chosen(&session, &format!(r#", "{axis}": {value:?}{more}"#));
            assert_eq!(code_of((&mut host, &mut session), name, &json), None);
        }
        let is = stands(&session, entity).value(way);
        assert!((is - wanted).length() < 1e-3, "{name}: {is:?}");
        assert_eq!(session.editor.history.depths().0, steps + rank, "{name}");
    }
}

/// The angles a gesture leaves out are those it asked, however far it turned: past half a turn
/// about x and z, through a right angle about y. Fault posed: the angles read in the rotation.
#[test]
fn a_gesture_keeps_the_angles_it_asked_however_far_it_turned() {
    let (mut host, mut session, _) = with_a_box();
    let entity = chosen(&session);
    for (calls, wanted) in [
        (
            [("x", 170.0), ("z", 20.0), ("y", 10.0)],
            [170.0, 10.0, 20.0],
        ),
        (
            [("x", 10.0), ("y", 120.0), ("z", 30.0)],
            [10.0, 120.0, 30.0],
        ),
        ([("x", 10.0), ("y", 90.0), ("z", 40.0)], [10.0, 90.0, 40.0]),
    ] {
        for (rank, (axis, value)) in calls.into_iter().enumerate() {
            let ongoing = rank + 1 < calls.len();
            let more = format!(r#", "{axis}": {value:?}, "ongoing": {ongoing}"#);
            let json = on_chosen(&session, &more);
            let done = code_of((&mut host, &mut session), "editor.rotation.set", &json);
            assert_eq!(done, None);
        }
        let is = stands(&session, entity).turn;
        let wanted = crate::pose::turn_of(Vec3::from_array(wanted));
        for axis in crate::space::AXIS_DIRECTIONS {
            let apart = (is.rotate(axis) - wanted.rotate(axis)).length();
            assert!(apart < 1e-3, "{calls:?}: {apart}");
        }
        let back = on_chosen(&session, r#", "x": 0.0, "y": 0.0, "z": 0.0"#);
        let done = code_of((&mut host, &mut session), "editor.rotation.set", &back);
        assert_eq!(done, None);
    }
}

/// A box that moves by itself keeps its place when its rotation or its scale is undone, or done
/// again, whether it moved during the gesture or since; one carried with it goes back as far as it
/// was carried. Fault posed: each put back where it stood as the gesture began.
#[test]
fn a_box_that_moved_on_stays_there_when_its_rotation_or_its_scale_is_undone() {
    use super::Action;
    use crate::pose::PoseWay;
    let (mut host, mut session, _) = with_a_box();
    let other = chosen(&session);
    let made = code_of((&mut host, &mut session), "editor.entity.create", "{}");
    assert_eq!(made, None);
    let lead = chosen(&session);
    let mut play = |session: &mut Session, action| {
        let done = crate::test_kit::played(&mut host, session, action);
        assert_eq!(done, Some(t3dd_command::Status::Done), "{action:?}");
    };
    play(&mut session, Action::Choose(other));
    play(&mut session, Action::ChooseToo(lead));
    for (way, to) in [
        (PoseWay::Turn, Vec3::Y * 90.0),
        (PoseWay::Scale, Vec3::splat(2.0)),
    ] {
        assert!(session.swarm.place(lead, Vec3::ZERO) && session.swarm.place(other, Vec3::X));
        let began = stands(&session, lead).value(way);
        play(&mut session, Action::Carry(lead, way, to, true));
        assert!(session.swarm.place(lead, Vec3::Y));
        play(&mut session, Action::Carry(lead, way, to, false));
        assert_eq!(stands(&session, lead).at, Vec3::Y, "{way:?}: on its way");
        let carried = stands(&session, other).at;
        assert!(session.swarm.place(lead, Vec3::Y * 2.0));
        assert!(session.swarm.place(other, carried + Vec3::Z));
        for action in [Action::Undo, Action::Redo, Action::Undo] {
            play(&mut session, action);
            assert_eq!(stands(&session, lead).at, Vec3::Y * 2.0, "{action:?}");
        }
        assert!((stands(&session, lead).value(way) - began).length() < 1e-3);
        let at = stands(&session, other).at;
        assert!(
            (at - (Vec3::X + Vec3::Z)).length() < 1e-3,
            "{way:?}: {at:?}"
        );
    }
}

/// An entity is framed as near turned as not, by its own command and as the one chosen. Fault
/// posed: the box of the world that holds it, larger once it is turned.
#[test]
fn an_entity_turned_is_framed_as_near_as_not_turned() {
    use super::Action;
    let (mut host, mut session, _) = with_a_box();
    let entity = chosen(&session);
    let mut from = |session: &mut Session, action| {
        let done = crate::test_kit::played(&mut host, session, action);
        assert_eq!(done, Some(t3dd_command::Status::Done), "{action:?}");
        (session.editor.camera.eye() - stands(session, entity).at).length()
    };
    let straight = from(&mut session, Action::Frame(entity));
    let turn = crate::pose::turn_of(Vec3::new(30.0, 45.0, 10.0));
    let pose = stands(&session, entity);
    let turned = crate::pose::Pose { turn, ..pose };
    assert!(session.swarm.stand(entity, turned));
    for action in [Action::Frame(entity), Action::FrameChosen] {
        let away = from(&mut session, action);
        assert!((away - straight).abs() < 1e-3, "{action:?}: {away}");
    }
}

/// Several entities turned, then scaled, by a gesture `together`, are one step of undo each, that
/// one undo gives back exactly; a gesture back where it began makes none. Fault posed: the others
/// left out of the step.
#[test]
fn a_group_turned_or_scaled_is_one_step_of_undo() {
    let (mut host, mut session, _) = with_a_box();
    let other = chosen(&session);
    assert_eq!(
        code_of((&mut host, &mut session), "editor.entity.create", "{}"),
        None
    );
    let lead = chosen(&session);
    assert!(session.swarm.place(other, Vec3::X * 2.0) && session.swarm.place(lead, Vec3::ZERO));
    let mut play = |session: &mut Session, action| {
        let done = crate::test_kit::played(&mut host, session, action);
        assert_eq!(done, Some(t3dd_command::Status::Done), "{action:?}");
    };
    use super::Action;
    use crate::pose::PoseWay;
    play(&mut session, Action::Choose(other));
    play(&mut session, Action::ChooseToo(lead));
    let before = [other, lead].map(|entity| stands(&session, entity));
    let steps = session.editor.history.depths().0;
    let half_turn = Vec3::new(0.0, 90.0, 0.0);
    for (way, on_the_way, end, other_at) in [
        (PoseWay::Turn, Vec3::Y * 45.0, half_turn, -Vec3::Z * 2.0),
        (
            PoseWay::Scale,
            Vec3::splat(4.0),
            Vec3::splat(3.0),
            Vec3::X * 6.0,
        ),
    ] {
        play(&mut session, Action::Carry(lead, way, on_the_way, true));
        play(&mut session, Action::Carry(lead, way, end, false));
        let at = stands(&session, other).at;
        assert!((at - other_at).length() < 1e-3, "{way:?}: {at:?}");
        assert_eq!(session.editor.history.depths().0, steps + 1, "{way:?}");
        play(&mut session, Action::Undo);
        assert_eq!([other, lead].map(|entity| stands(&session, entity)), before);
        play(&mut session, Action::Carry(lead, way, on_the_way, true));
        let began = before[1].value(way);
        play(&mut session, Action::Carry(lead, way, began, false));
        assert_eq!([other, lead].map(|entity| stands(&session, entity)), before);
        assert_eq!(session.editor.history.depths().0, steps, "no step: {way:?}");
    }
}

/// The tool of the view and its snapping are chosen by a command each, which the state of the
/// editor says. Fault posed: the state that says one tool for another.
#[test]
fn the_tool_and_the_snapping_are_chosen_by_a_command_each() {
    let (mut host, mut session, _) = with_a_box();
    for (name, tool) in [
        ("move", Some(crate::pose::PoseWay::Move)),
        ("rotate", Some(crate::pose::PoseWay::Turn)),
        ("scale", Some(crate::pose::PoseWay::Scale)),
        ("choose", None),
    ] {
        let json = format!(r#"{{"tool": "{name}"}}"#);
        let done = code_of((&mut host, &mut session), "editor.tool.set", &json);
        assert_eq!(done, None, "{name}");
        assert_eq!(session.editor.kept().tool, tool);
        assert_eq!(super::ToolChoice::name(tool), name);
    }
    // The switch it took before the tools that turn and scale is refused, not read as « choose ».
    session.editor.kept_mut(super::Writ::for_tests()).tool = Some(crate::pose::PoseWay::Move);
    let done = code_of(
        (&mut host, &mut session),
        "editor.tool.set",
        r#"{"on": true}"#,
    );
    assert_eq!(done, Some(t3dd_command::codes::INVALID_ARGUMENTS));
    assert_eq!(session.editor.kept().tool, Some(crate::pose::PoseWay::Move));
    for on in [true, false] {
        let json = format!(r#"{{"on": {on}}}"#);
        let done = code_of((&mut host, &mut session), "editor.snapping.set", &json);
        assert_eq!(done, None);
        assert_eq!(session.editor.kept().snapping, on);
        let flipped = super::Action::ToggleSnapping.now(&session.editor);
        assert_eq!(flipped, super::Action::Snapping(!on));
    }
}
