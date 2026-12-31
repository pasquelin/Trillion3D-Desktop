//! Alignment on the cache line, fixed at compile time and checked at start.

use core::ops::{Deref, DerefMut};

/// Fixed (structure): the alignment of `CacheAligned`, in bytes, compiled into the types of
/// the engine. A type's alignment is fixed at compile time, so it cannot follow the line
/// read at start, and it is never published as a fact. 128 on `aarch64`, the largest cache
/// line known there; on `x86_64`, two lines of 64 bytes, which the prefetcher of recent x86
/// cores loads by pairs; on any other target, the largest line known, 128. Too large an
/// alignment costs room, never correctness. A line read at start is compared to it
/// (`MachineMemoryFacts::cache_line_warning`).
pub const CACHE_ALIGNMENT_BYTES: u32 = 128;

/// A value alone on its cache line (and its neighbour on x86): shared counters and states
/// that several threads write, so that one thread's writes never evict another's line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(align(128))]
pub struct CacheAligned<T>(pub T);

// The attribute above cannot name the constant: the two must agree.
const _: () = assert!(
    core::mem::align_of::<CacheAligned<u8>>() as u64 == CACHE_ALIGNMENT_BYTES as u64,
    "the alignment of CacheAligned is CACHE_ALIGNMENT_BYTES"
);

impl<T> Deref for CacheAligned<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> DerefMut for CacheAligned<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

#[cfg(test)]
mod tests {
    use super::{CACHE_ALIGNMENT_BYTES, CacheAligned};

    #[test]
    fn two_values_never_share_a_line() {
        let pair = [CacheAligned(1_u64), CacheAligned(2_u64)];
        let first = core::ptr::from_ref(&pair[0]).addr();
        let second = core::ptr::from_ref(&pair[1]).addr();
        let distance = second - first;
        assert!(u64::try_from(distance).is_ok_and(|d| d >= u64::from(CACHE_ALIGNMENT_BYTES)));
        assert_eq!(*pair[1], 2);
    }
}
