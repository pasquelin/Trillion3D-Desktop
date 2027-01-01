//! The hooks of the boundaries of a pair
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md` §3.15): the mirror copies what
//! it applies, the authority plays the copies at the same step. Called by node 1, on a worker,
//! without a lock nor an allocation.

use std::sync::Arc;

use t3dd_base::mix::mix_into;
use t3dd_base::{TickIndex, TrackId};
use t3dd_command::{
    BoundaryHook, ChangeRoute, CommandError, CommandId, DatedPlayerChange, InvocationId,
    PairConsumer, PairPlace, PairQueue, PlayArgs, PlayStamp, PlayerChange, PlayerChangeOutcome,
    Registry, SourceLeft, StepInputs,
};

use super::codes;
use super::link::{PairLink, Side};
use crate::track::GROUP_TRACKS;

/// Fixed (format): a player added, in the digest of the changes of players of a world.
const OUTCOME_ADDED: u64 = 0;
/// Fixed (format): a player removed, in that digest.
const OUTCOME_REMOVED: u64 = 1;
/// Fixed (format): a player that did not play, in that digest.
const OUTCOME_NOT_PLAYING: u64 = 2;
/// Fixed (format): a change refused, in that digest.
const OUTCOME_REFUSED: u64 = 3;

/// What the hooks of both sides hold alike.
pub(super) struct Member {
    pub(super) side: Side,
    /// Its track, which receives the calls its hook is asked about.
    pub(super) track: TrackId,
    /// The two tracks of the pair.
    pub(super) pair: [TrackId; GROUP_TRACKS],
    pub(super) link: Arc<PairLink>,
    /// The registry of the commands, where a change of players is dated.
    pub(super) registry: Arc<Registry>,
    /// The first step this track has not begun.
    pub(super) next: TickIndex,
}

impl Member {
    /// The first step neither track may have begun. The mirror leads: its own next step is that
    /// one. The authority does not know where the mirror is, only that it leads by the lead of the
    /// pair at most.
    fn first_step_not_begun(&self) -> TickIndex {
        match self.side {
            Side::Mirror => self.next,
            Side::Authority => TickIndex(self.next.0.saturating_add(u64::from(self.link.lead()))),
        }
    }

    /// Dates the change of players `change` of the call `call` in both worlds, answered by the
    /// track that received it.
    fn date(&self, call: InvocationId, change: &PlayerChange) -> Result<ChangeRoute, CommandError> {
        if self.link.ended() {
            return Ok(ChangeRoute::Here);
        }
        let receipt = self.registry.date_player_change(
            self.track,
            &self.pair,
            DatedPlayerChange {
                call,
                change: *change,
                at: self.first_step_not_begun(),
                answered_by: self.track,
            },
        )?;
        Ok(ChangeRoute::DatedForGroup(receipt))
    }

    /// A change of players applied here with `outcome`: what the check of the pair compares.
    fn changed(&self, step: TickIndex, outcome: &Result<PlayerChangeOutcome, CommandError>) {
        let (kind, player) = match outcome {
            Ok(PlayerChangeOutcome::Added(player)) => (OUTCOME_ADDED, player.to_raw()),
            Ok(PlayerChangeOutcome::Removed(player)) => (OUTCOME_REMOVED, player.to_raw()),
            Ok(PlayerChangeOutcome::NotPlaying(player)) => (OUTCOME_NOT_PLAYING, player.to_raw()),
            Err(_) => (OUTCOME_REFUSED, 0),
        };
        let outcome = mix_into(mix_into(step.0, kind), u64::from(player));
        self.link.player_changed(self.side, outcome);
    }
}

/// The hook of the boundary of the mirror: a place of the queue before each action, its copy after.
pub(super) struct MirrorBoundary {
    pub(super) member: Member,
    pub(super) queue: PairQueue,
    /// The place of the action being applied; left here by one whose handler failed.
    pub(super) held: Option<PairPlace>,
}

impl MirrorBoundary {
    /// The step being played: the one before the first not begun.
    fn step(&self) -> TickIndex {
        TickIndex(self.member.next.0.saturating_sub(1))
    }
}

impl BoundaryHook for MirrorBoundary {
    fn open_inputs(&mut self, step: &mut StepInputs<'_>) {
        self.member.next = TickIndex(step.tick.0.saturating_add(1));
        self.queue.follow(step.registry);
    }

    fn before_input(&mut self, _stamp: &PlayStamp, command: CommandId) -> Result<(), CommandError> {
        // The action before failed: nothing of it goes to the authority.
        if let Some(place) = self.held.take() {
            self.queue.give_back(place);
        }
        if self.member.link.ended() {
            return Ok(());
        }
        self.held = Some(self.queue.reserve_place(command)?);
        Ok(())
    }

    fn after_input(&mut self, stamp: &PlayStamp, _command: CommandId, args: &dyn PlayArgs) {
        if self.member.link.ended() {
            return;
        }
        let step = self.step();
        let written = self.held.take().is_some_and(|place| {
            self.queue
                .write(place, step, stamp, args.as_reflect())
                .is_ok()
        });
        self.member.link.note_differing(u32::from(!written));
    }

    fn player_change(
        &mut self,
        call: InvocationId,
        change: &PlayerChange,
    ) -> Result<ChangeRoute, CommandError> {
        self.member.date(call, change)
    }

    fn player_changed(
        &mut self,
        _dated: &DatedPlayerChange,
        step: TickIndex,
        outcome: &Result<PlayerChangeOutcome, CommandError>,
    ) {
        self.member.changed(step, outcome);
    }

    fn source_left(&mut self, left: &SourceLeft, step: TickIndex) {
        if self.member.link.ended() {
            return;
        }
        let written = self.queue.write_left(step, *left);
        self.member.link.note_differing(u32::from(!written));
    }
}

/// The hook of the boundary of the authority: the copies of its mirror, at their step.
pub(super) struct AuthorityBoundary {
    pub(super) member: Member,
    pub(super) copies: PairConsumer,
}

impl BoundaryHook for AuthorityBoundary {
    fn open_inputs(&mut self, step: &mut StepInputs<'_>) {
        self.member.next = TickIndex(step.tick.0.saturating_add(1));
        let report = self.copies.play_step(step);
        self.member.link.note_played(report.played, report.late);
        self.member.link.note_differing(report.differing);
    }

    fn before_input(
        &mut self,
        _stamp: &PlayStamp,
        _command: CommandId,
    ) -> Result<(), CommandError> {
        if self.member.link.ended() {
            return Ok(());
        }
        // Applied here alone, it would part the two worlds.
        Err(CommandError::new(
            codes::PAIRING_INPUT_TO_AUTHORITY,
            t3dd_base::message!("the authority of a pair takes its game actions from its mirror alone";
                                hint = "send the action to the mirror, the main track of the pair"),
        ))
    }

    fn after_input(&mut self, _stamp: &PlayStamp, _command: CommandId, _args: &dyn PlayArgs) {}

    fn player_change(
        &mut self,
        call: InvocationId,
        change: &PlayerChange,
    ) -> Result<ChangeRoute, CommandError> {
        self.member.date(call, change)
    }

    fn player_changed(
        &mut self,
        _dated: &DatedPlayerChange,
        step: TickIndex,
        outcome: &Result<PlayerChangeOutcome, CommandError>,
    ) {
        self.member.changed(step, outcome);
    }
}
