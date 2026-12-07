//! Pure computation that occupies a core: an arithmetic loop on registers, no allocation, no
//! memory traffic beyond its own stack, no system call. The load threads of part A run it
//! until told to stop; the loaded waker of part B runs it for a set time.

use bench_runner::busy_round;
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Rounds of the loop between two looks at the stop flag or at the clock: a few microseconds,
/// so that a stop is seen at once and the clock is not read often enough to matter.
pub const ROUNDS_PER_LOOK: u32 = 4096;

fn rounds(mut x: u64) -> u64 {
    for _ in 0..ROUNDS_PER_LOOK {
        x = busy_round(x);
    }
    black_box(x)
}

/// Computes until `stop` is set; returns the number of looks, so that nothing is dropped.
pub fn until(stop: &AtomicBool, seed: u64) -> u64 {
    let mut x = seed;
    let mut looks = 0u64;
    while !stop.load(Ordering::Relaxed) {
        x = rounds(x);
        looks += 1;
    }
    black_box(x) ^ looks
}

/// Computes for `duration`, give or take one look.
pub fn during(duration: Duration, seed: u64) -> u64 {
    let end = Instant::now() + duration;
    let mut x = seed;
    while Instant::now() < end {
        x = rounds(x);
    }
    black_box(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_load_stops_when_told() {
        let stop = AtomicBool::new(true);
        // Already told: it looks once and stops.
        assert_eq!(until(&stop, 3), 3);
        let start = Instant::now();
        during(Duration::from_millis(2), 1);
        assert!(start.elapsed() >= Duration::from_millis(2));
    }
}
