//! The thread of the files as the window follows it, found gone on a panic: each test plays the
//! real thread, whose first wake panics once released, and says the fault it catches.

use super::*;
use crate::history::Point;
use crate::swarm::{EntityValues, test_id};
use crate::test_kit::{HostTestFolder, until};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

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
        durable: false,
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
                written: Ok(()),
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
    for (name, mut thread) in [("Hall", SceneThread::default()), ("Attic", gone)] {
        let path = folder.project().join(format!("{name}.scene.toml"));
        let (mut host, mut session) = crate::test_kit::opened(0);
        let args = serde_json::json!({ "path": path }).to_string();
        let _answer = host.call_json("editor.scene.save_as", &args);
        assert!(until(|| {
            host.boundary(&mut session);
            !session.editor.scene.save_asked.is_empty()
        }));
        session.editor.scene.open_asked = Some(None);
        let lost = thread.save_at_close(&mut session, || SceneFiles::start(|| {}));
        assert_eq!(lost, Vec::<String>::new());
        assert!(session.editor.scene.open_asked.is_none());
        drop(thread);
        assert!(path.is_file(), "{name}: the saving is lost");
    }
}
