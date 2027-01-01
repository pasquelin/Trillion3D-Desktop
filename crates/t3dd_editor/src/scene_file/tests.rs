//! The file of a scene read, changed, written and read again (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md).

use super::*;
use crate::swarm::test_id;
use t3dd_math::Vec3;

/// The objects of the scene of example, named as the editor names them.
fn example_objects() -> Vec<SceneObject> {
    EntityValues::example()
        .into_iter()
        .map(|values| SceneObject::named(values, &[]))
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
        .map(|values| SceneObject::named(values, names.all()))
        .collect();
    objects.sort_by_key(|object| object.values.identity.id());
    objects
}

/// What a file holds of an entity: its identity, its name, how it stands, its colour, kind, size,
/// eye.
type Written = (
    StableId,
    String,
    crate::pose::Pose,
    Tint,
    Kind,
    Extent,
    bool,
);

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
                values.pose(),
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

/// The identity a document made for a saving, or a copy, is given in these tests.
const KEY: StableId = StableId::from_parts(1, 990);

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
    objects[1].values.rotation.turn = crate::pose::turn_of(Vec3::new(10.0, 20.0, 30.0));
    objects[1].values.scale.by = Vec3::new(2.0, 0.5, 1.0);
    objects.remove(4);
    assert_eq!(keeper.apply(&objects, KEY), Ok(()));
    assert_eq!(keeper.write(&path, Saving::DURABLE, KEY), Ok(None));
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
    assert_eq!(keeper.apply(&objects, KEY), Ok(()));
    assert_eq!(keeper.write(&path, Saving::QUICK, KEY), Ok(None));
    assert_eq!(as_written(&read_back(&path)), as_written(&objects));
}

/// A project made opens on its first scene, empty and without a remark; an object put in it, the
/// scene saved, the project opened again gives the object back. Fault posed: a scene without its head
/// → the first opening of each new project refused.
#[test]
fn a_project_made_opens_is_saved_and_opens_again() {
    use t3dd_project_settings::{FIRST_SCENE, NewProject, StartScene, VcsSettings};
    let place = crate::test_kit::HostTestFolder::new(None);
    let made = NewProject::new("Castle", place.project(), StartScene::Empty);
    let made = made.unwrap_or_else(|why| panic!("{why:?}"));
    assert!(made.create(Some(&VcsSettings::default())).is_ok());
    let path = made.folder().join(FIRST_SCENE);
    let mut keeper = keeper();
    let (entities, _, remarks) = match keeper.read(&path, u64::MAX) {
        Ok(read) => read,
        Err(why) => panic!("its first scene: {why}"),
    };
    assert_eq!((entities.len(), remarks), (0, 0));
    let objects = [SceneObject {
        values: EntityValues::newborn(1, test_id(77)),
        name: "Tower".to_owned(),
    }];
    assert_eq!(keeper.apply(&objects, KEY), Ok(()));
    assert_eq!(keeper.write(&path, Saving::DURABLE, KEY), Ok(None));
    assert_eq!(as_written(&read_back(&path)), as_written(&objects));
}

/// A file written before the entities turned and scaled, which says neither, gives them not turned,
/// at their size; a scale no entity may have is read at its bound. Fault posed: the scale read as
/// zero, which hides them.
#[test]
fn a_file_without_rotation_nor_scale_gives_entities_at_their_size() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let path = folder.project().join("Old.scene.toml");
    let mut keeper = keeper();
    let mut objects = example_objects();
    objects.truncate(1);
    objects[0].values.scale.by = Vec3::new(3.0, 3.0, 3.0);
    assert_eq!(keeper.apply(&objects, KEY), Ok(()));
    let text = match keeper.text() {
        Ok(text) => text.to_owned(),
        Err(why) => panic!("{why}"),
    };
    // Each component is a block of its own: a title, then its lines.
    let old: String = (text.split_inclusive("\n["))
        .filter(|block| !block.contains("editor.rotation") && !block.contains("editor.scale"))
        .collect();
    assert_ne!(old, text, "{text}");
    let old = old.trim_end_matches("\n[").to_owned() + "\n";
    assert!(std::fs::write(&path, &old).is_ok());
    let read = read_back(&path);
    assert_eq!(read.len(), 1, "{old}");
    assert_eq!(read[0].values.scale.by, Vec3::ONE);
    assert_eq!(read[0].values.rotation, Rotation::default());
    let broken = text.replace("3.0", "-3.0");
    assert_ne!(broken, text, "{text}");
    assert!(std::fs::write(&path, &broken).is_ok());
    let least = Vec3::splat(crate::pose::SCALE_LEAST);
    assert_eq!(read_back(&path)[0].values.scale.by, least);
}

/// A place of a damaged file that has no end is read as zero on that axis alone; one that is no
/// number is refused by the reading, which says so, and never reaches the world. Fault posed: the
/// place read as written, which no camera nor pointer finds.
#[test]
fn a_place_that_has_no_end_never_reaches_the_world() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let path = folder.project().join("Broken.scene.toml");
    let mut keeper = keeper();
    let mut objects = example_objects();
    objects.truncate(1);
    objects[0].values.position.at = Vec3::new(41.5, 42.5, 43.5);
    assert_eq!(keeper.apply(&objects, KEY), Ok(()));
    let text = match keeper.text() {
        Ok(text) => text.to_owned(),
        Err(why) => panic!("{why}"),
    };
    let broken = text.replace("41.5", "inf").replace("42.5", "-inf");
    assert_ne!(broken, text, "{text}");
    assert!(std::fs::write(&path, &broken).is_ok());
    let read = read_back(&path);
    assert_eq!(read.len(), 1, "{broken}");
    assert_eq!(read[0].values.position.at, Vec3::new(0.0, 0.0, 43.5));
    assert!(std::fs::write(&path, text.replace("41.5", "nan")).is_ok());
    let Ok((entities, _, remarks)) = keeper.read(&path, u64::MAX) else {
        panic!("the file is still read");
    };
    assert!(entities.is_empty() && remarks > 0, "{remarks} remarks");
}

/// A file another tool wrote keeps, once the editor saved it, what the editor does not show: its
/// comments, a block of a type it does not know, an object without a place.
#[test]
fn a_saving_keeps_what_the_editor_does_not_show() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let path = folder.project().join("Other.scene.toml");
    let mut keeper = keeper();
    let objects = example_objects();
    assert_eq!(keeper.apply(&objects, KEY), Ok(()));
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
    assert_eq!(keeper.apply(&shown, KEY), Ok(()));
    assert_eq!(keeper.write(&path, Saving::DURABLE, KEY), Ok(None));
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
    assert_eq!(write_whole(&path, first.as_bytes(), true), Ok(()));
    let second = "format = \"t3dd.scene.v1\"\n# second, longer than the first\n";
    // The writing of a saving, cut by the test where a crash would cut it.
    let cut = PersistOptions {
        cut: Some(t3dd_command::persist::CutPoint::AfterTemporaries),
        ..persist_options(true)
    };
    assert_eq!(write_with(&path, second.as_bytes(), &cut), Ok(()));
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
    assert_eq!(write_whole(&path, third.as_bytes(), false), Ok(()));
    assert_eq!(std::fs::read_to_string(&path).ok().as_deref(), Some(third));
    assert_eq!(beside(&path), 0, "nothing left beside it");
}

/// The texts of the files under `folder`, at any depth, sorted.
fn texts_under(folder: &Path) -> Vec<String> {
    let mut texts = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.path().is_dir() {
            texts.extend(texts_under(&entry.path()));
        } else {
            texts.extend(std::fs::read_to_string(entry.path()));
        }
    }
    texts.sort();
    texts
}

/// A saving keeps beside the scene as many of the versions it replaced as its setting says, the
/// oldest dropped; none at zero. Without a choice, ten.
#[test]
fn a_saving_keeps_the_copies_its_setting_asks() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let path = folder.project().join("Kept.scene.toml");
    let kept = folder.project().join(COPIES_FOLDER);
    let save = |text: &str, copies: u32| {
        let saving = Saving {
            durable: false,
            copies,
        };
        let written = write_scene(&path, text.as_bytes(), saving, false);
        assert_eq!(written.map(|(note, _)| note), Ok(None));
        assert_eq!(std::fs::read_to_string(&path).ok().as_deref(), Some(text));
    };
    save("first", 0);
    save("second", 0);
    assert!(texts_under(&kept).is_empty(), "no copy at zero");
    for text in ["third", "fourth", "fifth"] {
        save(text, 2);
    }
    assert_eq!(
        texts_under(&kept),
        ["fourth", "third"],
        "the last two replaced"
    );
    assert_eq!(
        crate::settings::SceneFileSettings::default().copies_kept,
        10
    );
}

/// A copy that cannot be kept never holds the saving of a scene back: the scene is written, and why
/// it has no copy is given. Fault to see failing: the saving refused with the copy.
#[test]
fn a_scene_is_saved_when_its_copy_cannot_be_kept() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let path = folder.project().join("Kept.scene.toml");
    let saving = Saving {
        durable: false,
        copies: 2,
    };
    // A file where the folder of the copies would go: no system makes a folder there.
    assert!(std::fs::write(folder.project().join(".t3dd"), "taken").is_ok());
    for text in ["first", "second", "third"] {
        let written = write_scene(&path, text.as_bytes(), saving, false);
        assert!(
            matches!(&written, Ok((Some(SavedNote::NoCopy(why)), None)) if !why.is_empty()),
            "{written:?}"
        );
        assert_eq!(std::fs::read_to_string(&path).ok().as_deref(), Some(text));
    }
    let left: Vec<_> = std::fs::read_dir(folder.project())
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name())
        .filter(|name| name.to_string_lossy().contains("t3dd-writing"))
        .collect();
    assert!(left.is_empty(), "no temporary left: {left:?}");
}

/// The version a saving replaced goes back whole, then the saving comes back in turn, and the next
/// saving finds its own work there, never another program's; a version not known leaves the file as
/// it is. Faults this test is made to see: the group of the copy not kept with the number of its
/// saving; the file put back taken for the work of another program.
#[test]
fn the_version_a_saving_replaced_goes_back_and_comes_again() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let path = folder.project().join("Back.scene.toml");
    let mut keeper = keeper();
    let mut write = |id: u64, back: Option<u64>| {
        let job = Job::Save {
            id,
            path: path.clone(),
            values: EntityValues::example(),
            given: Vec::new(),
            point: Point::Empty(0),
            back,
            saving: Saving {
                copies: 2,
                ..Saving::QUICK
            },
            key: test_id(902),
            opened_from: None,
            project: None,
        };
        match run(&mut keeper, job) {
            Some(Answer::Saved { written, .. }) => written,
            _ => panic!("a writing is answered"),
        }
    };
    let text = || std::fs::read_to_string(&path).unwrap_or_default();
    let first = "format = \"t3dd.scene.v1\"\n# first\n";
    assert!(std::fs::write(&path, first).is_ok());
    assert_eq!(write(1, None), Ok(None));
    let saved = text();
    assert_ne!(saved, first);
    assert_eq!(write(2, Some(1)), Ok(Some(SavedNote::PutBack)));
    assert_eq!(text(), first, "as it was before the saving");
    assert_eq!(write(3, Some(2)), Ok(Some(SavedNote::PutBack)));
    assert_eq!(text(), saved, "the saving again");
    assert!(write(4, Some(9)).is_err(), "not known");
    assert_eq!(text(), saved);
    assert_eq!(write(5, None), Ok(None), "no other program wrote it");
}

/// Another program writes the file of a scene open here, the tab of the scene left and come back
/// meanwhile: the next saving keeps a copy of that version, though none is asked, and says it; the
/// one after says nothing more. Without room for the copy, nothing is written over it. Faults posed:
/// the state of the file read again as the tab comes back → the work of the other program lost
/// without a word; its copy left out with the others.
#[test]
fn a_scene_another_program_wrote_is_never_written_over_without_a_copy() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let path = folder.project().join("Shared.scene.toml");
    let mut keeper = keeper();
    let mut save = |id: u64| {
        let job = Job::Save {
            id,
            path: path.clone(),
            values: EntityValues::example(),
            given: Vec::new(),
            point: Point::Empty(0),
            back: None,
            saving: Saving::QUICK,
            key: test_id(901),
            opened_from: Some((path.clone(), u64::MAX)),
            project: None,
        };
        match run(&mut keeper, job) {
            Some(Answer::Saved { written, .. }) => {
                let _ = run(&mut keeper, Job::Forget);
                written
            }
            _ => panic!("a saving is answered"),
        }
    };
    // Nothing there yet to read first.
    assert!(std::fs::write(&path, "format = \"t3dd.scene.v1\"\n").is_ok());
    assert_eq!(save(1), Ok(None), "not known: nothing to say");
    let theirs = std::fs::read_to_string(&path).unwrap_or_default() + "\n# theirs\n";
    assert!(std::fs::write(&path, &theirs).is_ok());
    let copies = folder.project().join(COPIES_FOLDER);
    let named = copies.display().to_string();
    assert_eq!(save(2), Ok(Some(SavedNote::Others(named))));
    assert_eq!(texts_under(&copies), [theirs.as_str()], "kept whole");
    assert_eq!(save(3), Ok(None), "its own version now");
    // A file where the folder of the copies would go: no copy can be kept.
    assert!(std::fs::remove_dir_all(folder.project().join(".t3dd")).is_ok());
    assert!(std::fs::write(folder.project().join(".t3dd"), "taken").is_ok());
    assert!(std::fs::write(&path, &theirs).is_ok());
    assert!(save(4).is_err(), "never without a copy");
    assert_eq!(std::fs::read_to_string(&path).ok(), Some(theirs));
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
    assert!(
        files
            .give(Job::Open {
                path: None,
                key: test_id(5),
                most_bytes: u64::MAX,
                boxes: 0,
                rate_hz: 60,
                forgetting: false,
                project: None,
                rescue: None,
            })
            .is_ok()
    );
    assert!(
        files
            .give(Job::Save {
                id: 7,
                path: path.clone(),
                values: EntityValues::example(),
                given: Vec::new(),
                point: Point::Edit(4),
                back: None,
                saving: Saving::DURABLE,
                key: KEY,
                opened_from: None,
                project: None,
            })
            .is_ok()
    );
    let mut answers = Vec::new();
    assert!(crate::test_kit::until(|| {
        answers.extend(files.take().and_then(Result::ok));
        answers.len() == 2
    }));
    let Answer::Opened {
        path: None,
        opened: Ok(opened),
        ..
    } = &answers[0]
    else {
        panic!("the example opened");
    };
    assert_eq!(opened.swarm.entities(), 5);
    let Answer::Saved {
        id: 7,
        path: saved,
        point: Point::Edit(4),
        written: Ok(None),
        ..
    } = &answers[1]
    else {
        panic!("the scene saved");
    };
    assert_eq!(saved, &path);
    assert_eq!(
        as_written(&read_back(&path)),
        as_written(&example_objects())
    );
}

/// The head of the text of the file at `path`: its identity.
fn head_id(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines()
        .take_while(|line| !line.starts_with('['))
        .find(|line| line.starts_with("id = "))
        .unwrap_or_default()
        .to_owned()
}

/// A scene saved by a keeper that opened none (the scene of example saved under a name before
/// any opening) is a whole file, its format and its identity in its head, and opens again.
/// Fault caught: a document made empty wrote no head, and the file no longer opened.
#[test]
fn a_scene_saved_by_a_new_keeper_opens_again() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let path = folder.project().join("First.scene.toml");
    let mut keeper = match SceneKeeper::new() {
        Ok(keeper) => keeper,
        Err(why) => panic!("{why}"),
    };
    let objects = example_objects();
    assert_eq!(keeper.apply(&objects, KEY), Ok(()));
    assert_eq!(keeper.write(&path, Saving::DURABLE, KEY), Ok(None));
    assert_eq!(head_id(&path), format!("id = \"{KEY}\""));
    assert_eq!(as_written(&read_back(&path)), as_written(&objects));
}

/// A scene read but not made the keeper's (its world could not be made) leaves the document of
/// the scene shown as it was: the next saving writes that scene, never the one read.
#[test]
fn a_scene_read_and_not_taken_leaves_the_scene_shown() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let first = folder.project().join("A.scene.toml");
    let second = folder.project().join("B.scene.toml");
    let mut other = keeper();
    let mut keeper = keeper();
    let objects = example_objects();
    assert_eq!(keeper.apply(&objects, KEY), Ok(()));
    assert_eq!(keeper.write(&first, Saving::DURABLE, KEY), Ok(None));
    let mut moved = example_objects();
    moved.truncate(2);
    assert_eq!(other.apply(&moved, KEY), Ok(()));
    assert_eq!(other.write(&second, Saving::DURABLE, KEY), Ok(None));
    // B read, not taken; A saved again: A as it stands, nothing of B.
    assert!(keeper.read_file(&second, u64::MAX).is_ok());
    assert_eq!(keeper.apply(&objects, KEY), Ok(()));
    assert_eq!(keeper.write(&first, Saving::DURABLE, KEY), Ok(None));
    assert_eq!(as_written(&read_back(&first)), as_written(&objects));
}

/// An object the world removes takes with it what lies under it, but the objects the world still
/// shows: they are taken out of it, whole, with what the editor does not know of them.
#[test]
fn removing_a_parent_keeps_its_children_still_shown() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let path = folder.project().join("Nested.scene.toml");
    let mut keeper = keeper();
    let objects = example_objects();
    assert_eq!(keeper.apply(&objects, KEY), Ok(()));
    let text = match keeper.text() {
        Ok(text) => text.to_owned(),
        Err(why) => panic!("{why}"),
    };
    // The box under the floor, with a block of a type the editor does not know.
    let floor = objects[0].values.identity.id();
    let box_id = format!("id = \"{}\"", objects[1].values.identity.id());
    let nested = text.replacen(
        &format!("{box_id}\n"),
        &format!("{box_id}\nparent = \"{floor}\"\n"),
        1,
    );
    let nested = format!("{nested}\n[object.\"other.light@1\"]\npower = 2.5\n");
    assert!(std::fs::write(&path, &nested).is_ok());
    let mut keeper = keeper_reading(&path);
    let mut shown = read_back(&path);
    shown.retain(|object| object.values.identity.id() != floor);
    assert_eq!(keeper.apply(&shown, KEY), Ok(()));
    assert_eq!(keeper.write(&path, Saving::DURABLE, KEY), Ok(None));
    let written = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(!written.contains(&format!("id = \"{floor}\"")), "{written}");
    assert!(
        written.contains("power = 2.5"),
        "kept with its object: {written}"
    );
    assert_eq!(as_written(&read_back(&path)), as_written(&shown));
}

/// An object read without a name is written without one while the world names it as read.
#[test]
fn an_object_without_a_name_stays_without_one() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let path = folder.project().join("Unnamed.scene.toml");
    let mut keeper = keeper();
    let objects = example_objects();
    assert_eq!(keeper.apply(&objects, KEY), Ok(()));
    let text = match keeper.text() {
        Ok(text) => text.to_owned(),
        Err(why) => panic!("{why}"),
    };
    let unnamed = text.replacen("name = \"Box\"\n", "", 1);
    assert_ne!(unnamed, text, "the box named in the text");
    assert!(std::fs::write(&path, &unnamed).is_ok());
    let mut keeper = keeper_reading(&path);
    let shown = read_back(&path);
    assert_eq!(keeper.apply(&shown, KEY), Ok(()));
    assert_eq!(keeper.write(&path, Saving::DURABLE, KEY), Ok(None));
    let written = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(!written.contains("name = \"Box\""), "{written}");
    assert!(!written.contains("name = \"\""), "{written}");
}

/// A scene saved into another file is a copy with an identity of its own; the file it came from
/// keeps its own.
#[test]
fn a_scene_saved_under_another_name_is_a_copy_of_its_own() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let first = folder.project().join("Original.scene.toml");
    let second = folder.project().join("Copy.scene.toml");
    let mut keeper = keeper();
    let objects = example_objects();
    assert_eq!(keeper.apply(&objects, KEY), Ok(()));
    assert_eq!(keeper.write(&first, Saving::DURABLE, KEY), Ok(None));
    let copy = StableId::from_parts(1, 991);
    assert_eq!(keeper.apply(&objects, copy), Ok(()));
    assert_eq!(keeper.write(&second, Saving::DURABLE, copy), Ok(None));
    let original = test_id(900);
    assert_eq!(head_id(&first), format!("id = \"{original}\""));
    assert_eq!(head_id(&second), format!("id = \"{copy}\""));
    assert_eq!(as_written(&read_back(&second)), as_written(&objects));
    // Saved again into the copy, the copy keeps its identity.
    assert_eq!(keeper.apply(&objects, StableId::from_parts(1, 992)), Ok(()));
    assert_eq!(
        keeper.write(&second, Saving::DURABLE, StableId::from_parts(1, 992)),
        Ok(None)
    );
    assert_eq!(head_id(&second), format!("id = \"{copy}\""));
}

/// A scene read counts the boxes it holds: the next box made is numbered past the highest.
#[test]
fn a_scene_read_counts_its_boxes() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let path = folder.project().join("Boxes.scene.toml");
    let mut keeper = keeper();
    let mut objects = example_objects();
    objects.push(SceneObject::named(
        EntityValues::newborn(2, test_id(70)),
        &[],
    ));
    assert_eq!(keeper.apply(&objects, KEY), Ok(()));
    assert_eq!(keeper.write(&path, Saving::DURABLE, KEY), Ok(None));
    let read = match keeper.read_file(&path, u64::MAX) {
        Ok(read) => read,
        Err(why) => panic!("{why}"),
    };
    assert_eq!(
        read.made, 1,
        "« Box 2 » read: the next box made is « Box 3 »"
    );
}

/// The scenes of a project are walked in the order of their names, the same on every machine:
/// a cut at the most listed keeps the first ones; the walk stops at the most entries visited.
/// A scene written into the project is listed at its place, once.
#[test]
fn the_scenes_of_a_project_are_walked_in_order_and_within_bounds() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let root = folder.project();
    for file in [
        "B/One.scene.toml",
        "A/Two.scene.toml",
        "A/Deep/Three.scene.toml",
        "C.scene.toml",
    ] {
        let path = root.join(file);
        assert!(std::fs::create_dir_all(path.parent().unwrap_or(&root)).is_ok());
        assert!(std::fs::write(&path, "").is_ok());
    }
    let walk = |most_listed, most_walked| crate::panels::SceneWalk {
        most_listed,
        most_walked,
    };
    // The files of scenes the project lists, walked as far as `walk` goes.
    let scenes_under = |walk| match crate::panels::project_found(&root, walk) {
        Ok(project) => project
            .scenes
            .into_iter()
            .map(|scene| scene.path)
            .collect::<Vec<_>>(),
        Err(why) => panic!("{why}"),
    };
    let all = scenes_under(walk(usize::MAX, usize::MAX));
    assert_eq!(
        all,
        [
            "A/Deep/Three.scene.toml",
            "A/Two.scene.toml",
            "B/One.scene.toml",
            "C.scene.toml"
        ]
    );
    for _ in 0..3 {
        assert_eq!(
            scenes_under(walk(1, usize::MAX)),
            ["C.scene.toml"],
            "the scenes of the root first, then its folders in order: always the same"
        );
    }
    assert!(
        scenes_under(walk(usize::MAX, 1)).len() <= 1,
        "one entry visited at most"
    );
    let mut project = match crate::panels::project_found(&root, walk(usize::MAX, usize::MAX)) {
        Ok(project) => project,
        Err(why) => panic!("{why}"),
    };
    let revision = project.revision;
    let most = usize::MAX;
    assert!(project.note_scene(&root.join("A/New.scene.toml"), most));
    assert!(
        !project.note_scene(&root.join("A/New.scene.toml"), most),
        "once"
    );
    assert!(!project.note_scene(Path::new("/elsewhere/Out.scene.toml"), most));
    assert!(
        !project.note_scene(&root.join("A/More.scene.toml"), project.scenes.len()),
        "no more than the most listed"
    );
    assert_ne!(project.revision, revision, "what shows it gathers again");
    let paths: Vec<&str> = project
        .scenes
        .iter()
        .map(|scene| scene.path.as_str())
        .collect();
    assert_eq!(
        paths,
        [
            "A/Deep/Three.scene.toml",
            "A/New.scene.toml",
            "A/Two.scene.toml",
            "B/One.scene.toml",
            "C.scene.toml"
        ]
    );
    assert_eq!(project.scenes[1].name(), "New");
}

/// A saving under another name that fails leaves the document of the scene with its own
/// identity: the next saving into its file writes it, never the identity of the copy.
/// Fault caught: the copy, given its identity before it was written, stayed the scene's.
#[test]
fn a_saving_under_another_name_that_fails_keeps_the_identity() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let file = folder.project().join("Kept.scene.toml");
    let mut keeper = keeper();
    let objects = example_objects();
    assert_eq!(keeper.apply(&objects, KEY), Ok(()));
    assert_eq!(keeper.write(&file, Saving::DURABLE, KEY), Ok(None));
    // A folder where the copy would go: its writing fails at the rename.
    let nowhere = folder.project().join("Copy.scene.toml");
    assert!(std::fs::create_dir_all(nowhere.join("inside")).is_ok());
    let copy = StableId::from_parts(1, 995);
    assert!(keeper.write(&nowhere, Saving::DURABLE, copy).is_err());
    assert_eq!(keeper.write(&file, Saving::DURABLE, copy), Ok(None));
    assert_eq!(head_id(&file), format!("id = \"{}\"", test_id(900)));
}

/// A scene whose head holds no identity (a file another tool wrote) is saved under another name
/// all the same: the copy is given its identity in its head, after the line of its format, and
/// keeps every object; the file it came from is left as it was.
/// Fault caught: such a scene could never be saved under another name.
#[test]
fn a_copy_of_a_scene_without_identity_takes_its_own() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let first = folder.project().join("NoId.scene.toml");
    let second = folder.project().join("NoIdCopy.scene.toml");
    let mut keeper = keeper();
    let objects = example_objects();
    assert_eq!(keeper.apply(&objects, KEY), Ok(()));
    let text = match keeper.text() {
        Ok(text) => text.to_owned(),
        Err(why) => panic!("{why}"),
    };
    let head = format!("id = \"{}\"\n", test_id(900));
    let without = text.replacen(&head, "", 1);
    assert_ne!(without, text, "the identity in the head");
    assert!(std::fs::write(&first, &without).is_ok());
    let mut keeper = keeper_reading(&first);
    let copy = StableId::from_parts(1, 996);
    assert_eq!(keeper.write(&second, Saving::DURABLE, copy), Ok(None));
    assert_eq!(head_id(&second), format!("id = \"{copy}\""));
    let written = std::fs::read_to_string(&second).unwrap_or_default();
    let format_at = written.find("format = ").unwrap_or(usize::MAX);
    let id_at = written.find("id = ").unwrap_or(0);
    assert!(format_at < id_at, "after the line of its format: {written}");
    assert_eq!(head_id(&first), "", "the file it came from as it was");
    assert_eq!(as_written(&read_back(&second)), as_written(&objects));
}

/// A keeper with no document (its thread started again) reads the file the scene was opened from
/// before a saving: what the editor does not show is kept.
#[test]
fn a_keeper_started_again_reads_the_scene_before_saving_it() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let file = folder.project().join("Again.scene.toml");
    write_with_unknown(&file);
    saving_keeps_the_unknown(&mut without_document(), &file);
}

/// A keeper that has read no document.
fn without_document() -> SceneKeeper {
    SceneKeeper::new().unwrap_or_else(|why| panic!("{why}"))
}

/// Writes at `file` the scene of example, with a component the editor does not know.
fn write_with_unknown(file: &Path) {
    let mut keeper = keeper();
    assert_eq!(keeper.apply(&example_objects(), KEY), Ok(()));
    let text = match keeper.text() {
        Ok(text) => text.to_owned(),
        Err(why) => panic!("{why}"),
    };
    let kept = format!("{text}\n[object.\"other.light@1\"]\npower = 4.5\n");
    assert!(std::fs::write(file, &kept).is_ok());
}

/// `keeper` saves the scene of example, opened from `file`, into that file: how it went.
fn save_again(keeper: &mut SceneKeeper, file: &Path) -> super::Written {
    let answer = run(
        keeper,
        Job::Save {
            id: 1,
            path: file.to_path_buf(),
            values: EntityValues::example(),
            given: Vec::new(),
            point: Point::Empty(0),
            back: None,
            saving: Saving::DURABLE,
            key: KEY,
            opened_from: Some((file.to_path_buf(), u64::MAX)),
            project: None,
        },
    );
    let Some(Answer::Saved { written, .. }) = answer else {
        panic!("a saving answers a saving");
    };
    written
}

/// `keeper` saves the scene of example into `file` ([`write_with_unknown`]): what the editor does not
/// know stays.
fn saving_keeps_the_unknown(keeper: &mut SceneKeeper, file: &Path) {
    assert_eq!(save_again(keeper, file), Ok(None));
    let written = std::fs::read_to_string(file).unwrap_or_default();
    assert!(written.contains("power = 4.5"), "{written}");
    assert_eq!(head_id(file), format!("id = \"{}\"", test_id(900)));
}

/// The rescue copy of the scene of example, of `file`, in `folder`: one of those after the first, whose
/// lock this editor holds.
fn rescue_again(folder: &Path, file: &Path) -> RescueJob {
    RescueJob {
        copy: crate::rescue::target(&folder.join("rescue"), None, KEY),
        values: EntityValues::example(),
        given: Vec::new(),
        key: KEY,
        project: folder.to_path_buf(),
        file: Some(file.to_path_buf()),
        opened_from: Some((file.to_path_buf(), u64::MAX)),
        restored: None,
        apart: false,
        hold: None,
    }
}

/// The file of the scene cannot be read while its rescue copy is written (its disk away), then can: the
/// saving that follows keeps what the editor does not show. Fault posed: the document made for the
/// copy kept → the saving writes the scene over its file without it.
#[test]
fn a_copy_made_without_its_file_takes_nothing_from_that_file() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let file = folder.project().join("Away.scene.toml");
    let mut keeper = without_document();
    let rescued = keeper.rescue(rescue_again(&folder.project(), &file));
    assert!(rescued.written.is_ok() && rescued.partial.is_some());
    write_with_unknown(&file);
    saving_keeps_the_unknown(&mut keeper, &file);
}

/// The file of a scene taken away while the editor holds no document of it (its tab came back): the
/// scene is saved all the same, after its rescue copy too; its folder away with it, a disk unplugged,
/// the saving is refused. Fault posed: a file gone taken for one that does not read → no saving is
/// ever written, and the work stays in the editor alone.
#[test]
fn a_scene_whose_file_was_taken_away_is_saved() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let file = folder.project().join("Taken.scene.toml");
    let mut keeper = without_document();
    let rescued = keeper.rescue(rescue_again(&folder.project(), &file));
    assert!(rescued.written.is_ok() && rescued.partial.is_some());
    assert_eq!(save_again(&mut keeper, &file), Ok(None));
    assert_eq!(read_back(&file).len(), example_objects().len());
    let away = folder.project().join("Away/Taken.scene.toml");
    assert!(save_again(&mut without_document(), &away).is_err());
}

/// The cut at the most entries visited falls on the first names in order, whatever order the
/// system lists them in.
#[test]
fn the_cut_of_the_walk_keeps_the_first_names() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let root = folder.project();
    for name in ["c", "a", "d", "b"] {
        assert!(std::fs::write(root.join(format!("{name}.scene.toml")), "").is_ok());
    }
    let walk = crate::panels::SceneWalk {
        most_listed: usize::MAX,
        most_walked: 2,
    };
    let project = match crate::panels::project_found(&root, walk) {
        Ok(project) => project,
        Err(why) => panic!("{why}"),
    };
    let paths: Vec<&str> = project
        .scenes
        .iter()
        .map(|scene| scene.path.as_str())
        .collect();
    assert_eq!(paths, ["a.scene.toml", "b.scene.toml"]);
}

/// Once the most entries are visited, the walk reads no other folder.
#[test]
fn the_walk_reads_no_folder_past_its_most() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let root = folder.project();
    for name in ["A", "B", "C"] {
        let path = root.join(name).join("Deep");
        assert!(std::fs::create_dir_all(&path).is_ok());
        assert!(std::fs::write(path.join("One.scene.toml"), "").is_ok());
    }
    crate::panels::FOLDERS_READ.with(|read| read.set(0));
    let walk = crate::panels::SceneWalk {
        most_listed: usize::MAX,
        most_walked: 3,
    };
    assert!(crate::panels::project_found(&root, walk).is_ok());
    // The root (A, B, C visited), then nothing more.
    assert_eq!(crate::panels::FOLDERS_READ.with(std::cell::Cell::get), 1);
}

/// In a project, a file of a scene reached through a link out of it is refused by the thread of
/// the files, its links followed: nothing is written there.
#[test]
fn a_file_out_of_the_project_through_a_link_is_refused() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let project = folder.project().join("Game");
    let elsewhere = folder.project().join("Elsewhere");
    assert!(std::fs::create_dir_all(&project).is_ok());
    assert!(std::fs::create_dir_all(&elsewhere).is_ok());
    assert!(std::os::unix::fs::symlink(&elsewhere, project.join("Out")).is_ok());
    let inside = project.join("In.scene.toml");
    let through = project.join("Out/Away.scene.toml");
    assert_eq!(within_project(&inside, Some(&project)), Ok(()));
    let refused = within_project(&through, Some(&project));
    assert!(
        refused
            .as_ref()
            .is_err_and(|why| why.starts_with(crate::command::codes::OUTSIDE_PROJECT.as_str())),
        "{refused:?}"
    );
    assert_eq!(
        within_project(&through, None),
        Ok(()),
        "no project: any path"
    );
    let mut keeper = keeper();
    let answer = run(
        &mut keeper,
        Job::Save {
            id: 2,
            path: through.clone(),
            values: EntityValues::example(),
            given: Vec::new(),
            point: Point::Empty(0),
            back: None,
            saving: Saving::DURABLE,
            key: KEY,
            opened_from: None,
            project: Some(project.clone()),
        },
    );
    let Some(Answer::Saved { written, .. }) = answer else {
        panic!("a saving answers a saving");
    };
    assert!(written.is_err());
    assert!(
        !elsewhere.join("Away.scene.toml").exists(),
        "nothing written"
    );
}

/// A file of a scene under a folder of the project not made yet lies in the project: accepted;
/// under such a folder below a folder that is a link out of the project: refused. Fault seen
/// failing: the file under a folder not made yet was refused, its folder unresolved.
#[cfg(unix)]
#[test]
fn a_file_under_a_folder_not_made_yet_is_judged_by_the_folders_above() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let project = folder.project().join("Game");
    let elsewhere = folder.project().join("Elsewhere");
    assert!(std::fs::create_dir_all(&project).is_ok());
    assert!(std::fs::create_dir_all(&elsewhere).is_ok());
    assert!(std::os::unix::fs::symlink(&elsewhere, project.join("Out")).is_ok());
    let new_inside = project.join("New/Deeper/A.scene.toml");
    assert_eq!(within_project(&new_inside, Some(&project)), Ok(()));
    assert!(!project.join("New").exists(), "nothing made");
    let new_through = project.join("Out/New/A.scene.toml");
    let refused = within_project(&new_through, Some(&project));
    assert!(
        refused
            .as_ref()
            .is_err_and(|why| why.starts_with(crate::command::codes::OUTSIDE_PROJECT.as_str())),
        "{refused:?}"
    );
}

/// The fault: closing the editor while the thread of the files read a large scene waited for the
/// end of the reading. An opening under way never holds the close; a saving still does. The
/// reading here never ends by itself: a pipe of the system that nobody writes yet (`mkfifo`, a
/// tool of Unix alone).
#[cfg(unix)]
#[test]
fn closing_while_a_scene_is_read_does_not_wait_for_the_reading() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let pipe = folder.project().join("Large.scene.toml");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.is_ok_and(|made| made.success()), "the pipe is made");
    let files = match SceneFiles::start(|| {}) {
        Ok(files) => files,
        Err(why) => panic!("{why}"),
    };
    assert!(
        files
            .give(Job::Open {
                path: Some(pipe.clone()),
                key: test_id(5),
                most_bytes: u64::MAX,
                boxes: 0,
                rate_hz: 60,
                forgetting: false,
                project: None,
                rescue: None,
            })
            .is_ok()
    );
    // The writer of the pipe opens it once the thread reads it, then holds it until released.
    let (reading, read) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let writer = {
        let pipe = pipe.clone();
        std::thread::spawn(move || {
            let held = std::fs::OpenOptions::new().write(true).open(&pipe);
            let _ = reading.send(());
            let _ = released.recv();
            drop(held);
        })
    };
    let limit = t3dd_base::test_support::TEST_WAIT_LIMIT;
    assert!(
        read.recv_timeout(limit).is_ok(),
        "the thread reads the pipe"
    );
    let (closed, close) = std::sync::mpsc::channel();
    let closing = std::thread::spawn(move || {
        drop(files);
        let _ = closed.send(());
    });
    let done = close.recv_timeout(limit).is_ok();
    // The reading ends, whatever came: nothing is left waiting.
    let _ = release.send(());
    assert!(writer.join().is_ok());
    assert!(closing.join().is_ok());
    assert!(done, "the close waited for the reading");
}

/// The close waits for a rescue copy under way, one of those after the first too: its file is then as
/// the close leaves it. The copy waits here for the file of its scene, a pipe held open. Fault posed:
/// the first copy of a scene alone waited for → a copy removed by the close comes back after it.
#[cfg(unix)]
#[test]
fn the_close_waits_for_each_rescue_copy_under_way() {
    let folder = crate::test_kit::HostTestFolder::new(None);
    let pipe = folder.project().join("Slow.scene.toml");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.is_ok_and(|made| made.success()), "the pipe is made");
    let files = SceneFiles::start(|| {}).unwrap_or_else(|why| panic!("{why}"));
    let job = Job::Rescue(Box::new(rescue_again(&folder.project(), &pipe)));
    assert!(files.give(job).is_ok());
    // Opened once the thread reads it: the copy is begun.
    let held = std::fs::OpenOptions::new().write(true).open(&pipe);
    assert!(held.is_ok());
    let shared = Arc::clone(&files.shared);
    let until = Instant::now() + t3dd_base::test_support::TEST_WAIT_LIMIT;
    let closing = std::thread::spawn(move || files.end(Some(until)));
    assert!(crate::test_kit::until(|| shared
        .closing
        .load(Ordering::SeqCst)));
    drop(held);
    let answers = closing.join().unwrap_or_default();
    assert!(
        matches!(&answers[..], [Answer::Rescued(rescued)] if rescued.written.is_ok()),
        "{} answers",
        answers.len()
    );
}

/// The fault: a thread of the files that ended on a panic was seen only at the next job given: a
/// saving it held left the scene saving, and a close waiting on it, for ever. Its end is read once
/// its answers are, and the loop is woken for it.
#[test]
fn the_end_of_the_thread_of_the_files_on_a_panic_is_read() {
    let woken = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let count = std::sync::Arc::clone(&woken);
    let files = match SceneFiles::start(move || {
        // The first wake panics, as a fault of the thread would.
        let before = count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        assert!(before > 0, "the thread of the test panics");
    }) {
        Ok(files) => files,
        Err(why) => panic!("{why}"),
    };
    assert!(
        files
            .give(Job::Open {
                path: None,
                key: test_id(5),
                most_bytes: u64::MAX,
                boxes: 0,
                rate_hz: 60,
                forgetting: false,
                project: None,
                rescue: None,
            })
            .is_ok()
    );
    let (mut opened, mut ended) = (false, false);
    assert!(crate::test_kit::until(|| {
        match files.take() {
            Some(Ok(_)) => opened = true,
            Some(Err(())) => ended = true,
            None => {}
        }
        ended
    }));
    assert!(opened, "the answer given before the panic is read first");
    // The way of the answers is let go just before the wake.
    assert!(
        crate::test_kit::until(|| woken.load(std::sync::atomic::Ordering::SeqCst) == 2),
        "the loop is woken by the panic"
    );
}

/// A job on the rescue copies is done the same way by a thread that made its keeper and by one
/// that could not: a copy found, let go and found again, then removed. Request 78: the two ways
/// were written twice, and one could drift from the other.
#[test]
fn a_job_on_the_rescue_copies_needs_no_keeper() {
    fn with_keeper(job: Job) -> Option<Answer> {
        run(&mut keeper(), job)
    }
    fn without_keeper(job: Job) -> Option<Answer> {
        refused(job, "no keeper".to_owned())
    }
    for way in [with_keeper, without_keeper] {
        let folder = crate::test_kit::HostTestFolder::new(None);
        let project = folder.project();
        let copy = crate::rescue::target(&project.join("rescue"), None, KEY);
        assert_eq!(
            crate::rescue::write(&copy, (&project, None), "format = \"t3dd.scene.v1\"\n"),
            Ok(crate::kept_files::Locking::Held)
        );
        let find = || {
            Job::RescueCopy(CopyJob::Find {
                folder: project.join("rescue"),
                project: project.clone(),
                bounds: crate::test_kit::rescue_bounds(),
            })
        };
        let found = |answer: Option<Answer>| match answer {
            Some(Answer::RescueFound(found)) => found.offer,
            _ => panic!("a search answers what it found"),
        };
        let Some(offer) = found(way(find())) else {
            panic!("the copy is offered");
        };
        assert_eq!(offer.copy, copy);
        assert!(
            way(Job::RescueCopy(CopyJob::Release(Box::new(offer)))).is_none(),
            "a copy let go is not answered"
        );
        let Some(offer) = found(way(find())) else {
            panic!("the copy let go is offered again");
        };
        let removed = way(Job::RescueCopy(CopyJob::Remove(Box::new(offer))));
        assert!(
            matches!(removed, Some(Answer::RescueRemoved(Ok(())))),
            "the copy is removed"
        );
        assert!(!copy.exists(), "removed from the disk");
        assert!(found(way(find())).is_none(), "nothing left to offer");
    }
}
