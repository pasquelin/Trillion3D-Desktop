//! The step each track applied a version of the settings at: noted in a session, written in its
//! export, forced by its replay (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/
//! 167-reglages-lire-sans-cout.md, « Ce que le relevé de session écrit, pour le rejeu »).
//!
//! The main track needs no note: node S2 runs in its own lot, so the step a global command was
//! recorded at gives the step its version applies at. Any other track runs beside that lot, and
//! takes the version at a step that depends on the load: that step is noted here. A replay holds
//! such a track before that step until its command is answered, and node S2 dates the version there.

use core::num::NonZeroUsize;
use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock, PoisonError};

use t3dd_base::{TickIndex, TrackId};
use t3dd_collections::BoundedQueue;

use crate::registry::Registry;

/// A step of a track, counted from its birth: a track that lives beside the main one has a clock of
/// its own, and no step of the main track says where it is.
pub(crate) type TrackStep = (TrackId, u64);

/// What is noted of a version of the settings.
#[derive(Clone, Copy)]
enum Note {
    /// The pass of node S2 that closed it.
    Closed(u64),
    /// A track other than the main one, and the step at whose boundary it applied it.
    Applied(TrackStep),
}

/// Fixed: the notes kept for each call the record of the global commands keeps: the pass that closed
/// its version, and the step one track beside the main one applied it at. With more tracks, the
/// oldest versions lose theirs first, and their replay lets those tracks take them at any step.
const NOTES_PER_CALL: NonZeroUsize = NonZeroUsize::MIN.saturating_add(1);

/// The notes of the versions, the newest kept (`NOTES_PER_CALL`). Written at most once a version and
/// a track, never at a step that applies none, without a lock nor an allocation: a frame writes them.
#[derive(Default)]
pub(crate) struct VersionNotes {
    /// Those no export read yet; none before the record of the global commands opens.
    arrived: OnceLock<BoundedQueue<(u64, Note)>>,
    /// Those an export read, kept for the next one: locked by the exports alone, off a frame.
    kept: Mutex<VecDeque<(u64, Note)>>,
}

impl VersionNotes {
    /// Room for the notes of `calls` calls, taken once, off a frame; the notes before go.
    pub(crate) fn reserve(&self, calls: Option<NonZeroUsize>) {
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        if let Some(calls) = calls {
            let arrived = self
                .arrived
                .get_or_init(|| BoundedQueue::new(calls.saturating_mul(NOTES_PER_CALL)));
            while arrived.pop().is_some() {}
        }
    }

    /// Keeps `note` of `version`, in the place of the oldest when full.
    fn push(&self, version: u64, note: Note) {
        let Some(arrived) = self.arrived.get() else {
            return;
        };
        let mut note = (version, note);
        while let Err(back) = arrived.push(note) {
            let _oldest = arrived.pop();
            note = back;
        }
    }

    /// For each pass of node S2 that closed a version, the steps the tracks applied it at.
    pub(crate) fn by_pass(&self) -> t3dd_collections::FastMap<u64, Vec<TrackStep>> {
        let mut notes = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(arrived) = self.arrived.get() {
            for _ in 0..arrived.len() {
                let Some(note) = arrived.pop() else {
                    break;
                };
                if notes.len() == arrived.capacity() {
                    notes.pop_front();
                }
                notes.push_back(note);
            }
        }
        let mut pass_of = t3dd_collections::FastMap::default();
        for (version, note) in notes.iter() {
            if let Note::Closed(pass) = note {
                pass_of.insert(*version, *pass);
            }
        }
        let mut steps: t3dd_collections::FastMap<u64, Vec<TrackStep>> =
            t3dd_collections::FastMap::default();
        for (version, note) in notes.iter() {
            if let Note::Applied(step) = note
                && let Some(pass) = pass_of.get(version)
            {
                steps.entry(*pass).or_default().push(*step);
            }
        }
        steps
    }
}

impl Registry {
    /// Notes that the pass of node S2 that runs closed the version `version` of the settings. Called
    /// by node S2, once the version is closed.
    pub fn note_version_closed(&self, version: u64) {
        let pass = self
            .service_passes
            .load(core::sync::atomic::Ordering::Relaxed);
        self.versions.push(version, Note::Closed(pass));
    }

    /// Notes that `track` applies the version `version` of the settings at the boundary of its step
    /// `at`. Nothing for the main track, whose step the record of its commands gives.
    pub fn note_version_applied(&self, track: TrackId, version: u64, at: TickIndex) {
        if track != TrackId::MAIN {
            self.versions.push(version, Note::Applied((track, at.0)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed (test): a track beside the main one.
    const BESIDE: TrackId = TrackId::from_raw(1);

    /// The steps noted of the versions 1 to 3, each closed by the pass of its number, then applied
    /// at ten times it, `reads` asked after each.
    fn noted(calls: usize, reads: bool) -> Vec<Option<Vec<TrackStep>>> {
        let notes = VersionNotes::default();
        notes.reserve(NonZeroUsize::new(calls));
        for version in 1..=3 {
            notes.push(version, Note::Closed(version));
            notes.push(version, Note::Applied((BESIDE, version * 10)));
            if reads {
                let _ = notes.by_pass();
            }
        }
        let steps = notes.by_pass();
        (1..=3).map(|pass| steps.get(&pass).cloned()).collect()
    }

    /// The notes of as many versions as calls are kept, read by an export before or not: the oldest
    /// ones go first. Fault posed: a full queue that refuses the new note -> the newest versions lose
    /// their step.
    #[test]
    fn the_oldest_notes_go_first_read_or_not() {
        let step = |version: u64| Some(vec![(BESIDE, version * 10)]);
        for reads in [false, true] {
            assert_eq!(noted(3, reads), [step(1), step(2), step(3)], "{reads}");
            assert_eq!(noted(2, reads), [None, step(2), step(3)], "{reads}");
            assert_eq!(noted(0, reads), [None, None, None], "{reads}: no record");
        }
    }
}
