//! For the tests: counts of the work the boundary and its neighbours do, on the thread that
//! does it, so that a test sees what a step with nothing to do skips. Compiled for the tests
//! only: the code it counts carries a counted call under `#[cfg(test)]`, nothing else.

use core::cell::Cell;

/// What a probe counts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Probe {
    /// A pop tried on the queue of the reads node 2 finished, by node 1.
    FinishedPop,
    /// A pop tried on the inbound queue of a track, by node 1.
    InboundPop,
    /// A read of the clock of the registry by node 1.
    BoundaryClock,
    /// An entry of the table of dated game actions visited by node 1.
    DatedVisit,
    /// A key of the order of a game action computed by node 1.
    OrderKey,
    /// A lookup of the table of reads of the world by node 1.
    ReadsLookup,
    /// A write of the revision of the players a track publishes.
    RevisionWrite,
    /// A pop tried on the head of the global queue by node S2.
    GlobalFrontPop,
    /// A pop tried on the list of the jobs asleep until a step, by a boundary.
    SleeperPop,
    /// A lookup in the registry of the command of a declaration sent by a system.
    DeclLookup,
    /// A lowering of the step of the sleepers of a track.
    SleepersLower,
    /// A look at the inbound queue of a track (its count), by node 1.
    InboundLook,
    /// A look at the queue of the reads node 2 finished (its count), by node 1.
    FinishedLook,
    /// A lookup of a track after a push on the list of the sleepers.
    SleepersTrackLookup,
}

/// The number of probes: one past the last.
const PROBES: usize = Probe::SleepersTrackLookup as usize + 1;

thread_local! {
    static COUNTS: [Cell<u64>; PROBES] = const { [const { Cell::new(0) }; PROBES] };
}

/// Counts one `probe` on this thread.
pub(crate) fn count(probe: Probe) {
    COUNTS.with(|counts| {
        let cell = &counts[probe as usize];
        cell.set(cell.get() + 1);
    });
}

/// What this thread counted of `probe` since its start.
pub(crate) fn counted(probe: Probe) -> u64 {
    COUNTS.with(|counts| counts[probe as usize].get())
}
