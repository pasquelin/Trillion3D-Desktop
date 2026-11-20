//! The advice Linux takes on a direct buffer: huge pages, and populating for writing.
//! Designed, not measured: the CI runs it.

use memmap2::{Advice, MmapMut};

use super::HugePageAdvice;
use crate::allocator::InstalledAllocator;

/// The kernel file of the size of a transparent huge page.
const HUGE_PAGE_SIZE_FILE: &str = "/sys/kernel/mm/transparent_hugepage/hpage_pmd_size";

/// The huge page assumed when the kernel does not say: 2 MiB, the size on x86-64 and on
/// ARM with 4 KiB pages.
const FALLBACK_HUGE_PAGE_BYTES: usize = 2 << 20;

/// The size of a transparent huge page, read from the kernel once, at the first buffer that
/// asks for huge pages: no buffer after it reads a file again.
pub(super) fn huge_page_bytes() -> usize {
    static READ_ONCE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *READ_ONCE.get_or_init(|| {
        std::fs::read_to_string(HUGE_PAGE_SIZE_FILE)
            .ok()
            .and_then(|text| text.trim().parse::<usize>().ok())
            .filter(|bytes| bytes.is_power_of_two())
            .unwrap_or(FALLBACK_HUGE_PAGE_BYTES)
    })
}

/// Advises huge pages on the values' range, and says what the kernel answered.
pub(super) fn advise_huge_pages(
    map: &MmapMut,
    offset: usize,
    bytes: usize,
    _allocator: InstalledAllocator,
) -> HugePageAdvice {
    match map.advise_range(Advice::HugePage, offset, bytes) {
        Ok(()) => HugePageAdvice::Accepted,
        Err(error) => HugePageAdvice::Refused { kind: error.kind() },
    }
}

/// Advises the kernel to populate the range for writing (kernels 5.14 and later); an
/// older kernel refuses, and the pages are written by hand all the same.
pub(super) fn advise_populate_write(map: &MmapMut, offset: usize, bytes: usize) {
    let _refused_by_an_older_kernel = map.advise_range(Advice::PopulateWrite, offset, bytes);
}
