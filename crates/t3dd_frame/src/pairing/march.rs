//! The bound march of a pair
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md` §3.15), counted in steps and
//! decided before each lot of steps of each track. With M the last step the mirror finished, A the
//! authority's, J the most steps of a lot and L the lead the queue was reserved for (2 J when the
//! pair forms):
//!
//! - the authority plays at most min(J, M − A) steps, and waits for the mirror when M = A;
//! - the mirror plays at most min(J, L − (M − A)) steps, and waits for the authority when
//!   M − A = L.
//!
//! Both never wait at once: M − A is 0 for one and L ≥ 1 for the other. Neither falls asleep: the
//! steps a track sleeps through are skipped without a lot, and the other would wait for them.

use std::sync::Arc;

use t3dd_base::{TickIndex, TrackId};
use t3dd_tasks::GraphSlot;

use super::link::{PairLink, Side};
use crate::conductor::{LotChoice, TrackHook};

/// The steps the authority may play now: none when it caught up with its mirror.
pub(super) fn authority_steps(advance: u64, max_ticks: u32) -> u32 {
    t3dd_base::saturated_u32_of(advance).min(max_ticks)
}

/// The steps the mirror may play now: none when it leads by `lead`.
pub(super) fn mirror_steps(advance: u64, max_ticks: u32, lead: u32) -> u32 {
    lead.saturating_sub(t3dd_base::saturated_u32_of(advance))
        .min(max_ticks)
}

/// The hook of one track of a pair.
pub(super) struct PairMarch {
    pub(super) side: Side,
    pub(super) link: Arc<PairLink>,
    /// The other track, whose lots wake this one.
    pub(super) other: TrackId,
    /// The ordinary graph of steps of this track.
    pub(super) graph: GraphSlot,
}

impl TrackHook for PairMarch {
    fn next_lot(&mut self, _track: TrackId) -> LotChoice {
        let (advance, max_ticks) = (self.link.advance(), self.link.max_ticks());
        let steps = match self.side {
            Side::Authority => authority_steps(advance, max_ticks),
            Side::Mirror => mirror_steps(advance, max_ticks, self.link.lead()),
        };
        if steps == 0 {
            LotChoice::NotYet {
                wake_on: self.other,
            }
        } else {
            LotChoice::Run {
                graph: self.graph,
                max_ticks: steps,
            }
        }
    }

    fn lot_back(&mut self, _track: TrackId, next: TickIndex) {
        self.link.advanced(self.side, next);
    }

    fn may_sleep(&self) -> bool {
        false
    }

    /// The authority has no step due of its own: it plays what its mirror has finished, so that
    /// the speed and the mode of the clock of the mirror are those of the pair.
    fn drives_clock(&self) -> bool {
        self.side == Side::Authority
    }

    fn fixed_steps(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{authority_steps, mirror_steps};

    /// Whatever the lengths of the lots, one of the two tracks may always play, and the advance
    /// stays between 0 and the lead. Fault caught: a rule counted in lots, or an open bound, which
    /// leaves both waiting.
    #[test]
    fn one_of_the_two_tracks_always_plays() {
        for max_ticks in 1..=16 {
            for lead in 1..=2 * max_ticks {
                for advance in 0..=u64::from(lead) {
                    let authority = authority_steps(advance, max_ticks);
                    let mirror = mirror_steps(advance, max_ticks, lead);
                    assert!(authority > 0 || mirror > 0, "{max_ticks} {lead} {advance}");
                    assert!(u64::from(authority) <= advance);
                    assert!(advance + u64::from(mirror) <= u64::from(lead));
                }
            }
        }
    }
}
