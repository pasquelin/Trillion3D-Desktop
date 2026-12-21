//! The hook of a track (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md` §3.15, DEC-136): a generic point the options
//! of the crate plug into without changing the conductor — which graph a lot of steps plays
//! and how many steps at most, or « not yet » and the track whose lots wake it; and the check
//! of each graph compiled for the track. A track without a hook pays one test of an empty
//! `Option` per lot.

use t3dd_base::TrackId;
use t3dd_tasks::{GraphSlot, GraphSpec};

use crate::track::FrameError;

/// What the hook decides before a lot of steps of its track.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LotChoice {
    /// Play `graph`, one of the track's graphs, for at most `max_ticks` steps (at least one,
    /// at most `frame.sim.max_ticks_per_job`).
    Run {
        /// The graph to play.
        graph: GraphSlot,
        /// The most steps of the lot.
        max_ticks: u32,
    },
    /// Launch nothing; ask again when a lot of steps of `wake_on` ends.
    NotYet {
        /// The track whose lots of steps wake the question again.
        wake_on: TrackId,
    },
}

/// The hook of a track, asked before each lot of steps when one is placed.
pub trait TrackHook: Send {
    /// Before each lot of steps of `track`: what to play.
    fn next_lot(&mut self, track: TrackId) -> LotChoice;
    /// At each compilation of a graph of `track`, off the frame (frame-L3): a graph refused
    /// is not installed. Accepted by default.
    ///
    /// # Errors
    ///
    /// Why the graph is refused.
    fn validate_graph(&mut self, track: TrackId, graph: &GraphSpec) -> Result<(), FrameError> {
        let _ = (track, graph);
        Ok(())
    }
}
