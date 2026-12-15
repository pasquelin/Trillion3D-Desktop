//! The cache of pipelines the driver produces on the machine of the player, read again at the
//! next launch (`docs/design/gpu.md` §3.14 "Cache natif", F27, P102, P103, P117): what spares
//! compiling every pipeline at each launch. **The realization alone writes and reads it**, in a
//! file it names under the folder the device received at its opening, one per identity of card and
//! driver: no function gives it bytes of cache. It writes only what its API just gave, after a
//! header of its own; on reading, a file cut short, a size or a hash that differ, or another
//! identity give **an empty cache**, never a call with those bytes.
//!
//! **The form of the file** (written here once, for every realization that takes it): a mark of 8
//! bytes, the version of the form, the identity of the driver (vendor, device, version of the
//! driver, version of the system, generation of API) and the width of a pointer of the program
//! (a cache of a 32-bit program never read by a 64-bit one, a failure reported of some drivers:
//! Kapoulkine, *Robust pipeline cache serialization*, 2019), then the size and the BLAKE3 hash of
//! the content, then the content. The writing goes through a temporary file replaced at once
//! (`rename`), and the oldest identities past `gpu.pipeline_cache.keep_identities` are removed.
//!
//! **The limit, said honestly** (DEC-241, question 9): the hash holds against a file damaged, cut
//! short or of another card; not against a file changed on purpose with its hash made again by a
//! program that writes the folder of cache of the person. That is the trust given to the binary of
//! the game and to the caches the drivers keep on the same disk.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use t3dd_collections::{CONTENT_HASH_BYTES, ContentHash};

use crate::model::identity::DriverIdentity;

/// Fixed (format): the mark that opens a file of cache of the engine.
const MARK: [u8; 8] = *b"T3DDPIPE";
/// Fixed (format): the version of the form of the file.
const FORM: u32 = 1;
/// Fixed (format): the extension of a file of cache, by which the old identities are found.
const EXTENSION: &str = "pipelines";
/// Fixed (format): the extension of the temporary file a writing replaces the cache with.
const TEMPORARY: &str = "writing";
/// Fixed (format): the bytes of a word of the header.
const WORD: usize = size_of::<u32>();
/// Fixed (format): the bytes of a long word of the header.
const LONG: usize = size_of::<u64>();
/// Fixed (format): where the mark and the form end in the header.
const FORM_END: usize = MARK.len() + WORD;
/// Fixed (format): where the identity ends: the vendor, the device, the version of the driver,
/// the version of the system, the generation, the width of a pointer.
const IDENTITY_END: usize = FORM_END + WORD + WORD + LONG + LONG + WORD + WORD;
/// Fixed (format): where the size of the content ends.
const SIZE_END: usize = IDENTITY_END + LONG;
/// Fixed (format): the bytes of the header: the mark, the form, the identity, the size, the hash.
const HEADER_BYTES: usize = SIZE_END + CONTENT_HASH_BYTES;

/// Fixed (structure): the width of a pointer of this program, in bits: a cache written by a
/// program of another width is another identity.
const POINTER_BITS: u32 = usize::BITS;

/// Why a cache read was refused: the cache is then empty, never given to the API.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CacheRefusal {
    /// Shorter than its header or than the size it says.
    Truncated,
    /// Longer than the size it says, or than `gpu.pipeline_cache.max_bytes`.
    Oversized,
    /// Not a file of cache of the engine, or of another form.
    OtherForm,
    /// Of another card, driver, system, generation of API or width of pointer.
    Foreign,
    /// Its content is not the one its hash names.
    Corrupt,
    /// The system refused to read it.
    Unreadable,
    /// `gpu.pipeline_cache.max_bytes` is set outside its range: nothing is read.
    SettingOutOfRange,
}

impl CacheRefusal {
    /// Its word, as the commands say it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Truncated => "truncated",
            Self::Oversized => "oversized",
            Self::OtherForm => "other_form",
            Self::Foreign => "foreign",
            Self::Corrupt => "corrupt",
            Self::Unreadable => "unreadable",
            Self::SettingOutOfRange => "setting_out_of_range",
        }
    }
}

/// What reading the cache at the opening gave.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum CacheLoad {
    /// The realization reads no cache yet (its lot is to come): every pipeline is compiled.
    #[default]
    Unsupported,
    /// No folder of cache, or the cache turned off (`gpu.pipeline_cache.enable`).
    Off,
    /// No file for this identity: a first launch, or a driver updated.
    Absent,
    /// Read, and given to the API.
    Loaded {
        /// Its bytes.
        bytes: u64,
    },
    /// Refused, and the cache is empty.
    Refused(CacheRefusal),
}

impl CacheLoad {
    /// Its word, as the commands say it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::Off => "off",
            Self::Absent => "absent",
            Self::Loaded { .. } => "loaded",
            Self::Refused(refusal) => refusal.as_str(),
        }
    }
}

/// The file of cache of `identity` under `folder`: one per identity and per width of pointer of
/// the program, its name made of both, so that a program of 32 bits and one of 64 never take each
/// other's file.
pub fn cache_file(folder: &Path, identity: &DriverIdentity) -> PathBuf {
    folder.join(format!(
        "{vendor:08x}-{device:08x}-{driver:016x}-{system:016x}-{api}-{POINTER_BITS}.{EXTENSION}",
        vendor = identity.vendor,
        device = identity.device,
        driver = identity.driver_version,
        system = identity.os_version,
        api = identity.api.as_str(),
    ))
}

/// The temporaries written by this process: one number each, so that two writings, of this
/// process or of another, never share a temporary file.
static TEMPORARIES: AtomicU64 = AtomicU64::new(0);

/// A temporary file of `file`, of this process alone.
fn temporary_of(file: &Path) -> PathBuf {
    // Relaxed: a number taken once, which orders nothing.
    let number = TEMPORARIES.fetch_add(1, Ordering::Relaxed);
    let mut name = file.as_os_str().to_owned();
    name.push(format!(
        ".{process}-{number}.{TEMPORARY}",
        process = std::process::id()
    ));
    PathBuf::from(name)
}

/// The header of a cache of `content` for `identity`.
fn header(identity: &DriverIdentity, content: &[u8]) -> [u8; HEADER_BYTES] {
    let mut header = [0; HEADER_BYTES];
    let mut at = 0;
    let mut put = |bytes: &[u8]| {
        header[at..at + bytes.len()].copy_from_slice(bytes);
        at += bytes.len();
    };
    put(&MARK);
    put(&FORM.to_le_bytes());
    put(&identity.vendor.to_le_bytes());
    put(&identity.device.to_le_bytes());
    put(&identity.driver_version.to_le_bytes());
    put(&identity.os_version.to_le_bytes());
    put(&(identity.api as u32).to_le_bytes());
    put(&POINTER_BITS.to_le_bytes());
    put(&u64::try_from(content.len())
        .unwrap_or(u64::MAX)
        .to_le_bytes());
    put(&ContentHash::of(content).0);
    header
}

/// The content of the cache of `identity` read from `file`, at most `max_bytes`: the bytes the API
/// gave when it was written, checked against the header; `Absent` when there is no file. Off the
/// image: the header read and checked first, then the content read once into a buffer of its said
/// size and hashed once.
pub fn read_cache(
    file: &Path,
    identity: &DriverIdentity,
    max_bytes: u64,
) -> Result<Vec<u8>, CacheLoad> {
    let mut opened = match fs::File::open(file) {
        Ok(opened) => opened,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(CacheLoad::Absent),
        Err(_) => return Err(CacheLoad::Refused(CacheRefusal::Unreadable)),
    };
    let unreadable = || CacheLoad::Refused(CacheRefusal::Unreadable);
    let mut head = [0; HEADER_BYTES];
    let shown = fill(&mut opened, &mut head).map_err(|_| unreadable())?;
    if shown < HEADER_BYTES {
        return Err(CacheLoad::Refused(refusal_of_short(&head[..shown])));
    }
    // The mark, the form and the identity do not depend on the content.
    let expected = header(identity, &[]);
    if head[..FORM_END] != expected[..FORM_END] {
        return Err(CacheLoad::Refused(CacheRefusal::OtherForm));
    }
    if head[FORM_END..IDENTITY_END] != expected[FORM_END..IDENTITY_END] {
        return Err(CacheLoad::Refused(CacheRefusal::Foreign));
    }
    let said =
        <[u8; LONG]>::try_from(&head[IDENTITY_END..SIZE_END]).map_or(u64::MAX, u64::from_le_bytes);
    if said > max_bytes {
        return Err(CacheLoad::Refused(CacheRefusal::Oversized));
    }
    let mut content = Vec::new();
    content
        .try_reserve_exact(usize::try_from(said).unwrap_or(usize::MAX))
        .map_err(|_| unreadable())?;
    // One byte past the said size read at most: a longer file is refused without reading it whole.
    (&mut opened)
        .take(said.saturating_add(1))
        .read_to_end(&mut content)
        .map_err(|_| unreadable())?;
    let held = u64::try_from(content.len()).unwrap_or(u64::MAX);
    if held < said {
        return Err(CacheLoad::Refused(CacheRefusal::Truncated));
    }
    if held > said {
        return Err(CacheLoad::Refused(CacheRefusal::Oversized));
    }
    if head[SIZE_END..] != ContentHash::of(&content).0 {
        return Err(CacheLoad::Refused(CacheRefusal::Corrupt));
    }
    Ok(content)
}

/// Reads `file` into `into` until it is full or the file ends: the bytes read.
fn fill(file: &mut fs::File, into: &mut [u8]) -> io::Result<usize> {
    let mut read = 0;
    while read < into.len() {
        match file.read(&mut into[read..]) {
            Ok(0) => break,
            Ok(count) => read += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(read)
}

/// Why a file shorter than a header is refused: of another form when its first bytes are not the
/// mark, cut short otherwise.
fn refusal_of_short(bytes: &[u8]) -> CacheRefusal {
    let shown = bytes.len().min(MARK.len());
    if bytes[..shown] == MARK[..shown] {
        CacheRefusal::Truncated
    } else {
        CacheRefusal::OtherForm
    }
}

/// Writes `content`, the bytes the API just gave, as the cache of `identity` under `folder`: a
/// temporary file written whole, then renamed over the cache at once; then the files of the
/// other identities past the `keep` most recent removed. The bytes written, header included. Off
/// the image, on the one work that holds the cache.
///
/// # Errors
///
/// What the system refused; the former cache is then kept as it was.
pub fn write_cache(
    folder: &Path,
    identity: &DriverIdentity,
    content: &[u8],
    keep: u32,
    orphan_age: Duration,
) -> io::Result<u64> {
    fs::create_dir_all(folder)?;
    let file = cache_file(folder, identity);
    let temporary = temporary_of(&file);
    let written = (|| {
        let mut out = fs::File::create(&temporary)?;
        out.write_all(&header(identity, content))?;
        out.write_all(content)?;
        out.sync_all()?;
        fs::rename(&temporary, &file)
    })();
    if let Err(error) = written {
        // Nothing half written is left: the cache read next is the former one.
        drop(fs::remove_file(&temporary));
        return Err(error);
    }
    remove_past(folder, &file, keep, orphan_age);
    Ok(u64::try_from(HEADER_BYTES + content.len()).unwrap_or(u64::MAX))
}

/// The size of the content of the cache of `identity` under `folder`: the size of its file as the
/// system says it, less its header, the file not opened; what the rule of
/// `gpu.pipeline_cache.max_bytes` reads; 0 when there is none.
pub fn written_bytes(folder: &Path, identity: &DriverIdentity) -> u64 {
    let Ok(metadata) = fs::metadata(cache_file(folder, identity)) else {
        return 0;
    };
    metadata
        .len()
        .saturating_sub(u64::try_from(HEADER_BYTES).unwrap_or(u64::MAX))
}

/// Keeps, in `folder`, the file `written` and the `keep` − 1 other files of cache most recently
/// written, and removes the others, and the temporaries older than `orphan_age`, which a writing
/// stopped before its end left (a younger one may be a writing of another process in progress;
/// this writing renamed its own already); a file the system refuses to remove is left for the next
/// writing.
fn remove_past(folder: &Path, written: &Path, keep: u32, orphan_age: Duration) {
    let now = SystemTime::now();
    let Ok(listed) = fs::read_dir(folder) else {
        return;
    };
    let mut files: Vec<(SystemTime, PathBuf)> = Vec::new();
    for path in listed.filter_map(Result::ok).map(|entry| entry.path()) {
        let extension = path.extension();
        // Read only for a temporary or another file of cache: the file written needs none.
        let modified = || {
            fs::metadata(&path)
                .ok()
                .and_then(|data| data.modified().ok())
        };
        if extension.is_some_and(|extension| extension == TEMPORARY) {
            // Its distance from now, either way: a temporary dated past the age of an orphan in the
            // future (a clock set back since, a time written wrong) is an orphan as well.
            let old = modified()
                .map(|modified| {
                    now.duration_since(modified)
                        .unwrap_or_else(|ahead| ahead.duration())
                })
                .is_some_and(|age| age >= orphan_age);
            if old {
                drop(fs::remove_file(&path));
            }
        } else if extension.is_some_and(|extension| extension == EXTENSION)
            && path != written
            && let Some(modified) = modified()
        {
            files.push((modified, path));
        }
    }
    files.sort_by_key(|file| core::cmp::Reverse(file.0));
    let others = usize::try_from(keep.saturating_sub(1)).unwrap_or(usize::MAX);
    for (_, past) in files.into_iter().skip(others) {
        drop(fs::remove_file(past));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::identity::GpuApiLevel;

    /// A folder of its own under the folder of the temporary files, emptied and made.
    pub(crate) fn fresh_folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!(
            "t3dd-gpu-cache-{name}-{process}",
            process = std::process::id()
        ));
        drop(fs::remove_dir_all(&folder));
        fs::create_dir_all(&folder).unwrap_or_else(|error| panic!("a folder: {error}"));
        folder
    }

    fn identity(driver_version: u64) -> DriverIdentity {
        DriverIdentity {
            vendor: 0x10de,
            device: 0x2684,
            driver_version,
            os_version: 0x0f_0002_0000,
            api: GpuApiLevel::Vulkan14,
        }
    }

    /// Fixed (test): the age of an orphan of the tests, an hour.
    const ORPHAN_AGE: Duration = Duration::from_secs(3_600);

    /// Sets the time of the last writing of `file` to `at`.
    fn dated(file: &Path, at: SystemTime) {
        let opened = fs::OpenOptions::new().write(true).open(file);
        assert!(opened.and_then(|opened| opened.set_modified(at)).is_ok());
    }

    /// What is written is read back whole, for its identity alone.
    #[test]
    fn a_cache_written_is_read_back() {
        let folder = fresh_folder("back");
        let content = b"bytes the API gave";
        let written = write_cache(&folder, &identity(7), content, 4, ORPHAN_AGE).unwrap_or(0);
        assert_eq!(
            written,
            u64::try_from(HEADER_BYTES + content.len()).unwrap_or(0)
        );
        assert_eq!(
            read_cache(&cache_file(&folder, &identity(7)), &identity(7), 1 << 20),
            Ok(content.to_vec())
        );
        assert_eq!(written_bytes(&folder, &identity(7)), 18);
        drop(fs::remove_dir_all(folder));
    }

    /// Past `keep` identities, the oldest files are removed.
    #[test]
    fn only_the_newest_identities_are_kept() {
        let folder = fresh_folder("keep");
        let now = SystemTime::now();
        for version in 0..2 {
            assert!(write_cache(&folder, &identity(version), b"x", 2, ORPHAN_AGE).is_ok());
            // Dated by the test, no wait: the older the lower the version.
            let age = Duration::from_secs(2 - version);
            dated(&cache_file(&folder, &identity(version)), now - age);
        }
        assert!(write_cache(&folder, &identity(2), b"x", 2, ORPHAN_AGE).is_ok());
        assert!(!cache_file(&folder, &identity(0)).exists());
        assert!(cache_file(&folder, &identity(1)).exists());
        assert!(cache_file(&folder, &identity(2)).exists());
        drop(fs::remove_dir_all(folder));
    }

    /// The file written is always kept, even when another file of cache says a later time (a
    /// clock moved back), with `keep` - 1 others; a temporary older than the age of an orphan is
    /// removed, a younger one (a writing of another process in progress) is left.
    #[test]
    fn the_file_written_is_kept_and_orphans_removed() {
        let folder = fresh_folder("written");
        assert!(write_cache(&folder, &identity(1), b"x", 2, ORPHAN_AGE).is_ok());
        let later = cache_file(&folder, &identity(1));
        dated(&later, SystemTime::now() + Duration::from_secs(3_600));
        let orphan = folder.join(format!("left.{TEMPORARY}"));
        let in_progress = folder.join(format!("writing.{TEMPORARY}"));
        let ahead = folder.join(format!("ahead.{TEMPORARY}"));
        assert!(fs::write(&orphan, b"half").is_ok() && fs::write(&in_progress, b"half").is_ok());
        assert!(fs::write(&ahead, b"half").is_ok());
        dated(
            &orphan,
            SystemTime::now() - ORPHAN_AGE - Duration::from_secs(1),
        );
        dated(
            &ahead,
            SystemTime::now() + ORPHAN_AGE + Duration::from_secs(60),
        );
        assert!(write_cache(&folder, &identity(2), b"x", 1, ORPHAN_AGE).is_ok());
        assert!(
            cache_file(&folder, &identity(2)).exists(),
            "the file written stays"
        );
        assert!(!later.exists(), "keep 1: the file written alone");
        assert!(!orphan.exists());
        assert!(
            !ahead.exists(),
            "dated too far in the future: an orphan as well"
        );
        assert!(in_progress.exists());
        let name = cache_file(&folder, &identity(2));
        let name = name.to_string_lossy();
        assert!(name.contains(&format!("-{POINTER_BITS}.")), "{name}");
        drop(fs::remove_dir_all(folder));
    }
}
