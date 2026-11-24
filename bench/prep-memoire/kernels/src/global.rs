//! The global allocator of this build, chosen by one feature (none: the system's), and the
//! counters of part E, read the same way whatever the counting library.
//!
//! Declaring a global allocator is safe code: each library implements the trait itself.

use serde_json::{Value, json};

#[cfg(any(
    all(feature = "mimalloc3", feature = "mimalloc2"),
    all(feature = "mimalloc3", feature = "snmalloc"),
    all(feature = "mimalloc3", feature = "jemalloc"),
    all(feature = "mimalloc3", feature = "count-cap"),
    all(feature = "mimalloc3", feature = "count-stats-alloc"),
    all(feature = "mimalloc3", feature = "count-allocation-counter"),
    all(feature = "mimalloc2", feature = "snmalloc"),
    all(feature = "mimalloc2", feature = "jemalloc"),
    all(feature = "mimalloc2", feature = "count-cap"),
    all(feature = "mimalloc2", feature = "count-stats-alloc"),
    all(feature = "mimalloc2", feature = "count-allocation-counter"),
    all(feature = "snmalloc", feature = "jemalloc"),
    all(feature = "snmalloc", feature = "count-cap"),
    all(feature = "snmalloc", feature = "count-stats-alloc"),
    all(feature = "snmalloc", feature = "count-allocation-counter"),
    all(feature = "jemalloc", feature = "count-cap"),
    all(feature = "jemalloc", feature = "count-stats-alloc"),
    all(feature = "jemalloc", feature = "count-allocation-counter"),
    all(feature = "count-cap", feature = "count-stats-alloc"),
    all(feature = "count-cap", feature = "count-allocation-counter"),
    all(feature = "count-stats-alloc", feature = "count-allocation-counter"),
))]
compile_error!("one global allocator per build: choose one feature at most");

/// mimalloc 3 or 2: the same crate, the version chosen by its feature.
#[cfg(any(feature = "mimalloc3", feature = "mimalloc2"))]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(feature = "snmalloc")]
#[global_allocator]
static GLOBAL: snmalloc_rs::SnMalloc = snmalloc_rs::SnMalloc;

#[cfg(feature = "jemalloc")]
#[global_allocator]
static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

/// `cap` around mimalloc 3, without a limit: it counts the bytes asked for.
#[cfg(feature = "count-cap")]
#[global_allocator]
static GLOBAL: cap::Cap<mimalloc::MiMalloc> = cap::Cap::new(mimalloc::MiMalloc, usize::MAX);

/// `stats_alloc` around the system's allocator: its only constructor usable in a `static` on
/// stable Rust.
#[cfg(feature = "count-stats-alloc")]
#[global_allocator]
static GLOBAL: &stats_alloc::StatsAlloc<std::alloc::System> = &stats_alloc::INSTRUMENTED_SYSTEM;

/// `allocation-counter` declares the global allocator itself (around the system's): naming the
/// crate links it.
#[cfg(feature = "count-allocation-counter")]
use allocation_counter as _;

/// The name of the global allocator of this build, as the command names its variants.
pub const ALLOCATOR: &str = if cfg!(feature = "mimalloc3") {
    "mimalloc3"
} else if cfg!(feature = "mimalloc2") {
    "mimalloc2"
} else if cfg!(feature = "snmalloc") {
    "snmalloc"
} else if cfg!(feature = "jemalloc") {
    "jemalloc"
} else if cfg!(feature = "count-cap") {
    "count-cap"
} else if cfg!(feature = "count-stats-alloc") {
    "count-stats-alloc"
} else if cfg!(feature = "count-allocation-counter") {
    "count-allocation-counter"
} else {
    "system"
};

/// The variable of mimalloc that sets its purge delay, in ms; the bench's command gives it, at
/// 0, to the launches of the mode `purge-zero` only (README.md, « Complément 2 »), and refuses
/// any variable of mimalloc from its own caller.
pub const PURGE_DELAY_VARIABLE: &str = "MIMALLOC_PURGE_DELAY";
/// Its value in those launches: purge at once, at each page freed.
pub const PURGE_DELAY_ZERO: &str = "0";
/// What the name of a candidate of part A takes in a launch of the mode `purge-zero`.
pub const PURGE_ZERO_SUFFIX: &str = "-purge-zero";
/// The prefix of the options mimalloc reads from the environment as it starts. mimalloc reads
/// their names whatever their case (`_mi_strnicmp` in `prim.c`): `mimalloc_purge_delay` is its
/// purge delay too.
const MIMALLOC_PREFIX: &str = "MIMALLOC_";

/// Whether mimalloc reads `name` as one of its options: [`MIMALLOC_PREFIX`], whatever the case.
fn is_mimalloc_option(name: &str) -> bool {
    name.get(..MIMALLOC_PREFIX.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(MIMALLOC_PREFIX))
}

/// The options of mimalloc this process received from its environment (`MIMALLOC_*`, whatever
/// the case), by name as seen: what the command proves each launch saw, the purge delay in the
/// mode `purge-zero` and nothing elsewhere; a name in another case than the one the command gives
/// differs from it, and the launch fails. Read whatever the allocator, since a variable is seen
/// by the process either way.
pub fn allocator_environment() -> serde_json::Map<String, Value> {
    std::env::vars_os()
        .filter_map(|(name, value)| {
            let name = name.into_string().ok()?;
            is_mimalloc_option(&name).then(|| (name, json!(value.to_string_lossy())))
        })
        .collect()
}

/// Whether this process received the purge delay at zero, and nothing else of mimalloc: what a
/// launch of the mode `purge-zero` must see.
pub fn sees_purge_delay_zero() -> bool {
    let seen = allocator_environment();
    seen.len() == 1
        && seen.get(PURGE_DELAY_VARIABLE).and_then(Value::as_str) == Some(PURGE_DELAY_ZERO)
}

/// The version of mimalloc this build runs (`major × 10 000 + minor × 100 + patch`), when it
/// runs mimalloc.
pub fn mimalloc_version() -> Option<u32> {
    #[cfg(any(feature = "mimalloc3", feature = "mimalloc2", feature = "count-cap"))]
    {
        Some(mimalloc::MiMalloc.version())
    }
    #[cfg(not(any(feature = "mimalloc3", feature = "mimalloc2", feature = "count-cap")))]
    {
        None
    }
}

/// The statistics mimalloc 3 gives through its safe interface (`stats_json`), parsed; `None`
/// for another allocator. It allocates: read outside any timing.
pub fn mimalloc_stats() -> Option<Value> {
    #[cfg(any(feature = "mimalloc3", feature = "count-cap"))]
    {
        let read = mimalloc::MiMalloc::stats_json();
        Some(match read {
            Ok(text) => match text.to_str() {
                Ok(text) => serde_json::from_str(text)
                    .unwrap_or_else(|e| json!({ "unparsed": e.to_string() })),
                Err(e) => json!({ "error": e.to_string() }),
            },
            Err(e) => json!({ "error": e }),
        })
    }
    #[cfg(not(any(feature = "mimalloc3", feature = "count-cap")))]
    {
        None
    }
}

/// What a counter shows at one moment, or over a stretch: each field the library offers, the
/// others `None`.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Count {
    pub allocations: Option<u64>,
    pub deallocations: Option<u64>,
    pub reallocations: Option<u64>,
    pub bytes: Option<u64>,
}

impl Count {
    /// The change from `before` to `self`.
    pub fn since(&self, before: &Count) -> Count {
        let d = |a: Option<u64>, b: Option<u64>| Some(a?.wrapping_sub(b?));
        Count {
            allocations: d(self.allocations, before.allocations),
            deallocations: d(self.deallocations, before.deallocations),
            reallocations: d(self.reallocations, before.reallocations),
            bytes: d(self.bytes, before.bytes),
        }
    }

    pub fn to_json(self) -> Value {
        json!({
            "allocations": self.allocations,
            "deallocations": self.deallocations,
            "reallocations": self.reallocations,
            "bytes": self.bytes,
        })
    }
}

/// The library that counts in this build, if any.
pub const COUNTER: Option<&str> = if cfg!(feature = "count-cap") {
    Some("cap")
} else if cfg!(feature = "count-stats-alloc") {
    Some("stats_alloc")
} else if cfg!(feature = "count-allocation-counter") {
    Some("allocation-counter")
} else {
    None
};

/// The counts of the whole process so far, for a library that counts the whole process (`cap`:
/// bytes asked for, reallocations counted at their new size; `stats_alloc`: allocations,
/// deallocations, reallocations and bytes asked for). It allocates nothing.
pub fn process_count() -> Option<Count> {
    #[cfg(feature = "count-cap")]
    {
        Some(Count {
            bytes: Some(GLOBAL.total_allocated() as u64),
            ..Count::default()
        })
    }
    #[cfg(feature = "count-stats-alloc")]
    {
        let stats = GLOBAL.stats();
        Some(Count {
            allocations: Some(stats.allocations as u64),
            deallocations: Some(stats.deallocations as u64),
            reallocations: Some(stats.reallocations as u64),
            bytes: Some(stats.bytes_allocated as u64),
        })
    }
    #[cfg(not(any(feature = "count-cap", feature = "count-stats-alloc")))]
    {
        None
    }
}

/// The bytes of the global heap live now in the whole process, for a library that counts the
/// whole process (`cap`: bytes allocated and not freed; `stats_alloc`: bytes allocated less
/// bytes freed, reallocations included); `None` otherwise. It allocates nothing.
pub fn live_bytes() -> Option<i64> {
    #[cfg(feature = "count-cap")]
    {
        i64::try_from(GLOBAL.allocated()).ok()
    }
    #[cfg(feature = "count-stats-alloc")]
    {
        let stats = GLOBAL.stats();
        Some(
            i64::try_from(stats.bytes_allocated).ok()?
                - i64::try_from(stats.bytes_deallocated).ok()?,
        )
    }
    #[cfg(not(any(feature = "count-cap", feature = "count-stats-alloc")))]
    {
        None
    }
}

/// Runs `work` and gives what this thread allocated meanwhile, for a library that counts by
/// thread (`allocation-counter`: allocations, a reallocation counted as an allocation, and
/// bytes); `None` otherwise.
pub fn thread_count<R>(work: impl FnOnce() -> R) -> (R, Option<Count>) {
    #[cfg(feature = "count-allocation-counter")]
    {
        let mut out = None;
        let info = allocation_counter::measure(|| out = Some(work()));
        match out {
            Some(result) => (
                result,
                Some(Count {
                    allocations: Some(info.count_total),
                    bytes: Some(info.bytes_total),
                    ..Count::default()
                }),
            ),
            // `measure` runs its closure once: never reached.
            None => std::process::abort(),
        }
    }
    #[cfg(not(feature = "count-allocation-counter"))]
    {
        (work(), None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_options_of_mimalloc_are_seen_whatever_their_case() {
        for name in [
            "MIMALLOC_PURGE_DELAY",
            "mimalloc_purge_delay",
            "Mimalloc_Verbose",
        ] {
            assert!(is_mimalloc_option(name), "{name}");
        }
        for name in ["MIMALLOC", "mimalloc", "SNMALLOC_X", "XMIMALLOC_Y", "é"] {
            assert!(!is_mimalloc_option(name), "{name}");
        }
    }
}
