//! The rescue copies in a folder of the test, as the editors of a person share it. Each test says
//! the fault it catches.

use super::*;
use crate::kept_files::tests::{Asked, on_watched};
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
    assert_eq!(write(&copy, (project, file), TEXT), Ok(Locking::Held));
    copy
}

/// What [`find`] finds in `rescue` for `project`, any size of scene read, each lock taken within
/// the default bound of its takings (`editor.lock_tries_most`).
fn found_in(rescue: &Path, project: &Path) -> Found {
    find(rescue, project, (u64::MAX, crate::test_kit::lock_tries()))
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
    let (written, asked) = on_watched(&copy, true, |disk| {
        write_by(&copy, (&project, None), TEXT, disk)
    });
    assert_eq!(written, Ok(Locking::Held));
    assert_eq!(text_of(&copy, u64::MAX).as_deref(), Ok(TEXT));
    let [
        Asked::WrittenLocked {
            synced: true,
            folder_there: false,
            ..
        },
        Asked::EntriesSynced { folder: holder },
        Asked::Renamed { .. },
        Asked::FolderSynced,
    ] = asked.as_slice()
    else {
        panic!("written aside in a folder not there, the folder made synced, renamed: {asked:?}");
    };
    assert_eq!(
        holder, &project,
        "the new folder synced in the one that holds it"
    );
}

/// On a disk that keeps no lock (a network share without its service of locks), a copy is written
/// anyway, without its lock, synced; the writing says it. The fault: the safe writing refused it,
/// and a scene not saved was lost at a crash (issue #70).
#[test]
fn a_copy_is_written_on_a_disk_without_locks() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let copy = rescue.join(format!("unlocked{EXTENSION}"));
    let (written, asked) = on_watched(&copy, false, |disk| {
        write_by(&copy, (&project, None), TEXT, disk)
    });
    assert_eq!(written, Ok(Locking::Unheld));
    assert_eq!(text_of(&copy, u64::MAX).as_deref(), Ok(TEXT));
    assert!(
        asked
            .iter()
            .any(|one| matches!(one, Asked::Written { synced: true, .. })),
        "written beside it without its lock, synced: {asked:?}"
    );
}

/// At the next launch, on a disk that keeps no lock, the copy kept is offered without its lock,
/// with what the system said of it, and its question warns that another editor open may offer the
/// same copy. The fault: the copy was kept and never offered, and the work it held was lost to the
/// person (issue #70).
#[test]
fn a_copy_kept_on_a_disk_without_locks_is_offered_with_a_warning() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let copy = copied(&rescue, "unlocked", &project, None);
    let bounds = (u64::MAX, crate::test_kit::lock_tries());
    let found = find_by(&rescue, &project, bounds, no_lock_kept);
    assert!(found.damaged.is_empty(), "not damaged: {found:?}");
    let Some(offer) = found.offer else {
        panic!("the copy kept is offered: {found:?}");
    };
    assert_eq!(offer.copy, copy);
    assert!(
        offer.unlocked.as_deref().is_some_and(|why| !why.is_empty()),
        "offered without its lock, what the system said kept: {offer:?}"
    );
    let language = crate::labels::Language::English;
    let words = offer.asked_words(language);
    let warning = crate::labels::Label::RescueAskUnlocked.text(language);
    assert!(
        words.starts_with(crate::labels::Label::RescueAskMessage.text(language))
            && words.ends_with(warning),
        "the question says why the copy was kept, then warns: {words}"
    );
    assert!(!with_end(&copy, LOCK_AFTER).exists(), "no lock file left");
    drop(offer);
    assert!(copy.is_file(), "the copy is kept until the person answers");
}

/// A copy held by its lock is asked about without the warning of a disk that keeps no lock. The
/// fault: every copy warned, and the warning said nothing.
#[test]
fn a_copy_held_is_asked_about_without_the_warning() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    copied(&rescue, "held", &project, None);
    let Some(offer) = found_in(&rescue, &project).offer else {
        panic!("the copy is offered");
    };
    assert!(offer.unlocked.is_none(), "held: {offer:?}");
    let language = crate::labels::Language::English;
    assert_eq!(
        offer.asked_words(language),
        crate::labels::Label::RescueAskMessage.text(language)
    );
}

/// On a disk that keeps no lock, a copy that holds what the file of its scene holds is removed, as
/// on a disk that keeps them. The fault: such copies were never read, and stayed without end.
#[test]
fn a_copy_as_saved_goes_on_a_disk_without_locks() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let file = project.join("hall.scene");
    assert!(std::fs::write(&file, TEXT).is_ok());
    let copy = copied(&rescue, "saved", &project, Some(&file));
    let bounds = (u64::MAX, crate::test_kit::lock_tries());
    let found = find_by(&rescue, &project, bounds, no_lock_kept);
    assert!(found.offer.is_none(), "{found:?}");
    assert!(!copy.exists(), "nothing lost, the copy removed");
    assert!(!with_end(&copy, LOCK_AFTER).exists(), "no lock file left");
}

/// A copy restored without its lock, on a disk that keeps none, is never written over: the next
/// copy of its scene has a name of its own. The fault (issue #70): two editors that restored the
/// same copy wrote it in turn, and the second writing lost the work of the first.
#[test]
fn a_copy_restored_without_its_lock_is_never_written_over() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let copy = copied(&rescue, "unlocked", &project, None);
    let bounds = (u64::MAX, crate::test_kit::lock_tries());
    let followed = Rescue {
        folder: Some(rescue.clone()),
        restored: find_by(&rescue, &project, bounds, no_lock_kept).offer,
        ..Rescue::default()
    };
    assert!(
        followed
            .restored
            .as_ref()
            .is_some_and(|offer| offer.unlocked.is_some()),
        "restored without its lock: {followed:?}"
    );
    let id = crate::swarm::test_id(1);
    let own = rescue.join(format!("{id}{EXTENSION}"));
    assert_ne!(own, copy, "a name of its own");
    assert_eq!(followed.target(id), Some(own));
}

/// The taking of a lock on a disk that keeps none (`crate::child::refused`): its file made, then
/// refused.
fn no_lock_kept(lock: &Path, _tries_most: u32) -> std::io::Result<Option<std::fs::File>> {
    let made = std::fs::File::create_new(lock);
    assert!(made.is_ok(), "{made:?}");
    let unsupported = std::io::Error::from(std::io::ErrorKind::Unsupported);
    crate::child::refused(lock, true, std::fs::TryLockError::Error(unsupported))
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
        let found = found_in(&rescue, &project);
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
        assert!(found_in(&rescue, &project).offer.is_none(), "removed");
    }
}

/// A copy offered by an editor is not offered by another, which is offered the next one; let go, it
/// is offered again. The fault: two editors restored the same copy.
#[test]
fn two_editors_are_never_offered_the_same_copy() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    copied(&rescue, "a", &project, None);
    let first = found_in(&rescue, &project).offer;
    assert!(first.is_some());
    assert!(found_in(&rescue, &project).offer.is_none(), "held");
    copied(&rescue, "b", &project, None);
    let second = found_in(&rescue, &project).offer;
    assert!(second.is_some(), "the copy of another scene");
    drop((first, second));
    assert!(found_in(&rescue, &project).offer.is_some(), "let go");
}

/// The copy of another project stays where it is, offered on that project alone. The fault: the
/// scene of a project was restored in another.
#[test]
fn a_copy_is_offered_on_its_own_project_alone() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let other = project.join("Other");
    let copy = copied(&rescue, "a", &other, None);
    assert!(found_in(&rescue, &project).offer.is_none());
    assert!(copy.is_file());
    assert!(found_in(&rescue, &other).offer.is_some());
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
        let found = found_in(&rescue, &project);
        assert!(found.offer.is_none(), "{damaged:?}");
        assert_eq!(found.damaged.len(), 1, "said");
        assert!(!copy.exists() && found.damaged[0].0.is_file(), "kept aside");
        assert!(found_in(&rescue, &project).damaged.is_empty(), "once");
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
        let offer = found_in(&rescue, &project).offer;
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
        offered: found_in(&rescue, &project).offer,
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
    assert!(found_in(&rescue, &project).damaged.is_empty());
    assert!(copy.is_file(), "left to its project");
    assert_eq!(found_in(&rescue, &other).damaged.len(), 1);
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
    assert_eq!(
        write(&copy, (&project, None), &"x".repeat(head)),
        Ok(Locking::Held)
    );
    let found = find(&rescue, &project, (0, crate::test_kit::lock_tries()));
    assert!(found.offer.is_none() && found.damaged.len() == 1);
    assert!(found.damaged[0].1.contains("most_bytes"), "{found:?}");
}
