//! The wake of the log armed while the loop rests (`docs/design/frame.md` §3.10; `core.md`
//! §3.5): when it goes to wait with no lot in flight and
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
//! | marks its ring pending (a read-modify-write) | sets "wake armed" by an exchange |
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
//! pending, **only while the loop rests** (`REST_TURNS` odd: no track of the loop awake, the
//! count raised by the conductor as it goes to rest after play, and again as soon as one of its
//! tracks is awake again, before any lot of steps leaves): a chain of drains never runs on into
//! the play. A drain already at work elsewhere makes this one arm without draining (no check of
//! the marks): a record written after that arming reads it and wakes the loop, one written before
//! is in a ring the drain at work takes, and a drain of this kind arms again at its own end. A
//! drain the queue refuses is counted (`drains_refused`). Refused to the loop, the loop tries
//! again by the retry of a refused lot, the wake armed meanwhile, so that a record into an
//! empty ring still wakes it. Refused to a drain that posts the next one, the drain wakes the
//! loop (`RESTING_LOOP`), which goes through its arming again at once: no record stays
//! unwritten for want of a wake. The count `REST_TURNS`, the wake of the loop and the wake of
//! the log are the process's, as the log is: one loop rests on them. `rest_turns` reads the
//! count for whoever spaces its work at rest: a reader that keeps the count of its last reading
//! knows the loop rested through the whole interval when the count is odd and unchanged.
//!
//! **What it costs.** At rest, each wait arms — an exchange of the word, the fence, one relaxed
//! load per ring —, and the cycle after it disarms — a relaxed load and an exchange: two
//! exchanges per image when an output stage keeps the loop busy at rest. `REST_TURNS` is raised
//! only when the loop goes from play to rest or back. While it plays, the writers read "wake
//! armed" once at the first record after a drain, and nothing wakes. No allocation, no lock, no
//! wait.

use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

use t3dd_base::Nanos;
use t3dd_tasks::{AttachedThread, Band, TaskContext, TaskKind, TaskPayload};

use super::wake::wake_track;
use crate::conductor::WakeHandle;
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

/// Arms the wake of the log at rest: "wake armed" set by an exchange of the word of the wake, a
/// full fence, then the marks of the rings read once more; a ring found pending disarms the
/// wake (`RestArming::Pending`). A record written while it arms is either found here or wakes
/// the loop (see the module).
pub fn arm_at_rest() -> RestArming {
    // The exchange that sets "armed", then the full fence: `arm_idle_wake` does both.
    t3dd_journal::arm_idle_wake();
    if t3dd_journal::any_ring_pending() {
        t3dd_journal::disarm_idle_wake();
        RestArming::Pending
    } else {
        RestArming::Armed
    }
}

/// The turns of the rest of the loop: raised by one by the conductor as it goes to wait at rest
/// after play, and again as soon as one of its tracks is awake again; odd while the loop rests.
/// Read by the drain before it arms or posts itself again, and by `rest_turns`. One conductor per
/// process rests on it, as one loop drains the log of the process: two conductors at rest at
/// once would give it back even, read as play.
static REST_TURNS: AtomicU64 = AtomicU64::new(0);

/// The turns of the rest of the loop: odd while it rests, no track of it awake; raised at each
/// entry into the rest and at each exit, never in between. A reader that compares it with the
/// count of its last reading knows whether the loop rested through the whole interval (odd and
/// unchanged): one load, no lock.
pub fn rest_turns() -> u64 {
    REST_TURNS.load(Ordering::Acquire)
}

/// Fixed (structure): the bit of `REST_TURNS` set while the loop rests, the count being odd.
const AT_REST: u64 = 1;

/// Whether `turns`, a count read by `rest_turns`, says the loop rests: odd. The one reading of
/// the count, for every reader.
#[inline]
pub fn at_rest(turns: u64) -> bool {
    turns & AT_REST != 0
}

/// Whether the loop rests now: `REST_TURNS` odd.
#[inline]
fn resting() -> bool {
    at_rest(rest_turns())
}

/// The wake of the loop that rests: given by the first conductor made, once in the process; a
/// drain whose next drain is refused calls it. The wake of the log, unlike it, follows the hold
/// of the host that runs.
static RESTING_LOOP: OnceLock<WakeHandle> = OnceLock::new();

/// The drains posted at rest that the queue refused, the loop's and the chain's.
static DRAINS_REFUSED: AtomicU64 = AtomicU64::new(0);

/// The drains of the log posted at rest that the queue refused: tried again by the loop, at
/// once when a drain's next was refused, by the retry of a refused lot when its own was. Only
/// a refusal of the loop's own drain is counted once the wake of the log is armed again: who
/// reads that count sees that wake armed; a refusal of a drain's next is counted before the
/// drain wakes the loop.
pub fn drains_refused() -> u64 {
    DRAINS_REFUSED.load(Ordering::Acquire)
}

/// The drain of the rings of the log posted by the loop at rest, a task of the band of
/// service (see the module).
pub(crate) static JOURNAL_DRAIN: TaskKind = TaskKind {
    name: "frame.journal_drain",
    run: drain_at_rest,
};

/// The body of `JOURNAL_DRAIN`.
fn drain_at_rest(ctx: &TaskContext<'_>, payload: TaskPayload) {
    let busy = t3dd_journal::drain().busy;
    if after_drain(resting(), busy, arm_at_rest, t3dd_journal::arm_idle_wake)
        && ctx
            .spawn_fixed(&JOURNAL_DRAIN, payload, Band::Service)
            .is_err()
    {
        // The next drain refused: the loop drains at its next cycle, woken now.
        DRAINS_REFUSED.fetch_add(1, Ordering::Relaxed);
        if let Some(wake) = RESTING_LOOP.get() {
            wake.wake();
        }
    }
}

/// What a drain at rest does once it drained, or found another drain at work (`busy`): while
/// the loop rests (`resting`), it arms the wake again — by `arm`, which checks the marks, or
/// by `arm_blind`, which does not, when another drain is at work — and says whether a ring
/// found pending asks for the next drain. Nothing once the loop plays.
#[inline]
fn after_drain(
    resting: bool,
    busy: bool,
    arm: impl FnOnce() -> RestArming,
    arm_blind: impl FnOnce(),
) -> bool {
    if !resting {
        return false;
    }
    if busy {
        arm_blind();
        return false;
    }
    arm() == RestArming::Pending
}

/// The rest of the conductor: whether it armed the wake of the log, whether it raised
/// `REST_TURNS` to odd, and how many tracks are awake, the count kept as their states change,
/// and counted again once only after a change made from outside.
#[derive(Default, Debug)]
pub(crate) struct Rest {
    armed: bool,
    quiet: bool,
    awake: usize,
    recount: bool,
    /// The turns this rest gave `REST_TURNS`: even once it left the rest it entered.
    #[cfg(test)]
    turned: u64,
}

impl Rest {
    /// The rest of a conductor woken by `wake`: the wake of the loop that rests, if none was
    /// given before.
    pub(crate) fn new(wake: WakeHandle) -> Self {
        let _ = RESTING_LOOP.set(wake);
        Self::default()
    }

    /// A track went from `before` to `after`: the count of the tracks awake follows, and a
    /// track awake again ends the rest.
    #[inline]
    pub(crate) fn moved(&mut self, before: TrackState, after: TrackState) {
        match (before == TrackState::Awake, after == TrackState::Awake) {
            (true, false) => self.awake = self.awake.saturating_sub(1),
            (false, true) => {
                self.awake = self.awake.saturating_add(1);
                self.play();
            }
            _ => {}
        }
    }

    /// `track` leaves its sleep at real instant `now` (`wake_track`), the count of the tracks
    /// awake following.
    #[inline]
    pub(crate) fn wake(&mut self, track: &mut SimTrack, now: Nanos) {
        let before = track.state;
        wake_track(track, now);
        self.moved(before, track.state);
    }

    /// The states of the tracks may have changed from outside (a track added, the table lent):
    /// they are counted again in the next cycle, before its images, or at the next wait, and
    /// the rest ends until then, since one of them may be awake.
    #[inline]
    pub(crate) fn recount(&mut self) {
        self.recount = true;
        self.play();
    }

    /// The tracks awake in `tracks` counted again, if a change from outside asked for it: one
    /// walk, then the count kept again.
    #[inline]
    pub(crate) fn count_again(&mut self, tracks: &TrackTable) {
        if self.recount {
            self.recount = false;
            self.awake = awake_in(tracks);
        }
    }

    /// Whether a track is awake, from the count kept: exact once `count_again` ran after the last
    /// change from outside, as each cycle does before its images.
    #[inline]
    pub(crate) fn any_awake(&self) -> bool {
        debug_assert!(
            !self.recount,
            "the tracks awake read before they are counted again"
        );
        self.awake > 0
    }

    /// Whether the count kept is exact and says what a walk over `tracks` says.
    pub(crate) fn count_agrees(&self, tracks: &TrackTable) -> bool {
        !self.recount && self.awake == awake_in(tracks)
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
        self.count_again(tracks);
        if in_flight > 0 || self.awake > 0 {
            return false;
        }
        if !self.quiet {
            self.quiet = true;
            self.turn();
        }
        // Armed, or a drain posted that arms at its end: disarmed at the next cycle either way.
        self.armed = true;
        if arm_at_rest() == RestArming::Pending
            && attached
                .spawn_fixed(&JOURNAL_DRAIN, TaskPayload::default(), Band::Service)
                .is_err()
        {
            // Refused: the wake left armed, so that a record into an empty ring still wakes the
            // loop, which drains at that wake; then counted.
            t3dd_journal::arm_idle_wake();
            DRAINS_REFUSED.fetch_add(1, Ordering::Release);
            return true;
        }
        false
    }

    /// The conductor wakes, before it may launch a lot: one that armed disarms the wake, so
    /// that no record wakes it while its lots run, and says so. One relaxed load and one
    /// exchange; the rest itself goes on while no track is awake.
    #[inline]
    pub(crate) fn leave(&mut self) -> bool {
        let armed = core::mem::take(&mut self.armed);
        if armed {
            t3dd_journal::disarm_idle_wake();
        }
        armed
    }

    /// Whether the conductor rests as it waits: no lot in flight, no track awake, the wake of
    /// the log armed or its drain posted by `before_wait`, until `leave`.
    #[inline]
    pub(crate) fn armed(&self) -> bool {
        self.armed
    }

    /// The loop stops, or its conductor goes: it leaves the rest, the wake disarmed and
    /// `REST_TURNS` back to even, so that neither outlives it.
    #[inline]
    pub(crate) fn quit(&mut self) {
        let _ = self.leave();
        self.play();
    }

    /// Whether the conductor rests: its wake of the log armed, or `REST_TURNS` made odd by it.
    #[cfg(test)]
    pub(crate) fn rests(&self) -> bool {
        self.armed || self.quiet
    }

    /// The rest of a conductor that armed the wake and entered the rest: `REST_TURNS` turned
    /// once, as `before_wait` turns it, so that its exit gives the count back even; the wake of
    /// the log is not armed (the process's): what a test leaves to the conductor to give back.
    #[cfg(test)]
    pub(crate) fn resting() -> Self {
        let mut rest = Self {
            armed: true,
            quiet: true,
            ..Self::default()
        };
        rest.turn();
        rest
    }

    /// A track of the loop is awake again: the loop no longer rests, and a chain of drains
    /// stops at its next end.
    #[inline]
    fn play(&mut self) {
        if core::mem::take(&mut self.quiet) {
            self.turn();
        }
    }

    /// One turn of `REST_TURNS`: an entry into the rest, or an exit.
    #[inline]
    fn turn(&mut self) {
        REST_TURNS.fetch_add(1, Ordering::Release);
        #[cfg(test)]
        {
            self.turned += 1;
        }
    }
}

/// The tracks awake in `tracks`, by a walk over them.
fn awake_in(tracks: &TrackTable) -> usize {
    tracks
        .iter()
        .filter(|(_, track)| track.state == TrackState::Awake)
        .count()
}

impl Drop for Rest {
    /// A conductor closed or dropped at rest leaves it.
    fn drop(&mut self) {
        self.quit();
    }
}

#[cfg(test)]
mod tests {
    use core::cell::Cell;
    use core::sync::atomic::Ordering;

    use super::{REST_TURNS, Rest, RestArming, after_drain};

    /// While the loop rests, a drain arms the wake again at its end, and asks for the next
    /// drain while a ring is still pending; with another drain at work, it arms without the
    /// check of the marks. Once the loop plays, a drain arms nothing and asks for nothing.
    /// The decision alone: the wake of the log, the process's, is proven in programs of their
    /// own.
    #[test]
    fn rest_drain_rearms_and_stops_at_play() {
        let armed = &Cell::new(0_u32);
        let blind = &Cell::new(0_u32);
        let arm = |found: RestArming| {
            move || {
                armed.set(armed.get() + 1);
                found
            }
        };
        let arm_blind = || blind.set(blind.get() + 1);
        // At rest.
        assert!(after_drain(
            true,
            false,
            arm(RestArming::Pending),
            arm_blind
        ));
        assert!(!after_drain(true, false, arm(RestArming::Armed), arm_blind));
        assert!(!after_drain(
            true,
            true,
            arm(RestArming::Pending),
            arm_blind
        ));
        assert_eq!((armed.get(), blind.get()), (2, 1));
        // At play.
        assert!(!after_drain(
            false,
            false,
            arm(RestArming::Pending),
            arm_blind
        ));
        assert!(!after_drain(
            false,
            true,
            arm(RestArming::Pending),
            arm_blind
        ));
        assert_eq!((armed.get(), blind.get()), (2, 1));
    }

    /// A conductor that goes while it rests leaves the rest: the count of the turns of the
    /// rest raised by `Rest::play` from odd to even, its wake of the log disarmed.
    /// A rest made by hand for a test, then left, gives the count back even: its entry is
    /// counted as its exit is, so that no test turns the count of the process to odd for the
    /// conductors of the other tests.
    #[test]
    fn a_rest_made_by_hand_leaves_the_count_even() {
        let mut rest = Rest::resting();
        rest.quit();
        assert_eq!(
            rest.turned % 2,
            0,
            "the rest turned the count {} times",
            rest.turned
        );
    }

    #[test]
    fn a_conductor_gone_leaves_the_rest() {
        let rest = Rest::resting();
        let before = REST_TURNS.load(Ordering::Acquire);
        drop(rest);
        // Other conductors of this binary may turn the count meanwhile: it moved at least once.
        assert!(REST_TURNS.load(Ordering::Acquire) > before);
    }
}
