//! Every system but Linux: no huge page a program asks on a mapping. Windows serves them
//! through mimalloc's large pages, asked by what launches the process, and only then; Apple
//! systems and Android offer none to a program. No advice to populate either.

use memmap2::MmapMut;

use super::HugePageAdvice;
use crate::allocator::InstalledAllocator;

/// No huge page to align on: the system's page will do.
pub(super) const fn huge_page_bytes() -> usize {
    1
}

/// Windows: served by mimalloc when it runs and its large pages are asked, not an error;
/// else refused with the reason. The variable is read once, at the first buffer that asks
/// for huge pages, as mimalloc reads it once, as it loads.
#[cfg(target_os = "windows")]
pub(super) fn advise_huge_pages(
    _map: &MmapMut,
    _offset: usize,
    _bytes: usize,
    allocator: InstalledAllocator,
) -> HugePageAdvice {
    static READ_ONCE: std::sync::OnceLock<Option<i64>> = std::sync::OnceLock::new();
    let large_pages = *READ_ONCE.get_or_init(|| {
        crate::allocator::mimalloc_option_set(&crate::allocator::LARGE_PAGES_VARIABLES)
    });
    super::huge_pages_of_the_allocator(allocator, large_pages)
}

/// Elsewhere: refused, with its reason (`memory.huge_pages_unavailable`).
#[cfg(not(target_os = "windows"))]
pub(super) fn advise_huge_pages(
    _map: &MmapMut,
    _offset: usize,
    _bytes: usize,
    _allocator: InstalledAllocator,
) -> HugePageAdvice {
    HugePageAdvice::Unavailable {
        reason: "this system gives no huge pages to a program",
    }
}

/// Nothing to advise: the pages are written by hand.
pub(super) fn advise_populate_write(_map: &MmapMut, _offset: usize, _bytes: usize) {}
