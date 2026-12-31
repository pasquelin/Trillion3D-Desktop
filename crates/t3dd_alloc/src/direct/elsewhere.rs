//! Every system but Linux: no huge page a program asks on a mapping. Windows serves them
//! through mimalloc's large pages, asked by what launches the process: to the allocator's
//! memory only, never to a mapping made outside it; Apple systems and Android offer none to
//! a program. No advice to populate either.

use memmap2::MmapMut;

use super::HugePageAdvice;

/// No huge page to align on: the system's page will do.
pub(super) const fn huge_page_bytes() -> usize {
    1
}

/// Why huge pages are refused on a direct buffer here.
#[cfg(target_os = "windows")]
const NO_HUGE_PAGES: &str = "mapped outside the allocator: on this system, huge pages come only from mimalloc's large pages, which serve its own memory";
/// Why huge pages are refused on a direct buffer here.
#[cfg(not(target_os = "windows"))]
const NO_HUGE_PAGES: &str = "this system gives no huge pages to a program";

/// Refused, with its reason (`memory.huge_pages_unavailable`).
pub(super) fn advise_huge_pages(_map: &MmapMut, _offset: usize, _bytes: usize) -> HugePageAdvice {
    HugePageAdvice::Unavailable {
        reason: NO_HUGE_PAGES,
    }
}

/// Nothing to advise: the pages are written by hand.
pub(super) fn advise_populate_write(_map: &MmapMut, _offset: usize, _bytes: usize) {}
