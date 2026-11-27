//! A deadline asked in simulated time (`docs/design/frame.md` §3.10, DEC-116): a duration
//! turned into a step by the rate anchor in effect when it is asked, so that "in half a
//! second" is the same instant at 60, 120 or 144 steps a second.

use t3dd_base::TickIndex;

use crate::clock::{RateAnchor, SimInstant, tick_at, tick_start};

/// The first step whose start is at or after `from + duration_ns`, under `anchor`: the step a
/// system that asks, at the instant `from`, to be called back after `duration_ns` simulated
/// nanoseconds is called back at. Integer arithmetic, exact, the same on every machine and at
/// every replay; a deadline already asked keeps its step when the rate changes later. An
/// instant past 2⁶⁴ − 1 ns stays at that bound.
#[inline]
pub fn tick_after_duration(anchor: RateAnchor, from: SimInstant, duration_ns: u64) -> TickIndex {
    let at = SimInstant(from.0.saturating_add(duration_ns));
    // The last step that starts at or before `at`: it is the one when it starts at `at`,
    // otherwise the next one is the first to start after it.
    let last = tick_at(anchor, at);
    if tick_start(anchor, last) >= at {
        last
    } else {
        TickIndex(last.0.saturating_add(1))
    }
}
