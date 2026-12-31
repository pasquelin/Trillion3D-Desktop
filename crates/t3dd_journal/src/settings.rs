//! The values of the journal settings, as plain values.
//!
//! The settings themselves (`journal.*`) are declared by the facade, which owns the settings
//! of the crates of layer 0: their names, bounds, scopes and the moment each takes effect.
//! This crate gives what the declaration needs, written once: the default of each setting
//! whose value does not depend on the machine (a constant `Setting default (<key>):`), the
//! bounds of each (a constant `Setting bound (<key>):`), the rule of the one that does and
//! the defaults of its factors (`crate::rules`: the bounds of its share there, those of its
//! floor and its ceiling the bounds of `journal.rings_max_bytes` here), and the plain values
//! the facade hands back. The values arrive checked by the registry: none is brought back
//! within its bounds here. Until the facade applies them, the journal runs on the defaults,
//! and its rings on the default floor of the rule: the facade applies them before it makes
//! any thread of the engine.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use t3dd_base::{GIB, HostProfile, KIB};

use crate::channels;
use crate::level::JournalLevel;
use crate::rules;

/// Setting default (journal.thread_ring_records): the ring of a worker or of a dedicated
/// thread, 1 024 records of 128 bytes, 128 KiB. It depends on the load, not on the machine.
pub const DEFAULT_THREAD_RING_RECORDS: u32 = 1024;
/// Setting bound (journal.thread_ring_records): 64 records, the least ring of a worker.
pub const THREAD_RING_RECORDS_LOWEST: u32 = 64;
/// Setting bound (journal.thread_ring_records): 2^20 records, the most ring of a worker.
pub const THREAD_RING_RECORDS_HIGHEST: u32 = 1 << 20;

/// Setting default (journal.other_thread_ring_records): a thread outside the scheduler (a
/// tool, a library) writes rarely; a quarter of the ring of a worker, 32 KiB.
pub const DEFAULT_OTHER_THREAD_RING_RECORDS: u32 = 256;
/// Setting bound (journal.other_thread_ring_records): 16 records, the least ring of another
/// thread.
pub const OTHER_THREAD_RING_RECORDS_LOWEST: u32 = 16;
/// Setting bound (journal.other_thread_ring_records): 2^20 records, the most ring of another
/// thread.
pub const OTHER_THREAD_RING_RECORDS_HIGHEST: u32 = 1 << 20;

/// Setting default (journal.min_ring_records): a ring cut down because the budget is reached
/// still holds a burst of writes between two drains, 8 KiB.
pub const DEFAULT_MIN_RING_RECORDS: u32 = 64;
/// Setting bound (journal.min_ring_records): 16 records, the least a ring is cut down to; its
/// upper bound is `journal.thread_ring_records`.
pub const MIN_RING_RECORDS_LOWEST: u32 = 16;

/// Setting bound (journal.rings_max_bytes): 256 KiB, the least budget of every ring together;
/// its default is a rule (`rules::journal_budget_rule`).
pub const RINGS_MAX_BYTES_LOWEST: u64 = 256 * KIB;
/// Setting bound (journal.rings_max_bytes): 4 GiB, the most budget of every ring together.
pub const RINGS_MAX_BYTES_HIGHEST: u64 = 4 * GIB;

/// Setting default (journal.history_records): 65 536 records, 8 MiB of records, about
/// 8.5 MiB in memory; at 1 000 records a second, more than a minute of history for a
/// reader that asks every second.
pub const DEFAULT_HISTORY_RECORDS: u32 = 1 << 16;
/// Setting bound (journal.history_records): 1 024 records, the least history.
pub const HISTORY_RECORDS_LOWEST: u32 = 1 << 10;
/// Setting bound (journal.history_records): 2^22 records, the most history.
pub const HISTORY_RECORDS_HIGHEST: u32 = 1 << 22;

/// Setting default (journal.level.*): in development, everything a developer needs.
pub const DEFAULT_DEVELOPMENT_LEVEL: JournalLevel = JournalLevel::Info;
/// Setting default (journal.level.*): in a shipped game, its problems only.
pub const DEFAULT_SHIPPED_LEVEL: JournalLevel = JournalLevel::Warning;

/// The values of the journal settings that this crate reads, as the facade hands them over.
/// The levels of the channels are set apart (`freeze_channels`, `set_channel_level`), and so
/// is the file (`set_journal_file`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct JournalSettingsValues {
    /// `journal.thread_ring_records`: the ring of a worker or of a dedicated thread.
    pub thread_ring_records: u32,
    /// `journal.other_thread_ring_records`: the ring of any other thread.
    pub other_thread_ring_records: u32,
    /// `journal.min_ring_records`: the least a ring is cut down to when the budget is reached.
    pub min_ring_records: u32,
    /// `journal.rings_max_bytes`: the budget of every ring together.
    pub rings_max_bytes: u64,
    /// `journal.history_records`: the records of the history, taken when it is made.
    pub history_records: u32,
    /// The level of a channel the journal does not know: before the freeze of the
    /// channels, or never declared. The host's default of `journal.level.<channel>`.
    pub unlisted_level: JournalLevel,
}

impl JournalSettingsValues {
    /// Every default: the fixed ones, the rule on the memory the process may use (the fact
    /// `memory.allowed_bytes`) with the defaults of its factors, and the level of the host's
    /// profile.
    pub fn with_rules(allowed_bytes: u64, profile: HostProfile) -> Self {
        Self {
            thread_ring_records: DEFAULT_THREAD_RING_RECORDS,
            other_thread_ring_records: DEFAULT_OTHER_THREAD_RING_RECORDS,
            min_ring_records: DEFAULT_MIN_RING_RECORDS,
            rings_max_bytes: rules::journal_budget_rule(
                allowed_bytes,
                rules::DEFAULT_RINGS_MEMORY_FRACTION,
                rules::DEFAULT_RINGS_DERIVED_FLOOR_BYTES,
                rules::DEFAULT_RINGS_DERIVED_CAP_BYTES,
            ),
            history_records: DEFAULT_HISTORY_RECORDS,
            unlisted_level: level_for_host(profile),
        }
    }
}

/// The default of `journal.level.<channel>` for a host: a shipped game keeps its problems
/// only; a development host and a host without window keep everything a developer needs.
pub const fn level_for_host(profile: HostProfile) -> JournalLevel {
    match profile {
        HostProfile::ShippedGame => DEFAULT_SHIPPED_LEVEL,
        HostProfile::Development | HostProfile::Headless => DEFAULT_DEVELOPMENT_LEVEL,
    }
}

/// The values in force, read where they are used. `RINGS_MAX_BYTES` is zero until a value
/// is applied: the default floor of the rule holds then.
static THREAD_RING_RECORDS: AtomicU32 = AtomicU32::new(DEFAULT_THREAD_RING_RECORDS);
static OTHER_THREAD_RING_RECORDS: AtomicU32 = AtomicU32::new(DEFAULT_OTHER_THREAD_RING_RECORDS);
static MIN_RING_RECORDS: AtomicU32 = AtomicU32::new(DEFAULT_MIN_RING_RECORDS);
static RINGS_MAX_BYTES: AtomicU64 = AtomicU64::new(0);
static HISTORY_RECORDS: AtomicU32 = AtomicU32::new(DEFAULT_HISTORY_RECORDS);

/// Puts in force the values of the journal settings, as the facade hands them over at start
/// and at each change. The values arrive checked by the registry, and are put in force as
/// they are: none is brought back within its bounds. The sizes of the rings hold for the
/// rings made afterwards (a ring never shrinks: that would lose what it holds); the size of
/// the history holds when the history is made, at the first drain; the level of unknown
/// channels holds at once.
pub fn apply_journal_settings(values: &JournalSettingsValues) {
    THREAD_RING_RECORDS.store(values.thread_ring_records, Ordering::Relaxed);
    OTHER_THREAD_RING_RECORDS.store(values.other_thread_ring_records, Ordering::Relaxed);
    MIN_RING_RECORDS.store(values.min_ring_records, Ordering::Relaxed);
    RINGS_MAX_BYTES.store(values.rings_max_bytes, Ordering::Relaxed);
    HISTORY_RECORDS.store(values.history_records, Ordering::Relaxed);
    channels::set_unlisted_level(values.unlisted_level);
}

/// The records of the ring of a worker or of a dedicated thread.
pub(crate) fn thread_ring_records() -> u32 {
    THREAD_RING_RECORDS.load(Ordering::Relaxed)
}

/// The records of the ring of any other thread.
pub(crate) fn other_thread_ring_records() -> u32 {
    OTHER_THREAD_RING_RECORDS.load(Ordering::Relaxed)
}

/// The least a ring is cut down to.
pub(crate) fn min_ring_records() -> u32 {
    MIN_RING_RECORDS.load(Ordering::Relaxed)
}

/// The budget of every ring together: the value applied, or, until the facade applies one,
/// the default floor of the rule. The facade applies the settings before it makes any thread
/// of the engine; the machine is never read on a thread that writes.
pub(crate) fn rings_max_bytes() -> u64 {
    match RINGS_MAX_BYTES.load(Ordering::Relaxed) {
        0 => rules::DEFAULT_RINGS_DERIVED_FLOOR_BYTES,
        applied => applied,
    }
}

/// The records of the history, read when it is made.
pub(crate) fn history_records() -> u32 {
    HISTORY_RECORDS.load(Ordering::Relaxed)
}

/// The names of the settings this crate names, which the facade declares (this crate lies
/// below the settings): its records cite them. The facade checks at compile time that each of
/// its declarations holds the same name, so that a reader here takes this constant, never a
/// copy.
pub mod names {
    /// `journal.rings_max_bytes`.
    pub const JOURNAL_RINGS_MAX_BYTES: &str = "journal.rings_max_bytes";
}

#[cfg(test)]
mod tests {
    use t3dd_base::{GIB, HostProfile, MIB};

    use super::{
        DEFAULT_DEVELOPMENT_LEVEL, DEFAULT_SHIPPED_LEVEL, JournalSettingsValues, level_for_host,
    };

    #[test]
    fn the_defaults_follow_the_host_and_the_memory() {
        let values = JournalSettingsValues::with_rules(4 * GIB, HostProfile::ShippedGame);
        assert_eq!(values.rings_max_bytes, 4 * MIB);
        assert_eq!(values.unlisted_level, DEFAULT_SHIPPED_LEVEL);
        assert_eq!(
            level_for_host(HostProfile::Development),
            DEFAULT_DEVELOPMENT_LEVEL
        );
        assert_eq!(
            level_for_host(HostProfile::Headless),
            DEFAULT_DEVELOPMENT_LEVEL
        );
    }
}
