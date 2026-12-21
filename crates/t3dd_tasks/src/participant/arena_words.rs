//! The policy of the arenas of the workers, read without a lock (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
//! amendment 26 points 11 and 16 (g)): a worker takes it at its rest, which may fall during an
//! image, so it reads atomics, validated by a sequence read before and after, and never waits
//! for a writer. `Scheduler::apply` writes it, off the frame, one writer at a time.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering, fence};

use t3dd_alloc::settings::{ArenaPolicy, ArenaRetention};
use t3dd_base::NanoDuration;

/// The words of the policy, and their sequence: even while no write is under way, odd during
/// one, moved at each write.
pub(crate) struct ArenaPolicyWords {
    sequence: AtomicU64,
    high_water: AtomicBool,
    window_ns: AtomicU64,
    prefault: AtomicBool,
    page_bytes: AtomicU32,
}

impl ArenaPolicyWords {
    /// The words of `policy`, at the sequence of none written since.
    pub(crate) fn new(policy: ArenaPolicy) -> Self {
        Self {
            sequence: AtomicU64::new(0),
            high_water: AtomicBool::new(policy.retention == ArenaRetention::HighWater),
            window_ns: AtomicU64::new(policy.high_water_window.0),
            prefault: AtomicBool::new(policy.prefault),
            page_bytes: AtomicU32::new(policy.page_bytes),
        }
    }

    /// The sequence of the policy in force: what a worker compares at its rest, one read.
    /// `Relaxed`: it only says whether to read again; `read` makes its own read `Acquire` and
    /// validates the words.
    #[inline]
    pub(crate) fn sequence(&self) -> u64 {
        self.sequence.load(Ordering::Relaxed)
    }

    /// Writes `policy`. One writer at a time: the caller holds the lock of the writers.
    pub(crate) fn write(&self, policy: ArenaPolicy) {
        let before = self.sequence.load(Ordering::Relaxed);
        self.sequence.store(before + 1, Ordering::Relaxed);
        fence(Ordering::Release);
        let relaxed = Ordering::Relaxed;
        self.high_water
            .store(policy.retention == ArenaRetention::HighWater, relaxed);
        self.window_ns.store(policy.high_water_window.0, relaxed);
        self.prefault.store(policy.prefault, relaxed);
        self.page_bytes.store(policy.page_bytes, relaxed);
        self.sequence.store(before + 1 + 1, Ordering::Release);
    }

    /// The policy and the sequence it was read at; `None` when a write was under way, or
    /// came during the read: the reader tries again later, never a mix of two policies.
    pub(crate) fn read(&self) -> Option<(ArenaPolicy, u64)> {
        let first = self.sequence.load(Ordering::Acquire);
        if first & 1 != 0 {
            return None;
        }
        let relaxed = Ordering::Relaxed;
        let policy = ArenaPolicy {
            retention: if self.high_water.load(relaxed) {
                ArenaRetention::HighWater
            } else {
                ArenaRetention::Keep
            },
            high_water_window: NanoDuration(self.window_ns.load(relaxed)),
            prefault: self.prefault.load(relaxed),
            page_bytes: self.page_bytes.load(relaxed),
        };
        fence(Ordering::Acquire);
        (self.sequence.load(Ordering::Relaxed) == first).then_some((policy, first))
    }

    /// The policy, read until no write came during the read: off the frame, at the start of
    /// a worker, a writer ends in a few stores.
    pub(crate) fn read_whole(&self) -> (ArenaPolicy, u64) {
        loop {
            if let Some(read) = self.read() {
                return read;
            }
            core::hint::spin_loop();
        }
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    use t3dd_alloc::settings::{ArenaPolicy, ArenaRetention};
    use t3dd_base::NanoDuration;
    use t3dd_base::test_support::TEST_WAIT_LIMIT;

    use super::ArenaPolicyWords;

    /// Two policies apart in every word.
    fn policies() -> [ArenaPolicy; 2] {
        [
            ArenaPolicy {
                retention: ArenaRetention::Keep,
                high_water_window: NanoDuration(1),
                prefault: false,
                page_bytes: 1,
            },
            ArenaPolicy {
                retention: ArenaRetention::HighWater,
                high_water_window: NanoDuration(u64::MAX),
                prefault: true,
                page_bytes: u32::MAX,
            },
        ]
    }

    /// A read among writes gives one of the policies written whole, never a mix of two, and a
    /// read after them the last one, at a sequence that moved. The writer writes until a read
    /// fell among its writes (after the first, before the last): the fact is waited for,
    /// under a bound, on any machine.
    #[test]
    fn a_read_never_mixes_two_policies() {
        let [first, second] = policies();
        let words = ArenaPolicyWords::new(first);
        let start = words.sequence();
        let (among, done) = (AtomicBool::new(false), AtomicBool::new(false));
        std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                let started = Instant::now();
                let mut next = second;
                // A read seen among the writes is confirmed by one more write after it.
                let mut confirmed = false;
                while !confirmed && started.elapsed() < TEST_WAIT_LIMIT {
                    confirmed = among.load(Ordering::Acquire);
                    words.write(next);
                    next = if next == first { second } else { first };
                }
                done.store(true, Ordering::Release);
                (confirmed, if next == first { second } else { first })
            });
            loop {
                // `done` is taken before the read: once it is set, the read that follows comes
                // after the last write, and is always whole. A writer that ended without
                // setting it (a panic) ends the loop too: the test fails at the join instead of
                // hanging.
                let finished = done.load(Ordering::Acquire) || writer.is_finished();
                if let Some((policy, sequence)) = words.read() {
                    assert!(policy == first || policy == second, "{policy:?}");
                    if sequence != start && !finished {
                        among.store(true, Ordering::Release);
                    }
                }
                if finished {
                    break;
                }
            }
            let Ok((confirmed, written)) = writer.join() else {
                panic!("the writer failed");
            };
            assert!(
                confirmed,
                "no read fell among the writes within {TEST_WAIT_LIMIT:?}"
            );
            let (last, sequence) = words.read_whole();
            assert_eq!(last, written);
            assert_ne!(sequence, start);
        });
    }
}
