//! The counters of a participant (§3.17): on two lines of their own, written by their
//! participant alone with plain relaxed writes (a load, then a store: no read-modify-write),
//! read by anyone for the status. Turned off by `task.counters`, they cost one branch.

use core::sync::atomic::{AtomicU64, Ordering};

use t3dd_alloc::CacheAligned;

use crate::queue::Band;

/// What a participant counts.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Counter {
    /// Tasks run in the band `Urgent`.
    TasksUrgent,
    /// Tasks run in the band `Frame`.
    TasksFrame,
    /// Tasks run in the band `Service`.
    TasksService,
    /// Tasks run in the band `Deferred`.
    TasksDeferred,
    /// Steals that took a task.
    StealsTaken,
    /// Steals that lost a race and gave up.
    StealsMissed,
    /// Searches that found nothing.
    EmptySearches,
    /// Times the participant went to sleep.
    Sleeps,
    /// Times it was woken by another.
    WakesReceived,
    /// Nanoseconds spent spinning before sleep.
    SpinNanos,
    /// Tasks of a frame run on the spot because every queue was full.
    OverflowInline,
    /// Posts refused because the global queue was full.
    QueueFullRefused,
    /// Blocking waits: a park while waiting for a task.
    BlockingWaits,
    /// Speed probes run (§3.25 point 3).
    ProbesRun,
}

impl Counter {
    /// Every counter.
    pub const ALL: [Counter; 14] = [
        Self::TasksUrgent,
        Self::TasksFrame,
        Self::TasksService,
        Self::TasksDeferred,
        Self::StealsTaken,
        Self::StealsMissed,
        Self::EmptySearches,
        Self::Sleeps,
        Self::WakesReceived,
        Self::SpinNanos,
        Self::OverflowInline,
        Self::QueueFullRefused,
        Self::BlockingWaits,
        Self::ProbesRun,
    ];

    /// The counter of the tasks run in `band`.
    #[inline]
    pub const fn tasks_of(band: Band) -> Self {
        match band {
            Band::Urgent => Self::TasksUrgent,
            Band::Frame => Self::TasksFrame,
            Band::Service => Self::TasksService,
            Band::Deferred => Self::TasksDeferred,
        }
    }

    /// Its place in the table.
    #[inline]
    const fn index(self) -> usize {
        self as usize
    }

    /// Its name, as `task.worker.list` gives it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::TasksUrgent => "tasks_urgent",
            Self::TasksFrame => "tasks_frame",
            Self::TasksService => "tasks_service",
            Self::TasksDeferred => "tasks_deferred",
            Self::StealsTaken => "steals_taken",
            Self::StealsMissed => "steals_missed",
            Self::EmptySearches => "empty_searches",
            Self::Sleeps => "sleeps",
            Self::WakesReceived => "wakes_received",
            Self::SpinNanos => "spin_nanos",
            Self::OverflowInline => "overflow_inline",
            Self::QueueFullRefused => "queue_full_refused",
            Self::BlockingWaits => "blocking_waits",
            Self::ProbesRun => "probes_run",
        }
    }
}

/// Words of a line of the counters: 128 bytes.
const LINE_WORDS: usize = 16;

/// The counters of one participant: two lines.
pub(crate) struct Counters {
    lines: [CacheAligned<[AtomicU64; LINE_WORDS]>; 2],
}

impl Counters {
    /// Counters at zero.
    pub(crate) fn new() -> Self {
        Self {
            lines: core::array::from_fn(|_| {
                CacheAligned(core::array::from_fn(|_| AtomicU64::new(0)))
            }),
        }
    }

    /// The word of `counter`.
    #[inline]
    fn word(&self, counter: Counter) -> &AtomicU64 {
        let at = counter.index();
        &self.lines[at / LINE_WORDS][at % LINE_WORDS]
    }

    /// Adds `amount` to `counter`: by its participant only, a load then a store.
    #[inline]
    pub(crate) fn add(&self, counter: Counter, amount: u64) {
        let word = self.word(counter);
        word.store(
            word.load(Ordering::Relaxed).wrapping_add(amount),
            Ordering::Relaxed,
        );
    }

    /// The value of `counter`.
    pub(crate) fn get(&self, counter: Counter) -> u64 {
        self.word(counter).load(Ordering::Relaxed)
    }

    /// Back to zero (`task.counter.clear`): by the owner, or off the frame.
    pub(crate) fn clear(&self) {
        for line in &self.lines {
            for word in line.iter() {
                word.store(0, Ordering::Relaxed);
            }
        }
    }
}

const _: () = assert!(
    Counter::ALL.len() <= 2 * LINE_WORDS,
    "the counters fit on their two lines"
);

#[cfg(test)]
mod tests {
    use super::{Counter, Counters};
    use crate::queue::Band;

    #[test]
    fn counters_add_and_clear() {
        let counters = Counters::new();
        counters.add(Counter::tasks_of(Band::Service), 2);
        counters.add(Counter::BlockingWaits, 1);
        assert_eq!(counters.get(Counter::TasksService), 2);
        assert_eq!(counters.get(Counter::BlockingWaits), 1);
        counters.clear();
        assert_eq!(counters.get(Counter::TasksService), 0);
        for (at, counter) in Counter::ALL.iter().enumerate() {
            assert_eq!(counter.index(), at);
            assert!(!counter.name().is_empty());
        }
    }
}
