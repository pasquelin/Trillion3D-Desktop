//! The file of the journal (`journal.file`): a follower of the numbered history. It appends each
//! record and each gap stored since the request for the file, one per line, in the order of their
//! numbers.
//!
//! **Who writes it.** By default the drain itself, once it stored its records. A host that plays
//! images gives the file a thread of its own (`serve_file`): from then on a drain never touches the
//! file, it wakes that thread, so that a slow disk holds neither the drain nor the thread that runs
//! it — the thread of the loop itself, without a worker of service. That thread takes what the
//! history holds when it can: held longer than the history lasts, it loses records, and says in the
//! file how many.

use core::fmt::{self, Write as _};
use core::ops::ControlFlow;
use core::sync::atomic::{AtomicU64, Ordering};
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread::Thread;

use t3dd_base::sync::MutexThroughPoison;

use crate::channels::JOURNAL_CHANNEL;
use crate::level::JournalLevel;
use crate::read::{newest_sequence, write_history_line};
use crate::service::history;
use crate::site::JournalSite;
use crate::writer::wake_idle_loop;

/// Where the file of the journal writes: a file of the system.
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
type FileOut = File;

/// In the browser (`wasm32-unknown-unknown`), which has no file system, no file opens
/// (`open_to_append`): a file asked for is said to fail, as any file that cannot be opened,
/// and this output is never made. The journal of a page goes to its console through the
/// observer of the records.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
type FileOut = io::Sink;

/// Opens the file at `path` to append to it, made if missing.
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
fn open_to_append(path: &Path) -> io::Result<FileOut> {
    OpenOptions::new().create(true).append(true).open(path)
}

/// Refuses: the browser has no file system.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
fn open_to_append(_path: &Path) -> io::Result<FileOut> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

/// The file asked for, and the newest record of the history as it was asked: the file before it
/// ends there, this one starts after it.
struct FileRequest {
    path: Option<PathBuf>,
    after: u64,
}

/// The file asked for (`journal.file`), the version of that request, and the version applied last:
/// while they differ, a drain or the thread of the file has work.
static REQUEST: Mutex<FileRequest> = Mutex::new(FileRequest {
    path: None,
    after: 0,
});
static REQUEST_VERSION: AtomicU64 = AtomicU64::new(0);
static APPLIED_VERSION: AtomicU64 = AtomicU64::new(0);

/// The thread that writes the file, while one does (`serve_file`): the drains wake it and leave the
/// file to it. Held only to read it, to wake it or to change it, never during a write.
static SERVED_BY: Mutex<Option<Thread>> = Mutex::new(None);

/// The file open, the version of the request it follows, and the last record of the history it
/// took or passed over.
struct FileState {
    open: Option<OpenFile>,
    version: u64,
    written: u64,
}

static STATE: Mutex<FileState> = Mutex::new(FileState {
    open: None,
    version: 0,
    written: 0,
});

/// The file of the journal, open.
struct OpenFile {
    path: PathBuf,
    out: BufWriter<FileOut>,
}

/// The site of the record that says the file of the journal cannot be written.
static FILE_FAILED: JournalSite = JournalSite::new(
    JournalLevel::Error,
    JOURNAL_CHANNEL,
    "the file of the journal {} cannot be written: {}",
    file!(),
    line!(),
);

/// Asks for the file of the journal (`journal.file`): `None` closes it. It takes each record stored
/// from now on, one per line; a file that cannot be opened or written is said in the journal. The
/// request is applied at once by the thread of the file, or else by the next drain: the loop sees it
/// pending, and is woken if idle, so that a file to close is not held open. In the browser,
/// which has no file system, a file asked for is said to fail.
pub fn set_journal_file(path: Option<&Path>) {
    {
        let mut request = REQUEST.locked();
        request.path = path.map(Path::to_path_buf);
        request.after = newest_sequence();
        REQUEST_VERSION.fetch_add(1, Ordering::Release);
    }
    if !wake_file_thread() {
        wake_idle_loop();
    }
}

/// Whether the request for the file changed since it was applied last.
fn request_changed() -> bool {
    REQUEST_VERSION.load(Ordering::Relaxed) != APPLIED_VERSION.load(Ordering::Relaxed)
}

/// Whether the file asked for last is the one written, or closed when none was asked: false while the
/// next drain, or the thread of the file, has still to open or close it.
pub fn file_request_applied() -> bool {
    !request_changed()
}

/// Whether a request for the file waits for the next drain: never while a thread serves the file,
/// which the request woke.
pub(crate) fn file_request_waits() -> bool {
    request_changed() && !file_has_thread()
}

/// Whether a thread serves the file (`serve_file`): a drain then never writes it.
pub fn file_has_thread() -> bool {
    SERVED_BY.locked().is_some()
}

/// Wakes the thread that serves the file, for a drain, or for whoever asked that thread to stop;
/// `false` when there is none.
pub fn wake_file_thread() -> bool {
    let served_by = SERVED_BY.locked();
    if let Some(thread) = served_by.as_ref() {
        thread.unpark();
    }
    served_by.is_some()
}

/// What a drain does for the file, once it stored records (`stored`) or with a request for the file
/// waiting: the thread of the file woken, or, without one, the file written here.
pub(crate) fn follow_drain(stored: bool) {
    if (stored || request_changed()) && !wake_file_thread() {
        let _taken = write_file();
    }
}

/// The hold of the file by the thread that serves it: let go by a panic of that thread too, it
/// gives the file back to the drains.
struct Serving;

impl Serving {
    /// Gives the file back to the drains once nothing is left to write after the record `taken`:
    /// `false`, the file kept, for a record stored or a request made meanwhile. Judged under the
    /// lock a drain wakes this thread by: what this look misses, that drain writes itself.
    fn let_go(taken: u64) -> bool {
        let mut served_by = SERVED_BY.locked();
        let all_written = !request_changed() && taken >= newest_sequence();
        if all_written {
            *served_by = None;
        }
        all_written
    }
}

impl Drop for Serving {
    fn drop(&mut self) {
        // Let go already, another thread may serve the file now.
        let this = std::thread::current().id();
        let _held = SERVED_BY
            .locked()
            .take_if(|served_by| served_by.id() == this);
    }
}

/// Serves the file of the journal on the calling thread until `stop` says to end: asleep until a
/// drain stored records or a file is asked for, it writes them. Whoever raises `stop` then calls
/// `wake_file_thread`. At its end all the history is written, the file is left open, and the drains
/// write it again. It keeps the file until its last write is done: a disk that holds that write holds
/// no drain. One thread at a time: `false`, at once, when another serves it.
pub fn serve_file(stop: &dyn Fn() -> bool) -> bool {
    {
        let mut served_by = SERVED_BY.locked();
        if served_by.is_some() {
            return false;
        }
        *served_by = Some(std::thread::current());
    }
    let _serving = Serving;
    loop {
        let ending = stop();
        let taken = write_file();
        if !ending {
            // A wake given since the thread was named is kept: this returns at once then.
            std::thread::park();
        } else if Serving::let_go(taken) {
            return true;
        }
    }
}

/// Applies the request for the file if it changed, then appends what the history holds after the
/// last record written; gives the number of that record, the highest of all without a file, which
/// wants none. One writer at a time: a second waits for it, which comes about only as the thread of
/// the file starts.
fn write_file() -> u64 {
    let mut state = STATE.locked();
    state.follow_request();
    state.write_until(u64::MAX);
    state.open.as_ref().map_or(u64::MAX, |_| state.written)
}

impl FileState {
    /// Opens, changes or closes the file when the request changed: the file before takes the
    /// records stored before the request.
    fn follow_request(&mut self) {
        if REQUEST_VERSION.load(Ordering::Relaxed) == self.version {
            return;
        }
        let (path, after) = {
            let request = REQUEST.locked();
            // Changed under the lock only: this version is that of this request.
            self.version = REQUEST_VERSION.load(Ordering::Relaxed);
            (request.path.clone(), request.after)
        };
        if self.open.as_ref().map(|file| &file.path) != path.as_ref() {
            self.write_until(after);
            self.open = path.and_then(|path| match open_to_append(&path) {
                Ok(file) => Some(OpenFile {
                    path,
                    out: BufWriter::new(file),
                }),
                Err(error) => {
                    say_file_failed(&path, &error);
                    None
                }
            });
            self.written = after;
        }
        APPLIED_VERSION.store(self.version, Ordering::Relaxed);
    }

    /// Appends the records and the gaps of the history after the last one written, up to the number
    /// `last`, then flushes them; without a file, nothing. A failure of the file closes it and is
    /// said.
    fn write_until(&mut self, last: u64) {
        let (Some(file), Some(history)) = (self.open.as_mut(), history()) else {
            return;
        };
        let mut lines = IoLines {
            out: &mut file.out,
            error: None,
        };
        let read = history.read_after_while(self.written, |number, record| {
            if number > last {
                return ControlFlow::Break(());
            }
            // A failure of the formatting alone writes no end of line and keeps the file.
            let _formatted = write_history_line(number, &record, &mut lines)
                .and_then(|()| lines.write_str("\n"));
            if lines.error.is_some() {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
        self.written = read.last.min(last);
        if read.missed > 0 {
            let _formatted = writeln!(
                lines,
                "{} records left the history before this file took them",
                read.missed
            );
        }
        let failed = lines.error.or_else(|| file.out.flush().err());
        if let Some(error) = failed
            && let Some(file) = self.open.take()
        {
            say_file_failed(&file.path, &error);
            // What its buffer still holds is thrown away: dropped whole, the buffer would try to
            // write it again, to a disk that just failed.
            drop(file.out.into_parts());
        }
    }
}

/// Says in the journal that the file at `path` cannot be written.
fn say_file_failed(path: &Path, error: &io::Error) {
    if FILE_FAILED.is_enabled() {
        let path = path.display().to_string();
        let error = error.to_string();
        crate::writer::write_record(&FILE_FAILED, &[&path, &error]);
    }
}

/// Formatted text into the buffer of the file, keeping the first error of the file.
struct IoLines<'a> {
    out: &'a mut BufWriter<FileOut>,
    error: Option<io::Error>,
}

impl fmt::Write for IoLines<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.out.write_all(text.as_bytes()).map_err(|error| {
            self.error.get_or_insert(error);
            fmt::Error
        })
    }
}
