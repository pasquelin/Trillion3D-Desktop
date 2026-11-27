//! The policy of the arenas of the workers, read without a lock (`docs/design/ordonnanceur.md`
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

    use t3dd_alloc::settings::{ArenaPolicy, ArenaRetention};
    use t3dd_base::NanoDuration;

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

    /// A read during writes gives one of the policies written whole, never a mix of two, and
    /// a read after them the last one, at a sequence that moved.
    #[test]
    fn a_read_never_mixes_two_policies() {
        let [first, second] = policies();
        let words = ArenaPolicyWords::new(first);
        let (reading, done) = (AtomicBool::new(false), AtomicBool::new(false));
        std::thread::scope(|scope| {
            scope.spawn(|| {
                // The writes begin once the reader is about to read: more reads fall among
                // them; the flag does not promise an overlap, and `read > 0` holds by the last
                // read.
                while !reading.load(Ordering::Acquire) {
                    std::thread::yield_now();
                }
                for turn in 0..100_000_u32 {
                    words.write(if turn & 1 == 0 { second } else { first });
                }
                done.store(true, Ordering::Release);
            });
            reading.store(true, Ordering::Release);
            let mut read = 0_u64;
            loop {
                // `done` is taken before the read: once it is set, the read that follows comes
                // after the last write, and is always whole.
                let finished = done.load(Ordering::Acquire);
                if let Some((policy, _)) = words.read() {
                    assert!(policy == first || policy == second, "{policy:?}");
                    read += 1;
                }
                if finished {
                    break;
                }
            }
            assert!(read > 0);
        });
        let (last, sequence) = words.read_whole();
        assert_eq!(last, first);
        assert_ne!(sequence, 0);
    }
}
