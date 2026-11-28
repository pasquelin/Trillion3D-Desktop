//! The wake of the log armed while the loop rests (`docs/design/frame.md` §3.10, amendments 1,
//! 3 and 13 point 92 (h), (i); `core.md` §3.5): when it goes to wait with no lot in flight and
//! no track awake — an output stage may still be due —, the conductor arms the wake of the log
//! itself, so that the first record written into an empty ring wakes it, and posts the drain of
//! the rings that already hold records; it disarms before it launches a lot again.
//!
//! **Why nothing is lost, on the memory model of the language.** Arming is the pattern of two
//! threads that each write their own word, then read the other's, a sequentially consistent
//! fence between the write and the read on both sides:
//!
//! | writer of a record (`t3dd_journal`) | the loop, or the drain at its end (`arm_at_rest`) |
//! |-------------------------------------|-----------------------------------------------------|
//! | marks its ring pending (a read-modify-write) | stores "wake armed" |
//! | full fence (`SeqCst`) | full fence (`SeqCst`) |
//! | reads "wake armed"; if set, takes it and wakes the loop | reads the marks of the rings (`any_ring_pending`) |
//!
//! The two fences are in one total order. If the writer's comes first, its mark is visible to
//! every read after the other fence: the ring is seen pending (or its mark already cleared by
//! a drain, which then took the record). If the arming's comes first, "wake armed" is visible
//! to the writer: it wakes the loop (or another writer took the mark and woke it). Both reads
//! finding the old value is what the fences forbid, on every target, not only on x86-64.
//!
//! A ring found pending: the loop disarms, posts the drain and sleeps all the same. The drain,
//! at its end, arms again by the same steps and posts itself again while a ring is still
//! pending, **only while the loop rests** (`RESTING`, which the conductor sets as it goes to
//! rest and clears before it launches a lot): a chain of drains never runs on into the play.
//! A drain already at work elsewhere makes this one arm without draining (no check of the
//! marks): a record written after that arming reads it and wakes the loop, one written before
//! is in a ring the drain at work takes, and a drain of this kind arms again at its own end. A
//! drain the queue refuses is said back to the loop, which tries again at its next wake and by
//! the retry of a refused lot, and counts it (`drains_refused`); the wake stays armed
//! meanwhile, so that a record into an empty ring still wakes it. The flag `RESTING` and the
//! wake of the log are the process's, as the log is: one loop rests on them.
//!
//! **What it costs.** Arming is one store, one fence and one relaxed load per ring, paid only
//! when the loop goes to wait at rest; leaving the rest is two stores. While it plays, the
//! writers read "wake armed" once at the first record after a drain, and nothing wakes. No
//! allocation, no lock, no wait.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use t3dd_base::Nanos;
use t3dd_tasks::{AttachedThread, Band, TaskContext, TaskKind, TaskPayload};

use super::wake::wake_track;
use crate::track::{SimTrack, TrackState, TrackTable};

/// What the arming of the wake at rest found. Public, with `arm_at_rest`, so that the race of
/// the arming against a writer is proven in a program of its own: the wake of the log is the
/// process's.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RestArming {
    /// No ring holds a record: the wake is armed; the first record written wakes the loop.
    Armed,
    /// A ring holds records written before or while it armed: the wake is disarmed, and the
    /// rings are to be drained.
    Pending,
}

/// Arms the wake of the log at rest: "wake armed" stored, a full fence, then the marks of the
/// rings read once more; a ring found pending disarms the wake (`RestArming::Pending`). A
/// record written while it arms is either found here or wakes the loop (see the module).
pub fn arm_at_rest() -> RestArming {
    // The store, then the full fence: `arm_idle_wake` does both.
    t3dd_journal::arm_idle_wake();
    if t3dd_journal::any_ring_pending() {
        t3dd_journal::disarm_idle_wake();
        RestArming::Pending
    } else {
        RestArming::Armed
    }
}

/// Whether the loop rests: set by the conductor as it goes to wait at rest, cleared before it
/// launches a lot; read by the drain before it arms or posts itself again.
static RESTING: AtomicBool = AtomicBool::new(false);

/// The drains posted at rest that the queue refused, the loop's and the chain's.
static DRAINS_REFUSED: AtomicU64 = AtomicU64::new(0);

/// The drains of the log posted at rest that the queue refused: tried again at the loop's next
/// wake.
pub fn drains_refused() -> u64 {
    DRAINS_REFUSED.load(Ordering::Relaxed)
}

/// The drain of the rings of the log posted by the loop at rest, a task of the band of
/// service (see the module).
pub(crate) static JOURNAL_DRAIN: TaskKind = TaskKind {
    name: "frame.journal_drain",
    run: drain_at_rest,
};

/// The body of `JOURNAL_DRAIN`.
fn drain_at_rest(ctx: &TaskContext<'_>, payload: TaskPayload) {
    if after_drain(t3dd_journal::drain().busy)
        && ctx
            .spawn_fixed(&JOURNAL_DRAIN, payload, Band::Service)
            .is_err()
    {
        refused();
    }
}

/// What a drain at rest does once it drained, or found another drain at work (`busy`): while
/// the loop rests, it arms the wake again (without the check of the marks when another drain
/// is at work), and says whether a ring found pending asks for the next drain. Nothing once
/// the loop plays.
fn after_drain(busy: bool) -> bool {
    if !RESTING.load(Ordering::Acquire) {
        return false;
    }
    if busy {
        t3dd_journal::arm_idle_wake();
        return false;
    }
    arm_at_rest() == RestArming::Pending
}

/// A drain the queue refused: counted, and the wake left armed, so that a record into an empty
/// ring still wakes the loop, which drains at that wake.
fn refused() {
    DRAINS_REFUSED.fetch_add(1, Ordering::Relaxed);
    t3dd_journal::arm_idle_wake();
}

/// The rest of the conductor: whether it rests, and how many tracks are awake, the count kept
/// as their states change, and counted again once only after a change made from outside.
#[derive(Default, Debug)]
pub(crate) struct Rest {
    resting: bool,
    awake: usize,
    recount: bool,
}

impl Rest {
    /// A track went from `before` to `after`: the count of the tracks awake follows.
    #[inline]
    pub(crate) fn moved(&mut self, before: TrackState, after: TrackState) {
        match (before == TrackState::Awake, after == TrackState::Awake) {
            (true, false) => self.awake = self.awake.saturating_sub(1),
            (false, true) => self.awake = self.awake.saturating_add(1),
            _ => {}
        }
    }

    /// `track` leaves its sleep at real instant `now` (`wake_track`), the count following:
    /// gives the steps it skipped.
    #[inline]
    pub(crate) fn wake(&mut self, track: &mut SimTrack, now: Nanos) -> u64 {
        let before = track.state;
        let slept = wake_track(track, now);
        self.moved(before, track.state);
        slept
    }

    /// The states of the tracks may have changed from outside (a track added, the table lent):
    /// they are counted again at the next wait.
    #[inline]
    pub(crate) fn recount(&mut self) {
        self.recount = true;
    }

    /// Before the conductor waits, with `in_flight` lots out over `tracks`: with no lot in
    /// flight and no track awake, it rests — the wake of the log armed, or the drain of the
    /// rings that hold records posted through `attached`. Whether a drain was refused: the
    /// conductor then tries again by the retry of a refused lot.
    pub(crate) fn before_wait(
        &mut self,
        in_flight: usize,
        tracks: &TrackTable,
        attached: &mut AttachedThread,
    ) -> bool {
        if core::mem::take(&mut self.recount) {
            self.awake = tracks
                .iter()
                .filter(|(_, track)| track.state == TrackState::Awake)
                .count();
        }
        if in_flight > 0 || self.awake > 0 {
            return false;
        }
        self.resting = true;
        RESTING.store(true, Ordering::Release);
        if arm_at_rest() == RestArming::Pending
            && attached
                .spawn_fixed(&JOURNAL_DRAIN, TaskPayload::default(), Band::Service)
                .is_err()
        {
            refused();
            return true;
        }
        false
    }

    /// The conductor wakes, before it may launch a lot: one that rested disarms the wake, so
    /// that no record wakes it while its lots run, and stops the chain of drains.
    #[inline]
    pub(crate) fn leave(&mut self) {
        if core::mem::take(&mut self.resting) {
            RESTING.store(false, Ordering::Release);
            t3dd_journal::disarm_idle_wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    use std::task::{Wake, Waker};

    use super::{RESTING, after_drain};

    /// Counts the wakes of the loop.
    struct CountedWakes(AtomicU32);

    impl Wake for CountedWakes {
        fn wake(self: Arc<Self>) {
            self.wake_by_ref();
        }

        fn wake_by_ref(self: &Arc<Self>) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Drains the rings until none holds a record.
    fn drained() {
        while t3dd_journal::any_ring_pending() {
            let _ = t3dd_journal::drain();
        }
    }

    /// While the loop rests, a drain arms the wake again at its end: the next record into an
    /// empty ring wakes the loop. Once it plays, a drain arms nothing: a record wakes no one.
    /// The only test of this program that gives the log its waker, the process's.
    #[test]
    fn rest_drain_rearms_and_stops_at_play() {
        let wakes = Arc::new(CountedWakes(AtomicU32::new(0)));
        assert!(t3dd_journal::set_idle_waker(Waker::from(Arc::clone(&wakes))).is_ok());
        let woken = || wakes.0.load(Ordering::Relaxed);

        // At rest, a ring pending: the drain takes it and arms; a record then wakes the loop.
        RESTING.store(true, Ordering::Release);
        t3dd_journal::journal!(info, "test.rest", "pending before the drain");
        while after_drain(t3dd_journal::drain().busy) {}
        let before = woken();
        t3dd_journal::journal!(info, "test.rest", "after the drain, at rest");
        assert!(woken() > before, "the drain at rest did not arm the wake");

        // At play: the wake disarmed, a drain arms nothing.
        RESTING.store(false, Ordering::Release);
        t3dd_journal::disarm_idle_wake();
        drained();
        assert!(!after_drain(t3dd_journal::drain().busy));
        let before = woken();
        t3dd_journal::journal!(info, "test.rest", "after the drain, at play");
        assert_eq!(woken(), before, "a drain at play armed the wake");
        drained();
    }
}
