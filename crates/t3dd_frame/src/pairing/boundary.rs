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
use t3dd_ecs::World;

use super::codes;
use super::link::{PairLink, Side};
use super::prints::StepPrints;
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
    /// What it writes of its world at each step, under `frame.pairing.compare`.
    pub(super) prints: StepPrints,
}

impl Member {
    /// The step of `inputs` opens: nothing of it is played yet.
    fn open(&mut self, inputs: &StepInputs<'_>) {
        self.next = TickIndex(inputs.tick.0.saturating_add(1));
        if let Some(world) = inputs.world.as_any().downcast_ref::<World>()
            && !self.link.ended()
        {
            self.prints.open(
                inputs.tick,
                world,
                self.link.lead(),
                self.link.prints(self.side),
            );
        }
    }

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
        self.member.open(step);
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
        self.member.open(step);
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

#[cfg(test)]
mod tests {
    use core::any::Any;
    use core::num::NonZeroU32;
    use std::sync::Arc;

    use t3dd_base::test_support::{Outcome, allocations_of};
    use t3dd_base::{TickIndex, TrackId};
    use t3dd_command::test_support::ResourceList;
    use t3dd_command::{
        BoundaryBudget, BoundaryHook, CallOrigin, CommandId, PairQueue, PlayArgs, PlayLimits,
        PlayStamp, PlayerTable, SourceId, SourceLeft, StampTarget, StepInputs,
    };
    use t3dd_reflect::Reflect;

    use super::{AuthorityBoundary, Member, MirrorBoundary, StepPrints};
    use crate::pairing::link::{PairLink, Side};
    use crate::step::tests::tally::{DigitArgs, Tally, tally_commands};

    /// An action of a digit, as a sampler hands it.
    struct Digit(CommandId, DigitArgs);

    impl PlayArgs for Digit {
        fn command(&self) -> CommandId {
            self.0
        }

        fn as_any(&self) -> &dyn Any {
            &self.1
        }

        fn as_reflect(&self) -> &dyn Reflect {
            &self.1
        }
    }

    /// C-2 on the thread of a worker: what the hooks of a pair do at the boundary of each step, an
    /// action and a source that leaves copied then played, allocates nothing. Called here on the
    /// thread of the test, where the allocations are counted.
    #[test]
    fn the_hooks_of_a_pair_allocate_nothing() -> Outcome {
        const STEPS: u64 = 64;
        let registry = Arc::new(tally_commands());
        let command = registry.find("tally.action.run").ok_or("the action")?;
        let limits = PlayLimits::with_rules(NonZeroU32::MIN.saturating_add(119));
        let (queue, copies) = PairQueue::new(&registry, 16).ok_or("the queue")?;
        let pair = [TrackId::from_raw(0), TrackId::from_raw(1)];
        let link = Arc::new(PairLink::new(TickIndex(0), 1, 2));
        let member = |side, track| Member {
            side,
            track,
            pair,
            link: Arc::clone(&link),
            registry: Arc::clone(&registry),
            next: TickIndex(0),
            prints: StepPrints::default(),
        };
        let mut authority = AuthorityBoundary {
            member: member(Side::Authority, pair[0]),
            copies,
        };
        let mut mirror = MirrorBoundary {
            member: member(Side::Mirror, pair[1]),
            queue,
            held: None,
        };
        let mut players = PlayerTable::new(&limits)?;
        let player = players.add(true).ok_or("the player")?;
        let mut of_mirror = ResourceList::default();
        let mut of_authority =
            ResourceList::new(vec![Box::new(Tally::default()), Box::new(players)]);
        let action = Digit(command, DigitArgs { digit: 1 });
        let source = SourceId::live(1);
        let mut refused = 0_u32;
        let allocations = allocations_of!(|| {
            for tick in (0..STEPS).map(TickIndex) {
                let stamp = PlayStamp {
                    player,
                    source,
                    seq: 0,
                    target: StampTarget::tick(tick),
                    origin: CallOrigin::Local,
                    sub_step: 0,
                    sampled: false,
                    source_left: false,
                };
                mirror.open_inputs(&mut StepInputs {
                    registry: &registry,
                    world: &mut of_mirror,
                    tick,
                    budget: BoundaryBudget::with_defaults(8_333_333),
                    limits,
                });
                refused += u32::from(mirror.before_input(&stamp, command).is_err());
                mirror.after_input(&stamp, command, &action);
                // Its number serves again at the next step: the source left.
                mirror.source_left(
                    &SourceLeft {
                        source,
                        before: None,
                    },
                    tick,
                );
                authority.open_inputs(&mut StepInputs {
                    registry: &registry,
                    world: &mut of_authority,
                    tick,
                    budget: BoundaryBudget::with_defaults(8_333_333),
                    limits,
                });
            }
        });
        assert_eq!(allocations, 0, "the boundaries of a pair allocate nothing");
        assert_eq!(refused, 0);
        assert_eq!(link.counts(), (STEPS, 0, 0), "each action played once");
        Ok(())
    }
}
