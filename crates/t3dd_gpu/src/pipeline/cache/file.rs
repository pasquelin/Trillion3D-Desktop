//! The form of the file of the cache of pipelines the driver produces (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/009-gpu-lectures-gpu-vers-processeur-ex.md`
//! §3.14, F27, P102, P117), read and written by the reference backend; a boundary that keeps a
//! cache on disk writes its own (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 5 (d)).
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
use crate::pipeline::cache::{CacheLoad, CacheRefusal};

/// Fixed (format): the mark that opens a file of cache of the engine.
const MARK: [u8; 8] = *b"T3DDPIPE";
/// Fixed (format): the version of the form of the file.
const FORM: u32 = 1;
/// Fixed (format): the extension of a file of cache, by which the old identities are found.
const EXTENSION: &str = "pipelines";
/// Fixed (format): the extension of the temporary file a writing replaces the cache with.
const TEMPORARY: &str = "writing";
/// Fixed (format): the extension of the small file beside a cache that keeps the size of the last
/// writing refused, which the next bound reads (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 5 (e)).
const REFUSED: &str = "refused";
/// Fixed (format): the mark that opens a file of a size refused.
const REFUSED_MARK: [u8; 8] = *b"T3DDREFU";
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

/// The file of cache of `identity` under `folder`: one per identity and per width of pointer of
/// the program, its name made of both, so that a program of 32 bits and one of 64 never take each
/// other's file.
pub(crate) fn cache_file(folder: &Path, identity: &DriverIdentity) -> PathBuf {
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

/// The content of the cache of `identity` read from `file`, its size the one its file holds and at
/// most `max_bytes`: the bytes the API
/// gave when it was written, checked against the header; `Absent` when there is no file. Off the
/// image: the header read and checked first, then the content read once into a buffer of its said
/// size and hashed once.
pub(crate) fn read_cache(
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
    // The size said compared with the size the file holds, past its header, before any buffer is
    // asked: a header that announces more than its file is refused without reading it, a file
    // longer than its header says as well (constat M3 of the conformity).
    let held = opened
        .metadata()
        .map_err(|_| unreadable())?
        .len()
        .saturating_sub(u64::try_from(HEADER_BYTES).unwrap_or(u64::MAX));
    if said > held {
        return Err(CacheLoad::Refused(CacheRefusal::Truncated));
    }
    if said < held {
        return Err(CacheLoad::Refused(CacheRefusal::Oversized));
    }
    // Then a ceiling alone: `gpu.pipeline_cache.max_bytes`, or its highest bound.
    if said > max_bytes {
        return Err(CacheLoad::Refused(CacheRefusal::Oversized));
    }
    let mut content = Vec::new();
    content
        .try_reserve_exact(usize::try_from(said).unwrap_or(usize::MAX))
        .map_err(|_| unreadable())?;
    // The said size read at most: a file shortened since its size was read is truncated, one
    // lengthened is refused by its hash.
    (&mut opened)
        .take(said)
        .read_to_end(&mut content)
        .map_err(|_| unreadable())?;
    if u64::try_from(content.len()).unwrap_or(u64::MAX) < said {
        return Err(CacheLoad::Refused(CacheRefusal::Truncated));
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
pub(crate) fn write_cache(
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
    // Written: the size refused before is no longer what bounds the next writing.
    drop(fs::remove_file(file.with_extension(REFUSED)));
    remove_past(folder, &file, keep, orphan_age);
    Ok(u64::try_from(HEADER_BYTES + content.len()).unwrap_or(u64::MAX))
}

/// The bytes of a file of a size refused: its mark, the size, and the BLAKE3 hash of both.
fn refused_bytes(bytes: u64) -> [u8; REFUSED_MARK.len() + LONG + CONTENT_HASH_BYTES] {
    let mut written = [0; REFUSED_MARK.len() + LONG + CONTENT_HASH_BYTES];
    let (said, hash) = written.split_at_mut(REFUSED_MARK.len() + LONG);
    said[..REFUSED_MARK.len()].copy_from_slice(&REFUSED_MARK);
    said[REFUSED_MARK.len()..].copy_from_slice(&bytes.to_le_bytes());
    hash.copy_from_slice(&ContentHash::of(said).0);
    written
}

/// Keeps `bytes`, the size of a writing of the cache of `identity` refused, in the small file
/// beside it: a temporary renamed at once, as the cache. Off the image.
///
/// # Errors
///
/// What the system refused: the size is then not kept, and the next bound is the rule alone.
pub(crate) fn write_refused(
    folder: &Path,
    identity: &DriverIdentity,
    bytes: u64,
) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let file = cache_file(folder, identity).with_extension(REFUSED);
    let temporary = temporary_of(&file);
    let written = (|| {
        let mut out = fs::File::create(&temporary)?;
        out.write_all(&refused_bytes(bytes))?;
        out.sync_all()?;
        fs::rename(&temporary, &file)
    })();
    if written.is_err() {
        drop(fs::remove_file(&temporary));
    }
    written
}

/// The size of the last writing of the cache of `identity` refused, as its small file keeps it;
/// 0 when there is none, or when it is unreadable or damaged: ignored.
pub(crate) fn refused_bytes_of(folder: &Path, identity: &DriverIdentity) -> u64 {
    let file = cache_file(folder, identity).with_extension(REFUSED);
    let Ok(read) = fs::read(file) else {
        return 0;
    };
    let Some(said) = read.get(REFUSED_MARK.len()..REFUSED_MARK.len() + LONG) else {
        return 0;
    };
    let bytes = <[u8; LONG]>::try_from(said).map_or(0, u64::from_le_bytes);
    if read[..] == refused_bytes(bytes)[..] {
        bytes
    } else {
        0
    }
}

/// The size of the content of the cache of `identity` under `folder`: the size of its file as the
/// system says it, less its header, the file not opened; what the rule of
/// `gpu.pipeline_cache.max_bytes` reads; 0 when there is none.
pub(crate) fn written_bytes(folder: &Path, identity: &DriverIdentity) -> u64 {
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
        } else if extension.is_some_and(|extension| extension == REFUSED) {
            // A size refused goes with its cache (below); one whose cache is gone and older than
            // the age of an orphan is an orphan.
            let orphan = !path.with_extension(EXTENSION).exists()
                && modified()
                    .and_then(|modified| now.duration_since(modified).ok())
                    .is_some_and(|age| age >= orphan_age);
            if orphan {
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
        drop(fs::remove_file(past.with_extension(REFUSED)));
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

    /// Constat M3 of the conformity: the size the header says is the size its file holds, checked
    /// before any buffer: a file longer than it says is `oversized`, a header that announces more
    /// than its file `truncated`, however large the size it announces.
    #[test]
    fn the_size_said_is_the_size_held() {
        let folder = fresh_folder("sizes");
        assert!(write_cache(&folder, &identity(4), b"content", 4, ORPHAN_AGE).is_ok());
        let file = cache_file(&folder, &identity(4));
        let whole = fs::read(&file).unwrap_or_default();
        let read = |bytes: &[u8]| {
            assert!(fs::write(&file, bytes).is_ok());
            read_cache(&file, &identity(4), u64::MAX)
        };
        assert_eq!(read(&whole), Ok(b"content".to_vec()));
        let mut longer = whole.clone();
        longer.push(0);
        assert_eq!(
            read(&longer),
            Err(CacheLoad::Refused(CacheRefusal::Oversized))
        );
        let mut announcing = whole.clone();
        announcing[IDENTITY_END..SIZE_END].copy_from_slice(&(u64::MAX / 2).to_le_bytes());
        assert_eq!(
            read(&announcing),
            Err(CacheLoad::Refused(CacheRefusal::Truncated))
        );
        drop(fs::remove_dir_all(folder));
    }

    /// Constat C: the size refused is kept beside its cache, read back, removed by the next writing
    /// that succeeds; a damaged one is ignored.
    #[test]
    fn a_size_refused_is_kept_until_a_writing() {
        let folder = fresh_folder("size-refused");
        assert_eq!(refused_bytes_of(&folder, &identity(5)), 0);
        assert!(write_refused(&folder, &identity(5), 150 << 20).is_ok());
        assert_eq!(refused_bytes_of(&folder, &identity(5)), 150 << 20);
        let kept = cache_file(&folder, &identity(5)).with_extension(REFUSED);
        let mut damaged = fs::read(&kept).unwrap_or_default();
        damaged[REFUSED_MARK.len()] ^= 1;
        assert!(fs::write(&kept, &damaged).is_ok());
        assert_eq!(
            refused_bytes_of(&folder, &identity(5)),
            0,
            "damaged: ignored"
        );
        assert!(write_refused(&folder, &identity(5), 7).is_ok());
        assert!(write_cache(&folder, &identity(5), b"x", 4, ORPHAN_AGE).is_ok());
        assert!(!kept.exists(), "removed by the writing that succeeded");
        assert_eq!(refused_bytes_of(&folder, &identity(5)), 0);
        drop(fs::remove_dir_all(folder));
    }
}
