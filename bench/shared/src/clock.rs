//! The step of the clock every timing of a bench reads (`Instant`): the smallest gap it moves by.
//! The noise rule (`noise.rs`) reads it: two values that never move and part by one step at most
//! are not told apart. One function, for every bench that needs it.

use std::time::Instant;

/// The smallest step of `Instant`, in ns, over `tries` readings: each reads the clock, then reads
/// it again until it moves; `None` when `tries` is zero.
pub fn clock_step_ns(tries: u64) -> Option<f64> {
    (0..tries)
        .map(|_| {
            let first = Instant::now();
            let mut next = Instant::now();
            while next == first {
                next = Instant::now();
            }
            next.duration_since(first).as_nanos()
        })
        .min()
        // A step of the clock is far under 2^53 ns: the conversion is exact.
        .map(|step| step as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_moves_by_a_step_above_zero() {
        assert!(clock_step_ns(100).is_some_and(|step| step > 0.0));
        assert_eq!(clock_step_ns(0), None);
    }
}
