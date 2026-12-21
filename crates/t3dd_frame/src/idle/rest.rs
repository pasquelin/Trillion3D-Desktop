//! The wake of the log armed while the loop rests (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` §3.10; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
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
//! pending, **only while the process rests** (`rest_turns` odd: no conductor of the process
//! plays, and one at least rests): a chain of drains never runs on into the play. A drain
//! already at work elsewhere makes this one arm without draining (no check of the marks): a
//! record written after that arming reads it and wakes the loop, one written before is in a ring
//! the drain at work takes, and a drain of this kind arms again at its own end. A drain the
//! queue refuses is counted (`drains_refused`). Refused to the loop, the loop tries again by the
//! retry of a refused lot, the wake armed meanwhile, so that a record into an empty ring still
//! wakes it. Refused to a drain that posts the next one, the drain wakes what the log wakes —
//! the loop of the host that holds the waker of the log (`t3dd_journal::wake_idle_loop`), one
//! source for every wake of the rest —, which goes through its arming again at once: no record
//! stays unwritten for want of a wake.
//!
//! **The rest is a state of each conductor** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` amendment 13 point 102
//! (e)): whether it armed the wake and whether it rests are its own. The process keeps only
//! what every conductor shares, in one word changed by an exchange as a conductor is made,
//! enters the rest, leaves it, or goes: how many conductors play, how many rest, and the turns
//! of the rest of the process, raised each time the process goes from play to rest or back.
//! The process rests while no conductor plays and one at least rests; two conductors at rest
//! leave it at rest, and one that plays keeps it in play without touching the rest of the
//! other. `rest_turns` reads the turns for whoever spaces its work at rest: a reader that keeps
//! the count of its last reading knows the process rested through the whole interval when the
//! count is odd and unchanged.
//!
//! **What it costs.** At rest, each wait arms — an exchange of the word, the fence, one relaxed
//! load per ring —, and the cycle after it disarms — a relaxed load and an exchange: two
//! exchanges per image when an output stage keeps the loop busy at rest. The word of the
//! process is exchanged only when a conductor goes from play to rest or back. While it plays, the writers read "wake
//! armed" once at the first record after a drain, and nothing wakes. No allocation, no lock, no
//! wait.

use core::sync::atomic::{AtomicU64, Ordering};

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

/// Fixed (structure): the bits of each count of conductors in `PROCESS_REST`, those that play
/// and those that rest: a process makes a few conductors, far fewer than 65 535.
const COUNT_BITS: u32 = 16;
/// Fixed (structure): one count of conductors, as its bits hold it.
const COUNT_MASK: u64 = (1 << COUNT_BITS) - 1;
/// Fixed (structure): where the count of the conductors at rest starts in `PROCESS_REST`.
const QUIET_SHIFT: u32 = COUNT_BITS;
/// Fixed (structure): where the turns of the rest of the process start in `PROCESS_REST`: the
/// bits above both counts. The turns wrap at 2³²; a wrap keeps their parity.
const TURNS_SHIFT: u32 = 2 * COUNT_BITS;

/// The rest of the process, in one word: the conductors that play (made, and not at rest), the
/// conductors at rest, and the turns of the rest of the process, odd while it rests — no
/// conductor plays and one at least rests. Changed by an exchange only when a conductor is
/// made, enters the rest, leaves it, or goes; read by a load.
static PROCESS_REST: AtomicU64 = AtomicU64::new(0);

/// Where a conductor stands in the rest of the process.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Standing {
    /// Not made yet, or gone.
    Gone,
    /// Made, and not at rest.
    Playing,
    /// At rest.
    Quiet,
}

/// The word of the rest of the process after a conductor moved from `from` to `to`: its counts
/// follow, and the turns are raised by one when the process went from play to rest or back. A
/// pure function of the word, so that each change is one exchange and is proven alone.
const fn moved_in(word: u64, from: Standing, to: Standing) -> u64 {
    let mut playing = word & COUNT_MASK;
    let mut quiet = (word >> QUIET_SHIFT) & COUNT_MASK;
    let turns = word >> TURNS_SHIFT;
    let rested = playing == 0 && quiet > 0;
    match from {
        Standing::Playing => playing = playing.saturating_sub(1),
        Standing::Quiet => quiet = quiet.saturating_sub(1),
        Standing::Gone => {}
    }
    match to {
        Standing::Playing if playing < COUNT_MASK => playing += 1,
        Standing::Quiet if quiet < COUNT_MASK => quiet += 1,
        Standing::Playing | Standing::Quiet | Standing::Gone => {}
    }
    let rests = playing == 0 && quiet > 0;
    let turns = if rests == rested {
        turns
    } else {
        turns.wrapping_add(1) & (u64::MAX >> TURNS_SHIFT)
    };
    (turns << TURNS_SHIFT) | (quiet << QUIET_SHIFT) | playing
}

/// A conductor moves from `from` to `to` in the rest of the process: one exchange, never a
/// wait.
fn move_conductor(from: Standing, to: Standing) {
    // AcqRel: what the conductor did before is seen by whoever reads the turns it changed.
    let _ = PROCESS_REST.update(Ordering::AcqRel, Ordering::Acquire, |word| {
        moved_in(word, from, to)
    });
}

/// The turns of the rest of the process: odd while it rests, no conductor of it playing and one
/// at least at rest; raised each time it goes from play to rest or back, never in between. A
/// reader that compares it with the count of its last reading knows whether the process rested
/// through the whole interval (odd and unchanged): one load, no lock.
pub fn rest_turns() -> u64 {
    PROCESS_REST.load(Ordering::Acquire) >> TURNS_SHIFT
}

/// Fixed (structure): the bit of the turns set while the process rests, the count being odd.
const AT_REST: u64 = 1;

/// Whether `turns`, a count read by `rest_turns`, says the process rests: odd. The one reading
/// of the count, for every reader.
#[inline]
pub fn at_rest(turns: u64) -> bool {
    turns & AT_REST != 0
}

/// Whether the process rests now.
#[inline]
fn resting() -> bool {
    at_rest(rest_turns())
}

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
        // The next drain refused: the loop the log wakes drains at its next cycle, woken now
        // through the wake of the log, armed again so that it is taken.
        DRAINS_REFUSED.fetch_add(1, Ordering::Relaxed);
        t3dd_journal::arm_idle_wake();
        t3dd_journal::wake_idle_loop();
    }
}

/// What a drain at rest does once it drained, or found another drain at work (`busy`): while
/// the process rests (`resting`), it arms the wake again — by `arm`, which checks the marks, or
/// by `arm_blind`, which does not, when another drain is at work — and says whether a ring
/// found pending asks for the next drain. Nothing once a conductor plays.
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

/// The rest of a conductor: whether it armed the wake of the log, whether it rests, and how
/// many tracks are awake, the count kept as their states change, and counted again once only
/// after a change made from outside. Made, it plays in the rest of the process; gone, it leaves
/// it.
#[derive(Debug)]
pub(crate) struct Rest {
    armed: bool,
    quiet: bool,
    awake: usize,
    recount: bool,
    /// The times this rest entered or left the rest: even once it left the rest it entered.
    #[cfg(test)]
    turned: u64,
}

impl Rest {
    /// The rest of a conductor just made: it plays.
    pub(crate) fn new() -> Self {
        move_conductor(Standing::Gone, Standing::Playing);
        Self {
            armed: false,
            quiet: false,
            awake: 0,
            recount: false,
            #[cfg(test)]
            turned: 0,
        }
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
    /// awake following. Asleep or not, the track is marked woken: under `frame.idle.verify`,
    /// where it stays awake, the steps the sleep would have skipped end at its next lot.
    #[inline]
    pub(crate) fn wake(&mut self, track: &mut SimTrack, now: Nanos) {
        let before = track.state;
        track.mark_woken();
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
            self.turn(Standing::Playing, Standing::Quiet);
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

    /// The loop stops, or its conductor goes: it leaves the rest, the wake disarmed and the
    /// conductor back to play in the rest of the process, so that neither outlives it.
    #[inline]
    pub(crate) fn quit(&mut self) {
        let _ = self.leave();
        self.play();
    }

    /// Whether the conductor rests: its wake of the log armed, or at rest in the process.
    #[cfg(test)]
    pub(crate) fn rests(&self) -> bool {
        self.armed || self.quiet
    }

    /// The rest of a conductor that armed the wake and entered the rest, as `before_wait` enters
    /// it, so that its exit gives the rest of the process back; the wake of the log is not
    /// armed (the process's): what a test leaves to the conductor to give back.
    #[cfg(test)]
    pub(crate) fn resting() -> Self {
        let mut rest = Self::new();
        rest.armed = true;
        rest.quiet = true;
        rest.turn(Standing::Playing, Standing::Quiet);
        rest
    }

    /// A track of the loop is awake again: the conductor no longer rests, and a chain of drains
    /// stops at its next end unless another conductor still rests alone.
    #[inline]
    fn play(&mut self) {
        if core::mem::take(&mut self.quiet) {
            self.turn(Standing::Quiet, Standing::Playing);
        }
    }

    /// The conductor enters the rest, or leaves it: one exchange of the word of the process.
    #[inline]
    fn turn(&mut self, from: Standing, to: Standing) {
        move_conductor(from, to);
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
    /// A conductor closed or dropped at rest leaves it, then leaves the rest of the process.
    fn drop(&mut self) {
        self.quit();
        move_conductor(Standing::Playing, Standing::Gone);
    }
}

#[cfg(test)]
mod tests {
    use core::cell::Cell;

    use super::{
        COUNT_MASK, QUIET_SHIFT, Rest, RestArming, Standing, TURNS_SHIFT, after_drain, at_rest,
        moved_in,
    };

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

    /// A rest made by hand for a test, then left, gives the rest of the process back: its
    /// entry is counted as its exit is, so that no test leaves the process at rest for the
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

    /// The word of the process as conductors move, from none: (playing, quiet, at rest).
    fn standing(word: u64) -> (u64, u64, bool) {
        (
            word & COUNT_MASK,
            (word >> QUIET_SHIFT) & COUNT_MASK,
            at_rest(word >> TURNS_SHIFT),
        )
    }

    /// Two conductors rest and wake apart: the process rests while both rest, and while one
    /// rests and the other is gone; one that plays keeps it in play, whatever the other does,
    /// and its play never takes the other out of its rest. With one count of turns shared by
    /// both, the second to rest turned the count back to even, read as play.
    #[test]
    fn two_conductors_rest_and_wake_apart() {
        let mut word = 0;
        let mut step = |from, to| {
            word = moved_in(word, from, to);
            standing(word)
        };
        // Two conductors made: both play.
        assert_eq!(step(Standing::Gone, Standing::Playing), (1, 0, false));
        assert_eq!(step(Standing::Gone, Standing::Playing), (2, 0, false));
        // One rests: the other still plays.
        assert_eq!(step(Standing::Playing, Standing::Quiet), (1, 1, false));
        // Both rest: the process rests.
        assert_eq!(step(Standing::Playing, Standing::Quiet), (0, 2, true));
        // One plays again, then rests again: in play, then at rest, the other untouched.
        assert_eq!(step(Standing::Quiet, Standing::Playing), (1, 1, false));
        assert_eq!(step(Standing::Playing, Standing::Quiet), (0, 2, true));
        // One goes while at rest (it leaves the rest, then the process): the other rests on.
        assert_eq!(step(Standing::Quiet, Standing::Playing), (1, 1, false));
        assert_eq!(step(Standing::Playing, Standing::Gone), (0, 1, true));
        // The last goes: no conductor, no rest.
        assert_eq!(step(Standing::Quiet, Standing::Playing), (1, 0, false));
        assert_eq!(step(Standing::Playing, Standing::Gone), (0, 0, false));
    }

    /// The turns move only when the process goes from play to rest or back, and wrap at their
    /// width keeping their parity.
    #[test]
    fn the_turns_move_only_at_a_change_of_the_process() {
        let played = moved_in(0, Standing::Gone, Standing::Playing);
        let both = moved_in(played, Standing::Gone, Standing::Playing);
        assert_eq!(both >> TURNS_SHIFT, 0, "a conductor made in play");
        let one_rests = moved_in(both, Standing::Playing, Standing::Quiet);
        assert_eq!(one_rests >> TURNS_SHIFT, 0, "one rests, one plays");
        let last_turn = (u64::MAX >> TURNS_SHIFT) << TURNS_SHIFT;
        let wrapped = moved_in(last_turn | played, Standing::Playing, Standing::Quiet);
        assert_eq!(wrapped >> TURNS_SHIFT, 0, "the turns wrapped");
        assert!(
            at_rest(u64::MAX >> TURNS_SHIFT),
            "the last turn is odd: the wrap turns to even"
        );
    }
}
