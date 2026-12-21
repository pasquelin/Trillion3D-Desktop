//! The rescue copies in a folder of the test, as the editors of a person share it. Each test says
//! the fault it catches.

use super::*;
use crate::test_kit::HostTestFolder;

/// Fixed (test): the text of a scene; what it says is not read here.
const TEXT: &str = "format = \"t3dd.scene.v1\"\n";

/// A folder of copies, and the project of a test.
fn folders(folder: &HostTestFolder) -> (PathBuf, PathBuf) {
    (folder.project().join("rescue"), folder.project())
}

/// Writes the copy `name` of a scene of `file` in `project`.
fn copied(rescue: &Path, name: &str, project: &Path, file: Option<&Path>) -> PathBuf {
    let copy = rescue.join(format!("{name}{EXTENSION}"));
    assert_eq!(write(&copy, (project, file), TEXT), Ok(()));
    copy
}

std::thread_local! {
    /// What [`noting`] was asked on this thread: whether the folder of the copy was there, whether
    /// the writing was synced, and whether the folder made was synced in the one that holds it.
    #[cfg(all(debug_assertions, not(windows)))]
    static NOTED: std::cell::Cell<Vec<(bool, bool, bool)>> = const {
        std::cell::Cell::new(Vec::new())
    };
}

/// The safe writing of the scenes, what it is asked and the folders it syncs written down
/// ([`NOTED`]).
#[cfg(all(debug_assertions, not(windows)))]
fn noting(path: &Path, bytes: &[u8], durable: bool) -> Result<(), String> {
    let folder = path.parent();
    let there = folder.is_some_and(Path::is_dir);
    let before = t3dd_command::test_support::folders_synced_count();
    let written = write_whole(path, bytes, durable);
    let holder = folder.and_then(Path::parent);
    let made_synced = t3dd_command::test_support::folders_synced_since(before)
        .iter()
        .any(|one| Some(one.as_path()) == holder);
    NOTED.with(|noted| {
        let mut list = noted.take();
        list.push((there, durable, made_synced));
        noted.set(list);
    });
    written
}

/// A copy in a folder of copies not made yet is given whole, synced, to the safe writing, which
/// makes the folder and syncs it in the one that holds it. The fault: the folder made before it,
/// or made without its sync, a cut of the power could take it away with the copy (issue #66).
#[cfg(all(debug_assertions, not(windows)))]
#[test]
fn a_new_folder_of_the_copies_is_made_by_the_safe_writing() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let copy = rescue.join(format!("new{EXTENSION}"));
    assert_eq!(write_by(&copy, (&project, None), TEXT, noting), Ok(()));
    assert_eq!(text_of(&copy, u64::MAX).as_deref(), Ok(TEXT));
    let noted = NOTED.with(|noted| noted.take());
    assert_eq!(
        noted,
        [(false, true, true)],
        "(folder there, synced, folder made synced)"
    );
}

/// A copy is found again with its scene's file and its text; a scene never saved too. The fault:
/// the copy of a scene without a file was lost.
#[test]
fn a_copy_written_is_offered_to_the_next_editor() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let hall = project.join("Hall \n.scene.toml");
    for file in [None, Some(hall.as_path())] {
        let copy = copied(&rescue, "a", &project, file);
        let found = find(&rescue, &project, (u64::MAX, crate::test_kit::lock_tries()));
        assert!(found.damaged.is_empty(), "{found:?}");
        let Some(offer) = found.offer else {
            panic!("the copy is offered");
        };
        assert_eq!(
            (offer.copy.as_path(), offer.file.as_deref()),
            (copy.as_path(), file)
        );
        assert_eq!(text_of(&copy, u64::MAX).as_deref(), Ok(TEXT));
        assert_eq!(offer.remove(), Ok(()));
        assert!(
            find(&rescue, &project, (u64::MAX, crate::test_kit::lock_tries()))
                .offer
                .is_none(),
            "removed"
        );
    }
}

/// A copy offered by an editor is not offered by another, which is offered the next one; let go, it
/// is offered again. The fault: two editors restored the same copy.
#[test]
fn two_editors_are_never_offered_the_same_copy() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    copied(&rescue, "a", &project, None);
    let first = find(&rescue, &project, (u64::MAX, crate::test_kit::lock_tries())).offer;
    assert!(first.is_some());
    assert!(
        find(&rescue, &project, (u64::MAX, crate::test_kit::lock_tries()))
            .offer
            .is_none(),
        "held"
    );
    copied(&rescue, "b", &project, None);
    let second = find(&rescue, &project, (u64::MAX, crate::test_kit::lock_tries())).offer;
    assert!(second.is_some(), "the copy of another scene");
    drop((first, second));
    assert!(
        find(&rescue, &project, (u64::MAX, crate::test_kit::lock_tries()))
            .offer
            .is_some(),
        "let go"
    );
}

/// The copy of another project stays where it is, offered on that project alone. The fault: the
/// scene of a project was restored in another.
#[test]
fn a_copy_is_offered_on_its_own_project_alone() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let other = project.join("Other");
    let copy = copied(&rescue, "a", &other, None);
    assert!(
        find(&rescue, &project, (u64::MAX, crate::test_kit::lock_tries()))
            .offer
            .is_none()
    );
    assert!(copy.is_file());
    assert!(
        find(&rescue, &other, (u64::MAX, crate::test_kit::lock_tries()))
            .offer
            .is_some()
    );
}

/// A copy cut or changed is put aside with why, never offered, and the one before it is. The fault:
/// half a scene was restored as if it were whole.
#[test]
fn a_damaged_copy_is_put_aside_and_never_offered() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let whole = written(
        &Head {
            project: project.clone(),
            file: None,
            stamp: None,
        },
        TEXT,
    );
    let cut = &whole[..whole.len() - 3];
    let changed = whole.replace("scene.v1", "scene.v2");
    let newer = whole.replace("rescue 1", "rescue 2");
    for damaged in ["", cut, &changed, &newer] {
        let copy = rescue.join(format!("z{EXTENSION}"));
        assert!(std::fs::create_dir_all(&rescue).is_ok());
        assert!(std::fs::write(&copy, damaged).is_ok());
        let found = find(&rescue, &project, (u64::MAX, crate::test_kit::lock_tries()));
        assert!(found.offer.is_none(), "{damaged:?}");
        assert_eq!(found.damaged.len(), 1, "said");
        assert!(!copy.exists() && found.damaged[0].0.is_file(), "kept aside");
        assert!(
            find(&rescue, &project, (u64::MAX, crate::test_kit::lock_tries()))
                .damaged
                .is_empty(),
            "once"
        );
    }
}

/// The file written since the copy is said changed, a file gone too; one that holds what the copy
/// holds takes the copy away. The fault: an older copy was offered without a word.
#[test]
fn a_file_changed_since_its_copy_is_said() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let file = project.join("Hall.scene.toml");
    let changed = || {
        let offer = find(&rescue, &project, (u64::MAX, crate::test_kit::lock_tries())).offer;
        offer.map(|offer| offer.changed)
    };
    assert!(std::fs::write(&file, "before").is_ok());
    let copy = copied(&rescue, "a", &project, Some(&file));
    assert_eq!(changed(), Some(false));
    assert!(std::fs::write(&file, "written since").is_ok());
    assert_eq!(changed(), Some(true));
    assert!(std::fs::remove_file(&file).is_ok());
    assert_eq!(changed(), Some(true), "gone");
    assert!(std::fs::write(&file, TEXT).is_ok());
    assert_eq!(changed(), None, "nothing to restore");
    assert!(!copy.exists());
}

/// The person is asked once about a copy, and not while the scene shown has changes not saved; the
/// copy restored goes once the scene has nothing to lose, and a new one is written over it until
/// then. The fault: the copy went as soon as it was restored, before any saving.
#[test]
fn a_copy_is_asked_about_once_and_kept_until_the_scene_is_saved() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let copy = copied(&rescue, "a", &project, None);
    let id = crate::swarm::test_id(1);
    let mut followed = Rescue {
        folder: Some(rescue.clone()),
        offered: find(&rescue, &project, (u64::MAX, crate::test_kit::lock_tries())).offer,
        ..Rescue::default()
    };
    assert!(
        followed.next_to_ask(true).is_none(),
        "changes would be lost"
    );
    assert!(followed.next_to_ask(false).is_some());
    assert!(followed.next_to_ask(false).is_none(), "once");
    assert_ne!(
        followed.target(id).as_ref(),
        Some(&copy),
        "a copy of its own"
    );
    followed.restored = followed.offered.take();
    assert_eq!(followed.target(id).as_ref(), Some(&copy));
    assert!(followed.done(true).is_none(), "not saved yet");
    assert!(followed.done(false).is_some());
    assert!(Rescue::default().target(id).is_none(), "no folder, no copy");
}

/// A copy of another project is left as it lies, read no further than its head and never held: its
/// own editor finds it at the same time. The fault: each search held, and read whole, the copies of
/// every project, and the editor of their project was offered none.
#[test]
fn a_copy_of_another_project_is_read_no_further_than_its_head() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let other = project.join("Other");
    let copy = copied(&rescue, "a", &other, None);
    let cut = std::fs::read(&copy).map(|whole| std::fs::write(&copy, &whole[..whole.len() - 3]));
    assert!(matches!(cut, Ok(Ok(()))));
    assert!(
        find(&rescue, &project, (u64::MAX, crate::test_kit::lock_tries()))
            .damaged
            .is_empty()
    );
    assert!(copy.is_file(), "left to its project");
    assert_eq!(
        find(&rescue, &other, (u64::MAX, crate::test_kit::lock_tries()))
            .damaged
            .len(),
        1
    );
}

/// A copy larger than the scenes read says so. The fault: it was said damaged.
#[test]
fn a_copy_too_large_says_why_it_is_not_offered() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let copy = rescue.join(format!("a{EXTENSION}"));
    let Ok(head) = usize::try_from(HEAD_MOST_BYTES) else {
        panic!("a short head");
    };
    assert_eq!(write(&copy, (&project, None), &"x".repeat(head)), Ok(()));
    let found = find(&rescue, &project, (0, crate::test_kit::lock_tries()));
    assert!(found.offer.is_none() && found.damaged.len() == 1);
    assert!(found.damaged[0].1.contains("most_bytes"), "{found:?}");
}
