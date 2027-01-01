//! The thread of the files as the window follows it, found gone on a panic: each test plays the
//! real thread, whose first wake panics once released, and says the fault it catches.

use super::*;
use crate::history::Point;
use crate::kept_files::Locking;
use crate::scene_file::RestoredEnd;
use crate::swarm::{EntityValues, test_id};
use crate::test_kit::{HostTestFolder, until};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

/// An opening of the scene of `path` (none: the example), `forgetting` the changes or not.
fn opening(path: Option<&Path>, forgetting: bool) -> Job {
    Job::Open {
        path: path.map(Path::to_path_buf),
        key: test_id(5),
        most_bytes: u64::MAX,
        boxes: 0,
        rate_hz: 60,
        forgetting,
        project: None,
        rescue: None,
    }
}

/// The saving `id` of the scene of example into `path`.
fn saving(id: u64, path: &Path) -> Job {
    Job::Save {
        id,
        path: path.to_path_buf(),
        values: EntityValues::example(),
        given: Vec::new(),
        point: Point::Empty(0),
        back: None,
        saving: Saving::QUICK,
        key: test_id(6),
        opened_from: None,
        project: None,
    }
}

/// A thread that panics at its first wake, its first answer given, once `released` says so.
fn failing(released: Receiver<()>) -> std::io::Result<SceneFiles> {
    let wakes = AtomicU32::new(0);
    SceneFiles::start(move || {
        if wakes.fetch_add(1, Ordering::SeqCst) == 0 {
            let _ = released.recv();
            panic!("the thread of the test panics");
        }
    })
}

/// A thread that fails ([`failing`]) given `jobs`, and what releases it.
fn given(jobs: Vec<Job>) -> (SceneThread, Sender<()>) {
    let (release, released) = channel();
    let mut thread = SceneThread::default();
    let mut released = Some(released);
    for job in jobs {
        let start = || match released.take() {
            Some(released) => failing(released),
            None => panic!("the thread of the test is started once"),
        };
        assert!(thread.give(job, start).is_ok());
    }
    (thread, release)
}

/// Releases the thread and waits for its end, which nothing has found yet.
fn ended(thread: &SceneThread, release: &Sender<()>) {
    assert!(release.send(()).is_ok());
    assert!(until(|| thread
        .files
        .as_ref()
        .is_some_and(SceneFiles::ended)));
}

/// Releases the thread, and gives it an opening once it ended: it comes back.
fn found_gone(thread: &mut SceneThread, release: &Sender<()>) {
    ended(thread, release);
    let start = || -> std::io::Result<SceneFiles> { panic!("no thread is started") };
    assert!(matches!(
        thread.give(opening(None, false), start),
        Err(NotGiven::Gone(_))
    ));
}

/// The answers until `count` came.
fn answers(thread: &mut SceneThread, count: usize) -> Vec<Answer> {
    let mut came = Vec::new();
    assert!(until(|| {
        while let Some(Ok(answer)) = thread.take() {
            came.push(answer);
        }
        came.len() >= count
    }));
    came
}

/// A scene read, its answer not read yet, as the thread is found gone by the next job: the scene
/// is still given to the window, before the answer of the next thread. The fault: it was dropped,
/// its opening said refused.
#[test]
fn a_scene_read_before_the_thread_is_gone_is_still_opened() {
    let folder = HostTestFolder::new(None);
    let path = folder.project().join("Hall.scene.toml");
    let (mut thread, release) = given(vec![opening(None, false)]);
    found_gone(&mut thread, &release);
    assert!(
        thread
            .give(saving(1, &path), || SceneFiles::start(|| {}))
            .is_ok()
    );
    let came = answers(&mut thread, 2);
    assert!(matches!(
        came.as_slice(),
        [
            Answer::Opened { opened: Ok(_), .. },
            Answer::Saved {
                id: 1,
                written: Ok(None),
                ..
            }
        ]
    ));
}

/// A scene saved under another name, its answer not read yet, as the thread is found gone: the next
/// thread reads the file just written, and what waits for that saving still waits for it. The
/// fault: the next thread read the file the scene had before.
#[test]
fn the_next_thread_reads_the_file_last_written() {
    let folder = HostTestFolder::new(None);
    let before = folder.project().join("Before.scene.toml");
    let path = folder.project().join("Hall.scene.toml");
    let (mut thread, release) = given(vec![saving(1, &path)]);
    assert_eq!(thread.opened_from(Some(&before)), Some(before.clone()));
    found_gone(&mut thread, &release);
    assert_eq!(thread.opened_from(Some(&before)), Some(path.clone()));
    let (mut count, mut last, mut after) = (1, Some((1, ())), Some((1, ())));
    assert!(!thread.forget_lost(&mut count, &mut last, &mut after));
    assert_eq!(count, 1, "its answer is still to be read");
    assert!(last.is_some() && after.is_some());
    assert!(matches!(
        answers(&mut thread, 1).as_slice(),
        [Answer::Saved { id: 1, .. }]
    ));
    assert_eq!(thread.opened_from(Some(&before)), Some(before));
}

/// Two savings held by a thread gone: what waits for them is forgotten and their loss is said; the
/// saving asked since, given to the next thread, keeps what waits for it. The fault: everything
/// that waited was forgotten, the scene left unsaved and open.
#[test]
fn a_thread_gone_forgets_only_the_savings_it_held() {
    let folder = HostTestFolder::new(None);
    let path = folder.project().join("Hall.scene.toml");
    let (mut thread, release) = given(vec![
        opening(None, false),
        saving(1, &path),
        saving(2, &path),
    ]);
    found_gone(&mut thread, &release);
    let (mut count, mut last, mut after) = (2, Some((3, ())), Some((2, ())));
    assert!(thread.forget_lost(&mut count, &mut last, &mut after));
    assert_eq!(count, 0);
    assert!(last.is_some(), "a saving asked after those it held");
    assert!(after.is_none(), "a saving it held");
}

/// An opening held by a thread gone, never answered: the window is told it is refused, with what it
/// was asked, however the end of the thread is found. The fault: nothing was said, and the changes
/// asked to be forgotten stayed in the scene.
#[test]
fn an_opening_lost_with_its_thread_is_answered_refused() {
    let folder = HostTestFolder::new(None);
    let saved = folder.project().join("Hall.scene.toml");
    let asked = folder.project().join("Attic.scene.toml");
    for by_a_job in [true, false] {
        let (mut thread, release) = given(vec![saving(1, &saved), opening(Some(&asked), true)]);
        if by_a_job {
            found_gone(&mut thread, &release);
        } else {
            assert!(release.send(()).is_ok());
            assert!(until(|| thread
                .files
                .as_ref()
                .is_some_and(SceneFiles::ended)));
        }
        assert!(matches!(
            thread.take(),
            Some(Ok(Answer::Saved { id: 1, .. }))
        ));
        if !by_a_job {
            assert!(matches!(thread.take(), Some(Err(()))));
        }
        let Some(Ok(Answer::Opened {
            path,
            forgetting: true,
            rescued: false,
            opened: Err(_),
        })) = thread.take()
        else {
            panic!("the opening lost is refused");
        };
        assert_eq!(path.as_ref(), Some(&asked));
        assert!(thread.take().is_none(), "said once");
    }
}

/// A saving asked by a command the last boundary of the close plays, an opening asked with it: the
/// saving is on the disk once the thread is let go, on a thread never started, and on one that
/// ended on a panic. The fault: the window went with the saving asked and given to no thread.
#[test]
fn a_saving_asked_as_the_editor_closes_is_written() {
    let folder = HostTestFolder::new(None);
    let (gone, release) = given(vec![opening(None, false)]);
    // Not found gone yet: the saving given comes back from it.
    ended(&gone, &release);
    for (name, thread) in [("Hall", SceneThread::default()), ("Attic", gone)] {
        let path = folder.project().join(format!("{name}.scene.toml"));
        let (mut host, mut session) = crate::test_kit::opened(0);
        let args = serde_json::json!({ "path": path }).to_string();
        let _answer = host.call_json("editor.scene.save_as", &args);
        assert!(until(|| {
            host.boundary(&mut session);
            !session.editor.scene.save_asked.is_empty()
        }));
        session.editor.scene.open_asked = Some(None);
        ClosingFiles::begin(&mut session, (thread, Instant::now()), || {
            SceneFiles::start(|| {})
        });
        assert_eq!(ClosingFiles::finish(&mut session), []);
        assert!(session.editor.scene.open_asked.is_none());
        assert!(path.is_file(), "{name}: the saving is lost");
    }
}

/// A path no disk writes: its folder is a file.
fn unwritable(folder: &HostTestFolder) -> PathBuf {
    let file = folder.project().join("a-file");
    assert!(std::fs::write(&file, b"").is_ok());
    file.join("Hall.scene.toml")
}

/// A terminal saves the scene while the editor closes: it is answered once the file is written, or
/// by why it could not be; the refusal is told at the end too. The fault: the terminal was told of
/// a saving asked, and its refusal was read by nobody.
#[test]
fn a_saving_asked_as_the_editor_closes_is_answered_by_what_came_of_it() {
    let folder = HostTestFolder::new(None);
    let written = folder.project().join("Hall.scene.toml");
    let refused = unwritable(&folder);
    let (mut host, mut session) = crate::test_kit::opened(0);
    ClosingFiles::begin(
        &mut session,
        (SceneThread::default(), Instant::now()),
        || SceneFiles::start(|| {}),
    );
    let mut saved = |path: &Path| {
        let args = serde_json::json!({ "path": path }).to_string();
        let mut answer = host.call_json("editor.scene.save_as", &args);
        assert!(until(|| {
            host.boundary(&mut session);
            answer = answer.take().or_else(|| host.answer());
            answer.is_some()
        }));
        let Some(answer) = answer else {
            panic!("the saving is answered");
        };
        answer.error.as_ref().map(|error| error.to_string())
    };
    assert_eq!(saved(&written), None);
    assert!(written.is_file(), "answered before it is written");
    let Some(error) = saved(&refused) else {
        panic!("a saving refused by the disk is answered as done");
    };
    assert!(error.contains("not written"), "{error}");
    assert_eq!(
        session.editor.scene.save_file(),
        Some(written.as_path()),
        "the next saving aims at the file refused"
    );
    assert_eq!(session.editor.scene.file, Some(written), "the last written");
    let told = ClosingFiles::finish(&mut session);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].path, refused);
    assert!(!told[0].why.is_empty(), "why");
}

/// The savings given before a close nothing can hold, one refused by the disk, one lost with its
/// thread: each is told at the end. The fault: the answers of the thread were dropped unread.
#[test]
fn a_saving_given_before_the_close_and_refused_is_told() {
    let folder = HostTestFolder::new(None);
    let path = unwritable(&folder);
    let (_host, mut session) = crate::test_kit::opened(0);
    let mut thread = SceneThread::default();
    assert!(
        thread
            .give(saving(1, &path), || SceneFiles::start(|| {}))
            .is_ok()
    );
    session.editor.scene.saving = 1;
    ClosingFiles::begin(&mut session, (thread, Instant::now()), || {
        SceneFiles::start(|| {})
    });
    let told = ClosingFiles::finish(&mut session);
    assert_eq!(told.len(), 1);
    assert_eq!((told[0].id, &told[0].path), (1, &path));
    assert!(!told[0].why.is_empty(), "why");
    let (gone, release) = given(vec![opening(None, false), saving(1, &path)]);
    ended(&gone, &release);
    session.editor.scene.saving = 1;
    ClosingFiles::begin(&mut session, (gone, Instant::now()), || {
        SceneFiles::start(|| {})
    });
    let told = ClosingFiles::finish(&mut session);
    assert_eq!(told.len(), 1, "a saving lost with its thread");
    assert_eq!(session.editor.scene.saving, 0);
}

/// The window asked to close waits for the saving not answered: refused, it stays open with its
/// changes; written, it closes; the scene changed meanwhile, it asks first, unless its call forgets
/// the changes. The fault: the editor closed at once, and the refusal was lost with the changes.
#[test]
fn a_close_waits_for_the_savings_and_a_refusal_keeps_the_editor_open() {
    use crate::closing::{CloseCall, CloseStep};
    let by = t3dd_command::InvocationId::NONE;
    let (forgets, unwaited) = (None, false);
    let asked = Some(CloseCall {
        by,
        forgets,
        unwaited,
    });
    let (mut host, mut session) = crate::test_kit::opened(0);
    let editor = &mut session.editor;
    assert_eq!(editor.close_step(), CloseStep::Stay, "not asked");
    editor.close = asked;
    editor.scene.saving = 1;
    assert_eq!(editor.close_step(), CloseStep::Stay, "a saving waits");
    editor.scene.saving = 0;
    editor.save_refused();
    assert_eq!(editor.close_step(), CloseStep::Stay, "a saving refused");
    editor.close = asked;
    assert_eq!(editor.close_step(), CloseStep::Exit, "every saving written");
    let _answer = host.call_json("editor.entity.create", "{}");
    assert!(until(|| {
        host.boundary(&mut session);
        session.editor.history.unsaved()
    }));
    let editor = &mut session.editor;
    assert_eq!(editor.close_step(), CloseStep::Ask, "changed meanwhile");
    assert_eq!(editor.close_step(), CloseStep::Stay, "asked once");
    editor.close = Some(CloseCall {
        by,
        forgets: Some(editor.history.point()),
        unwaited: true,
    });
    editor.scene.saving = 1;
    assert_eq!(
        editor.close_step(),
        CloseStep::Exit,
        "its changes forgotten"
    );
    // The person goes on working while the disk is waited for.
    let forgotten = session.editor.history.point();
    let _answer = host.call_json("editor.entity.create", "{}");
    assert!(until(|| {
        host.boundary(&mut session);
        session.editor.history.point() != forgotten
    }));
    assert_eq!(
        session.editor.close_step(),
        CloseStep::Ask,
        "a change made since the call is not one it forgets, a saving waited for or not"
    );
}

/// The person closes without waiting for a disk that answers no more: the editor closes, and every
/// saving not written is told. The fault: no way to close but to kill the editor.
#[test]
fn a_close_that_waits_for_none_ends_and_tells_what_is_not_written() {
    let folder = HostTestFolder::new(None);
    let path = folder.project().join("Hall.scene.toml");
    // Held in the opening, the saving behind it, as by a disk.
    let other = folder.project().join("Attic.scene.toml");
    let (held, release) = given(vec![
        opening(None, false),
        saving(0, &other),
        saving(2, &path),
    ]);
    let (_host, mut session) = crate::test_kit::opened(0);
    session.editor.scene.saving = 2;
    session.editor.scene.save_asked.push(SaveAsk {
        id: 1,
        path: path.clone(),
        values: Vec::new(),
        given: Vec::new(),
        point: Point::Empty(0),
        back: None,
    });
    session.editor.close = Some(crate::closing::CloseCall {
        by: t3dd_command::InvocationId::NONE,
        forgets: None,
        unwaited: true,
    });
    // Released in the end, so that a close that waits fails the test and never hangs it.
    let (closed, wait) = channel::<()>();
    let releaser = std::thread::spawn(move || {
        let waited = wait.recv_timeout(std::time::Duration::from_secs(2));
        let _ = release.send(());
        waited
    });
    ClosingFiles::begin(&mut session, (held, Instant::now()), || {
        panic!("no thread is started")
    });
    let told = ClosingFiles::finish(&mut session);
    drop(closed);
    assert!(
        matches!(releaser.join(), Ok(Err(RecvTimeoutError::Disconnected))),
        "the close waited for the thread"
    );
    let named = told.iter().map(|refused| (refused.id, &refused.path));
    let each = [(1, &path), (0, &other), (2, &path)];
    assert!(named.eq(each), "each by its number and its file: {told:?}");
    assert!(
        told.iter().all(|refused| refused.why == UNWAITED),
        "{told:?}"
    );
    assert!(!session.editor.scene.writing());
}

/// A saving lost with its thread as the editor closes: its caller is told. The fault: it was
/// answered as written.
#[test]
fn a_saving_lost_with_its_thread_at_the_close_is_told_to_its_caller() {
    let folder = HostTestFolder::new(None);
    let path = folder.project().join("Hall.scene.toml");
    let (gone, release) = given(vec![opening(None, false), saving(7, &path)]);
    ended(&gone, &release);
    let (_host, mut session) = crate::test_kit::opened(0);
    session.editor.scene.saving = 1;
    session.editor.scene.last_save = Some((7, path.clone()));
    ClosingFiles::begin(&mut session, (gone, Instant::now()), || {
        SceneFiles::start(|| {})
    });
    assert!(ClosingFiles::write_now(&mut session, 7).is_some());
    let told = ClosingFiles::finish(&mut session);
    assert_eq!(told.len(), 1, "said once");
    assert_eq!(told[0].path, path);
}

/// A scene read and never shown, its world refused: the next saving of the scene shown keeps what
/// its own file holds. The fault: the thread kept the document of the other scene, and wrote it
/// over the file of the one shown.
#[test]
fn a_scene_never_shown_is_not_written_over_the_one_shown() {
    let folder = HostTestFolder::new(None);
    let (mut _host, mut session) = crate::test_kit::opened(0);
    let start = || SceneFiles::start(|| {});
    let mut thread = SceneThread::default();
    let [hall, attic] = ["Hall", "Attic"].map(|name| {
        let path = folder.project().join(format!("{name}.scene.toml"));
        assert!(thread.give(saving(1, &path), start).is_ok());
        assert_eq!(answers(&mut thread, 1).len(), 1);
        let text = crate::test_kit::text_of(&path);
        assert!(std::fs::write(&path, format!("{text}\n# Of the {name}\n")).is_ok());
        path
    });
    let rate = crate::test_kit::TEST_RATE_HZ;
    for (path, shown) in [(&hall, true), (&attic, false)] {
        assert!(thread.give(opening(Some(path), false), start).is_ok());
        let Some(Answer::Opened {
            opened: Ok(mut opened),
            ..
        }) = answers(&mut thread, 1).pop()
        else {
            panic!("the scene is read");
        };
        if !shown {
            opened.swarm.leave_step_open();
        }
        let path = Some(path.clone());
        let taken = crate::world_swap::scene_opened(&mut session, &mut thread, path, *opened, rate);
        assert_eq!(taken.is_ok(), shown);
    }
    let mut values = Vec::new();
    assert!(session.swarm.still_values(&mut values).is_ok());
    let ask = SaveAsk {
        id: 2,
        path: hall.clone(),
        values,
        given: Vec::new(),
        point: session.editor.history.point(),
        back: None,
    };
    let job = thread.save_job(&mut session, ask);
    assert!(thread.give(job, start).is_ok());
    assert!(matches!(
        answers(&mut thread, 1).pop(),
        Some(Answer::Saved {
            written: Ok(None),
            ..
        })
    ));
    let text = crate::test_kit::text_of(&hall);
    assert!(text.contains("# Of the Hall"), "{text}");
    assert!(!text.contains("# Of the Attic"), "{text}");
}

/// A scene read and never shown while a saving given is not answered: the window waits for nothing,
/// and reads the answer of that saving still. The fault: the thread was let go, waited for on the
/// thread of the window, and its answers lost, the editor waiting for them for ever.
#[test]
fn a_document_forgotten_keeps_the_savings_and_their_answers() {
    let folder = HostTestFolder::new(None);
    let path = folder.project().join("Hall.scene.toml");
    // Held after the opening, the saving behind it, as by a disk.
    let (release, released) = channel::<()>();
    let held = AtomicU32::new(0);
    let start = move || {
        SceneFiles::start(move || {
            if held.fetch_add(1, Ordering::SeqCst) == 0 {
                let _ = released.recv_timeout(std::time::Duration::from_secs(2));
            }
        })
    };
    let mut thread = SceneThread::default();
    assert!(thread.give(opening(None, false), start).is_ok());
    let never = || -> std::io::Result<SceneFiles> { panic!("no thread is started") };
    assert!(thread.give(saving(1, &path), never).is_ok());
    thread.forget_document();
    assert!(release.send(()).is_ok(), "the window waited for the thread");
    assert!(matches!(
        answers(&mut thread, 2).as_slice(),
        [
            Answer::Opened { .. },
            Answer::Saved {
                id: 1,
                written: Ok(None),
                ..
            }
        ]
    ));
    assert!(thread.given.is_empty());
}

/// A disk that answers no more as the editor closes: past the longest wait it ends, each saving not
/// finished told, the file left as it was. The fault: the close joined the thread, for ever.
#[test]
fn a_close_ends_past_the_longest_wait_for_the_disk() {
    let folder = HostTestFolder::new(None);
    let path = folder.project().join("Hall.scene.toml");
    assert!(std::fs::write(&path, "as it was").is_ok());
    // Held in the opening, the saving behind it, as by a disk.
    let (held, release) = given(vec![opening(None, false), saving(1, &path)]);
    let (_turn, _host, mut session, mut link) = crate::test_kit::opened_on_host(0);
    let most = crate::settings::SceneFileSettings::CLOSE_WAIT_MOST_MS_NAME;
    let mut set = |name, words| {
        let set = crate::test_kit::write_setting(&mut session, &mut link, name, Some(words));
        assert_eq!(set, Ok(()), "{name}");
    };
    set(most, "50");
    set(
        crate::settings::SceneFileSettings::RESCUE_WAIT_MOST_MS_NAME,
        "10",
    );
    session.editor.scene.saving = 1;
    // Released in the end, so that a close that waits for ever fails the test and never hangs it.
    let (closed, wait) = channel::<()>();
    let releaser = std::thread::spawn(move || {
        let waited = wait.recv_timeout(Duration::from_secs(10));
        let _ = release.send(());
        waited
    });
    let limits = ClosingFiles::begin(&mut session, (held, Instant::now()), || {
        panic!("no thread is started")
    });
    let told = ClosingFiles::finish(&mut session);
    assert!(
        limits.savings.is_some_and(|until| Instant::now() >= until),
        "the disk is given its time"
    );
    assert_eq!(crate::test_kit::text_of(&path), "as it was");
    drop(closed);
    assert!(
        matches!(releaser.join(), Ok(Err(RecvTimeoutError::Disconnected))),
        "the close waited for the thread"
    );
    assert_eq!(told.len(), 1);
    assert_eq!((told[0].id, told[0].why.as_str()), (1, TOO_LONG));
}

/// A session on the project of `folder`, its rescue copies beside it, the scene changed.
fn changed_in(folder: &HostTestFolder) -> Session {
    changed(folder).1
}

/// [`changed_in`], with the registry of its commands.
fn changed(folder: &HostTestFolder) -> (crate::session::Host, Session) {
    changed_on(folder, crate::test_kit::opened(0))
}

/// [`changed`], on the session and the registry `opened`.
fn changed_on(
    folder: &HostTestFolder,
    (mut host, mut session): (crate::session::Host, Session),
) -> (crate::session::Host, Session) {
    session.editor.scene.in_project(folder.project());
    session.editor.rescue.folder = Some(folder.project().join("rescue"));
    let _answer = host.call_json("editor.entity.create", "{}");
    assert!(until(|| {
        host.boundary(&mut session);
        session.editor.history.unsaved()
    }));
    (host, session)
}

/// The time a test leaves to the disk.
fn later() -> Instant {
    Instant::now() + Duration::from_secs(60)
}

/// The rescue copies of `session` ended at once, `failed` or not, no saving refused.
fn end_rescue(
    session: &mut Session,
    failed: bool,
    start: impl FnOnce() -> std::io::Result<SceneFiles>,
    until: Instant,
) -> Option<RescueEnd> {
    let ended = begin_rescue(session, (failed, &[]), start).end(until);
    ended.into_iter().next()
}

/// The copy found of a scene of `session` restored, as read on a disk that keeps no lock.
fn restore_unlocked(session: &mut Session) {
    let Some(mut restored) = found(session) else {
        panic!("the copy is found");
    };
    let unsupported = std::io::Error::from(std::io::ErrorKind::Unsupported);
    restored.unlocked = Some(unsupported.to_string());
    session.editor.rescue.restored = Some(restored);
}

/// The copy found of a scene of `session`, held.
fn found(session: &Session) -> Option<crate::rescue::Offer> {
    let folder = session.editor.rescue.folder.as_deref()?;
    crate::rescue::find(
        folder,
        &session.editor.scene.project,
        crate::test_kit::rescue_bounds(),
    )
    .offer
}

/// The editor fails with changes not saved in the project shown and in one of a tab not shown: each has
/// a copy of its own, which names its project. Quit by its person, who agreed to lose them, that of
/// the tab writes none. Fault posed: the scene shown alone kept → the changes of the tab lost.
#[test]
fn an_editor_that_fails_keeps_the_changes_of_each_tab_in_a_copy() {
    for failed in [true, false] {
        let folder = HostTestFolder::new(None);
        let mut session = changed_in(&folder);
        let first = session.editor.scene.project.clone();
        let next = folder.project().join("Next");
        session
            .editor
            .change
            .serves(first.display().to_string(), false);
        session.editor.tabs.asked(true, false);
        let came = crate::tabs::change_to(&mut session, &next, 60);
        assert_eq!(came, Ok(true));
        session.editor.history.mark_unsaved();
        let start = || SceneFiles::start(|| {});
        let ended = begin_rescue(&mut session, (failed, &[]), start).end(later());
        let written = ended
            .iter()
            .filter(|end| matches!(end, RescueEnd::Written(rescued) if rescued.written.is_ok()));
        assert_eq!(written.count(), if failed { 2 } else { 0 }, "{ended:?}");
        for project in [&first, &next] {
            session.editor.scene.in_project(project.clone());
            assert_eq!(found(&session).is_some(), failed, "{}", project.display());
        }
    }
}

/// The editor fails with changes not saved: their copy is written, the file left as it was, what
/// the editor does not show kept; opened from its copy, the scene has its changes. The fault: the
/// changes went with the display.
#[test]
fn an_editor_that_fails_keeps_its_changes_in_a_rescue_copy() {
    let folder = HostTestFolder::new(None);
    let hall = folder.project().join("Hall.scene.toml");
    let mut thread = SceneThread::default();
    let start = || SceneFiles::start(|| {});
    assert!(thread.give(saving(1, &hall), start).is_ok());
    assert_eq!(answers(&mut thread, 1).len(), 1);
    let saved = format!("{}\n# Of the hall\n", crate::test_kit::text_of(&hall));
    assert!(std::fs::write(&hall, &saved).is_ok());

    let mut session = changed_in(&folder);
    session.editor.scene.shows(Some(hall.clone()));
    let Some(RescueEnd::Written(rescued)) = end_rescue(&mut session, true, start, later()) else {
        panic!("a copy is written");
    };
    assert_eq!(
        (rescued.written, rescued.partial),
        (Ok(Locking::Held), None)
    );
    assert_eq!(crate::test_kit::text_of(&hall), saved, "the file is left");
    let Some(offer) = found(&session) else {
        panic!("the copy is offered");
    };
    assert_eq!(
        (&offer.copy, offer.file.as_ref()),
        (&rescued.copy, Some(&hall))
    );
    assert!(!offer.changed);
    let text = crate::rescue::text_of(&offer.copy, u64::MAX);
    assert!(text.is_ok_and(|text| text.contains("# Of the hall")));

    let mut restoring = opening(Some(&hall), false);
    if let Job::Open { rescue, .. } = &mut restoring {
        *rescue = Some(offer.copy.clone());
    }
    assert!(thread.give(restoring, start).is_ok());
    let Some(Answer::Opened {
        path,
        rescued: true,
        opened: Ok(mut opened),
        ..
    }) = answers(&mut thread, 1).pop()
    else {
        panic!("the copy is opened");
    };
    assert_eq!(path, Some(hall), "its file stays the scene's");
    let (mut restored, mut shown) = (Vec::new(), Vec::new());
    assert!(opened.swarm.still_values(&mut restored).is_ok());
    assert!(session.swarm.still_values(&mut shown).is_ok());
    assert_eq!(restored.len(), shown.len(), "with its changes");
}

/// The file of the scene gone, or never saved: the copy is written all the same, and says what it
/// lacks. The fault: no copy without its file.
#[test]
fn a_rescue_copy_is_written_without_the_file_of_its_scene() {
    let folder = HostTestFolder::new(None);
    let start = || SceneFiles::start(|| {});
    for file in [None, Some(folder.project().join("Gone.scene.toml"))] {
        let mut session = changed_in(&folder);
        session.editor.scene.shows(file.clone());
        let Some(RescueEnd::Written(rescued)) = end_rescue(&mut session, true, start, later())
        else {
            panic!("a copy is written");
        };
        assert_eq!(rescued.written, Ok(Locking::Held));
        assert_eq!(rescued.partial.is_some(), file.is_some(), "said");
        assert!(found(&session).is_some_and(|offer| offer.remove().is_ok()));
    }
}

/// The copy that cannot be written, or whose disk answers no more, is told and never holds the
/// close. The fault: the close waited for ever, or said nothing.
#[test]
fn a_rescue_copy_not_written_is_told() {
    let folder = HostTestFolder::new(None);
    let mut session = changed_in(&folder);
    let (release, released) = channel();
    // Held after another job, as by a disk.
    let silent = || {
        let files = failing(released)?;
        assert!(files.give(opening(None, false)).is_ok());
        Ok(files)
    };
    let ended = end_rescue(&mut session, true, silent, Instant::now());
    assert!(matches!(ended, Some(RescueEnd::Unanswered(_))), "{ended:?}");
    drop(release);
    let file = folder.project().join("a-file");
    assert!(std::fs::write(&file, b"").is_ok());
    session.editor.rescue.folder = Some(file);
    let ended = end_rescue(&mut session, true, || SceneFiles::start(|| {}), later());
    let Some(RescueEnd::Written(rescued)) = ended else {
        panic!("its refusal is told");
    };
    assert!(rescued.written.is_err());
}

/// The copy a scene was restored from goes once the scene is saved, or its changes forgotten by the
/// person; it stays when a close forgets nothing, and a second failure writes over it. The fault:
/// changes restored were lost by the close, or offered again once saved.
#[test]
fn a_restored_copy_goes_only_when_nothing_is_left_to_lose() {
    let folder = HostTestFolder::new(None);
    let start = || SceneFiles::start(|| {});
    let mut session = changed_in(&folder);
    assert!(
        end_rescue(&mut session, false, start, later()).is_none(),
        "no failure"
    );
    let Some(RescueEnd::Written(first)) = end_rescue(&mut session, true, start, later()) else {
        panic!("a copy is written");
    };
    session.editor.rescue.restored = found(&session);
    assert!(end_rescue(&mut session, false, start, later()).is_none());
    assert!(first.copy.is_file(), "not saved: kept");
    session.editor.rescue.restored = found(&session);
    let Some(RescueEnd::Written(second)) = end_rescue(&mut session, true, start, later()) else {
        panic!("a copy is written");
    };
    assert_eq!(second.copy, first.copy, "one copy a scene");
    assert_eq!((second.written, second.partial), (Ok(Locking::Held), None));
    let point = session.editor.history.point();
    let mut close = crate::closing::CloseCall {
        by: t3dd_command::InvocationId::NONE,
        forgets: Some(point),
        unwaited: true,
    };
    session.editor.close = Some(close);
    session.editor.rescue.restored = found(&session);
    assert!(end_rescue(&mut session, false, start, later()).is_none());
    assert!(
        first.copy.is_file(),
        "left to a disk that may not write: kept"
    );
    close.unwaited = false;
    session.editor.close = Some(close);
    session.editor.rescue.restored = found(&session);
    let ended = end_rescue(&mut session, false, start, later());
    assert!(
        matches!(ended, Some(RescueEnd::Removed(Ok(())))),
        "{ended:?}"
    );
    assert!(!first.copy.exists());
}

/// A second failure after a copy restored without its lock, on a disk that keeps none, writes a
/// copy of its own, then removes the one restored: it holds all that one held. The fault (issue
/// request 70): the copy restored stayed, and was offered again later with older work.
#[test]
fn a_copy_restored_without_its_lock_goes_once_a_new_one_is_written() {
    let folder = HostTestFolder::new(None);
    let start = || SceneFiles::start(|| {});
    let mut session = changed_in(&folder);
    let Some(RescueEnd::Written(first)) = end_rescue(&mut session, true, start, later()) else {
        panic!("a copy is written");
    };
    restore_unlocked(&mut session);
    let Some(RescueEnd::Written(second)) = end_rescue(&mut session, true, start, later()) else {
        panic!("a copy is written");
    };
    assert_ne!(second.copy, first.copy, "a copy of its own");
    assert_eq!((second.written, second.partial), (Ok(Locking::Held), None));
    assert!(second.copy.is_file(), "the new copy kept");
    assert!(!first.copy.exists(), "the copy restored gone");
}

/// A copy restored that is gone at a failure (another editor that restored it too removed it, on a
/// disk that keeps no lock): the new copy is made from the file of the scene, whole, with what the
/// editor does not show. The fault (request 70): it was made of what the editor shows alone.
#[test]
fn a_copy_restored_and_gone_is_made_again_from_the_file_of_its_scene() {
    let folder = HostTestFolder::new(None);
    let hall = folder.project().join("Hall.scene.toml");
    let mut thread = SceneThread::default();
    let start = || SceneFiles::start(|| {});
    assert!(thread.give(saving(1, &hall), start).is_ok());
    assert_eq!(answers(&mut thread, 1).len(), 1);
    let saved = format!("{}\n# Of the hall\n", crate::test_kit::text_of(&hall));
    assert!(std::fs::write(&hall, &saved).is_ok());
    let mut session = changed_in(&folder);
    session.editor.scene.shows(Some(hall.clone()));
    let Some(RescueEnd::Written(first)) = end_rescue(&mut session, true, start, later()) else {
        panic!("a copy is written");
    };
    restore_unlocked(&mut session);
    assert!(std::fs::remove_file(&first.copy).is_ok());
    let Some(RescueEnd::Written(second)) = end_rescue(&mut session, true, start, later()) else {
        panic!("a copy is written");
    };
    assert_eq!((second.written, second.partial), (Ok(Locking::Held), None));
    assert_eq!(second.restored, None, "one gone has done its work");
    let text = crate::rescue::text_of(&second.copy, u64::MAX);
    assert!(
        text.is_ok_and(|text| text.contains("# Of the hall")),
        "what the editor does not show kept"
    );
}

/// A copy restored without its lock that another editor wrote since stays, and the end of the
/// copies says so, for the journal. The fault (request 80): the work the other editor wrote was
/// removed, or a removal that failed was said on the stream of errors alone.
#[test]
fn a_copy_restored_that_another_editor_wrote_since_stays_and_is_told() {
    let folder = HostTestFolder::new(None);
    let start = || SceneFiles::start(|| {});
    let mut session = changed_in(&folder);
    let Some(RescueEnd::Written(first)) = end_rescue(&mut session, true, start, later()) else {
        panic!("a copy is written");
    };
    restore_unlocked(&mut session);
    let scene = crate::rescue::text_of(&first.copy, u64::MAX).unwrap_or_default();
    let project = folder.project();
    let newer = format!("{scene}# Theirs\n");
    assert!(crate::rescue::write(&first.copy, (&project, None), &newer).is_ok());
    let Some(RescueEnd::Written(second)) = end_rescue(&mut session, true, start, later()) else {
        panic!("a copy is written");
    };
    assert_eq!(second.written, Ok(Locking::Held));
    assert!(
        matches!(&second.restored, Some(RestoredEnd::NotRemoved(why)) if why.contains("another editor")),
        "{second:?}"
    );
    assert_eq!(crate::rescue::text_of(&first.copy, u64::MAX), Ok(newer));
}

/// A copy restored that is still there and does not read at a failure is told with why, the new
/// copy made from the file of the scene, and it stays. The fault (request 80): the new copy was said
/// whole, and nothing said why it was not made from the one restored.
#[test]
fn a_copy_restored_that_does_not_read_is_told_with_why() {
    let folder = HostTestFolder::new(None);
    let hall = folder.project().join("Hall.scene.toml");
    let mut thread = SceneThread::default();
    let start = || SceneFiles::start(|| {});
    assert!(thread.give(saving(1, &hall), start).is_ok());
    assert_eq!(answers(&mut thread, 1).len(), 1);
    let mut session = changed_in(&folder);
    session.editor.scene.shows(Some(hall));
    let Some(RescueEnd::Written(first)) = end_rescue(&mut session, true, start, later()) else {
        panic!("a copy is written");
    };
    restore_unlocked(&mut session);
    assert!(std::fs::write(&first.copy, "unread").is_ok());
    let Some(RescueEnd::Written(second)) = end_rescue(&mut session, true, start, later()) else {
        panic!("a copy is written");
    };
    assert_eq!((second.written, second.partial), (Ok(Locking::Held), None));
    let Some(RestoredEnd::Unread(why)) = second.restored else {
        panic!("told: {:?}", second.restored);
    };
    assert!(why.contains(&first.copy.display().to_string()), "{why}");
    assert!(first.copy.is_file(), "it stays");
}

/// A close that leaves a saving to a silent disk, at its limit or asked without waiting, keeps the
/// scene in a rescue copy: offered while the saving is not finished, and never once it is, though
/// the file then holds an identity of its own. The fault: the scene was in no file; or a scene
/// saved was offered again.
#[test]
fn a_saving_left_to_the_disk_is_kept_in_a_rescue_copy_until_it_finishes() {
    for limit in [false, true] {
        let folder = HostTestFolder::new(None);
        let path = folder.project().join("Hall.scene.toml");
        let (_turn, host, mut session, mut link) = crate::test_kit::opened_on_host(0);
        for name in [
            crate::settings::SceneFileSettings::CLOSE_WAIT_MOST_MS_NAME,
            crate::settings::SceneFileSettings::RESCUE_WAIT_MOST_MS_NAME,
        ] {
            let set = crate::test_kit::write_setting(&mut session, &mut link, name, Some("0"));
            assert_eq!(set, Ok(()), "{name}");
        }
        let (mut host, mut session) = changed_on(&folder, (host, session));
        let args = serde_json::json!({ "path": path }).to_string();
        let _answer = host.call_json("editor.scene.save_as", &args);
        assert!(until(|| {
            host.boundary(&mut session);
            !session.editor.scene.save_asked.is_empty()
        }));
        // Held after another job, as by a disk, then released: the saving is written late.
        let (release, released) = channel::<()>();
        let (hold, held) = channel();
        let silent = move || {
            let released = Mutex::new(Some(released));
            SceneFiles::start(move || {
                let first = released.lock().ok().and_then(|mut held| held.take());
                if let Some(released) = first {
                    let _ = hold.send(());
                    let _ = released.recv();
                }
            })
        };
        let mut thread = SceneThread::default();
        assert!(thread.give(opening(None, false), silent).is_ok());
        // Held before the close begins, which gives up an opening not begun.
        assert!(held.recv_timeout(Duration::from_secs(60)).is_ok(), "held");
        let Some(ask) = session.editor.scene.save_asked.pop() else {
            panic!("a saving is asked");
        };
        let job = thread.save_job(&mut session, ask);
        let none = || -> std::io::Result<SceneFiles> { panic!("no thread is started") };
        assert!(thread.give(job, none).is_ok());
        session.editor.scene.saving = 1;
        session.editor.close = (!limit).then(|| crate::closing::CloseCall {
            by: t3dd_command::InvocationId::NONE,
            forgets: Some(session.editor.history.point()),
            unwaited: true,
        });
        let _limits = ClosingFiles::begin(&mut session, (thread, Instant::now()), none);
        let refused = ClosingFiles::finish(&mut session);
        assert!(refused.len() == 1 && refused[0].unfinished, "{refused:?}");
        let begun = begin_rescue(&mut session, (false, &refused), || SceneFiles::start(|| {}));
        let Some(RescueEnd::Written(rescued)) = begun.end(later()).into_iter().next() else {
            panic!("the copy is answered");
        };
        assert_eq!(
            (rescued.written, rescued.partial),
            (Ok(Locking::Held), None)
        );
        let offered = found(&session).map(|offer| offer.file.clone());
        assert_eq!(
            offered,
            Some(Some(path.clone())),
            "offered: the file was never written"
        );
        assert!(release.send(()).is_ok());
        assert!(until(|| path.is_file()), "the disk writes it late");
        assert!(
            found(&session).is_none(),
            "saved after all: nothing to restore"
        );
        assert!(!rescued.copy.exists());
    }
}
