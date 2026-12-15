//! The file of a scene read, changed, written and read again (docs/design/editeur.md, amendment
//! 27 point 10).

use super::*;
use crate::swarm::test_id;
use t3dd_math::Vec3;

/// The objects of the scene of example, named as the editor names them.
fn example_objects() -> Vec<SceneObject> {
    EntityValues::example()
        .into_iter()
        .map(|values| SceneObject {
            name: name_words(values.naming, &[]),
            values,
        })
        .collect()
}

/// The entities a keeper reads from `path`, named, sorted by identity.
fn read_back(path: &Path) -> Vec<SceneObject> {
    let mut keeper = match SceneKeeper::new() {
        Ok(keeper) => keeper,
        Err(why) => panic!("a keeper: {why}"),
    };
    let (entities, names, _) = match keeper.read(path, u64::MAX) {
        Ok(read) => read,
        Err(why) => panic!("read back: {why}"),
    };
    let mut objects: Vec<SceneObject> = entities
        .into_iter()
        .map(|values| SceneObject {
            name: name_words(values.naming, names.all()),
            values,
        })
        .collect();
    objects.sort_by_key(|object| object.values.identity.id());
    objects
}

/// What a file holds of an entity: its identity, its name, its place, colour, kind, size, eye.
type Written = (StableId, String, [f32; 3], Tint, Kind, Extent, bool);

/// `objects` as a world shows them once read again: what a file never holds (the speed, the
/// number of a name in the table of names) left out, sorted by identity.
fn as_written(objects: &[SceneObject]) -> Vec<Written> {
    let mut seen: Vec<_> = objects
        .iter()
        .map(|object| {
            let values = &object.values;
            (
                values.identity.id(),
                object.name.clone(),
                values.position.at.to_array(),
                values.tint,
                values.kind,
                values.extent,
                values.visibility.shown,
            )
        })
        .collect();
    seen.sort_by_key(|row| row.0);
    seen
}

/// A keeper of a new document.
fn keeper() -> SceneKeeper {
    match SceneKeeper::new() {
        Ok(mut keeper) => {
            keeper.begin(test_id(900));
            keeper
        }
        Err(why) => panic!("a keeper: {why}"),
    }
}

/// The scene of example, a box made, one moved, one removed, saved, then opened again: the same
/// world, names and numbers included. Saved again after more edits, then opened: the same again.
#[test]
fn a_scene_saved_then_opened_again_gives_the_same_world() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let path = folder.project().join("Main.scene.toml");
    let mut keeper = keeper();
    let mut objects = example_objects();
    objects.push(SceneObject {
        values: EntityValues::newborn(3, test_id(77)),
        name: "Box 3".to_owned(),
    });
    objects[1].values.position.at = Vec3::new(1.5, 0.5, -2.25);
    objects.remove(4);
    assert_eq!(keeper.apply(&objects), Ok(()));
    assert_eq!(keeper.write(&path, true, None), Ok(()));
    let read = read_back(&path);
    assert_eq!(as_written(&read), as_written(&objects));
    assert!(
        read.iter()
            .any(|object| object.name == "Box 3" && object.values.naming.number == 3),
        "a name and its number read back"
    );
    // Opened again in the keeper, edited, saved again: still what the world holds.
    let (entities, _, remarks) = match keeper.read(&path, u64::MAX) {
        Ok(read) => read,
        Err(why) => panic!("{why}"),
    };
    assert_eq!(remarks, 0, "a file the editor wrote reads without a remark");
    assert_eq!(entities.len(), objects.len());
    objects.retain(|object| object.values.identity.id() != test_id(77));
    objects[0].values.tint = Tint {
        red: 1,
        green: 2,
        blue: 3,
    };
    assert_eq!(keeper.apply(&objects), Ok(()));
    assert_eq!(keeper.write(&path, false, None), Ok(()));
    assert_eq!(as_written(&read_back(&path)), as_written(&objects));
}

/// A file another tool wrote keeps, once the editor saved it, what the editor does not show: its
/// comments, a block of a type it does not know, an object without a place.
#[test]
fn a_saving_keeps_what_the_editor_does_not_show() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let path = folder.project().join("Other.scene.toml");
    let mut keeper = keeper();
    let objects = example_objects();
    assert_eq!(keeper.apply(&objects), Ok(()));
    let text = match keeper.text() {
        Ok(text) => text.to_owned(),
        Err(why) => panic!("{why}"),
    };
    let floor = format!("id = \"{}\"", objects[0].values.identity.id());
    let Some(at) = text.find(&floor) else {
        panic!("the floor is written: {text}");
    };
    let line_end = at + text[at..].find('\n').unwrap_or(0) + 1;
    let marker = "\n# Placed by hand\n[[object]]\nid = \"00000000000000ab-0000000000000001\"\nname = \"Marker\"\norder = \"zz\"\n";
    let mut other = text.clone();
    other.insert_str(line_end, "# The floor of the hall\n");
    other.push_str(marker);
    other.push_str("\n[object.\"other.light@1\"]\npower = 3.5\n");
    assert!(std::fs::write(&path, &other).is_ok());
    let mut keeper = keeper_reading(&path);
    let mut shown = read_back(&path);
    assert_eq!(
        shown.len(),
        objects.len(),
        "the marker has no place: not shown"
    );
    shown[0].values.position.at = Vec3::new(0.0, 4.0, 0.0);
    assert_eq!(keeper.apply(&shown), Ok(()));
    assert_eq!(keeper.write(&path, true, None), Ok(()));
    let written = std::fs::read_to_string(&path).unwrap_or_default();
    for kept in [
        "# Placed by hand",
        "name = \"Marker\"",
        "other.light@1",
        "power = 3.5",
    ] {
        assert!(written.contains(kept), "{kept} kept: {written}");
    }
    assert_eq!(as_written(&read_back(&path)), as_written(&shown));
}

/// A keeper that read `path`.
fn keeper_reading(path: &Path) -> SceneKeeper {
    let mut keeper = keeper();
    if let Err(why) = keeper.read(path, u64::MAX) {
        panic!("{why}");
    }
    keeper
}

/// A saving cut once its file beside is written, as a crash would cut it, leaves the file as it
/// was, whole; the next saving takes the file left beside away and writes the file whole.
#[test]
fn a_saving_cut_short_never_leaves_a_file_cut() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let path = folder.project().join("Cut.scene.toml");
    let first = "format = \"t3dd.scene.v1\"\n# first\n";
    assert_eq!(write_whole(&path, first.as_bytes(), true, None), Ok(()));
    let second = "format = \"t3dd.scene.v1\"\n# second, longer than the first\n";
    assert_eq!(
        write_whole(
            &path,
            second.as_bytes(),
            true,
            Some(CutPoint::AfterTemporaries)
        ),
        Ok(())
    );
    assert_eq!(std::fs::read_to_string(&path).ok().as_deref(), Some(first));
    let beside = |path: &Path| -> usize {
        std::fs::read_dir(path.parent().unwrap_or(path))
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|entry| entry.file_name().to_string_lossy().starts_with('.'))
                    .count()
            })
            .unwrap_or_default()
    };
    assert_eq!(beside(&path), 1, "the file of the writing cut, beside it");
    let third = "format = \"t3dd.scene.v1\"\n# third\n";
    assert_eq!(write_whole(&path, third.as_bytes(), false, None), Ok(()));
    assert_eq!(std::fs::read_to_string(&path).ok().as_deref(), Some(third));
    assert_eq!(beside(&path), 0, "nothing left beside it");
}

/// A file that is not there, too large, or not a scene is refused, and the document kept.
#[test]
fn a_file_that_cannot_be_read_is_refused() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let mut keeper = keeper();
    let gone = folder.project().join("Gone.scene.toml");
    assert!(keeper.read(&gone, u64::MAX).is_err());
    let large = folder.project().join("Large.scene.toml");
    assert!(std::fs::write(&large, "format = \"t3dd.scene.v1\"\n").is_ok());
    let refused = keeper.read(&large, 4);
    assert!(
        refused
            .as_ref()
            .is_err_and(|why| why.contains("most_bytes")),
        "{:?}",
        refused.map(|read| read.0.len())
    );
    let other = folder.project().join("Other.scene.toml");
    assert!(std::fs::write(&other, "format = \"t3dd.scene.v999\"\n").is_ok());
    assert!(keeper.read(&other, u64::MAX).is_err());
}

/// The end of a name of a scene, and the name shown for it.
#[test]
fn a_scene_is_known_by_the_end_of_its_name() {
    assert!(is_scene(Path::new("Scenes/Main.scene.toml")));
    assert!(!is_scene(Path::new("Scenes/Main.toml")));
    assert!(!is_scene(Path::new(".scene.toml")));
    assert_eq!(scene_name(Path::new("Scenes/Hall.scene.toml")), "Hall");
}

/// The thread of the files opens a scene and saves it, and answers each in turn.
#[test]
fn the_thread_of_the_files_opens_and_saves_off_the_images() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let path = folder.project().join("Thread.scene.toml");
    let files = match SceneFiles::start(|| {}) {
        Ok(files) => files,
        Err(why) => panic!("{why}"),
    };
    assert!(files.give(Job::Open {
        path: None,
        key: test_id(5),
        most_bytes: u64::MAX,
        boxes: 0,
        rate_hz: 60,
    }));
    assert!(files.give(Job::Save {
        path: path.clone(),
        objects: example_objects(),
        point: Some(4),
        durable: true,
    }));
    let mut answers = Vec::new();
    assert!(crate::test_kit::until(|| {
        answers.extend(files.take());
        answers.len() == 2
    }));
    let Answer::Opened(None, Ok(opened)) = &answers[0] else {
        panic!("the example opened");
    };
    assert_eq!(opened.swarm.entities(), 5);
    let Answer::Saved(saved, Some(4), Ok(())) = &answers[1] else {
        panic!("the scene saved");
    };
    assert_eq!(saved, &path);
    assert_eq!(
        as_written(&read_back(&path)),
        as_written(&example_objects())
    );
}
