//! What the tests of the crate share.

use t3dd_base::Nanos;
use t3dd_tasks::test_support::start_without_workers;
use t3dd_tasks::{NativeThreads, Scheduler};
use t3dd_topology::test_support::one_level_machine;

use crate::devices::{AttachedDevice, DeviceKind, InputPath};
use crate::record::InputRecord;
use crate::ring::{EventTime, InputRings, ProducerRing};

use t3dd_base::test_support::{Outcome, TEST_WAIT_LIMIT, until_within};

/// Waits until `done` says true, the thread yielding between two looks, at most
/// `TEST_WAIT_LIMIT`: whether it came. Only a fact that never comes reaches the bound: a slow
/// machine does not change the result.
pub(crate) fn until(mut done: impl FnMut() -> bool) -> bool {
    until_within(TEST_WAIT_LIMIT, core::time::Duration::ZERO, &mut done)
}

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

/// A device of `kind` named `name`, attached by `ring` for `window`, received at `ns`.
pub(crate) fn attached(
    ring: &mut ProducerRing,
    kind: DeviceKind,
    path: InputPath,
    name: &str,
    window: u32,
    ns: u64,
) -> Outcome<AttachedDevice> {
    Ok(ring
        .attach(
            kind,
            path,
            t3dd_collections::intern(name)?,
            window,
            EventTime::received(Nanos(ns)),
        )
        .map_err(|refusal| format!("{refusal:?}"))?)
}
