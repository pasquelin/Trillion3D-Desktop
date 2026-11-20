//! Every system but Linux: no huge page a program asks on a mapping (Apple systems and
//! Android offer none; Windows serves them through the allocator's large pages, asked by
//! what launches the process), and no advice to populate.

use memmap2::MmapMut;

use super::HugePageAdvice;

/// Why huge pages are not given to a direct buffer here.
#[cfg(target_os = "windows")]
const NO_HUGE_PAGES: &str = "on Windows, large pages are the global allocator's, asked by what launches the process; a direct buffer takes none";
/// Why huge pages are not given to a direct buffer here.
#[cfg(not(target_os = "windows"))]
const NO_HUGE_PAGES: &str = "this system gives no huge pages to a program";

/// No huge page to align on: the page will do.
pub(super) const fn huge_page_bytes() -> usize {
    1
}

/// Refused, with its reason.
pub(super) fn advise_huge_pages(_map: &MmapMut, _offset: usize, _bytes: usize) -> HugePageAdvice {
    HugePageAdvice::Unavailable {
        reason: NO_HUGE_PAGES,
    }
}

/// Nothing to advise: the pages are written by hand.
pub(super) fn advise_populate_write(_map: &MmapMut, _offset: usize, _bytes: usize) {}
