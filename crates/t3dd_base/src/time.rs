//! The time of the engine: whole nanoseconds and indices, never accumulated in floating
//! point, so that a replay at a fixed step stays exact; the clock of the instants, and the
//! stopwatch of one thread.

use core::fmt;
use core::hint::black_box;
use core::marker::PhantomData;
use std::rc::Rc;

use crate::text::{write_ascii, write_decimal};

/// The units of time, written once for the crate: nanoseconds in a second, seconds in a
/// minute, minutes in an hour, hours in a day.
pub(crate) const NS_PER_SECOND: u64 = 1_000_000_000;
pub(crate) const SECONDS_PER_MINUTE: u64 = 60;
pub(crate) const MINUTES_PER_HOUR: u64 = 60;
pub(crate) const HOURS_PER_DAY: u64 = 24;
pub(crate) const SECONDS_PER_HOUR: u64 = SECONDS_PER_MINUTE * MINUTES_PER_HOUR;
pub(crate) const SECONDS_PER_DAY: u64 = SECONDS_PER_HOUR * HOURS_PER_DAY;

/// A unit of time as a signed number, for the dates, which run before the epoch too.
///
/// # Panics
///
/// When the unit does not fit 63 bits; every unit of this crate does, and in a constant
/// the panic is a compile error.
pub(crate) const fn signed(unit: u64) -> i64 {
    match 0_i64.checked_add_unsigned(unit) {
        Some(value) => value,
        None => panic!("a unit of time fits 63 bits"),
    }
}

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
    /// The longest text of a track: the 5 digits of `u16::MAX`.
    const TEXT_BYTES: usize = 5;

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
        let mut out = [0u8; Self::TEXT_BYTES];
        let len = write_decimal(u64::from(self.0), &mut out);
        write_ascii(&out[..len], f)
    }
}

/// The source of the instants of the clock: the monotonic clock of the system through the
/// standard library; in the browser only, where it panics, `quanta` on the clock of the page.
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
type ClockReading = std::time::Instant;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
type ClockReading = quanta::Instant;

/// The clock of the instants of the engine: every instant compared or sorted across
/// threads (a record of the journal, an event, an image, a reading of the wall clock, any
/// `Nanos`). A reading taken on a thread after another thread published its own is never
/// lower: it reads the monotonic clock of the system, through `std::time::Instant`. It
/// starts no thread and calibrates nothing; a copy reads the same origin. To time a
/// duration on one thread at the cost of a counter read, see `ThreadStopwatch`.
///
/// In the browser (`wasm32-unknown-unknown`), where `std::time::Instant` panics, it reads
/// `quanta` on the clock of the page instead, whose origin is proper to each thread of the
/// browser until the threaded web export corrects it (`docs/design/core.md` §3.16, point 8).
#[derive(Clone, Copy, Debug)]
pub struct MonotonicClock {
    origin: ClockReading,
}

impl MonotonicClock {
    /// Starts the clock: takes the origin of `Nanos`.
    pub fn start() -> Self {
        Self {
            origin: ClockReading::now(),
        }
    }

    /// The time since the origin. Never lower than a reading published earlier, on any
    /// thread.
    #[inline]
    pub fn now(&self) -> Nanos {
        Nanos(whole_nanos(
            ClockReading::now().saturating_duration_since(self.origin),
        ))
    }
}

/// The stopwatch of one thread: a duration measured on the thread that started it, at the
/// cost of one read of the counter of the processor through `quanta`. Those reads are not
/// ordered with memory, so they never leave their thread: the stopwatch gives durations
/// only, never an instant, and it is neither `Send` nor `Sync`, so the compiler refuses to
/// move or share it to another thread. A duration it gives may be published freely. For
/// profiling, inner timings, a wait bounded in time.
///
/// ```
/// use t3dd_base::ThreadStopwatch;
/// ThreadStopwatch::calibrate();
/// let mut stopwatch = ThreadStopwatch::start();
/// let first = stopwatch.lap();
/// let second = stopwatch.elapsed();
/// assert!(first.0 < u64::MAX && second.0 < u64::MAX);
/// ```
///
/// It cannot be moved to another thread:
///
/// ```compile_fail
/// let stopwatch = t3dd_base::ThreadStopwatch::start();
/// std::thread::spawn(move || stopwatch.elapsed());
/// ```
///
/// Nor shared with one:
///
/// ```compile_fail
/// let stopwatch = t3dd_base::ThreadStopwatch::start();
/// std::thread::scope(|scope| {
///     scope.spawn(|| stopwatch.elapsed());
/// });
/// ```
#[derive(Debug)]
pub struct ThreadStopwatch {
    started: quanta::Instant,
    /// Neither `Send` nor `Sync`: its readings never meet another thread's. A marker of
    /// size zero: no counted reference is ever made, only its two missing traits are kept.
    _one_thread: PhantomData<Rc<()>>,
}

impl ThreadStopwatch {
    /// Calibrates the counter, once per process (up to a few hundred milliseconds): the
    /// facade calls it at the first step of the start of the engine, before any thread of
    /// the engine, never in a frame. A later call costs one read.
    pub fn calibrate() {
        black_box(quanta::Instant::now());
    }

    /// Starts the stopwatch on this thread: one read of the counter.
    #[inline]
    pub fn start() -> Self {
        Self {
            started: quanta::Instant::now(),
            _one_thread: PhantomData,
        }
    }

    /// The time since `start` or the last `lap`; held at zero, never negative.
    #[inline]
    pub fn elapsed(&self) -> NanoDuration {
        duration_between(self.started, quanta::Instant::now())
    }

    /// The time since `start` or the last `lap`, then restarts from that same reading.
    #[inline]
    pub fn lap(&mut self) -> NanoDuration {
        let now = quanta::Instant::now();
        let lap = duration_between(self.started, now);
        self.started = now;
        lap
    }
}

/// The duration from `earlier` to `later`, held at zero, in nanoseconds.
fn duration_between(earlier: quanta::Instant, later: quanta::Instant) -> NanoDuration {
    NanoDuration(whole_nanos(later.saturating_duration_since(earlier)))
}

/// The nanoseconds of `elapsed`, held at `u64::MAX`.
#[inline]
fn whole_nanos(elapsed: core::time::Duration) -> u64 {
    // 2^64 nanoseconds are more than 584 years: the bound is never reached.
    u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX)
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
    fn thread_stopwatch_never_goes_back_on_one_thread() {
        ThreadStopwatch::calibrate();
        std::thread::scope(|scope| {
            for _ in 0..THREADS {
                scope.spawn(|| {
                    let witness = ThreadStopwatch::start();
                    let mut stopwatch = ThreadStopwatch::start();
                    let mut previous = NanoDuration(0);
                    let mut laps: u64 = 0;
                    for reading in 0..READINGS {
                        if reading.is_multiple_of(2) {
                            let elapsed = stopwatch.elapsed();
                            assert!(elapsed >= previous, "{elapsed:?} after {previous:?}");
                            previous = elapsed;
                        } else {
                            let lap = stopwatch.lap();
                            assert!(lap >= previous, "lap {lap:?} after {previous:?}");
                            laps += lap.0;
                            previous = NanoDuration(0);
                        }
                    }
                    let total = witness.elapsed();
                    assert!(laps <= total.0, "laps {laps} ns past the witness {total:?}");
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
        // The text buffer of a track holds its longest number.
        assert_eq!(
            TrackId::from_raw(u16::MAX).to_string().len(),
            TrackId::TEXT_BYTES
        );
        assert_eq!(SECONDS_PER_DAY, 86_400);
        assert_eq!(signed(NS_PER_SECOND), 1_000_000_000);
    }
}
