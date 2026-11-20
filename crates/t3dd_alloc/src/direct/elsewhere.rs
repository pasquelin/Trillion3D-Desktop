//! Every system but Linux: no huge page a program asks on a mapping. Windows serves them
//! through the global allocator's large pages, asked by what launches the process; Apple
//! systems and Android offer none to a program. No advice to populate either.

use memmap2::MmapMut;

use super::HugePageAdvice;

/// No huge page to align on: the system's page will do.
pub(super) const fn huge_page_bytes() -> usize {
    1
}

/// Windows: served by the allocator, not an error.
#[cfg(target_os = "windows")]
pub(super) fn advise_huge_pages(_map: &MmapMut, _offset: usize, _bytes: usize) -> HugePageAdvice {
    HugePageAdvice::ServedByAllocator
}

/// Elsewhere: refused, with its reason (`memory.huge_pages_unavailable`).
#[cfg(not(target_os = "windows"))]
pub(super) fn advise_huge_pages(_map: &MmapMut, _offset: usize, _bytes: usize) -> HugePageAdvice {
    HugePageAdvice::Unavailable {
        reason: "this system gives no huge pages to a program",
    }
}

/// Nothing to advise: the pages are written by hand.
pub(super) fn advise_populate_write(_map: &MmapMut, _offset: usize, _bytes: usize) {}
