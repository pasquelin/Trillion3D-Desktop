//! The content hash: 256 bits of BLAKE3, the same on every machine, computed in pieces
//! without allocating. It names a content (the catalogue of the commands, a scene, an
//! asset) and derives an identity from a chain of identifiers. Changing the algorithm would
//! change every hash already written: that is a change of format, with its version.

use core::fmt;

use t3dd_base::{BaseError, DECIMAL_BASE};

/// Fixed (format): bytes of a content hash, the output of BLAKE3, 32.
pub const CONTENT_HASH_BYTES: usize = blake3::OUT_LEN;

/// Fixed (format): bytes of the text form of a content hash, two lowercase hexadecimal
/// digits per byte.
pub const CONTENT_HASH_TEXT_BYTES: usize = 2 * CONTENT_HASH_BYTES;

/// The text form a content hash is read from, as an error message says it.
const CONTENT_HASH_TEXT_FORM: &str = "a content hash: 64 lowercase hexadecimal digits";

/// Fixed (math): the sixteen hexadecimal digits, by value.
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// Fixed (math): the hexadecimal digits of one byte, the high one then the low one.
const HEX_DIGITS_PER_BYTE: usize = 2;

/// The hash of a content.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ContentHash(pub [u8; CONTENT_HASH_BYTES]);

impl ContentHash {
    /// The hash of `bytes`, in one piece.
    pub fn of(bytes: &[u8]) -> Self {
        let mut hasher = ContentHasher::new();
        hasher.update(bytes);
        hasher.finish()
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
        for ([high, low], byte) in out
            .as_chunks_mut::<HEX_DIGITS_PER_BYTE>()
            .0
            .iter_mut()
            .zip(self.0)
        {
            *high = HEX_DIGITS[usize::from(byte >> 4)];
            *low = HEX_DIGITS[usize::from(byte & 0x0f)];
        }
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
            let high = hex_value(high).ok_or(invalid)?;
            let low = hex_value(low).ok_or(invalid)?;
            *byte = (high << 4) | low;
        }
        Ok(Self(bytes))
    }
}

/// The value of a lowercase hexadecimal digit: the letters come after the ten decimal
/// digits.
const fn hex_value(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + DECIMAL_BASE),
        _ => None,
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

    use super::{CONTENT_HASH_TEXT_BYTES, ContentHash, ContentHasher};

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
}
