//! The settings of a pair, at the same step in both worlds
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md` §3.15): node S2 of
//! the main service imposes on the mirror the settings of simulation of its authority, and on the
//! authority the settings of the one clock of the pair, that of the mirror, in the version that
//! changes them. The two buffers of that version come back in one lot; the conductor dates them
//! there at the first step neither track has planned, and each track receives its own before its
//! next lot.
//!
//! A new rate changes the duration of the steps when the clock of a track is reloaded, which has no
//! step of its own: a pair takes it paused, both tracks at one step.

use t3dd_base::{TickIndex, TrackId};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{ImposedSettings, SettingRef};

use super::{FormedPair, TrackPair};
use crate::conductor::{FrameConductor, SettingsRoute};
use crate::settings::FrameTimeSettings;
use crate::track::TrackState;

/// The settings of the clock a world of the pair has of its own: those of its mirror. The mode of
/// the clock is one for the host.
const OF_THE_CLOCK: &[SettingRef] = &[FrameTimeSettings::TIME_SCALE];

/// In node S2, before the pass closes: each pair of `pairs` has one value of each setting of
/// simulation, that of its authority, and of each setting of its clock, that of its mirror; a pair
/// of `imposed` that is no more follows its own sources again. Nothing read while no pass is open
/// and no pair came or went.
pub(crate) fn impose_settings(
    service: &mut SettingsService,
    pairs: &[TrackPair],
    imposed: &mut Vec<TrackPair>,
) {
    imposed.retain(|was| {
        let stays = pairs.contains(was);
        if !stays {
            service.release_imposed(was.mirror);
            service.release_imposed(was.authority);
        }
        stays
    });
    for pair in pairs {
        let new = !imposed.contains(pair);
        if !new && !service.pass_open() {
            continue;
        }
        let TrackPair { authority, mirror } = *pair;
        for (on, from, which) in [
            (mirror, authority, ImposedSettings::Simulation),
            (authority, mirror, ImposedSettings::Named(OF_THE_CLOCK)),
        ] {
            // Dated by the conductor, which knows the steps planned when the lot is back.
            if let Err(error) = service.impose_from(on, from, which, TickIndex(0)) {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "the settings of the track {} are not those of its pair: {}",
                    on,
                    error.to_string().as_str()
                );
            }
        }
        if new {
            imposed.push(*pair);
        }
    }
}

/// A buffer dated `at` reaches `track` once it planned that step: in a pair, the other track changed
/// its settings before it, so the worlds may have parted. The pair counts it among what differs, and
/// the journal says it. Nothing for a track alone.
pub(crate) fn settings_came_late(pairs: &[FormedPair], track: TrackId, at: TickIndex) {
    let Some(formed) = pairs.iter().find(|formed| formed.holds(track)) else {
        return;
    };
    formed.link.note_differing(1);
    t3dd_journal::journal!(
        warn,
        crate::CHANNEL,
        "the settings of the track {} dated at step {} came after it: its mailbox was full, and the worlds of its pair may have parted",
        track,
        at.0
    );
}

impl FrameConductor {
    /// The pairs formed, for the lot of service that leaves: in `into`, emptied first, which grows
    /// with the pairs only.
    pub(crate) fn pairs_into(&self, into: &mut Vec<TrackPair>) {
        into.clear();
        into.extend(
            self.pairs
                .iter()
                .filter(|formed| !formed.link.ended())
                .map(|formed| formed.pair),
        );
    }

    /// Dates the buffers of `route`, just back, for the tracks of each pair: at the first step
    /// neither has planned. A track whose mailbox is full at home empties it with its next lot, of
    /// one step at least, and takes its buffer after: one step later then. `again` for a route that
    /// waits since: a pair whose two buffers both wait takes a new date; a buffer whose other one is
    /// delivered keeps the date both have.
    pub(crate) fn date_settings_of_pairs(&mut self, route: &mut SettingsRoute, again: bool) {
        for at in 0..self.pairs.len() {
            let formed = &self.pairs[at];
            if formed.link.ended() {
                continue;
            }
            let sides = [formed.pair.authority, formed.pair.mirror];
            let waits = sides.map(|side| route.waits_for(&[side]));
            let (one, both) = (waits.contains(&true), !waits.contains(&false));
            if !one || (again && !both) {
                continue;
            }
            let [authority, mirror] = sides.map(|side| self.planned_end(side));
            let full = sides
                .into_iter()
                .any(|side| self.lot_home(side).is_some_and(|lot| lot.mailbox.is_full()));
            let first = authority.max(mirror);
            route.date(&sides, TickIndex(first.0.saturating_add(u64::from(full))));
        }
    }

    /// Whether the clock of `track` waits, to take its new rate, for the pause of its pair: only a
    /// pause brings both tracks to one step.
    pub(crate) fn rate_waits_for_pause(&self, track: TrackId) -> bool {
        self.pairs.iter().any(|formed| {
            let sides = [formed.pair.authority, formed.pair.mirror];
            sides.contains(&track)
                && !formed.link.ended()
                && self.new_rate_waits(track)
                && !self.paused_together(formed.pair)
        })
    }

    /// Whether the tracks of `pair` are paused at one step.
    fn paused_together(&self, pair: TrackPair) -> bool {
        let [one, other] = [pair.authority, pair.mirror].map(|side| {
            match self.tracks().get(side).map(|sim| sim.state) {
                Some(TrackState::Paused { at }) => Some(at),
                _ => None,
            }
        });
        one.is_some() && one == other
    }
}
