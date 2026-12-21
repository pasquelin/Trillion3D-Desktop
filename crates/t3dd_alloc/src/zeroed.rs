//! Arrays of atomics, and of plain words, made at zero by the allocator (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
//! `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 1 and 98): the memory is asked of the installed allocator already zeroed
//! (`alloc_zeroed`), never written by the engine, so that a large table whose cases start at zero
//! costs nothing that follows its capacity at its making, when the allocator serves fresh memory
//! from the system without writing it. Whether it writes it depends on the allocator and the size:
//! mimalloc version 3 does not for a page fresh from the system, and does for one it takes back
//! before its purge; the allocator of the system writes a block of middle size at every request,
//! fresh or taken back (measured on macOS, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`; the other systems
//! not measured). Pages never written at any size are those of a `DirectBuffer`.

use core::mem::size_of;
use core::sync::atomic::{AtomicU32, AtomicU64};

/// The memory an array of atomics at zero asked, which the allocator refused, or whose size does
/// not fit a layout: the bytes asked, saturated at `u64::MAX`. The caller says it by a code of its
/// own domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZeroedRefused {
    /// The bytes asked.
    pub bytes: u64,
}

impl ZeroedRefused {
    /// The refusal of `len` cases of `case_bytes` each.
    fn of(len: usize, case_bytes: usize) -> Self {
        let bytes = u64::try_from(len)
            .unwrap_or(u64::MAX)
            .saturating_mul(u64::try_from(case_bytes).unwrap_or(u64::MAX));
        Self { bytes }
    }
}

/// `len` atomics of 64 bits, each at zero, the memory asked zeroed of the allocator; an empty
/// slice, without an allocation, for a `len` of 0.
///
/// # Errors
///
/// [`ZeroedRefused`] when the allocator refuses the memory, or when its size does not fit a layout
/// (beyond `isize::MAX` bytes); never a panic.
pub fn zeroed_atomics_u64(len: usize) -> Result<Box<[AtomicU64]>, ZeroedRefused> {
    zeroed_slice(len)
}

/// `len` atomics of 32 bits, each at zero, the memory asked zeroed of the allocator; an empty
/// slice, without an allocation, for a `len` of 0.
///
/// # Errors
///
/// [`ZeroedRefused`] when the allocator refuses the memory, or when its size does not fit a layout
/// (beyond `isize::MAX` bytes); never a panic.
pub fn zeroed_atomics_u32(len: usize) -> Result<Box<[AtomicU32]>, ZeroedRefused> {
    zeroed_slice(len)
}

/// `len` words of 64 bits, each at zero, the memory asked zeroed of the allocator; an empty
/// slice, without an allocation, for a `len` of 0. For an array its owner alone writes, through
/// `&mut`: no atomic is needed to share it.
///
/// # Errors
///
/// [`ZeroedRefused`] when the allocator refuses the memory, or when its size does not fit a layout
/// (beyond `isize::MAX` bytes); never a panic.
pub fn zeroed_u64(len: usize) -> Result<Box<[u64]>, ZeroedRefused> {
    zeroed_slice(len)
}

/// `len` words of 32 bits, each at zero, as [`zeroed_u64`] makes its words: for an array its owner
/// alone writes, half the room where 32 bits hold a case.
///
/// # Errors
///
/// [`ZeroedRefused`] when the allocator refuses the memory, or when its size does not fit a layout
/// (beyond `isize::MAX` bytes); never a panic.
pub fn zeroed_u32(len: usize) -> Result<Box<[u32]>, ZeroedRefused> {
    zeroed_slice(len)
}

/// The one making of the arrays at zero: `len` cases of `T`, the memory asked zeroed of the
/// allocator (`alloc_zeroed`), never written here.
fn zeroed_slice<T: bytemuck::Zeroable>(len: usize) -> Result<Box<[T]>, ZeroedRefused> {
    bytemuck::try_zeroed_slice_box(len).map_err(|()| ZeroedRefused::of(len, size_of::<T>()))
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::Ordering;

    use super::{ZeroedRefused, zeroed_atomics_u32, zeroed_atomics_u64, zeroed_u32, zeroed_u64};

    /// Fixed (test): the cases of each array read.
    const CASES: usize = 1_048_576;

    #[test]
    fn zeroed_atomics_read_zero() {
        let wide = zeroed_atomics_u64(CASES).unwrap_or_else(|refused| panic!("{refused:?}"));
        assert_eq!(wide.len(), CASES);
        assert!(wide.iter().all(|case| case.load(Ordering::Relaxed) == 0));
        let narrow = zeroed_atomics_u32(CASES).unwrap_or_else(|refused| panic!("{refused:?}"));
        assert_eq!(narrow.len(), CASES);
        assert!(narrow.iter().all(|case| case.load(Ordering::Relaxed) == 0));
        let plain = zeroed_u64(CASES).unwrap_or_else(|refused| panic!("{refused:?}"));
        assert_eq!(plain.len(), CASES);
        assert!(plain.iter().all(|case| *case == 0));
        let plain_narrow = zeroed_u32(CASES).unwrap_or_else(|refused| panic!("{refused:?}"));
        assert_eq!(plain_narrow.len(), CASES);
        assert!(plain_narrow.iter().all(|case| *case == 0));
        assert_eq!(zeroed_atomics_u64(0).map(|empty| empty.len()), Ok(0));
        assert_eq!(zeroed_u64(0).map(|empty| empty.len()), Ok(0));
        assert_eq!(zeroed_u32(0).map(|empty| empty.len()), Ok(0));
        assert_eq!(zeroed_atomics_u32(0).map(|empty| empty.len()), Ok(0));
        // Beyond `isize::MAX` bytes: no layout, a refusal, never a panic.
        let beyond = usize::MAX / 4;
        assert_eq!(
            zeroed_atomics_u64(beyond).err(),
            Some(ZeroedRefused { bytes: u64::MAX })
        );
        assert_eq!(
            zeroed_u64(beyond).err(),
            Some(ZeroedRefused { bytes: u64::MAX })
        );
        let narrow_bytes = u64::try_from(beyond).unwrap_or(u64::MAX).saturating_mul(4);
        assert_eq!(
            zeroed_atomics_u32(beyond).err(),
            Some(ZeroedRefused {
                bytes: narrow_bytes
            })
        );
        assert_eq!(
            zeroed_u32(beyond).err(),
            Some(ZeroedRefused {
                bytes: narrow_bytes
            })
        );
    }
}
