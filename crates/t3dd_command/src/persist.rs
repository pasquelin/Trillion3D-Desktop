//! The one way a command writes files, and the one store of kept copies of the engine
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md §3.4.1, §3.18.7). Every file goes through `StorageBackend`, a
//! logical path (`StoragePath`) and never an absolute path of the system: `NativeFiles` on
//! the native platforms, `MemoryStorage` for the tests and the test host; the web brings its
//! own. A write is six times: temporaries (locked, hashed, synced per `persist.sync`), kept
//! copies (a hard link when it can, a copy otherwise, never none), a resume record, the
//! folders synced, the renames, the record removed. A write cut by a crash is completed or
//! rolled back at the next write of one of its files, or by `persist.pending.resume`; a
//! read never writes.

use core::fmt::{self, Write as _};
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
use core::sync::atomic::AtomicBool;
use core::sync::atomic::{AtomicU64, Ordering};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use t3dd_collections::ContentHash;

use crate::codes;
use crate::copies::{
    CopyGroup, CopyOrigin, drop_copies, group_of_copies, keep_copy, list_group, number_of_copy,
};
use crate::error::{CommandError, built};
use crate::settings::{PersistSync, names};

/// The roots of the logical paths.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum StorageRoot {
    /// The files of the project.
    Project,
    /// The files of the user, outside the project.
    User,
    /// The local files of the machine.
    Local,
    /// The kept copies and the resume records.
    Backup,
    /// The checkpoints of the jobs.
    Checkpoint,
}

impl StorageRoot {
    /// Fixed (structure): every root.
    pub const ALL: [StorageRoot; 5] = [
        Self::Project,
        Self::User,
        Self::Local,
        Self::Backup,
        Self::Checkpoint,
    ];

    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::User => "user",
            Self::Local => "local",
            Self::Backup => "backup",
            Self::Checkpoint => "checkpoint",
        }
    }

    /// Reads the text form.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|root| root.as_str() == text)
    }
}

/// A logical path: a root and a path relative to it, `/`-separated, without `..`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct StoragePath {
    /// The root.
    pub root: StorageRoot,
    /// The path under the root.
    pub relative: String,
}

impl StoragePath {
    /// A path under `root`; `None` when `relative` climbs out of it or is empty.
    pub fn new(root: StorageRoot, relative: &str) -> Option<Self> {
        let clean = relative.trim_matches('/');
        // No climbing, no other separator, no root, no control character: a name is a name
        // on every system.
        let valid = !clean.is_empty()
            && clean.split('/').all(|part| {
                !part.is_empty()
                    && part != ".."
                    && part != "."
                    && !part
                        .chars()
                        .any(|letter| letter == '\\' || letter == ':' || letter.is_control())
            });
        valid.then(|| Self {
            root,
            relative: clean.to_owned(),
        })
    }

    /// The folder holding the file, its root for a file at the root.
    pub fn folder(&self) -> StoragePath {
        self.parent().unwrap_or_else(|| StoragePath {
            root: self.root,
            relative: String::new(),
        })
    }

    /// The folder holding the file; `None` at the root.
    pub fn parent(&self) -> Option<StoragePath> {
        let (folder, _) = self.relative.rsplit_once('/')?;
        StoragePath::new(self.root, folder)
    }

    /// The name of the file.
    pub fn file_name(&self) -> &str {
        self.relative
            .rsplit_once('/')
            .map_or(self.relative.as_str(), |(_, name)| name)
    }

    /// The path `name` next to this one.
    pub fn sibling(&self, name: &str) -> Option<StoragePath> {
        match self.relative.rsplit_once('/') {
            Some((folder, _)) => StoragePath::new(self.root, &format!("{folder}/{name}")),
            None => StoragePath::new(self.root, name),
        }
    }

    /// The path `name` under this one.
    pub fn join(&self, name: &str) -> Option<StoragePath> {
        StoragePath::new(self.root, &format!("{}/{name}", self.relative))
    }

    /// The text form, `root:relative`.
    pub fn to_text(&self) -> String {
        self.to_string()
    }

    /// Reads the text form.
    pub fn parse(text: &str) -> Option<Self> {
        let (root, relative) = text.split_once(':')?;
        StoragePath::new(StorageRoot::parse(root)?, relative)
    }
}

impl fmt::Display for StoragePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.root.as_str(), self.relative)
    }
}

/// An error of storage, with its cause.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StorageError {
    /// The path concerned.
    pub path: String,
    /// The cause, in words.
    pub cause: String,
    /// Whether the path does not exist.
    pub not_found: bool,
    /// Whether the operation answers later: the handler stops and runs again once the
    /// answer is there; never an error a caller sees.
    pub waiting: bool,
    /// Whether the lock of the file was refused because the disk keeps no lock (some network
    /// shares): `t3dd_base::keeps_no_lock`. A write without copy declared for such a disk
    /// writes anyway ([`NoLockKept`]).
    pub keeps_no_lock: bool,
}

/// `attempts`, a number of files made aside to create a lock, within the range of
/// `persist.lock_attempts`; outside it, the refusal of `create_locked` on `path`, the range
/// said. Checked when a lock file is created, never on the path of a call.
pub(crate) fn lock_attempts_checked(path: &StoragePath, attempts: u32) -> Result<(), StorageError> {
    use crate::settings::bounds::{PERSIST_LOCK_ATTEMPTS_LEAST, PERSIST_LOCK_ATTEMPTS_MOST};
    if (PERSIST_LOCK_ATTEMPTS_LEAST..=PERSIST_LOCK_ATTEMPTS_MOST).contains(&attempts) {
        return Ok(());
    }
    Err(StorageError::failed(
        path,
        crate::settings::out_of_range_text(
            names::PERSIST_LOCK_ATTEMPTS,
            attempts,
            PERSIST_LOCK_ATTEMPTS_LEAST,
            PERSIST_LOCK_ATTEMPTS_MOST,
        ),
    ))
}

impl StorageError {
    /// A failure on `path`, for `cause`.
    pub(crate) fn failed(path: &StoragePath, cause: String) -> Self {
        Self {
            path: path.to_text(),
            cause,
            not_found: false,
            waiting: false,
            keeps_no_lock: false,
        }
    }

    /// The error a command answers for this one: `command.io_failed`, the path and the cause
    /// said; the stop of a handler while the storage answers later.
    pub fn into_command(self) -> CommandError {
        if self.waiting {
            return storage_waiting();
        }
        built(
            codes::IO_FAILED,
            format!("input or output failed on {}: {}", self.path, self.cause),
        )
    }
}

/// The error a handler stops with while an operation of storage answers later: its job is
/// parked on the ticket, never answered with it.
pub(crate) fn storage_waiting() -> CommandError {
    built(
        codes::STORAGE_WAITING,
        "the storage answers later; the call runs again then".to_owned(),
    )
}

/// A lock on a temporary, released when dropped (or by the system when the process dies).
pub struct StorageLock {
    _guard: Box<dyn Send>,
}

impl StorageLock {
    /// A lock held by `guard`.
    pub fn new(guard: Box<dyn Send>) -> Self {
        Self { _guard: guard }
    }
}

/// One operation of storage, borrowing what it names: a backend that answers later copies
/// what it keeps, one that answers at once copies nothing.
#[derive(Clone, Copy, Debug)]
pub enum StorageOp<'a> {
    /// The bytes of a file.
    Read(&'a StoragePath),
    /// The first bytes of a file, at most `max_bytes + 1`: one more than the bound, so that
    /// the reader knows the file is too big without reading it whole.
    ReadAtMost {
        /// The file.
        path: &'a StoragePath,
        /// The most bytes the reader takes.
        max_bytes: usize,
    },
    /// Writes a file whole, creating its folders; synced when `sync`.
    Write {
        /// Where.
        path: &'a StoragePath,
        /// What.
        bytes: &'a [u8],
        /// Whether the file is synced.
        sync: bool,
    },
    /// Renames `from` onto `to`, replacing it. A `to` that is a symbolic link stays one: the
    /// file it names is replaced, and its folder synced when `sync`; the caller knows the folder
    /// of the link alone.
    Rename {
        /// The file renamed.
        from: &'a StoragePath,
        /// Its new path.
        to: &'a StoragePath,
        /// Whether the folder of the file a link names is synced (`persist.sync`).
        sync: bool,
    },
    /// Removes a file; a missing file is not an error.
    Remove(&'a StoragePath),
    /// Whether a file exists.
    Exists(&'a StoragePath),
    /// Whether two paths name one file that exists, as the storage sees its names: another case
    /// where it ignores it, a symbolic link. Asked of the storage, never supposed of a system:
    /// one machine may mix folders that ignore the case and folders that do not.
    SameFile {
        /// A path.
        one: &'a StoragePath,
        /// The other one.
        other: &'a StoragePath,
    },
    /// Whether the folder of a root exists: a logical path never names a root whole. Something
    /// there that is no folder is an error, never an absence.
    RootExists(StorageRoot),
    /// The names of the files of a folder; empty when it does not exist.
    List(&'a StoragePath),
    /// The names of the folders a folder holds; empty when it does not exist.
    ListFolders(&'a StoragePath),
    /// Removes an empty folder; a missing one is not an error, one that holds anything is.
    RemoveFolder(&'a StoragePath),
    /// Makes `to` hold the bytes of `from`: a hard link when it can (no byte copied), a copy
    /// otherwise, synced when `sync`.
    LinkOrCopy {
        /// The file.
        from: &'a StoragePath,
        /// The link or the copy.
        to: &'a StoragePath,
        /// Whether a copy is synced.
        sync: bool,
    },
    /// Syncs the entries of a folder (macOS, Linux); nothing where the system has none.
    SyncFolder(&'a StoragePath),
    /// What the storage knows of a file without reading it: its bytes, its date.
    Facts(&'a StoragePath),
}

/// What an operation of storage answers.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StorageAnswer {
    /// The bytes read.
    Bytes(Vec<u8>),
    /// Done.
    Done,
    /// Whether the file exists, whether two paths name it, or whether its lock was free.
    Flag(bool),
    /// The names of a folder.
    Names(Vec<String>),
    /// The facts of a file.
    Facts(FileFacts),
}

/// The answer of an operation of storage.
pub type StorageResult = Result<StorageAnswer, StorageError>;

/// The ticket of an operation begun and not yet finished.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct StorageTicket(pub u64);

/// Who waits on an operation: a word the registry gives at its start and reads back at its
/// end (the handle of the job that waits). Opaque to the backend.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct StorageWake(pub u64);

impl StorageWake {
    /// Nobody waits: a caller that only takes answers given at once.
    pub const NOBODY: Self = Self(0);

    /// Fixed (structure): the registry itself waits, for the harvest of its opening: no handle of
    /// a job is this word, the last place and the last generation.
    pub(crate) const REGISTRY: Self = Self(u64::MAX);
}

/// How an operation starts.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StorageStart {
    /// Finished in the call.
    Ready(StorageResult),
    /// Begun: its end is announced through `StorageBackend::woken`, then taken by
    /// `StorageBackend::take`.
    Later(StorageTicket),
}

/// The one path of a file (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md §3.18.7): every operation **begins** and
/// answers at once or gives a ticket; a ticket's end is announced by a wake, collected by
/// `Registry::service_storage`, and the job that waits on it is taken again by the
/// scheduler. Nothing waits on a thread of a frame: the registry calls a backend from the
/// tasks of jobs only (`files` of a context), where a native file is written in the call.
///
/// A backend held behind an `Arc` is a backend too: the relay below gives each method to the
/// backend it holds. A method added here with a body by default enters that relay as well;
/// otherwise the relay would answer the default in place of the backend it holds.
pub trait StorageBackend: Send + Sync {
    /// Begins `op` for `wake`.
    fn begin(&self, op: StorageOp<'_>, wake: StorageWake) -> StorageStart;
    /// The answer of a finished ticket, once; `None` while it runs.
    fn take(&self, ticket: StorageTicket) -> Option<StorageResult>;
    /// Calls `out` with the wake of each operation finished since the last call.
    fn woken(&self, out: &mut dyn FnMut(StorageWake));
    /// Whether every operation answers at once (`Ready`): its answers are then never kept
    /// for a replay.
    fn answers_at_once(&self) -> bool;
    /// Takes the exclusive lock of a file; `None` when another holder has it. Never waits:
    /// a lock taken or refused at once. A disk that keeps no lock refuses it, said by
    /// `StorageError::keeps_no_lock`.
    fn try_lock(&self, path: &StoragePath) -> Result<Option<StorageLock>, StorageError>;
    /// Creates `path` (and its folders), takes its exclusive lock and writes `bytes`, synced
    /// when `sync`, all by the same handle: a lock never blocks its own write, on any
    /// system. `None`, nothing written, when another holder has the lock. Never waits. A disk
    /// that keeps no lock refuses it, said by `StorageError::keeps_no_lock`.
    fn write_locked(
        &self,
        path: &StoragePath,
        bytes: &[u8],
        sync: bool,
    ) -> Result<Option<StorageLock>, StorageError>;
    /// Creates the empty file `path` already held by the lock it gives back: there is no
    /// instant when it exists without being held (made aside, locked, then renamed onto its
    /// name). An error when it exists already. Never waits. A file made aside that another
    /// writer takes first is made again, at most `attempts` times (`persist.lock_attempts`,
    /// which the registry reads at the moment of the lock); `attempts` out of the range of
    /// that setting is refused, with the range (`lock_attempts_checked`), whether the
    /// backend makes files aside or not.
    fn create_locked(&self, path: &StoragePath, attempts: u32)
    -> Result<StorageLock, StorageError>;
    /// The names of the resume records this process knows, kept once listed: `pending/`
    /// is listed once per process. `None`: no memory, listed at each write.
    fn pending_names(&self) -> Option<&PendingNames> {
        None
    }
    /// Whether the storage has a place for the files of `root`: a storage of one folder of the
    /// system has none for the others. Without one for `Backup`, no interrupted write waits. No answer by
    /// default: a storage that hands its files to another gives the answer of that one.
    fn holds_root(&self, root: StorageRoot) -> bool;
    /// Where the file `path` of the project lands out of the folder of the project once the
    /// system follows its links, those of its folders too: that place, said; none when it lies
    /// within, for a path of another root, or in a storage without links. Asked before a write
    /// touches anything, and never waits. No answer by default, as for `holds_root`.
    fn link_out_of_project(&self, path: &StoragePath) -> Result<Option<String>, StorageError>;
}

/// A backend shared by its holders (a host and the reader of its start, a registry and its test):
/// each of the ten methods given to the backend held, those with a body by default too.
impl<T: StorageBackend + ?Sized> StorageBackend for std::sync::Arc<T> {
    fn begin(&self, op: StorageOp<'_>, wake: StorageWake) -> StorageStart {
        (**self).begin(op, wake)
    }

    fn take(&self, ticket: StorageTicket) -> Option<StorageResult> {
        (**self).take(ticket)
    }

    fn woken(&self, out: &mut dyn FnMut(StorageWake)) {
        (**self).woken(out);
    }

    fn answers_at_once(&self) -> bool {
        (**self).answers_at_once()
    }

    fn try_lock(&self, path: &StoragePath) -> Result<Option<StorageLock>, StorageError> {
        (**self).try_lock(path)
    }

    fn write_locked(
        &self,
        path: &StoragePath,
        bytes: &[u8],
        sync: bool,
    ) -> Result<Option<StorageLock>, StorageError> {
        (**self).write_locked(path, bytes, sync)
    }

    fn create_locked(
        &self,
        path: &StoragePath,
        attempts: u32,
    ) -> Result<StorageLock, StorageError> {
        (**self).create_locked(path, attempts)
    }

    fn pending_names(&self) -> Option<&PendingNames> {
        (**self).pending_names()
    }

    fn holds_root(&self, root: StorageRoot) -> bool {
        (**self).holds_root(root)
    }

    fn link_out_of_project(&self, path: &StoragePath) -> Result<Option<String>, StorageError> {
        (**self).link_out_of_project(path)
    }
}

/// The names of the resume records of a backend, once listed.
#[derive(Debug, Default)]
pub struct PendingNames {
    names: Mutex<Option<Vec<String>>>,
}

impl PendingNames {
    fn get(&self) -> Option<Vec<String>> {
        self.names.lock().ok().and_then(|names| names.clone())
    }

    fn set(&self, listed: &[String]) {
        if let Ok(mut names) = self.names.lock() {
            *names = Some(listed.to_vec());
        }
    }

    fn add(&self, name: &str) {
        if let Ok(mut names) = self.names.lock()
            && let Some(names) = names.as_mut()
            && !names.iter().any(|known| known == name)
        {
            names.push(name.to_owned());
        }
    }

    fn forget(&self, name: &str) {
        if let Ok(mut names) = self.names.lock()
            && let Some(names) = names.as_mut()
        {
            names.retain(|known| known != name);
        }
    }
}

/// The answers of the operations of one run of a handler, kept for its replay: a handler
/// whose operation answers later stops, and runs again from its start once the answer is
/// there; the operations already answered are not begun again, their answers are given back
/// in order. A handler is a function of its arguments and of these answers: it reads files
/// before it writes its result.
#[derive(Debug, Default)]
pub struct StorageLog {
    wake: Option<StorageWake>,
    answers: Vec<StorageResult>,
    cursor: usize,
    waiting: Option<StorageTicket>,
    /// The numbers of the batches the handler named, in the order of its calls, and how many of
    /// them the run under way read: one call, one batch, the same at each run.
    batches: Vec<u64>,
    batches_read: usize,
    /// The writes under a lock, in the order of the calls, and how many the run under way read.
    locks: Vec<StorageLockHeld>,
    locks_read: usize,
    /// What the handler announced out of its answer (`first_said`), and how much of it the run
    /// under way went past.
    said: usize,
    said_read: usize,
    /// The group of the copies the call keeps, and the files it holds copies of: those of the runs
    /// that ended, then those of the run under way, kept until the call ends, a job from its first
    /// step to its last.
    group: Option<CopyGroup>,
    grouped: Vec<StoragePath>,
    grouped_before: usize,
    /// How many of them the list of the group says.
    grouped_listed: usize,
    /// The log of a job run for a dry run: every operation that would change a file is
    /// refused before the backend sees it; reads go through.
    pub(crate) reads_only: bool,
}

/// A lock taken by a log across the runs of its handler: whether it was taken, and the lock
/// while it is held. Given back, its answer stays for the replays.
struct StorageLockHeld {
    path: StoragePath,
    taken: bool,
    lock: Option<StorageLock>,
    /// The write failed: a replay fails the same.
    failure: Option<StorageError>,
}

impl fmt::Debug for StorageLockHeld {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StorageLockHeld")
            .field("path", &self.path)
            .field("taken", &self.taken)
            .field("held", &self.lock.is_some())
            .field("failure", &self.failure)
            .finish()
    }
}

impl StorageLog {
    /// A log for the operations of `wake`.
    pub fn new(wake: StorageWake) -> Self {
        Self {
            wake: Some(wake),
            ..Self::default()
        }
    }

    /// Whether the last run stopped on an operation that answers later.
    pub fn is_waiting(&self) -> bool {
        self.waiting.is_some()
    }

    /// Starts a new run: the answers are read again from the first.
    pub(crate) fn rewind(&mut self) {
        self.cursor = 0;
        self.batches_read = 0;
        self.locks_read = 0;
        self.said_read = 0;
        self.grouped.truncate(self.grouped_before);
        self.grouped_listed = self.grouped_before;
    }

    /// The next answer kept by an earlier run, on a replay.
    fn replayed(&mut self) -> Option<StorageResult> {
        let answer = self.answers.get(self.cursor)?.clone();
        self.cursor += 1;
        Some(answer)
    }

    /// Keeps an answer for the next runs.
    fn keep(&mut self, answer: StorageResult) {
        self.answers.push(answer);
        self.cursor += 1;
    }

    /// Takes the answer an earlier run waits on, if any, and forgets it: `false` while it
    /// has not come. No answer is ever left with the backend.
    pub(crate) fn settle(&mut self, backend: &dyn StorageBackend) -> bool {
        let Some(ticket) = self.waiting else {
            return true;
        };
        if backend.take(ticket).is_none() {
            return false;
        }
        self.waiting = None;
        true
    }

    /// Forgets every answer and frees the locks: the handler is over. The group of its copies
    /// stays, for the next step of its job.
    pub(crate) fn clear(&mut self) {
        self.grouped_before = self.grouped.len();
        self.rewind();
        self.answers.clear();
        self.waiting = None;
        self.batches.clear();
        self.locks.clear();
        self.said = 0;
    }
}

/// The error of an operation that answers later: the handler stops, its log keeps the ticket.
fn waiting_error() -> StorageError {
    StorageError {
        path: String::new(),
        cause: "the storage answers later".to_owned(),
        not_found: false,
        waiting: true,
        keeps_no_lock: false,
    }
}

/// A log borrowed or owned.
enum LogSlot<'a> {
    Borrowed(&'a mut StorageLog),
    Owned(Box<StorageLog>),
}

/// The reads of storage of one handler, through its log: what a context hands as `files()`, which
/// writes and removes nothing (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md §3.4). Each method answers at once, from
/// the log or from the backend, or stops the handler (`StorageError::waiting`).
pub struct StorageReads<'a> {
    backend: &'a dyn StorageBackend,
    log: LogSlot<'a>,
}

/// What the storage knows of a file without reading it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FileFacts {
    /// Its bytes.
    pub len: u64,
    /// The date of its last change, in milliseconds since 1970 (UTC): `None` on a storage that
    /// keeps no date worth of trust.
    pub modified: Option<u64>,
}

impl<'a> StorageReads<'a> {
    /// The reads answered at once, outside a handler, as [`StorageCalls::immediate`].
    pub fn immediate(backend: &'a dyn StorageBackend) -> Self {
        Self {
            backend,
            log: LogSlot::Owned(Box::new(StorageLog::new(StorageWake::NOBODY))),
        }
    }

    /// The reads of a handler, kept in `log`.
    pub(crate) fn new(backend: &'a dyn StorageBackend, log: &'a mut StorageLog) -> Self {
        Self {
            backend,
            log: LogSlot::Borrowed(log),
        }
    }

    /// What the storage knows of the file `path`; an error that says it is not found when there is
    /// none.
    pub fn facts(&mut self, path: &StoragePath) -> Result<FileFacts, StorageError> {
        match self.run(StorageOp::Facts(path))? {
            StorageAnswer::Facts(facts) => Ok(facts),
            other => Err(unexpected(path, &other)),
        }
    }

    fn log(&mut self) -> &mut StorageLog {
        match &mut self.log {
            LogSlot::Borrowed(log) => log,
            LogSlot::Owned(log) => log,
        }
    }

    /// Runs `op`: its answer from the log on a replay, from the backend otherwise.
    fn run(&mut self, op: StorageOp<'_>) -> StorageResult {
        if self.log().reads_only
            && let Some(changed) = op.changed_path()
        {
            return Err(dry_run_refusal(changed));
        }
        let backend = self.backend;
        let keep = !self.answers_at_once();
        let log = self.log();
        if let Some(answer) = log.replayed() {
            return answer;
        }
        let answer = match log.waiting {
            Some(ticket) => match backend.take(ticket) {
                Some(answer) => {
                    log.waiting = None;
                    answer
                }
                None => return Err(waiting_error()),
            },
            None => match backend.begin(op, log.wake.unwrap_or(StorageWake::NOBODY)) {
                StorageStart::Ready(answer) => answer,
                StorageStart::Later(ticket) => {
                    log.waiting = Some(ticket);
                    return Err(waiting_error());
                }
            },
        };
        if keep {
            log.keep(answer.clone());
        }
        answer
    }

    /// The bytes of a file.
    pub fn read(&mut self, path: &StoragePath) -> Result<Vec<u8>, StorageError> {
        match self.run(StorageOp::Read(path))? {
            StorageAnswer::Bytes(bytes) => Ok(bytes),
            other => Err(unexpected(path, &other)),
        }
    }

    /// The first bytes of a file, at most `max_bytes + 1`: more than `max_bytes` says the
    /// file is too big, without it being read whole.
    pub fn read_at_most(
        &mut self,
        path: &StoragePath,
        max_bytes: usize,
    ) -> Result<Vec<u8>, StorageError> {
        match self.run(StorageOp::ReadAtMost { path, max_bytes })? {
            StorageAnswer::Bytes(bytes) => Ok(bytes),
            other => Err(unexpected(path, &other)),
        }
    }

    /// Whether a file exists.
    pub fn exists(&mut self, path: &StoragePath) -> Result<bool, StorageError> {
        match self.run(StorageOp::Exists(path))? {
            StorageAnswer::Flag(flag) => Ok(flag),
            other => Err(unexpected(path, &other)),
        }
    }

    /// Whether `one` and `other` name one file that exists (`StorageOp::SameFile`).
    pub fn same_file(
        &mut self,
        one: &StoragePath,
        other: &StoragePath,
    ) -> Result<bool, StorageError> {
        match self.run(StorageOp::SameFile { one, other })? {
            StorageAnswer::Flag(flag) => Ok(flag),
            answer => Err(unexpected(one, &answer)),
        }
    }

    /// Whether the folder of `root` exists: a root not given has none; something there that is
    /// no folder is an error, which says it.
    pub fn root_exists(&mut self, root: StorageRoot) -> Result<bool, StorageError> {
        match self.run(StorageOp::RootExists(root))? {
            StorageAnswer::Flag(flag) => Ok(flag),
            other => Err(StorageError {
                path: root.as_str().to_owned(),
                cause: format!("the storage answered {other:?} to this operation"),
                not_found: false,
                waiting: false,
                keeps_no_lock: false,
            }),
        }
    }

    /// The names of the files of a folder; empty when it does not exist.
    pub fn list(&mut self, folder: &StoragePath) -> Result<Vec<String>, StorageError> {
        self.names(folder, StorageOp::List(folder))
    }

    /// The names of the folders a folder holds.
    pub fn list_folders(&mut self, folder: &StoragePath) -> Result<Vec<String>, StorageError> {
        self.names(folder, StorageOp::ListFolders(folder))
    }

    /// The names `op`, a listing of `folder`, answers.
    fn names(
        &mut self,
        folder: &StoragePath,
        op: StorageOp<'_>,
    ) -> Result<Vec<String>, StorageError> {
        match self.run(op)? {
            StorageAnswer::Names(names) => Ok(names),
            other => Err(unexpected(folder, &other)),
        }
    }

    fn done(&mut self, path: &StoragePath, op: StorageOp<'_>) -> Result<(), StorageError> {
        match self.run(op)? {
            StorageAnswer::Done => Ok(()),
            other => Err(unexpected(path, &other)),
        }
    }

    /// Whether the lock of `path` is free now (taken and freed at once). Asked once: a
    /// replay answers from the log.
    pub fn lock_is_free(&mut self, path: &StoragePath) -> Result<bool, StorageError> {
        let backend = self.backend;
        let keep = !self.answers_at_once();
        let log = self.log();
        if let Some(answer) = log.replayed() {
            return match answer? {
                StorageAnswer::Flag(free) => Ok(free),
                other => Err(unexpected(path, &other)),
            };
        }
        let free = backend.try_lock(path)?.is_some();
        if keep {
            log.keep(Ok(StorageAnswer::Flag(free)));
        }
        Ok(free)
    }

    /// Where the file `path` of the project lands out of the folder of the project, its links
    /// followed (`StorageBackend::link_out_of_project`): asked of the backend at once, never kept
    /// in the log, the same answer at a replay.
    pub fn link_out_of_project(&self, path: &StoragePath) -> Result<Option<String>, StorageError> {
        self.backend.link_out_of_project(path)
    }

    /// Whether the backend answers every operation at once.
    fn answers_at_once(&self) -> bool {
        self.backend.answers_at_once()
    }

    /// Whether the storage has a place for the files of `root`.
    fn holds_root(&self, root: StorageRoot) -> bool {
        self.backend.holds_root(root)
    }

    /// The names of `pending/` the backend keeps.
    fn pending_names(&self) -> Option<Vec<String>> {
        self.backend.pending_names().and_then(PendingNames::get)
    }

    fn set_pending_names(&self, names: &[String]) {
        if let Some(kept) = self.backend.pending_names() {
            kept.set(names);
        }
    }

    fn forget_pending_name(&self, name: &str) {
        if let Some(kept) = self.backend.pending_names() {
            kept.forget(name);
        }
    }
}

/// Every operation of storage of one handler: its reads, and the writes the one way of a command
/// makes (`PersistCtx::replace_files`, `remove_files`), a host at its start, a tool or a test.
pub struct StorageCalls<'a> {
    reads: StorageReads<'a>,
}

impl<'a> core::ops::Deref for StorageCalls<'a> {
    type Target = StorageReads<'a>;

    fn deref(&self) -> &StorageReads<'a> {
        &self.reads
    }
}

impl<'a> core::ops::DerefMut for StorageCalls<'a> {
    fn deref_mut(&mut self) -> &mut StorageReads<'a> {
        &mut self.reads
    }
}

impl<'a> StorageCalls<'a> {
    /// The operations of a handler, kept in `log`.
    pub fn new(backend: &'a dyn StorageBackend, log: &'a mut StorageLog) -> Self {
        Self {
            reads: StorageReads::new(backend, log),
        }
    }

    /// The operations of a caller off the frame that takes only answers given at once (a
    /// host at its start, a tool, a test): an operation that would answer later fails.
    pub fn immediate(backend: &'a dyn StorageBackend) -> Self {
        Self {
            reads: StorageReads::immediate(backend),
        }
    }

    /// Renames the file `path` onto `aside`, a name beside it that is free, so that its place is free
    /// and nothing of it is lost: `false`, nothing touched, when a file has that name.
    pub fn set_aside(
        &mut self,
        path: &StoragePath,
        aside: &StoragePath,
    ) -> Result<bool, StorageError> {
        if self.exists(aside)? {
            return Ok(false);
        }
        self.rename(path, aside, false)?;
        Ok(true)
    }

    /// The group of the copies this handler keeps, drawn at its first copy and the same for every
    /// write and removal of its call (`crate::copies`); `after`, the greatest order seen so far.
    pub(crate) fn copy_group(&mut self, after: u64) -> CopyGroup {
        if let Some(group) = &self.log().group {
            return group.clone();
        }
        let batch = batch_name_of(process_token(), NEXT_BATCH.fetch_add(1, Ordering::Relaxed));
        let group = CopyGroup::drawn(batch, after);
        self.log().group = Some(group.clone());
        group
    }

    /// Says that the group of this handler holds a copy of `path`.
    pub(crate) fn grouped(&mut self, path: &StoragePath) {
        let log = self.log();
        if !log.grouped.contains(path) {
            log.grouped.push(path.clone());
        }
    }

    /// The group of this handler and its files, when it holds several and the list of them is to be
    /// written: said once, until another file joins it.
    pub(crate) fn group_to_list(&mut self) -> Option<(CopyGroup, Vec<StoragePath>)> {
        let log = self.log();
        let count = log.grouped.len();
        if matches!(log.grouped.as_slice(), [] | [_]) || count == log.grouped_listed {
            return None;
        }
        log.grouped_listed = count;
        Some((log.group.clone()?, log.grouped.clone()))
    }

    /// Writes a file whole, creating its folders; synced when `sync`.
    pub fn write(
        &mut self,
        path: &StoragePath,
        bytes: &[u8],
        sync: bool,
    ) -> Result<(), StorageError> {
        self.done(path, StorageOp::Write { path, bytes, sync })
    }

    /// Renames `from` onto `to`, replacing it; `sync`: whether the folder of the file a link `to`
    /// names is synced ([`StorageOp::Rename`]).
    pub fn rename(
        &mut self,
        from: &StoragePath,
        to: &StoragePath,
        sync: bool,
    ) -> Result<(), StorageError> {
        self.done(from, StorageOp::Rename { from, to, sync })
    }

    /// Removes a file; a missing file is not an error.
    pub fn remove(&mut self, path: &StoragePath) -> Result<(), StorageError> {
        self.done(path, StorageOp::Remove(path))
    }

    /// Removes an empty folder.
    pub fn remove_folder(&mut self, folder: &StoragePath) -> Result<(), StorageError> {
        self.done(folder, StorageOp::RemoveFolder(folder))
    }

    /// Makes `to` hold the bytes of `from`: a hard link when it can, a copy otherwise, and always
    /// for a symbolic link.
    pub fn link_or_copy(
        &mut self,
        from: &StoragePath,
        to: &StoragePath,
        sync: bool,
    ) -> Result<(), StorageError> {
        self.done(from, StorageOp::LinkOrCopy { from, to, sync })
    }

    /// Syncs the entries of a folder.
    pub fn sync_folder(&mut self, folder: &StoragePath) -> Result<(), StorageError> {
        self.done(folder, StorageOp::SyncFolder(folder))
    }

    /// Creates, locks and writes `path` by one handle (`StorageBackend::write_locked`), and
    /// keeps the lock until `release_lock`: `false` when another holder has it. Done once per
    /// call: a replay answers from the log, by the order of the calls, the lock given back or
    /// not, a failure the same; the same path asked again by the handler is another write.
    pub fn write_holding_lock(
        &mut self,
        path: &StoragePath,
        bytes: &[u8],
        sync: bool,
    ) -> Result<bool, StorageError> {
        if self.log().reads_only {
            return Err(dry_run_refusal(path));
        }
        let backend = self.backend;
        let log = self.log();
        let asked = log.locks_read;
        log.locks_read += 1;
        if let Some(held) = log.locks.get(asked) {
            return match &held.failure {
                Some(failure) => Err(failure.clone()),
                None => Ok(held.taken),
            };
        }
        let (lock, failure) = match backend.write_locked(path, bytes, sync) {
            Ok(lock) => (lock, None),
            Err(failure) => (None, Some(failure)),
        };
        let taken = lock.is_some();
        log.locks.push(StorageLockHeld {
            path: path.clone(),
            taken,
            lock,
            failure: failure.clone(),
        });
        match failure {
            Some(failure) => Err(failure),
            None => Ok(taken),
        }
    }

    /// Gives back the lock of `path` taken last by `write_holding_lock` in this run; a replay
    /// still answers that it was taken.
    pub fn release_lock(&mut self, path: &StoragePath) {
        let log = self.log();
        let read = log.locks_read;
        if let Some(held) = log.locks[..read]
            .iter_mut()
            .rev()
            .find(|held| held.path == *path)
        {
            held.lock = None;
        }
    }

    /// Whether the handler reaches this announcement for the first time: what it tells out of
    /// its answer (an event) is told by its first run that reaches it, never again by a replay.
    pub(crate) fn first_said(&mut self) -> bool {
        let log = self.log();
        log.said_read += 1;
        let first = log.said_read > log.said;
        if first {
            log.said = log.said_read;
        }
        first
    }

    fn remember_pending_name(&self, name: &str) {
        if let Some(kept) = self.backend.pending_names() {
            kept.add(name);
        }
    }

    /// The name of the next batch of this handler: the token of the process and a number, so
    /// that two processes, or one relaunched after a cut, never take the same. Each call of the
    /// handler names a batch of its own, drawn once: a replay gives the same names, in order.
    fn next_batch_name(&mut self) -> String {
        let log = self.log();
        if log.batches_read == log.batches.len() {
            log.batches.push(NEXT_BATCH.fetch_add(1, Ordering::Relaxed));
        }
        let number = log.batches[log.batches_read];
        log.batches_read += 1;
        batch_name_of(process_token(), number)
    }
}

impl StorageOp<'_> {
    /// The path the operation names first, when it changes something on the storage; `None`
    /// for an operation that only reads.
    fn changed_path(&self) -> Option<&StoragePath> {
        match self {
            Self::Read(_)
            | Self::ReadAtMost { .. }
            | Self::Exists(_)
            | Self::SameFile { .. }
            | Self::RootExists(_)
            | Self::List(_)
            | Self::ListFolders(_)
            | Self::Facts(_) => None,
            Self::Write { path, .. }
            | Self::Remove(path)
            | Self::RemoveFolder(path)
            | Self::SyncFolder(path) => Some(path),
            Self::Rename { from, .. } | Self::LinkOrCopy { from, .. } => Some(from),
        }
    }
}

/// The refusal of a change asked by a job run for a dry run: it writes through
/// `replace_files`, which a dry run answers with what it would write.
fn dry_run_refusal(path: &StoragePath) -> StorageError {
    StorageError::failed(
        path,
        "a dry run changes no file; replace_files answers what it would write".to_owned(),
    )
}

/// An answer of the wrong kind: a defect of the backend.
fn unexpected(path: &StoragePath, answer: &StorageAnswer) -> StorageError {
    StorageError::failed(
        path,
        format!("the storage answered {answer:?} to this operation"),
    )
}

/// A file to write.
#[derive(Clone, Copy, Debug)]
pub struct FileWrite<'a> {
    /// Where.
    pub path: &'a StoragePath,
    /// What.
    pub bytes: &'a [u8],
}

/// One file written.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WrittenFile {
    /// The path.
    pub path: StoragePath,
    /// The bytes written.
    pub bytes: u64,
    /// The hash of the new content.
    pub hash: ContentHash,
    /// The kept copy of the previous version, when there was one.
    pub backup: Option<StoragePath>,
}

/// What a `persist` write did.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct WrittenFiles {
    /// The files.
    pub files: Vec<WrittenFile>,
    /// The interrupted writes resumed on the way.
    pub resumed: Vec<ResumeOutcome>,
    /// The resume records that could not be read: their temporaries are kept.
    pub unreadable_records: Vec<String>,
    /// The old kept copies that could not be removed once the write held: a warning.
    pub copies_left: Vec<StoragePath>,
    /// The group of the kept copies, when a file was replaced: `backup.restore` puts it back whole.
    pub group: Option<CopyGroup>,
    /// A dry run: nothing was written; `files` are what the write would have made (their
    /// path, size and hash; no kept copy is known).
    pub dry_run: bool,
    /// The file was written without its lock: the disk keeps none, and the write is declared for
    /// one writer ([`NoLockKept::WrittenUnlocked`]).
    pub unlocked: bool,
}

impl WrittenFiles {
    /// What a write of `files` would make, without touching anything: the answer of a dry
    /// run, refused as the write is when a path is given twice, or when a file of the project
    /// leads out of the project by a link (`storage` only read).
    pub(crate) fn planned(
        storage: &StorageReads<'_>,
        files: &[FileWrite<'_>],
    ) -> Result<Self, CommandError> {
        written_once(files)?;
        within_project(storage, files.iter().map(|file| file.path))?;
        Ok(Self {
            files: files
                .iter()
                .map(|file| WrittenFile {
                    path: file.path.clone(),
                    bytes: u64::try_from(file.bytes.len()).unwrap_or(u64::MAX),
                    hash: ContentHash::of(file.bytes),
                    backup: None,
                })
                .collect(),
            dry_run: true,
            ..Self::default()
        })
    }
}

/// Refuses `files` when a path is among them twice: one batch holds one version of a file.
fn written_once(files: &[FileWrite<'_>]) -> Result<(), CommandError> {
    let mut seen = BTreeSet::new();
    match files.iter().find(|file| !seen.insert(file.path)) {
        Some(twice) => Err(built(
            codes::INVALID_ARGUMENTS,
            format!(
                "{} is given twice in one write: a write holds one version of each file",
                twice.path
            ),
        )),
        None => Ok(()),
    }
}

/// A point where a test cuts a write, as a crash would: compiled for every build, used by
/// the tests only, through `PersistOptions`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CutPoint {
    /// After the temporaries.
    AfterTemporaries,
    /// After the resume record, before the folders are synced.
    AfterRecord,
    /// After the first rename.
    AfterFirstRename,
    /// After the last rename, before the record is removed.
    AfterLastRename,
}

/// How a write runs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PersistOptions {
    /// `persist.sync`.
    pub sync: PersistSync,
    /// `persist.backups_kept`, at least one.
    pub backups_kept: u32,
    /// Whether the write keeps copies of the files it replaces, `backups_kept` of them: the
    /// files of the project and of the user do; a checkpoint, the state of a job running,
    /// does not. A write without copy carries one file, with no resume record and no
    /// reading of its previous version: its rename alone never leaves it half written. A
    /// removal without copy leaves none.
    pub keeps_copies: bool,
    /// Where a test cuts the write.
    pub cut: Option<CutPoint>,
}

/// The folder of the resume records, under the reserve.
const PENDING_FOLDER: &str = "pending";
/// The folder of the kept copies, under the reserve.
pub(crate) const COPIES_FOLDER: &str = "copies";
/// The suffix of a temporary.
const TEMP_SUFFIX: &str = "t3dd-writing";
/// The end of the name of a resume record, after its batch.
const RECORD_ENDING: &str = ".record";

/// The name of a batch: the token of its process and its number (`b<token>-<number>`).
fn batch_name_of(token: u128, number: u64) -> String {
    format!("b{token:0width$x}-{number}", width = TOKEN_DIGITS)
}

/// The name of the temporary of the file named `file` in the batch `batch`, written beside it
/// (`.<file>.<batch>.t3dd-writing`): the one writing of that name, which
/// `TEMPORARY_NAME_EXTRA_BYTES` measures. Any other file a command writes aside takes this form
/// too: the next write of `file` then removes what a cut left of it. `batch` holds no dot: it is
/// what parts the temporaries of `a` from those of `a.b` (`batch_of_temporary`).
pub fn temporary_name(file: &str, batch: &str) -> String {
    format!(".{file}.{batch}.{TEMP_SUFFIX}")
}

/// The batch that the temporary `name` of the file named `file` carries; `None` for any other
/// name, a temporary of another file that begins like `file` among them.
fn batch_of_temporary<'n>(name: &'n str, file: &str) -> Option<&'n str> {
    name.strip_prefix('.')?
        .strip_prefix(file)?
        .strip_prefix('.')?
        .strip_suffix(TEMP_SUFFIX)?
        .strip_suffix('.')
        .filter(|batch| !batch.is_empty() && !batch.contains('.'))
}

/// Whether `name` is the name of a temporary of a write (`.<file>.<batch>.t3dd-writing`).
pub(crate) fn is_temporary(name: &str) -> bool {
    name.strip_suffix(TEMP_SUFFIX)
        .is_some_and(|rest| rest.starts_with('.') && rest.ends_with('.'))
}

/// The first line of a resume record: its format.
const RECORD_FORMAT: &str = "t3dd.persist-record.v1";

/// Fixed (format): the most decimal digits of the number of a batch (a `u64`).
pub(crate) const BATCH_NUMBER_DIGITS_MOST: usize = u64::MAX.ilog10() as usize + 1;

/// The most bytes a write adds to the name of a file for its temporary, written beside it
/// (`.<file>.<batch>.t3dd-writing`, the batch `b<token>-<number>`): a caller that bounds the
/// names of the files it writes leaves this room (a save of a scene, `scene.path_too_long`).
pub const TEMPORARY_NAME_EXTRA_BYTES: usize = ".".len()
    + ".b".len()
    + TOKEN_DIGITS
    + "-".len()
    + BATCH_NUMBER_DIGITS_MOST
    + ".".len()
    + TEMP_SUFFIX.len();

/// The longest text form of a root (`StorageRoot::as_str`).
const fn longest_root() -> usize {
    let roots = StorageRoot::ALL;
    let mut rest: &[StorageRoot] = &roots;
    let mut longest = 0;
    while let [root, tail @ ..] = rest {
        if root.as_str().len() > longest {
            longest = root.as_str().len();
        }
        rest = tail;
    }
    longest
}

/// The most bytes the path of a kept copy of a file, under the root `Backup`, adds to the path
/// of the file under its own root (`copies/<root>/<path>/<name of the copy>`): a caller that bounds
/// the paths of the files it writes leaves this room too.
pub const COPY_PATH_EXTRA_BYTES: usize = COPIES_FOLDER.len()
    + "/".len()
    + longest_root()
    + "/".len()
    + "/".len()
    + crate::copies::COPY_NAME_BYTES_MOST;

/// The number drawn for the next batch of this process.
static NEXT_BATCH: AtomicU64 = AtomicU64::new(1);

/// Fixed (format): the hexadecimal digits of a token of 128 bits (`fresh_token`,
/// `process_token`) written whole, two digits per byte: in the name of a batch, of a file
/// made aside, of a folder of checkpoints.
pub(crate) const TOKEN_DIGITS: usize = 2 * size_of::<u128>();

/// A token drawn anew at each call, different from every other of this process and, by the
/// token of the process, of every other process: the folder of checkpoints of a registry.
pub(crate) fn fresh_token() -> u128 {
    static DRAWN: AtomicU64 = AtomicU64::new(0);
    process_token().wrapping_add(u128::from(DRAWN.fetch_add(1, Ordering::Relaxed)))
}

/// The token of this process: 128 bits drawn at its first use, two draws of the one source of
/// seeds of the engine (`t3dd_collections::drawn_bits`, which never waits nor fails): from the
/// system's entropy where the standard library has a source of it; on the web, until the host
/// of the web export gives the entropy of the browser, the same from run to run of a build.
pub(crate) fn process_token() -> u128 {
    static TOKEN: std::sync::OnceLock<u128> = std::sync::OnceLock::new();
    *TOKEN.get_or_init(|| {
        let high = t3dd_collections::drawn_bits();
        let low = t3dd_collections::drawn_bits();
        (u128::from(high) << u64::BITS) | u128::from(low)
    })
}

/// One file of a resume record.
#[derive(Clone, PartialEq, Eq, Debug)]
struct RecordLine {
    path: StoragePath,
    temp: StoragePath,
    copy: Option<StoragePath>,
    old: Option<ContentHash>,
    new: ContentHash,
}

/// A resume record: one per batch.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Record {
    batch: String,
    synced: bool,
    lines: Vec<RecordLine>,
}

impl Record {
    fn to_text(&self) -> String {
        let mut text = format!(
            "{RECORD_FORMAT}\nbatch\t{}\nsynced\t{}\n",
            self.batch, self.synced
        );
        // Writing into a `String` cannot fail.
        for line in &self.lines {
            let _ = write!(text, "file\t{}\t{}\t", line.path, line.temp);
            let _ = match &line.copy {
                Some(copy) => write!(text, "{copy}\t"),
                None => write!(text, "-\t"),
            };
            let _ = match &line.old {
                Some(old) => write!(text, "{old}\t"),
                None => write!(text, "absent\t"),
            };
            let _ = writeln!(text, "{}", line.new);
        }
        text
    }

    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()? != RECORD_FORMAT {
            return None;
        }
        let batch = lines.next()?.strip_prefix("batch\t")?.to_owned();
        let synced = lines.next()?.strip_prefix("synced\t")? == "true";
        let mut record = Record {
            batch,
            synced,
            lines: Vec::new(),
        };
        for line in lines {
            let mut fields = line.strip_prefix("file\t")?.split('\t');
            let path = StoragePath::parse(fields.next()?)?;
            let temp = StoragePath::parse(fields.next()?)?;
            let copy = match fields.next()? {
                "-" => None,
                copy => Some(StoragePath::parse(copy)?),
            };
            let old = match fields.next()? {
                "absent" => None,
                hash => Some(ContentHash::parse(hash).ok()?),
            };
            let new = ContentHash::parse(fields.next()?).ok()?;
            record.lines.push(RecordLine {
                path,
                temp,
                copy,
                old,
                new,
            });
        }
        Some(record)
    }
}

/// What a resume did with an interrupted write.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ResumeKind {
    /// The write is finished.
    Completed,
    /// Every file is back to its previous version.
    RolledBack,
    /// It could neither: nothing was touched (`persist.write_torn`).
    Torn,
    /// The disk is kept as it is, explicitly (`accept`).
    Accepted,
}

impl ResumeKind {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::RolledBack => "rolled_back",
            Self::Torn => "torn",
            Self::Accepted => "accepted",
        }
    }
}

/// What a resume did with one batch.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ResumeOutcome {
    /// The batch.
    pub batch: String,
    /// The files of the batch.
    pub files: Vec<StoragePath>,
    /// What was done.
    pub kind: ResumeKind,
    /// The group of the copies of what this resume replaced or removed: `backup.restore` puts it
    /// back whole.
    pub group: Option<CopyGroup>,
}

impl ResumeOutcome {
    /// The number of the batch within its process, for an event.
    pub fn batch_number(&self) -> u64 {
        self.batch
            .rsplit_once('-')
            .and_then(|(_, number)| number.parse().ok())
            .unwrap_or(0)
    }

    /// The token of the process that wrote the batch (`b{token}-{number}`), for an
    /// event: the number alone names a batch only within its process.
    pub fn batch_token(&self) -> u128 {
        self.batch
            .strip_prefix('b')
            .and_then(|rest| rest.split_once('-'))
            .and_then(|(token, _)| u128::from_str_radix(token, 16).ok())
            .unwrap_or(0)
    }
}

/// An interrupted write concerning a file, for a reader.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PendingWrite {
    /// The batch.
    pub batch: String,
    /// Every file of the batch.
    pub files: Vec<StoragePath>,
}

/// The state of the files of a record on the disk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FileState {
    Renamed,
    NotRenamed,
    Foreign,
}

/// The reserve: kept copies and resume records, under the root `Backup`.
fn pending_folder() -> Option<StoragePath> {
    StoragePath::new(StorageRoot::Backup, PENDING_FOLDER)
}

/// The folder of the kept copies of `path`.
pub(crate) fn copies_folder(path: &StoragePath) -> Option<StoragePath> {
    StoragePath::new(
        StorageRoot::Backup,
        &format!("{COPIES_FOLDER}/{}/{}", path.root.as_str(), path.relative),
    )
}

/// The hash of a file, `None` when it is absent.
fn hash_of(
    storage: &mut StorageReads<'_>,
    path: &StoragePath,
) -> Result<Option<ContentHash>, CommandError> {
    match storage.read(path) {
        Ok(bytes) => Ok(Some(ContentHash::of(&bytes))),
        Err(error) if error.not_found => Ok(None),
        Err(error) => Err(io(error)),
    }
}

pub(crate) fn io(error: StorageError) -> CommandError {
    error.into_command()
}

pub(crate) fn bad_path(text: &str) -> CommandError {
    built(
        codes::INVALID_ARGUMENTS,
        format!("not a logical path: {text}"),
    )
}

/// The resume records waiting, by batch.
fn records(storage: &mut StorageReads<'_>) -> Result<BTreeMap<String, Record>, CommandError> {
    Ok(records_and_unreadable(storage, false)?.0)
}

/// The resume records waiting, by batch, and the names of those that cannot be read. The
/// folder is listed once per process: the backend keeps its names after; `relist` lists it
/// again (a record met that this process did not know: another process wrote it since).
fn records_and_unreadable(
    storage: &mut StorageReads<'_>,
    relist: bool,
) -> Result<(BTreeMap<String, Record>, Vec<String>), CommandError> {
    let folder = pending_folder().ok_or_else(|| bad_path(PENDING_FOLDER))?;
    // Kept in memory only by a backend that answers at once: listed once per process.
    let keep = storage.answers_at_once();
    let names = match storage.pending_names().filter(|_| keep && !relist) {
        Some(names) => names,
        None => {
            let names = storage.list(&folder).map_err(io)?;
            if keep {
                storage.set_pending_names(&names);
            }
            names
        }
    };
    let mut found = BTreeMap::new();
    let mut unreadable = Vec::new();
    for name in names {
        if !name.ends_with(RECORD_ENDING) {
            continue;
        }
        let path = folder.join(&name).ok_or_else(|| bad_path(&name))?;
        let text = match storage.read(&path) {
            Ok(text) => text,
            // Removed since it was listed: resumed by another write.
            Err(error) if error.not_found => {
                storage.forget_pending_name(&name);
                continue;
            }
            Err(error) => return Err(io(error)),
        };
        // A record kept under another name than its batch's would never be removed, and its
        // write would be resumed again for ever: read as one that cannot be.
        let record = core::str::from_utf8(&text)
            .ok()
            .and_then(Record::parse)
            .filter(|record| name.strip_suffix(RECORD_ENDING) == Some(record.batch.as_str()));
        match record {
            Some(record) => {
                found.insert(record.batch.clone(), record);
            }
            None => unreadable.push(name),
        }
    }
    Ok((found, unreadable))
}

/// Removes a resume record and forgets its name.
fn remove_record(
    storage: &mut StorageCalls<'_>,
    record_file: &StoragePath,
) -> Result<(), CommandError> {
    storage.remove(record_file).map_err(io)?;
    storage.forget_pending_name(record_file.file_name());
    Ok(())
}

/// The path of the record of `batch`.
fn record_path(batch: &str) -> Option<StoragePath> {
    pending_folder()?.join(&format!("{batch}{RECORD_ENDING}"))
}

/// Read side: an interrupted write concerning `path`, without writing anything.
pub fn pending_write(
    storage: &mut StorageReads<'_>,
    path: &StoragePath,
) -> Result<Option<PendingWrite>, CommandError> {
    Ok(records(storage)?
        .into_values()
        .find(|record| record.lines.iter().any(|line| &line.path == path))
        .map(pending_of))
}

/// The interrupted writes waiting, and the orphan temporaries next to their files.
pub fn pending_list(storage: &mut StorageReads<'_>) -> Result<Vec<PendingWrite>, CommandError> {
    Ok(records(storage)?.into_values().map(pending_of).collect())
}

/// What a reader is told of a record.
fn pending_of(record: Record) -> PendingWrite {
    PendingWrite {
        batch: record.batch,
        files: record.lines.into_iter().map(|line| line.path).collect(),
    }
}

/// Resumes the interrupted writes (all, or `batch`); `accept` keeps the disk as it is and
/// removes the record.
pub fn resume(
    storage: &mut StorageCalls<'_>,
    batch: Option<&str>,
    accept: bool,
    options: &PersistOptions,
) -> Result<Vec<ResumeOutcome>, CommandError> {
    let mut outcomes = Vec::new();
    for (name, record) in records(storage)? {
        if batch.is_some_and(|wanted| wanted != name) {
            continue;
        }
        outcomes.push(resume_record(storage, &record, accept, options)?);
    }
    Ok(outcomes)
}

/// Resumes one record.
fn resume_record(
    storage: &mut StorageCalls<'_>,
    record: &Record,
    accept: bool,
    options: &PersistOptions,
) -> Result<ResumeOutcome, CommandError> {
    let files: Vec<StoragePath> = record.lines.iter().map(|line| line.path.clone()).collect();
    let record_file = record_path(&record.batch).ok_or_else(|| bad_path(&record.batch))?;
    let outcome = |kind| ResumeOutcome {
        batch: record.batch.clone(),
        files: files.clone(),
        kind,
        group: None,
    };
    if accept {
        remove_record(storage, &record_file)?;
        return Ok(outcome(ResumeKind::Accepted));
    }
    let mut states = Vec::with_capacity(record.lines.len());
    for line in &record.lines {
        states.push(match hash_of(storage, &line.path)? {
            Some(hash) if hash == line.new => FileState::Renamed,
            Some(hash) if Some(hash) == line.old => FileState::NotRenamed,
            None if line.old.is_none() => FileState::NotRenamed,
            _ => FileState::Foreign,
        });
    }
    if states.contains(&FileState::Foreign) {
        return Ok(outcome(ResumeKind::Torn));
    }
    let mut can_complete = record.synced;
    for (line, state) in record.lines.iter().zip(&states) {
        if can_complete && *state != FileState::Renamed {
            can_complete = hash_of(storage, &line.temp)? == Some(line.new);
        }
    }
    let sync = options.sync == PersistSync::Full;
    if can_complete {
        for (line, state) in record.lines.iter().zip(&states) {
            if *state == FileState::NotRenamed {
                if let Some(copy) = &line.copy
                    && storage.exists(&line.path).map_err(io)?
                    && !storage.exists(copy).map_err(io)?
                {
                    storage.link_or_copy(&line.path, copy, sync).map_err(io)?;
                }
                storage.rename(&line.temp, &line.path, sync).map_err(io)?;
            } else if line.old == Some(line.new) {
                // A version written again as it was: the file says nothing of its rename, and its
                // temporary may still be there.
                storage.remove(&line.temp).map_err(io)?;
            }
        }
        sync_parents(storage, record.lines.iter().map(|line| &line.path), sync).map_err(io)?;
        remove_record(storage, &record_file)?;
        return Ok(ResumeOutcome {
            group: group_of_copies(record.lines.iter().map(|line| line.copy.as_ref())),
            ..outcome(ResumeKind::Completed)
        });
    }
    let mut can_roll_back = true;
    for (line, state) in record.lines.iter().zip(&states) {
        if can_roll_back && *state != FileState::NotRenamed {
            can_roll_back = match (&line.copy, line.old) {
                (Some(copy), Some(old)) => hash_of(storage, copy)? == Some(old),
                (_, None) => true,
                (None, Some(_)) => false,
            };
        }
    }
    if !can_roll_back {
        return Ok(outcome(ResumeKind::Torn));
    }
    // What the write cut had put in place is in no temporary any more: kept before it goes.
    let mut kept = Vec::new();
    let mut dropped_copies = Vec::new();
    for (line, state) in record.lines.iter().zip(&states) {
        if *state == FileState::Renamed && options.keeps_copies && line.old != Some(line.new) {
            let origin = match line.old {
                Some(_) => CopyOrigin::Replaced,
                None => CopyOrigin::Removed,
            };
            let (copy, dropped) =
                keep_copy(storage, &line.path, origin, options.backups_kept, sync)?;
            // The version the file goes back to is read below: it goes last.
            dropped_copies.extend(dropped.into_iter().filter(|old| {
                !record
                    .lines
                    .iter()
                    .any(|line| line.copy.as_ref() == Some(old))
            }));
            kept.push(copy);
        }
    }
    list_group(storage, sync)?;
    for (line, state) in record.lines.iter().zip(&states) {
        if *state == FileState::Renamed {
            match (&line.copy, line.old) {
                (Some(copy), Some(_)) => {
                    let bytes = storage.read(copy).map_err(io)?;
                    storage.write(&line.path, &bytes, sync).map_err(io)?;
                }
                _ => storage.remove(&line.path).map_err(io)?,
            }
        }
        storage.remove(&line.temp).map_err(io)?;
    }
    remove_record(storage, &record_file)?;
    // The files are back: an old copy left is no failure of the resume.
    let _left = drop_copies(storage, dropped_copies);
    Ok(ResumeOutcome {
        group: group_of_copies(kept.iter().map(Some)),
        ..outcome(ResumeKind::RolledBack)
    })
}

/// Syncs the folders of `paths`, once each.
pub(crate) fn sync_parents<'a>(
    storage: &mut StorageCalls<'_>,
    paths: impl Iterator<Item = &'a StoragePath>,
    sync: bool,
) -> Result<(), StorageError> {
    if !sync {
        return Ok(());
    }
    let mut folders: Vec<StoragePath> = Vec::new();
    for path in paths {
        let folder = path.folder();
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    for folder in folders {
        storage.sync_folder(&folder)?;
    }
    Ok(())
}

/// Removes the orphan temporaries of `path`: those no record names and whose lock is free; on a
/// disk that keeps no lock, as `no_lock` says (a write of one writer takes them all for orphans).
/// `true` when it met a temporary whose record exists though none read named it: a record
/// written by another process after `pending/` was read.
fn remove_orphans(
    storage: &mut StorageCalls<'_>,
    path: &StoragePath,
    named: &[StoragePath],
    listed: &mut Vec<(StoragePath, Vec<String>)>,
    no_lock: NoLockKept,
) -> Result<bool, CommandError> {
    let folder = path.folder();
    let rank = match listed.iter().position(|(seen, _)| *seen == folder) {
        Some(rank) => rank,
        None => {
            let names = storage.list(&folder).map_err(io)?;
            listed.push((folder, names));
            listed.len() - 1
        }
    };
    let mut unknown = false;
    for name in &listed[rank].1 {
        let Some(batch) = batch_of_temporary(name, path.file_name()) else {
            continue;
        };
        let Some(temp) = path.sibling(name) else {
            continue;
        };
        if named.contains(&temp) {
            continue;
        }
        // The record of its batch exists: a write of another process, listed after this
        // one read `pending/`; never an orphan, and its record is to be read.
        if let Some(record) = record_path(batch)
            && storage.exists(&record).map_err(io)?
        {
            unknown = true;
            continue;
        }
        let free = match storage.lock_is_free(&temp) {
            Ok(free) => free,
            Err(failure) if no_lock.passes_over(&failure) => true,
            Err(failure) => return Err(io(failure)),
        };
        if free {
            storage.remove(&temp).map_err(io)?;
        }
    }
    Ok(unknown)
}

/// The interrupted writes of `paths` resumed, then their orphan temporaries removed: what a
/// write or a removal of these files does first. A record met there that was not read
/// (another process wrote it since): `pending/` is listed again, once, and its files resumed
/// like the others; a file a record names is never written over, nor removed, while that
/// record waits. The writes resumed, and the records that could not be read. On a disk that keeps
/// no lock, the orphans are told as `no_lock` says.
fn settle_interrupted(
    storage: &mut StorageCalls<'_>,
    paths: &[&StoragePath],
    options: &PersistOptions,
    no_lock: NoLockKept,
) -> Result<(Vec<ResumeOutcome>, Vec<String>), CommandError> {
    let mut resumed = Vec::new();
    let mut relist = false;
    loop {
        let (waiting, unreadable) = if storage.holds_root(StorageRoot::Backup) {
            records_and_unreadable(storage, relist)?
        } else {
            Default::default()
        };
        let mut named = Vec::new();
        for record in waiting.values() {
            named.extend(record.lines.iter().map(|line| line.temp.clone()));
            if record
                .lines
                .iter()
                .any(|line| paths.iter().any(|path| **path == line.path))
            {
                // A temporary still locked: the write of another process goes on; never
                // resumed under it, the call is asked again later.
                for line in &record.lines {
                    if storage.exists(&line.temp).map_err(io)?
                        && !storage.lock_is_free(&line.temp).map_err(io)?
                    {
                        return Err(CommandError::new(
                            codes::BUSY,
                            t3dd_base::message!("another process is writing these files"; hint = "ask again once its write ends"),
                        ));
                    }
                }
                let outcome = resume_record(storage, record, false, options)?;
                if outcome.kind == ResumeKind::Torn {
                    return Err(torn(&outcome.batch));
                }
                resumed.push(outcome);
            }
        }
        // A record that cannot be read names temporaries no one knows: none is removed then.
        if !unreadable.is_empty() {
            return Ok((resumed, unreadable));
        }
        let mut listed = Vec::new();
        let mut unknown = false;
        for path in paths {
            unknown |= remove_orphans(storage, path, &named, &mut listed, no_lock)?;
        }
        if !unknown || relist {
            return Ok((resumed, unreadable));
        }
        relist = true;
    }
}

/// A file removed by `remove_files`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RemovedFile {
    /// The path.
    pub path: StoragePath,
    /// The kept copy of its last version.
    pub backup: Option<StoragePath>,
}

/// What a removal of files did.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct RemovedFiles {
    /// The files removed; a path that held no file is not among them.
    pub files: Vec<RemovedFile>,
    /// The interrupted writes resumed on the way.
    pub resumed: Vec<ResumeOutcome>,
    /// The resume records that could not be read: their temporaries are kept.
    pub unreadable_records: Vec<String>,
    /// The old kept copies that could not be removed once the removal held: a warning.
    pub copies_left: Vec<StoragePath>,
    /// The group of the kept copies, when a file was removed: `backup.restore` puts it back whole.
    pub group: Option<CopyGroup>,
    /// A dry run: nothing was removed; `files` are those the removal names (no kept copy is
    /// known).
    pub dry_run: bool,
}

impl RemovedFiles {
    /// What a removal of `paths` would remove, without touching anything: the answer of a dry
    /// run, the files that exist without copies, refused as the removal is when a file of the
    /// project leads out of the project by a link (`storage` only read).
    pub(crate) fn planned(
        storage: &mut StorageReads<'_>,
        paths: &[&StoragePath],
    ) -> Result<Self, CommandError> {
        within_project(storage, paths.iter().copied())?;
        let mut planned = Self {
            dry_run: true,
            ..Self::default()
        };
        for (rank, path) in paths.iter().enumerate() {
            // A path given twice is removed once, as the removal does.
            if !paths[..rank].contains(path) && storage.exists(path).map_err(io)? {
                planned.files.push(RemovedFile {
                    path: (*path).clone(),
                    backup: None,
                });
            }
        }
        Ok(planned)
    }
}

/// Removes `paths`, keeping the last version of each in the common store of copies
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md §3.4.1, the class `persist`): `backup.list` lists it and
/// `backup.restore` gives it back. In a job only, like `replace_files`. The interrupted writes
/// of these files are resumed first (a write resumed later would bring a removed file back);
/// each file is then linked or copied into its next kept copy, the folders of the copies
/// synced per `persist.sync`, and only then removed: cut, a removal leaves the file and its
/// copy, never the file gone without its copy. The oldest copies past `persist.backups_kept`
/// go once every file is removed. A path that holds no file is passed over; a path given twice
/// is removed once. A file of the project that leads out of the folder of the project by a link
/// is refused before any effect (`command.link_outside_project`). A removal that keeps no copy
/// (`keeps_copies` false) leaves none, and touches none kept before. A removal that fails on the
/// way, the sync of a folder included, puts back what it removed; the error names each file it
/// could not put back, with its kept copy.
pub fn remove_files(
    storage: &mut StorageCalls<'_>,
    paths: &[&StoragePath],
    options: &PersistOptions,
) -> Result<RemovedFiles, CommandError> {
    within_project(storage, paths.iter().copied())?;
    let sync = options.sync == PersistSync::Full;
    let (resumed, unreadable_records) =
        settle_interrupted(storage, paths, options, NoLockKept::Refused)?;
    let mut removed = RemovedFiles {
        resumed,
        unreadable_records,
        ..RemovedFiles::default()
    };
    // 1. The kept copies, before anything is removed.
    let mut dropped_copies = Vec::new();
    let mut seen = BTreeSet::new();
    for path in paths {
        if !seen.insert(*path) || !storage.exists(path).map_err(io)? {
            continue;
        }
        if !options.keeps_copies {
            removed.files.push(RemovedFile {
                path: (*path).clone(),
                backup: None,
            });
            continue;
        }
        let (copy, dropped) = keep_copy(
            storage,
            path,
            CopyOrigin::Removed,
            options.backups_kept,
            sync,
        )?;
        dropped_copies.extend(dropped);
        removed.files.push(RemovedFile {
            path: (*path).clone(),
            backup: Some(copy),
        });
    }
    list_group(storage, sync)?;
    sync_parents(
        storage,
        removed.files.iter().filter_map(|file| file.backup.as_ref()),
        sync,
    )
    .map_err(io)?;
    removed.group = group_of_copies(removed.files.iter().map(|file| file.backup.as_ref()));
    // 2. The files removed, then their folders.
    if let Err(failure) = remove_each(storage, &removed.files, sync) {
        return Err(io(put_removed_back(storage, &removed.files, sync, failure)));
    }
    // 3. The oldest copies: the removal holds, a copy left is said, never a failure.
    removed.copies_left = drop_copies(storage, dropped_copies);
    Ok(removed)
}

/// The files removed, then their folders synced when `sync`.
fn remove_each(
    storage: &mut StorageCalls<'_>,
    files: &[RemovedFile],
    sync: bool,
) -> Result<(), StorageError> {
    for file in files {
        storage.remove(&file.path)?;
    }
    sync_parents(storage, files.iter().map(|file| &file.path), sync)
}

/// Puts back each of `files` a removal that failed took away, by its kept copy, and gives back
/// `failure`, the error of the removal: it names each file that could not be put back and the
/// copy that keeps it. A wait on the storage is given back as it is.
fn put_removed_back(
    storage: &mut StorageCalls<'_>,
    files: &[RemovedFile],
    sync: bool,
    mut failure: StorageError,
) -> StorageError {
    if failure.waiting {
        return failure;
    }
    for file in files {
        // Still there, or written again by another program: nothing to put back.
        let put = match (storage.exists(&file.path), &file.backup) {
            (Ok(true), _) => continue,
            (Ok(false), Some(copy)) => put_copy_back(storage, &file.path, copy, sync),
            (Ok(false), None) => Err(StorageError::failed(
                &file.path,
                "removed, and no copy of it was kept".to_owned(),
            )),
            (Err(error), Some(copy)) => Err(kept_in(error, copy)),
            (Err(error), None) => Err(error),
        };
        let Err(error) = put else {
            continue;
        };
        if error.waiting {
            return error;
        }
        // Put back, its folder not synced, as it was when the removal failed: it is there.
        match storage.exists(&file.path) {
            Ok(true) => {}
            Err(error) if error.waiting => return error,
            _ => {
                failure.cause = format!(
                    "{}; not put back: {}: {}",
                    failure.cause,
                    file.path.to_text(),
                    error.cause
                );
            }
        }
    }
    failure
}

/// Fixed (format): what begins, before the number of its copy, the batch named by the temporary
/// of a file put back.
pub const BACK: &str = "back-";

/// Puts `path` back as its kept copy `copy` holds it: the copy renamed onto it, the very file it
/// was; or, where the reserve lies on another disk, which no rename crosses, its bytes written
/// aside then renamed, so that the file is never seen half written, the copy kept. The folder is
/// synced when `sync`. An error that leaves the copy where it is names it.
fn put_copy_back(
    storage: &mut StorageCalls<'_>,
    path: &StoragePath,
    copy: &StoragePath,
    sync: bool,
) -> Result<(), StorageError> {
    let failure = match storage.rename(copy, path, sync) {
        Ok(()) if sync => return storage.sync_folder(&path.folder()),
        Ok(()) => return Ok(()),
        Err(failure) if failure.waiting => return Err(failure),
        Err(failure) => failure,
    };
    let bytes = match storage.read(copy) {
        Ok(bytes) => bytes,
        Err(error) if error.waiting => return Err(error),
        Err(_) => return Err(kept_in(failure, copy)),
    };
    // Not the temporary of the batch itself, written once already in this call: the number of
    // the copy names this one, which the next write of the file removes if a cut leaves it.
    let name = temporary_name(path.file_name(), &format!("{BACK}{}", number_of_copy(copy)));
    let Some(aside) = path.sibling(&name) else {
        return Err(kept_in(failure, copy));
    };
    let file = FileWrite {
        path,
        bytes: &bytes,
    };
    put_by_temporary(storage, &file, &aside, (sync, None)).map_err(|error| kept_in(error, copy))
}

/// Puts the file `path`, which this call wrote or removed, back as it found it: its kept copy `copy`
/// renamed onto it (`put_copy_back`), or the file the call made removed when there was none. Only
/// what the call left there gives way, `left`, the hash of its bytes, none for a file removed: a
/// text another program wrote after it, or its removal of the file, is the last word and stays. A
/// text that comes between this reading and the rename, a very short moment, is not seen and gives
/// way: no system renames on the condition of a content.
pub fn take_back(
    storage: &mut StorageCalls<'_>,
    path: &StoragePath,
    left: Option<ContentHash>,
    copy: Option<&StoragePath>,
    sync: bool,
) -> Result<(), StorageError> {
    let now = match storage.read(path) {
        Ok(now) => Some(ContentHash::of(&now)),
        Err(error) if error.not_found => None,
        Err(error) => {
            return Err(match copy {
                Some(copy) => kept_in(error, copy),
                None => error,
            });
        }
    };
    if now != left {
        return Ok(());
    }
    let Some(copy) = copy else {
        storage.remove(path)?;
        if sync {
            // Removed, it stays so after a cut of the power.
            storage.sync_folder(&path.folder())?;
        }
        return Ok(());
    };
    put_copy_back(storage, path, copy, sync)
}

/// `error`, which left a file as a call made it, naming the copy that keeps the text the file
/// had before; a wait on the storage names none.
pub fn kept_in(mut error: StorageError, copy: &StoragePath) -> StorageError {
    if !error.waiting {
        error.cause = format!(
            "{}; the text it had is kept in {}",
            error.cause,
            copy.to_text()
        );
    }
    error
}

/// Writes `files` in one batch, keeping the previous versions (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md
/// §3.4.1). In a job only: `storage` comes from the `files` of its context. A path given twice is
/// refused, nothing touched. A write that keeps no copy carries one file, put in place by its
/// temporary (`put_by_temporary`), its previous version never read. Either way, an interrupted
/// write of these files is settled first: resumed later, it would put an older version back.
pub fn replace_files(
    storage: &mut StorageCalls<'_>,
    files: &[FileWrite<'_>],
    options: &PersistOptions,
) -> Result<WrittenFiles, CommandError> {
    written_once(files)?;
    within_project(storage, files.iter().map(|file| file.path))?;
    if !options.keeps_copies {
        let [file] = files else {
            return Err(built(
                codes::INVALID_ARGUMENTS,
                format!(
                    "a write that keeps no copy carries one file, not {}: write each file by its own call, or keep copies",
                    files.len()
                ),
            ));
        };
        return replace_alone(storage, file, options, NoLockKept::Refused);
    }
    let sync = options.sync == PersistSync::Full;
    let mut written = WrittenFiles::default();
    let paths: Vec<&StoragePath> = files.iter().map(|file| file.path).collect();
    let (resumed, unreadable) = settle_interrupted(storage, &paths, options, NoLockKept::Refused)?;
    written.resumed = resumed;
    written.unreadable_records = unreadable;
    let batch = storage.next_batch_name();
    // 1. Temporaries, locked until the end of the batch.
    let mut lines = Vec::with_capacity(files.len());
    for file in files {
        let temp_name = temporary_name(file.path.file_name(), &batch);
        let temp = file
            .path
            .sibling(&temp_name)
            .ok_or_else(|| bad_path(&temp_name))?;
        // Created, locked and written by one handle: no other writer takes it for an
        // orphan, and the lock never blocks its own write.
        if !storage
            .write_holding_lock(&temp, file.bytes, sync)
            .map_err(io)?
        {
            return Err(built(
                codes::IO_FAILED,
                format!("another writer holds {}", temp.to_text()),
            ));
        }
        let old = hash_of(storage, file.path)?;
        lines.push(RecordLine {
            path: file.path.clone(),
            temp,
            copy: None,
            old,
            new: ContentHash::of(file.bytes),
        });
    }
    if options.cut == Some(CutPoint::AfterTemporaries) {
        return Ok(written);
    }
    // 2. Kept copies of the files that exist; the oldest go only once the write holds.
    let mut dropped_copies = Vec::new();
    for line in &mut lines {
        if line.old.is_some() {
            let (copy, dropped) = keep_copy(
                storage,
                &line.path,
                CopyOrigin::Replaced,
                options.backups_kept,
                sync,
            )?;
            dropped_copies.extend(dropped);
            line.copy = Some(copy);
        }
    }
    list_group(storage, sync)?;
    // 3. The resume record.
    let record = Record {
        batch: batch.clone(),
        synced: sync,
        lines,
    };
    let record_file = record_path(&batch).ok_or_else(|| bad_path(&batch))?;
    storage
        .write(&record_file, record.to_text().as_bytes(), sync)
        .map_err(io)?;
    storage.remember_pending_name(record_file.file_name());
    if options.cut == Some(CutPoint::AfterRecord) {
        return Ok(written);
    }
    // 4. Folders, before the first rename: those of the temporaries, of the kept copies.
    sync_parents(
        storage,
        record
            .lines
            .iter()
            .flat_map(|line| core::iter::once(&line.temp).chain(line.copy.as_ref())),
        sync,
    )
    .map_err(io)?;
    if sync && let Some(folder) = pending_folder() {
        storage.sync_folder(&folder).map_err(io)?;
    }
    // 5. Renames, each lock given back right after its own (held until its temporary is
    // its file: no other writer takes it for an orphan meanwhile), then the folders of
    // arrival.
    for (rank, line) in record.lines.iter().enumerate() {
        storage.rename(&line.temp, &line.path, sync).map_err(io)?;
        storage.release_lock(&line.temp);
        if rank == 0 && options.cut == Some(CutPoint::AfterFirstRename) {
            return Ok(written);
        }
    }
    sync_parents(storage, record.lines.iter().map(|line| &line.path), sync).map_err(io)?;
    if options.cut == Some(CutPoint::AfterLastRename) {
        return Ok(written);
    }
    // 6. The record removed: the write succeeded; then the oldest copies go.
    remove_record(storage, &record_file)?;
    // The write holds: a copy left is said, never a failure of what is written.
    written.copies_left = drop_copies(storage, dropped_copies);
    written.group = group_of_copies(record.lines.iter().map(|line| line.copy.as_ref()));
    for (line, file) in record.lines.into_iter().zip(files) {
        written.files.push(WrittenFile {
            path: line.path,
            bytes: u64::try_from(file.bytes.len()).unwrap_or(u64::MAX),
            hash: line.new,
            backup: line.copy,
        });
    }
    Ok(written)
}

/// What a write without copy does on a disk that keeps no lock (some network shares): the lock
/// of its temporary refused, said by `StorageError::keeps_no_lock` (the rule "Disque sans verrou"
/// of `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum NoLockKept {
    /// The write is refused, nothing replaced: a file another writer may share ([`replace_files`]).
    Refused,
    /// The temporary is written anyway, without its lock (synced per `persist.sync`), renamed onto
    /// the file, its folder synced per `persist.sync`: a file of one person that no other writer
    /// shares (the preferences of an editor). A temporary a cut write left beside it is taken for
    /// an orphan and removed, its lock unknown. Never half written: two editors of one person that
    /// write the same file at the same instant may take each other's temporary for an orphan, and
    /// the one that loses says its write failed, the file whole.
    WrittenUnlocked,
}

impl NoLockKept {
    /// Whether `failure`, a lock refused, is passed over: the disk keeps no lock and the write is
    /// declared for one.
    fn passes_over(self, failure: &StorageError) -> bool {
        failure.keeps_no_lock && self == Self::WrittenUnlocked
    }
}

/// Writes `file` alone, keeping no copy, as [`replace_files`] writes it with `options`; on a disk
/// that keeps no lock, as `no_lock` says (the rule "Disque sans verrou" of
/// `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md`).
/// `options` that keep copies are refused, nothing touched.
pub fn replace_file_without_copy(
    storage: &mut StorageCalls<'_>,
    file: &FileWrite<'_>,
    options: &PersistOptions,
    no_lock: NoLockKept,
) -> Result<WrittenFiles, CommandError> {
    within_project(storage, core::iter::once(file.path))?;
    if options.keeps_copies {
        return Err(built(
            codes::INVALID_ARGUMENTS,
            "a write of one file without copy keeps no copy: replace_files keeps them".to_owned(),
        ));
    }
    replace_alone(storage, file, options, no_lock)
}

/// Writes `file` alone without a copy, an interrupted write of it settled first; on a disk that
/// keeps no lock, as `no_lock` says.
fn replace_alone(
    storage: &mut StorageCalls<'_>,
    file: &FileWrite<'_>,
    options: &PersistOptions,
    no_lock: NoLockKept,
) -> Result<WrittenFiles, CommandError> {
    let (resumed, unreadable_records) =
        settle_interrupted(storage, &[file.path], options, no_lock)?;
    let unlocked = put_by_own_temporary(storage, file, options, no_lock)?;
    Ok(WrittenFiles {
        unlocked,
        resumed,
        unreadable_records,
        files: vec![WrittenFile {
            path: file.path.clone(),
            bytes: u64::try_from(file.bytes.len()).unwrap_or(u64::MAX),
            hash: ContentHash::of(file.bytes),
            backup: None,
        }],
        ..WrittenFiles::default()
    })
}

/// Writes a file of one writer, a checkpoint, without keeping a copy of what it replaces
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.6, §3.7.1): no resume record, none looked for, no reading of its
/// previous version. Its
/// temporary is written under its lock (synced per `persist.sync`), renamed onto it, its
/// folder synced per `persist.sync`. Cut, it leaves the new file, or the previous one and
/// an orphan temporary. `listed`: the names of its folder, read by the caller; the orphan
/// temporaries of this file among them go first. Such a file has one writer at a time (a
/// checkpoint, its job): a temporary of its name is a write of its own cut before. A write
/// or a rename that fails (a full disk) erases its temporary at once.
pub(crate) fn write_without_copy(
    storage: &mut StorageCalls<'_>,
    file: &FileWrite<'_>,
    listed: &[String],
    options: &PersistOptions,
) -> Result<(), CommandError> {
    for name in listed {
        if batch_of_temporary(name, file.path.file_name()).is_none() {
            continue;
        }
        if let Some(orphan) = file.path.sibling(name)
            && let Err(error) = storage.remove(&orphan)
            && error.waiting
        {
            return Err(io(error));
        }
    }
    put_by_own_temporary(storage, file, options, NoLockKept::Refused).map(drop)
}

/// Puts `file` in place through a temporary of a batch of its own (`put_by_temporary`); on a disk
/// that keeps no lock, as `no_lock` says: whether its temporary was written without its lock.
fn put_by_own_temporary(
    storage: &mut StorageCalls<'_>,
    file: &FileWrite<'_>,
    options: &PersistOptions,
    no_lock: NoLockKept,
) -> Result<bool, CommandError> {
    let sync = options.sync == PersistSync::Full;
    let temp_name = temporary_name(file.path.file_name(), &storage.next_batch_name());
    let temp = file
        .path
        .sibling(&temp_name)
        .ok_or_else(|| bad_path(&temp_name))?;
    put_through(storage, file, &temp, (sync, options.cut), no_lock).map_err(io)
}

/// Puts `file` in place through `temp`, its temporary ([`temporary_name`]): written under its
/// lock, renamed onto the file, then the folder synced; the bytes and the folder synced when
/// `sync`. The file is never seen half written; a write or a rename that fails erases the
/// temporary at once, and the error is that of the failure. `cut`: where a test cuts the write.
pub fn put_by_temporary(
    storage: &mut StorageCalls<'_>,
    file: &FileWrite<'_>,
    temp: &StoragePath,
    sync_and_cut: (bool, Option<CutPoint>),
) -> Result<(), StorageError> {
    put_through(storage, file, temp, sync_and_cut, NoLockKept::Refused).map(drop)
}

/// [`put_by_temporary`]; on a disk that keeps no lock, as `no_lock` says: whether `temp` was
/// written without its lock.
fn put_through(
    storage: &mut StorageCalls<'_>,
    file: &FileWrite<'_>,
    temp: &StoragePath,
    (sync, cut): (bool, Option<CutPoint>),
    no_lock: NoLockKept,
) -> Result<bool, StorageError> {
    let unlocked = match storage.write_holding_lock(temp, file.bytes, sync) {
        Ok(true) => false,
        Ok(false) => {
            return Err(StorageError::failed(
                temp,
                String::from("another writer holds it"),
            ));
        }
        Err(failure) if no_lock.passes_over(&failure) => {
            // The disk keeps no lock, and the write is declared for one: its temporary written
            // without it.
            if let Err(failure) = storage.write(temp, file.bytes, sync) {
                if failure.waiting {
                    return Err(failure);
                }
                return Err(erase_failed_temporary(storage, temp, failure));
            }
            true
        }
        Err(failure) => return Err(erase_failed_temporary(storage, temp, failure)),
    };
    if cut == Some(CutPoint::AfterTemporaries) {
        return Ok(unlocked);
    }
    if let Err(failure) = storage.rename(temp, file.path, sync) {
        if failure.waiting {
            return Err(failure);
        }
        storage.release_lock(temp);
        return Err(erase_failed_temporary(storage, temp, failure));
    }
    storage.release_lock(temp);
    if matches!(
        cut,
        Some(CutPoint::AfterFirstRename | CutPoint::AfterLastRename)
    ) {
        return Ok(unlocked);
    }
    if sync {
        storage.sync_folder(&file.path.folder())?;
    }
    Ok(unlocked)
}

/// The temporary `temp` of a write that failed, erased at once; the error of the write,
/// or the wait on the storage of its erasing.
fn erase_failed_temporary(
    storage: &mut StorageCalls<'_>,
    temp: &StoragePath,
    failure: StorageError,
) -> StorageError {
    match storage.remove(temp) {
        Err(error) if error.waiting => error,
        _ => failure,
    }
}

/// The refusal of a write or a removal of `paths` when a file of the project is a link, or lies in
/// a folder that is one, whose target is out of the folder of the project
/// (`command.link_outside_project`): asked before any effect, so nothing is touched. A project
/// received from elsewhere may hold a link to a file of the person; the files of the other roots
/// are not asked.
fn within_project<'p>(
    storage: &StorageReads<'_>,
    paths: impl IntoIterator<Item = &'p StoragePath>,
) -> Result<(), CommandError> {
    for path in paths {
        if let Some(place) = storage.link_out_of_project(path).map_err(io)? {
            return Err(built(
                codes::LINK_OUTSIDE_PROJECT,
                format!(
                    "{} leads by a link to {place}, out of the folder of the project or onto a file of settings or a kept copy: no file is written or removed there by a link, and nothing is touched",
                    path.to_text()
                ),
            ));
        }
    }
    Ok(())
}

/// The error of a write that can neither complete nor roll back.
fn torn(batch: &str) -> CommandError {
    CommandError::built(
        codes::WRITE_TORN,
        &TORN,
        format!(
            "the interrupted write {batch} can neither complete nor roll back; nothing was touched"
        ),
        vec![("batch", t3dd_base::BuiltDetail::Text(batch.to_owned()))],
    )
}

/// The template of a torn write: what to call next.
static TORN: t3dd_base::MessageTemplate = t3dd_base::MessageTemplate::checked(
    "{what}",
    &["what"],
    Some(
        "restore a kept copy, or keep the disk as it is: persist.pending.resume with its batch and accept: true",
    ),
    Some("backup.restore"),
);

/// Files in memory, with a point of failure for the tests: the promise of `persist` proved
/// without a disk. Answers at once by default; `answer_later` makes every operation give a
/// ticket that ends only at `release`, as a slow disk or the web would. For the tests and the
/// test host. Its levers of the tests (what makes an operation fail, answer later, or counts
/// them) are aids of tests, under the two barriers of the option `test-support`
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/010-commandes-api-publique.md §4): the type and its operations ship, the levers
/// never.
#[derive(Default)]
pub struct MemoryStorage {
    files: Mutex<BTreeMap<StoragePath, Vec<u8>>>,
    /// What the levers of the tests set and count; absent from a shipped build.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    levers: TestLevers,
    pending: PendingNames,
}

/// What the levers of the tests of a `MemoryStorage` set and count, in one place under the
/// two barriers of the option `test-support` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/010-commandes-api-publique.md §4): a shipped build holds none of it, and its operations take no lock
/// nor atomic for it.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
#[derive(Default)]
struct TestLevers {
    /// The locks held as another writer would (`hold_lock`).
    locked: Mutex<Vec<StoragePath>>,
    /// Locks as some systems take them: held until dropped, refusing another lock and any
    /// reading of their file (`exclusive_locks`).
    exclusive: AtomicBool,
    /// The files whose lock is held, in that mode.
    taken: std::sync::Arc<Mutex<Vec<StoragePath>>>,
    /// The writes after which every write fails (`fail_writes_after`; 0: never).
    fail_writes_after: AtomicU64,
    /// The writes counted against that limit.
    writes: AtomicU64,
    /// Every operation answers later, at `release` (`answer_later`).
    later: AtomicBool,
    /// An operation that answers later is applied when its answer is released, not when it
    /// is begun: the order the tests see is the order of the answers.
    at_release: AtomicBool,
    /// The operations begun, all modes.
    begun: AtomicU64,
    /// The lists of the folder of the resume records (`pending/`), all modes.
    pending_lists: AtomicU64,
    /// The locks tried alone (`try_lock`), taken or not: those of a locked write apart.
    locks_tried: AtomicU64,
    /// The removals of the files whose names end so fail (`""` for all).
    fail_removes: Mutex<Option<String>>,
    /// The folder whose synchronisation fails (`fail_folder_sync`).
    fail_folder_sync: Mutex<Option<StoragePath>>,
    /// Two names that differ by their case alone name one file (`ignore_case`).
    ignore_case: AtomicBool,
    /// The last ticket given to an operation that answers later.
    next_ticket: AtomicU64,
    /// Operations begun later: their ticket, wake, and answer or operation, until released.
    held: Mutex<Vec<(StorageTicket, StorageWake, HeldOp)>>,
    /// Operations released, until taken.
    finished: Mutex<Vec<(StorageTicket, StorageResult)>>,
    /// Wakes of the operations released, until collected.
    wakes: Mutex<Vec<StorageWake>>,
}

impl MemoryStorage {
    /// An empty storage.
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes every write after the `count`-th fail (0: never).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn fail_writes_after(&self, count: u64) {
        self.levers
            .fail_writes_after
            .store(count, Ordering::Relaxed);
        self.levers.writes.store(0, Ordering::Relaxed);
    }

    /// Makes the locks exclusive, as some systems take them: a lock is held until dropped,
    /// and a file locked refuses another lock and any reading.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn exclusive_locks(&self, exclusive: bool) {
        self.levers.exclusive.store(exclusive, Ordering::Relaxed);
    }

    /// Applies an operation that answers later when its answer is released (`true`), or
    /// when it is begun (`false`, the default).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn apply_at_release(&self, at_release: bool) {
        self.levers.at_release.store(at_release, Ordering::Relaxed);
    }

    /// The operations begun so far.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn begun(&self) -> u64 {
        self.levers.begun.load(Ordering::Relaxed)
    }

    /// The lists of the folder of the resume records (`pending/`) so far.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn listed(&self) -> u64 {
        self.levers.pending_lists.load(Ordering::Relaxed)
    }

    /// The locks tried alone so far (`try_lock`), taken or not.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn locks_tried(&self) -> u64 {
        self.levers.locks_tried.load(Ordering::Relaxed)
    }

    /// The answers not yet taken: held, or released and never taken.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn unanswered(&self) -> usize {
        self.held()
            + self
                .levers
                .finished
                .lock()
                .map(|finished| finished.len())
                .unwrap_or_default()
    }

    /// Makes every operation answer later (`true`) or at once (`false`).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn answer_later(&self, later: bool) {
        self.levers.later.store(later, Ordering::Relaxed);
    }

    /// Ends every operation begun later: their wakes are announced. The number ended.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn release(&self) -> usize {
        let held = self
            .levers
            .held
            .lock()
            .map(|mut held| core::mem::take(&mut *held))
            .unwrap_or_default();
        let count = held.len();
        // Applied now, in the order begun, the operations held whole.
        let answered: Vec<_> = held
            .into_iter()
            .map(|(ticket, wake, op)| {
                let answer = match op {
                    HeldOp::Answered(answer) => answer,
                    HeldOp::Whole(op) => self.apply(op.as_op()),
                };
                (ticket, wake, answer)
            })
            .collect();
        if let (Ok(mut finished), Ok(mut wakes)) =
            (self.levers.finished.lock(), self.levers.wakes.lock())
        {
            for (ticket, wake, answer) in answered {
                finished.push((ticket, answer));
                wakes.push(wake);
            }
        }
        count
    }

    /// The operations begun later and not yet released.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn held(&self) -> usize {
        self.levers
            .held
            .lock()
            .map(|held| held.len())
            .unwrap_or_default()
    }

    /// Every file and its bytes.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn snapshot(&self) -> BTreeMap<StoragePath, Vec<u8>> {
        self.files
            .lock()
            .map(|files| files.clone())
            .unwrap_or_default()
    }

    /// The bytes of a file, now.
    pub fn read(&self, path: &StoragePath) -> Result<Vec<u8>, StorageError> {
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        if self.levers.exclusive.load(Ordering::Relaxed)
            && self
                .levers
                .taken
                .lock()
                .map_err(|_| Self::poisoned(path))?
                .contains(path)
        {
            return Err(StorageError::failed(
                path,
                "the file is locked by another handle".to_owned(),
            ));
        }
        let files = self.files.lock().map_err(|_| Self::poisoned(path))?;
        files.get(path).cloned().ok_or_else(|| not_found(path))
    }

    /// Writes a file, now.
    pub fn write(&self, path: &StoragePath, bytes: &[u8]) -> Result<(), StorageError> {
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        self.count_write(path)?;
        let mut files = self.files.lock().map_err(|_| Self::poisoned(path))?;
        files.insert(path.clone(), bytes.to_vec());
        Ok(())
    }

    /// Removes a file, now.
    pub fn remove(&self, path: &StoragePath) -> Result<(), StorageError> {
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        if self.removal_fails(path) {
            return Err(StorageError::failed(path, "failure of test".to_owned()));
        }
        let mut files = self.files.lock().map_err(|_| Self::poisoned(path))?;
        files.remove(path);
        Ok(())
    }

    /// Whether a file exists, now.
    pub fn exists(&self, path: &StoragePath) -> bool {
        self.files
            .lock()
            .is_ok_and(|files| files.contains_key(path))
    }

    /// The names of the files of a folder, now.
    pub fn list(&self, folder: &StoragePath) -> Result<Vec<String>, StorageError> {
        let files = self.files.lock().map_err(|_| Self::poisoned(folder))?;
        // The root lists the files at the root.
        let prefix = if folder.relative.is_empty() {
            String::new()
        } else {
            format!("{}/", folder.relative)
        };
        Ok(files
            .keys()
            .filter(|path| path.root == folder.root)
            .filter_map(|path| path.relative.strip_prefix(&prefix))
            .filter(|rest| !rest.contains('/'))
            .map(str::to_owned)
            .collect())
    }

    /// The names of the folders a folder holds, now.
    pub fn list_folders(&self, folder: &StoragePath) -> Result<Vec<String>, StorageError> {
        let files = self.files.lock().map_err(|_| Self::poisoned(folder))?;
        let prefix = if folder.relative.is_empty() {
            String::new()
        } else {
            format!("{}/", folder.relative)
        };
        let mut names: Vec<String> = files
            .keys()
            .filter(|path| path.root == folder.root)
            .filter_map(|path| path.relative.strip_prefix(&prefix))
            .filter_map(|rest| rest.split_once('/').map(|(first, _)| first.to_owned()))
            .collect();
        names.dedup();
        Ok(names)
    }

    /// Makes every removal fail (`true`), for the tests of a point that cannot be erased.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn fail_removes(&self, fail: bool) {
        self.fail_removes_ending(fail.then_some(""));
    }

    /// Makes the removals of the files whose names end with `ending` fail (`None`: none).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn fail_removes_ending(&self, ending: Option<&str>) {
        if let Ok(mut failing) = self.levers.fail_removes.lock() {
            *failing = ending.map(str::to_owned);
        }
    }

    /// Makes the synchronisation of `folder` fail (`None`: none fails).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn fail_folder_sync(&self, folder: Option<StoragePath>) {
        if let Ok(mut failing) = self.levers.fail_folder_sync.lock() {
            *failing = folder;
        }
    }

    /// Answers, asked whether two paths name one file, as a disk that ignores the case of the
    /// names.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn ignore_case(&self, ignore: bool) {
        self.levers.ignore_case.store(ignore, Ordering::Relaxed);
    }

    /// Holds the lock of `path` as another writer would, for the tests of orphans.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn hold_lock(&self, path: &StoragePath) {
        if let Ok(mut locked) = self.levers.locked.lock() {
            locked.push(path.clone());
        }
    }

    fn apply(&self, op: StorageOp<'_>) -> StorageResult {
        match op {
            StorageOp::Read(path) => self.read(path).map(StorageAnswer::Bytes),
            StorageOp::ReadAtMost { path, max_bytes } => self.read(path).map(|mut bytes| {
                bytes.truncate(max_bytes.saturating_add(1));
                StorageAnswer::Bytes(bytes)
            }),
            StorageOp::Write { path, bytes, .. } => {
                self.write(path, bytes).map(|()| StorageAnswer::Done)
            }
            StorageOp::Rename { from, to, .. } => {
                #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
                self.count_write(to)?;
                let mut files = self.files.lock().map_err(|_| Self::poisoned(from))?;
                let bytes = files.remove(from).ok_or_else(|| not_found(from))?;
                files.insert(to.clone(), bytes);
                Ok(StorageAnswer::Done)
            }
            StorageOp::Remove(path) => self.remove(path).map(|()| StorageAnswer::Done),
            StorageOp::Exists(path) => Ok(StorageAnswer::Flag(self.exists(path))),
            StorageOp::SameFile { one, other } => {
                Ok(StorageAnswer::Flag(self.same_file(one, other)))
            }
            // Every root of a storage in memory is there: it holds its files, no folder.
            StorageOp::RootExists(_) => Ok(StorageAnswer::Flag(true)),
            StorageOp::List(folder) => {
                #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
                if folder.root == StorageRoot::Backup && folder.relative == PENDING_FOLDER {
                    self.levers.pending_lists.fetch_add(1, Ordering::Relaxed);
                }
                self.list(folder).map(StorageAnswer::Names)
            }
            StorageOp::ListFolders(folder) => self.list_folders(folder).map(StorageAnswer::Names),
            // No date: what is in memory keeps none.
            StorageOp::Facts(path) => self.read(path).map(|bytes| {
                StorageAnswer::Facts(FileFacts {
                    len: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
                    modified: None,
                })
            }),
            // No folder without a file in it here: an empty one is already gone.
            StorageOp::RemoveFolder(folder) => {
                if self.list(folder)?.is_empty() && self.list_folders(folder)?.is_empty() {
                    Ok(StorageAnswer::Done)
                } else {
                    Err(StorageError::failed(
                        folder,
                        "the folder is not empty".to_owned(),
                    ))
                }
            }
            StorageOp::LinkOrCopy { from, to, .. } => {
                let bytes = self.read(from)?;
                self.write(to, &bytes).map(|()| StorageAnswer::Done)
            }
            StorageOp::SyncFolder(folder) => self.sync_folder(folder).map(|()| StorageAnswer::Done),
        }
    }

    /// Syncs nothing: no file here outlives the process.
    #[cfg(not(any(test, all(feature = "test-support", debug_assertions))))]
    fn sync_folder(&self, _folder: &StoragePath) -> Result<(), StorageError> {
        Ok(())
    }

    /// Syncs nothing, or fails for the folder `fail_folder_sync` names.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    fn sync_folder(&self, folder: &StoragePath) -> Result<(), StorageError> {
        let failing = self.levers.fail_folder_sync.lock();
        if failing.is_ok_and(|failing| failing.as_ref() == Some(folder)) {
            return Err(StorageError::failed(folder, "failure of test".to_owned()));
        }
        Ok(())
    }

    /// Whether the two paths name one file that exists: names told apart by their case.
    #[cfg(not(any(test, all(feature = "test-support", debug_assertions))))]
    fn same_file(&self, one: &StoragePath, other: &StoragePath) -> bool {
        one == other && self.exists(one)
    }

    /// Whether the two paths name one file that exists: names told apart by their case, unless
    /// `ignore_case` says otherwise.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    fn same_file(&self, one: &StoragePath, other: &StoragePath) -> bool {
        let same = one == other
            || (self.levers.ignore_case.load(Ordering::Relaxed)
                && one.root == other.root
                && one.relative.to_lowercase() == other.relative.to_lowercase());
        same && (self.exists(one) || self.exists(other))
    }

    /// Whether the removal of `path` fails, as `fail_removes_ending` asked.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    fn removal_fails(&self, path: &StoragePath) -> bool {
        self.levers.fail_removes.lock().is_ok_and(|ending| {
            ending
                .as_ref()
                .is_some_and(|ending| path.relative.ends_with(ending.as_str()))
        })
    }

    /// Counts a write against the limit of `fail_writes_after`: past it, the write fails.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    fn count_write(&self, path: &StoragePath) -> Result<(), StorageError> {
        let limit = self.levers.fail_writes_after.load(Ordering::Relaxed);
        let done = self.levers.writes.fetch_add(1, Ordering::Relaxed);
        if limit != 0 && done >= limit {
            return Err(StorageError::failed(path, "failure of test".to_owned()));
        }
        Ok(())
    }

    /// Takes the lock of `path`: `None` when another holder has it.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    fn lock_file(&self, path: &StoragePath) -> Result<Option<StorageLock>, StorageError> {
        if self
            .levers
            .locked
            .lock()
            .map_err(|_| Self::poisoned(path))?
            .contains(path)
        {
            return Ok(None);
        }
        if self.levers.exclusive.load(Ordering::Relaxed) {
            let mut taken = self.levers.taken.lock().map_err(|_| Self::poisoned(path))?;
            if taken.contains(path) {
                return Ok(None);
            }
            taken.push(path.clone());
            return Ok(Some(StorageLock::new(Box::new(MemoryLock {
                held: Some((std::sync::Arc::clone(&self.levers.taken), path.clone())),
            }))));
        }
        Ok(Some(StorageLock::new(Box::new(MemoryLock { held: None }))))
    }

    /// Takes the lock of a file: without the levers, no other holder ever has it.
    #[cfg(not(any(test, all(feature = "test-support", debug_assertions))))]
    fn lock_file(&self, _path: &StoragePath) -> Result<Option<StorageLock>, StorageError> {
        Ok(Some(StorageLock::new(Box::new(MemoryLock { held: None }))))
    }

    fn poisoned(path: &StoragePath) -> StorageError {
        StorageError::failed(path, "the storage of test is poisoned".to_owned())
    }
}

/// A file that does not exist.
fn not_found(path: &StoragePath) -> StorageError {
    StorageError {
        not_found: true,
        ..StorageError::failed(path, "no such file".to_owned())
    }
}

/// The lock of a file of a `MemoryStorage`: freed when dropped. With exclusive locks, the
/// table it is held in, and its file.
struct MemoryLock {
    held: Option<(std::sync::Arc<Mutex<Vec<StoragePath>>>, StoragePath)>,
}

impl Drop for MemoryLock {
    fn drop(&mut self) {
        if let Some((taken, path)) = self.held.take()
            && let Ok(mut taken) = taken.lock()
            && let Some(rank) = taken.iter().position(|held| *held == path)
        {
            taken.swap_remove(rank);
        }
    }
}

/// An operation a `MemoryStorage` holds until it releases its answer: answered already, or
/// whole, to apply then.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
enum HeldOp {
    Answered(StorageResult),
    Whole(OwnedOp),
}

/// An operation of storage with what it names copied.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
enum OwnedOp {
    Read(StoragePath),
    ReadAtMost {
        path: StoragePath,
        max_bytes: usize,
    },
    Write {
        path: StoragePath,
        bytes: Vec<u8>,
        sync: bool,
    },
    Rename {
        from: StoragePath,
        to: StoragePath,
        sync: bool,
    },
    Remove(StoragePath),
    Exists(StoragePath),
    SameFile {
        one: StoragePath,
        other: StoragePath,
    },
    RootExists(StorageRoot),
    List(StoragePath),
    ListFolders(StoragePath),
    Facts(StoragePath),
    RemoveFolder(StoragePath),
    LinkOrCopy {
        from: StoragePath,
        to: StoragePath,
        sync: bool,
    },
    SyncFolder(StoragePath),
}

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
impl OwnedOp {
    fn of(op: StorageOp<'_>) -> Self {
        match op {
            StorageOp::Read(path) => Self::Read(path.clone()),
            StorageOp::ReadAtMost { path, max_bytes } => Self::ReadAtMost {
                path: path.clone(),
                max_bytes,
            },
            StorageOp::Write { path, bytes, sync } => Self::Write {
                path: path.clone(),
                bytes: bytes.to_vec(),
                sync,
            },
            StorageOp::Rename { from, to, sync } => Self::Rename {
                from: from.clone(),
                to: to.clone(),
                sync,
            },
            StorageOp::Remove(path) => Self::Remove(path.clone()),
            StorageOp::Exists(path) => Self::Exists(path.clone()),
            StorageOp::SameFile { one, other } => Self::SameFile {
                one: one.clone(),
                other: other.clone(),
            },
            StorageOp::RootExists(root) => Self::RootExists(root),
            StorageOp::List(folder) => Self::List(folder.clone()),
            StorageOp::ListFolders(folder) => Self::ListFolders(folder.clone()),
            StorageOp::Facts(path) => Self::Facts(path.clone()),
            StorageOp::RemoveFolder(folder) => Self::RemoveFolder(folder.clone()),
            StorageOp::LinkOrCopy { from, to, sync } => Self::LinkOrCopy {
                from: from.clone(),
                to: to.clone(),
                sync,
            },
            StorageOp::SyncFolder(folder) => Self::SyncFolder(folder.clone()),
        }
    }

    fn as_op(&self) -> StorageOp<'_> {
        match self {
            Self::Read(path) => StorageOp::Read(path),
            Self::ReadAtMost { path, max_bytes } => StorageOp::ReadAtMost {
                path,
                max_bytes: *max_bytes,
            },
            Self::Write { path, bytes, sync } => StorageOp::Write {
                path,
                bytes,
                sync: *sync,
            },
            Self::Rename { from, to, sync } => StorageOp::Rename {
                from,
                to,
                sync: *sync,
            },
            Self::Remove(path) => StorageOp::Remove(path),
            Self::Exists(path) => StorageOp::Exists(path),
            Self::SameFile { one, other } => StorageOp::SameFile { one, other },
            Self::RootExists(root) => StorageOp::RootExists(*root),
            Self::List(folder) => StorageOp::List(folder),
            Self::ListFolders(folder) => StorageOp::ListFolders(folder),
            Self::Facts(path) => StorageOp::Facts(path),
            Self::RemoveFolder(folder) => StorageOp::RemoveFolder(folder),
            Self::LinkOrCopy { from, to, sync } => StorageOp::LinkOrCopy {
                from,
                to,
                sync: *sync,
            },
            Self::SyncFolder(folder) => StorageOp::SyncFolder(folder),
        }
    }
}

impl StorageBackend for MemoryStorage {
    fn holds_root(&self, _root: StorageRoot) -> bool {
        true
    }

    /// No file here is a link.
    fn link_out_of_project(&self, _path: &StoragePath) -> Result<Option<String>, StorageError> {
        Ok(None)
    }

    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    fn begin(&self, op: StorageOp<'_>, wake: StorageWake) -> StorageStart {
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        self.levers.begun.fetch_add(1, Ordering::Relaxed);
        if !self.levers.later.load(Ordering::Relaxed) {
            return StorageStart::Ready(self.apply(op));
        }
        let held_op = if self.levers.at_release.load(Ordering::Relaxed) {
            HeldOp::Whole(OwnedOp::of(op))
        } else {
            HeldOp::Answered(self.apply(op))
        };
        let ticket = StorageTicket(self.levers.next_ticket.fetch_add(1, Ordering::Relaxed) + 1);
        match self.levers.held.lock() {
            Ok(mut held) => {
                held.push((ticket, wake, held_op));
                StorageStart::Later(ticket)
            }
            Err(_) => StorageStart::Ready(match held_op {
                HeldOp::Answered(answer) => answer,
                HeldOp::Whole(op) => self.apply(op.as_op()),
            }),
        }
    }

    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    fn take(&self, ticket: StorageTicket) -> Option<StorageResult> {
        let mut finished = self.levers.finished.lock().ok()?;
        let rank = finished.iter().position(|(done, _)| *done == ticket)?;
        Some(finished.swap_remove(rank).1)
    }

    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    fn woken(&self, out: &mut dyn FnMut(StorageWake)) {
        let wakes = self
            .levers
            .wakes
            .lock()
            .map(|mut wakes| core::mem::take(&mut *wakes))
            .unwrap_or_default();
        for wake in wakes {
            out(wake);
        }
    }

    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    fn answers_at_once(&self) -> bool {
        !self.levers.later.load(Ordering::Relaxed)
    }

    // Without the levers, every operation answers at once: no ticket, no wake, no lock.
    #[cfg(not(any(test, all(feature = "test-support", debug_assertions))))]
    fn begin(&self, op: StorageOp<'_>, _wake: StorageWake) -> StorageStart {
        StorageStart::Ready(self.apply(op))
    }

    #[cfg(not(any(test, all(feature = "test-support", debug_assertions))))]
    fn take(&self, _ticket: StorageTicket) -> Option<StorageResult> {
        None
    }

    #[cfg(not(any(test, all(feature = "test-support", debug_assertions))))]
    fn woken(&self, _out: &mut dyn FnMut(StorageWake)) {}

    #[cfg(not(any(test, all(feature = "test-support", debug_assertions))))]
    fn answers_at_once(&self) -> bool {
        true
    }

    fn pending_names(&self) -> Option<&PendingNames> {
        Some(&self.pending)
    }

    fn try_lock(&self, path: &StoragePath) -> Result<Option<StorageLock>, StorageError> {
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        self.levers.locks_tried.fetch_add(1, Ordering::Relaxed);
        self.lock_file(path)
    }

    fn create_locked(
        &self,
        path: &StoragePath,
        attempts: u32,
    ) -> Result<StorageLock, StorageError> {
        lock_attempts_checked(path, attempts)?;
        // The file and its lock in one hold of the files: never seen unheld: nothing made
        // aside, nothing to attempt again.
        let mut files = self.files.lock().map_err(|_| Self::poisoned(path))?;
        if files.contains_key(path) {
            return Err(StorageError::failed(path, "the file exists".to_owned()));
        }
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        let held = if self.levers.exclusive.load(Ordering::Relaxed) {
            let mut taken = self.levers.taken.lock().map_err(|_| Self::poisoned(path))?;
            taken.push(path.clone());
            Some((std::sync::Arc::clone(&self.levers.taken), path.clone()))
        } else {
            None
        };
        // Without the levers, a lock is never exclusive: nothing to hold.
        #[cfg(not(any(test, all(feature = "test-support", debug_assertions))))]
        let held = None;
        files.insert(path.clone(), Vec::new());
        Ok(StorageLock::new(Box::new(MemoryLock { held })))
    }

    fn write_locked(
        &self,
        path: &StoragePath,
        bytes: &[u8],
        _sync: bool,
    ) -> Result<Option<StorageLock>, StorageError> {
        let Some(lock) = self.lock_file(path)? else {
            return Ok(None);
        };
        self.write(path, bytes)?;
        Ok(Some(lock))
    }
}

#[cfg(not(target_family = "wasm"))]
mod native {
    //! The files of the native platforms: `std::fs` in a blocking task, the synchronisation
    //! of `persist.sync` per platform (`File::sync_all` is a full flush on Apple systems).

    use std::ffi::{OsStr, OsString};
    use std::fs::{self, File, OpenOptions};
    use std::io::{Read, Seek, SeekFrom, Write};
    use std::path::{Component, Path, PathBuf};
    use std::sync::{Arc, Mutex, Weak};

    use t3dd_base::{DiskForm, disk_root};

    use super::{
        FileFacts, PendingNames, StorageAnswer, StorageBackend, StorageError, StorageLock,
        StorageOp, StoragePath, StorageResult, StorageRoot, StorageStart, StorageTicket,
        StorageWake, lock_attempts_checked,
    };

    /// The files of the native platforms, each root at a folder given by the host.
    pub struct NativeFiles {
        roots: Vec<(StorageRoot, PathBuf)>,
        pending: PendingNames,
        /// The files written under a lock still held (`write_locked`), each by the handle that
        /// holds it: a copy onto another disk reads such a file through that handle, since on
        /// Windows a lock refuses the reading of any other handle, even of this process.
        held: Mutex<Vec<(PathBuf, Weak<File>)>>,
    }

    impl NativeFiles {
        /// The folders of the roots; a root not given refuses its paths.
        pub fn new(roots: Vec<(StorageRoot, PathBuf)>) -> Self {
            Self {
                roots,
                pending: PendingNames::default(),
                held: Mutex::new(Vec::new()),
            }
        }

        /// The folder of `root`, when the host gave one.
        fn folder_of(&self, root: StorageRoot) -> Option<&PathBuf> {
            self.roots
                .iter()
                .find(|(given, _)| *given == root)
                .map(|(_, folder)| folder)
        }

        fn path(&self, path: &StoragePath) -> Result<PathBuf, StorageError> {
            let root = self.folder_of(path.root).ok_or_else(|| {
                StorageError::failed(
                    path,
                    format!("no folder for the root {}", path.root.as_str()),
                )
            })?;
            Ok(path
                .relative
                .split('/')
                .fold(root.clone(), |acc, part| acc.join(part)))
        }
    }

    fn error(path: &Path, error: &std::io::Error) -> StorageError {
        StorageError {
            path: path.display().to_string(),
            cause: error.to_string(),
            not_found: error.kind() == std::io::ErrorKind::NotFound,
            waiting: false,
            keeps_no_lock: false,
        }
    }

    /// The refusal of the lock of the file at `path`, for `failure`: said of a disk that keeps no
    /// lock when the system says so (`t3dd_base::keeps_no_lock`).
    fn lock_refused(path: &Path, failure: &std::io::Error) -> StorageError {
        StorageError {
            keeps_no_lock: t3dd_base::keeps_no_lock(failure),
            ..error(path, failure)
        }
    }

    /// Makes the folder of `path`, and those that hold it; when `sync`, the entry of each folder
    /// made is synced in the folder that holds it, the highest first: a file synced in a folder
    /// whose own entry is lost by a cut of the power is lost with it (`fsync(2)`).
    fn make_parent(path: &Path, sync: bool) -> Result<(), StorageError> {
        let Some(parent) = path.parent() else {
            return Ok(());
        };
        let missing: Vec<&Path> = if sync {
            parent
                .ancestors()
                .take_while(|folder| !folder.as_os_str().is_empty() && !folder.is_dir())
                .collect()
        } else {
            Vec::new()
        };
        fs::create_dir_all(parent).map_err(|failure| error(parent, &failure))?;
        for made in missing.iter().rev() {
            if let Some(holder) = made.parent() {
                sync_entries(holder)?;
            }
        }
        Ok(())
    }

    /// Syncs the entries of the folder `real` (macOS, Linux); nothing when it is absent.
    fn sync_entries(real: &Path) -> Result<(), StorageError> {
        if cfg!(windows) {
            // No synchronisation of a folder exists on Windows.
            return Ok(());
        }
        // The folder a relative path of one name lies in.
        let real = if real.as_os_str().is_empty() {
            Path::new(".")
        } else {
            real
        };
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        crate::test_support::note_folder_synced(real);
        match File::open(real) {
            Ok(file) => file.sync_all().map_err(|failure| error(real, &failure)),
            Err(failure) if failure.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(failure) => Err(error(real, &failure)),
        }
    }

    /// Fixed (standard): the most links Windows follows in one path, more than macOS (32) and
    /// Linux (40) do. A path that asks more is one no system opens.
    const MOST_LINKS: u32 = 63;

    /// How a path is resolved: by the system ([`final_path`]), or by a system of a test.
    type Resolve<'a> = dyn Fn(&Path) -> std::io::Result<PathBuf> + 'a;

    /// The final path of the file at `path`, its links followed, each name as the disk holds it
    /// where the system says it.
    fn final_path(path: &Path) -> std::io::Result<PathBuf> {
        final_path_by(path, &|path| fs::canonicalize(path))
    }

    /// [`final_path`], asked of `system` first. Windows opens the files of some volumes (a RAM
    /// disk, a virtual disk, some network shares) without telling their final path: a file that is
    /// there and whose path the system refuses to tell is resolved link by link ([`walked`]). Any
    /// other refusal is given back.
    pub(super) fn final_path_by(path: &Path, system: &Resolve<'_>) -> std::io::Result<PathBuf> {
        system(path).or_else(|refusal| {
            if fs::metadata(path).is_ok() {
                walked(path)
            } else {
                Err(refusal)
            }
        })
    }

    /// The final path of the file at `path`, name after name from its root: each link read and
    /// followed, each name as its folder lists it, the root in the form the system gives
    /// ([`DiskForm::Long`]). A short name of Windows (`PROGRA~1`) stays as asked: the standard
    /// library tells no long one.
    fn walked(path: &Path) -> std::io::Result<PathBuf> {
        let parts_of = |path: &Path| -> Vec<OsString> {
            let parts = path.components().rev();
            parts.map(|part| part.as_os_str().to_owned()).collect()
        };
        let mut left = parts_of(&std::path::absolute(path)?);
        let mut at = PathBuf::new();
        let mut links = 0;
        while let Some(part) = left.pop() {
            match Path::new(&part).components().next() {
                Some(Component::Normal(name)) => {
                    let next = at.join(name);
                    if !fs::symlink_metadata(&next)?.is_symlink() {
                        at.push(name_on_disk(&at, name));
                        continue;
                    }
                    links += 1;
                    if links > MOST_LINKS {
                        return Err(std::io::Error::other(format!(
                            "{}: more than {MOST_LINKS} links to follow",
                            path.display()
                        )));
                    }
                    left.extend(parts_of(&fs::read_link(&next)?));
                }
                Some(Component::ParentDir) => {
                    at.pop();
                }
                Some(Component::Prefix(prefix)) => {
                    at = PathBuf::from(disk_root(prefix.kind(), DiskForm::Long));
                }
                Some(Component::RootDir) => at.push(&part),
                Some(Component::CurDir) | None => {}
            }
        }
        Ok(at)
    }

    /// The name of the entry `name` of `folder` as the disk holds it: itself when the folder lists
    /// it, else the entry that differs from it by its case alone; itself when none does, or when
    /// the folder cannot be listed.
    fn name_on_disk(folder: &Path, name: &OsStr) -> OsString {
        let lowered = name.to_string_lossy().to_lowercase();
        let mut other_case = None;
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let listed = entry.file_name();
            if listed == name {
                return listed;
            }
            if listed.to_string_lossy().to_lowercase() == lowered {
                other_case = Some(listed);
            }
        }
        other_case.unwrap_or_else(|| name.to_owned())
    }

    /// The path `real` resolved ([`final_path`]); none when no file is there.
    fn resolved(real: &Path) -> Result<Option<PathBuf>, StorageError> {
        match final_path(real) {
            Ok(resolved) => Ok(Some(resolved)),
            Err(failure) if failure.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(failure) => Err(error(real, &failure)),
        }
    }

    /// Whether two resolved paths name one file that has one name alone: the same device and the
    /// same number, with a single link. Linux gives a name as it was asked, not as the disk
    /// holds it, so that two cases of it stay two texts in a folder that ignores the case. A file
    /// of several names (hard links) is left apart: writing one of them leaves the others.
    #[cfg(unix)]
    fn one_name(one: &Path, other: &Path) -> Result<bool, StorageError> {
        use std::os::unix::fs::MetadataExt;
        let facts = |path: &Path| {
            fs::metadata(path)
                .map(|facts| (facts.dev(), facts.ino(), facts.nlink()))
                .map_err(|failure| error(path, &failure))
        };
        let (first, second) = (facts(one)?, facts(other)?);
        Ok(first == second && first.2 == 1)
    }

    /// Elsewhere the system resolves a path to the names of the disk: the paths compared say all.
    #[cfg(not(unix))]
    fn one_name(_one: &Path, _other: &Path) -> Result<bool, StorageError> {
        Ok(false)
    }

    /// Whether a symbolic link is at `path`, whatever it names.
    fn is_link(path: &Path) -> bool {
        fs::symlink_metadata(path).is_ok_and(|found| found.is_symlink())
    }

    /// The file the symbolic link `real` names; none when `real` is no link, or when its target is
    /// not there: the link is then replaced as a file is.
    fn target_of_link(real: &Path) -> Result<Option<PathBuf>, StorageError> {
        if is_link(real) {
            resolved(real)
        } else {
            Ok(None)
        }
    }

    /// Where `path` lands out of `folder` once the system follows every link, those of the folders
    /// above it too: none when it lies within `folder`; else that place, or `path` itself when no
    /// place can be told (a name that goes up, `..`, below what exists; a link that does not
    /// resolve). The place is the file when it exists, else the nearest folder above it that
    /// exists, resolved, then the names below it. An error when `folder` itself cannot be resolved
    /// (absent, unreadable).
    pub fn landing_out_of(path: &Path, folder: &Path) -> std::io::Result<Option<PathBuf>> {
        landing_out_of_by(path, folder, &final_path)
    }

    /// [`landing_out_of`], each path resolved by `resolve`.
    pub(super) fn landing_out_of_by(
        path: &Path,
        folder: &Path,
        resolve: &Resolve<'_>,
    ) -> std::io::Result<Option<PathBuf>> {
        let root = resolve(folder)?;
        Ok(match resolved_place(path, resolve) {
            Some(place) if place.starts_with(&root) => None,
            Some(place) => Some(place),
            None => Some(path.to_path_buf()),
        })
    }

    /// The place `path` names once the system follows its links; none when it cannot be told.
    pub(crate) fn place_of(path: &Path) -> Option<PathBuf> {
        resolved_place(path, &final_path)
    }

    /// The place `path` names once the system follows its links ([`landing_out_of`]); none when
    /// nothing above it resolves, when a name below what exists goes up, or when a link does not
    /// resolve: it may lead anywhere. A link whose target is not there is passed over: a rename
    /// replaces it.
    fn resolved_place(path: &Path, resolve: &Resolve<'_>) -> Option<PathBuf> {
        for above in path.ancestors() {
            // A relative path of one name lies in the current folder.
            let asked = if above.as_os_str().is_empty() {
                Path::new(".")
            } else {
                above
            };
            let Ok(resolved) = resolve(asked) else {
                // Anything but a link is answered for by the folder that holds it.
                let absent =
                    |failure: std::io::Error| failure.kind() == std::io::ErrorKind::NotFound;
                if is_link(asked) && !fs::metadata(asked).is_err_and(absent) {
                    return None;
                }
                continue;
            };
            let below = path.strip_prefix(above).ok()?;
            return below
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
                .then(|| resolved.join(below));
        }
        None
    }

    /// Puts `from` onto `target`, on another disk, which no rename crosses: its bytes written
    /// beside `target`, synced when `sync`, then renamed onto it, so that it is never seen half
    /// written; then `from` removed. `held`: the handle that holds the lock of `from`, which reads
    /// it, since on Windows a lock refuses the reading of any other handle, even of this process;
    /// none for a file no lock holds, opened then by its path.
    pub(super) fn copied_onto(
        from: &Path,
        held: Option<&File>,
        target: &Path,
        sync: bool,
    ) -> Result<(), StorageError> {
        let aside = aside_of(target);
        let copied = File::create_new(&aside).and_then(|mut made| {
            match held {
                Some(mut read) => {
                    read.seek(SeekFrom::Start(0))?;
                    std::io::copy(&mut read, &mut made)?;
                }
                None => {
                    std::io::copy(&mut File::open(from)?, &mut made)?;
                }
            }
            if sync {
                made.sync_all()?;
            }
            fs::rename(&aside, target)
        });
        if let Err(failure) = copied {
            let _ = fs::remove_file(&aside);
            return Err(error(target, &failure));
        }
        fs::remove_file(from).map_err(|failure| error(from, &failure))
    }

    /// A lock on an open file, released when the file closes: the storage keeps a weak hold on
    /// a file written under its lock, to read it through this handle (`copied_onto`).
    struct FileLock {
        _file: Arc<File>,
    }

    /// The name a file of `real` is made under, aside, before it is renamed onto it: a token
    /// no one else draws.
    pub(super) fn aside_of(real: &Path) -> PathBuf {
        let mut aside = real.as_os_str().to_owned();
        aside.push(format!(
            ".{:0width$x}.new",
            super::fresh_token(),
            width = super::TOKEN_DIGITS
        ));
        PathBuf::from(aside)
    }

    /// What one attempt to hold a file made aside gave.
    pub(super) enum Aside<T> {
        /// Made and held.
        Held(T),
        /// Taken first by another writer: drawn again, while attempts are left; the last
        /// one says why.
        Lost(StorageError),
    }

    /// Runs `make` until what it makes is held, at most `attempts` times, at least one
    /// (`persist.lock_attempts`, checked before): an attempt another writer won is made
    /// again, and the refusal of the last one is given back; any other failure stops at
    /// once.
    pub(super) fn held_within<T>(
        attempts: u32,
        mut make: impl FnMut() -> Result<Aside<T>, StorageError>,
    ) -> Result<T, StorageError> {
        let mut made = make()?;
        for _ in 1..attempts {
            if let Aside::Held(_) = made {
                break;
            }
            made = make()?;
        }
        match made {
            Aside::Held(held) => Ok(held),
            Aside::Lost(lost) => Err(lost),
        }
    }

    /// Renames the file `aside`, made and locked, onto `real`, which must not exist: lost when
    /// another erased it since it was made; any other refusal erases it.
    pub(super) fn onto_its_name(aside: &Path, real: &Path) -> Result<Aside<()>, StorageError> {
        let failure = if real.exists() {
            std::io::Error::from(std::io::ErrorKind::AlreadyExists)
        } else {
            match fs::rename(aside, real) {
                Ok(()) => return Ok(Aside::Held(())),
                Err(failure) if failure.kind() == std::io::ErrorKind::NotFound => {
                    return Ok(Aside::Lost(error(aside, &failure)));
                }
                Err(failure) => failure,
            }
        };
        let _ = fs::remove_file(aside);
        Err(error(real, &failure))
    }

    impl StorageBackend for NativeFiles {
        fn begin(&self, op: StorageOp<'_>, _wake: StorageWake) -> StorageStart {
            StorageStart::Ready(self.run(op))
        }

        fn holds_root(&self, root: StorageRoot) -> bool {
            self.roots.iter().any(|(held, _)| *held == root)
        }

        fn take(&self, _ticket: StorageTicket) -> Option<StorageResult> {
            None
        }

        fn woken(&self, _out: &mut dyn FnMut(StorageWake)) {}

        fn answers_at_once(&self) -> bool {
            true
        }

        fn pending_names(&self) -> Option<&PendingNames> {
            Some(&self.pending)
        }

        fn try_lock(&self, path: &StoragePath) -> Result<Option<StorageLock>, StorageError> {
            let real = self.path(path)?;
            let file = match OpenOptions::new().read(true).open(&real) {
                Ok(file) => file,
                Err(failure) if failure.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(failure) => return Err(error(&real, &failure)),
            };
            match file.try_lock() {
                Ok(()) => Ok(Some(StorageLock::new(Box::new(FileLock {
                    _file: Arc::new(file),
                })))),
                Err(std::fs::TryLockError::WouldBlock) => Ok(None),
                Err(std::fs::TryLockError::Error(failure)) => Err(lock_refused(&real, &failure)),
            }
        }

        fn create_locked(
            &self,
            path: &StoragePath,
            attempts: u32,
        ) -> Result<StorageLock, StorageError> {
            lock_attempts_checked(path, attempts)?;
            let real = self.path(path)?;
            make_parent(&real, false)?;
            // Made aside under a name no one else draws, locked, then renamed onto its
            // name: the lock follows the file, so the name is never seen unheld. The
            // standard library opens a file with the right to rename it while open, on
            // every system. A file made aside that another takes before it is locked (one
            // that harvests what a death left), or takes and erases before it has its name, is
            // left to it: another name is drawn, at most `attempts` times
            // (`persist.lock_attempts`).
            let file = held_within(attempts, || {
                let aside = aside_of(&real);
                let file = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&aside)
                    .map_err(|failure| error(&aside, &failure))?;
                match file.try_lock() {
                    Ok(()) => Ok(match onto_its_name(&aside, &real)? {
                        Aside::Held(()) => Aside::Held(file),
                        Aside::Lost(lost) => Aside::Lost(lost),
                    }),
                    Err(std::fs::TryLockError::WouldBlock) => Ok(Aside::Lost(error(
                        &aside,
                        &std::io::Error::from(std::io::ErrorKind::WouldBlock),
                    ))),
                    Err(std::fs::TryLockError::Error(failure)) => {
                        let _ = fs::remove_file(&aside);
                        Err(lock_refused(&aside, &failure))
                    }
                }
            })?;
            Ok(StorageLock::new(Box::new(FileLock {
                _file: Arc::new(file),
            })))
        }

        fn write_locked(
            &self,
            path: &StoragePath,
            bytes: &[u8],
            sync: bool,
        ) -> Result<Option<StorageLock>, StorageError> {
            self.refuse_out_of_project(path)?;
            let real = self.path(path)?;
            make_parent(&real, sync)?;
            // Opened without emptying it: a file another holder locks is left untouched. Read
            // too: a copy onto another disk reads it through this handle (`copied_onto`).
            let mut file = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&real)
                .map_err(|failure| error(&real, &failure))?;
            match file.try_lock() {
                Ok(()) => {}
                Err(std::fs::TryLockError::WouldBlock) => return Ok(None),
                Err(std::fs::TryLockError::Error(failure)) => {
                    return Err(lock_refused(&real, &failure));
                }
            }
            file.set_len(0).map_err(|failure| error(&real, &failure))?;
            file.write_all(bytes)
                .map_err(|failure| error(&real, &failure))?;
            if sync {
                file.sync_all().map_err(|failure| error(&real, &failure))?;
            }
            let file = Arc::new(file);
            self.hold(real, &file);
            Ok(Some(StorageLock::new(Box::new(FileLock { _file: file }))))
        }

        fn link_out_of_project(&self, path: &StoragePath) -> Result<Option<String>, StorageError> {
            Ok(self
                .out_of_project(path)?
                .map(|place| place.display().to_string()))
        }
    }

    impl NativeFiles {
        /// Keeps a weak hold on `file`, written at `real` under the lock it holds; the holds of
        /// the files closed since are dropped.
        fn hold(&self, real: PathBuf, file: &Arc<File>) {
            if let Ok(mut held) = self.held.lock() {
                held.retain(|(_, kept)| kept.strong_count() > 0);
                held.push((real, Arc::downgrade(file)));
            }
        }

        /// The handle that holds the lock of the file at `real`, while its lock is held.
        pub(super) fn held_handle(&self, real: &Path) -> Option<Arc<File>> {
            let held = self.held.lock().ok()?;
            held.iter()
                .rev()
                .find(|(path, _)| path == real)
                .and_then(|(_, kept)| kept.upgrade())
        }

        /// Where the file `path` of the project lands out of the folder of the project
        /// ([`landing_out_of`]), or where a file of any root lands on a file kept
        /// ([`Self::onto_kept`]); none while the folder of the project is not made: nothing in it
        /// can be a link then.
        fn out_of_project(&self, path: &StoragePath) -> Result<Option<PathBuf>, StorageError> {
            if let Some(place) = self.onto_kept(path)? {
                return Ok(Some(place));
            }
            if path.root != StorageRoot::Project {
                return Ok(None);
            }
            let real = self.path(path)?;
            let Some(folder) = self.folder_of(StorageRoot::Project) else {
                return Ok(None);
            };
            match landing_out_of(&real, folder) {
                Ok(place) => Ok(place),
                Err(failure) if failure.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(failure) => Err(error(folder, &failure)),
            }
        }

        /// The file of settings, of the user or of the copies that `path` reaches by a link while
        /// its own names lead elsewhere: the gate, which reads no disk, could not see it
        /// ([`crate::FilesGuard`]).
        fn onto_kept(&self, path: &StoragePath) -> Result<Option<PathBuf>, StorageError> {
            use crate::files_guard::{KEPT_IN_PROJECT, KEPT_ROOTS, reaches};
            if KEPT_ROOTS.contains(&path.root) {
                return Ok(None);
            }
            let real = self.path(path)?;
            let (Some(place), Some(folder)) = (
                place_of(&real),
                self.folder_of(path.root)
                    .and_then(|folder| place_of(folder)),
            ) else {
                return Ok(None);
            };
            let named = folder.join(&path.relative);
            if place == named {
                return Ok(None);
            }
            let whole = KEPT_ROOTS
                .iter()
                .filter_map(|root| self.folder_of(*root))
                .filter_map(|folder| place_of(folder));
            let project = self
                .folder_of(StorageRoot::Project)
                .and_then(|folder| place_of(folder));
            let in_project = project
                .iter()
                .flat_map(|project| KEPT_IN_PROJECT.map(|below| project.join(below)));
            let kept: Vec<PathBuf> = whole.chain(in_project).collect();
            let on_kept = |place: &Path| kept.iter().any(|kept| reaches(place, kept));
            Ok((on_kept(&place) && !on_kept(&named)).then_some(place))
        }

        /// The refusal of a write, a temporary written under its lock, a rename onto or a removal
        /// of the file `path` of the project when it leads out of the folder of the project by a
        /// link ([`Self::out_of_project`]). `replace_files` and `remove_files` ask it first; it is
        /// asked again here for every other change of a file of the project (a copy put back, a
        /// write resumed or rolled back), and for a link made meanwhile.
        fn refuse_out_of_project(&self, path: &StoragePath) -> Result<(), StorageError> {
            match self.out_of_project(path)? {
                Some(place) => Err(StorageError::failed(
                    path,
                    format!(
                        "it leads by a link to {}, out of the folder of the project or onto a file of settings or a kept copy",
                        place.display()
                    ),
                )),
                None => Ok(()),
            }
        }

        /// Renames `from` onto `target`, the file a link names, then syncs the folder of `target`
        /// when `sync`: the writer knows the folder of the link alone.
        fn onto_target(&self, from: &Path, target: &Path, sync: bool) -> Result<(), StorageError> {
            match fs::rename(from, target) {
                Ok(()) => {}
                Err(failure) if failure.kind() == std::io::ErrorKind::CrossesDevices => {
                    copied_onto(from, self.held_handle(from).as_deref(), target, sync)?;
                }
                Err(failure) => return Err(error(from, &failure)),
            }
            match target.parent() {
                Some(folder) if sync => sync_entries(folder),
                _ => Ok(()),
            }
        }

        /// The names of the entries of `folder` whose kind `keep` holds; none when the folder is
        /// absent.
        fn names_in(
            &self,
            folder: &StoragePath,
            keep: fn(&fs::FileType) -> bool,
        ) -> Result<Vec<String>, StorageError> {
            let real = self.path(folder)?;
            let entries = match fs::read_dir(&real) {
                Ok(entries) => entries,
                Err(failure) if failure.kind() == std::io::ErrorKind::NotFound => {
                    return Ok(Vec::new());
                }
                Err(failure) => return Err(error(&real, &failure)),
            };
            let mut names = Vec::new();
            for entry in entries {
                let entry = entry.map_err(|failure| error(&real, &failure))?;
                if entry.file_type().is_ok_and(|kind| keep(&kind)) {
                    names.push(entry.file_name().to_string_lossy().into_owned());
                }
            }
            Ok(names)
        }

        /// The bytes and the date of the file `path`, read of its entry alone.
        fn facts(&self, path: &StoragePath) -> Result<FileFacts, StorageError> {
            let real = self.path(path)?;
            let entry = fs::metadata(&real).map_err(|failure| error(&real, &failure))?;
            let since_1970 = entry
                .modified()
                .ok()
                .and_then(|date| date.duration_since(std::time::UNIX_EPOCH).ok());
            Ok(FileFacts {
                len: entry.len(),
                modified: since_1970.and_then(|since| u64::try_from(since.as_millis()).ok()),
            })
        }

        /// Runs `op` in the calling task: the registry calls a backend from the tasks of
        /// jobs only, on the scheduler's bands, never on a thread of a frame.
        fn run(&self, op: StorageOp<'_>) -> StorageResult {
            match op {
                StorageOp::Read(path) => self.read(path).map(StorageAnswer::Bytes),
                StorageOp::ReadAtMost { path, max_bytes } => {
                    self.read_at_most(path, max_bytes).map(StorageAnswer::Bytes)
                }
                StorageOp::Write { path, bytes, sync } => {
                    self.write(path, bytes, sync).map(|()| StorageAnswer::Done)
                }
                StorageOp::Rename { from, to, sync } => {
                    self.rename(from, to, sync).map(|()| StorageAnswer::Done)
                }
                StorageOp::Remove(path) => self.remove(path).map(|()| StorageAnswer::Done),
                StorageOp::Exists(path) => Ok(StorageAnswer::Flag(self.exists(path))),
                StorageOp::Facts(path) => self.facts(path).map(StorageAnswer::Facts),
                StorageOp::SameFile { one, other } => {
                    self.same_file(one, other).map(StorageAnswer::Flag)
                }
                StorageOp::RootExists(root) => self.root_exists(root).map(StorageAnswer::Flag),
                StorageOp::List(folder) => self.list(folder).map(StorageAnswer::Names),
                StorageOp::ListFolders(folder) => {
                    self.list_folders(folder).map(StorageAnswer::Names)
                }
                StorageOp::RemoveFolder(folder) => {
                    let real = self.path(folder)?;
                    match fs::remove_dir(&real) {
                        Ok(()) => Ok(StorageAnswer::Done),
                        Err(failure) if failure.kind() == std::io::ErrorKind::NotFound => {
                            Ok(StorageAnswer::Done)
                        }
                        Err(failure) => Err(error(&real, &failure)),
                    }
                }
                StorageOp::LinkOrCopy { from, to, sync } => self
                    .link_or_copy(from, to, sync)
                    .map(|()| StorageAnswer::Done),
                StorageOp::SyncFolder(folder) => {
                    self.sync_folder(folder).map(|()| StorageAnswer::Done)
                }
            }
        }

        /// Whether the two paths name one file that exists: one path once resolved by the
        /// system, which gives each name as the disk holds it (macOS, Windows), or one file of a
        /// single name (`one_name`).
        fn same_file(&self, one: &StoragePath, other: &StoragePath) -> Result<bool, StorageError> {
            let (one, other) = (self.path(one)?, self.path(other)?);
            let (Some(one), Some(other)) = (resolved(&one)?, resolved(&other)?) else {
                return Ok(false);
            };
            Ok(one == other || one_name(&one, &other)?)
        }

        fn read(&self, path: &StoragePath) -> Result<Vec<u8>, StorageError> {
            let real = self.path(path)?;
            fs::read(&real).map_err(|failure| error(&real, &failure))
        }

        /// At most `max_bytes + 1` bytes, by `Read::take`: a file too big is never read whole.
        fn read_at_most(
            &self,
            path: &StoragePath,
            max_bytes: usize,
        ) -> Result<Vec<u8>, StorageError> {
            let real = self.path(path)?;
            let file = File::open(&real).map_err(|failure| error(&real, &failure))?;
            let mut bytes = Vec::new();
            let bound = u64::try_from(max_bytes)
                .unwrap_or(u64::MAX)
                .saturating_add(1);
            file.take(bound)
                .read_to_end(&mut bytes)
                .map_err(|failure| error(&real, &failure))?;
            Ok(bytes)
        }

        fn write(&self, path: &StoragePath, bytes: &[u8], sync: bool) -> Result<(), StorageError> {
            self.refuse_out_of_project(path)?;
            let real = self.path(path)?;
            make_parent(&real, sync)?;
            let mut file = File::create(&real).map_err(|failure| error(&real, &failure))?;
            file.write_all(bytes)
                .map_err(|failure| error(&real, &failure))?;
            if sync {
                file.sync_all().map_err(|failure| error(&real, &failure))?;
            }
            Ok(())
        }

        fn rename(
            &self,
            from: &StoragePath,
            to: &StoragePath,
            sync: bool,
        ) -> Result<(), StorageError> {
            self.refuse_out_of_project(to)?;
            let (from, to) = (self.path(from)?, self.path(to)?);
            // The folder of a file put in place by its temporary is there already; another rename
            // into a new folder is synced by its caller (`sync_folder`).
            make_parent(&to, false)?;
            match target_of_link(&to)? {
                Some(target) => self.onto_target(&from, &target, sync),
                None => fs::rename(&from, &to).map_err(|failure| error(&from, &failure)),
            }
        }

        fn remove(&self, path: &StoragePath) -> Result<(), StorageError> {
            self.refuse_out_of_project(path)?;
            let real = self.path(path)?;
            match fs::remove_file(&real) {
                Ok(()) => Ok(()),
                Err(failure) if failure.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(failure) => Err(error(&real, &failure)),
            }
        }

        fn exists(&self, path: &StoragePath) -> bool {
            self.path(path).is_ok_and(|real| real.is_file())
        }

        /// Whether `root` is given and its folder exists and is a folder that can be read.
        fn root_exists(&self, root: StorageRoot) -> Result<bool, StorageError> {
            let Some((_, folder)) = self.roots.iter().find(|(given, _)| *given == root) else {
                return Ok(false);
            };
            match fs::metadata(folder) {
                Ok(found) if found.is_dir() => fs::read_dir(folder)
                    .map(|_| true)
                    .map_err(|failure| error(folder, &failure)),
                // Something is there, which is no folder: neither absent nor a folder.
                Ok(_) => Err(StorageError {
                    path: folder.display().to_string(),
                    cause: String::from("it is not a folder"),
                    not_found: false,
                    waiting: false,
                    keeps_no_lock: false,
                }),
                Err(failure) if failure.kind() == std::io::ErrorKind::NotFound => Ok(false),
                Err(failure) => Err(error(folder, &failure)),
            }
        }

        fn list(&self, folder: &StoragePath) -> Result<Vec<String>, StorageError> {
            self.names_in(folder, fs::FileType::is_file)
        }

        fn list_folders(&self, folder: &StoragePath) -> Result<Vec<String>, StorageError> {
            self.names_in(folder, fs::FileType::is_dir)
        }

        fn link_or_copy(
            &self,
            from: &StoragePath,
            to: &StoragePath,
            sync: bool,
        ) -> Result<(), StorageError> {
            let (from, to) = (self.path(from)?, self.path(to)?);
            make_parent(&to, sync)?;
            // The link of a symbolic link is one too: it would say the file its target names at
            // each reading, or nothing when the target is relative. Its text is copied.
            if !is_link(&from) && fs::hard_link(&from, &to).is_ok() {
                return Ok(());
            }
            fs::copy(&from, &to).map_err(|failure| error(&from, &failure))?;
            if sync {
                File::open(&to)
                    .and_then(|file| file.sync_all())
                    .map_err(|failure| error(&to, &failure))?;
            }
            Ok(())
        }

        fn sync_folder(&self, folder: &StoragePath) -> Result<(), StorageError> {
            sync_entries(&self.path(folder)?)
        }
    }
}

#[cfg(not(target_family = "wasm"))]
pub(crate) use native::place_of;
#[cfg(not(target_family = "wasm"))]
pub use native::{NativeFiles, landing_out_of};

#[cfg(test)]
mod tests {
    use super::*;

    use t3dd_base::test_support::{Outcome, TestFolder};

    use crate::copies::copies_of;
    use crate::tests::spied_storage::{LockAsked, Spied, StorageSpy};

    fn path(relative: &str) -> Outcome<StoragePath> {
        StoragePath::new(StorageRoot::Project, relative).ok_or_else(|| "bad path".into())
    }

    /// The room a write adds to a path, as the writes name their files: a temporary beside the
    /// file, of the longest batch name, and a kept copy of the highest number, from every root.
    #[test]
    fn the_room_a_write_adds_to_a_path_is_its_longest() -> Outcome {
        // The longest batch, the name of the file itself left out: what the temporary adds.
        let batch = batch_name_of(u128::MAX, u64::MAX);
        assert_eq!(temporary_name("", &batch).len(), TEMPORARY_NAME_EXTRA_BYTES);
        let longest = StorageRoot::ALL
            .into_iter()
            .map(|root| -> Outcome<usize> {
                let file = StoragePath::new(root, "scenes/a.scene.toml").ok_or("a path")?;
                let copy = copies_folder(&file)
                    .and_then(|folder| {
                        folder.join(&"0".repeat(crate::copies::COPY_NAME_BYTES_MOST))
                    })
                    .ok_or("a copy")?;
                Ok(copy.relative.len() - file.relative.len())
            })
            .try_fold(0, |most, extra| extra.map(|extra| most.max(extra)))?;
        assert_eq!(longest, COPY_PATH_EXTRA_BYTES);
        Ok(())
    }

    /// The bytes of `path`, read at once.
    fn read_now(storage: &dyn StorageBackend, path: &StoragePath) -> Result<Vec<u8>, CommandError> {
        StorageCalls::immediate(storage).read(path).map_err(io)
    }

    fn options(sync: PersistSync, cut: Option<CutPoint>) -> PersistOptions {
        PersistOptions {
            sync,
            backups_kept: 5,
            keeps_copies: true,
            cut,
        }
    }

    /// Writes `a` and `b` once, then cuts a second write at `cut`.
    fn cut_second_write(
        storage: &dyn StorageBackend,
        sync: PersistSync,
        cut: CutPoint,
    ) -> Outcome<(StoragePath, StoragePath)> {
        let (a, b) = (path("scenes/a.toml")?, path("scenes/b.toml")?);
        replace_files(
            &mut StorageCalls::immediate(storage),
            &[
                FileWrite {
                    path: &a,
                    bytes: b"a1",
                },
                FileWrite {
                    path: &b,
                    bytes: b"b1",
                },
            ],
            &options(sync, None),
        )?;
        replace_files(
            &mut StorageCalls::immediate(storage),
            &[
                FileWrite {
                    path: &a,
                    bytes: b"a2",
                },
                FileWrite {
                    path: &b,
                    bytes: b"b2",
                },
            ],
            &options(sync, Some(cut)),
        )?;
        Ok((a, b))
    }

    /// The one record of `storage`, its temporary of the line `temp_lost` and the kept copy of
    /// the line `copy_lost` lost by a crash, then resumed with a full sync: the record and what
    /// the resume says.
    fn resume_after_losses(
        storage: &dyn StorageBackend,
        temp_lost: usize,
        copy_lost: usize,
    ) -> Outcome<(Record, Vec<ResumeOutcome>)> {
        let Some(record) = records(&mut StorageCalls::immediate(storage))?
            .into_values()
            .next()
        else {
            return Err("a record".into());
        };
        StorageCalls::immediate(storage)
            .remove(&record.lines[temp_lost].temp)
            .map_err(io)?;
        if let Some(copy) = &record.lines[copy_lost].copy {
            StorageCalls::immediate(storage).remove(copy).map_err(io)?;
        }
        let outcomes = resume(
            &mut StorageCalls::immediate(storage),
            None,
            false,
            &options(PersistSync::Full, None),
        )?;
        Ok((record, outcomes))
    }

    /// The storages of the tests: one in memory, one on the disk in a folder of its own, which
    /// goes with the test, failed or not.
    fn backends() -> Vec<(Box<dyn StorageBackend>, Option<TestFolder>)> {
        let mut backends: Vec<(Box<dyn StorageBackend>, Option<TestFolder>)> =
            vec![(Box::new(MemoryStorage::new()), None)];
        let folder = TestFolder::new("t3dd-persist");
        let native = NativeFiles::new(vec![
            (StorageRoot::Project, folder.path().join("project")),
            (StorageRoot::Backup, folder.path().join("backup")),
        ]);
        backends.push((Box::new(native), Some(folder)));
        backends
    }

    #[test]
    fn persist_keeps_backup() -> Outcome {
        for (storage, _folder) in backends() {
            let a = path("a.toml")?;
            for version in [&b"one"[..], b"two", b"three"] {
                replace_files(
                    &mut StorageCalls::immediate(storage.as_ref()),
                    &[FileWrite {
                        path: &a,
                        bytes: version,
                    }],
                    &options(PersistSync::Full, None),
                )?;
            }
            assert_eq!(read_now(storage.as_ref(), &a)?, b"three");
            let copies = copies_of(&mut StorageCalls::immediate(storage.as_ref()), &a)?;
            assert_eq!(copies.len(), 2);
            assert_eq!(read_now(storage.as_ref(), &copies[1])?, b"two");
        }
        Ok(())
    }

    /// The sync of a folder that fails once its files are removed: each comes back from its kept
    /// copy, and the error is that of the sync. Fault seen failing: the files stayed removed, and
    /// the error did not say where their copies are.
    #[test]
    fn a_removal_whose_folder_is_not_synced_comes_back() -> Outcome {
        let storage = MemoryStorage::new();
        let (a, b) = (path("scenes/a.toml")?, path("scenes/b.toml")?);
        for file in [&a, &b] {
            storage.write(file, file.relative.as_bytes()).map_err(io)?;
        }
        storage.fail_folder_sync(Some(a.folder()));
        let removed = remove_files(
            &mut StorageCalls::immediate(&storage),
            &[&a, &b],
            &options(PersistSync::Full, None),
        );
        let said = removed.err().ok_or("the removal fails")?.to_string();
        assert!(said.contains("failure of test"), "{said}");
        assert!(!said.contains("not put back"), "{said}");
        for file in [&a, &b] {
            assert_eq!(read_now(&storage, file)?, file.relative.as_bytes());
            let copies = copies_of(&mut StorageCalls::immediate(&storage), file)?;
            assert!(copies.is_empty(), "the copy is the file again: {copies:?}");
        }
        Ok(())
    }

    /// A removal asked to keep no copy has nothing to put back: its error says which file is
    /// gone. Fault seen failing: the error was that of the sync alone, the file gone in silence.
    #[test]
    fn a_file_removed_without_a_copy_is_named_when_the_removal_fails() -> Outcome {
        let storage = MemoryStorage::new();
        let a = path("scenes/a.toml")?;
        storage.write(&a, b"text").map_err(io)?;
        storage.fail_folder_sync(Some(a.folder()));
        let removed = remove_files(
            &mut StorageCalls::immediate(&storage),
            &[&a],
            &PersistOptions {
                keeps_copies: false,
                ..options(PersistSync::Full, None)
            },
        );
        let said = removed.err().ok_or("the removal fails")?.to_string();
        assert!(said.contains("failure of test"), "{said}");
        assert!(
            said.contains(&format!("not put back: {}", a.to_text())),
            "{said}"
        );
        Ok(())
    }

    /// A removal that fails and whose file cannot be put back names its kept copy.
    #[test]
    fn a_file_removed_and_not_put_back_is_named_with_its_copy() -> Outcome {
        let storage = MemoryStorage::new();
        let a = path("scenes/a.toml")?;
        storage.write(&a, b"text").map_err(io)?;
        storage.fail_folder_sync(Some(a.folder()));
        // The one write left is the kept copy: nothing is renamed nor written after it.
        storage.fail_writes_after(1);
        let removed = remove_files(
            &mut StorageCalls::immediate(&storage),
            &[&a],
            &options(PersistSync::Full, None),
        );
        let said = removed.err().ok_or("the removal fails")?.to_string();
        let copies = copies_of(&mut StorageCalls::immediate(&storage), &a)?;
        let [copy] = &copies[..] else {
            return Err("one copy is kept".into());
        };
        assert!(said.contains(&a.to_text()), "{said}");
        assert!(said.contains(&copy.to_text()), "{said}");
        Ok(())
    }

    /// The disk says whether two paths name one file: the same path, another case where the disk
    /// ignores it, a symbolic link. A hard link is another file, whose writing leaves the first
    /// one; a path of no file names none.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_disk_says_whether_two_paths_name_one_file() -> Outcome {
        let folder = TestFolder::new("t3dd-same-file");
        let root = folder.path().join("project");
        let native = NativeFiles::new(vec![(StorageRoot::Project, root.clone())]);
        let mut calls = StorageCalls::immediate(&native);
        let known = path("settings/project.toml")?;
        calls.write(&known, b"text", false).map_err(io)?;
        assert!(calls.same_file(&known, &known).map_err(io)?);
        for other in ["settings/PROJECT.toml", "SETTINGS/project.toml"] {
            // Read of the disk, never supposed: the only file there answers to this name, or not.
            let ignored = root.join(other).exists();
            let same = calls.same_file(&path(other)?, &known).map_err(io)?;
            assert_eq!(same, ignored, "{other}");
        }
        #[cfg(unix)]
        {
            let link = path("settings/link.toml")?;
            std::os::unix::fs::symlink("project.toml", root.join(&link.relative))?;
            assert!(calls.same_file(&link, &known).map_err(io)?);
        }
        let hard = path("settings/hard.toml")?;
        std::fs::hard_link(root.join(&known.relative), root.join(&hard.relative))?;
        assert!(!calls.same_file(&hard, &known).map_err(io)?);
        let absent = path("settings/absent.toml")?;
        assert!(!calls.same_file(&absent, &known).map_err(io)?);
        assert!(!calls.same_file(&absent, &absent).map_err(io)?);
        Ok(())
    }

    #[test]
    fn remove_keeps_the_last_version() -> Outcome {
        for (storage, _folder) in backends() {
            let (a, b) = (path("a.toml")?, path("b.toml")?);
            let mut kept = options(PersistSync::Full, None);
            kept.backups_kept = 1;
            for version in [&b"one"[..], b"two"] {
                replace_files(
                    &mut StorageCalls::immediate(storage.as_ref()),
                    &[FileWrite {
                        path: &a,
                        bytes: version,
                    }],
                    &kept,
                )?;
            }
            // `b` holds no file: passed over.
            let removed = remove_files(
                &mut StorageCalls::immediate(storage.as_ref()),
                &[&a, &b],
                &kept,
            )?;
            assert_eq!(removed.files.len(), 1);
            assert!(
                !StorageCalls::immediate(storage.as_ref())
                    .exists(&a)
                    .map_err(io)?
            );
            // The last version kept, the oldest past `backups_kept` gone.
            let copies = copies_of(&mut StorageCalls::immediate(storage.as_ref()), &a)?;
            assert_eq!(copies.len(), 1);
            assert_eq!(removed.files[0].backup.as_ref(), copies.last());
            assert_eq!(read_now(storage.as_ref(), &copies[0])?, b"two");
        }
        Ok(())
    }

    #[test]
    fn persist_cut_before_first_rename_keeps_old() -> Outcome {
        for (storage, _folder) in backends() {
            let (a, b) = cut_second_write(
                storage.as_ref(),
                PersistSync::Full,
                CutPoint::AfterTemporaries,
            )?;
            assert_eq!(read_now(storage.as_ref(), &a)?, b"a1");
            assert_eq!(read_now(storage.as_ref(), &b)?, b"b1");
            // No record yet: the temporaries are orphans, removed by the next write.
            assert!(pending_list(&mut StorageCalls::immediate(storage.as_ref()))?.is_empty());
            replace_files(
                &mut StorageCalls::immediate(storage.as_ref()),
                &[
                    FileWrite {
                        path: &a,
                        bytes: b"a3",
                    },
                    FileWrite {
                        path: &b,
                        bytes: b"b3",
                    },
                ],
                &options(PersistSync::Full, None),
            )?;
            let mut names = StorageCalls::immediate(storage.as_ref())
                .list(&path("scenes")?)
                .map_err(io)?;
            names.sort();
            assert_eq!(names, ["a.toml", "b.toml"]);
        }
        Ok(())
    }

    #[test]
    fn persist_cut_after_record_completes_when_synced() -> Outcome {
        for (storage, _folder) in backends() {
            let (a, _) =
                cut_second_write(storage.as_ref(), PersistSync::Full, CutPoint::AfterRecord)?;
            assert_eq!(read_now(storage.as_ref(), &a)?, b"a1");
            let outcomes = resume(
                &mut StorageCalls::immediate(storage.as_ref()),
                None,
                false,
                &options(PersistSync::Full, None),
            )?;
            assert_eq!(outcomes[0].kind, ResumeKind::Completed);
            assert_eq!(read_now(storage.as_ref(), &a)?, b"a2");
            assert!(pending_list(&mut StorageCalls::immediate(storage.as_ref()))?.is_empty());
        }
        Ok(())
    }

    #[test]
    fn persist_cut_between_renames_completes() -> Outcome {
        for (storage, _folder) in backends() {
            let (a, b) = cut_second_write(
                storage.as_ref(),
                PersistSync::Full,
                CutPoint::AfterFirstRename,
            )?;
            assert_eq!(read_now(storage.as_ref(), &a)?, b"a2");
            assert_eq!(read_now(storage.as_ref(), &b)?, b"b1");
            // The next write of one of its files resumes it first.
            let written = replace_files(
                &mut StorageCalls::immediate(storage.as_ref()),
                &[FileWrite {
                    path: &b,
                    bytes: b"b3",
                }],
                &options(PersistSync::Full, None),
            )?;
            assert_eq!(written.resumed[0].kind, ResumeKind::Completed);
            assert_eq!(read_now(storage.as_ref(), &b)?, b"b3");
            assert_eq!(read_now(storage.as_ref(), &a)?, b"a2");
        }
        Ok(())
    }

    /// Runs `op` through a log until it ends: at once, or run again after each release of a
    /// storage that answers later.
    fn through_log<T>(
        storage: &MemoryStorage,
        mut op: impl FnMut(&mut StorageCalls<'_>) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        let mut log = StorageLog::new(StorageWake::NOBODY);
        for _ in 0..4096 {
            log.rewind();
            let done = op(&mut StorageCalls::new(storage, &mut log));
            if !log.is_waiting() {
                return done;
            }
            storage.release();
        }
        Err(storage_waiting())
    }

    /// The options of the write of a checkpoint: no copy kept.
    fn point_options(sync: PersistSync, cut: Option<CutPoint>) -> PersistOptions {
        PersistOptions {
            sync,
            backups_kept: 5,
            keeps_copies: false,
            cut,
        }
    }

    /// A storage answering at once (`false`) or later, each operation applied when its
    /// answer is released (`true`), and a checkpoint written once there, then written
    /// again and cut at `cut`, under `sync`.
    fn cut_second_point(
        later: bool,
        sync: PersistSync,
        cut: CutPoint,
    ) -> Outcome<(MemoryStorage, StoragePath)> {
        let storage = MemoryStorage::new();
        storage.answer_later(later);
        storage.apply_at_release(later);
        let point = StoragePath::new(
            StorageRoot::Checkpoint,
            "0123456789abcdef0123456789abcdef/demo.run/1-1.ckpt",
        )
        .ok_or("a path")?;
        for (bytes, cut) in [(&b"stage 1"[..], None), (&b"stage 2"[..], Some(cut))] {
            through_log(&storage, |calls| {
                replace_files(
                    calls,
                    &[FileWrite {
                        path: &point,
                        bytes,
                    }],
                    &point_options(sync, cut),
                )
            })?;
        }
        Ok((storage, point))
    }

    /// The resume records kept in `pending/`, now.
    fn records_kept(storage: &MemoryStorage) -> usize {
        let pending = pending_folder().map(|folder| folder.relative);
        storage
            .snapshot()
            .keys()
            .filter(|file| Some(file.folder().relative) == pending)
            .count()
    }

    /// The names of the folder of `point`, now.
    fn listed(storage: &MemoryStorage, point: &StoragePath) -> Vec<String> {
        storage.list(&point.folder()).unwrap_or_default()
    }

    #[test]
    fn persist_point_cut_before_its_rename_leaves_the_old_and_an_orphan() -> Outcome {
        for later in [false, true] {
            for sync in [PersistSync::None, PersistSync::Full] {
                let case = format!("later {later}, {sync:?}");
                let (storage, point) = cut_second_point(later, sync, CutPoint::AfterTemporaries)?;
                // No record: nothing to resume; the old point and an orphan temporary.
                assert_eq!(records_kept(&storage), 0, "{case}");
                assert_eq!(storage.read(&point).map_err(io)?, b"stage 1", "{case}");
                let orphans = |storage: &MemoryStorage| {
                    listed(storage, &point)
                        .into_iter()
                        .filter(|name| is_temporary(name))
                        .count()
                };
                assert_eq!(orphans(&storage), 1, "{case}");
                // The next write of the point takes the orphan away.
                through_log(&storage, |calls| {
                    replace_files(
                        calls,
                        &[FileWrite {
                            path: &point,
                            bytes: b"stage 3",
                        }],
                        &point_options(sync, None),
                    )
                })?;
                assert_eq!(storage.read(&point).map_err(io)?, b"stage 3", "{case}");
                assert_eq!(orphans(&storage), 0, "{case}");
            }
        }
        Ok(())
    }

    #[test]
    fn persist_point_whose_rename_fails_leaves_no_temporary() -> Outcome {
        for later in [false, true] {
            let storage = MemoryStorage::new();
            storage.answer_later(later);
            storage.apply_at_release(later);
            let point = StoragePath::new(
                StorageRoot::Checkpoint,
                "0123456789abcdef0123456789abcdef/demo.run/1-1.ckpt",
            )
            .ok_or("a path")?;
            let write = |bytes: &[u8]| {
                through_log(&storage, |calls| {
                    replace_files(
                        calls,
                        &[FileWrite {
                            path: &point,
                            bytes,
                        }],
                        &point_options(PersistSync::Full, None),
                    )
                })
            };
            write(b"stage 1")?;
            // The disk full at the rename: its temporary goes at once.
            storage.fail_writes_after(1);
            assert!(write(b"stage 2").is_err(), "later {later}");
            storage.fail_writes_after(0);
            assert_eq!(
                storage.read(&point).map_err(io)?,
                b"stage 1",
                "later {later}"
            );
            assert!(
                !listed(&storage, &point)
                    .iter()
                    .any(|name| is_temporary(name)),
                "later {later}"
            );
        }
        Ok(())
    }

    #[test]
    fn persist_point_cut_after_its_rename_is_the_new_point() -> Outcome {
        for later in [false, true] {
            let (storage, point) =
                cut_second_point(later, PersistSync::None, CutPoint::AfterLastRename)?;
            assert_eq!(records_kept(&storage), 0, "later {later}");
            assert_eq!(
                storage.read(&point).map_err(io)?,
                b"stage 2",
                "later {later}"
            );
            assert!(
                !listed(&storage, &point)
                    .iter()
                    .any(|name| is_temporary(name)),
                "later {later}"
            );
        }
        Ok(())
    }

    #[test]
    fn persist_write_without_copy_carries_one_file_and_reads_nothing() -> Outcome {
        let storage = MemoryStorage::new();
        let (a, b) = (path("a.bin")?, path("b.bin")?);
        let two = replace_files(
            &mut StorageCalls::immediate(&storage),
            &[
                FileWrite {
                    path: &a,
                    bytes: b"a",
                },
                FileWrite {
                    path: &b,
                    bytes: b"b",
                },
            ],
            &point_options(PersistSync::Full, None),
        );
        assert_eq!(
            two.err().map(|error| error.code()),
            Some(codes::INVALID_ARGUMENTS)
        );
        assert_eq!(storage.begun(), 0);
        // One file: its folder listed, its temporary written, renamed, its folder synced;
        // the previous version never read.
        for rank in 0..3 {
            let begun = storage.begun();
            replace_files(
                &mut StorageCalls::immediate(&storage),
                &[FileWrite {
                    path: &a,
                    bytes: b"a",
                }],
                &point_options(PersistSync::Full, None),
            )?;
            // The folder of the resume records, listed once per process: an interrupted write of
            // this file would be settled first.
            assert_eq!(storage.begun() - begun, if rank == 0 { 4 } else { 3 });
        }
        assert_eq!(storage.listed(), 1);
        Ok(())
    }

    #[test]
    fn persist_cut_between_renames_unsynced_rolls_back() -> Outcome {
        for (storage, _folder) in backends() {
            let (a, b) = cut_second_write(
                storage.as_ref(),
                PersistSync::None,
                CutPoint::AfterFirstRename,
            )?;
            let outcomes = resume(
                &mut StorageCalls::immediate(storage.as_ref()),
                None,
                false,
                &options(PersistSync::None, None),
            )?;
            assert_eq!(outcomes[0].kind, ResumeKind::RolledBack);
            assert_eq!(read_now(storage.as_ref(), &a)?, b"a1");
            assert_eq!(read_now(storage.as_ref(), &b)?, b"b1");
        }
        Ok(())
    }

    #[test]
    fn persist_cut_after_last_rename_closes_record() -> Outcome {
        for (storage, _folder) in backends() {
            let (a, b) = cut_second_write(
                storage.as_ref(),
                PersistSync::Full,
                CutPoint::AfterLastRename,
            )?;
            let outcomes = resume(
                &mut StorageCalls::immediate(storage.as_ref()),
                None,
                false,
                &options(PersistSync::Full, None),
            )?;
            assert_eq!(outcomes[0].kind, ResumeKind::Completed);
            assert_eq!(read_now(storage.as_ref(), &a)?, b"a2");
            assert_eq!(read_now(storage.as_ref(), &b)?, b"b2");
            assert!(pending_list(&mut StorageCalls::immediate(storage.as_ref()))?.is_empty());
        }
        Ok(())
    }

    #[test]
    fn persist_cut_between_record_and_folders_rolls_back() -> Outcome {
        for (storage, _folder) in backends() {
            let (a, _) =
                cut_second_write(storage.as_ref(), PersistSync::Full, CutPoint::AfterRecord)?;
            // A temporary and a kept copy lost by the crash: nothing renamed.
            let (record, outcomes) = resume_after_losses(storage.as_ref(), 0, 1)?;
            assert_eq!(outcomes[0].kind, ResumeKind::RolledBack);
            assert_eq!(read_now(storage.as_ref(), &a)?, b"a1");
            assert!(pending_list(&mut StorageCalls::immediate(storage.as_ref()))?.is_empty());
            assert!(
                !StorageCalls::immediate(storage.as_ref())
                    .exists(&record.lines[1].temp)
                    .map_err(io)?
            );
        }
        Ok(())
    }

    #[test]
    fn persist_renamed_without_copy_is_torn() -> Outcome {
        for (storage, _folder) in backends() {
            let (a, _) = cut_second_write(
                storage.as_ref(),
                PersistSync::Full,
                CutPoint::AfterFirstRename,
            )?;
            let (_, outcomes) = resume_after_losses(storage.as_ref(), 1, 0)?;
            assert_eq!(outcomes[0].kind, ResumeKind::Torn);
            assert_eq!(read_now(storage.as_ref(), &a)?, b"a2");
            assert_eq!(
                pending_list(&mut StorageCalls::immediate(storage.as_ref()))?.len(),
                1
            );
            let refused = replace_files(
                &mut StorageCalls::immediate(storage.as_ref()),
                &[FileWrite {
                    path: &a,
                    bytes: b"x",
                }],
                &options(PersistSync::Full, None),
            );
            assert_eq!(
                refused.err().map(|error| error.code()),
                Some(codes::WRITE_TORN)
            );
            let accepted = resume(
                &mut StorageCalls::immediate(storage.as_ref()),
                None,
                true,
                &options(PersistSync::Full, None),
            )?;
            assert_eq!(accepted[0].kind, ResumeKind::Accepted);
        }
        Ok(())
    }

    #[test]
    fn persist_torn_file_untouched() -> Outcome {
        let storage = MemoryStorage::new();
        let (a, b) = cut_second_write(&storage, PersistSync::Full, CutPoint::AfterFirstRename)?;
        storage.write(&b, b"changed elsewhere").map_err(io)?;
        let outcomes = resume(
            &mut StorageCalls::immediate(&storage),
            None,
            false,
            &options(PersistSync::Full, None),
        )?;
        assert_eq!(outcomes[0].kind, ResumeKind::Torn);
        assert_eq!(storage.read(&b).map_err(io)?, b"changed elsewhere");
        assert_eq!(storage.read(&a).map_err(io)?, b"a2");
        Ok(())
    }

    #[test]
    fn persist_orphan_temp_removed() -> Outcome {
        let storage = MemoryStorage::new();
        let a = path("scenes/a.toml")?;
        let free = path("scenes/.a.toml.b0.t3dd-writing")?;
        let held = path("scenes/.a.toml.b00.t3dd-writing")?;
        storage.write(&free, b"orphan").map_err(io)?;
        storage.write(&held, b"writing").map_err(io)?;
        storage.hold_lock(&held);
        replace_files(
            &mut StorageCalls::immediate(&storage),
            &[FileWrite {
                path: &a,
                bytes: b"a",
            }],
            &options(PersistSync::Full, None),
        )?;
        assert!(!storage.exists(&free));
        assert!(storage.exists(&held));
        Ok(())
    }

    #[test]
    fn persist_read_reports_without_writing() -> Outcome {
        let storage = MemoryStorage::new();
        let (a, _) = cut_second_write(&storage, PersistSync::Full, CutPoint::AfterFirstRename)?;
        let before = storage.snapshot();
        let pending = pending_write(&mut StorageCalls::immediate(&storage), &a)?;
        assert!(pending.is_some_and(|pending| pending.files.contains(&a)));
        assert_eq!(storage.snapshot(), before);
        Ok(())
    }

    #[test]
    fn memory_storage_matches_native() -> Outcome {
        let mut contents = Vec::new();
        for (storage, _folder) in backends() {
            let (a, b) = (path("x/a.toml")?, path("x/b.toml")?);
            replace_files(
                &mut StorageCalls::immediate(storage.as_ref()),
                &[
                    FileWrite {
                        path: &a,
                        bytes: b"1",
                    },
                    FileWrite {
                        path: &b,
                        bytes: b"2",
                    },
                ],
                &options(PersistSync::Full, None),
            )?;
            replace_files(
                &mut StorageCalls::immediate(storage.as_ref()),
                &[FileWrite {
                    path: &a,
                    bytes: b"3",
                }],
                &options(PersistSync::Full, None),
            )?;
            let mut files = StorageCalls::immediate(storage.as_ref())
                .list(&path("x")?)
                .map_err(io)?;
            files.sort();
            contents.push((
                files,
                read_now(storage.as_ref(), &a)?,
                read_now(storage.as_ref(), &b)?,
                copies_of(&mut StorageCalls::immediate(storage.as_ref()), &a)?.len(),
            ));
        }
        assert_eq!(contents[0], contents[1]);
        Ok(())
    }

    #[test]
    fn persist_promise_holds_on_every_backend() -> Outcome {
        // A failure at every point of a write of two files leaves each file whole, old or
        // new, once resumed.
        for fail_at in 1..12 {
            let storage = MemoryStorage::new();
            let (a, b) = (path("a")?, path("b")?);
            replace_files(
                &mut StorageCalls::immediate(&storage),
                &[
                    FileWrite {
                        path: &a,
                        bytes: b"a1",
                    },
                    FileWrite {
                        path: &b,
                        bytes: b"b1",
                    },
                ],
                &options(PersistSync::Full, None),
            )?;
            storage.fail_writes_after(fail_at);
            let _ = replace_files(
                &mut StorageCalls::immediate(&storage),
                &[
                    FileWrite {
                        path: &a,
                        bytes: b"a2",
                    },
                    FileWrite {
                        path: &b,
                        bytes: b"b2",
                    },
                ],
                &options(PersistSync::Full, None),
            );
            storage.fail_writes_after(0);
            resume(
                &mut StorageCalls::immediate(&storage),
                None,
                false,
                &options(PersistSync::Full, None),
            )?;
            for (file, old, new) in [(&a, b"a1", b"a2"), (&b, b"b1", b"b2")] {
                let bytes = storage.read(file).map_err(io)?;
                assert!(bytes == old || bytes == new, "cut at {fail_at}: {bytes:?}");
                // A bounded read sees the same whole file, and no more than its bound.
                let mut calls = StorageCalls::immediate(&storage);
                assert_eq!(calls.read_at_most(file, 2).map_err(io)?, bytes);
                assert_eq!(calls.read_at_most(file, 0).map_err(io)?.len(), 1);
            }
        }
        Ok(())
    }

    #[test]
    fn read_at_most_stops_past_the_limit() -> Outcome {
        for (storage, _folder) in backends() {
            let big = path("big.toml")?;
            let small = path("small.toml")?;
            let bytes: Vec<u8> = (0..=255).collect();
            replace_files(
                &mut StorageCalls::immediate(storage.as_ref()),
                &[
                    FileWrite {
                        path: &big,
                        bytes: &bytes,
                    },
                    FileWrite {
                        path: &small,
                        bytes: b"abc",
                    },
                ],
                &options(PersistSync::Full, None),
            )?;
            let mut calls = StorageCalls::immediate(storage.as_ref());
            // Past the bound: one byte more than it, the first ones, never the whole file.
            assert_eq!(calls.read_at_most(&big, 16).map_err(io)?, bytes[..17]);
            assert_eq!(calls.read_at_most(&big, 0).map_err(io)?, bytes[..1]);
            // Within it: the whole file, which says it is not too big.
            assert_eq!(calls.read_at_most(&small, 3).map_err(io)?, b"abc");
            assert_eq!(calls.read_at_most(&small, usize::MAX).map_err(io)?, b"abc");
            let missing = calls.read_at_most(&path("none.toml")?, 4);
            assert!(missing.is_err_and(|error| error.not_found));
        }
        Ok(())
    }

    #[test]
    fn persist_records_of_two_processes_kept_and_resumed_after_relaunch() -> Outcome {
        let first = MemoryStorage::new();
        let (a, _) = cut_second_write(&first, PersistSync::Full, CutPoint::AfterRecord)?;
        let ours = pending_list(&mut StorageCalls::immediate(&first))?;
        assert_eq!(ours.len(), 1);
        // The batch is named by the token of this process and its number.
        let token = format!("{:032x}", process_token());
        assert!(
            ours[0].batch.starts_with(&format!("b{token}-")),
            "{}",
            ours[0].batch
        );
        // Another process drew the same number: its token keeps its record apart.
        let other = ours[0]
            .batch
            .replacen(&token, &format!("{:032x}", !process_token()), 1);
        let ours_path = record_path(&ours[0].batch).ok_or("a record")?;
        let text = String::from_utf8(first.read(&ours_path).map_err(io)?)?.replacen(
            &ours[0].batch,
            &other,
            1,
        );
        first
            .write(&record_path(&other).ok_or("a record")?, text.as_bytes())
            .map_err(io)?;
        // A relaunch: a new process lists the folder again and resumes both records.
        let second = MemoryStorage::new();
        for (file, bytes) in first.snapshot() {
            second.write(&file, &bytes).map_err(io)?;
        }
        let outcomes = resume(
            &mut StorageCalls::immediate(&second),
            None,
            false,
            &options(PersistSync::Full, None),
        )?;
        assert_eq!(outcomes.len(), 2);
        assert_eq!(read_now(&second, &a)?, b"a2");
        assert!(pending_list(&mut StorageCalls::immediate(&second))?.is_empty());
        Ok(())
    }

    #[test]
    fn logical_path_refuses_separators_and_controls() {
        for text in ["..\\..\\x", "a:b", "a\u{1}b", "a\nb", "a/\u{7f}"] {
            assert!(
                StoragePath::new(StorageRoot::Project, text).is_none(),
                "{text:?}"
            );
        }
        assert!(StoragePath::parse("project:..\\..\\x").is_none());
        assert!(StoragePath::parse("project:scenes/a.toml").is_some());
    }

    /// A storage that keeps the order of what it is asked: the creation of a file (empty),
    /// its write, its lock.
    struct Ordered {
        asked: std::sync::Mutex<Vec<(&'static str, String)>>,
    }

    impl Ordered {
        fn note(&self, kind: &'static str, path: &StoragePath) {
            if let Ok(mut asked) = self.asked.lock() {
                asked.push((kind, path.to_text()));
            }
        }

        fn first(&self, kind: &str, path: &str) -> Option<usize> {
            self.asked.lock().ok().and_then(|asked| {
                asked
                    .iter()
                    .position(|(seen, seen_path)| *seen == kind && seen_path == path)
            })
        }
    }

    impl StorageSpy for Ordered {
        fn begin(&self, _storage: &MemoryStorage, op: &StorageOp<'_>) -> Option<StorageStart> {
            if let StorageOp::Write { path, bytes, .. } = op {
                self.note(if bytes.is_empty() { "create" } else { "write" }, path);
            }
            None
        }

        fn lock(&self, asked: LockAsked<'_>) -> Result<(), StorageError> {
            match asked {
                LockAsked::Try(path) => self.note("lock", path),
                LockAsked::Write { path, .. } => self.note("locked write", path),
                LockAsked::Create { path, .. } => self.note("created locked", path),
            }
            Ok(())
        }
    }

    #[test]
    fn persist_temporary_locked_before_it_is_written() -> Outcome {
        let inner = std::sync::Arc::new(MemoryStorage::new());
        let ordered = Spied {
            inner: std::sync::Arc::clone(&inner),
            spy: Ordered {
                asked: std::sync::Mutex::new(Vec::new()),
            },
        };
        let a = path("scenes/a.toml")?;
        replace_files(
            &mut StorageCalls::immediate(&ordered),
            &[FileWrite {
                path: &a,
                bytes: b"a1",
            }],
            &options(PersistSync::Full, None),
        )?;
        let asked = ordered.spy.asked.lock().map_err(|_| "poisoned")?.clone();
        let temps: Vec<&String> = asked
            .iter()
            .filter(|(_, path)| path.ends_with(TEMP_SUFFIX))
            .map(|(_, path)| path)
            .collect();
        assert_eq!(temps.len(), 1, "{asked:?}");
        // Created, locked and written by one handle: never a write of its own outside its
        // lock, never a time unlocked with bytes in it.
        assert!(ordered.spy.first("locked write", temps[0]).is_some());
        assert!(ordered.spy.first("create", temps[0]).is_none());
        assert!(ordered.spy.first("write", temps[0]).is_none());
        assert_eq!(inner.held(), 0);
        Ok(())
    }

    #[test]
    fn persist_root_file_orphans_removed() -> Outcome {
        let storage = MemoryStorage::new();
        let settings = path("t3dd.toml")?;
        let orphan = path(".t3dd.toml.b0.t3dd-writing")?;
        storage.write(&orphan, b"orphan").map_err(io)?;
        replace_files(
            &mut StorageCalls::immediate(&storage),
            &[FileWrite {
                path: &settings,
                bytes: b"[project]",
            }],
            &options(PersistSync::Full, None),
        )?;
        assert!(!storage.exists(&orphan));
        assert_eq!(read_now(&storage, &settings)?, b"[project]");
        Ok(())
    }

    #[test]
    fn persist_copies_ignore_names_not_numbers() -> Outcome {
        let storage = MemoryStorage::new();
        let a = path("a.toml")?;
        let folder = copies_folder(&a).ok_or("a folder")?;
        let notes = folder.join("notes.txt").ok_or("a name")?;
        storage.write(&notes, b"mine").map_err(io)?;
        for version in [&b"one"[..], b"two", b"three"] {
            replace_files(
                &mut StorageCalls::immediate(&storage),
                &[FileWrite {
                    path: &a,
                    bytes: version,
                }],
                &options(PersistSync::Full, None),
            )?;
        }
        let copies = copies_of(&mut StorageCalls::immediate(&storage), &a)?;
        assert_eq!(copies.len(), 2);
        assert!(copies.iter().all(|copy| copy.file_name() != "notes.txt"));
        assert_eq!(read_now(&storage, &notes)?, b"mine");
        Ok(())
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn file_made_aside_is_named_by_a_whole_token() {
        // The form on disk, byte for byte: the name, a dot, 32 hexadecimal digits, `.new`.
        // The numbers are its witness, written by hand.
        let real = std::path::Path::new("project/held.lock");
        let aside = super::native::aside_of(real).display().to_string();
        let token = aside
            .strip_prefix("project/held.lock.")
            .and_then(|rest| rest.strip_suffix(".new"))
            .unwrap_or_default();
        assert_eq!(token.len(), 32, "{aside}");
        assert!(
            token.bytes().all(|byte| byte.is_ascii_hexdigit()),
            "{aside}"
        );
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn lock_attempts_follow_their_setting() -> Outcome {
        let aside = path("aside")?;
        // A file made aside that another writer takes first, `taken` times in a row: what is
        // held, and the files made.
        let made = |taken: u32, attempts: u32| {
            let mut tries = 0;
            let held = super::native::held_within(attempts, || {
                tries += 1;
                Ok(if tries > taken {
                    super::native::Aside::Held(tries)
                } else {
                    super::native::Aside::Lost(StorageError::failed(&aside, "taken".to_owned()))
                })
            });
            (held.ok(), tries)
        };
        // Three taken: four attempts hold the fourth file, three give up after the third.
        assert_eq!(made(3, 4), (Some(4), 4));
        assert_eq!(made(3, 3), (None, 3));
        // Held at once: one attempt, whatever the setting.
        assert_eq!(made(0, 64), (Some(1), 1));
        // Out of the range of the setting, the lock is refused with it, nothing made.
        let lock = path("held.lock")?;
        let native = NativeFiles::new(Vec::new());
        let memory = MemoryStorage::new();
        for attempts in [0, crate::settings::bounds::PERSIST_LOCK_ATTEMPTS_MOST + 1] {
            let said = format!(
                "`persist.lock_attempts` is {attempts}, out of its range: {} to {}",
                crate::settings::bounds::PERSIST_LOCK_ATTEMPTS_LEAST,
                crate::settings::bounds::PERSIST_LOCK_ATTEMPTS_MOST
            );
            for backend in [&native as &dyn StorageBackend, &memory] {
                let refused = backend.create_locked(&lock, attempts).err();
                assert_eq!(refused.map(|error| error.cause), Some(said.clone()));
            }
        }
        assert!(memory.create_locked(&lock, 1).is_ok());
        Ok(())
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn temporary_of_another_process_with_its_record_is_never_an_orphan() -> Outcome {
        let folder = TestFolder::new("t3dd-persist-two");
        let roots = || {
            vec![
                (StorageRoot::Project, folder.path().join("project")),
                (StorageRoot::Backup, folder.path().join("backup")),
            ]
        };
        // This process lists `pending/` once, while it is empty.
        let this = NativeFiles::new(roots());
        let other_file = path("other.toml")?;
        replace_files(
            &mut StorageCalls::immediate(&this),
            &[FileWrite {
                path: &other_file,
                bytes: b"x",
            }],
            &options(PersistSync::Full, None),
        )?;
        // Another process cuts its write after its record: temporaries and record stay.
        let other = NativeFiles::new(roots());
        let (a, _) = cut_second_write(&other, PersistSync::Full, CutPoint::AfterRecord)?;
        let scenes = path("scenes")?;
        let temporaries = |storage: &NativeFiles| -> Result<usize, CommandError> {
            Ok(StorageCalls::immediate(storage)
                .list(&scenes)
                .map_err(io)?
                .iter()
                .filter(|name| name.ends_with(TEMP_SUFFIX))
                .count())
        };
        assert_eq!(temporaries(&other)?, 2);
        // This process writes the same file: it does not know the record, finds it before
        // taking the other's temporary for an orphan, lists `pending/` again and ends the
        // other's write first (both its files), never writing over it half done.
        let written = replace_files(
            &mut StorageCalls::immediate(&this),
            &[FileWrite {
                path: &a,
                bytes: b"a3",
            }],
            &options(PersistSync::Full, None),
        )?;
        assert_eq!(written.resumed.len(), 1);
        assert_eq!(written.resumed[0].kind, ResumeKind::Completed);
        assert_eq!(temporaries(&this)?, 0);
        assert_eq!(read_now(&this, &a)?, b"a3");
        assert_eq!(read_now(&this, &path("scenes/b.toml")?)?, b"b2");
        Ok(())
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn write_of_another_process_still_going_is_never_resumed() -> Outcome {
        // Erased at the end of the test, failed or not.
        let folder = TestFolder::new("t3dd-persist-live");
        let roots = || {
            vec![
                (StorageRoot::Project, folder.path().join("project")),
                (StorageRoot::Backup, folder.path().join("backup")),
            ]
        };
        // Another process has written its record and its temporaries, and still holds the
        // lock of one: its write goes on.
        let other = NativeFiles::new(roots());
        let (a, _) = cut_second_write(&other, PersistSync::Full, CutPoint::AfterRecord)?;
        let scenes = path("scenes")?;
        let temporary = StorageCalls::immediate(&other)
            .list(&scenes)
            .map_err(io)?
            .into_iter()
            .find(|name| name.ends_with(TEMP_SUFFIX))
            .and_then(|name| scenes.join(&name))
            .ok_or("a temporary")?;
        let held = other.try_lock(&temporary).map_err(io)?;
        assert!(held.is_some());
        // This process writes the same file: busy, nothing of the other's touched.
        let this = NativeFiles::new(roots());
        let busy = replace_files(
            &mut StorageCalls::immediate(&this),
            &[FileWrite {
                path: &a,
                bytes: b"a3",
            }],
            &options(PersistSync::Full, None),
        );
        assert_eq!(busy.err().map(|error| error.code()), Some(codes::BUSY));
        assert_eq!(read_now(&this, &a)?, b"a1");
        // Its write over (the lock given back), the record is resumed, then the file written.
        drop(held);
        let written = replace_files(
            &mut StorageCalls::immediate(&this),
            &[FileWrite {
                path: &a,
                bytes: b"a3",
            }],
            &options(PersistSync::Full, None),
        )?;
        assert_eq!(written.resumed.len(), 1);
        assert_eq!(read_now(&this, &a)?, b"a3");
        Ok(())
    }

    /// The copy kept of a file that is a symbolic link holds its text, whatever the link names
    /// and whatever its target becomes. Fault seen failing: the copy was a link of the link,
    /// which named nothing from the reserve.
    #[cfg(unix)]
    #[test]
    fn the_copy_kept_of_a_symbolic_link_holds_its_text() -> Outcome {
        let folder = TestFolder::new("t3dd-persist-symbolic");
        let project = folder.path().join("project");
        std::fs::create_dir_all(&project)?;
        std::fs::write(project.join("target.toml"), b"one")?;
        let storage = NativeFiles::new(vec![
            (StorageRoot::Project, project.clone()),
            (StorageRoot::Backup, folder.path().join("backup")),
        ]);
        let mut calls = StorageCalls::immediate(&storage);
        let targets = [
            ("relative.toml", "target.toml".into()),
            ("absolute.toml", project.join("target.toml")),
        ];
        for (name, target) in &targets {
            std::fs::write(project.join("target.toml"), b"one")?;
            std::os::unix::fs::symlink(target, project.join(name))?;
            let file = path(name)?;
            let write = [FileWrite {
                path: &file,
                bytes: b"two",
            }];
            replace_files(&mut calls, &write, &options(PersistSync::None, None))?;
        }
        std::fs::write(project.join("target.toml"), b"three")?;
        for (name, _) in &targets {
            let copy = copies_of(&mut calls, &path(name)?)?.pop().ok_or("a copy")?;
            assert_eq!(calls.read(&copy).map_err(io)?, b"one", "{name}");
        }
        Ok(())
    }

    /// A file written that is a symbolic link stays one, and the file it names takes the text,
    /// in its folder or in another folder of the project; its kept copy put back goes the same
    /// way. Fault seen failing: the link became a file, and its target kept the old text.
    #[cfg(unix)]
    #[test]
    fn a_symbolic_link_written_stays_a_link_and_its_target_is_written() -> Outcome {
        let folder = TestFolder::new("t3dd-persist-link-kept");
        let project = folder.path().join("project");
        let shared = project.join("shared");
        std::fs::create_dir_all(&shared)?;
        let storage = NativeFiles::new(vec![
            (StorageRoot::Project, project.clone()),
            (StorageRoot::Backup, folder.path().join("backup")),
        ]);
        let mut calls = StorageCalls::immediate(&storage);
        for (name, target) in [
            ("inside.toml", project.join("target.toml")),
            ("elsewhere.toml", shared.join("target.toml")),
        ] {
            let link = project.join(name);
            let is_link = || std::fs::symlink_metadata(&link).is_ok_and(|found| found.is_symlink());
            std::fs::write(&target, b"one")?;
            std::os::unix::fs::symlink(&target, &link)?;
            let file = path(name)?;
            let write = [FileWrite {
                path: &file,
                bytes: b"two",
            }];
            replace_files(&mut calls, &write, &options(PersistSync::Full, None))?;
            assert!(is_link(), "{name}: the link became a file");
            assert_eq!(std::fs::read(&target)?, b"two", "{name}");
            let copy = copies_of(&mut calls, &file)?.pop().ok_or("a copy")?;
            put_copy_back(&mut calls, &file, &copy, true).map_err(io)?;
            assert!(is_link(), "{name}: put back over the link");
            assert_eq!(std::fs::read(&target)?, b"one", "{name}");
        }
        // Its target gone, a link names no file: the one written takes its place.
        std::fs::remove_file(shared.join("target.toml"))?;
        let file = path("elsewhere.toml")?;
        let write = [FileWrite {
            path: &file,
            bytes: b"new",
        }];
        replace_files(&mut calls, &write, &options(PersistSync::None, None))?;
        assert_eq!(std::fs::read(project.join("elsewhere.toml"))?, b"new");
        Ok(())
    }

    /// A link of any root that leads to a file of settings, of the user or of the copies is refused
    /// before any effect: the gate reads no disk, and let the call pass by its names. The same files
    /// by their own names are written. Fault seen failing: the links not followed
    /// (`NativeFiles::onto_kept` answering none), and the file of settings took the text.
    #[cfg(unix)]
    #[test]
    fn a_link_never_reaches_a_file_kept() -> Outcome {
        use std::os::unix::fs::symlink;
        let folder = TestFolder::new("t3dd-persist-link-kept");
        let (project, user) = (folder.path().join("project"), folder.path().join("user"));
        let (local, backup) = (folder.path().join("local"), folder.path().join("backup"));
        for made in [&project.join("settings"), &user, &local, &backup] {
            std::fs::create_dir_all(made)?;
        }
        let kept = [project.join("settings/project.toml"), user.join("a.json")];
        for file in &kept {
            std::fs::write(file, b"one")?;
        }
        symlink("settings/project.toml", project.join("near.toml"))?;
        symlink("settings", project.join("folder"))?;
        symlink(&kept[0], local.join("file.toml"))?;
        symlink(&user, local.join("user"))?;
        let storage = NativeFiles::new(vec![
            (StorageRoot::Project, project),
            (StorageRoot::User, user),
            (StorageRoot::Local, local),
            (StorageRoot::Backup, backup),
        ]);
        let mut calls = StorageCalls::immediate(&storage);
        let mut write = |text: &str| -> Outcome<Result<(), CommandError>> {
            let file = StoragePath::parse(text).ok_or("a path")?;
            let write = [FileWrite {
                path: &file,
                bytes: b"two",
            }];
            Ok(replace_files(&mut calls, &write, &options(PersistSync::None, None)).map(|_| ()))
        };
        for text in [
            "project:near.toml",
            "project:folder/project.toml",
            "project:folder/platforms/new.toml",
            "local:file.toml",
            "local:user/a.json",
            "local:user/new.json",
        ] {
            let refused = write(text)?.err().ok_or("refused")?;
            assert_eq!(refused.code(), codes::LINK_OUTSIDE_PROJECT, "{text}");
            for file in &kept {
                assert_eq!(std::fs::read(file)?, b"one", "{text}");
            }
        }
        for text in ["project:settings/project.toml", "user:a.json", "local:b"] {
            write(text)??;
        }
        Ok(())
    }

    /// A file of the project that is a link out of the folder of the project, or lies in a folder
    /// that is one, is refused before any effect (`command.link_outside_project`): the file out of
    /// the project, the link and the folders of the project are as they were, no copy is kept, and
    /// a rename onto it, which a copy put back makes, is refused too. A link of another root (the
    /// file for all the projects, in the folder of the person) is still written through. Fault seen
    /// failing: the write went through the link, and the file out of the project took its text.
    #[cfg(unix)]
    #[test]
    fn a_write_never_leaves_the_project_by_a_link() -> Outcome {
        let folder = TestFolder::new("t3dd-persist-link-out");
        let (project, away) = (folder.path().join("project"), folder.path().join("away"));
        let user = folder.path().join("user");
        for made in [&project, &away, &user] {
            std::fs::create_dir_all(made)?;
        }
        std::fs::write(away.join("target.toml"), b"one")?;
        std::os::unix::fs::symlink(away.join("target.toml"), project.join("file.toml"))?;
        std::os::unix::fs::symlink(&away, project.join("folder"))?;
        std::os::unix::fs::symlink(away.join("target.toml"), user.join("all.toml"))?;
        let backup = folder.path().join("backup");
        let storage = NativeFiles::new(vec![
            (StorageRoot::Project, project.clone()),
            (StorageRoot::User, user),
            (StorageRoot::Backup, backup.clone()),
        ]);
        let mut calls = StorageCalls::immediate(&storage);
        let names = |at: &std::path::Path| -> Outcome<Vec<String>> {
            let mut names = std::fs::read_dir(at)?
                .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
                .collect::<Result<Vec<_>, _>>()?;
            names.sort();
            Ok(names)
        };
        for (relative, place) in [
            ("file.toml", away.join("target.toml")),
            ("folder/target.toml", away.join("target.toml")),
            ("folder/new.toml", away.join("new.toml")),
        ] {
            let file = path(relative)?;
            let write = [FileWrite {
                path: &file,
                bytes: b"two",
            }];
            let refused = replace_files(&mut calls, &write, &options(PersistSync::Full, None))
                .err()
                .ok_or("refused")?;
            assert_eq!(refused.code(), codes::LINK_OUTSIDE_PROJECT, "{relative}");
            let message = refused.to_string();
            let place = std::fs::canonicalize(place.parent().ok_or("a folder")?)?
                .join(place.file_name().ok_or("a name")?);
            assert!(message.contains(&file.to_text()), "{message}");
            assert!(message.contains(&place.display().to_string()), "{message}");
            assert_eq!(
                std::fs::read(away.join("target.toml"))?,
                b"one",
                "{relative}"
            );
            assert_eq!(names(&away)?, ["target.toml"], "{relative}");
            assert_eq!(names(&project)?, ["file.toml", "folder"], "{relative}");
            assert!(!backup.exists(), "{relative}: nothing kept, no record");
        }
        // A rename onto the link, as a copy put back makes it: refused, the target kept.
        std::fs::write(project.join("copy"), b"three")?;
        let refused = calls.rename(&path("copy")?, &path("file.toml")?, false);
        assert!(refused.is_err(), "{refused:?}");
        assert_eq!(std::fs::read(away.join("target.toml"))?, b"one");
        // The file for all the projects keeps its way: written through its link.
        let all = StoragePath::new(StorageRoot::User, "all.toml").ok_or("a path")?;
        let write = [FileWrite {
            path: &all,
            bytes: b"four",
        }];
        replace_files(&mut calls, &write, &options(PersistSync::None, None))?;
        assert_eq!(std::fs::read(away.join("target.toml"))?, b"four");
        Ok(())
    }

    /// A test folder named `name` with a folder `project` and a folder `away` out of it, which
    /// holds `mine.toml`; the folder `profiles` of the project is a link to `away`.
    #[cfg(unix)]
    fn project_with_link_away(
        name: &str,
    ) -> Outcome<(TestFolder, std::path::PathBuf, std::path::PathBuf)> {
        let folder = TestFolder::new(name);
        let (project, away) = (folder.path().join("project"), folder.path().join("away"));
        for made in [&project, &away] {
            std::fs::create_dir_all(made)?;
        }
        std::fs::write(away.join("mine.toml"), b"mine")?;
        std::os::unix::fs::symlink(&away, project.join("profiles"))?;
        Ok((folder, project, away))
    }

    /// On a volume whose final paths the system does not tell (some RAM disks, virtual disks and
    /// network shares under Windows), a path is still resolved as the system resolves it
    /// elsewhere, a file of the project lies within it, and a link out of it is still seen; a file
    /// that is not there keeps the refusal of the system. Fault (request 54): on such a volume every
    /// write of a project was refused or, where the system says that the path is not found, left
    /// the project by a link.
    #[cfg(any(unix, windows))]
    #[test]
    fn a_volume_that_tells_no_final_path_keeps_its_projects_written() -> Outcome {
        use native::{final_path_by, landing_out_of_by};
        #[cfg(unix)]
        use std::os::unix::fs::symlink as link_to_folder;
        // On Windows it asks the right to make links: the developer mode, or an administrator.
        #[cfg(windows)]
        use std::os::windows::fs::symlink_dir as link_to_folder;
        let folder = TestFolder::new("t3dd-persist-no-final-path");
        // The folder of the temporary files may be named by a short name of Windows, which only
        // the system lengthens; asked in the form of a person, `C:\...`, not in the system's.
        let root = std::fs::canonicalize(folder.path())?;
        let root = std::path::PathBuf::from(root.to_string_lossy().trim_start_matches(r"\\?\"));
        let (project, away) = (root.join("Project"), root.join("away"));
        for made in [&project.join("Sub"), &away] {
            std::fs::create_dir_all(made)?;
        }
        std::fs::write(project.join("Sub/file.toml"), b"one")?;
        std::fs::write(away.join("mine.toml"), b"mine")?;
        link_to_folder(&away, project.join("out"))?;
        // A link written from its own folder.
        link_to_folder("Sub", project.join("within"))?;
        let resolve = |path: &std::path::Path| {
            final_path_by(path, &|_| Err(std::io::Error::other("no final path")))
        };
        for asked in [
            project.clone(),
            project.join("Sub/file.toml"),
            project.join("Sub").join("..").join("within/file.toml"),
            project.join("out/mine.toml"),
        ] {
            assert_eq!(resolve(&asked)?, std::fs::canonicalize(&asked)?);
        }
        let landing = |name: &str| landing_out_of_by(&project.join(name), &project, &resolve);
        for within in [
            "Sub/file.toml",
            "within/file.toml",
            "within/new.toml",
            "new",
        ] {
            assert_eq!(landing(within)?, None, "{within}");
        }
        let away = std::fs::canonicalize(&away)?;
        for out in ["mine.toml", "new.toml"] {
            assert_eq!(landing(&format!("out/{out}"))?, Some(away.join(out)));
        }
        // A link that is there and that nothing resolves is said to lead out, not passed over: the
        // folder above it, the project, would answer for it.
        let link = project.join("out");
        let unread = |path: &std::path::Path| {
            if path.starts_with(&link) {
                Err(std::io::Error::other("no final path"))
            } else {
                std::fs::canonicalize(path)
            }
        };
        for asked in [link.join("mine.toml"), link.join("new.toml")] {
            let place = landing_out_of_by(&asked, &project, &unread)?;
            assert_eq!(place, Some(asked));
        }
        // A link that leads to itself, as the system resolves: it says no place either.
        link_to_folder("round", project.join("round"))?;
        let round = project.join("round").join("new.toml");
        assert_eq!(native::landing_out_of(&round, &project)?, Some(round));
        let absent = resolve(&project.join("absent"));
        assert!(absent.is_err_and(|refusal| refusal.to_string() == "no final path"));
        // A folder that ignores the case, as the disks of Windows and macOS do: one file.
        let other_case = project.join("sub/FILE.toml");
        if other_case.exists() {
            assert_eq!(resolve(&other_case)?, std::fs::canonicalize(&other_case)?);
        }
        Ok(())
    }

    /// A removal of a file of the project that lies in a folder that is a link out of the folder
    /// of the project is refused before any effect (`command.link_outside_project`): the file out
    /// of the project stays, no copy is kept. Fault seen failing: the removal copied the file of
    /// the person into the kept copies, then removed it.
    #[cfg(unix)]
    #[test]
    fn a_removal_never_leaves_the_project_by_a_link() -> Outcome {
        let (folder, project, away) = project_with_link_away("t3dd-persist-link-removal")?;
        let backup = folder.path().join("backup");
        let storage = NativeFiles::new(vec![
            (StorageRoot::Project, project),
            (StorageRoot::Backup, backup.clone()),
        ]);
        let mut calls = StorageCalls::immediate(&storage);
        let file = path("profiles/mine.toml")?;
        let refused = remove_files(&mut calls, &[&file], &options(PersistSync::Full, None))
            .err()
            .ok_or("refused")?;
        assert_eq!(refused.code(), codes::LINK_OUTSIDE_PROJECT);
        assert!(refused.to_string().contains(&file.to_text()), "{refused}");
        assert_eq!(std::fs::read(away.join("mine.toml"))?, b"mine");
        assert!(!backup.exists(), "nothing kept, no record");
        Ok(())
    }

    /// A dry run of a write or of a removal of a file of the project that leads out of the folder
    /// of the project by a link is refused as the call itself is (`command.link_outside_project`),
    /// nothing touched. Fault seen failing: the dry run answered the write and the removal it
    /// planned, and the call itself was then refused.
    #[cfg(unix)]
    #[test]
    fn a_dry_run_is_refused_as_the_call_by_a_link_out_of_the_project() -> Outcome {
        let (_folder, project, away) = project_with_link_away("t3dd-persist-link-dry-run")?;
        let storage = NativeFiles::new(vec![(StorageRoot::Project, project)]);
        let mut calls = StorageCalls::immediate(&storage);
        let file = path("profiles/mine.toml")?;
        let write = [FileWrite {
            path: &file,
            bytes: b"two",
        }];
        let planned = WrittenFiles::planned(&calls, &write);
        assert_eq!(
            planned.as_ref().err().map(CommandError::code),
            Some(codes::LINK_OUTSIDE_PROJECT),
            "{planned:?}"
        );
        let planned = RemovedFiles::planned(&mut calls, &[&file]);
        assert_eq!(
            planned.as_ref().err().map(CommandError::code),
            Some(codes::LINK_OUTSIDE_PROJECT),
            "{planned:?}"
        );
        assert_eq!(std::fs::read(away.join("mine.toml"))?, b"mine");
        Ok(())
    }

    /// The native storage refuses a write, a temporary under its lock or a removal of a file of the
    /// project that leads out of the folder of the project by a link, as it refuses a rename onto
    /// it: the roll back of a resumed write, which writes and removes, never reaches a file of the
    /// person, and a copy put back leaves no temporary there. Fault seen failing: the write changed
    /// the file out of the project, the removal removed it, and the temporary was made there.
    #[cfg(unix)]
    #[test]
    fn the_native_storage_writes_and_removes_nothing_out_of_the_project() -> Outcome {
        let (_folder, project, away) = project_with_link_away("t3dd-persist-link-native")?;
        let storage = NativeFiles::new(vec![(StorageRoot::Project, project.clone())]);
        let mut calls = StorageCalls::immediate(&storage);
        let file = path("profiles/mine.toml")?;
        let written = calls.write(&file, b"two", false);
        assert!(written.is_err(), "{written:?}");
        assert_eq!(std::fs::read(away.join("mine.toml"))?, b"mine");
        let removed = calls.remove(&file);
        assert!(removed.is_err(), "{removed:?}");
        assert_eq!(std::fs::read(away.join("mine.toml"))?, b"mine");
        // A temporary beside it, as a copy put back writes it once its rename is refused.
        let temp = path("profiles/.mine.toml.back-1.tmp")?;
        let locked = calls.write_holding_lock(&temp, b"two", false);
        assert!(locked.is_err(), "{locked:?}");
        assert_eq!(
            std::fs::read_dir(&away)?.count(),
            1,
            "nothing made out of the project"
        );
        // Within the project, both still work.
        let inside = path("inside.toml")?;
        calls.write(&inside, b"one", false).map_err(io)?;
        assert_eq!(std::fs::read(project.join("inside.toml"))?, b"one");
        calls.remove(&inside).map_err(io)?;
        assert!(!project.join("inside.toml").exists());
        Ok(())
    }

    /// A write through a symbolic link syncs the folder of its target as `persist.sync` says:
    /// once with `full`, never with `none`. Fault seen failing: `none` synced it.
    #[cfg(not(any(target_family = "wasm", windows)))]
    #[test]
    fn the_folder_of_a_link_target_is_synced_as_persist_sync_says() -> Outcome {
        use crate::test_support::folders_synced_count;
        let folder = TestFolder::new("t3dd-persist-link-sync");
        let project = folder.path().join("project");
        let shared = project.join("shared");
        std::fs::create_dir_all(&shared)?;
        std::fs::write(shared.join("target.toml"), b"one")?;
        std::os::unix::fs::symlink(shared.join("target.toml"), project.join("link.toml"))?;
        let storage = NativeFiles::new(vec![(StorageRoot::Project, project)]);
        let file = path("link.toml")?;
        let synced = |sync: PersistSync| -> Outcome<usize> {
            let before = folders_synced_count();
            let options = PersistOptions {
                keeps_copies: false,
                ..options(sync, None)
            };
            let write = [FileWrite {
                path: &file,
                bytes: b"two",
            }];
            replace_files(&mut StorageCalls::immediate(&storage), &write, &options)?;
            Ok(folders_synced_count() - before)
        };
        assert_eq!(synced(PersistSync::None)?, 0);
        // The folder of the target, then the one of the link.
        assert_eq!(synced(PersistSync::Full)?, 2);
        assert_eq!(std::fs::read(shared.join("target.toml"))?, b"two");
        Ok(())
    }

    /// A file put onto the target of a link on another disk, which no rename crosses: the target
    /// takes its bytes, and nothing stays beside it nor at its old place. A temporary still under
    /// its lock is read through the handle that holds it, the one a lock lets read on Windows;
    /// a file no lock holds is read by its path.
    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn a_file_put_on_another_disk_leaves_nothing_behind() -> Outcome {
        let folder = TestFolder::new("t3dd-persist-other-disk");
        let (here, there) = (folder.path().join("here"), folder.path().join("there"));
        std::fs::create_dir_all(&there)?;
        let storage = NativeFiles::new(vec![(StorageRoot::Project, here.clone())]);
        let made = path("made")?;
        let lock = storage
            .write_locked(&made, b"two", true)
            .map_err(io)?
            .ok_or("the lock")?;
        let held = storage.held_handle(&here.join("made")).ok_or("held")?;
        for (bytes, handle) in [(b"two", Some(&*held)), (b"six", None)] {
            std::fs::write(there.join("target"), b"one")?;
            if handle.is_none() {
                std::fs::write(here.join("made"), bytes)?;
            }
            native::copied_onto(&here.join("made"), handle, &there.join("target"), true)
                .map_err(io)?;
            assert_eq!(std::fs::read(there.join("target"))?, bytes);
            assert_eq!(std::fs::read_dir(&here)?.count(), 0);
            assert_eq!(std::fs::read_dir(&there)?.count(), 1);
        }
        drop(lock);
        drop(held);
        assert!(storage.held_handle(&here.join("made")).is_none());
        Ok(())
    }

    /// A temporary under its lock is copied onto another disk from the handle that holds the lock,
    /// never by its path: another file put at its path meanwhile is not what the target takes.
    /// Fault seen failing: the copy opened the path again, which a lock refuses on Windows; here,
    /// where a lock leaves the reading free, the target took the other file.
    #[cfg(unix)]
    #[test]
    fn a_copy_onto_another_disk_reads_the_temporary_by_its_lock() -> Outcome {
        let folder = TestFolder::new("t3dd-persist-other-disk-lock");
        let (here, there) = (folder.path().join("here"), folder.path().join("there"));
        std::fs::create_dir_all(&there)?;
        std::fs::write(there.join("target"), b"one")?;
        let storage = NativeFiles::new(vec![(StorageRoot::Project, here.clone())]);
        let _lock = storage
            .write_locked(&path("made")?, b"two", false)
            .map_err(io)?
            .ok_or("the lock")?;
        std::fs::write(here.join("other"), b"not this")?;
        std::fs::rename(here.join("other"), here.join("made"))?;
        let held = storage.held_handle(&here.join("made"));
        native::copied_onto(
            &here.join("made"),
            held.as_deref(),
            &there.join("target"),
            false,
        )
        .map_err(io)?;
        assert_eq!(std::fs::read(there.join("target"))?, b"two");
        Ok(())
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn an_absent_root_is_told_absent() -> Outcome {
        // Erased at the end of the test, failed or not.
        let folder = TestFolder::new("t3dd-persist-root");
        std::fs::create_dir_all(folder.path().join("project"))?;
        std::fs::write(folder.path().join("a-file"), b"not a folder")?;
        let storage = NativeFiles::new(vec![
            (StorageRoot::Project, folder.path().join("project")),
            (StorageRoot::User, folder.path().join("absent")),
            (StorageRoot::Local, folder.path().join("a-file")),
        ]);
        let mut calls = StorageCalls::immediate(&storage);
        assert!(
            calls.root_exists(StorageRoot::Project).map_err(io)?,
            "a folder there"
        );
        assert!(
            !calls.root_exists(StorageRoot::User).map_err(io)?,
            "a folder absent"
        );
        let file = calls.root_exists(StorageRoot::Local);
        assert!(
            file.as_ref()
                .is_err_and(|refused| refused.cause.contains("not a folder")),
            "a file in its place is not a folder: {file:?}"
        );
        assert!(
            !calls.root_exists(StorageRoot::Backup).map_err(io)?,
            "a root not given"
        );
        Ok(())
    }

    #[test]
    fn a_root_of_memory_exists() -> Outcome {
        let storage = MemoryStorage::new();
        let mut calls = StorageCalls::immediate(&storage);
        for root in StorageRoot::ALL {
            assert!(calls.root_exists(root).map_err(io)?, "{}", root.as_str());
        }
        Ok(())
    }

    /// Fixed (structure): the methods of `StorageBackend`.
    const STORAGE_METHODS: usize = 10;

    /// A backend that counts each method called and keeps a memory of names.
    #[derive(Default)]
    struct EveryMethodCounted {
        /// One count per method of the trait, in the order of the trait.
        calls: [AtomicU64; STORAGE_METHODS],
        names: PendingNames,
    }

    impl EveryMethodCounted {
        fn called(&self, method: usize) {
            self.calls[method].fetch_add(1, Ordering::Relaxed);
        }
    }

    impl StorageBackend for EveryMethodCounted {
        fn begin(&self, _op: StorageOp<'_>, _wake: StorageWake) -> StorageStart {
            self.called(0);
            StorageStart::Ready(Ok(StorageAnswer::Done))
        }
        fn take(&self, _ticket: StorageTicket) -> Option<StorageResult> {
            self.called(1);
            None
        }
        fn woken(&self, _out: &mut dyn FnMut(StorageWake)) {
            self.called(2);
        }
        fn answers_at_once(&self) -> bool {
            self.called(3);
            true
        }
        fn try_lock(&self, _path: &StoragePath) -> Result<Option<StorageLock>, StorageError> {
            self.called(4);
            Ok(None)
        }
        fn write_locked(
            &self,
            _path: &StoragePath,
            _bytes: &[u8],
            _sync: bool,
        ) -> Result<Option<StorageLock>, StorageError> {
            self.called(5);
            Ok(None)
        }
        fn create_locked(
            &self,
            _path: &StoragePath,
            _attempts: u32,
        ) -> Result<StorageLock, StorageError> {
            self.called(6);
            Ok(StorageLock::new(Box::new(())))
        }
        fn pending_names(&self) -> Option<&PendingNames> {
            self.called(7);
            Some(&self.names)
        }
        fn holds_root(&self, _root: StorageRoot) -> bool {
            self.called(8);
            false
        }
        fn link_out_of_project(&self, _path: &StoragePath) -> Result<Option<String>, StorageError> {
            self.called(9);
            Ok(None)
        }
    }

    /// A storage of one folder, with no place for the copies: a file is written without a copy,
    /// no interrupted write to settle first.
    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    #[test]
    fn a_storage_without_a_backup_folder_writes_without_copy() -> Outcome {
        let folder = TestFolder::new("t3dd-no-backup");
        let native = NativeFiles::new(vec![(StorageRoot::Local, folder.path().to_path_buf())]);
        let file = StoragePath::new(StorageRoot::Local, "a.toml").ok_or("a path")?;
        let options = PersistOptions {
            keeps_copies: false,
            ..options(PersistSync::None, None)
        };
        for bytes in [b"one", b"two"] {
            replace_files(
                &mut StorageCalls::immediate(&native),
                &[FileWrite { path: &file, bytes }],
                &options,
            )?;
            assert_eq!(std::fs::read(folder.path().join("a.toml"))?, bytes);
        }
        Ok(())
    }

    #[test]
    fn an_arc_relays_every_method_of_its_storage() -> Outcome {
        let counted = std::sync::Arc::new(EveryMethodCounted::default());
        let shared: Box<dyn StorageBackend> = Box::new(std::sync::Arc::clone(&counted));
        let file = path("a.toml")?;
        let _started = shared.begin(StorageOp::Exists(&file), StorageWake::NOBODY);
        let _taken = shared.take(StorageTicket(1));
        shared.woken(&mut |_| {});
        let _at_once = shared.answers_at_once();
        let _tried = shared.try_lock(&file).map_err(io)?;
        let _written = shared.write_locked(&file, b"", false).map_err(io)?;
        let _created = shared.create_locked(&file, 1).map_err(io)?;
        // The memory of the names of the backend held, never the default of the trait.
        assert!(shared.pending_names().is_some());
        assert!(!shared.holds_root(StorageRoot::Backup));
        assert_eq!(shared.link_out_of_project(&file).map_err(io)?, None);
        for (method, calls) in counted.calls.iter().enumerate() {
            assert_eq!(calls.load(Ordering::Relaxed), 1, "method {method}");
        }
        Ok(())
    }

    #[test]
    fn a_registry_over_a_shared_memory_lists_pending_once() -> Outcome {
        let storage = std::sync::Arc::new(MemoryStorage::new());
        let mut builder = crate::registry::RegistryBuilder::new(
            crate::tests::DIRECTORY,
            &crate::tests::settings(),
            crate::tests::host(true),
        );
        builder.with_storage(Box::new(std::sync::Arc::clone(&storage)));
        builder.add_set(&crate::commands::CORE_SET)?;
        let registry = builder.freeze()?;
        let file = path("scenes/a.toml")?;
        for bytes in [b"a1", b"a2"] {
            replace_files(
                &mut StorageCalls::immediate(registry.storage()),
                &[FileWrite { path: &file, bytes }],
                &options(PersistSync::Full, None),
            )?;
        }
        // Two batches, one list of `pending/`: the names are kept by the memory behind the
        // `Arc`, as by the memory itself.
        assert_eq!(storage.listed(), 1);
        Ok(())
    }

    /// One write of `files` at once on `storage`.
    fn write_now(
        storage: &dyn StorageBackend,
        files: &[(&StoragePath, &[u8])],
        options: &PersistOptions,
    ) -> Result<WrittenFiles, CommandError> {
        let files: Vec<FileWrite<'_>> = files
            .iter()
            .map(|(path, bytes)| FileWrite { path, bytes })
            .collect();
        replace_files(&mut StorageCalls::immediate(storage), &files, options)
    }

    #[test]
    fn one_handler_writes_the_same_file_twice() -> Outcome {
        for later in [false, true] {
            for keeps_copies in [true, false] {
                let case = format!("later {later}, copies {keeps_copies}");
                let storage = MemoryStorage::new();
                storage.answer_later(later);
                storage.apply_at_release(later);
                let a = path("a.toml")?;
                let with = PersistOptions {
                    keeps_copies,
                    ..options(PersistSync::Full, None)
                };
                through_log(&storage, |calls| {
                    for bytes in [&b"one"[..], b"two"] {
                        replace_files(calls, &[FileWrite { path: &a, bytes }], &with)?;
                    }
                    Ok(())
                })?;
                assert_eq!(storage.read(&a).map_err(io)?, b"two", "{case}");
                assert_eq!(listed(&storage, &a), ["a.toml"], "{case}");
                assert_eq!(records_kept(&storage), 0, "{case}");
            }
        }
        Ok(())
    }

    #[test]
    fn one_handler_puts_two_versions_by_the_same_temporary() -> Outcome {
        for later in [false, true] {
            let storage = MemoryStorage::new();
            storage.exclusive_locks(true);
            storage.answer_later(later);
            storage.apply_at_release(later);
            let (a, aside) = (path("a.toml")?, path(".a.toml.back-1.t3dd-writing")?);
            through_log(&storage, |calls| {
                for bytes in [&b"one"[..], b"two"] {
                    put_by_temporary(calls, &FileWrite { path: &a, bytes }, &aside, (true, None))
                        .map_err(io)?;
                }
                Ok(())
            })?;
            assert_eq!(storage.read(&a).map_err(io)?, b"two", "later {later}");
        }
        Ok(())
    }

    /// The temporaries a storage writes under their lock.
    #[derive(Default)]
    struct TemporariesWritten(AtomicU64);

    impl StorageSpy for TemporariesWritten {
        fn lock(&self, asked: LockAsked<'_>) -> Result<(), StorageError> {
            if let LockAsked::Write { .. } = asked {
                self.0.fetch_add(1, Ordering::Relaxed);
            }
            Ok(())
        }
    }

    #[test]
    fn a_run_again_writes_no_temporary_again() -> Outcome {
        for keeps_copies in [true, false] {
            let memory = std::sync::Arc::new(MemoryStorage::new());
            memory.answer_later(true);
            memory.apply_at_release(true);
            let spied = Spied {
                inner: std::sync::Arc::clone(&memory),
                spy: TemporariesWritten::default(),
            };
            let a = path("a.toml")?;
            let with = PersistOptions {
                keeps_copies,
                ..options(PersistSync::Full, None)
            };
            let mut log = StorageLog::new(StorageWake::NOBODY);
            let mut runs = 0;
            loop {
                runs += 1;
                log.rewind();
                let done = replace_files(
                    &mut StorageCalls::new(&spied, &mut log),
                    &[FileWrite {
                        path: &a,
                        bytes: b"one",
                    }],
                    &with,
                );
                if !log.is_waiting() {
                    done?;
                    break;
                }
                memory.release();
            }
            assert!(runs > 1, "the storage answers later");
            assert_eq!(spied.spy.0.load(Ordering::Relaxed), 1);
        }
        Ok(())
    }

    #[test]
    fn a_path_given_twice_is_refused_before_anything() -> Outcome {
        let storage = MemoryStorage::new();
        let a = path("a.toml")?;
        let twice: &[(&StoragePath, &[u8])] = &[(&a, b"one"), (&a, b"two")];
        let refused = write_now(&storage, twice, &options(PersistSync::Full, None));
        assert_eq!(
            refused.err().map(|error| error.code()),
            Some(codes::INVALID_ARGUMENTS)
        );
        assert_eq!(storage.begun(), 0);
        // A dry run says the same.
        let files: Vec<FileWrite<'_>> = twice
            .iter()
            .map(|(path, bytes)| FileWrite { path, bytes })
            .collect();
        assert_eq!(
            WrittenFiles::planned(&StorageCalls::immediate(&storage), &files)
                .err()
                .map(|error| error.code()),
            Some(codes::INVALID_ARGUMENTS)
        );
        Ok(())
    }

    #[test]
    fn a_write_leaves_the_temporaries_of_a_file_named_after_its_own() -> Outcome {
        for keeps_copies in [true, false] {
            let storage = MemoryStorage::new();
            let a = path("a.toml")?;
            let batch = batch_name_of(1, 1);
            let other = path(&temporary_name("a.toml.bak", &batch))?;
            let own = path(&temporary_name("a.toml", &batch))?;
            storage.write(&other, b"cut").map_err(io)?;
            storage.write(&own, b"cut").map_err(io)?;
            let with = PersistOptions {
                keeps_copies,
                ..options(PersistSync::Full, None)
            };
            write_now(&storage, &[(&a, b"one")], &with)?;
            assert!(storage.exists(&other), "copies {keeps_copies}");
            assert!(!storage.exists(&own), "copies {keeps_copies}");
        }
        Ok(())
    }

    #[test]
    fn a_write_without_copy_settles_the_interrupted_one_first() -> Outcome {
        for (storage, _folder) in backends() {
            let (a, b) =
                cut_second_write(storage.as_ref(), PersistSync::Full, CutPoint::AfterRecord)?;
            let written = write_now(
                storage.as_ref(),
                &[(&a, b"a3")],
                &point_options(PersistSync::Full, None),
            )?;
            assert_eq!(written.resumed.len(), 1);
            // Nothing left to resume: the version of the record never comes back.
            let late = resume(
                &mut StorageCalls::immediate(storage.as_ref()),
                None,
                false,
                &options(PersistSync::Full, None),
            )?;
            assert_eq!(late, []);
            assert_eq!(read_now(storage.as_ref(), &a)?, b"a3");
            assert_eq!(read_now(storage.as_ref(), &b)?, b"b2");
        }
        Ok(())
    }

    #[test]
    fn a_write_without_copy_leaves_the_temporary_of_a_write_under_way() -> Outcome {
        let storage = MemoryStorage::new();
        let a = path("a.toml")?;
        let under_way = path(&temporary_name("a.toml", &batch_name_of(1, 1)))?;
        storage.write(&under_way, b"theirs").map_err(io)?;
        storage.hold_lock(&under_way);
        write_now(
            &storage,
            &[(&a, b"ours")],
            &point_options(PersistSync::Full, None),
        )?;
        assert_eq!(storage.read(&under_way).map_err(io)?, b"theirs");
        assert_eq!(storage.read(&a).map_err(io)?, b"ours");
        Ok(())
    }

    #[test]
    fn a_version_written_again_as_it_was_leaves_no_temporary_once_resumed() -> Outcome {
        for (storage, _folder) in backends() {
            let a = path("scenes/a.toml")?;
            for cut in [None, Some(CutPoint::AfterRecord)] {
                write_now(
                    storage.as_ref(),
                    &[(&a, b"same")],
                    &options(PersistSync::Full, cut),
                )?;
            }
            let calls = &mut StorageCalls::immediate(storage.as_ref());
            let outcomes = resume(calls, None, false, &options(PersistSync::Full, None))?;
            assert_eq!(outcomes[0].kind, ResumeKind::Completed);
            assert_eq!(
                calls.list(&a.folder()).map_err(io)?,
                [a.file_name().to_owned()]
            );
        }
        Ok(())
    }

    #[test]
    fn a_record_under_another_name_is_said_never_resumed() -> Outcome {
        let storage = MemoryStorage::new();
        let (a, _) = cut_second_write(&storage, PersistSync::Full, CutPoint::AfterRecord)?;
        let calls = &mut StorageCalls::immediate(&storage);
        let batch = records(calls)?.into_keys().next().ok_or("a record")?;
        let kept = record_path(&batch).ok_or("a path")?;
        let moved = record_path(&batch_name_of(2, 2)).ok_or("a path")?;
        calls.rename(&kept, &moved, false).map_err(io)?;
        let (found, unreadable) = records_and_unreadable(calls, true)?;
        assert!(found.is_empty());
        assert_eq!(unreadable, [moved.file_name().to_owned()]);
        assert_eq!(storage.read(&a).map_err(io)?, b"a1");
        Ok(())
    }

    #[test]
    fn a_path_given_twice_is_removed_once() -> Outcome {
        for (storage, _folder) in backends() {
            let a = path("a.toml")?;
            let kept = options(PersistSync::Full, None);
            write_now(storage.as_ref(), &[(&a, b"one")], &kept)?;
            let calls = &mut StorageCalls::immediate(storage.as_ref());
            let removed = remove_files(calls, &[&a, &a], &kept)?;
            assert_eq!(removed.files.len(), 1);
            assert_eq!(copies_of(calls, &a)?.len(), 1);
        }
        Ok(())
    }

    #[test]
    fn a_removal_without_copy_keeps_none() -> Outcome {
        for (storage, _folder) in backends() {
            let a = path("a.toml")?;
            let without = point_options(PersistSync::Full, None);
            write_now(storage.as_ref(), &[(&a, b"one")], &without)?;
            let calls = &mut StorageCalls::immediate(storage.as_ref());
            let removed = remove_files(calls, &[&a], &without)?;
            assert_eq!(removed.files.len(), 1);
            assert_eq!(removed.files[0].backup, None);
            assert!(!calls.exists(&a).map_err(io)?);
            assert_eq!(copies_of(calls, &a)?, []);
        }
        Ok(())
    }

    /// A cut of the power cannot be made here: what is proved is that each folder a write makes
    /// has its entry synced in the folder that holds it, once, and only when the write syncs.
    #[cfg(not(any(target_family = "wasm", windows)))]
    #[test]
    fn the_folders_a_write_makes_are_synced_in_those_that_hold_them() -> Outcome {
        use crate::test_support::folders_synced_count;
        let folder = TestFolder::new("t3dd-persist-folders");
        std::fs::create_dir_all(folder.path().join("project"))?;
        let storage = NativeFiles::new(vec![(StorageRoot::Project, folder.path().join("project"))]);
        let syncs = |relative: &str, sync: bool| -> Outcome<usize> {
            let before = folders_synced_count();
            let file = path(relative)?;
            StorageCalls::immediate(&storage)
                .write_holding_lock(&file, b"one", sync)
                .map_err(io)?;
            Ok(folders_synced_count() - before)
        };
        assert_eq!(syncs("one/two/a.ckpt", true)?, 2);
        assert_eq!(syncs("one/two/b.ckpt", true)?, 0);
        assert_eq!(syncs("three/a.ckpt", false)?, 0);
        Ok(())
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn a_file_made_aside_then_erased_by_another_is_made_again() -> Outcome {
        use native::{held_within, onto_its_name};
        let folder = TestFolder::new("t3dd-persist-aside");
        let real = folder.path().join("token.lock");
        let mut made = 0;
        held_within(2, || {
            made += 1;
            let aside = native::aside_of(&real);
            std::fs::write(&aside, b"").map_err(|failure| StorageError {
                path: String::new(),
                cause: failure.to_string(),
                not_found: false,
                waiting: false,
                keeps_no_lock: false,
            })?;
            // A harvest that takes the first one whole, before it has its name.
            if made == 1 {
                let _erased = std::fs::remove_file(&aside);
            }
            onto_its_name(&aside, &real)
        })
        .map_err(io)?;
        assert_eq!(made, 2);
        assert!(real.exists());
        // A name already taken is no loss: refused at once, the file made aside erased.
        let aside = native::aside_of(&real);
        std::fs::write(&aside, b"")?;
        assert!(onto_its_name(&aside, &real).is_err());
        assert!(!aside.exists());
        Ok(())
    }

    /// A disk that keeps no lock: every lock it is asked refused, said so.
    struct NoLocks;

    impl StorageSpy for NoLocks {
        fn lock(&self, asked: LockAsked<'_>) -> Result<(), StorageError> {
            let (LockAsked::Try(path)
            | LockAsked::Write { path, .. }
            | LockAsked::Create { path, .. }) = asked;
            Err(StorageError {
                keeps_no_lock: true,
                ..StorageError::failed(path, "no locks available".to_owned())
            })
        }
    }

    /// On a disk that keeps no lock, a write without copy declared for one puts its file in place
    /// anyway, no temporary left; `replace_files`, and the same write declared to refuse, leave the
    /// file as it was. The fault: on a network share without locks, the preferences of a person
    /// were never written.
    #[test]
    fn a_write_declared_for_a_disk_without_locks_puts_its_file_in_place() -> Outcome {
        let storage = Spied {
            inner: std::sync::Arc::new(MemoryStorage::new()),
            spy: NoLocks,
        };
        let file = path("preferences/layout.toml")?;
        storage.inner.write(&file, b"old").map_err(io)?;
        let without_copy = PersistOptions {
            keeps_copies: false,
            ..options(PersistSync::Full, None)
        };
        let write = FileWrite {
            path: &file,
            bytes: b"new",
        };
        let mut calls = StorageCalls::immediate(&storage);
        assert!(replace_files(&mut calls, &[write], &without_copy).is_err());
        let refused =
            replace_file_without_copy(&mut calls, &write, &without_copy, NoLockKept::Refused);
        assert!(refused.is_err(), "declared to refuse");
        assert_eq!(read_now(&storage, &file)?, b"old");
        let mut calls = StorageCalls::immediate(&storage);
        let written = replace_file_without_copy(
            &mut calls,
            &write,
            &without_copy,
            NoLockKept::WrittenUnlocked,
        )?;
        assert_eq!(read_now(&storage, &file)?, b"new");
        assert!(written.unlocked, "said written without its lock");
        let names = StorageCalls::immediate(&storage)
            .list(&file.folder())
            .map_err(io)?;
        assert_eq!(names, ["layout.toml"], "no temporary left");
        // A temporary a cut write left beside it, its lock unknown on this disk: an orphan, removed.
        // The fault: its lock refused, every later write of the file failed.
        let orphan_name = temporary_name("layout.toml", &batch_name_of(1, 1));
        let orphan = file
            .sibling(&orphan_name)
            .ok_or("a temporary beside the file")?;
        storage.inner.write(&orphan, b"cut").map_err(io)?;
        let mut calls = StorageCalls::immediate(&storage);
        replace_file_without_copy(
            &mut calls,
            &write,
            &without_copy,
            NoLockKept::WrittenUnlocked,
        )?;
        assert!(!storage.inner.exists(&orphan), "the orphan removed");
        // A write that keeps copies is no write without copy.
        let with_copies = options(PersistSync::Full, None);
        let kept = replace_file_without_copy(
            &mut calls,
            &write,
            &with_copies,
            NoLockKept::WrittenUnlocked,
        );
        assert!(kept.is_err());
        Ok(())
    }
}
