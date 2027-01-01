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
    find(rescue, project, crate::test_kit::rescue_bounds())
}

/// A copy in a folder of copies not made yet is given whole, synced, to the safe writing, which
/// makes the folder and syncs it in the one that holds it. The fault: the folder made before it,
/// or made without its sync, a cut of the power could take it away with the copy (request 66).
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
/// and a scene not saved was lost at a crash (request 70).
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
/// person (request 70).
#[test]
fn a_copy_kept_on_a_disk_without_locks_is_offered_with_a_warning() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let copy = copied(&rescue, "unlocked", &project, None);
    let found = find_unkept(&rescue, &project);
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
    let found = find_unkept(&rescue, &project);
    assert!(found.offer.is_none(), "{found:?}");
    assert!(!copy.exists(), "nothing lost, the copy removed");
    assert!(!with_end(&copy, LOCK_AFTER).exists(), "no lock file left");
}

/// A copy restored without its lock, on a disk that keeps none, is never written over: the next
/// copy of its scene has a name of its own. The fault (request 70): two editors that restored the
/// same copy wrote it in turn, and the second writing lost the work of the first.
#[test]
fn a_copy_restored_without_its_lock_is_never_written_over() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let copy = copied(&rescue, "unlocked", &project, None);
    let followed = Rescue {
        folder: Some(rescue.clone()),
        restored: find_unkept(&rescue, &project).offer,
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
    let over = target(&rescue, followed.restored.as_ref(), id);
    assert_eq!(over, own);
}

/// What a search finds on a disk that keeps no lock: said for good, it is never waited for.
fn find_unkept(rescue: &Path, project: &Path) -> Found {
    let mut rest = |_| panic!("no wait for a lock the disk never keeps");
    let bounds = crate::test_kit::rescue_bounds();
    find_by((rescue, project), bounds, &mut no_lock_kept, &mut rest)
}

/// The taking of a lock on a disk that keeps none (`crate::child::refused`): its file made, then
/// refused.
fn no_lock_kept(lock: &Path) -> std::io::Result<Option<std::fs::File>> {
    let made = std::fs::File::create_new(lock);
    assert!(made.is_ok(), "{made:?}");
    let unsupported = std::io::Error::from(std::io::ErrorKind::Unsupported);
    crate::child::refused(lock, true, std::fs::TryLockError::Error(unsupported))
}

/// The system's "no locks available" to the taking of `lock`, its file made if need be
/// (`crate::child::refused`): a disk that keeps locks may answer it for a moment.
#[cfg(unix)]
fn wanting(lock: &Path) -> std::io::Result<Option<std::fs::File>> {
    let made = std::fs::File::create_new(lock).is_ok();
    let want = std::io::Error::from_raw_os_error(t3dd_base::NO_LOCK_ERRORS[0]);
    crate::child::refused(lock, made, std::fs::TryLockError::Error(want))
}

/// The takings of locks on a disk where another editor holds the first, and that has none to give
/// after it ([`wanting`]).
#[cfg(unix)]
fn held_then_wanting() -> impl FnMut(&Path) -> std::io::Result<Option<std::fs::File>> {
    let mut first = true;
    move |lock| {
        if std::mem::take(&mut first) {
            Ok(None)
        } else {
            wanting(lock)
        }
    }
}

/// What a search finds on a disk that keeps locks, but has none to give at its first `wants`
/// takings; the waits it made, never the clock's.
#[cfg(unix)]
fn find_wanting(rescue: &Path, project: &Path, wants: u32) -> (Found, Vec<Duration>) {
    let bounds = crate::test_kit::rescue_bounds();
    let (mut asked, mut waits) = (0, Vec::new());
    let found = find_by(
        (rescue, project),
        bounds,
        &mut |lock| {
            asked += 1;
            if asked <= wants {
                wanting(lock)
            } else {
                crate::child::take_lock_where_kept(lock, bounds.lock_tries)
            }
        },
        &mut |wait| waits.push(wait),
    );
    (found, waits)
}

/// A want of locks that passes is waited for: the copy is offered held, without a warning; held by
/// another editor, it is not offered, and that editor's lock stays. The fault (request 80): the want
/// was taken for a disk without locks, and the copy of another editor was offered.
#[cfg(unix)]
#[test]
fn a_passing_want_of_locks_is_waited_for() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let copy = copied(&rescue, "wanting", &project, None);
    let pause = crate::test_kit::rescue_bounds().lock_pause;
    let (found, waits) = find_wanting(&rescue, &project, 2);
    assert_eq!(waits, [pause; 2], "a wait before each new asking");
    let Some(held) = found.offer else {
        panic!("the copy is offered: {found:?}");
    };
    assert!(held.unlocked.is_none(), "held: {held:?}");

    let (found, _) = find_wanting(&rescue, &project, 2);
    assert!(found.offer.is_none(), "another editor's: {found:?}");
    assert!(found.damaged.is_empty(), "{found:?}");
    assert!(with_end(&copy, LOCK_AFTER).is_file(), "its lock stays");
    assert!(copy.is_file());
}

/// A disk that held another editor's lock keeps locks: a want of locks past its bound is told,
/// never taken for a disk without locks. The fault (request 80): the copy was offered, though
/// another editor could hold it.
#[cfg(unix)]
#[test]
fn a_disk_that_keeps_locks_is_never_taken_for_one_without() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let copies = ["one", "two"].map(|name| copied(&rescue, name, &project, None));
    let found = find_by(
        (&rescue, &project),
        crate::test_kit::rescue_bounds(),
        &mut held_then_wanting(),
        &mut |_| {},
    );
    assert!(found.offer.is_none(), "{found:?}");
    let [(_, why)] = found.damaged.as_slice() else {
        panic!("the want is told: {found:?}");
    };
    assert!(
        why.contains("editor.lock_tries_most") && why.contains("editor.lock_pause_ms"),
        "its bound named: {why}"
    );
    assert!(copies.iter().all(|copy| copy.is_file()), "both kept");
}

/// A want of locks that never passes is a disk without locks: past the bound of its takings the
/// copies are read without their locks, and only the first waits. The files of the locks go with
/// their copies. The fault: a share that answers so held each copy for the whole bound, or left a
/// file for each.
#[cfg(unix)]
#[test]
fn a_want_of_locks_that_stays_is_a_disk_without_locks() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let file = project.join("hall.scene");
    assert!(std::fs::write(&file, TEXT).is_ok());
    let copies = ["one", "two"].map(|name| copied(&rescue, name, &project, Some(&file)));
    let (found, waits) = find_wanting(&rescue, &project, u32::MAX);
    let bounds = crate::test_kit::rescue_bounds();
    assert_eq!(
        waits,
        vec![bounds.lock_pause; bounds.lock_tries as usize - 1]
    );
    assert!(found.damaged.is_empty() && found.not_removed.is_empty());
    for copy in &copies {
        assert!(!copy.exists(), "as saved, removed");
        assert!(!with_end(copy, LOCK_AFTER).exists(), "its lock with it");
    }

    let copy = copied(&rescue, "three", &project, None);
    let (found, _) = find_wanting(&rescue, &project, u32::MAX);
    let Some(offer) = found.offer else {
        panic!("offered without its lock: {found:?}");
    };
    assert!(offer.unlocked.is_some());
    assert_eq!(offer.remove(), Ok(()));
    assert!(!copy.exists() && !with_end(&copy, LOCK_AFTER).exists());
}

/// All the copies of one search share the bound of its waits: a disk that keeps locks and has none to
/// give is not waited for again at each copy. The fault: a launch waited the whole bound for each of
/// its copies, the savings behind it too.
#[cfg(unix)]
#[test]
fn the_waits_of_a_search_are_bounded_for_all_its_copies() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    for name in ["one", "two", "three"] {
        copied(&rescue, name, &project, None);
    }
    let bounds = crate::test_kit::rescue_bounds();
    let mut waits = 0;
    let found = find_by(
        (&rescue, &project),
        bounds,
        &mut held_then_wanting(),
        &mut |_| waits += 1,
    );
    assert_eq!(found.damaged.len(), 2, "both told: {found:?}");
    assert_eq!(waits, bounds.lock_tries - 1);
}

/// A copy damaged and read without its lock is put aside, the file of that lock removed. The fault
/// (request 80): left after "no locks available", it named no copy and stayed for ever.
#[cfg(unix)]
#[test]
fn a_copy_put_aside_leaves_no_file_of_its_lock() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let copy = copied(&rescue, "cut", &project, None);
    assert!(std::fs::write(&copy, "unread").is_ok());
    let (found, _) = find_wanting(&rescue, &project, u32::MAX);
    assert_eq!(found.damaged.len(), 1, "{found:?}");
    assert!(!copy.exists(), "put aside");
    assert!(!with_end(&copy, LOCK_AFTER).exists(), "its lock removed");
}

/// A copy another editor removed while its lock was waited for leaves no file of its lock. The fault
/// (request 80): the lock asked again made that file again, and it stayed for ever.
#[cfg(unix)]
#[test]
fn a_copy_gone_during_the_wait_leaves_no_file_of_its_lock() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let copy = copied(&rescue, "gone", &project, None);
    let found = find_by(
        (&rescue, &project),
        crate::test_kit::rescue_bounds(),
        &mut wanting,
        &mut |_| {
            for gone in [&copy, &with_end(&copy, LOCK_AFTER)] {
                let _ = std::fs::remove_file(gone);
            }
        },
    );
    assert!(
        found.offer.is_none() && found.damaged.is_empty(),
        "{found:?}"
    );
    assert!(!with_end(&copy, LOCK_AFTER).exists(), "its lock removed");
}

/// A copy offered without its lock and written by another editor since is not removed, and that is
/// said; one gone is no error. The fault (request 80): the work the other editor wrote went.
#[test]
fn a_copy_another_editor_wrote_since_is_not_removed() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let copy = copied(&rescue, "unlocked", &project, None);
    let offered = || {
        let found = find_unkept(&rescue, &project);
        match found.offer {
            Some(offer) => offer,
            None => panic!("the copy is offered: {found:?}"),
        }
    };
    let offer = offered();
    let newer = format!("{TEXT}# Of the other editor\n");
    assert_eq!(write(&copy, (&project, None), &newer), Ok(Locking::Held));
    let removed = offer.remove();
    assert!(
        removed
            .as_ref()
            .is_err_and(|why| why.contains("another editor")),
        "{removed:?}"
    );
    assert_eq!(text_of(&copy, u64::MAX), Ok(newer), "its work kept");
    let offer = offered();
    assert!(std::fs::remove_file(&copy).is_ok());
    assert_eq!(offer.remove(), Ok(()), "gone already");
}

/// A copy as saved that the disk does not let go is said with what the search found, for the
/// journal. The fault (request 80): only the stream of errors said it.
#[cfg(unix)]
#[test]
fn a_copy_as_saved_and_not_removed_is_told() {
    use std::os::unix::fs::PermissionsExt;
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let file = project.join("hall.scene");
    assert!(std::fs::write(&file, TEXT).is_ok());
    let copy = copied(&rescue, "saved", &project, Some(&file));
    let allow = |mode| std::fs::set_permissions(&rescue, std::fs::Permissions::from_mode(mode));
    // A folder that lets nothing be removed from it.
    assert!(allow(0o555).is_ok());
    let found = find_by(
        (&rescue, &project),
        crate::test_kit::rescue_bounds(),
        &mut |_| Err(std::io::Error::from(std::io::ErrorKind::Unsupported)),
        &mut |_| {},
    );
    assert!(allow(0o755).is_ok());
    let [why] = found.not_removed.as_slice() else {
        panic!("told: {found:?}");
    };
    assert!(why.contains(&copy.display().to_string()), "{why}");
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
    let over = target(&rescue, followed.restored.as_ref(), id);
    assert_ne!(over, copy, "a copy of its own");
    followed.restored = followed.offered.take();
    let over = target(&rescue, followed.restored.as_ref(), id);
    assert_eq!(over, copy);
    assert!(followed.done(true).is_none(), "not saved yet");
    assert!(followed.done(false).is_some());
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

/// A copy larger than the scenes read says so, and is offered once the setting lets it be read. The
/// faults: it was said damaged; it was put aside, and the work in it never offered again.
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
    let found = find(
        &rescue,
        &project,
        Bounds {
            most_bytes: 0,
            ..crate::test_kit::rescue_bounds()
        },
    );
    assert!(found.offer.is_none() && found.damaged.len() == 1);
    assert!(found.damaged[0].1.contains("most_bytes"), "{found:?}");
    assert!(found_in(&rescue, &project).offer.is_some(), "it stayed");
}

/// A copy is looked for only when the person wants it offered; not wanted, it stays in its folder
/// for the day it is. Fault to see failing: the copy looked for whatever the setting.
#[test]
fn a_copy_not_wanted_is_not_looked_for_and_stays() {
    let folder = HostTestFolder::new(None);
    let (rescue, project) = folders(&folder);
    let copy = copied(&rescue, "kept", &project, None);
    let bounds = crate::test_kit::rescue_bounds();
    let asked = |offered| {
        crate::scene_file::CopyJob::find(offered, (rescue.clone(), project.clone()), bounds)
    };
    assert!(asked(false).is_none());
    assert!(asked(true).is_some());
    assert!(copy.exists());
}
