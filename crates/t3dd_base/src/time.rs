//! The time of the engine: whole nanoseconds and indices, never accumulated in floating
//! point, so that a replay at a fixed step stays exact; and the monotonic clock.

use core::fmt;

use crate::text::{write_ascii, write_decimal};

/// An instant of the engine, in nanoseconds since the monotonic clock started.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct Nanos(pub u64);

impl Nanos {
    /// The time from `earlier` to this instant; zero when `earlier` is later.
    #[inline]
    pub const fn saturating_since(self, earlier: Nanos) -> NanoDuration {
        NanoDuration(self.0.saturating_sub(earlier.0))
    }
}

/// A duration, in nanoseconds.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct NanoDuration(pub u64);

/// The index of an image produced for an output.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct FrameIndex(pub u64);

/// The index of a step of a track.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct TickIndex(pub u64);

/// The identifier of a track. It lives here so that the commands can name a track
/// without depending on the frame loop, which gives tracks their meaning and hands out
/// their identifiers.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct TrackId(u16);

impl TrackId {
    /// A track from its number, as handed out by the frame loop.
    #[inline]
    pub const fn from_raw(raw: u16) -> Self {
        Self(raw)
    }

    /// The number of the track.
    #[inline]
    pub const fn to_raw(self) -> u16 {
        self.0
    }
}

impl fmt::Display for TrackId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = [0u8; 5];
        let len = write_decimal(u64::from(self.0), &mut out);
        write_ascii(&out[..len], f)
    }
}

/// The monotonic clock of the engine. It reads the counter of the processor through
/// `quanta`, calibrated once per process against the clock of the system; on a target
/// without such a counter, `quanta` reads the clock of the system. It starts no thread.
///
/// Only `start` builds one, so the calibration (up to a few hundred milliseconds, once
/// per process) happens there, at the first step of the start of the engine, and never in
/// a first `now` inside a frame. A copy reads the same origin.
#[derive(Clone, Copy, Debug)]
pub struct MonotonicClock {
    origin: quanta::Instant,
}

impl MonotonicClock {
    /// Starts the clock: calibrates the counter if this process has not yet, and takes
    /// the origin of `Nanos`.
    pub fn start() -> Self {
        Self {
            origin: quanta::Instant::now(),
        }
    }

    /// The time since the origin. Never lower than an earlier reading, on any thread.
    #[inline]
    pub fn now(&self) -> Nanos {
        let elapsed = quanta::Instant::now().saturating_duration_since(self.origin);
        // 2^64 nanoseconds are more than 584 years: the bound is never reached.
        Nanos(u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Threads reading the clock together, and readings per thread.
    const THREADS: usize = 8;
    const READINGS: usize = 100_000;

    #[test]
    fn monotonic_clock_never_goes_back_across_threads() {
        let clock = MonotonicClock::start();
        let latest = AtomicU64::new(0);
        std::thread::scope(|scope| {
            for _ in 0..THREADS {
                scope.spawn(|| {
                    let mut previous = clock.now();
                    for _ in 0..READINGS {
                        // A reading published by any thread before this one began.
                        let published = latest.load(Ordering::Acquire);
                        let now = clock.now();
                        assert!(now >= previous, "{now:?} after {previous:?} on one thread");
                        assert!(
                            now.0 >= published,
                            "{now:?} after {published} published by another thread"
                        );
                        latest.fetch_max(now.0, Ordering::AcqRel);
                        previous = now;
                    }
                });
            }
        });
    }

    #[test]
    fn durations_saturate() {
        assert_eq!(Nanos(10).saturating_since(Nanos(4)), NanoDuration(6));
        assert_eq!(Nanos(4).saturating_since(Nanos(10)), NanoDuration(0));
        assert_eq!(TrackId::from_raw(3).to_string(), "3");
        assert_eq!(TrackId::from_raw(3).to_raw(), 3);
    }
}
