//! The thread of the files as the window follows it, found gone on a panic: each test plays the
//! real thread, whose first wake panics once released, and says the fault it catches.

use super::*;
use crate::history::Point;
use crate::swarm::{EntityValues, test_id};
use crate::test_kit::{HostTestFolder, until};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

/// An opening of the scene of example.
fn opening() -> Job {
    Job::Open {
        path: None,
        key: test_id(5),
        most_bytes: u64::MAX,
        boxes: 0,
        rate_hz: 60,
        forgetting: false,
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

/// Releases the thread, and gives it openings until one comes back from it gone.
fn found_gone(thread: &mut SceneThread, release: &Sender<()>) {
    assert!(release.send(()).is_ok());
    assert!(
        until(|| {
            let start = || -> std::io::Result<SceneFiles> { panic!("no thread is started") };
            matches!(thread.give(opening(), start), Err(NotGiven::Gone(_)))
        }),
        "the thread is found gone"
    );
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
    let (mut thread, release) = given(vec![opening()]);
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
    let (mut thread, release) = given(vec![opening(), saving(1, &path), saving(2, &path)]);
    found_gone(&mut thread, &release);
    let (mut count, mut last, mut after) = (2, Some((3, ())), Some((2, ())));
    assert!(thread.forget_lost(&mut count, &mut last, &mut after));
    assert_eq!(count, 0);
    assert!(last.is_some(), "a saving asked after those it held");
    assert!(after.is_none(), "a saving it held");
}
