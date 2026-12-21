//! The cache of the jobs
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/004-chaine-de-compilation-et-rechargement.md`
//! §3.11): the result of each job under its key, the hash of everything that makes it. An entry is
//! published whole by one renaming, so that several builds share the folder without a lock, and
//! holds the hash of its bytes, so that one damaged is a job to do again, never a wrong program. A
//! folder a team shares is read after it, and never written.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use t3dd_collections::{CONTENT_HASH_BYTES, ContentHash};

use crate::BuildError;
use crate::codes::CACHE_FAILED;

/// Fixed (structure): the folder of the entries, and that of the work, in the folder of the cache.
const ENTRIES_FOLDER: &str = "jobs";
const WORK_FOLDER: &str = "work";

/// Fixed (structure): the folder of the files of the engine a compiler reads.
const ENGINE_FOLDER: &str = "engine";

/// Fixed (structure): the digits of a key that name the folder of its entry, so that no folder
/// holds them all.
const FOLDER_DIGITS: usize = 2;

/// Fixed (structure): the file an entry is written in before it is put in its place.
const FRESH_FILE: &str = "entry";

/// Fixed (structure): the age past which a folder of work belongs to no job: a day, when the
/// longest deadline of a compiler is an hour.
const WORK_LASTS: Duration = Duration::from_secs(24 * 60 * 60);

/// The count of the folders of work this process made, so that no two bear one name.
static MADE: AtomicU64 = AtomicU64::new(0);

/// The files a job gives: their count and their order are those of its sort of job.
pub(crate) type Files = Vec<Vec<u8>>;

/// The cache.
#[derive(Clone, Debug)]
pub(crate) struct JobCache {
    dir: PathBuf,
    shared: Option<PathBuf>,
}

/// What the cache holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) struct CacheSize {
    pub(crate) entries: u64,
    pub(crate) bytes: u64,
}

fn failed(action: &str, path: &Path) -> impl FnOnce(io::Error) -> BuildError {
    let what = format!(
        "cannot {action} {} of the cache of the jobs",
        path.display()
    );
    move |error| BuildError::new(CACHE_FAILED, format!("{what}: {error}"))
}

/// The place of the entry of `key` under the folder of a cache.
fn entry_path(dir: &Path, key: ContentHash) -> PathBuf {
    let name = key.to_string();
    let folder: String = name.chars().take(FOLDER_DIGITS).collect();
    dir.join(ENTRIES_FOLDER).join(folder).join(name)
}

/// The bytes of an entry: the hash of the rest, then each file behind its length.
fn encode(files: &[Vec<u8>]) -> Vec<u8> {
    let mut body = Vec::new();
    for file in files {
        let length = u64::try_from(file.len()).unwrap_or(u64::MAX);
        body.extend_from_slice(&length.to_le_bytes());
        body.extend_from_slice(file);
    }
    let mut entry = ContentHash::of(&body).0.to_vec();
    entry.append(&mut body);
    entry
}

/// The files of an entry; `None` for one damaged.
fn decode(entry: &[u8]) -> Option<Files> {
    let (hash, mut body) = entry.split_at_checked(CONTENT_HASH_BYTES)?;
    if ContentHash::of(body).0 != hash {
        return None;
    }
    let mut files = Vec::new();
    while !body.is_empty() {
        let (length, rest) = body.split_first_chunk::<{ size_of::<u64>() }>()?;
        let length = usize::try_from(u64::from_le_bytes(*length)).ok()?;
        let (file, rest) = rest.split_at_checked(length)?;
        files.push(file.to_vec());
        body = rest;
    }
    Some(files)
}

impl JobCache {
    /// The cache of the folder `dir`, after which `shared` is read.
    pub(crate) fn new(dir: PathBuf, shared: Option<PathBuf>) -> Self {
        Self { dir, shared }
    }

    /// The files of the job `key`, `None` when the cache does not hold them. An entry of the own
    /// folder is marked as used now, which keeps it from the trimming.
    pub(crate) fn get(&self, key: ContentHash) -> Option<Files> {
        let own = entry_path(&self.dir, key);
        if let Some(files) = fs::read(&own).ok().and_then(|entry| decode(&entry)) {
            // An entry not marked is only trimmed sooner.
            let _marked = fs::File::options()
                .append(true)
                .open(&own)
                .and_then(|file| file.set_modified(SystemTime::now()))
                .is_ok();
            return Some(files);
        }
        let shared = entry_path(self.shared.as_ref()?, key);
        decode(&fs::read(shared).ok()?)
    }

    /// Publishes `files` as the result of the job `key`. Two builds that publish one key at once
    /// write the same bytes: whichever is last stays.
    ///
    /// # Errors
    ///
    /// `shader_build.cache_failed`.
    pub(crate) fn put(&self, key: ContentHash, files: &[Vec<u8>]) -> Result<(), BuildError> {
        let path = entry_path(&self.dir, key);
        let folder = path.parent().unwrap_or(&self.dir);
        fs::create_dir_all(folder).map_err(failed("make the folder", folder))?;
        let work = self.work_folder()?;
        let fresh = work.join(FRESH_FILE);
        let written = fs::File::create_new(&fresh)
            .and_then(|mut file| file.write_all(&encode(files)))
            .and_then(|()| fs::rename(&fresh, &path))
            .map_err(failed("write the entry", &path));
        // Empty once the entry is in its place; one that stays is swept by the trimming.
        let _removed = fs::remove_dir_all(&work).is_ok();
        written
    }

    /// A new folder of work, for the outputs of one job.
    ///
    /// # Errors
    ///
    /// `shader_build.cache_failed`.
    pub(crate) fn work_folder(&self) -> Result<PathBuf, BuildError> {
        let work = self.dir.join(WORK_FOLDER);
        fs::create_dir_all(&work).map_err(failed("make the folder", &work))?;
        loop {
            let made = MADE.fetch_add(1, Ordering::Relaxed);
            let folder = work.join(format!("{}-{made}", std::process::id()));
            match fs::create_dir(&folder) {
                Ok(()) => return Ok(folder),
                // Left by a build of the same number of process, stopped by force.
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(failed("make the folder", &folder)(error)),
            }
        }
    }

    /// The folder that holds the file of the engine `name`, of the text `text`: named by that text, so
    /// that two versions of the engine never share it, and the path a compiler writes in what a
    /// debugger reads stays the same from one build to the next.
    ///
    /// # Errors
    ///
    /// `shader_build.cache_failed`.
    pub(crate) fn engine_file(&self, name: &str, text: &str) -> Result<PathBuf, BuildError> {
        let folder = self
            .dir
            .join(ENGINE_FOLDER)
            .join(ContentHash::of(text.as_bytes()).to_string());
        let path = folder.join(name);
        if fs::read_to_string(&path).is_ok_and(|held| held == text) {
            return Ok(folder);
        }
        fs::create_dir_all(&folder).map_err(failed("make the folder", &folder))?;
        let work = self.work_folder()?;
        let fresh = work.join(FRESH_FILE);
        let written = fs::write(&fresh, text)
            .and_then(|()| fs::rename(&fresh, &path))
            .map_err(failed("write", &path));
        let _removed = fs::remove_dir_all(&work).is_ok();
        written.map(|()| folder)
    }

    /// Each entry of the own folder: when it was last used, its bytes, its path.
    fn entries(&self) -> Vec<(SystemTime, u64, PathBuf)> {
        let folders = fs::read_dir(self.dir.join(ENTRIES_FOLDER));
        folders
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|folder| fs::read_dir(folder.path()).ok())
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let metadata = entry.metadata().ok()?;
                let used = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                metadata
                    .is_file()
                    .then(|| (used, metadata.len(), entry.path()))
            })
            .collect()
    }

    /// What the own folder holds.
    pub(crate) fn size(&self) -> CacheSize {
        self.entries()
            .iter()
            .fold(CacheSize::default(), |size, (_, bytes, _)| CacheSize {
                entries: size.entries + 1,
                bytes: size.bytes.saturating_add(*bytes),
            })
    }

    /// Removes the folders of work a build stopped by force left: those no job can still write in.
    fn sweep_work(&self) {
        for entry in fs::read_dir(self.dir.join(WORK_FOLDER))
            .into_iter()
            .flatten()
            .flatten()
        {
            let age = entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .ok()
                .and_then(|made| made.elapsed().ok());
            if age.is_some_and(|age| age > WORK_LASTS) {
                // One that cannot be removed now is tried again by the next trimming.
                let _removed = fs::remove_dir_all(entry.path()).is_ok();
            }
        }
    }

    /// Removes the entries used the longest ago until the folder holds `most` bytes at most: the
    /// bytes given back. An entry that cannot be removed is left, and not counted.
    pub(crate) fn trim(&self, most: u64) -> u64 {
        self.sweep_work();
        let mut entries = self.entries();
        entries.sort_unstable();
        let mut held: u64 = entries.iter().map(|(_, bytes, _)| *bytes).sum();
        let mut freed = 0_u64;
        for (_, bytes, path) in entries {
            if held <= most {
                break;
            }
            if fs::remove_file(path).is_ok() {
                held = held.saturating_sub(bytes);
                freed = freed.saturating_add(bytes);
            }
        }
        freed
    }
}
