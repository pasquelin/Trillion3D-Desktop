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
    /// An entry taken out of the heap of the sleepers of a track, by its boundary.
    SleeperPop,
    /// A lookup in the registry of the command of a declaration sent by a system.
    DeclLookup,
    /// A look at the inbound queue of a track (its count), by node 1.
    InboundLook,
    /// A look at the inbound queue of a track at the end of its boundary, for calls its read left.
    LeftLook,
    /// A look at the queue of the reads node 2 finished (its count), by node 1.
    FinishedLook,
    /// An arrival of a sleeper taken out of the queue of a track, by its boundary.
    SleeperArrival,
    /// A track visited by a take of an envelope for its bit of room wanted.
    RoomVisit,
    /// A word of bits of room wanted read by a take of an envelope.
    RoomWordRead,
    /// A pop tried on the queue of the changes of players dated for a group, by node 1.
    DatedChangePop,
    /// A take of the lock of the overflow of the outbound queue to put an answer there.
    OverflowLock,
    /// A sync of the entries of a folder of the disk.
    FolderSync,
    /// A pass that puts the numbers a source started again after its last ones.
    RestartPass,
    /// The steps of a batch read, by node 1, for the documents they name while an undo is cut.
    WaitingBatchRead,
}

t3dd_base::define_choice_table!(pub(crate) Probe {
    FinishedPop,
    InboundPop,
    BoundaryClock,
    DatedVisit,
    OrderKey,
    ReadsLookup,
    RevisionWrite,
    GlobalFrontPop,
    SleeperPop,
    DeclLookup,
    InboundLook,
    LeftLook,
    FinishedLook,
    SleeperArrival,
    RoomVisit,
    RoomWordRead,
    DatedChangePop,
    OverflowLock,
    FolderSync,
    RestartPass,
    WaitingBatchRead
});

/// The number of probes.
const PROBES: usize = Probe::ALL.len();

thread_local! {
    static COUNTS: [Cell<u64>; PROBES] = const { [const { Cell::new(0) }; PROBES] };
}

/// Counts one `probe` on this thread.
pub(crate) fn count(probe: Probe) {
    COUNTS.with(|counts| {
        let cell = &counts[probe.rank()];
        cell.set(cell.get() + 1);
    });
}

/// What this thread counted of `probe` since its start.
pub(crate) fn counted(probe: Probe) -> u64 {
    COUNTS.with(|counts| counts[probe.rank()].get())
}
