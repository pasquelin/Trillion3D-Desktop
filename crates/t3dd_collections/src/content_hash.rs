//! The content hash: 256 bits of BLAKE3, the same on every machine, computed in pieces
//! without allocating. It names a content (the catalogue of the commands, a scene, an
//! asset) and derives an identity from a chain of identifiers. Changing the algorithm would
//! change every hash already written: that is a change of format, with its version.
//!
//! A long content may be hashed in parts, each on a worker of its own, then joined
//! ([`content_parts`], [`ContentHash::part`], [`ContentHash::join`]): the parts are subtrees of
//! the tree of BLAKE3, so the joined hash is the hash of the whole in one pass.

use core::fmt;
use core::ops::Range;

use blake3::hazmat::{HasherExt, Mode, merge_subtrees_non_root, merge_subtrees_root};

use t3dd_base::{BaseError, HEX_DIGITS_PER_BYTE, hex_digit_value, write_hex};

/// Fixed (format): bytes of a content hash, the output of BLAKE3, 32.
pub const CONTENT_HASH_BYTES: usize = blake3::OUT_LEN;

/// Fixed (format): bytes of the text form of a content hash, two lowercase hexadecimal
/// digits per byte.
pub const CONTENT_HASH_TEXT_BYTES: usize = HEX_DIGITS_PER_BYTE * CONTENT_HASH_BYTES;

/// The text form a content hash is read from, as an error message says it.
const CONTENT_HASH_TEXT_FORM: &str = "a content hash: 64 lowercase hexadecimal digits";

/// The head of the content hash of `text` ([`ContentHash::head_word`]): how an event names a
/// name, a code, a node, a module or a task in one of its words.
#[inline]
pub fn name_head(text: &str) -> u64 {
    ContentHash::of(text.as_bytes()).head_word()
}

/// The hash of a content.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ContentHash(pub [u8; CONTENT_HASH_BYTES]);

/// The value of one part of a content cut by [`content_parts`] ([`ContentHash::part`]): what
/// [`ContentHash::join`] joins. Not a hash of its bytes alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ContentPart([u8; CONTENT_HASH_BYTES]);

/// The parts a content of `len` bytes is cut into, in their order: subtrees of the tree of
/// BLAKE3, which [`ContentHash::join`] joins as they were cut. Each part is the size of a part
/// ([`part_size`] of `part_bytes`), aligned on it, but along the end of the content, where the
/// last ones may be shorter. One part, the whole, when it fits: hashed then by
/// [`ContentHash::of`], as two parts at least are joined.
pub fn content_parts(len: usize, part_bytes: usize) -> Vec<Range<usize>> {
    let mut parts = Vec::new();
    cut(0, len, part_size(part_bytes), &mut parts);
    parts
}

/// The size of the parts a content of `len` bytes is cut into under `part_bytes`, so that they
/// are `most_parts` at most (one at least): `part_bytes` for a short content, larger — a power of
/// two of chunks of BLAKE3, as [`content_parts`] cuts — for a long one.
pub fn content_part_bytes(len: usize, part_bytes: usize, most_parts: usize) -> usize {
    let chunks = len
        .div_ceil(most_parts.max(1))
        .div_ceil(blake3::CHUNK_LEN)
        .max(1);
    let least = chunks
        .checked_next_power_of_two()
        .map_or(usize::MAX, |chunks| {
            chunks.saturating_mul(blake3::CHUNK_LEN)
        });
    part_bytes.max(least)
}

/// Whether a content of `len` bytes is cut into two parts at least by [`content_parts`] under
/// `part_bytes`, without cutting it.
pub fn content_is_parted(len: usize, part_bytes: usize) -> bool {
    len > part_size(part_bytes)
}

/// The size of a part under `part_bytes`: a power of two of chunks of BLAKE3 (1 KiB), the largest
/// not over `part_bytes`, one chunk at least.
fn part_size(part_bytes: usize) -> usize {
    let chunks = (part_bytes / blake3::CHUNK_LEN).max(1);
    blake3::CHUNK_LEN << chunks.ilog2()
}

/// Cuts the subtree of `len` bytes at `offset` into `parts` of at most `size` bytes, a size of a
/// part ([`part_size`]).
fn cut(offset: usize, len: usize, size: usize, parts: &mut Vec<Range<usize>>) {
    match left_of(len, size) {
        Some(left) => {
            cut(offset, left, size, parts);
            cut(offset + left, len - left, size, parts);
        }
        None => parts.push(offset..offset + len),
    }
}

/// The length of the left subtree of a subtree of `len` bytes cut in parts of `size` bytes, a size
/// of a part ([`part_size`]); `None` when it is one part.
fn left_of(len: usize, size: usize) -> Option<usize> {
    if len <= size {
        return None;
    }
    let total = u64::try_from(len).ok()?;
    usize::try_from(blake3::hazmat::left_subtree_len(total)).ok()
}

/// Joins the subtree of `len` bytes from the values of its `parts`, in order; a value of a
/// parent, not the root.
fn join_subtree(
    len: usize,
    size: usize,
    parts: &mut core::slice::Iter<'_, ContentPart>,
) -> Option<[u8; CONTENT_HASH_BYTES]> {
    match left_of(len, size) {
        Some(left) => {
            let left_value = join_subtree(left, size, parts)?;
            let right_value = join_subtree(len - left, size, parts)?;
            Some(merge_subtrees_non_root(
                &left_value,
                &right_value,
                Mode::Hash,
            ))
        }
        None => parts.next().map(|part| part.0),
    }
}

impl ContentHash {
    /// The hash of `bytes`, in one piece.
    pub fn of(bytes: &[u8]) -> Self {
        let mut hasher = ContentHasher::new();
        hasher.update(bytes);
        hasher.finish()
    }

    /// The value of the part `bytes` of a content, which starts `offset` bytes into it: one of
    /// the ranges of [`content_parts`], hashed alone, on any thread. `None` for an empty part, or
    /// one that does not start on a chunk of BLAKE3 (1 KiB): no range of [`content_parts`].
    pub fn part(bytes: &[u8], offset: usize) -> Option<ContentPart> {
        if bytes.is_empty() || !offset.is_multiple_of(blake3::CHUNK_LEN) {
            return None;
        }
        let mut hasher = blake3::Hasher::new();
        hasher.set_input_offset(u64::try_from(offset).ok()?);
        hasher.update(bytes);
        Some(ContentPart(hasher.finalize_non_root()))
    }

    /// The hash of a content of `len` bytes cut by [`content_parts`] under `part_bytes`, from the
    /// values of its parts in their order: the hash of the whole in one pass. `None` when the
    /// content is one part (hashed by [`ContentHash::of`]) or the count of the values is not the
    /// count of the parts.
    pub fn join(len: usize, part_bytes: usize, parts: &[ContentPart]) -> Option<Self> {
        let size = part_size(part_bytes);
        let left = left_of(len, size)?;
        let mut values = parts.iter();
        let left_value = join_subtree(left, size, &mut values)?;
        let right_value = join_subtree(len - left, size, &mut values)?;
        if values.next().is_some() {
            return None;
        }
        Some(Self(
            *merge_subtrees_root(&left_value, &right_value, Mode::Hash).as_bytes(),
        ))
    }

    /// Its first eight bytes as a word, little-endian: how a name travels in the words of an
    /// event.
    pub fn head_word(&self) -> u64 {
        let mut head = [0_u8; size_of::<u64>()];
        head.copy_from_slice(&self.0[..size_of::<u64>()]);
        u64::from_le_bytes(head)
    }

    /// Writes the text form: 64 lowercase hexadecimal digits.
    pub fn write_text(&self, out: &mut [u8; CONTENT_HASH_TEXT_BYTES]) {
        write_hex(&self.0, out);
    }

    /// Reads the text form. Only the canonical text is accepted: 64 lowercase hexadecimal
    /// digits, nothing around them.
    pub fn parse(text: &str) -> Result<Self, BaseError> {
        let invalid = BaseError::TextInvalid {
            expected: CONTENT_HASH_TEXT_FORM,
        };
        let digits = text.as_bytes();
        if digits.len() != CONTENT_HASH_TEXT_BYTES {
            return Err(invalid);
        }
        let mut bytes = [0_u8; CONTENT_HASH_BYTES];
        for (byte, &[high, low]) in bytes
            .iter_mut()
            .zip(digits.as_chunks::<HEX_DIGITS_PER_BYTE>().0)
        {
            let high = hex_digit_value(high).ok_or(invalid)?;
            let low = hex_digit_value(low).ok_or(invalid)?;
            *byte = (high << 4) | low;
        }
        Ok(Self(bytes))
    }
}

impl fmt::Display for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut text = [0_u8; CONTENT_HASH_TEXT_BYTES];
        self.write_text(&mut text);
        // Hexadecimal digits are ASCII: the text is always valid.
        f.write_str(core::str::from_utf8(&text).map_err(|_| fmt::Error)?)
    }
}

impl fmt::Debug for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ContentHash({self})")
    }
}

/// Computes a content hash in pieces: `update` as many times as there are pieces, then
/// `finish`. Never allocates. The hash of the pieces is the hash of their bytes put end to
/// end: a caller that chains values whose boundaries matter writes their lengths too.
#[derive(Clone, Default)]
pub struct ContentHasher {
    state: blake3::Hasher,
}

impl ContentHasher {
    /// A hasher that has seen nothing.
    pub fn new() -> Self {
        Self {
            state: blake3::Hasher::new(),
        }
    }

    /// Adds the next piece.
    #[inline]
    pub fn update(&mut self, piece: &[u8]) {
        self.state.update(piece);
    }

    /// The hash of every piece seen.
    pub fn finish(self) -> ContentHash {
        ContentHash(*self.state.finalize().as_bytes())
    }
}

impl fmt::Debug for ContentHasher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ContentHasher").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::BaseError;

    use super::{
        CONTENT_HASH_TEXT_BYTES, ContentHash, ContentHasher, content_part_bytes, content_parts,
    };

    /// The BLAKE3 hash of the empty input, as its reference publishes it.
    const EMPTY: &str = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";

    #[test]
    fn the_hash_is_blake3_and_stable() -> Result<(), BaseError> {
        assert_eq!(ContentHash::of(b"").to_string(), EMPTY);
        assert_eq!(ContentHash::parse(EMPTY)?, ContentHash::of(b""));
        Ok(())
    }

    #[test]
    fn pieces_hash_as_their_bytes_end_to_end() {
        let mut hasher = ContentHasher::new();
        hasher.update(b"scene/");
        hasher.update(b"");
        hasher.update(b"tree.17");
        assert_eq!(hasher.finish(), ContentHash::of(b"scene/tree.17"));
        assert_ne!(ContentHash::of(b"a"), ContentHash::of(b"b"));
    }

    #[test]
    fn the_text_form_is_strict() -> Result<(), BaseError> {
        let hash = ContentHash::of(b"catalogue");
        let mut text = [0_u8; CONTENT_HASH_TEXT_BYTES];
        hash.write_text(&mut text);
        let text = core::str::from_utf8(&text)
            .map_err(|_| BaseError::TextInvalid { expected: "ascii" })?;
        assert_eq!(ContentHash::parse(text)?, hash);
        assert!(ContentHash::parse(&text.to_uppercase()).is_err());
        assert!(ContentHash::parse(&text[1..]).is_err());
        assert!(ContentHash::parse(&format!("{text}0")).is_err());
        assert!(ContentHash::parse(&format!("g{}", &text[1..])).is_err());
        Ok(())
    }

    /// A content hashed in parts then joined has the hash of BLAKE3 in one pass: a last part
    /// short, an odd count of parts, parts of one chunk, a size of part that is no power of two; a
    /// content of one part, or values of another count, joins nothing. Fault seen failing: parts
    /// cut off the tree of BLAKE3, or joined as a root too soon.
    #[test]
    fn parts_join_to_the_hash_of_one_pass() {
        let bytes: Vec<u8> = (0..70_000_u32).map(|at| (at % 251) as u8).collect();
        // (length, size asked, parts cut)
        let cases = [
            (49_252, 16_384, 4),
            (49_152, 16_384, 3),
            (5_000, 1, 5),
            (70_000, 3_000, 35),
            (1_025, 1_024, 2),
        ];
        for (len, part_bytes, count) in cases {
            let whole = &bytes[..len];
            let parts = content_parts(len, part_bytes);
            assert_eq!(parts.len(), count, "{len} bytes in parts of {part_bytes}");
            let size = super::part_size(part_bytes);
            assert!(
                parts
                    .iter()
                    .all(|part| part.len() <= size && part.start % size == 0)
            );
            let values: Vec<_> = parts
                .iter()
                .filter_map(|part| ContentHash::part(&whole[part.clone()], part.start))
                .collect();
            assert_eq!(values.len(), parts.len());
            assert_eq!(
                ContentHash::join(len, part_bytes, &values),
                Some(ContentHash(*blake3::hash(whole).as_bytes())),
                "{len} bytes in parts of {part_bytes}"
            );
            assert_eq!(ContentHash::join(len, part_bytes, &values[1..]), None);
        }
        // No part is empty or off a chunk.
        assert_eq!(ContentHash::part(&[], 0), None);
        assert_eq!(ContentHash::part(&bytes[..10], 512), None);
        assert_eq!(content_parts(1_024, 1), vec![0..1_024]);
        assert_eq!(content_parts(5_000, 8_192), vec![0..5_000]);
        assert_eq!(ContentHash::join(5_000, 8_192, &[]), None);
        // Bounded in count: a long content cut in larger parts, joined as well.
        for (len, most) in [
            (70_000, 2),
            (70_000, 3),
            (70_000, 16),
            (2_049, 2),
            (65_537, 7),
        ] {
            let part_bytes = content_part_bytes(len, 1_024, most);
            let parts = content_parts(len, part_bytes);
            assert!(parts.len() <= most, "{len} bytes in {most} parts at most");
            let values: Vec<_> = parts
                .iter()
                .filter_map(|part| ContentHash::part(&bytes[part.clone()], part.start))
                .collect();
            let joined = ContentHash::join(len, part_bytes, &values);
            if parts.len() > 1 {
                assert_eq!(
                    joined,
                    Some(ContentHash(*blake3::hash(&bytes[..len]).as_bytes()))
                );
            }
        }
        assert_eq!(content_part_bytes(5_000, 1_024, usize::MAX), 1_024);
    }
}
