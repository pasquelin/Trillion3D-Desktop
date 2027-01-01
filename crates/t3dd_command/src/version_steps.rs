//! The step each track applied a version of the settings at: noted in a session, written in its
//! export, forced by its replay (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/
//! 167-reglages-lire-sans-cout.md, « Ce que le relevé de session écrit, pour le rejeu »).
//!
//! The main track needs no note: node S2 runs in its own lot, so the step a global command was
//! recorded at gives the step its version applies at. Any other track runs beside that lot, and
//! takes the version at a step that depends on the load: that step is noted here. A replay holds
//! such a track before that step until its command is answered, and node S2 dates the version there.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use t3dd_base::{TickIndex, TrackId};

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

/// The notes of the versions, the newest kept: as many as the record of the global commands keeps
/// calls. Written at most once a version and a track, never at a step that applies none; the lock is
/// held for one push, or for the reading of an export.
#[derive(Default)]
pub(crate) struct VersionNotes {
    notes: Mutex<VecDeque<(u64, Note)>>,
}

impl VersionNotes {
    /// Room for `room` notes, taken once, off a frame.
    pub(crate) fn reserve(&self, room: usize) {
        let mut notes = self.notes.lock().unwrap_or_else(PoisonError::into_inner);
        notes.clear();
        notes.reserve_exact(room);
    }

    /// Keeps `note` of `version`, in the place of the oldest when full. No allocation.
    fn push(&self, version: u64, note: Note) {
        let mut notes = self.notes.lock().unwrap_or_else(PoisonError::into_inner);
        if notes.len() == notes.capacity() && notes.pop_front().is_none() {
            return;
        }
        notes.push_back((version, note));
    }

    /// For each pass of node S2 that closed a version, the steps the tracks applied it at.
    pub(crate) fn by_pass(&self) -> t3dd_collections::FastMap<u64, Vec<TrackStep>> {
        let notes = self.notes.lock().unwrap_or_else(PoisonError::into_inner);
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
