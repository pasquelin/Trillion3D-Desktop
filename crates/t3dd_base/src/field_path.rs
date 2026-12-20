//! The path to a field: a sequence of ranks, kept in place in 32 bytes. Their meaning
//! (rank of a field, index of an element, variant then field) belongs to the reflection,
//! which re-exports this type; here they are numbers.

use core::fmt;

use crate::error::{ErrorCode, HasErrorCode, codes};

/// Fixed (structure): the bytes of ranks a `FieldPath` holds: with its length byte, the
/// path is 32 bytes (`001-socle-du-moteur-et-reglages/amendements/001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md` point 1). A structural invariant (rule 4): the
/// size of a type, carried by every error, every binding of the interface and every edit
/// step of a scene; not a setting, not read on the machine.
pub const FIELD_PATH_BYTES: usize = 31;

/// Fixed (format): the length byte holds the count of bytes of ranks on its low 7 bits.
const LEN_MASK: u8 = 0x7f;

/// Fixed (format): the high bit of the length byte marks a path that was cut.
const TRUNCATED: u8 = 0x80;

/// Fixed (format): a rank is written 7 bits per byte, low bits first.
const RANK_PAYLOAD_BITS: u32 = 7;

/// Fixed (format): the mask of the 7 bits of a rank a byte holds.
const RANK_PAYLOAD_MASK: u32 = (1 << RANK_PAYLOAD_BITS) - 1;

/// Fixed (format): the high bit of a byte of a rank says another byte follows.
const RANK_MORE: u8 = 0x80;

/// Fixed (format): the most bytes of a rank: a `u32` takes five, 7 bits each.
const RANK_MAX_BYTES: usize = u32::BITS.div_ceil(RANK_PAYLOAD_BITS) as usize;

// The longest rank takes the most bytes of a rank, and no more.
const _: () = assert!(FieldPath::step_bytes(u32::MAX) == RANK_MAX_BYTES);

/// Fixed (format): what a cut path ends with, when written.
const TRUNCATION_MARK: &str = "/…";

/// The path to a field, from a value as a whole: at least 6 ranks of any size, and up to 31
/// ranks under 128. Unused bytes are always zero, so the derived equality and hash are
/// exact. Text form, in ranks: `#2/0/5`, and `#` for the value as a whole.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct FieldPath {
    len_and_truncated: u8,
    bytes: [u8; FIELD_PATH_BYTES],
}

/// A rank does not fit in the path: refused, never cut in silence (`base.field_path_full`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FieldPathFull;

impl HasErrorCode for FieldPathFull {
    fn code(&self) -> ErrorCode {
        codes::FIELD_PATH_FULL
    }
}

impl fmt::Display for FieldPathFull {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the path to this field is longer than a field path holds")
    }
}

impl std::error::Error for FieldPathFull {}

impl FieldPath {
    /// Fixed (structure): no field, the value as a whole.
    pub const EMPTY: Self = Self {
        len_and_truncated: 0,
        bytes: [0; FIELD_PATH_BYTES],
    };

    /// The bytes of ranks in use.
    fn len(&self) -> usize {
        usize::from(self.len_and_truncated & LEN_MASK)
    }

    /// Sets the bytes in use, keeping the mark.
    fn set_len(&mut self, len: usize) {
        // At most 31: below the mask.
        let len = u8::try_from(len).unwrap_or(LEN_MASK);
        self.len_and_truncated = (self.len_and_truncated & TRUNCATED) | len;
    }

    /// Whether the path names the value as a whole.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The bytes a step of rank `rank` takes in a path: one per 7 bits of the rank, at least
    /// one (for 0), at most `RANK_MAX_BYTES` (for a rank past 2²⁸). The one place of that
    /// rule: `push` writes exactly these bytes.
    #[inline]
    pub const fn step_bytes(rank: u32) -> usize {
        let bits = u32::BITS - rank.leading_zeros();
        let bytes = bits.div_ceil(RANK_PAYLOAD_BITS);
        // Widening cast: at most five bytes.
        if bytes == 0 { 1 } else { bytes as usize }
    }

    /// The bytes the step of rank `index`, a rank counted as an index, takes in a path:
    /// [`Self::step_bytes`] of that rank, past `u32::MAX` taken as `u32::MAX` (the most bytes).
    /// The one writing of that reading (`001-socle-du-moteur-et-reglages/amendements/105-le-retrait-de-l-etat-d-un-module-le-pas-d-un-rang.md`).
    #[inline]
    pub const fn step_bytes_at(index: usize) -> usize {
        Self::step_bytes(crate::saturated_u32(index))
    }

    /// Adds a step. Refused when its bytes do not fit; the path is then unchanged.
    pub fn push(&mut self, rank: u32) -> Result<(), FieldPathFull> {
        let count = Self::step_bytes(rank);
        let len = self.len();
        if len + count > FIELD_PATH_BYTES {
            return Err(FieldPathFull);
        }
        let mut rest = rank;
        for (at, byte) in self.bytes[len..len + count].iter_mut().enumerate() {
            // Seven bits: the cast is exact.
            let low = u8::try_from(rest & RANK_PAYLOAD_MASK).unwrap_or(0);
            rest >>= RANK_PAYLOAD_BITS;
            // Every byte but the last says another one follows.
            *byte = if at + 1 < count { low | RANK_MORE } else { low };
        }
        self.set_len(len + count);
        Ok(())
    }

    /// Removes the last step and gives it back; `None` on the value as a whole. The path
    /// left names a field above the cut, every step of it held: a mark of a cut goes with
    /// the step. On the value as a whole, the path is left as it is.
    pub fn pop(&mut self) -> Option<u32> {
        let len = self.len();
        let mut last = None;
        let mut at = 0;
        while let Some((rank, next)) = decode_rank(&self.bytes[..len], at) {
            last = Some((at, rank));
            at = next;
        }
        let (start, rank) = last?;
        self.bytes[start..len].fill(0);
        self.len_and_truncated &= LEN_MASK;
        self.set_len(start);
        Some(rank)
    }

    /// The ranks, from the value as a whole to the field.
    pub fn steps(&self) -> FieldPathSteps<'_> {
        FieldPathSteps {
            bytes: &self.bytes[..self.len()],
            at: 0,
        }
    }

    /// Whether the path was cut, a longer one being impossible to hold.
    pub fn is_truncated(&self) -> bool {
        self.len_and_truncated & TRUNCATED != 0
    }

    /// Marks the path as cut: what builds it could not add a step.
    pub fn mark_truncated(&mut self) {
        self.len_and_truncated |= TRUNCATED;
    }

    /// Writes the text form in ranks: `#2/0/5`, `#` for the value as a whole, and `/…` at
    /// the end of a cut path.
    pub fn write_ranks(&self, out: &mut dyn fmt::Write) -> fmt::Result {
        out.write_str("#")?;
        for (at, rank) in self.steps().enumerate() {
            if at > 0 {
                out.write_str("/")?;
            }
            write!(out, "{rank}")?;
        }
        if self.is_truncated() {
            out.write_str(TRUNCATION_MARK)
        } else {
            Ok(())
        }
    }
}

impl fmt::Display for FieldPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_ranks(f)
    }
}

impl fmt::Debug for FieldPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("FieldPath(")?;
        self.write_ranks(f)?;
        f.write_str(")")
    }
}

/// The ranks of a `FieldPath`, in order.
#[derive(Clone, Debug)]
pub struct FieldPathSteps<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Iterator for FieldPathSteps<'_> {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        let (rank, next) = decode_rank(self.bytes, self.at)?;
        self.at = next;
        Some(rank)
    }
}

/// The rank written from byte `at` of `bytes`, and where the next one starts; `None` at
/// the end, or on a rank whose last byte is missing.
fn decode_rank(bytes: &[u8], at: usize) -> Option<(u32, usize)> {
    let mut rank: u32 = 0;
    let mut shift: u32 = 0;
    let mut next = at;
    while let Some(&byte) = bytes.get(next) {
        next += 1;
        rank |= u32::from(byte & !RANK_MORE).checked_shl(shift).unwrap_or(0);
        if byte & RANK_MORE == 0 {
            return Some((rank, next));
        }
        shift += RANK_PAYLOAD_BITS;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Outcome;
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    fn hash_of(path: &FieldPath) -> u64 {
        let mut hasher = DefaultHasher::new();
        path.hash(&mut hasher);
        hasher.finish()
    }

    /// At the edges of each count of bytes, `step_bytes` is what `push` adds to the path.
    #[test]
    fn step_bytes_is_what_push_adds() -> Outcome {
        let edges = [
            (0, 1),
            (127, 1),
            (128, 2),
            ((1 << 14) - 1, 2),
            (1 << 14, 3),
            ((1 << 21) - 1, 3),
            (1 << 21, 4),
            ((1 << 28) - 1, 4),
            (1 << 28, 5),
            (u32::MAX, 5),
        ];
        for (rank, bytes) in edges {
            let mut path = FieldPath::EMPTY;
            path.push(7)?;
            let before = path.len();
            path.push(rank)?;
            assert_eq!(path.len() - before, FieldPath::step_bytes(rank), "{rank}");
            assert_eq!(FieldPath::step_bytes(rank), bytes, "{rank}");
            assert_eq!(path.steps().collect::<Vec<_>>(), [7, rank], "{rank}");
        }
        Ok(())
    }

    #[test]
    fn field_path_capacity_and_text() -> Outcome {
        assert_eq!((RANK_PAYLOAD_MASK, RANK_MAX_BYTES), (0x7f, 5));
        // Six ranks of any size.
        let mut wide = FieldPath::EMPTY;
        for _ in 0..6 {
            wide.push(u32::MAX)?;
        }
        // A seventh such rank needs 5 more bytes, past the 31; the path is left unchanged.
        assert_eq!(wide.push(u32::MAX), Err(FieldPathFull));
        assert_eq!(wide.steps().collect::<Vec<_>>(), [u32::MAX; 6]);
        // The last byte still holds a rank under 128, and then nothing.
        wide.push(127)?;
        assert_eq!(wide.push(0), Err(FieldPathFull));
        assert_eq!(wide.steps().count(), 7);
        // Thirty-one ranks under 128.
        let mut small = FieldPath::EMPTY;
        for rank in 0..31 {
            small.push(rank * 4)?;
        }
        assert_eq!(small.push(1), Err(FieldPathFull));
        assert_eq!(small.steps().count(), 31);
        assert_eq!(FieldPathFull.code(), codes::FIELD_PATH_FULL);

        // Two equal paths built differently are equal, and hash alike.
        let mut direct = FieldPath::EMPTY;
        for rank in [2, 0, 5] {
            direct.push(rank)?;
        }
        let mut detour = FieldPath::EMPTY;
        for rank in [2, 0, 300, 70_000] {
            detour.push(rank)?;
        }
        assert_eq!(detour.pop(), Some(70_000));
        assert_eq!(detour.pop(), Some(300));
        detour.push(5)?;
        assert_eq!(detour, direct);
        assert_eq!(hash_of(&detour), hash_of(&direct));

        // Text in ranks.
        assert_eq!(direct.to_string(), "#2/0/5");
        assert_eq!(FieldPath::EMPTY.to_string(), "#");
        assert!(FieldPath::EMPTY.is_empty() && !direct.is_empty());
        let mut cut = direct;
        cut.mark_truncated();
        assert!(cut.is_truncated());
        assert_eq!(cut.to_string(), "#2/0/5/…");
        assert_ne!(cut, direct);
        assert_eq!(cut.pop(), Some(5));
        // The path left after a cut branch is held whole: equal to the same path built
        // without a cut.
        assert!(!cut.is_truncated());
        assert_eq!(cut, {
            let mut parent = direct;
            parent.pop();
            parent
        });
        let mut whole = FieldPath::EMPTY;
        assert_eq!(whole.pop(), None);
        assert_eq!(FieldPath::default(), FieldPath::EMPTY);
        assert_eq!(size_of::<FieldPath>(), 32);
        Ok(())
    }
}
