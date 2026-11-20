//! The advice Linux takes on a direct buffer: huge pages, and populating for writing.
//! Designed, not measured: the CI runs it.

use memmap2::{Advice, MmapMut};

use super::HugePageAdvice;

/// The kernel file of the size of a transparent huge page.
const HUGE_PAGE_SIZE_FILE: &str = "/sys/kernel/mm/transparent_hugepage/hpage_pmd_size";

/// Why huge pages are refused when the kernel does not give their size: no size is
/// assumed, as it differs between processors and page sizes.
const SIZE_UNREADABLE: &str = "the kernel does not give the size of its huge pages";

/// The size of a transparent huge page, read from the kernel once, at the first buffer that
/// asks for huge pages: no buffer after it reads a file again. `None` when unreadable.
fn read_huge_page_bytes() -> Option<usize> {
    static READ_ONCE: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    *READ_ONCE.get_or_init(|| {
        std::fs::read_to_string(HUGE_PAGE_SIZE_FILE)
            .ok()
            .and_then(|text| huge_page_bytes_of(&text))
    })
}

/// The size the kernel's file gives: a power of two, else none.
fn huge_page_bytes_of(text: &str) -> Option<usize> {
    text.trim()
        .parse::<usize>()
        .ok()
        .filter(|bytes| bytes.is_power_of_two())
}

/// The alignment for huge pages: their size, or 1 (nothing to align) when the kernel does
/// not give it.
pub(super) fn huge_page_bytes() -> usize {
    read_huge_page_bytes().unwrap_or(1)
}

/// Advises huge pages on the values' range, and says what the kernel answered; refused with
/// its reason when the size of a huge page is unknown, as nothing was aligned on it.
pub(super) fn advise_huge_pages(map: &MmapMut, offset: usize, bytes: usize) -> HugePageAdvice {
    if read_huge_page_bytes().is_none() {
        return HugePageAdvice::Unavailable {
            reason: SIZE_UNREADABLE,
        };
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_huge_page_size_is_read_never_assumed() {
        assert_eq!(huge_page_bytes_of("2097152\n"), Some(2 << 20));
        assert_eq!(huge_page_bytes_of("33554432\n"), Some(32 << 20));
        assert_eq!(huge_page_bytes_of("536870912"), Some(512 << 20));
        for unreadable in ["", "0", "3000000", "two megabytes"] {
            assert_eq!(huge_page_bytes_of(unreadable), None, "{unreadable:?}");
        }
    }
}
