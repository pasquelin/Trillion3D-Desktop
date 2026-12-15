//! FNV-1a over 64 bits (Fowler, Noll and Vo): the short fingerprint of a content of the benches
//! and of the tooling, written here once. It names a content; it does not guard against a
//! forger. The engine has its own, in its lowest layer (`t3dd_base::Fnv`): no bench and not
//! the conformity tool depends on a crate of the engine.

/// Fixed (standard): the offset basis of FNV-1a on 64 bits, the fingerprint of nothing.
pub const FNV_OFFSET_BASIS: u64 = 0xCBF2_9CE4_8422_2325;
/// Fixed (standard): the prime of FNV-1a on 64 bits.
const FNV_PRIME: u64 = 0x0000_0100_0000_01B3;

/// The fingerprint `hash` carried on over `bytes`, one step per byte; from
/// [`FNV_OFFSET_BASIS`], the fingerprint of `bytes`. Computed at compile time as well.
pub const fn fnv1a(mut hash: u64, mut bytes: &[u8]) -> u64 {
    while let Some((&byte, rest)) = bytes.split_first() {
        hash = (hash ^ byte as u64).wrapping_mul(FNV_PRIME);
        bytes = rest;
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The published vectors of the algorithm: the empty text, `a` and `foobar`.
    #[test]
    fn the_published_vectors_are_given() {
        assert_eq!(fnv1a(FNV_OFFSET_BASIS, b""), 0xCBF2_9CE4_8422_2325);
        assert_eq!(fnv1a(FNV_OFFSET_BASIS, b"a"), 0xAF63_DC4C_8601_EC8C);
        assert_eq!(fnv1a(FNV_OFFSET_BASIS, b"foobar"), 0x8594_4171_F739_67E8);
        assert_eq!(
            fnv1a(fnv1a(FNV_OFFSET_BASIS, b"foo"), b"bar"),
            fnv1a(FNV_OFFSET_BASIS, b"foobar")
        );
    }
}
