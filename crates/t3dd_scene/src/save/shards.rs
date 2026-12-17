//! A document laid out in shards (docs/design/scene.md §3.4, §3.13): a folder `<name>.scene/`
//! holding `scene.toml` (the header) and `objects/<xx>.toml`, one shard per value of a fixed
//! function of the identity of an object. A save serializes and writes **only the dirty shards**:
//! those holding an object changed since the last save, or whose set of objects changed (an
//! object added, removed, or moved there); the header is written when its text changed.
//!
//! Whether a shard is dirty is read without serializing anything: an object changed since the
//! revision saved carries a later revision (a change is made at the revision the document was
//! moved to before it, `Document::advance_revision`), and the identities of a shard, hashed in
//! the order of the records, say whether its set of objects changed. The shard of each object
//! is computed once per save (`ShardLayout`), for both, and for the writer.

use t3dd_collections::{ContentHash, ContentHasher};
use t3dd_command::Revision;
use t3dd_command::persist::{StorageCalls, StoragePath};

use crate::document::Document;
use crate::format::syntax::{SHARDS_KEY, SourceTree, SyntaxReader, cut_header, shard_of};
use crate::save::error::SaveError;
use crate::save::files::{check_path_length, text_of};

/// Fixed (format): the folder of the shards, in the folder of the document.
const OBJECTS_FOLDER: &str = "objects";

/// Fixed (format): the end of the name of a shard file.
const SHARD_FILE_END: &str = ".toml";

/// Fixed (format): the fewest hexadecimal digits of the name of a shard (`0a.toml`); more when
/// the count of shards needs them, so that the names sort as the shards.
const SHARD_NAME_DIGITS_LEAST: usize = 2;

/// Fixed (format): the bits a hexadecimal digit holds.
const BITS_PER_HEX_DIGIT: u32 = 4;

/// The count of shards a header read by syntax names, from its key `shards`, which its reading
/// checked (an integer, a power of two in its range: `1_024` as well as `1024`); `None` for a
/// document of one file. The one answer of the module, for a document and for a file.
fn shard_count_of_head(head: &SourceTree) -> Option<u32> {
    let keys = head.head_tables().first()?;
    let entry = head.entry(keys, SHARDS_KEY)?;
    head.value(entry).parse().ok()
}

/// The count of shards of `document`, from the key `shards` of its header; `None` for a
/// document of one file.
pub fn shard_count_of(document: &Document) -> Option<u32> {
    shard_count_of_head(document.head())
}

/// The count of shards a header file names, its header alone read by syntax (the objects
/// after it are neither cut nor checked); `None` for a document of one file, or a header the
/// syntax refuses (the reading of the document says why).
pub fn shard_count_in(header: &[u8]) -> Option<u32> {
    let text = header_text(header)?;
    let mut head = SourceTree::new();
    SyntaxReader::new().read(text, &mut head).ok()?;
    shard_count_of_head(&head)
}

/// Fixed (format): the line that opens the block of an object, after a line break: where the
/// header of a file ends at the latest.
const OBJECT_LINE_AFTER_BREAK: &[u8] = b"\n[[object]]";

/// The header of the file `bytes`, as text: its end found on the bytes (up to the line of the
/// first object, `cut_header`), and only that prefix checked as UTF-8 — a file of one document
/// costs its header, not its size. A line of an object that `cut_header` does not take as one
/// checks the whole file.
fn header_text(bytes: &[u8]) -> Option<&str> {
    let bound = memchr::memmem::find(bytes, OBJECT_LINE_AFTER_BREAK).map(|found| {
        let line = found + 1;
        bytes
            .get(line..)
            .and_then(|rest| memchr::memchr(b'\n', rest))
            .map_or(bytes.len(), |at| line + at)
    });
    if let Some(bound) = bound {
        let prefix = core::str::from_utf8(bytes.get(..bound)?).ok()?;
        let end = cut_header(prefix);
        if end < prefix.len() {
            return prefix.get(..end);
        }
    }
    let text = core::str::from_utf8(bytes).ok()?;
    text.get(..cut_header(text))
}

/// The file of the shard `shard` of `count`, beside the header file `header`: refused, naming
/// the header, when it gives none (`command.invalid_arguments`), and when the path is too long
/// for a system the project may be opened on (`scene.path_too_long`).
pub fn shard_path(header: &StoragePath, shard: u32, count: u32) -> Result<StoragePath, SaveError> {
    let bad = || SaveError::BadPath(header.clone());
    let digits = usize::try_from(
        (u32::BITS - count.saturating_sub(1).leading_zeros()).div_ceil(BITS_PER_HEX_DIGIT),
    )
    .map_err(|_| bad())?
    .max(SHARD_NAME_DIGITS_LEAST);
    let path = header
        .sibling(OBJECTS_FOLDER)
        .and_then(|folder| folder.join(&format!("{shard:0digits$x}{SHARD_FILE_END}")))
        .ok_or_else(bad)?;
    check_path_length(&path)?;
    Ok(path)
}

/// The file of each of the `count` shards beside the header `header`, into `out` (emptied
/// first): refused as `shard_path` refuses.
pub(crate) fn shard_paths(
    header: &StoragePath,
    count: u32,
    out: &mut Vec<StoragePath>,
) -> Result<(), SaveError> {
    out.clear();
    for shard in 0..count {
        out.push(shard_path(header, shard, count)?);
    }
    Ok(())
}

/// What the module keeps of a shard since the last opening or save.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ShardStamp {
    /// The hash of the identities of its objects, in the order of the records.
    pub members: ContentHash,
    /// The hash of its file as read or written last; `None` before the file exists.
    pub file: Option<ContentHash>,
}

impl ShardStamp {
    /// The stamps of the shards of `document` read from `files` (the hash of each shard file,
    /// `None` for a shard without a file), into `out` (emptied first); none for a document of
    /// one file.
    pub fn of_files(document: &Document, files: &[Option<ContentHash>], out: &mut Vec<Self>) {
        out.clear();
        let Some(count) = shard_count_of(document) else {
            return;
        };
        let layout = ShardLayout::of(document, count);
        out.extend(
            layout
                .members
                .iter()
                .enumerate()
                .map(|(shard, &members)| Self {
                    members,
                    file: files.get(shard).copied().flatten(),
                }),
        );
    }
}

/// The layout of a document in `count` shards, each object put in its shard once: the shard of
/// each record (by its place; `NONE` for a free one), and the hash of the identities of each
/// shard, in the order of the records.
pub(crate) struct ShardLayout {
    pub(crate) count: u32,
    pub(crate) of_record: Vec<u32>,
    pub(crate) members: Vec<ContentHash>,
}

/// The shard of a free record.
const NO_SHARD: u32 = u32::MAX;

impl ShardLayout {
    /// The layout of `document` in `count` shards.
    pub(crate) fn of(document: &Document, count: u32) -> Self {
        let mut hashers: Vec<ContentHasher> = (0..count).map(|_| ContentHasher::new()).collect();
        let of_record = (0..document.record_count())
            .map(|at| {
                let Some((id, _)) = document.live_at(at) else {
                    return NO_SHARD;
                };
                let shard = shard_of(id, count);
                if let Some(hasher) = hashers.get_mut(shard as usize) {
                    hasher.update(&id.to_bits().to_le_bytes());
                }
                shard
            })
            .collect();
        Self {
            count,
            of_record,
            members: hashers.into_iter().map(ContentHasher::finish).collect(),
        }
    }

    /// Which shards of `document` are dirty since `saved` (`None`: never saved, every shard),
    /// given their stamps at the last save (`stamps`), and the shards of `also` (objects whose
    /// written text changed with no edit: a path hint brought up to date); into `out` (emptied
    /// first).
    pub(crate) fn dirty(
        &self,
        document: &Document,
        saved: Option<Revision>,
        stamps: &[ShardStamp],
        also: impl Iterator<Item = u32>,
        out: &mut Vec<bool>,
    ) {
        out.clear();
        out.extend(self.members.iter().enumerate().map(|(shard, &members)| {
            saved.is_none() || stamps.get(shard).map(|stamp| stamp.members) != Some(members)
        }));
        if let Some(saved) = saved {
            for (at, &shard) in self.of_record.iter().enumerate() {
                if shard != NO_SHARD
                    && document
                        .live_at(at)
                        .is_some_and(|(_, revision)| revision > saved)
                    && let Some(dirty) = out.get_mut(shard as usize)
                {
                    *dirty = true;
                }
            }
        }
        for at in also {
            if let Some(dirty) = self
                .of_record
                .get(at as usize)
                .and_then(|&shard| out.get_mut(shard as usize))
            {
                *dirty = true;
            }
        }
    }

    /// Whether each record is to be written, by its place, given the dirty shards `dirty`: the
    /// filter of the writer (`DocumentWriter::write_tree_of`).
    pub(crate) fn written<'a>(&'a self, dirty: &'a [bool]) -> impl Iterator<Item = bool> + 'a {
        self.of_record
            .iter()
            .map(|&shard| shard == NO_SHARD || dirty.get(shard as usize).copied().unwrap_or(true))
    }
}

/// The text of a document in `count` shards beside its header `path`, as one file — the header
/// `header`, then the objects of each shard file, in the order of the shards — into `text`, and
/// the hash of each shard file into `files` (`None` for a shard without a file); both emptied
/// first. The files are first only hashed, while each is as `known` says (the hash of each
/// shard file as read or written last, for a header unchanged; `None`, a header changed or
/// unknown, puts the text together whatever the shards): when every one is, nothing is put
/// together. At the first that differs, the files before it are read again and the text is put
/// together from there, each file added as soon as it is read and dropped: the document is held
/// once, never beside its parts. Each file is checked as UTF-8 once, as it is added: one that
/// is not is refused, named with the offset of its first byte that is not
/// (`scene.parse_failed`). Whether the text was put together.
pub fn read_shards(
    storage: &mut StorageCalls<'_>,
    path: &StoragePath,
    count: u32,
    (header, known): (&[u8], Option<&[Option<ContentHash>]>),
    text: &mut String,
    files: &mut Vec<Option<ContentHash>>,
) -> Result<bool, SaveError> {
    text.clear();
    files.clear();
    let mut paths = Vec::new();
    shard_paths(path, count, &mut paths)?;
    let header = (path, header);
    let mut joined = known.is_none();
    if joined {
        append_file(text, header)?;
    }
    let known = known.unwrap_or_default();
    for (shard, at) in paths.iter().enumerate() {
        let bytes = read_shard(storage, at)?;
        let hash = bytes.as_deref().map(ContentHash::of);
        files.push(hash);
        if !joined && known.get(shard) == Some(&hash) {
            continue;
        }
        if !joined {
            joined = true;
            join_from(storage, (&paths, shard), header, text, files)?;
        }
        append_shard(text, at, bytes.as_deref())?;
    }
    if !joined && known.len() != paths.len() {
        joined = true;
        join_from(storage, (&paths, paths.len()), header, text, files)?;
    }
    Ok(joined)
}

/// The bytes of the shard file `at`; `None` when it has no file.
fn read_shard(
    storage: &mut StorageCalls<'_>,
    at: &StoragePath,
) -> Result<Option<Vec<u8>>, SaveError> {
    match storage.read(at) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.not_found => Ok(None),
        Err(error) => Err(error.into_command().into()),
    }
}

/// Begins the text with the header `(path, bytes)`, then the shard files before `end` of
/// `paths`, read again, their hash in `files` taken again.
fn join_from(
    storage: &mut StorageCalls<'_>,
    (paths, end): (&[StoragePath], usize),
    header: (&StoragePath, &[u8]),
    text: &mut String,
    files: &mut [Option<ContentHash>],
) -> Result<(), SaveError> {
    append_file(text, header)?;
    for (at, file) in paths.iter().take(end).zip(files.iter_mut()) {
        let bytes = read_shard(storage, at)?;
        *file = bytes.as_deref().map(ContentHash::of);
        append_shard(text, at, bytes.as_deref())?;
    }
    Ok(())
}

/// Adds the text of the file `(path, bytes)`, checked as UTF-8.
fn append_file(text: &mut String, (path, bytes): (&StoragePath, &[u8])) -> Result<(), SaveError> {
    text.push_str(text_of(bytes, path)?);
    Ok(())
}

/// Adds the objects of the shard file `at`, on a line of their own.
fn append_shard(
    text: &mut String,
    at: &StoragePath,
    bytes: Option<&[u8]>,
) -> Result<(), SaveError> {
    let Some(bytes) = bytes.filter(|bytes| !bytes.is_empty()) else {
        return Ok(());
    };
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    append_file(text, (at, bytes))
}
