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
use t3dd_command::persist::StoragePath;

use crate::document::Document;
use crate::format::syntax::shard_of;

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
    let entry = head.entry(keys, "shards")?;
    head.value(entry).parse().ok()
}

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
