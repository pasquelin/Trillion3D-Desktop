//! How a pair forms and ends
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md` §3.15): two tracks that
//! played no step, both paused, take their roles, their hooks, and a group with a check. What a
//! pair holds is made off the frame (`PairParts::new`), and only moved by the conductor.

use std::sync::Arc;

use t3dd_base::{Nanos, Rate, TickIndex, TrackId};
use t3dd_collections::InlineVec;
use t3dd_command::{
    PLAY_PAIR_QUEUE_CAPACITY_LEAST, PLAY_PAIR_QUEUE_CAPACITY_MOST, PairConsumer, PairQueue,
    PlayLimits, Registry,
};
use t3dd_ecs::WorldSeed;

use super::boundary::{AuthorityBoundary, Member, MirrorBoundary};
use super::check::PairCheck;
use super::link::{PairLink, Side};
use super::march::PairMarch;
use super::prints::StepPrints;
use super::{MARKER, errors};
use crate::clock::StepMode;
use crate::commands::{PairPrint, PairPrints, PairRecord};
use crate::conductor::{FrameConductor, TrackClockSettings};
use crate::service::{PairBirth, TrackBirth};
use crate::settings::{FrameCommandSettings, read_copy};
use crate::step::errors::of_world;
use crate::track::{FrameError, GroupId, TrackGroup, TrackRole, TrackState};

/// Fixed (format): the lots the mirror may lead by, one that the authority plays and one that waits
/// for it: with one, the authority would wait for each lot of the mirror.
const LEAD_LOTS: u32 = 2;

/// An authority and its mirror.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TrackPair {
    /// The track that holds the truth.
    pub authority: TrackId,
    /// Its copy, the track the player plays.
    pub mirror: TrackId,
}

/// The bounds of a pair.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PairSpec {
    /// The most steps of a lot of either track: `frame.sim.max_ticks_per_job` of the authority.
    pub max_ticks: u32,
    /// The places of each command in the queue of the copies: `command.play.pair_queue_capacity`.
    pub queue_capacity: u32,
}

impl PairSpec {
    /// The bounds of a pair whose lots play `max_ticks` steps at most, for worlds that take
    /// `per_step` game actions a step at most. The rule `auto` of
    /// `command.play.pair_queue_capacity`: every action a mirror may copy before the authority reads
    /// one, those of the steps it leads by and of the one it plays.
    pub fn for_actions(max_ticks: u32, per_step: u32) -> Self {
        let mut spec = Self {
            max_ticks,
            queue_capacity: 0,
        };
        spec.queue_capacity = spec
            .lead()
            .saturating_add(1)
            .saturating_mul(per_step)
            .clamp(
                PLAY_PAIR_QUEUE_CAPACITY_LEAST,
                PLAY_PAIR_QUEUE_CAPACITY_MOST,
            );
        spec
    }

    /// The most steps the mirror leads the authority by.
    pub fn lead(&self) -> u32 {
        self.max_ticks.max(1).saturating_mul(LEAD_LOTS)
    }
}

/// What a pair holds, reserved off the frame.
pub struct PairParts {
    spec: PairSpec,
    registry: Arc<Registry>,
    /// None for a registry of no game action: nothing to copy.
    queue: Option<(PairQueue, PairConsumer)>,
}

impl PairParts {
    /// Reserves what a pair bounded by `spec` holds, its actions those of `registry`. It
    /// allocates: called off the frame.
    pub fn new(registry: &Arc<Registry>, spec: PairSpec) -> Self {
        core::hint::black_box(MARKER);
        Self {
            spec,
            registry: Arc::clone(registry),
            queue: PairQueue::new(registry, spec.queue_capacity),
        }
    }
}

/// What the pair of a track born beside its mirror holds, reserved by the node that makes it: for
/// the lots of `clock` at `rate`, under the bounds `limits` of the game actions.
pub(crate) fn parts_at_birth(
    pair: &PairBirth,
    clock: &TrackClockSettings,
    rate: Rate,
    limits: Option<PlayLimits>,
) -> PairParts {
    let max_ticks = clock.catchup_limits(rate).max_ticks_per_job;
    let per_step = limits.map_or(0, |limits| {
        limits.max_per_tick.saturating_mul(limits.max_players)
    });
    let mut spec = PairSpec::for_actions(max_ticks, per_step);
    if let Some(given) = limits.and_then(|limits| limits.pair_queue_capacity) {
        spec.queue_capacity = given;
    }
    PairParts::new(&pair.registry, spec)
}

/// The state of a pair.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PairStatus {
    /// The pair.
    pub pair: TrackPair,
    /// Its group.
    pub group: GroupId,
    /// The steps the mirror finished and the authority did not.
    pub advance: u64,
    /// The most it leads by.
    pub lead: u32,
    /// The actions copied that the authority applied.
    pub copied: u64,
    /// Those applied past their step.
    pub late: u64,
    /// What may make the worlds differ: copies refused or lost.
    pub differing: u64,
}

/// A pair, as the board of the loop gives it to any thread.
pub(crate) struct SharedPair {
    pair: TrackPair,
    link: Arc<PairLink>,
}

impl SharedPair {
    /// Where it is now.
    pub(crate) fn record(&self) -> PairRecord {
        let TrackPair { authority, mirror } = self.pair;
        let (copied, late, differing) = self.link.counts();
        PairRecord {
            authority,
            mirror,
            // The authority first: read before the mirror, it never looks ahead of it.
            authority_tick: self.link.next(Side::Authority),
            mirror_tick: self.link.next(Side::Mirror),
            lead: self.link.lead(),
            copied,
            late,
            differing,
        }
    }

    /// Its two worlds at the last step both opened, under `frame.pairing.compare`: each name, what
    /// the authority and the mirror hold, none for what one of them has not.
    pub(crate) fn compared(&self) -> Option<PairPrints> {
        let worlds = self.link.compared()?;
        let rows = worlds
            .authority
            .iter()
            .map(|(name, authority)| PairPrint {
                name,
                authority: Some(*authority),
                mirror: worlds
                    .mirror
                    .binary_search_by_key(name, |(held, _)| *held)
                    .ok()
                    .and_then(|at| worlds.mirror.get(at))
                    .map(|(_, hash)| *hash),
            })
            .collect();
        Some(PairPrints {
            tick: worlds.tick,
            rows,
        })
    }
}

/// A pair, as the conductor keeps it.
pub(crate) struct FormedPair {
    pub(super) pair: TrackPair,
    group: GroupId,
    pub(super) link: Arc<PairLink>,
    /// `frame.sim.max_ticks_per_job` of the authority, as its clock last had it.
    max_ticks: Option<u32>,
    /// Ended, the step after the last one whose actions the authority may still have to play.
    copied_until: TickIndex,
}

impl FrameConductor {
    /// Pairs `authority` with `mirror`: the mirror becomes its copy, and both play in bound march
    /// from now on. Both worlds must have been made with the same seed and hold the same things, or
    /// the first resume of the pair is refused. The graph of service of the authority must have the
    /// node of the check of a group (`ServiceVariant::CheckedGroup`). Between two cycles; nothing
    /// allocated but the boxes of the hooks.
    ///
    /// The settings of simulation are compared here, once. From then on the main service imposes
    /// those of the authority on the mirror, at one step (`settings`).
    ///
    /// # Errors
    ///
    /// `frame.unknown_track`; `frame.pairing_exists` for a track of a group, or an authority that is
    /// none; `frame.pairing_needs_fresh_track` for a track that played or is not paused at home;
    /// `frame.pairing_settings_differ`; the refusals of `form_group`.
    pub fn pair_tracks(
        &mut self,
        pair: TrackPair,
        parts: PairParts,
    ) -> Result<GroupId, FrameError> {
        let TrackPair { authority, mirror } = pair;
        if self.tracks().find(authority)?.role != TrackRole::Authority {
            return Err(errors::exists(authority));
        }
        for track in [authority, mirror] {
            self.may_pair(track)?;
        }
        // A world of another rate, of other bounds, or of steps measured by its own time never
        // stays equal to the other.
        let mut settings = |track| {
            let limits = self
                .lot_home(track)
                .and_then(|lot| lot.boundary.play_limits());
            let clock = &self.tracks().get(track)?.clock;
            (clock.step_mode_asked() == StepMode::Fixed).then_some((clock.rate(), limits))
        };
        let of_authority = settings(authority);
        if of_authority.is_none() || of_authority != settings(mirror) {
            return Err(errors::settings_differ());
        }
        let Some(tracks) = InlineVec::from_slice(&[authority, mirror]) else {
            return Err(errors::exists(mirror));
        };
        let PairParts {
            spec,
            registry,
            queue,
        } = parts;
        let link = Arc::new(PairLink::new(
            TickIndex(0),
            spec.max_ticks.max(1),
            spec.lead(),
        ));
        let group = self.form_group(TrackGroup {
            tracks,
            check: Some(Box::new(PairCheck(Arc::clone(&link)))),
        })?;
        for (side, track, other) in [
            (Side::Authority, authority, mirror),
            (Side::Mirror, mirror, authority),
        ] {
            if let Some(slots) = self.track_slots(track) {
                let march = PairMarch {
                    side,
                    link: Arc::clone(&link),
                    other,
                    graph: slots.step,
                };
                self.set_track_hook(track, Some(Box::new(march)))?;
            }
        }
        self.set_role(mirror, TrackRole::Mirror { authority });
        self.plug_boundaries(pair, &link, registry, queue, TickIndex(0));
        if let Some(board) = self.status_board() {
            board.pair_formed(SharedPair {
                pair,
                link: Arc::clone(&link),
            });
        }
        let max_ticks = self.max_ticks_of(authority);
        self.pairs.push(FormedPair {
            pair,
            group,
            link,
            max_ticks,
            copied_until: TickIndex(0),
        });
        Ok(group)
    }

    /// The pair `birth` forms when it is born, prepared as the lot that makes it leaves: its mirror
    /// must be fresh already, and gives its seed. Nothing for a birth of no pair.
    ///
    /// # Errors
    ///
    /// Those of `pair_tracks` for the mirror.
    pub(crate) fn prepare_pair(&mut self, birth: &mut TrackBirth) -> Result<(), FrameError> {
        let Some(pair) = birth.pair.as_ref() else {
            return Ok(());
        };
        self.may_pair(pair.mirror)?;
        let lot = self
            .lot_home(pair.mirror)
            .ok_or_else(|| errors::needs_fresh_track(pair.mirror))?;
        let seed = lot
            .world
            .resource::<WorldSeed>()
            .map_err(|error| of_world(&error))?;
        birth.seed = Some(*seed);
        Ok(())
    }

    /// The track `authority`, just born and added, becomes the authority of the mirror of `born`,
    /// and the pair plays at once when its birth asks it.
    ///
    /// # Errors
    ///
    /// Those of `pair_tracks`: the mirror may have played since the lot left. The track born stays,
    /// for the host to remove.
    pub(crate) fn pair_born(
        &mut self,
        authority: TrackId,
        (pair, parts): (PairBirth, PairParts),
        now: Nanos,
    ) -> Result<(), FrameError> {
        let PairBirth { mirror, resume, .. } = pair;
        let group = self.pair_tracks(TrackPair { authority, mirror }, parts)?;
        if resume {
            let stall_after_ms = self
                .lot_home(mirror)
                .and_then(|lot| {
                    read_copy(&lot.world, FrameCommandSettings::DECL, |copy| {
                        copy.read(FrameCommandSettings::HOLD_STALL_MS.field)
                            .as_unsigned()
                    })
                })
                .unwrap_or(FrameCommandSettings::default().hold_stall_ms);
            self.resume_group(mirror, group, stall_after_ms, now);
        }
        Ok(())
    }

    /// Whether `track` may be paired: of no group, and fresh.
    fn may_pair(&mut self, track: TrackId) -> Result<(), FrameError> {
        let sim = self.tracks().find(track)?;
        if sim.group().is_some() {
            return Err(errors::exists(track));
        }
        let fresh = sim.state == TrackState::Paused { at: TickIndex(0) };
        if !fresh || self.lot_home(track).is_none() {
            return Err(errors::needs_fresh_track(track));
        }
        Ok(())
    }

    /// Plugs the hooks of the boundaries of `pair`, whose tracks are home and both play `next`
    /// first.
    fn plug_boundaries(
        &mut self,
        pair: TrackPair,
        link: &Arc<PairLink>,
        registry: Arc<Registry>,
        queue: Option<(PairQueue, PairConsumer)>,
        next: TickIndex,
    ) {
        let Some((queue, copies)) = queue else {
            return;
        };
        let member = |side, track| Member {
            side,
            track,
            pair: [pair.authority, pair.mirror],
            link: Arc::clone(link),
            registry: Arc::clone(&registry),
            next,
            prints: StepPrints::default(),
        };
        if let Some(lot) = self.lot_home(pair.mirror) {
            lot.boundary.hook = Some(Box::new(MirrorBoundary {
                member: member(Side::Mirror, pair.mirror),
                queue,
                held: None,
            }));
        }
        if let Some(lot) = self.lot_home(pair.authority) {
            lot.boundary.hook = Some(Box::new(AuthorityBoundary {
                member: member(Side::Authority, pair.authority),
                copies,
            }));
        }
    }

    /// Gives the pair of `track` the bounds of `parts`, both tracks paused at one step, at home: the
    /// queue reserved anew for the steps of a lot now in force, nothing left in the one before.
    ///
    /// # Errors
    ///
    /// `frame.pairing_unknown`; `frame.pairing_needs_fresh_track` while one of the tracks plays, or
    /// they are paused at two steps.
    pub fn resize_pair(&mut self, track: TrackId, parts: PairParts) -> Result<(), FrameError> {
        let (pair, link) = self.formed(track)?;
        let paused_at = |conductor: &Self, track| match conductor.tracks().get(track)?.state {
            TrackState::Paused { at } => Some(at),
            _ => None,
        };
        let (Some(next), Some(other)) = (
            paused_at(self, pair.authority),
            paused_at(self, pair.mirror),
        ) else {
            return Err(errors::needs_fresh_track(track));
        };
        let home = [pair.authority, pair.mirror]
            .into_iter()
            .all(|track| self.lot_home(track).is_some());
        if next != other || !home {
            return Err(errors::needs_fresh_track(track));
        }
        link.set_max_ticks(parts.spec.max_ticks.max(1));
        link.set_lead(parts.spec.lead());
        self.plug_boundaries(pair, &link, parts.registry, parts.queue, next);
        Ok(())
    }

    /// The most steps of a lot of the pair of `track` from now on: its queue keeps the places it
    /// was reserved with, and the mirror its lead (`resize_pair` changes both).
    ///
    /// # Errors
    ///
    /// `frame.pairing_unknown`.
    pub fn set_pair_max_ticks(&mut self, track: TrackId, max_ticks: u32) -> Result<(), FrameError> {
        let (_, link) = self.formed(track)?;
        link.set_max_ticks(max_ticks.max(1));
        Ok(())
    }

    /// The most steps of a lot of `track`, as its clock has it.
    fn max_ticks_of(&self, track: TrackId) -> Option<u32> {
        let clock = &self.tracks().get(track)?.clock;
        Some(clock.limits().max_ticks_per_job)
    }

    /// The pair of `track`, and what its sides share.
    fn formed(&mut self, track: TrackId) -> Result<(TrackPair, Arc<PairLink>), FrameError> {
        self.pairs
            .iter()
            .find(|formed| formed.holds(track))
            .map(|formed| (formed.pair, Arc::clone(&formed.link)))
            .ok_or_else(|| errors::unknown(track))
    }

    /// Ends the pair of `track`: its group and its march go, each track plays alone again at once,
    /// and the authority takes the actions sent to it. The mirror is left as a view, for the host
    /// to remove; the main track, which nobody removes, is an authority again. The authority still applies, at their steps, the actions of the steps it had not
    /// played. Of a lot of the mirror still out, it gets those copied so far: pause the pair first
    /// to lose none. The pair.
    ///
    /// # Errors
    ///
    /// `frame.pairing_unknown`.
    pub fn unpair_tracks(&mut self, track: TrackId) -> Result<TrackPair, FrameError> {
        let (pair, _) = self.formed(track)?;
        self.forget_pair_of(track);
        Ok(pair)
    }

    /// The pair of `track`, if it is of one, ends, its mirror left as a view; `track` may be gone
    /// already.
    pub(crate) fn forget_pair_of(&mut self, track: TrackId) {
        let Some(at) = self.pairs.iter().position(|formed| formed.holds(track)) else {
            return;
        };
        let formed = &self.pairs[at];
        let (pair, group, link) = (formed.pair, formed.group, Arc::clone(&formed.link));
        link.end();
        if let Some(board) = self.status_board() {
            board.pair_ended(pair.authority);
        }
        let _ = self.dissolve_group(group);
        let role = if self.main_track() == Some(pair.mirror) {
            TrackRole::Authority
        } else {
            TrackRole::View
        };
        self.set_role(pair.mirror, role);
        // A lot of the mirror still out may have copied actions of a step the authority plays next.
        let mirror_out =
            self.track_slots(pair.mirror).is_some() && self.lot_home(pair.mirror).is_none();
        let out = if mirror_out { link.max_ticks() } else { 0 };
        self.pairs[at].copied_until =
            TickIndex(link.next(Side::Mirror).0.saturating_add(u64::from(out)));
        for side in [pair.authority, pair.mirror] {
            // A track gone has no hook left. That of its boundary goes at the next cycle that finds
            // it with nothing left to apply (`mark_pairs`).
            let _ = self.set_track_hook(side, None);
        }
    }

    /// Marks the worlds at home of each pair: in motion while one of its tracks is not paused
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A40.2 (c)). Marked, a world refuses a move of entities, other keys of its types and the
    /// switch of a system, which one world alone would take. A pair whose authority takes another
    /// `frame.sim.max_ticks_per_job` marches by it from now on, its lead as it was reserved. Called
    /// at each cycle before its launches, so that no lot leaves with a mark out of date; nothing
    /// without a pair. Of a pair that ended, the hooks of the boundaries go here, each once its track
    /// is home with nothing left to apply.
    pub(crate) fn mark_pairs(&mut self) {
        for at in 0..self.pairs.len() {
            let max_ticks = self.max_ticks_of(self.pairs[at].pair.authority);
            let formed = &mut self.pairs[at];
            if max_ticks != formed.max_ticks {
                formed.max_ticks = max_ticks;
                if let Some(max_ticks) = max_ticks {
                    formed.link.set_max_ticks(max_ticks.max(1));
                }
            }
        }
        let mut at = 0;
        while let Some(formed) = self.pairs.get(at) {
            let sides = [formed.pair.authority, formed.pair.mirror];
            let ended = formed.link.ended();
            let copied_until = formed.copied_until;
            let running = !ended
                && sides.into_iter().any(|side| {
                    self.tracks()
                        .get(side)
                        .is_some_and(|sim| !matches!(sim.state, TrackState::Paused { .. }))
                });
            let mut left = false;
            for side in sides {
                // The authority keeps its hook until it played every action copied.
                let plays_copies = side == sides[0]
                    && self
                        .tracks()
                        .get(side)
                        .is_some_and(|sim| sim.clock.next_tick() < copied_until);
                let paired_anew = self.pairs.iter().any(|formed| formed.holds(side));
                match self.lot_home(side) {
                    Some(lot) => {
                        lot.world.set_pair_running(running);
                        if ended && !plays_copies && !paired_anew {
                            lot.boundary.hook = None;
                        }
                        left |= plays_copies;
                    }
                    None => left |= self.track_slots(side).is_some(),
                }
            }
            if ended && !left {
                // In their order: a pair formed anew on a track marks it after the one that ended.
                self.pairs.remove(at);
            } else {
                at += 1;
            }
        }
    }

    /// The state of the pair of `track`; none for a track of no pair.
    pub fn pair_status(&self, track: TrackId) -> Option<PairStatus> {
        let formed = self.pairs.iter().find(|formed| formed.holds(track))?;
        let (copied, late, differing) = formed.link.counts();
        Some(PairStatus {
            pair: formed.pair,
            group: formed.group,
            advance: formed.link.advance(),
            lead: formed.link.lead(),
            copied,
            late,
            differing,
        })
    }

    /// The names of the types of component and of the resources of the simulation by which the two
    /// worlds of the pair of `track` differ, both at home. A walk of both worlds: off the frame.
    ///
    /// # Errors
    ///
    /// `frame.pairing_unknown`; `frame.track_lot_out`; the refusals of the world.
    pub fn pair_differs(&mut self, track: TrackId) -> Result<Vec<&'static str>, FrameError> {
        let (pair, _) = self.formed(track)?;
        let mut of = |side| match self.lot_home(side) {
            Some(lot) => super::check::fingerprints(&lot.world),
            None => Err(crate::step::errors::lot_not_home(side)),
        };
        Ok(super::check::differing(
            &of(pair.authority)?,
            &of(pair.mirror)?,
        ))
    }
}

impl FormedPair {
    /// Whether `track` is one of the two, the pair not ended.
    pub(super) fn holds(&self, track: TrackId) -> bool {
        (self.pair.authority == track || self.pair.mirror == track) && !self.link.ended()
    }
}
