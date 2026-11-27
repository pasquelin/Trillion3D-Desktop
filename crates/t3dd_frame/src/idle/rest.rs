//! The wake of the log armed while the loop rests (`docs/design/frame.md` §3.10, amendments 1
//! and 3; `core.md` §3.5): no lot in flight and no track that plays, the conductor arms the
//! wake before it sleeps, so that the first record written into an empty ring wakes it, and
//! posts the drain of the rings that already hold records.
//!
//! **Why nothing is lost, on the memory model of the language.** It is the pattern of two
//! threads that each write their own word, then read the other's, a sequentially consistent
//! fence between the write and the read on both sides:
//!
//! | writer of a record (`t3dd_journal`) | loop (`arm_at_rest`) |
//! |-------------------------------------|----------------------|
//! | marks its ring pending (a read-modify-write) | stores "wake armed" |
//! | full fence (`SeqCst`) | full fence (`SeqCst`) |
//! | reads "wake armed"; if set, takes it and wakes the loop | reads the marks of the rings (`any_ring_pending`) |
//!
//! The two fences are in one total order. If the writer's comes first, its mark is visible
//! to every read after the loop's fence: the loop sees the ring pending. If the loop's comes
//! first, "wake armed" is visible to the writer's read: the writer wakes the loop. Either way
//! the record is seen or wakes; both reads finding the old value is what the fences forbid,
//! on every target, not only on x86-64. A record written into a ring already pending wakes no
//! one: the drain that empties the ring takes it, and the drain arms the wake again when it
//! ends, by the same steps, so a record it left behind is seen too.
//!
//! **What it costs.** Arming is one store, one fence and one relaxed load per ring, paid only
//! when the loop goes to rest; while it plays, the writers read "wake armed" once at the first
//! record after a drain, and nothing wakes. No allocation, no lock, no wait.

use t3dd_tasks::{AttachedThread, Band, TaskContext, TaskKind, TaskPayload};

/// What the arming of the wake at rest found.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RestArming {
    /// No ring holds a record: the wake is armed, the loop may sleep; the first record written
    /// wakes it.
    Armed,
    /// A ring holds records written before or while it armed: the wake is disarmed, and the
    /// rings are to be drained before the loop rests.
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

/// The drain of the rings of the log posted by the loop at rest, a task of the band of
/// service: it drains, then arms the wake again for the loop, which sleeps meanwhile; a ring
/// found pending again posts the next drain. A drain already at work returns at once and arms
/// at its own end.
pub static JOURNAL_DRAIN: TaskKind = TaskKind {
    name: "frame.journal_drain",
    run: drain_at_rest,
};

/// The body of `JOURNAL_DRAIN`.
fn drain_at_rest(ctx: &TaskContext<'_>, payload: TaskPayload) {
    if t3dd_journal::drain().busy {
        return;
    }
    if arm_at_rest() == RestArming::Pending
        && ctx
            .spawn_fixed(&JOURNAL_DRAIN, payload, Band::Service)
            .is_err()
    {
        armed_without_drain();
    }
}

/// A drain refused by a full reserve or queue: the wake stays armed, so that the next record
/// into an empty ring still wakes the loop; the records pending wait for the drain of that
/// wake.
fn armed_without_drain() {
    t3dd_journal::arm_idle_wake();
}

/// Whether the conductor rests, its wake of the log armed or its drain posted: set when it
/// goes to rest, taken when it launches a lot again.
#[derive(Default, Debug)]
pub(crate) struct Rest {
    resting: bool,
}

impl Rest {
    /// Before the conductor waits: when no lot is in flight and no track plays (`resting`),
    /// arms the wake of the log, or posts the drain of the rings that hold records, through
    /// `attached`. Nothing otherwise.
    pub(crate) fn before_wait(&mut self, resting: bool, attached: &mut AttachedThread) {
        if !resting {
            return;
        }
        self.resting = true;
        if arm_at_rest() == RestArming::Pending
            && attached
                .spawn_fixed(&JOURNAL_DRAIN, TaskPayload::default(), Band::Service)
                .is_err()
        {
            armed_without_drain();
        }
    }

    /// After a cycle that launched `launched` lots: a conductor that rested disarms the wake,
    /// so that no record wakes it while its lots run.
    pub(crate) fn after_cycle(&mut self, launched: u32) {
        if launched > 0 && core::mem::take(&mut self.resting) {
            t3dd_journal::disarm_idle_wake();
        }
    }
}
