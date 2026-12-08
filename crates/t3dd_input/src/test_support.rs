//! What the tests of the crate share.

use t3dd_base::Nanos;
use t3dd_tasks::test_support::start_without_workers;
use t3dd_tasks::{NativeThreads, Scheduler};
use t3dd_topology::test_support::one_level_machine;

use crate::record::InputRecord;
use crate::ring::InputRings;

/// What a test gives back: a failure is said by its message.
pub(crate) type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Fixed (structure): the looks a test gives a thread to end. Only a thread that never ends
/// reaches it: a slow machine does not change the result.
pub(crate) const LOOKS: usize = 100_000_000;

/// Fixed (structure): the cores of the machine given to a trial of the producers.
const PRODUCER_TRIAL_CORES: u16 = 2;

/// A scheduler that starts no worker, on a machine given rather than read: a trial that needs
/// only the dedicated threads of its producers.
pub(crate) fn threads_only_scheduler() -> Outcome<Scheduler> {
    Ok(start_without_workers(
        &one_level_machine(PRODUCER_TRIAL_CORES),
        Box::new(NativeThreads),
    )?)
}

/// Every record a drain of `rings` at `now` hands over.
pub(crate) fn drained(rings: &mut InputRings, now: u64) -> Vec<InputRecord> {
    let mut seen = Vec::new();
    rings.drain(Nanos(now), &mut |record| seen.push(*record));
    seen
}
