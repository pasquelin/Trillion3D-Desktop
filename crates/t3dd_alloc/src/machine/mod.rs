//! What the machine is, read once at start: the page, the cache line, the physical memory
//! and the memory this process is allowed to use. Nothing is assumed: a page that cannot be
//! read takes the most cautious value; a cache line that cannot be read is absent; a
//! physical memory that cannot be read is absent, and the rules take the setting
//! `memory.unread_total_bytes` in its place. The facts say so, with the reason.
//!
//! Each system reads through a library with a safe interface, or a kernel file read by the
//! standard library; the code of each system lives in its own module.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode};

use crate::cache::CACHE_ALIGNMENT_BYTES;
use crate::codes;
use crate::pressure::PressureThresholds;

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
mod group_memory;
#[cfg(any(target_os = "linux", target_os = "android", test))]
pub(crate) mod psi;

#[cfg(all(
    target_arch = "x86_64",
    any(target_os = "linux", target_os = "android", target_os = "windows")
))]
mod x86;

pub(crate) use system::PressureProbe;
#[cfg(all(
    any(
        target_os = "macos",
        target_os = "ios",
        target_os = "tvos",
        target_os = "visionos"
    ),
    any(test, all(feature = "test-support", debug_assertions))
))]
pub use system::{kernel_pressure_now, signal_pressure_now};

/// What one reading of a probe gives: the pressure, and the allowed memory with how it is
/// known, from one reading of the system (under Linux, one reading of the control group).
pub(crate) struct ProbeReading {
    pub(crate) pressure: crate::pressure::PressureReading,
    pub(crate) allowed_bytes: u64,
    /// As each system's `read_system` gives it, the system's own origin; every caller
    /// reads through `PressureProbe::read`, the one reading of a probe, which says it by
    /// the rule of `allowance_origin`.
    pub(crate) allowed_origin: FactOrigin,
}

/// Fixed (standard): the page assumed when the page cannot be read, 4 KiB, the smallest page
/// of the systems the engine runs on, so that a rounding to it never wastes a page.
pub const FALLBACK_PAGE_BYTES: u32 = 4096;

/// How the engine knows a fact of the machine.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FactOrigin {
    /// Read on the machine.
    Read,
    /// Not read, for this reason: the most cautious value is taken (the page), or the fact
    /// is absent (the cache line, the physical memory).
    Fallback {
        /// Why the fact was not read.
        reason: &'static str,
    },
    /// No reading exists: the system gives a program none that safe code can make, or the engine
    /// has none for this system. Not a failure: nothing was tried. The value is the one a
    /// `Fallback` takes.
    NoReading {
        /// Why there is none.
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
    /// The cache line: `Fallback` when it is absent.
    pub cache_line: FactOrigin,
    /// The physical memory: `Fallback` when it is absent.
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
    /// `cpu.cache_line_bytes`: the cache line; `None`, the fact is absent (its reason in
    /// `how_read.cache_line`). The alignment compiled for the types,
    /// `CACHE_ALIGNMENT_BYTES`, never stands in for it.
    pub cache_line_bytes: Option<u32>,
    /// `memory.total_bytes`: the physical memory; `None`, the fact is absent (its reason in
    /// `how_read.total`), and the rules take `memory.unread_total_bytes` in its place.
    pub total_bytes: Option<u64>,
    /// `memory.allowed_bytes`: the smaller of the physical memory (or, when it is absent,
    /// `memory.unread_total_bytes`) and the limit set on the process (a control group under
    /// Linux).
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
            cache_line_bytes: Some(cache_line_bytes),
            total_bytes: Some(total_bytes),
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
    /// for the target: logged at start, and said by `memory.status`. Never for a line that
    /// was not read.
    pub const fn cache_line_warning(&self) -> Option<CacheLineLarger> {
        match self.cache_line_bytes {
            Some(read_bytes) if read_bytes > CACHE_ALIGNMENT_BYTES => Some(CacheLineLarger {
                read_bytes,
                aligned_bytes: CACHE_ALIGNMENT_BYTES,
            }),
            _ => None,
        }
    }
}

/// Reads the facts of the machine's memory. Once, at start, off the frame: the readings
/// allocate a little. `unread_total_bytes` is the value of `memory.unread_total_bytes`,
/// which the allowed memory is read against when the physical memory is absent.
pub fn read_machine_memory_facts(unread_total_bytes: u64) -> MachineMemoryFacts {
    let (page_bytes, page) = fact_or(
        system::read_page_bytes().and_then(power_of_two),
        FALLBACK_PAGE_BYTES,
    );
    let (cache_line_bytes, cache_line) = cache_line_fact(system::read_cache_line_bytes());
    let (total_bytes, total) = fact_or_absent(system::read_total_bytes());
    let (allowed_bytes, allowed) = allowed_against(total_bytes, unread_total_bytes);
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
/// watcher does it with each reading). `unread_total_bytes`: as for
/// `read_machine_memory_facts`.
pub fn read_memory_allowance(unread_total_bytes: u64) -> u64 {
    allowed_against(system::read_total_bytes().ok(), unread_total_bytes).0
}

/// The allowed memory read against the physical memory `total_bytes`, or against
/// `unread_total_bytes` (`memory.unread_total_bytes`) when the physical memory is absent,
/// and how it is known (`allowance_origin`).
fn allowed_against(total_bytes: Option<u64>, unread_total_bytes: u64) -> (u64, FactOrigin) {
    let (allowed_bytes, origin) =
        system::read_allowed_bytes(total_bytes.unwrap_or(unread_total_bytes));
    (
        allowed_bytes,
        allowance_origin(total_bytes, unread_total_bytes, allowed_bytes, origin),
    )
}

impl PressureProbe {
    /// The pressure and the allowed memory now, read against the physical memory
    /// `total_bytes` or, when it is absent, against `unread_total_bytes`
    /// (`memory.unread_total_bytes`): the reading of the system, its allowed memory said as
    /// `allowance_origin` says. The one reading of a probe: no caller sees the origin the
    /// system gives before that rule. On the service thread, at the pressure interval; what
    /// it allocates is the system's reading: nothing on the Apple systems at the normal level
    /// (the signal's level), two allocations there under pressure (the key read again), and
    /// the readings of the libraries and of the kernel files elsewhere.
    pub(crate) fn read(
        &mut self,
        thresholds: &PressureThresholds,
        total_bytes: Option<u64>,
        unread_total_bytes: u64,
    ) -> ProbeReading {
        let reading = self.read_system(thresholds, total_bytes.unwrap_or(unread_total_bytes));
        ProbeReading {
            allowed_origin: allowance_origin(
                total_bytes,
                unread_total_bytes,
                reading.allowed_bytes,
                reading.allowed_origin,
            ),
            ..reading
        }
    }
}

/// Why the allowed memory is not read when the physical memory is absent and no limit under
/// `memory.unread_total_bytes` was read: the setting stands for it.
pub(crate) const UNREAD_TOTAL_TAKEN: &str = t3dd_base::joined_text!(
    "the physical memory is absent: the setting `",
    crate::settings::names::MEMORY_UNREAD_TOTAL_BYTES,
    "` is taken"
);

/// How the allowed memory `allowed_bytes` is known, read against the physical memory
/// `total_bytes` or, when it is absent, against `unread_total_bytes`: not read, with its
/// reason, when the physical memory is absent and the limit read is not under the setting
/// (the value is then the setting's, never a reading); else `origin`, as the system gave it. A
/// physical memory the system has no reading for is no failure: `NoReading` stays so.
fn allowance_origin(
    total_bytes: Option<u64>,
    unread_total_bytes: u64,
    allowed_bytes: u64,
    origin: FactOrigin,
) -> FactOrigin {
    match total_bytes {
        None if allowed_bytes >= unread_total_bytes => {
            let reason = UNREAD_TOTAL_TAKEN;
            match origin {
                FactOrigin::NoReading { .. } if !system::READS_TOTAL => {
                    FactOrigin::NoReading { reason }
                }
                _ => FactOrigin::Fallback { reason },
            }
        }
        _ => origin,
    }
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
    let (value, origin) = fact_or_absent(reading);
    (value.unwrap_or(fallback), origin)
}

/// The cache line from its reading: a power of two, or absent with the reason; never the
/// alignment compiled for the types in its place.
fn cache_line_fact(reading: Result<u32, &'static str>) -> (Option<u32>, FactOrigin) {
    fact_or_absent(reading.and_then(power_of_two))
}

/// A reading, or an absent fact and the reason.
fn fact_or_absent<T: Copy>(reading: Result<T, &'static str>) -> (Option<T>, FactOrigin) {
    match reading {
        Ok(value) => (Some(value), FactOrigin::Read),
        Err(reason) => (None, FactOrigin::Fallback { reason }),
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

    use crate::settings::DEFAULT_UNREAD_TOTAL_BYTES;
    use t3dd_base::GIB;

    #[test]
    fn every_fact_is_read_or_says_why_not() {
        let facts = read_machine_memory_facts(DEFAULT_UNREAD_TOTAL_BYTES);
        for origin in [
            facts.how_read.page,
            facts.how_read.cache_line,
            facts.how_read.total,
            facts.how_read.allowed,
        ] {
            match origin {
                FactOrigin::Read | FactOrigin::Given => {}
                FactOrigin::Fallback { reason } | FactOrigin::NoReading { reason } => {
                    assert!(!reason.is_empty());
                }
            }
        }
        assert!(facts.page_bytes.is_power_of_two(), "{facts:?}");
        // The cache line is read, or absent and said so.
        assert_eq!(
            facts.cache_line_bytes.is_some(),
            facts.how_read.cache_line == FactOrigin::Read,
            "{facts:?}"
        );
        assert!(
            facts
                .cache_line_bytes
                .is_none_or(|line| line.is_power_of_two()),
            "{facts:?}"
        );
        // The physical memory is read, or absent and said so.
        assert_eq!(
            facts.total_bytes.is_some(),
            facts.how_read.total == FactOrigin::Read,
            "{facts:?}"
        );
        let total = facts.total_bytes.unwrap_or(DEFAULT_UNREAD_TOTAL_BYTES);
        assert!(total > 0);
        assert!(
            facts.allowed_bytes > 0 && facts.allowed_bytes <= total,
            "{facts:?}"
        );
        let again = read_memory_allowance(DEFAULT_UNREAD_TOTAL_BYTES);
        assert!(again > 0 && again <= total);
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
        let facts = read_machine_memory_facts(DEFAULT_UNREAD_TOTAL_BYTES);
        assert_eq!(facts.how_read.page, FactOrigin::Read, "{facts:?}");
        assert_eq!(facts.how_read.total, FactOrigin::Read, "{facts:?}");
        assert!(
            facts.total_bytes.is_some_and(|total| total > 0),
            "{facts:?}"
        );
    }

    #[test]
    fn an_unread_physical_memory_is_absent_and_its_setting_stands_for_it() {
        let reason = "no reading";
        assert_eq!(
            fact_or_absent::<u64>(Err(reason)),
            (None, FactOrigin::Fallback { reason })
        );
        assert_eq!(fact_or_absent(Ok(GIB)), (Some(GIB), FactOrigin::Read));
        // The fact absent, the allowed memory is read against `memory.unread_total_bytes`:
        // never above it, and, without a limit on the process, the value set, which is then
        // said not read, never read on the machine.
        for unread in [3 * GIB, 5 * GIB] {
            let (allowed, origin) = allowed_against(None, unread);
            assert!(allowed > 0 && allowed <= unread, "{unread} {allowed}");
            #[cfg(not(any(target_os = "linux", target_os = "android")))]
            assert_eq!(allowed, unread);
            if allowed >= unread {
                let reason = UNREAD_TOTAL_TAKEN;
                let said = if system::READS_TOTAL {
                    FactOrigin::Fallback { reason }
                } else {
                    FactOrigin::NoReading { reason }
                };
                assert_eq!(origin, said, "{unread}");
            }
        }
        // A limit the system says read, equal to the setting, is the setting's value: said
        // not read, on every machine. A limit read under the setting stays as the system says
        // it; a physical memory read keeps the system's origin too.
        let read = FactOrigin::Read;
        assert_eq!(
            allowance_origin(None, 5 * GIB, 5 * GIB, read),
            FactOrigin::Fallback {
                reason: UNREAD_TOTAL_TAKEN
            }
        );
        assert_eq!(allowance_origin(None, 5 * GIB, GIB, read), read);
        assert_eq!(
            allowance_origin(Some(5 * GIB), 5 * GIB, 5 * GIB, read),
            read
        );
        // A physical memory read is never replaced by the setting.
        let (read_against, _) = allowed_against(Some(GIB), 5 * GIB);
        assert!(read_against <= GIB);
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
            read_machine_memory_facts(DEFAULT_UNREAD_TOTAL_BYTES)
                .how_read
                .allowed,
            FactOrigin::Read
        );
    }

    #[test]
    fn a_line_of_256_bytes_is_reported() {
        let wide = MachineMemoryFacts::given(4096, 256, 2 * GIB, 2 * GIB);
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
            MachineMemoryFacts::given(4096, 64, 2 * GIB, 2 * GIB).cache_line_warning(),
            None
        );
        assert_eq!(
            MachineMemoryFacts::given(4096, 128, 2 * GIB, 2 * GIB).cache_line_warning(),
            None
        );
    }

    #[test]
    fn an_unread_cache_line_is_absent_and_sets_off_no_warning() {
        let reason = "no reading of the line";
        // Absent, its reason with it, never the compiled alignment in its place.
        assert_eq!(
            cache_line_fact(Err(reason)),
            (None, FactOrigin::Fallback { reason })
        );
        assert!(matches!(
            cache_line_fact(Ok(96)),
            (None, FactOrigin::Fallback { reason }) if !reason.is_empty()
        ));
        assert_eq!(cache_line_fact(Ok(256)), (Some(256), FactOrigin::Read));
        let mut unread = MachineMemoryFacts::given(4096, 256, 2 * GIB, 2 * GIB);
        unread.cache_line_bytes = None;
        unread.how_read.cache_line = FactOrigin::Fallback { reason };
        assert_eq!(unread.cache_line_warning(), None);
    }
}
