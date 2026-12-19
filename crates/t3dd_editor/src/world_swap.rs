//! The world the view shows replaced by another, made or read off the images: whole, or not at all.
//! Whatever can fail is done first, on the world that comes: one that cannot take the place leaves
//! the world shown, its history and its changes not saved as they were.

use std::path::PathBuf;

use t3dd_ecs::EntityHandle;

use crate::scene_file::Opened;
use crate::scene_thread::SceneThread;
use crate::session::Session;
use crate::swarm::Swarm;

/// What the maker of a world answers: the world, with the handles of the entities it carries over,
/// or why there is none.
pub(crate) type WorldMade = Result<(Swarm, Vec<EntityHandle>), String>;

/// Puts `made`, what came of the maker of a world (`Err`: it ended without an answer), in place of
/// the world of `session`, its steps at `rate_hz`: the entities carried over, of handles `old`,
/// keep their edits and the choice under their new handles. The world before, to end off the
/// image, and how many edits of entities no longer there were forgotten; or why the world shown
/// stays.
pub(crate) fn world_made(
    session: &mut Session,
    made: Result<WorldMade, ()>,
    old: &[EntityHandle],
    rate_hz: u32,
) -> Result<(Swarm, usize), String> {
    session.editor.making = None;
    let made = made.unwrap_or_else(|()| Err("the maker of a world stopped".to_owned()));
    let (made, new) = made?;
    let made = as_shown(session, made, rate_hz)?;
    let renamed = |entity: EntityHandle| {
        old.iter()
            .position(|known| *known == entity)
            .and_then(|place| new.get(place).copied())
    };
    let forgotten = session.editor.history.carry_over(renamed);
    session.editor.carry_chosen(renamed);
    Ok((std::mem::replace(&mut session.swarm, made), forgotten))
}

/// Puts the scene `opened` of `path` (none: the example) in place of the one of `session`, its
/// steps at `rate_hz`: its history empty, nothing chosen. The world before, to end off the image;
/// or why the scene shown stays: `scenes`, which read it, then forgets its document.
pub(crate) fn scene_opened(
    session: &mut Session,
    scenes: &mut SceneThread,
    path: Option<PathBuf>,
    opened: Opened,
    rate_hz: u32,
) -> Result<Swarm, String> {
    let made =
        as_shown(session, opened.swarm, rate_hz).inspect_err(|_| scenes.forget_document())?;
    let editor = &mut session.editor;
    editor.history.reset();
    editor.carry_chosen(|_| None);
    editor.scene.shows(path);
    editor.made = opened.made;
    session.names = opened.names;
    Ok(std::mem::replace(&mut session.swarm, made))
}

/// `made` paused as the world of `session` is, its steps at `rate_hz`, the rate written while it
/// was made.
fn as_shown(session: &Session, mut made: Swarm, rate_hz: u32) -> Result<Swarm, String> {
    if session.swarm.paused() != made.paused() {
        made.toggle_pause();
    }
    made.follow_rate(rate_hz)?;
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_kit::{TEST_RATE_HZ, opened};

    /// What a person would lose: the entities, the changes not saved, the choice and the file.
    fn kept(session: &mut Session) -> (u64, (usize, usize), bool, Option<PathBuf>, u64) {
        let editor = &session.editor;
        (
            session.swarm.entities(),
            editor.history.depths(),
            editor.history.unsaved(),
            editor.scene.file.clone(),
            session.swarm.changes(),
        )
    }

    /// A session with a change not saved, while a world is made.
    fn changed() -> (crate::session::Host, Session) {
        let (mut host, mut session) = opened(2);
        let _answer = host.call_json("editor.entity.create", "{}");
        assert!(crate::test_kit::until(|| {
            host.boundary(&mut session);
            session.editor.history.unsaved()
        }));
        session.editor.making = Some(20);
        (host, session)
    }

    /// A world whose rate cannot be written: a step left open in it.
    fn stuck() -> Swarm {
        let Ok(mut swarm) = Swarm::new(1, Some(TEST_RATE_HZ)) else {
            panic!("a world of the test");
        };
        swarm.leave_step_open();
        swarm
    }

    /// A world not made, whose maker panicked, or that refuses the rate: the world shown, its
    /// changes not saved and its history stay, the edits are admitted again, and why is said. The
    /// fault: the failure closed the editor, and the changes were lost.
    #[test]
    fn a_world_not_made_leaves_the_one_shown_and_its_changes() {
        let (_host, mut session) = changed();
        let before = kept(&mut session);
        let failures: [(Result<WorldMade, ()>, &str); 3] = [
            (Ok(Err("no room".to_owned())), "no room"),
            (Err(()), "the maker of a world stopped"),
            (Ok(Ok((stuck(), Vec::new()))), "the rate of the world"),
        ];
        for (made, said) in failures {
            session.editor.making = Some(20);
            let Err(why) = world_made(&mut session, made, &[], 2 * TEST_RATE_HZ) else {
                panic!("a world not made takes the place: {said}");
            };
            assert!(why.contains(said), "{why}");
            assert_eq!(kept(&mut session), before, "{said}");
            assert_eq!(
                session.editor.making, None,
                "{said}: the edits stay refused"
            );
        }
    }

    /// A scene read whose world refuses the rate leaves the scene shown, its changes and its file.
    /// The fault: the failure closed the editor, and the changes were lost.
    #[test]
    fn a_scene_that_cannot_be_shown_leaves_the_one_shown() {
        let (_host, mut session) = changed();
        let before = kept(&mut session);
        let opened = Opened {
            swarm: stuck(),
            names: crate::swarm::GivenNames::default(),
            remarks: 0,
            made: 0,
        };
        let path = Some(PathBuf::from("Hall.scene.toml"));
        let scenes = &mut SceneThread::default();
        assert!(scene_opened(&mut session, scenes, path, opened, 2 * TEST_RATE_HZ).is_err());
        assert_eq!(kept(&mut session), before);
    }
}
