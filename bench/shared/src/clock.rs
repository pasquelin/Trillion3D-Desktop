//! The step of the clock every timing of a bench reads (`Instant`): what it moves by. The noise
//! rule (`noise.rs`) reads it: two values that never move and part by one step at most are not
//! told apart. One function, for every bench that needs it.
//!
//! On a clock finer than the time a read takes, no read in a row sees it change by one step:
//! what this measures is then the interval between two distinct reads, the finest gap a bench
//! can see, which is what the noise rule needs. Read on every machine, never assumed (DEC-148).

use std::time::Instant;

/// Fixed (math): the midpoint between one step of the clock and two. A change of the clock at
/// most this many times the smallest change seen is one step; above, the reader missed a step
/// (taken off its core, or a read longer than a step). A clock of 24 MHz read in nanoseconds
/// changes by 41 or 42 ns, two steps by 83: any factor between the two would do, and the
/// midpoint keeps the farthest from both. The noise rule reads it too: a gap between
/// two medians under this many steps is one step at most. Public, for a bench that reads the
/// step its own way.
pub const ONE_STEP_FACTOR: f64 = 1.5;

/// Setting default (dev.bench.clock_step_changes): the changes of the clock a bench gives
/// [`clock_step_ns`] when it has no reason of its own to give another, 1 000: enough to see both
/// readings of a step that is not a whole number of nanoseconds (41 and 42 ns for 41.67 at
/// 24 MHz) many times over, so that their mean is the step; the read lasts that many steps at
/// least (about 42 µs at a step of 41.67 ns), once, out of what is measured. A bench that wants
/// the mean to a finer share of a nanosecond gives more (`prep-ordonnanceur`'s probe, 10 000).
pub const DEFAULT_CLOCK_STEP_CHANGES: u64 = 1000;

/// Setting bound (dev.bench.clock_step_changes): the fewest changes, one: none reads no step.
pub const LEAST_CLOCK_STEP_CHANGES: u64 = 1;

/// Setting bound (dev.bench.clock_step_changes): the most changes, a million. [`clock_step_ns`]
/// reserves eight bytes for each change before it reads the clock (8 MB at this bound) and reads
/// it at least that many steps (about 42 ms at a step of 41.67 ns); the mean is the step long
/// before it. A value far past it, a slip of the keyboard, would ask for gigabytes (8 GB at a
/// thousand times the bound) after the wait and the build of a bench: it is refused at its start
/// instead.
pub const MOST_CLOCK_STEP_CHANGES: u64 = 1_000_000;

/// The step of `Instant`, in ns: the clock read in a row until it has changed `changes` times,
/// then the mean of the changes of one step (`step_of`). A clock whose step is not a whole
/// number of nanoseconds (41.67 ns at 24 MHz) reads 41 or 42: their mean is its step, which a
/// smallest change would understate. On a clock finer than a read, the interval between two
/// distinct reads. `None` when `changes` is zero.
pub fn clock_step_ns(changes: u64) -> Option<f64> {
    // Room for every change before the first read: no reallocation while the clock is read (a
    // bench may read the step in a process whose memory it measures next).
    let mut seen = Vec::with_capacity(usize::try_from(changes).unwrap_or(0));
    let mut last = Instant::now();
    for _ in 0..changes {
        let mut now = Instant::now();
        while now == last {
            now = Instant::now();
        }
        // A change of the clock between two reads in a row is far under 2^53 ns: exact.
        seen.push(now.duration_since(last).as_nanos() as f64);
        last = now;
    }
    step_of(&mut seen)
}

/// [`clock_step_ns`] for a program that cannot go on without the step: refused, as its message
/// says, when no change is asked (`changes` zero). The one writing of that refusal.
pub fn clock_step_or_refusal(changes: u64) -> Result<f64, String> {
    clock_step_ns(changes)
        .ok_or_else(|| "the step of the clock was not read: no change asked".into())
}

/// The step of a clock from the `changes` (ns) seen between successive distinct reads: the mean
/// of those of one step (at most [`ONE_STEP_FACTOR`] times the smallest); `None` without one.
fn step_of(changes: &mut [f64]) -> Option<f64> {
    changes.sort_by(f64::total_cmp);
    let smallest = *changes.first()?;
    let single = &changes[..changes.partition_point(|c| *c <= smallest * ONE_STEP_FACTOR)];
    Some(crate::mean(single))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_step_is_the_mean_of_the_changes_of_one_step() {
        // A clock of 24 MHz read in ns: 41, 42, 42, and once two steps (83), left out.
        let step = step_of(&mut [42.0, 41.0, 83.0, 42.0]);
        assert!(
            step.is_some_and(|s| (s - 125.0 / 3.0).abs() < 1e-9),
            "{step:?}"
        );
        assert_eq!(step_of(&mut []), None);
        assert!(clock_step_ns(100).is_some_and(|step| step > 0.0));
        assert_eq!(clock_step_ns(0), None);
    }
}
