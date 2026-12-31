//! The file of the journal served by a thread of its own (`serve_file`): a disk that holds the
//! write never holds a drain, which the thread of the loop plays itself without a worker of
//! service. A program of its own: the thread of the file is one for the process, and would take the
//! file of the other tests.

#![cfg(unix)]

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::time::Duration;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{TEST_WAIT_LIMIT, TestFolder, until_within};
use t3dd_journal::{
    drain, file_has_thread, journal, newest_sequence, serve_file, set_journal_file,
    wake_file_thread,
};

/// Held by each test: the thread of the file is one for the process.
static ALONE: Mutex<()> = Mutex::new(());

/// A pipe in `folder`: its opening for writing lasts until a reader comes.
fn pipe(folder: &TestFolder) -> std::io::Result<PathBuf> {
    let path = folder.path().join("journal.pipe");
    let made = std::process::Command::new("mkfifo").arg(&path).status()?;
    assert!(made.success(), "the pipe is made");
    Ok(path)
}

/// Whether `met` comes true within the time of a test.
fn comes(met: &mut dyn FnMut() -> bool) -> bool {
    until_within(TEST_WAIT_LIMIT, Duration::from_millis(1), met)
}

/// Writes each of `texts` in the journal and drains it, on another thread, not awaited when it is
/// held: the newest record then.
fn drained(texts: Vec<String>) -> u64 {
    let (done, drained) = channel();
    let _drains = std::thread::spawn(move || {
        for text in texts {
            journal!(warn, "test.file.thread", "{}", text);
            drain();
        }
        let _sent = done.send(newest_sequence());
    });
    drained
        .recv_timeout(TEST_WAIT_LIMIT)
        .unwrap_or_else(|_| panic!("a drain waited for the file"))
}

/// The file is a pipe nobody reads: its opening for writing lasts until a reader comes, as a disk
/// that hangs. The drains go on meanwhile, on another thread, and store their records; once a reader
/// comes, the file gives every one of them. Asked to end, the thread gives the file back: the next
/// drain writes it. Fault seen failing: a drain that writes the file whoever serves it, which never
/// returns.
#[test]
fn a_disk_that_hangs_never_holds_a_drain() -> std::io::Result<()> {
    let _alone = ALONE.locked();
    let folder = TestFolder::new("t3dd-journal-file-thread");
    let path = pipe(&folder)?;
    t3dd_journal::make_history();

    static STOP: AtomicBool = AtomicBool::new(false);
    let server = std::thread::spawn(|| serve_file(&|| STOP.load(Ordering::Acquire)));
    assert!(comes(&mut file_has_thread));
    assert!(!serve_file(&|| true), "one thread serves the file");
    set_journal_file(Some(&path));

    let stored = drained((0..3).map(|value| format!("held {value}")).collect());
    assert!(stored >= 3, "{stored} records stored");

    let mut lines = BufReader::new(std::fs::File::open(&path)?).lines();
    let mut next = |text: &str| {
        let line = lines.next().unwrap_or_else(|| panic!("no line for {text}"));
        assert!(
            line.as_ref().is_ok_and(|line| line.contains(text)),
            "{line:?}"
        );
    };
    for value in 0..3 {
        next(&format!("held {value}"));
    }

    STOP.store(true, Ordering::Release);
    assert!(wake_file_thread());
    assert!(server.join().is_ok_and(|served| served));
    assert!(!file_has_thread());
    journal!(warn, "test.file.thread", "written by the drain");
    drain();
    next("written by the drain");
    set_journal_file(None);
    drain();
    assert!(lines.next().is_none(), "the file is closed");
    Ok(())
}

/// The disk hangs on the last write of the thread, asked to end: the drains still go on, so that a
/// stop closes the journal within its bound; the thread keeps the file until that write is done, and
/// loses none of what came meanwhile. Fault seen failing: the file given back before the last write
/// (the drain of the stop waits for the disk without end).
#[test]
fn a_disk_that_hangs_as_the_thread_ends_holds_no_drain() -> std::io::Result<()> {
    static LOOKED: AtomicBool = AtomicBool::new(false);
    static STOP: AtomicBool = AtomicBool::new(false);
    let _alone = ALONE.locked();
    let folder = TestFolder::new("t3dd-journal-file-thread-end");
    let path = pipe(&folder)?;
    t3dd_journal::make_history();
    let server = std::thread::spawn(|| {
        serve_file(&|| {
            let stop = STOP.load(Ordering::Acquire);
            LOOKED.store(true, Ordering::Release);
            stop
        })
    });
    // Its first look passed: the next one is the last.
    assert!(comes(&mut || LOOKED.load(Ordering::Acquire)));
    STOP.store(true, Ordering::Release);
    set_journal_file(Some(&path));
    drained(vec![String::from("said at the end")]);
    assert!(file_has_thread(), "the thread keeps the file");

    let mut lines = BufReader::new(std::fs::File::open(&path)?).lines();
    let line = lines.next().and_then(Result::ok).unwrap_or_default();
    assert!(line.contains("said at the end"), "{line}");
    assert!(server.join().is_ok_and(|served| served));
    assert!(!file_has_thread());
    set_journal_file(None);
    drain();
    assert!(lines.next().is_none(), "the file is closed");
    Ok(())
}
