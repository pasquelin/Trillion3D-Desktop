//! A document laid out in shards (docs/design/scene.md §3.4, §3.13): a folder `<name>.scene/`
//! holding `scene.toml` (the header) and `objects/<xx>.toml`, one shard per value of a fixed
//! function of the identity of an object. A save serializes and writes **only the dirty shards**:
//! those holding an object changed since the last save, or whose set of objects changed (an
//! object added, removed, or moved there); the header is written when its text changed.
//!
//! Whether a shard is dirty is read without serializing anything: an object changed since the
//! revision saved carries a later revision (a change is made at the revision the document was
//! moved to before it, `Document::advance_revision`), and the identities of a shard, hashed in
//! the order of the records, say whether its set of objects changed.

use t3dd_collections::{ContentHash, ContentHasher};
use t3dd_command::Revision;
use t3dd_command::persist::{StorageCalls, StoragePath};

use crate::document::Document;
use crate::format::syntax::{is_shard_count, shard_of};
use crate::save::error::SaveError;

/// Fixed (format): the folder of the shards, in the folder of the document.
const OBJECTS_FOLDER: &str = "objects";

/// Fixed (format): the end of the name of a shard file.
const SHARD_FILE_END: &str = ".toml";

/// Fixed (format): the fewest hexadecimal digits of the name of a shard (`0a.toml`); more when
/// the count of shards needs them, so that the names sort as the shards.
const SHARD_NAME_DIGITS_LEAST: usize = 2;

/// Fixed (format): the bits a hexadecimal digit holds.
const BITS_PER_HEX_DIGIT: u32 = 4;

/// The count of shards of `document`, from the key `shards` of its header; `None` for a
/// document of one file.
pub fn shard_count_of(document: &Document) -> Option<u32> {
    let head = document.head();
    let keys = head.head_tables().first()?;
    let entry = head.entry(keys, SHARDS_KEY)?;
    head.value(entry).parse().ok()
}

/// Fixed (format): the key of the header that names the count of shards.
const SHARDS_KEY: &str = "shards";

/// The file of the shard `shard` of `count`, beside the header file `header`.
pub fn shard_path(header: &StoragePath, shard: u32, count: u32) -> Option<StoragePath> {
    let digits = usize::try_from(
        (u32::BITS - count.saturating_sub(1).leading_zeros()).div_ceil(BITS_PER_HEX_DIGIT),
    )
    .ok()?
    .max(SHARD_NAME_DIGITS_LEAST);
    header
        .sibling(OBJECTS_FOLDER)?
        .join(&format!("{shard:0digits$x}{SHARD_FILE_END}"))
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
        let mut members = Vec::new();
        shard_members(document, count, &mut members);
        out.extend(
            members
                .into_iter()
                .enumerate()
                .map(|(shard, members)| Self {
                    members,
                    file: files.get(shard).copied().flatten(),
                }),
        );
    }
}

/// The count of shards a header file names, from its key `shards`, read before its first table
/// without reading the document; `None` for a document of one file. The reading of the
/// document checks the key again.
pub fn shard_count_in(header: &[u8]) -> Option<u32> {
    for line in header.split(|&byte| byte == b'\n') {
        let line = core::str::from_utf8(line).ok()?.trim();
        if line.starts_with('[') {
            return None;
        }
        if let Some(value) = line
            .strip_prefix(SHARDS_KEY)
            .map(str::trim_start)
            .and_then(|rest| rest.strip_prefix('='))
        {
            return value
                .split('#')
                .next()?
                .trim()
                .parse()
                .ok()
                .filter(|&count| is_shard_count(count));
        }
    }
    None
}

/// The text of a document in `count` shards, as one file: its header `header`, then the objects
/// of each shard file beside it, in the order of the shards; the hash of each shard file read
/// goes to `files` (`None` for a shard without a file).
pub fn read_in_shards(
    storage: &mut StorageCalls<'_>,
    path: &StoragePath,
    header: &[u8],
    count: u32,
    files: &mut Vec<Option<ContentHash>>,
) -> Result<Vec<u8>, SaveError> {
    files.clear();
    let mut text = header.to_vec();
    for shard in 0..count {
        let at = shard_path(path, shard, count).ok_or(SaveError::NoPath)?;
        match storage.read(&at) {
            Ok(bytes) => {
                files.push(Some(ContentHash::of(&bytes)));
                if !text.ends_with(b"\n") && !text.is_empty() {
                    text.push(b'\n');
                }
                text.extend_from_slice(&bytes);
            }
            Err(error) if error.not_found => files.push(None),
            Err(error) => return Err(error.into_command().into()),
        }
    }
    Ok(text)
}

/// The hash of the identities of the objects of each of the `count` shards of `document`, into
/// `out` (emptied first).
pub fn shard_members(document: &Document, count: u32, out: &mut Vec<ContentHash>) {
    let mut hashers: Vec<ContentHasher> = (0..count).map(|_| ContentHasher::new()).collect();
    for slot in document.slots() {
        let Some(id) = document.id(slot) else {
            continue;
        };
        if let Some(hasher) = hashers.get_mut(shard_of(id, count) as usize) {
            hasher.update(&id.to_bits().to_le_bytes());
        }
    }
    out.clear();
    out.extend(hashers.into_iter().map(ContentHasher::finish));
}

/// Which of the `count` shards of `document` are dirty since `saved` (`None`: never saved,
/// every shard), given the hashes of their members now (`members`) and at the last save
/// (`stamps`), into `out` (emptied first).
pub fn dirty_shards(
    document: &Document,
    count: u32,
    saved: Option<Revision>,
    (members, stamps): (&[ContentHash], &[ShardStamp]),
    out: &mut Vec<bool>,
) {
    out.clear();
    out.extend((0..count as usize).map(|shard| {
        saved.is_none()
            || stamps.get(shard).map(|stamp| stamp.members) != members.get(shard).copied()
    }));
    let Some(saved) = saved else {
        return;
    };
    for slot in document.slots() {
        let (Some(id), Some(revision)) = (document.id(slot), document.object_revision(slot)) else {
            continue;
        };
        if revision > saved
            && let Some(dirty) = out.get_mut(shard_of(id, count) as usize)
        {
            *dirty = true;
        }
    }
}
