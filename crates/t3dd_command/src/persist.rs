//! The one way a command writes files, and the one store of kept copies of the engine
//! (docs/design/commandes.md §3.4.1, §3.18.7). Every file goes through `StorageBackend`, a
//! logical path (`StoragePath`) and never an absolute path of the system: `NativeFiles` on
//! the native platforms, `MemoryStorage` for the tests and the test host; the web brings its
//! own. A write is six times: temporaries (locked, hashed, synced per `persist.sync`), kept
//! copies (a hard link when it can, a copy otherwise, never none), a resume record, the
//! folders synced, the renames, the record removed. A write cut by a crash is completed or
//! rolled back at the next write of one of its files, or by `persist.pending.resume`; a
//! read never writes.

use core::fmt;
use core::sync::atomic::{AtomicU64, Ordering};
use std::collections::BTreeMap;
use std::sync::Mutex;

use t3dd_collections::ContentHash;

use crate::codes;
use crate::error::{CommandError, built};
use crate::settings::PersistSync;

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
    /// Every root.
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
        let valid = !clean.is_empty()
            && clean
                .split('/')
                .all(|part| !part.is_empty() && part != ".." && part != ".");
        valid.then(|| Self {
            root,
            relative: clean.to_owned(),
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
        format!("{}:{}", self.root.as_str(), self.relative)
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
}

impl StorageError {
    fn into_command(self) -> CommandError {
        built(
            codes::IO_FAILED,
            format!("input or output failed on {}: {}", self.path, self.cause),
        )
    }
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

/// The one path of a file (docs/design/commandes.md §3.18.7): read, write, list, rename,
/// link or copy, remove, sync. Each operation runs on a blocking task, never on a thread
/// of a frame.
pub trait StorageBackend: Send + Sync {
    /// The bytes of a file.
    fn read(&self, path: &StoragePath) -> Result<Vec<u8>, StorageError>;
    /// Writes a file whole, creating its folders; synced when `sync`.
    fn write(&self, path: &StoragePath, bytes: &[u8], sync: bool) -> Result<(), StorageError>;
    /// Renames `from` onto `to`, replacing it.
    fn rename(&self, from: &StoragePath, to: &StoragePath) -> Result<(), StorageError>;
    /// Removes a file; a missing file is not an error.
    fn remove(&self, path: &StoragePath) -> Result<(), StorageError>;
    /// Whether a file exists.
    fn exists(&self, path: &StoragePath) -> bool;
    /// The names of the files of a folder; empty when it does not exist.
    fn list(&self, folder: &StoragePath) -> Result<Vec<String>, StorageError>;
    /// Makes `to` hold the bytes of `from`: a hard link when it can (no byte copied), a
    /// copy otherwise, synced when `sync`.
    fn link_or_copy(
        &self,
        from: &StoragePath,
        to: &StoragePath,
        sync: bool,
    ) -> Result<(), StorageError>;
    /// Syncs the entries of a folder (macOS, Linux); nothing where the system has none.
    fn sync_folder(&self, folder: &StoragePath) -> Result<(), StorageError>;
    /// Takes the exclusive lock of a file; `None` when another holder has it.
    fn try_lock(&self, path: &StoragePath) -> Result<Option<StorageLock>, StorageError>;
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
    /// Where a test cuts the write.
    pub cut: Option<CutPoint>,
}

/// The folder of the resume records, under the reserve.
const PENDING_FOLDER: &str = "pending";
/// The folder of the kept copies, under the reserve.
const COPIES_FOLDER: &str = "copies";
/// The suffix of a temporary.
const TEMP_SUFFIX: &str = "t3dd-writing";
/// The suffix of a resume record.
const RECORD_SUFFIX: &str = "record";
/// The first line of a resume record: its format.
const RECORD_FORMAT: &str = "t3dd.persist-record.v1";
/// Digits of the number of a kept copy: copies sort by name.
const COPY_DIGITS: usize = 8;

/// The number drawn for the next batch of this process.
static NEXT_BATCH: AtomicU64 = AtomicU64::new(1);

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
        for line in &self.lines {
            let copy = line
                .copy
                .as_ref()
                .map_or_else(|| "-".to_owned(), StoragePath::to_text);
            let old = line
                .old
                .as_ref()
                .map_or_else(|| "absent".to_owned(), ToString::to_string);
            text.push_str(&format!(
                "file\t{}\t{}\t{copy}\t{old}\t{}\n",
                line.path.to_text(),
                line.temp.to_text(),
                line.new
            ));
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
fn copies_folder(path: &StoragePath) -> Option<StoragePath> {
    StoragePath::new(
        StorageRoot::Backup,
        &format!("{COPIES_FOLDER}/{}/{}", path.root.as_str(), path.relative),
    )
}

/// The hash of a file, `None` when it is absent.
fn hash_of(storage: &dyn StorageBackend, path: &StoragePath) -> Option<ContentHash> {
    storage.read(path).ok().map(|bytes| ContentHash::of(&bytes))
}

fn io(error: StorageError) -> CommandError {
    error.into_command()
}

fn bad_path(text: &str) -> CommandError {
    built(
        codes::INVALID_ARGUMENTS,
        format!("not a logical path: {text}"),
    )
}

/// The resume records waiting, by batch.
fn records(storage: &dyn StorageBackend) -> Result<BTreeMap<String, Record>, CommandError> {
    let folder = pending_folder().ok_or_else(|| bad_path(PENDING_FOLDER))?;
    let mut found = BTreeMap::new();
    for name in storage.list(&folder).map_err(io)? {
        if !name.ends_with(RECORD_SUFFIX) {
            continue;
        }
        let path = folder.join(&name).ok_or_else(|| bad_path(&name))?;
        let text = storage.read(&path).map_err(io)?;
        if let Some(record) = core::str::from_utf8(&text).ok().and_then(Record::parse) {
            found.insert(record.batch.clone(), record);
        }
    }
    Ok(found)
}

/// The path of the record of `batch`.
fn record_path(batch: &str) -> Option<StoragePath> {
    pending_folder()?.join(&format!("{batch}.{RECORD_SUFFIX}"))
}

/// Read side: an interrupted write concerning `path`, without writing anything.
pub fn pending_write(
    storage: &dyn StorageBackend,
    path: &StoragePath,
) -> Result<Option<PendingWrite>, CommandError> {
    Ok(records(storage)?
        .into_values()
        .find(|record| record.lines.iter().any(|line| &line.path == path))
        .map(|record| PendingWrite {
            batch: record.batch,
            files: record.lines.into_iter().map(|line| line.path).collect(),
        }))
}

/// The interrupted writes waiting, and the orphan temporaries next to their files.
pub fn pending_list(storage: &dyn StorageBackend) -> Result<Vec<PendingWrite>, CommandError> {
    Ok(records(storage)?
        .into_values()
        .map(|record| PendingWrite {
            batch: record.batch,
            files: record.lines.into_iter().map(|line| line.path).collect(),
        })
        .collect())
}

/// Resumes the interrupted writes (all, or `batch`); `accept` keeps the disk as it is and
/// removes the record.
pub fn resume(
    storage: &dyn StorageBackend,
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
    storage: &dyn StorageBackend,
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
    };
    if accept {
        storage.remove(&record_file).map_err(io)?;
        return Ok(outcome(ResumeKind::Accepted));
    }
    let states: Vec<FileState> = record
        .lines
        .iter()
        .map(|line| match hash_of(storage, &line.path) {
            Some(hash) if hash == line.new => FileState::Renamed,
            Some(hash) if Some(hash) == line.old => FileState::NotRenamed,
            None if line.old.is_none() => FileState::NotRenamed,
            _ => FileState::Foreign,
        })
        .collect();
    if states.contains(&FileState::Foreign) {
        return Ok(outcome(ResumeKind::Torn));
    }
    let can_complete = record.synced
        && record.lines.iter().zip(&states).all(|(line, state)| {
            *state == FileState::Renamed || hash_of(storage, &line.temp) == Some(line.new)
        });
    let sync = options.sync == PersistSync::Full;
    if can_complete {
        for (line, state) in record.lines.iter().zip(&states) {
            if *state == FileState::NotRenamed {
                if let (Some(copy), true) = (&line.copy, storage.exists(&line.path))
                    && !storage.exists(copy)
                {
                    storage.link_or_copy(&line.path, copy, sync).map_err(io)?;
                }
                storage.rename(&line.temp, &line.path).map_err(io)?;
            }
        }
        sync_parents(storage, record.lines.iter().map(|line| &line.path), sync)?;
        storage.remove(&record_file).map_err(io)?;
        return Ok(outcome(ResumeKind::Completed));
    }
    let can_roll_back = record.lines.iter().zip(&states).all(|(line, state)| {
        *state == FileState::NotRenamed
            || match (&line.copy, line.old) {
                (Some(copy), Some(old)) => hash_of(storage, copy) == Some(old),
                (_, None) => true,
                (None, Some(_)) => false,
            }
    });
    if !can_roll_back {
        return Ok(outcome(ResumeKind::Torn));
    }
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
    storage.remove(&record_file).map_err(io)?;
    Ok(outcome(ResumeKind::RolledBack))
}

/// Syncs the folders of `paths`, once each.
fn sync_parents<'a>(
    storage: &dyn StorageBackend,
    paths: impl Iterator<Item = &'a StoragePath>,
    sync: bool,
) -> Result<(), CommandError> {
    if !sync {
        return Ok(());
    }
    let mut folders: Vec<StoragePath> = Vec::new();
    for path in paths {
        if let Some(folder) = path.parent()
            && !folders.contains(&folder)
        {
            folders.push(folder);
        }
    }
    for folder in folders {
        storage.sync_folder(&folder).map_err(io)?;
    }
    Ok(())
}

/// Removes the orphan temporaries of `path`: those no record names and whose lock is free.
fn remove_orphans(
    storage: &dyn StorageBackend,
    path: &StoragePath,
    named: &[StoragePath],
) -> Result<(), CommandError> {
    let prefix = format!(".{}.", path.file_name());
    let folder = path.parent();
    let names = match &folder {
        Some(folder) => storage.list(folder).map_err(io)?,
        None => Vec::new(),
    };
    for name in names {
        if !(name.starts_with(&prefix) && name.ends_with(TEMP_SUFFIX)) {
            continue;
        }
        let Some(temp) = path.sibling(&name) else {
            continue;
        };
        if named.contains(&temp) {
            continue;
        }
        if let Some(lock) = storage.try_lock(&temp).map_err(io)? {
            drop(lock);
            storage.remove(&temp).map_err(io)?;
        }
    }
    Ok(())
}

/// The kept copies of `path`, oldest first.
pub fn copies_of(
    storage: &dyn StorageBackend,
    path: &StoragePath,
) -> Result<Vec<StoragePath>, CommandError> {
    let folder = copies_folder(path).ok_or_else(|| bad_path(&path.to_text()))?;
    let mut names = storage.list(&folder).map_err(io)?;
    names.sort();
    Ok(names.iter().filter_map(|name| folder.join(name)).collect())
}

/// The path of the next kept copy of `path`, and the copies to drop to keep `kept` in all.
fn next_copy(
    storage: &dyn StorageBackend,
    path: &StoragePath,
    kept: u32,
) -> Result<(StoragePath, Vec<StoragePath>), CommandError> {
    let existing = copies_of(storage, path)?;
    let last = existing
        .last()
        .and_then(|copy| copy.file_name().parse::<u64>().ok())
        .unwrap_or(0);
    let folder = copies_folder(path).ok_or_else(|| bad_path(&path.to_text()))?;
    let next = folder
        .join(&format!("{:0width$}", last + 1, width = COPY_DIGITS))
        .ok_or_else(|| bad_path(&path.to_text()))?;
    let keep = usize::try_from(kept.max(1)).unwrap_or(1);
    let drop_count = (existing.len() + 1).saturating_sub(keep);
    Ok((next, existing.into_iter().take(drop_count).collect()))
}

/// Writes `files` in one batch, keeping the previous versions (docs/design/commandes.md
/// §3.4.1). A blocking task only.
pub fn replace_files(
    storage: &dyn StorageBackend,
    files: &[FileWrite<'_>],
    options: &PersistOptions,
) -> Result<WrittenFiles, CommandError> {
    let sync = options.sync == PersistSync::Full;
    let mut written = WrittenFiles::default();
    // Interrupted writes of these files first, then their orphans.
    let waiting = records(storage)?;
    let mut named = Vec::new();
    for record in waiting.values() {
        named.extend(record.lines.iter().map(|line| line.temp.clone()));
        if record
            .lines
            .iter()
            .any(|line| files.iter().any(|file| file.path == &line.path))
        {
            let outcome = resume_record(storage, record, false, options)?;
            if outcome.kind == ResumeKind::Torn {
                return Err(torn(&outcome.batch));
            }
            written.resumed.push(outcome);
        }
    }
    for file in files {
        remove_orphans(storage, file.path, &named)?;
    }
    let batch = format!("b{}", NEXT_BATCH.fetch_add(1, Ordering::Relaxed));
    // 1. Temporaries, locked until the end of the batch.
    let mut locks = Vec::with_capacity(files.len());
    let mut lines = Vec::with_capacity(files.len());
    for file in files {
        let temp_name = format!(".{}.{batch}.{TEMP_SUFFIX}", file.path.file_name());
        let temp = file
            .path
            .sibling(&temp_name)
            .ok_or_else(|| bad_path(&temp_name))?;
        storage.write(&temp, file.bytes, sync).map_err(io)?;
        locks.push(storage.try_lock(&temp).map_err(io)?);
        lines.push(RecordLine {
            path: file.path.clone(),
            temp,
            copy: None,
            old: hash_of(storage, file.path),
            new: ContentHash::of(file.bytes),
        });
    }
    if options.cut == Some(CutPoint::AfterTemporaries) {
        return Ok(written);
    }
    // 2. Kept copies of the files that exist.
    for line in &mut lines {
        if line.old.is_some() {
            let (copy, dropped) = next_copy(storage, &line.path, options.backups_kept)?;
            storage.link_or_copy(&line.path, &copy, sync).map_err(io)?;
            for old in dropped {
                storage.remove(&old).map_err(io)?;
            }
            line.copy = Some(copy);
        }
    }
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
    if options.cut == Some(CutPoint::AfterRecord) {
        return Ok(written);
    }
    // 4. Folders, before the first rename.
    sync_parents(storage, record.lines.iter().map(|line| &line.temp), sync)?;
    if sync && let Some(folder) = pending_folder() {
        storage.sync_folder(&folder).map_err(io)?;
    }
    // 5. Renames, then the folders of arrival.
    for (rank, line) in record.lines.iter().enumerate() {
        storage.rename(&line.temp, &line.path).map_err(io)?;
        if rank == 0 && options.cut == Some(CutPoint::AfterFirstRename) {
            return Ok(written);
        }
    }
    sync_parents(storage, record.lines.iter().map(|line| &line.path), sync)?;
    if options.cut == Some(CutPoint::AfterLastRename) {
        return Ok(written);
    }
    // 6. The record removed: the write succeeded.
    storage.remove(&record_file).map_err(io)?;
    drop(locks);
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
    Some("restore a kept copy, or keep the disk as it is with `accept: true`"),
    Some("backup.restore"),
);

/// Files in memory, with a point of failure for the tests: the promise of `persist` proved
/// without a disk. For the tests and the test host; never on a thread of a frame.
#[derive(Default)]
pub struct MemoryStorage {
    files: Mutex<BTreeMap<StoragePath, Vec<u8>>>,
    locked: Mutex<Vec<StoragePath>>,
    fail_writes_after: AtomicU64,
    writes: AtomicU64,
}

impl MemoryStorage {
    /// An empty storage.
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes every write after the `count`-th fail (0: never).
    pub fn fail_writes_after(&self, count: u64) {
        self.fail_writes_after.store(count, Ordering::Relaxed);
        self.writes.store(0, Ordering::Relaxed);
    }

    /// Every file and its bytes.
    pub fn snapshot(&self) -> BTreeMap<StoragePath, Vec<u8>> {
        self.files
            .lock()
            .map(|files| files.clone())
            .unwrap_or_default()
    }

    fn count_write(&self, path: &StoragePath) -> Result<(), StorageError> {
        let limit = self.fail_writes_after.load(Ordering::Relaxed);
        let done = self.writes.fetch_add(1, Ordering::Relaxed);
        if limit != 0 && done >= limit {
            return Err(StorageError {
                path: path.to_text(),
                cause: "failure of test".to_owned(),
                not_found: false,
            });
        }
        Ok(())
    }

    fn poisoned(path: &StoragePath) -> StorageError {
        StorageError {
            path: path.to_text(),
            cause: "the storage of test is poisoned".to_owned(),
            not_found: false,
        }
    }
}

/// The lock of a file of a `MemoryStorage`: freed when dropped.
struct MemoryLock;

impl StorageBackend for MemoryStorage {
    fn read(&self, path: &StoragePath) -> Result<Vec<u8>, StorageError> {
        let files = self.files.lock().map_err(|_| Self::poisoned(path))?;
        files.get(path).cloned().ok_or_else(|| StorageError {
            path: path.to_text(),
            cause: "no such file".to_owned(),
            not_found: true,
        })
    }

    fn write(&self, path: &StoragePath, bytes: &[u8], _sync: bool) -> Result<(), StorageError> {
        self.count_write(path)?;
        let mut files = self.files.lock().map_err(|_| Self::poisoned(path))?;
        files.insert(path.clone(), bytes.to_vec());
        Ok(())
    }

    fn rename(&self, from: &StoragePath, to: &StoragePath) -> Result<(), StorageError> {
        self.count_write(to)?;
        let mut files = self.files.lock().map_err(|_| Self::poisoned(from))?;
        let bytes = files.remove(from).ok_or_else(|| StorageError {
            path: from.to_text(),
            cause: "no such file".to_owned(),
            not_found: true,
        })?;
        files.insert(to.clone(), bytes);
        Ok(())
    }

    fn remove(&self, path: &StoragePath) -> Result<(), StorageError> {
        let mut files = self.files.lock().map_err(|_| Self::poisoned(path))?;
        files.remove(path);
        Ok(())
    }

    fn exists(&self, path: &StoragePath) -> bool {
        self.files
            .lock()
            .is_ok_and(|files| files.contains_key(path))
    }

    fn list(&self, folder: &StoragePath) -> Result<Vec<String>, StorageError> {
        let files = self.files.lock().map_err(|_| Self::poisoned(folder))?;
        let prefix = format!("{}/", folder.relative);
        Ok(files
            .keys()
            .filter(|path| path.root == folder.root)
            .filter_map(|path| path.relative.strip_prefix(&prefix))
            .filter(|rest| !rest.contains('/'))
            .map(str::to_owned)
            .collect())
    }

    fn link_or_copy(
        &self,
        from: &StoragePath,
        to: &StoragePath,
        sync: bool,
    ) -> Result<(), StorageError> {
        let bytes = self.read(from)?;
        self.write(to, &bytes, sync)
    }

    fn sync_folder(&self, _folder: &StoragePath) -> Result<(), StorageError> {
        Ok(())
    }

    fn try_lock(&self, path: &StoragePath) -> Result<Option<StorageLock>, StorageError> {
        let locked = self.locked.lock().map_err(|_| Self::poisoned(path))?;
        if locked.contains(path) {
            return Ok(None);
        }
        Ok(Some(StorageLock::new(Box::new(MemoryLock))))
    }
}

impl MemoryStorage {
    /// Holds the lock of `path` as another writer would, for the tests of orphans.
    pub fn hold_lock(&self, path: &StoragePath) {
        if let Ok(mut locked) = self.locked.lock() {
            locked.push(path.clone());
        }
    }
}

#[cfg(not(target_family = "wasm"))]
mod native {
    //! The files of the native platforms: `std::fs` in a blocking task, the synchronisation
    //! of `persist.sync` per platform (`File::sync_all` is a full flush on Apple systems).

    use std::fs::{self, File, OpenOptions};
    use std::io::Write;
    use std::path::{Path, PathBuf};

    use super::{StorageBackend, StorageError, StorageLock, StoragePath, StorageRoot};

    /// The files of the native platforms, each root at a folder given by the host.
    pub struct NativeFiles {
        roots: Vec<(StorageRoot, PathBuf)>,
    }

    impl NativeFiles {
        /// The folders of the roots; a root not given refuses its paths.
        pub fn new(roots: Vec<(StorageRoot, PathBuf)>) -> Self {
            Self { roots }
        }

        fn path(&self, path: &StoragePath) -> Result<PathBuf, StorageError> {
            let root = self
                .roots
                .iter()
                .find(|(root, _)| *root == path.root)
                .map(|(_, folder)| folder)
                .ok_or_else(|| StorageError {
                    path: path.to_text(),
                    cause: format!("no folder for the root {}", path.root.as_str()),
                    not_found: false,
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
        }
    }

    fn make_parent(path: &Path) -> Result<(), StorageError> {
        match path.parent() {
            Some(parent) => fs::create_dir_all(parent).map_err(|failure| error(parent, &failure)),
            None => Ok(()),
        }
    }

    /// A lock on an open file, released when the file closes.
    struct FileLock {
        _file: File,
    }

    impl StorageBackend for NativeFiles {
        fn read(&self, path: &StoragePath) -> Result<Vec<u8>, StorageError> {
            let real = self.path(path)?;
            fs::read(&real).map_err(|failure| error(&real, &failure))
        }

        fn write(&self, path: &StoragePath, bytes: &[u8], sync: bool) -> Result<(), StorageError> {
            let real = self.path(path)?;
            make_parent(&real)?;
            let mut file = File::create(&real).map_err(|failure| error(&real, &failure))?;
            file.write_all(bytes)
                .map_err(|failure| error(&real, &failure))?;
            if sync {
                file.sync_all().map_err(|failure| error(&real, &failure))?;
            }
            Ok(())
        }

        fn rename(&self, from: &StoragePath, to: &StoragePath) -> Result<(), StorageError> {
            let (from, to) = (self.path(from)?, self.path(to)?);
            make_parent(&to)?;
            fs::rename(&from, &to).map_err(|failure| error(&from, &failure))
        }

        fn remove(&self, path: &StoragePath) -> Result<(), StorageError> {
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

        fn list(&self, folder: &StoragePath) -> Result<Vec<String>, StorageError> {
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
                if entry.file_type().is_ok_and(|kind| kind.is_file()) {
                    names.push(entry.file_name().to_string_lossy().into_owned());
                }
            }
            Ok(names)
        }

        fn link_or_copy(
            &self,
            from: &StoragePath,
            to: &StoragePath,
            sync: bool,
        ) -> Result<(), StorageError> {
            let (from, to) = (self.path(from)?, self.path(to)?);
            make_parent(&to)?;
            if fs::hard_link(&from, &to).is_ok() {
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
            if cfg!(windows) {
                // No synchronisation of a folder exists on Windows.
                return Ok(());
            }
            let real = self.path(folder)?;
            match File::open(&real) {
                Ok(file) => file.sync_all().map_err(|failure| error(&real, &failure)),
                Err(failure) if failure.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(failure) => Err(error(&real, &failure)),
            }
        }

        fn try_lock(&self, path: &StoragePath) -> Result<Option<StorageLock>, StorageError> {
            let real = self.path(path)?;
            let file = match OpenOptions::new().read(true).open(&real) {
                Ok(file) => file,
                Err(failure) if failure.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(failure) => return Err(error(&real, &failure)),
            };
            match file.try_lock() {
                Ok(()) => Ok(Some(StorageLock::new(Box::new(FileLock { _file: file })))),
                Err(std::fs::TryLockError::WouldBlock) => Ok(None),
                Err(std::fs::TryLockError::Error(failure)) => Err(error(&real, &failure)),
            }
        }
    }
}

#[cfg(not(target_family = "wasm"))]
pub use native::NativeFiles;

#[cfg(test)]
mod tests {
    use super::*;

    type Outcome = Result<(), Box<dyn std::error::Error>>;

    fn path(relative: &str) -> Result<StoragePath, Box<dyn std::error::Error>> {
        StoragePath::new(StorageRoot::Project, relative).ok_or_else(|| "bad path".into())
    }

    fn options(sync: PersistSync, cut: Option<CutPoint>) -> PersistOptions {
        PersistOptions {
            sync,
            backups_kept: 5,
            cut,
        }
    }

    /// Writes `a` and `b` once, then cuts a second write at `cut`.
    fn cut_second_write(
        storage: &dyn StorageBackend,
        sync: PersistSync,
        cut: CutPoint,
    ) -> Result<(StoragePath, StoragePath), Box<dyn std::error::Error>> {
        let (a, b) = (path("scenes/a.toml")?, path("scenes/b.toml")?);
        replace_files(
            storage,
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
            storage,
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

    fn backends() -> Vec<(Box<dyn StorageBackend>, Option<std::path::PathBuf>)> {
        let mut backends: Vec<(Box<dyn StorageBackend>, Option<std::path::PathBuf>)> =
            vec![(Box::new(MemoryStorage::new()), None)];
        let folder = std::env::temp_dir().join(format!(
            "t3dd-persist-{}-{}",
            std::process::id(),
            NEXT_BATCH.fetch_add(1, Ordering::Relaxed)
        ));
        let native = NativeFiles::new(vec![
            (StorageRoot::Project, folder.join("project")),
            (StorageRoot::Backup, folder.join("backup")),
        ]);
        backends.push((Box::new(native), Some(folder)));
        backends
    }

    fn clean(folder: Option<std::path::PathBuf>) {
        if let Some(folder) = folder {
            let _ = std::fs::remove_dir_all(folder);
        }
    }

    #[test]
    fn persist_keeps_backup() -> Outcome {
        for (storage, folder) in backends() {
            let a = path("a.toml")?;
            for version in [&b"one"[..], b"two", b"three"] {
                replace_files(
                    storage.as_ref(),
                    &[FileWrite {
                        path: &a,
                        bytes: version,
                    }],
                    &options(PersistSync::Full, None),
                )?;
            }
            assert_eq!(storage.read(&a).map_err(io)?, b"three");
            let copies = copies_of(storage.as_ref(), &a)?;
            assert_eq!(copies.len(), 2);
            assert_eq!(storage.read(&copies[1]).map_err(io)?, b"two");
            clean(folder);
        }
        Ok(())
    }

    #[test]
    fn persist_cut_before_first_rename_keeps_old() -> Outcome {
        for (storage, folder) in backends() {
            let (a, b) = cut_second_write(
                storage.as_ref(),
                PersistSync::Full,
                CutPoint::AfterTemporaries,
            )?;
            assert_eq!(storage.read(&a).map_err(io)?, b"a1");
            assert_eq!(storage.read(&b).map_err(io)?, b"b1");
            // No record yet: the temporaries are orphans, removed by the next write.
            assert!(pending_list(storage.as_ref())?.is_empty());
            replace_files(
                storage.as_ref(),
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
            let mut names = storage.list(&path("scenes")?).map_err(io)?;
            names.sort();
            assert_eq!(names, ["a.toml", "b.toml"]);
            clean(folder);
        }
        Ok(())
    }

    #[test]
    fn persist_cut_after_record_completes_when_synced() -> Outcome {
        for (storage, folder) in backends() {
            let (a, _) =
                cut_second_write(storage.as_ref(), PersistSync::Full, CutPoint::AfterRecord)?;
            assert_eq!(storage.read(&a).map_err(io)?, b"a1");
            let outcomes = resume(
                storage.as_ref(),
                None,
                false,
                &options(PersistSync::Full, None),
            )?;
            assert_eq!(outcomes[0].kind, ResumeKind::Completed);
            assert_eq!(storage.read(&a).map_err(io)?, b"a2");
            assert!(pending_list(storage.as_ref())?.is_empty());
            clean(folder);
        }
        Ok(())
    }

    #[test]
    fn persist_cut_between_renames_completes() -> Outcome {
        for (storage, folder) in backends() {
            let (a, b) = cut_second_write(
                storage.as_ref(),
                PersistSync::Full,
                CutPoint::AfterFirstRename,
            )?;
            assert_eq!(storage.read(&a).map_err(io)?, b"a2");
            assert_eq!(storage.read(&b).map_err(io)?, b"b1");
            // The next write of one of its files resumes it first.
            let written = replace_files(
                storage.as_ref(),
                &[FileWrite {
                    path: &b,
                    bytes: b"b3",
                }],
                &options(PersistSync::Full, None),
            )?;
            assert_eq!(written.resumed[0].kind, ResumeKind::Completed);
            assert_eq!(storage.read(&b).map_err(io)?, b"b3");
            assert_eq!(storage.read(&a).map_err(io)?, b"a2");
            clean(folder);
        }
        Ok(())
    }

    #[test]
    fn persist_cut_between_renames_unsynced_rolls_back() -> Outcome {
        for (storage, folder) in backends() {
            let (a, b) = cut_second_write(
                storage.as_ref(),
                PersistSync::None,
                CutPoint::AfterFirstRename,
            )?;
            let outcomes = resume(
                storage.as_ref(),
                None,
                false,
                &options(PersistSync::None, None),
            )?;
            assert_eq!(outcomes[0].kind, ResumeKind::RolledBack);
            assert_eq!(storage.read(&a).map_err(io)?, b"a1");
            assert_eq!(storage.read(&b).map_err(io)?, b"b1");
            clean(folder);
        }
        Ok(())
    }

    #[test]
    fn persist_cut_after_last_rename_closes_record() -> Outcome {
        for (storage, folder) in backends() {
            let (a, b) = cut_second_write(
                storage.as_ref(),
                PersistSync::Full,
                CutPoint::AfterLastRename,
            )?;
            let outcomes = resume(
                storage.as_ref(),
                None,
                false,
                &options(PersistSync::Full, None),
            )?;
            assert_eq!(outcomes[0].kind, ResumeKind::Completed);
            assert_eq!(storage.read(&a).map_err(io)?, b"a2");
            assert_eq!(storage.read(&b).map_err(io)?, b"b2");
            assert!(pending_list(storage.as_ref())?.is_empty());
            clean(folder);
        }
        Ok(())
    }

    #[test]
    fn persist_cut_between_record_and_folders_rolls_back() -> Outcome {
        for (storage, folder) in backends() {
            let (a, _) =
                cut_second_write(storage.as_ref(), PersistSync::Full, CutPoint::AfterRecord)?;
            // A temporary and a kept copy lost by the crash: nothing renamed.
            let Some(record) = records(storage.as_ref())?.into_values().next() else {
                return Err("a record".into());
            };
            storage.remove(&record.lines[0].temp).map_err(io)?;
            if let Some(copy) = &record.lines[1].copy {
                storage.remove(copy).map_err(io)?;
            }
            let outcomes = resume(
                storage.as_ref(),
                None,
                false,
                &options(PersistSync::Full, None),
            )?;
            assert_eq!(outcomes[0].kind, ResumeKind::RolledBack);
            assert_eq!(storage.read(&a).map_err(io)?, b"a1");
            assert!(pending_list(storage.as_ref())?.is_empty());
            assert!(!storage.exists(&record.lines[1].temp));
            clean(folder);
        }
        Ok(())
    }

    #[test]
    fn persist_renamed_without_copy_is_torn() -> Outcome {
        for (storage, folder) in backends() {
            let (a, _) = cut_second_write(
                storage.as_ref(),
                PersistSync::Full,
                CutPoint::AfterFirstRename,
            )?;
            let Some(record) = records(storage.as_ref())?.into_values().next() else {
                return Err("a record".into());
            };
            storage.remove(&record.lines[1].temp).map_err(io)?;
            if let Some(copy) = &record.lines[0].copy {
                storage.remove(copy).map_err(io)?;
            }
            let outcomes = resume(
                storage.as_ref(),
                None,
                false,
                &options(PersistSync::Full, None),
            )?;
            assert_eq!(outcomes[0].kind, ResumeKind::Torn);
            assert_eq!(storage.read(&a).map_err(io)?, b"a2");
            assert_eq!(pending_list(storage.as_ref())?.len(), 1);
            let refused = replace_files(
                storage.as_ref(),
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
                storage.as_ref(),
                None,
                true,
                &options(PersistSync::Full, None),
            )?;
            assert_eq!(accepted[0].kind, ResumeKind::Accepted);
            clean(folder);
        }
        Ok(())
    }

    #[test]
    fn persist_torn_file_untouched() -> Outcome {
        let storage = MemoryStorage::new();
        let (a, b) = cut_second_write(&storage, PersistSync::Full, CutPoint::AfterFirstRename)?;
        storage.write(&b, b"changed elsewhere", false).map_err(io)?;
        let outcomes = resume(&storage, None, false, &options(PersistSync::Full, None))?;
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
        storage.write(&free, b"orphan", false).map_err(io)?;
        storage.write(&held, b"writing", false).map_err(io)?;
        storage.hold_lock(&held);
        replace_files(
            &storage,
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
        let pending = pending_write(&storage, &a)?;
        assert!(pending.is_some_and(|pending| pending.files.contains(&a)));
        assert_eq!(storage.snapshot(), before);
        Ok(())
    }

    #[test]
    fn memory_storage_matches_native() -> Outcome {
        let mut contents = Vec::new();
        for (storage, folder) in backends() {
            let (a, b) = (path("x/a.toml")?, path("x/b.toml")?);
            replace_files(
                storage.as_ref(),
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
                storage.as_ref(),
                &[FileWrite {
                    path: &a,
                    bytes: b"3",
                }],
                &options(PersistSync::Full, None),
            )?;
            let mut files = storage.list(&path("x")?).map_err(io)?;
            files.sort();
            contents.push((
                files,
                storage.read(&a).map_err(io)?,
                storage.read(&b).map_err(io)?,
                copies_of(storage.as_ref(), &a)?.len(),
            ));
            clean(folder);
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
                &storage,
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
                &storage,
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
            resume(&storage, None, false, &options(PersistSync::Full, None))?;
            for (file, old, new) in [(&a, b"a1", b"a2"), (&b, b"b1", b"b2")] {
                let bytes = storage.read(file).map_err(io)?;
                assert!(bytes == old || bytes == new, "cut at {fail_at}: {bytes:?}");
            }
        }
        Ok(())
    }
}
