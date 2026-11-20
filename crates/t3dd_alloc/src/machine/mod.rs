//! What the machine is, read once at start: the page, the cache line, the physical memory
//! and the memory this process is allowed to use. Nothing is assumed: what cannot be read
//! takes the most cautious value, and the facts say so, with the reason.
//!
//! Each system reads through a library with a safe interface, or a kernel file read by the
//! standard library; the code of each system lives in its own module.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode};

use crate::cache::CACHE_ALIGNMENT_BYTES;
use crate::codes;

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
#[path = "apple.rs"]
mod system;

#[cfg(any(target_os = "linux", target_os = "android"))]
#[path = "linux.rs"]
mod system;

#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod system;

#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos",
    target_os = "linux",
    target_os = "android",
    target_os = "windows"
)))]
#[path = "elsewhere.rs"]
mod system;

#[cfg(any(target_os = "linux", target_os = "android", target_os = "windows"))]
mod common_reads;

#[cfg(any(target_os = "linux", target_os = "android", test))]
pub(crate) mod psi;

#[cfg(all(
    target_arch = "x86_64",
    any(target_os = "linux", target_os = "android", target_os = "windows")
))]
mod x86;

pub(crate) use system::PressureProbe;

/// What one reading of a probe gives: the pressure, and the allowed memory with how it is
/// known, from one reading of the system (under Linux, one reading of the control group).
pub(crate) struct ProbeReading {
    pub(crate) pressure: crate::pressure::PressureReading,
    pub(crate) allowed_bytes: u64,
    pub(crate) allowed_origin: FactOrigin,
}

/// The page assumed when the page cannot be read: 4 KiB, the smallest page of the systems
/// the engine runs on, so that a rounding to it never wastes a page.
pub const FALLBACK_PAGE_BYTES: u32 = 4096;

/// The physical memory assumed when it cannot be read: 2 GiB, the small end of the smallest
/// machines the engine is designed for, so that no rule "per GiB" overcommits.
pub const FALLBACK_TOTAL_BYTES: u64 = 2 * crate::rules::GIB;

/// How the engine knows a fact of the machine.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FactOrigin {
    /// Read on the machine.
    Read,
    /// Not read: the most cautious value is taken, for this reason.
    Fallback {
        /// Why the fact was not read.
        reason: &'static str,
    },
    /// Given (a test, a fact set by hand).
    Given,
}

/// How each fact of the memory was known.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FactOrigins {
    /// The page.
    pub page: FactOrigin,
    /// The cache line.
    pub cache_line: FactOrigin,
    /// The physical memory.
    pub total: FactOrigin,
    /// The allowed memory.
    pub allowed: FactOrigin,
}

/// The facts of the machine's memory, read once at start and passed to whoever needs them
/// (the topology of the scheduler reads the line and the page from here, not again).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MachineMemoryFacts {
    /// `memory.page_bytes`.
    pub page_bytes: u32,
    /// `memory.cache_line_bytes`.
    pub cache_line_bytes: u32,
    /// `memory.total_bytes`: the physical memory.
    pub total_bytes: u64,
    /// `memory.allowed_bytes`: the smaller of the physical memory and the limit set on the
    /// process (a control group under Linux).
    pub allowed_bytes: u64,
    /// How each was known.
    pub how_read: FactOrigins,
}

impl MachineMemoryFacts {
    /// Facts given whole: every origin is `Given`.
    pub const fn given(
        page_bytes: u32,
        cache_line_bytes: u32,
        total_bytes: u64,
        allowed_bytes: u64,
    ) -> Self {
        Self {
            page_bytes,
            cache_line_bytes,
            total_bytes,
            allowed_bytes,
            how_read: FactOrigins {
                page: FactOrigin::Given,
                cache_line: FactOrigin::Given,
                total: FactOrigin::Given,
                allowed: FactOrigin::Given,
            },
        }
    }

    /// `memory.cache_line_larger` when the line read is larger than the alignment compiled
    /// for the target: logged at start, and said by `memory.status`.
    pub const fn cache_line_warning(&self) -> Option<CacheLineLarger> {
        if self.cache_line_bytes > CACHE_ALIGNMENT_BYTES {
            Some(CacheLineLarger {
                read_bytes: self.cache_line_bytes,
                aligned_bytes: CACHE_ALIGNMENT_BYTES,
            })
        } else {
            None
        }
    }
}

/// Reads the facts of the machine's memory. Once, at start, off the frame: the readings
/// allocate a little.
pub fn read_machine_memory_facts() -> MachineMemoryFacts {
    let (page_bytes, page) = fact_or(
        system::read_page_bytes().and_then(power_of_two),
        FALLBACK_PAGE_BYTES,
    );
    let (cache_line_bytes, cache_line) = fact_or(
        system::read_cache_line_bytes().and_then(power_of_two),
        CACHE_ALIGNMENT_BYTES,
    );
    let (total_bytes, total) = fact_or(system::read_total_bytes(), FALLBACK_TOTAL_BYTES);
    let (allowed_bytes, allowed) = system::read_allowed_bytes(total_bytes);
    MachineMemoryFacts {
        page_bytes,
        cache_line_bytes,
        total_bytes,
        allowed_bytes,
        how_read: FactOrigins {
            page,
            cache_line,
            total,
            allowed,
        },
    }
}

/// Reads the memory the process is allowed to use again: a container limit may change
/// while the engine runs. At the pressure interval, on the service thread (the pressure
/// watcher does it with each reading).
pub fn read_memory_allowance() -> u64 {
    let (total_bytes, _) = fact_or(system::read_total_bytes(), FALLBACK_TOTAL_BYTES);
    system::read_allowed_bytes(total_bytes).0
}

/// A page or a line that is not a power of two (zero included) is no reading: every one
/// known is, and the roundings and alignments rely on it.
fn power_of_two(bytes: u32) -> Result<u32, &'static str> {
    if bytes.is_power_of_two() {
        Ok(bytes)
    } else {
        Err("the system gives a size that is not a power of two")
    }
}

/// A reading, or the fallback and the reason it was taken.
fn fact_or<T: Copy>(reading: Result<T, &'static str>, fallback: T) -> (T, FactOrigin) {
    match reading {
        Ok(value) => (value, FactOrigin::Read),
        Err(reason) => (fallback, FactOrigin::Fallback { reason }),
    }
}

/// `memory.cache_line_larger`: the line read exceeds the alignment of `CacheAligned`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CacheLineLarger {
    /// The line read on the machine.
    pub read_bytes: u32,
    /// The alignment compiled for the target.
    pub aligned_bytes: u32,
}

impl HasErrorCode for CacheLineLarger {
    fn code(&self) -> ErrorCode {
        codes::CACHE_LINE_LARGER
    }
}

impl fmt::Display for CacheLineLarger {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the cache line of this machine is {} bytes, larger than the {} bytes shared values are aligned on: the engine stays correct, false sharing may come back",
            self.read_bytes, self.aligned_bytes
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fact_is_read_or_says_why_not() {
        let facts = read_machine_memory_facts();
        for origin in [
            facts.how_read.page,
            facts.how_read.cache_line,
            facts.how_read.total,
            facts.how_read.allowed,
        ] {
            match origin {
                FactOrigin::Read | FactOrigin::Given => {}
                FactOrigin::Fallback { reason } => assert!(!reason.is_empty()),
            }
        }
        assert!(facts.page_bytes.is_power_of_two(), "{facts:?}");
        assert!(facts.cache_line_bytes.is_power_of_two(), "{facts:?}");
        assert!(facts.total_bytes > 0);
        assert!(
            facts.allowed_bytes > 0 && facts.allowed_bytes <= facts.total_bytes,
            "{facts:?}"
        );
        let again = read_memory_allowance();
        assert!(again > 0 && again <= facts.total_bytes);
    }

    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "linux",
        target_os = "android",
        target_os = "windows"
    ))]
    #[test]
    fn page_and_memory_are_read_on_the_systems_of_the_ci() {
        let facts = read_machine_memory_facts();
        assert_eq!(facts.how_read.page, FactOrigin::Read, "{facts:?}");
        assert_eq!(facts.how_read.total, FactOrigin::Read, "{facts:?}");
    }

    #[test]
    fn a_size_that_is_not_a_power_of_two_is_no_reading() {
        for bad in [0_u32, 3, 100, 4097] {
            let (taken, origin) = fact_or(Ok(bad).and_then(power_of_two), FALLBACK_PAGE_BYTES);
            assert_eq!(taken, FALLBACK_PAGE_BYTES, "{bad}");
            assert!(
                matches!(origin, FactOrigin::Fallback { reason } if !reason.is_empty()),
                "{bad}"
            );
        }
        assert_eq!(
            fact_or(Ok(16_384).and_then(power_of_two), FALLBACK_PAGE_BYTES),
            (16_384, FactOrigin::Read)
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_says_the_allowed_memory_is_read() {
        assert_eq!(
            read_machine_memory_facts().how_read.allowed,
            FactOrigin::Read
        );
    }

    #[test]
    fn a_line_of_256_bytes_is_reported() {
        let wide = MachineMemoryFacts::given(4096, 256, 1 << 31, 1 << 31);
        let warning = wide.cache_line_warning();
        assert_eq!(
            warning,
            Some(CacheLineLarger {
                read_bytes: 256,
                aligned_bytes: CACHE_ALIGNMENT_BYTES
            })
        );
        assert!(warning.is_some_and(|w| w.code() == codes::CACHE_LINE_LARGER));
        assert_eq!(
            MachineMemoryFacts::given(4096, 64, 1 << 31, 1 << 31).cache_line_warning(),
            None
        );
        assert_eq!(
            MachineMemoryFacts::given(4096, 128, 1 << 31, 1 << 31).cache_line_warning(),
            None
        );
    }
}
