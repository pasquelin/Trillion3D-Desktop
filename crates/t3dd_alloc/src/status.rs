//! What `memory.status` reads: the resident memory, what the tags explain of it, the facts
//! of the machine and how each was known, and what cannot be read, with its reason.

use crate::account::tagged_bytes;
use crate::machine::{CacheLineLarger, MachineMemoryFacts};

/// Why the footprint (the measure the system's activity monitor shows) is not read: it
/// takes a call into the kernel that has no safe interface, and the library that wraps it
/// needs a heavy build step. It differs from the resident memory when memory is given back
/// as "reusable": that memory leaves the footprint and stays resident.
pub const FOOTPRINT_UNAVAILABLE: &str = "the footprint needs a kernel call that has no safe interface here; the resident memory does not show what is given back as reusable";

/// What `memory.status` gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MemoryStatus {
    /// The resident memory of the process; `None` when the system does not give it.
    pub resident_bytes: Option<u64>,
    /// The bytes held under every tag.
    pub tagged_bytes: u64,
    /// The resident memory no tag explains (resident less tagged), when the resident is
    /// read.
    pub untagged_bytes: Option<u64>,
    /// The facts of the machine, each with how it was known.
    pub facts: MachineMemoryFacts,
    /// A cache line larger than the alignment compiled for the target, if so.
    pub cache_line_warning: Option<CacheLineLarger>,
    /// The footprint: never read, for this reason.
    pub footprint_unavailable: &'static str,
}

/// The resident memory of the process now; `None` when the system does not give it. Off the
/// frame: a call into the system.
pub fn resident_bytes() -> Option<u64> {
    memory_stats::memory_stats().and_then(|stats| u64::try_from(stats.physical_mem).ok())
}

/// Reads the status. In a command, off the frame.
pub fn memory_status(facts: &MachineMemoryFacts) -> MemoryStatus {
    let resident_bytes = resident_bytes();
    let tagged = tagged_bytes();
    MemoryStatus {
        resident_bytes,
        tagged_bytes: tagged,
        untagged_bytes: resident_bytes.map(|resident| resident.saturating_sub(tagged)),
        facts: *facts,
        cache_line_warning: facts.cache_line_warning(),
        footprint_unavailable: FOOTPRINT_UNAVAILABLE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::read_machine_memory_facts;

    #[test]
    fn the_status_reads_the_resident_memory() {
        let facts = read_machine_memory_facts(crate::settings::DEFAULT_UNREAD_TOTAL_BYTES);
        let status = memory_status(&facts);
        assert!(
            status.resident_bytes.is_some_and(|resident| resident > 0),
            "{status:?}"
        );
        assert!(status.untagged_bytes.is_some());
        assert!(!status.footprint_unavailable.is_empty());
        assert_eq!(status.facts, facts);
    }
}
