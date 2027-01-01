//! The time of the engine: whole nanoseconds and indices, never accumulated in floating
//! point, so that a replay at a fixed step stays exact; the clock of the instants, and the
//! stopwatch of one thread.

use core::fmt;
use core::marker::PhantomData;
use std::rc::Rc;
use std::sync::OnceLock;

use crate::units::{NS_PER_MS, NS_PER_SECOND, NS_PER_US};

/// Fixed (math): seconds in a minute, written once for the crate.
pub(crate) const SECONDS_PER_MINUTE: u64 = 60;
/// Fixed (math): minutes in an hour.
pub(crate) const MINUTES_PER_HOUR: u64 = 60;
/// Fixed (math): hours in a day.
pub(crate) const HOURS_PER_DAY: u64 = 24;
/// Fixed (math): seconds in an hour.
pub(crate) const SECONDS_PER_HOUR: u64 = SECONDS_PER_MINUTE * MINUTES_PER_HOUR;
/// Fixed (math): seconds in a day.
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

/// Fixed (math): nanoseconds in a second, signed, once for the crate: the counts of a
/// `RationalTime` and the dates run before zero too.
pub(crate) const NS_PER_SECOND_SIGNED: i64 = signed(NS_PER_SECOND);

/// An instant of the engine, in nanoseconds since the monotonic clock started.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct Nanos(pub u64);

impl Nanos {
    /// The time from `earlier` to this instant; zero when `earlier` is later.
    #[inline]
    pub const fn saturating_since(self, earlier: Nanos) -> NanoDuration {
        NanoDuration(self.0.saturating_sub(earlier.0))
    }

    /// The instant `duration` after this one, held at `u64::MAX` nanoseconds.
    #[inline]
    pub const fn saturating_add(self, duration: NanoDuration) -> Nanos {
        Nanos(self.0.saturating_add(duration.0))
    }
}

/// A duration, in nanoseconds.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct NanoDuration(pub u64);

impl NanoDuration {
    /// `ms` milliseconds, held at `u64::MAX` nanoseconds.
    #[inline]
    pub const fn from_millis(ms: u64) -> Self {
        Self(ms.saturating_mul(NS_PER_MS))
    }

    /// `us` microseconds, held at `u64::MAX` nanoseconds.
    #[inline]
    pub const fn from_micros(us: u64) -> Self {
        Self(us.saturating_mul(NS_PER_US))
    }

    /// The nanoseconds of `duration`, held at `u64::MAX`: 2^64 nanoseconds are more than
    /// 584 years.
    #[inline]
    pub const fn from_duration(duration: core::time::Duration) -> Self {
        // Widening cast: a part of a second, below 10^9, fits any `u64`.
        let part = duration.subsec_nanos() as u64;
        match duration.as_secs().checked_mul(NS_PER_SECOND) {
            Some(whole) => Self(whole.saturating_add(part)),
            None => Self(u64::MAX),
        }
    }
}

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
pub struct TrackId(TrackNumber);

/// The integer of the number of a track, written once: the count of numbers follows from it.
type TrackNumber = u16;

impl TrackId {
    /// Fixed (structure): how many numbers a track may take, one per value of its integer. A
    /// table indexed by the number of a track holds this many places, and no track is ever
    /// past it.
    pub const NUMBERS: usize = 1 << TrackNumber::BITS;

    /// The main track: the first a host opens, the one that accepts the global commands. The one
    /// writing of its number.
    pub const MAIN: Self = Self(0);

    /// A track from its number, as handed out by the frame loop.
    #[inline]
    pub const fn from_raw(raw: TrackNumber) -> Self {
        Self(raw)
    }

    /// The number of the track.
    #[inline]
    pub const fn to_raw(self) -> TrackNumber {
        self.0
    }
}

impl fmt::Display for TrackId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

/// The source of the instants of the clock: the monotonic clock of the system through the
/// standard library; in the browser only, where it panics, `quanta` on the clock of the page.
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
type ClockReading = std::time::Instant;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
type ClockReading = quanta::Instant;

/// A reading of the source of the instants of the clock, the one place the clock reads it;
/// a wrapper the compiler inlines, which costs nothing of its own. Under the analysis for the
/// web, which judges the host side too when a crate of macros depends on this one, that side
/// states that it expects the clock of the system refused there.
#[cfg_attr(
    all(
        t3dd_web_analysis,
        not(all(target_arch = "wasm32", target_os = "unknown"))
    ),
    expect(
        clippy::disallowed_methods,
        reason = "the host side of the clock of the engine itself: never compiled for the browser"
    )
)]
#[inline]
fn read_clock() -> ClockReading {
    ClockReading::now()
}

/// The clock of the instants of the engine: every instant compared or sorted across
/// threads (a record of the journal, an event, an image, a reading of the wall clock, any
/// `Nanos`). A reading taken on a thread after another thread published its own is never
/// lower: it reads the monotonic clock of the system, through `std::time::Instant`. It
/// starts no thread and calibrates nothing; a copy reads the same origin. To time a
/// duration on one thread at the cost of a counter read, see `ThreadStopwatch`.
///
/// In the browser (`wasm32-unknown-unknown`), where `std::time::Instant` panics, it reads
/// `quanta` on the clock of the page instead. Each thread of the browser has its own page
/// clock with its own origin, so readings from two threads are not yet comparable there;
/// a web export that runs several threads must give them one origin first.
#[derive(Clone, Copy, Debug)]
pub struct MonotonicClock {
    origin: ClockReading,
}

impl MonotonicClock {
    /// Starts the clock: takes the origin of `Nanos`.
    pub fn start() -> Self {
        Self {
            origin: read_clock(),
        }
    }

    /// The time since the origin. Never lower than a reading published earlier, on any
    /// thread.
    #[inline]
    pub fn now(&self) -> Nanos {
        Nanos(NanoDuration::from_duration(read_clock().saturating_duration_since(self.origin)).0)
    }
}

/// The counter of the processor through `quanta`, calibrated once per process by
/// `ThreadStopwatch::calibrate`; empty until its end, when a stopwatch reads the clock of the
/// system.
static COUNTER: OnceLock<quanta::Clock> = OnceLock::new();

/// The stopwatch of one thread: a duration measured on the thread that started it, at the
/// cost of one read of the counter of the processor through `quanta`. Those reads are not
/// ordered with memory, so they never leave their thread: the stopwatch gives durations
/// only, never an instant, and it is neither `Send` nor `Sync`, so the compiler refuses to
/// move or share it to another thread. A duration it gives may be published freely. For
/// profiling, inner timings, a wait bounded in time.
///
/// The counter is calibrated by `calibrate`, which a host runs in the background. Until its end,
/// a stopwatch started reads the clock of the system, which is as right and a little slower. A
/// stopwatch keeps the clock it started with for its whole life, so no duration mixes two clocks.
///
/// ```
/// use t3dd_base::ThreadStopwatch;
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
    started: Started,
    /// Neither `Send` nor `Sync`: its readings never meet another thread's. A marker of
    /// size zero: no counted reference is ever made, only its two missing traits are kept.
    _one_thread: PhantomData<Rc<()>>,
}

/// Where a stopwatch started, with the clock it reads until its end.
#[derive(Clone, Copy, Debug)]
enum Started {
    /// On the counter of the processor, calibrated: its raw reading, scaled once, in the
    /// duration.
    Counter(&'static quanta::Clock, u64),
    /// On the clock of the system: the counter was not calibrated yet.
    System(ClockReading),
}

impl Started {
    /// A reading now: of `counter` when it is given, else of the clock of the system.
    #[inline]
    fn now(counter: Option<&'static quanta::Clock>) -> Self {
        match counter {
            Some(counter) => Self::Counter(counter, counter.raw()),
            None => Self::System(read_clock()),
        }
    }

    /// The time since this reading, held at zero, and a reading now: both of the same clock.
    #[inline]
    fn until_now(self) -> (NanoDuration, Self) {
        match self {
            Self::Counter(counter, from) => {
                let now = counter.raw();
                // Zero when `now` is not past `from`.
                let time = NanoDuration(counter.delta_as_nanos(from, now));
                (time, Self::Counter(counter, now))
            }
            Self::System(from) => {
                let now = read_clock();
                let time = NanoDuration::from_duration(now.saturating_duration_since(from));
                (time, Self::System(now))
            }
        }
    }
}

impl ThreadStopwatch {
    /// Calibrates the counter, once per process: up to a few hundred milliseconds of work on the
    /// calling thread. A host runs it as a task of service: never on the path of its start, never
    /// in a frame. The stopwatches started after its end read the counter. A later call costs one
    /// read; a processor without a stable counter keeps the clock of the system.
    pub fn calibrate() {
        let _counter = COUNTER.get_or_init(quanta::Clock::new);
    }

    /// Whether `calibrate` ended in this process.
    pub fn calibrated() -> bool {
        COUNTER.get().is_some()
    }

    /// Starts the stopwatch on this thread: one read of the counter, or of the clock of the
    /// system until the counter is calibrated. Never calibrates.
    #[inline]
    pub fn start() -> Self {
        Self::start_on(COUNTER.get())
    }

    /// `start`, on `counter` when it is given, else on the clock of the system.
    #[inline]
    fn start_on(counter: Option<&'static quanta::Clock>) -> Self {
        Self {
            started: Started::now(counter),
            _one_thread: PhantomData,
        }
    }

    /// The time since `start` or the last `lap`; held at zero, never negative.
    #[inline]
    pub fn elapsed(&self) -> NanoDuration {
        self.started.until_now().0
    }

    /// The time since `start` or the last `lap`, then restarts from that same reading.
    #[inline]
    pub fn lap(&mut self) -> NanoDuration {
        let (lap, now) = self.started.until_now();
        self.started = now;
        lap
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    #[test]
    fn durations_convert_with_one_saturation() {
        assert_eq!(NanoDuration::from_millis(1), NanoDuration(1_000_000));
        assert_eq!(NanoDuration::from_micros(1), NanoDuration(1_000));
        assert_eq!(NanoDuration::from_millis(u64::MAX), NanoDuration(u64::MAX));
        assert_eq!(NanoDuration::from_micros(u64::MAX), NanoDuration(u64::MAX));
        assert_eq!(
            NanoDuration::from_duration(core::time::Duration::MAX),
            NanoDuration(u64::MAX)
        );
        assert_eq!(
            NanoDuration::from_duration(core::time::Duration::from_nanos(7)),
            NanoDuration(7)
        );
        assert_eq!(
            NanoDuration::from_duration(core::time::Duration::new(3, 5)),
            NanoDuration(3_000_000_005)
        );
        // Just past 2^64 nanoseconds: the seconds fit, their sum with the part does not.
        let past = core::time::Duration::new(u64::MAX / NS_PER_SECOND, 999_999_999);
        assert_eq!(NanoDuration::from_duration(past), NanoDuration(u64::MAX));
    }

    #[test]
    fn an_instant_plus_a_duration_saturates() {
        assert_eq!(Nanos(5).saturating_add(NanoDuration(7)), Nanos(12));
        assert_eq!(
            Nanos(u64::MAX - 1).saturating_add(NanoDuration(2)),
            Nanos(u64::MAX)
        );
        assert_eq!(Nanos(9).saturating_add(NanoDuration(0)), Nanos(9));
    }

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
        // On each of its two clocks.
        never_goes_back(None);
        never_goes_back(Some(COUNTER.get_or_init(quanta::Clock::new)));
    }

    fn never_goes_back(counter: Option<&'static quanta::Clock>) {
        std::thread::scope(|scope| {
            for _ in 0..THREADS {
                scope.spawn(|| {
                    let witness = ThreadStopwatch::start_on(counter);
                    let mut stopwatch = ThreadStopwatch::start_on(counter);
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
        assert_eq!(TrackId::from_raw(u16::MAX).to_string(), "65535");
        assert_eq!(SECONDS_PER_DAY, 86_400);
        assert_eq!(signed(NS_PER_SECOND), 1_000_000_000);
    }

    #[test]
    fn every_number_of_a_track_is_under_the_count() {
        let last = usize::from(TrackId::from_raw(u16::MAX).to_raw());
        assert_eq!(TrackId::NUMBERS, last + 1);
        assert_eq!(TrackId::NUMBERS, 65_536);
    }
}
