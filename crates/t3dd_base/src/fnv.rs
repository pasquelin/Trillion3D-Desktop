//! FNV-1a over 64 bits (Fowler, Noll and Vo): the one FNV-1a of the engine, in its lowest
//! layer so that every crate reaches it. A short, stable fingerprint of a name or of a few
//! bytes, computed at compile time as well; it names a content, it does not guard against a
//! forger. What names a large content uses the content hash of `t3dd_collections`.

/// Fixed (standard): FNV-1a, 64 bits: the starting value (the offset basis of the published
/// algorithm).
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// Fixed (standard): FNV-1a, 64 bits: the multiplier (the prime of the published algorithm).
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
/// Fixed (format): the mark of the end of a text, so that two texts in a row never mix the
/// same bytes as one. The fingerprints recorded in the repository compare against it: it
/// never changes.
const END_OF_TEXT: u8 = 0;

/// The running hash: FNV-1a over 64 bits. What needs a short, stable fingerprint of a name
/// computed at compile time calls it, never a copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fnv(u64);

impl Fnv {
    /// The hash of nothing yet.
    #[must_use]
    pub const fn start() -> Self {
        Self(FNV_OFFSET_BASIS)
    }

    /// The hash so far.
    #[must_use]
    pub const fn value(self) -> u64 {
        self.0
    }

    /// The hash with `byte` mixed in.
    #[must_use]
    pub const fn byte(self, byte: u8) -> Self {
        Self((self.0 ^ byte as u64).wrapping_mul(FNV_PRIME))
    }

    /// The hash with the whole of `value` mixed in at once (a rank, a place), not byte by byte:
    /// one step for a key read every frame.
    #[must_use]
    pub const fn whole(self, value: u64) -> Self {
        Self((self.0 ^ value).wrapping_mul(FNV_PRIME))
    }

    /// The hash with `bytes` mixed in, one by one.
    #[must_use]
    pub const fn bytes(self, bytes: &[u8]) -> Self {
        let mut hash = self;
        let mut at = 0;
        while at < bytes.len() {
            hash = hash.byte(bytes[at]);
            at += 1;
        }
        hash
    }

    /// The hash with the bytes of `text` mixed in, then the mark of its end.
    #[must_use]
    pub const fn text(self, text: &str) -> Self {
        self.bytes(text.as_bytes()).byte(END_OF_TEXT)
    }

    /// The hash with the four bytes of `word` mixed in, least significant first.
    #[must_use]
    pub const fn word(self, word: u32) -> Self {
        self.bytes(&word.to_le_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::Fnv;

    /// The published test vectors of FNV-1a over 64 bits: the algorithm is the one named.
    #[test]
    fn fnv_matches_the_published_vectors() {
        assert_eq!(Fnv::start().value(), 0xcbf2_9ce4_8422_2325);
        assert_eq!(Fnv::start().byte(b'a').value(), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(Fnv::start().bytes(b"foobar").value(), 0x8594_4171_f739_67e8);
        // A whole value of one byte mixes as that byte; a text is its bytes and its end.
        assert_eq!(Fnv::start().whole(u64::from(b'a')), Fnv::start().byte(b'a'));
        assert_eq!(Fnv::start().text("a"), Fnv::start().bytes(b"a\0"));
        assert_eq!(Fnv::start().word(0x6261), Fnv::start().bytes(b"ab\0\0"));
    }
}
