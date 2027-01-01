//! What the two tracks of a pair know of each other: the step each plays next, written by the hook
//! of track of each as its lots come back, and what their boundaries say. Words of their own, no
//! lock: each has one writer.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use t3dd_base::TickIndex;

use super::prints::{ComparedWorlds, PostedPrints, last_compared};

/// One side of a pair.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Side {
    /// The world that holds the truth.
    Authority,
    /// Its copy, which leads.
    Mirror,
}

/// What one side says of itself.
#[derive(Default)]
struct SideWords {
    /// The step it plays next: every step before it is finished. Written by the conductor.
    next: AtomicU64,
    /// The changes of players applied, and a digest of their outcomes in their order. Written by
    /// its node 1.
    changes: AtomicU64,
    outcomes: AtomicU64,
    /// What it writes of its world at each step, under `frame.pairing.compare`.
    prints: PostedPrints,
}

/// What the two sides share.
pub(super) struct PairLink {
    authority: SideWords,
    mirror: SideWords,
    /// The most steps of a lot of either (`frame.sim.max_ticks_per_job` of the authority).
    max_ticks: AtomicU32,
    /// The most steps the mirror leads by: what the queue was reserved for.
    lead: AtomicU32,
    /// The actions the authority did not apply where the mirror did, and the sources and actions
    /// that found no place: the worlds may differ.
    differing: AtomicU64,
    /// The actions copied, and those applied late by the authority.
    copied: AtomicU64,
    late: AtomicU64,
    /// The pair ended: each side plays alone.
    ended: AtomicBool,
}

impl PairLink {
    /// The link of two tracks that both play `next` first.
    pub(super) fn new(next: TickIndex, max_ticks: u32, lead: u32) -> Self {
        let side = || SideWords {
            next: AtomicU64::new(next.0),
            ..SideWords::default()
        };
        Self {
            authority: side(),
            mirror: side(),
            max_ticks: AtomicU32::new(max_ticks),
            lead: AtomicU32::new(lead),
            differing: AtomicU64::new(0),
            copied: AtomicU64::new(0),
            late: AtomicU64::new(0),
            ended: AtomicBool::new(false),
        }
    }

    /// The pair ends: what is left of it on either side is without effect.
    pub(super) fn end(&self) {
        self.ended.store(true, Ordering::Release);
    }

    /// Whether the pair ended.
    pub(super) fn ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }

    fn side(&self, side: Side) -> &SideWords {
        match side {
            Side::Authority => &self.authority,
            Side::Mirror => &self.mirror,
        }
    }

    /// `side` plays `next` next.
    pub(super) fn advanced(&self, side: Side, next: TickIndex) {
        self.side(side).next.store(next.0, Ordering::Release);
    }

    /// The step `side` plays next.
    pub(super) fn next(&self, side: Side) -> TickIndex {
        TickIndex(self.side(side).next.load(Ordering::Acquire))
    }

    /// The steps the mirror finished and the authority did not.
    pub(super) fn advance(&self) -> u64 {
        // The authority first: read before the mirror, it never makes the advance look shorter.
        let authority = self.next(Side::Authority).0;
        self.next(Side::Mirror).0.saturating_sub(authority)
    }

    /// The most steps of a lot of either track.
    pub(super) fn max_ticks(&self) -> u32 {
        self.max_ticks.load(Ordering::Relaxed)
    }

    /// Sets the most steps of a lot of either track.
    pub(super) fn set_max_ticks(&self, max_ticks: u32) {
        self.max_ticks.store(max_ticks, Ordering::Relaxed);
    }

    /// The most steps the mirror leads by.
    pub(super) fn lead(&self) -> u32 {
        self.lead.load(Ordering::Relaxed)
    }

    /// Sets the most steps the mirror leads by, both tracks paused.
    pub(super) fn set_lead(&self, lead: u32) {
        self.lead.store(lead, Ordering::Relaxed);
    }

    /// `side` applied a change of players whose outcome is `outcome`.
    pub(super) fn player_changed(&self, side: Side, outcome: u64) {
        let words = self.side(side);
        let before = words.outcomes.load(Ordering::Relaxed);
        words
            .outcomes
            .store(t3dd_base::mix::mix_into(before, outcome), Ordering::Relaxed);
        words.changes.fetch_add(1, Ordering::Release);
    }

    /// Whether both sides, at the same step, applied the same changes of players with the same
    /// outcomes.
    pub(super) fn same_players(&self) -> bool {
        let read = |side: Side| {
            let words = self.side(side);
            (
                words.changes.load(Ordering::Acquire),
                words.outcomes.load(Ordering::Relaxed),
            )
        };
        read(Side::Authority) == read(Side::Mirror)
    }

    /// Where `side` posts the fingerprints of its world.
    pub(super) fn prints(&self, side: Side) -> &PostedPrints {
        &self.side(side).prints
    }

    /// The two worlds at the last step both opened; none while they are not compared.
    pub(super) fn compared(&self) -> Option<ComparedWorlds> {
        last_compared(&self.authority.prints, &self.mirror.prints)
    }

    /// `count` things that may make the worlds differ.
    pub(super) fn note_differing(&self, count: u32) {
        if count > 0 {
            self.differing
                .fetch_add(u64::from(count), Ordering::Relaxed);
        }
    }

    /// The authority applied `played` copies, `late` of them late.
    pub(super) fn note_played(&self, played: u32, late: u32) {
        if played > 0 {
            self.copied.fetch_add(u64::from(played), Ordering::Relaxed);
        }
        if late > 0 {
            self.late.fetch_add(u64::from(late), Ordering::Relaxed);
        }
    }

    /// The copies the authority applied, those applied late, and what may make the worlds differ.
    pub(super) fn counts(&self) -> (u64, u64, u64) {
        (
            self.copied.load(Ordering::Relaxed),
            self.late.load(Ordering::Relaxed),
            self.differing.load(Ordering::Relaxed),
        )
    }
}
