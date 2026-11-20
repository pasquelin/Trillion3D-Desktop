//! The values of the journal settings, as plain values.
//!
//! The settings themselves (`journal.*`) are declared by the facade, which owns the
//! settings of the crates of layer 0: their names, bounds, scopes and the moment each takes
//! effect. This crate gives what the declaration needs, written once: the defaults of the
//! settings whose value does not depend on the machine, the rule of the one that does
//! (`crate::rules`), the bounds of each, which `apply_journal_settings` enforces, and the
//! plain values the facade hands back. Until the facade applies them, the journal runs on
//! the defaults and on the rule.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use t3dd_base::HostProfile;

use crate::channels;
use crate::level::JournalLevel;
use crate::rules;

/// Default of `journal.thread_ring_records`: the ring of a worker or of a dedicated thread,
/// 1 024 records of 128 bytes, 128 KiB. It depends on the load, not on the machine.
pub const DEFAULT_THREAD_RING_RECORDS: u32 = 1024;
/// The lower bound of `journal.thread_ring_records`.
pub const THREAD_RING_RECORDS_LOWEST: u32 = 64;
/// The upper bound of `journal.thread_ring_records`.
pub const THREAD_RING_RECORDS_HIGHEST: u32 = 1 << 20;

/// Default of `journal.other_thread_ring_records`: a thread outside the scheduler (a tool, a
/// library) writes rarely; a quarter of the ring of a worker, 32 KiB.
pub const DEFAULT_OTHER_THREAD_RING_RECORDS: u32 = 256;
/// The lower bound of `journal.other_thread_ring_records`.
pub const OTHER_THREAD_RING_RECORDS_LOWEST: u32 = 16;
/// The upper bound of `journal.other_thread_ring_records`.
pub const OTHER_THREAD_RING_RECORDS_HIGHEST: u32 = 1 << 20;

/// Default of `journal.min_ring_records`: a ring cut down because the budget is reached
/// still holds a burst of writes between two drains, 8 KiB.
pub const DEFAULT_MIN_RING_RECORDS: u32 = 64;
/// The lower bound of `journal.min_ring_records`; its upper bound is
/// `journal.thread_ring_records`.
pub const MIN_RING_RECORDS_LOWEST: u32 = 16;

/// The lower bound of `journal.rings_max_bytes`, whose default is a rule
/// (`rules::journal_budget_rule`).
pub const RINGS_MAX_BYTES_LOWEST: u64 = 256 << 10;
/// The upper bound of `journal.rings_max_bytes`.
pub const RINGS_MAX_BYTES_HIGHEST: u64 = 4 << 30;

/// Default of `journal.history_records`: 65 536 records, 8 MiB; at 1 000 records a second,
/// more than a minute of history for a reader that asks every second.
pub const DEFAULT_HISTORY_RECORDS: u32 = 1 << 16;
/// The lower bound of `journal.history_records`.
pub const HISTORY_RECORDS_LOWEST: u32 = 1 << 10;
/// The upper bound of `journal.history_records`.
pub const HISTORY_RECORDS_HIGHEST: u32 = 1 << 22;

/// Default of `journal.level.<channel>` in development: everything a developer needs.
pub const DEFAULT_DEVELOPMENT_LEVEL: JournalLevel = JournalLevel::Info;
/// Default of `journal.level.<channel>` in a shipped game: its problems only.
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
    /// `memory.allowed_bytes`), and the level of the host's profile.
    pub fn with_rules(allowed_bytes: u64, profile: HostProfile) -> Self {
        Self {
            thread_ring_records: DEFAULT_THREAD_RING_RECORDS,
            other_thread_ring_records: DEFAULT_OTHER_THREAD_RING_RECORDS,
            min_ring_records: DEFAULT_MIN_RING_RECORDS,
            rings_max_bytes: rules::journal_budget_rule(allowed_bytes),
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
/// is applied: the rule then reads the memory the process may use, once.
static THREAD_RING_RECORDS: AtomicU32 = AtomicU32::new(DEFAULT_THREAD_RING_RECORDS);
static OTHER_THREAD_RING_RECORDS: AtomicU32 = AtomicU32::new(DEFAULT_OTHER_THREAD_RING_RECORDS);
static MIN_RING_RECORDS: AtomicU32 = AtomicU32::new(DEFAULT_MIN_RING_RECORDS);
static RINGS_MAX_BYTES: AtomicU64 = AtomicU64::new(0);
static HISTORY_RECORDS: AtomicU32 = AtomicU32::new(DEFAULT_HISTORY_RECORDS);

/// Applies the values of the journal settings, as the facade hands them over at start and
/// at each change, each first brought within the bounds of its setting. The sizes of the
/// rings hold for the rings made afterwards (a ring never shrinks: that would lose what it
/// holds); the size of the history holds when the history is made, at the first drain; the
/// level of unknown channels holds at once. Returns the values in force.
pub fn apply_journal_settings(values: &JournalSettingsValues) -> JournalSettingsValues {
    let thread_ring_records = values
        .thread_ring_records
        .clamp(THREAD_RING_RECORDS_LOWEST, THREAD_RING_RECORDS_HIGHEST);
    let in_force = JournalSettingsValues {
        thread_ring_records,
        other_thread_ring_records: values.other_thread_ring_records.clamp(
            OTHER_THREAD_RING_RECORDS_LOWEST,
            OTHER_THREAD_RING_RECORDS_HIGHEST,
        ),
        min_ring_records: values
            .min_ring_records
            .clamp(MIN_RING_RECORDS_LOWEST, thread_ring_records),
        rings_max_bytes: values
            .rings_max_bytes
            .clamp(RINGS_MAX_BYTES_LOWEST, RINGS_MAX_BYTES_HIGHEST),
        history_records: values
            .history_records
            .clamp(HISTORY_RECORDS_LOWEST, HISTORY_RECORDS_HIGHEST),
        unlisted_level: values.unlisted_level,
    };
    THREAD_RING_RECORDS.store(in_force.thread_ring_records, Ordering::Relaxed);
    OTHER_THREAD_RING_RECORDS.store(in_force.other_thread_ring_records, Ordering::Relaxed);
    MIN_RING_RECORDS.store(in_force.min_ring_records, Ordering::Relaxed);
    RINGS_MAX_BYTES.store(in_force.rings_max_bytes, Ordering::Relaxed);
    HISTORY_RECORDS.store(in_force.history_records, Ordering::Relaxed);
    channels::set_unlisted_level(in_force.unlisted_level);
    in_force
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

/// The budget of every ring together: the value applied, or the rule on the memory the
/// process may use, read once, at the first ring made before the facade applies a value.
pub(crate) fn rings_max_bytes() -> u64 {
    match RINGS_MAX_BYTES.load(Ordering::Relaxed) {
        0 => {
            let rule = rules::journal_budget_rule(t3dd_alloc::read_memory_allowance());
            // A value applied meanwhile wins over the rule.
            match RINGS_MAX_BYTES.compare_exchange(0, rule, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => rule,
                Err(applied) => applied,
            }
        }
        applied => applied,
    }
}

/// The records of the history, read when it is made.
pub(crate) fn history_records() -> u32 {
    HISTORY_RECORDS.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use t3dd_base::HostProfile;

    use super::{
        DEFAULT_DEVELOPMENT_LEVEL, DEFAULT_SHIPPED_LEVEL, JournalSettingsValues, level_for_host,
    };
    use crate::rules::journal_budget_rule;

    #[test]
    fn the_defaults_follow_the_host_and_the_memory() {
        let values = JournalSettingsValues::with_rules(4 << 30, HostProfile::ShippedGame);
        assert_eq!(values.rings_max_bytes, journal_budget_rule(4 << 30));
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
