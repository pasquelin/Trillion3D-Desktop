//! What the tests of the crate share.

use t3dd_base::Nanos;

use crate::record::InputRecord;
use crate::ring::InputRings;

/// What a test gives back: a failure is said by its message.
pub(crate) type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Fixed (structure): the looks a test gives a thread to end. Only a thread that never ends
/// reaches it: a slow machine does not change the result.
pub(crate) const LOOKS: usize = 100_000_000;

/// Every record a drain of `rings` at `now` hands over.
pub(crate) fn drained(rings: &mut InputRings, now: u64) -> Vec<InputRecord> {
    let mut seen = Vec::new();
    rings.drain(Nanos(now), &mut |record| seen.push(*record));
    seen
}
