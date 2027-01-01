//! The stopwatch before, across and after the calibration of its counter. A program of its own:
//! the calibration is made once per process.

use std::time::{Duration, Instant};

use t3dd_base::ThreadStopwatch;

/// Fixed (test): the time measured across the calibration, far over the noise of a read.
const MEASURED: Duration = Duration::from_millis(5);

/// Faults seen failing: `start` calibrates the counter itself; a measure begun on the clock of the
/// system is ended on the counter.
#[test]
fn a_measure_begun_before_the_calibration_ends_on_its_own_clock() {
    let outer = Instant::now();
    let mut across = ThreadStopwatch::start();
    let early = across.elapsed();
    assert!(
        !ThreadStopwatch::calibrated(),
        "a stopwatch never calibrates the counter"
    );
    std::thread::sleep(MEASURED);
    ThreadStopwatch::calibrate();
    assert!(ThreadStopwatch::calibrated());
    let least = u64::try_from(MEASURED.as_nanos()).unwrap_or(u64::MAX);
    let most = |since: Instant| u64::try_from(since.elapsed().as_nanos()).unwrap_or(u64::MAX);
    let elapsed = across.elapsed();
    let lap = across.lap();
    assert!(
        early <= elapsed && elapsed <= lap,
        "{early:?} {elapsed:?} {lap:?}"
    );
    assert!(
        least <= lap.0 && lap.0 <= most(outer),
        "{lap:?} across the calibration"
    );
    // The laps that follow, still on the clock it started with.
    let again = Instant::now();
    let second = across.lap();
    assert!(second.0 <= most(outer), "{second:?}");
    // A stopwatch started now reads the counter, and measures the same time.
    let after = ThreadStopwatch::start();
    std::thread::sleep(MEASURED);
    let measured = after.elapsed();
    // The counter is calibrated to a few millionths: half the time asked is far below its error.
    assert!(
        least / 2 <= measured.0 && measured.0 <= most(again).saturating_mul(2),
        "{measured:?} after the calibration"
    );
}
