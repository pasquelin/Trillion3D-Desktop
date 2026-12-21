//! The changes of players dated for a group of tracks (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/011-commandes-modele-d-execution.md, §5 and §3.7.1): deposited in each track of the group, applied at their step in
//! each world before its game actions, in one order, the call held by the boundary of the track
//! that answers it and ended once, there.

use t3dd_base::test_support::Outcome;

use super::*;
use crate::codes;
use crate::decl::{CommandId, PlayArgs};
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};
use crate::ids::InvocationId;
use crate::play::{BoundaryHook, ChangeRoute, DepositedChange, PlayStamp, PlayerChange};
#[cfg(feature = "paired-tracks")]
use crate::play::{DatedPlayerChange, PlayerChangeOutcome};

/// What a hook of world told of a change of players dated for a group.
#[cfg(feature = "paired-tracks")]
type Told = (
    DatedPlayerChange,
    TickIndex,
    Result<PlayerChangeOutcome, CommandError>,
);

/// Places of the tables of a hook of test, past what a test sends.
#[cfg(feature = "paired-tracks")]
const TOLD_PLACES: usize = 64;

/// A hook that routes every change of players to a group without depositing it: with a receipt
/// of another call (`forged`), or refused.
struct RouteHook {
    forged: bool,
}

impl BoundaryHook for RouteHook {
    fn before_input(&mut self, _: &PlayStamp, _: CommandId) -> Result<(), CommandError> {
        Ok(())
    }

    fn after_input(&mut self, _: &PlayStamp, _: CommandId, _: &dyn PlayArgs) {}

    fn player_change(
        &mut self,
        call: InvocationId,
        _: &PlayerChange,
    ) -> Result<ChangeRoute, CommandError> {
        if !self.forged {
            return Err(CommandError::new(
                codes::PAIR_QUEUE_FULL,
                t3dd_base::message!("no place left in the queue of the pair"),
            ));
        }
        Ok(ChangeRoute::DatedForGroup(DepositedChange {
            call: InvocationId {
                seq: call.seq.wrapping_add(1),
                ..call
            },
            answered_by: TrackId::MAIN,
        }))
    }
}

/// A hook of the group of tracks of a test: it dates each change of players it is asked for at
/// `at` in every track of `group`, its call answered by `answered_by`, and keeps what each change
/// did in its world.
#[cfg(feature = "paired-tracks")]
struct GroupHook<'r> {
    registry: &'r Registry,
    group: &'r [TrackId],
    at: TickIndex,
    answered_by: TrackId,
    /// The outcome of each change dated for the group, in the order it was told.
    told: Vec<Told>,
}

#[cfg(feature = "paired-tracks")]
impl<'r> GroupHook<'r> {
    fn new(
        registry: &'r Registry,
        group: &'r [TrackId],
        (at, answered_by): (TickIndex, TrackId),
    ) -> Self {
        Self {
            registry,
            group,
            at,
            answered_by,
            told: Vec::with_capacity(TOLD_PLACES),
        }
    }
}

#[cfg(feature = "paired-tracks")]
impl BoundaryHook for GroupHook<'_> {
    fn before_input(&mut self, _: &PlayStamp, _: CommandId) -> Result<(), CommandError> {
        Ok(())
    }

    fn after_input(&mut self, _: &PlayStamp, _: CommandId, _: &dyn PlayArgs) {}

    fn player_change(
        &mut self,
        call: InvocationId,
        change: &PlayerChange,
    ) -> Result<ChangeRoute, CommandError> {
        // The calls of these tests come to the main track.
        let receipt = self.registry.date_player_change(
            TrackId::MAIN,
            self.group,
            DatedPlayerChange {
                call,
                change: *change,
                at: self.at,
                answered_by: self.answered_by,
            },
        )?;
        Ok(ChangeRoute::DatedForGroup(receipt))
    }

    fn player_changed(
        &mut self,
        dated: &DatedPlayerChange,
        step: TickIndex,
        outcome: &Result<PlayerChangeOutcome, CommandError>,
    ) {
        self.told.push((*dated, step, outcome.clone()));
    }
}

/// The second track of the tests.
#[cfg(feature = "paired-tracks")]
const SECOND: TrackId = TrackId::from_raw(1);

/// `change`, of no call, dated `at` for the main track alone, which received and answers it.
#[cfg(feature = "paired-tracks")]
fn deposit_on_main(
    registry: &Registry,
    change: PlayerChange,
    at: TickIndex,
) -> Result<DepositedChange, CommandError> {
    registry.date_player_change(
        TrackId::MAIN,
        &[TrackId::MAIN],
        DatedPlayerChange {
            call: InvocationId::NONE,
            change,
            at,
            answered_by: TrackId::MAIN,
        },
    )
}

/// A track of test whose world plays `max_players` at most, opened at `id`.
#[cfg(feature = "paired-tracks")]
fn track_with(registry: &Registry, id: TrackId, max_players: u32) -> Outcome<Track> {
    let limits = PlayLimits {
        max_players,
        ..PlayLimits::with_rules(STEPS_NONZERO)
    };
    let commands = registry.open_track(id, &limits)?;
    Ok(Track {
        id,
        world: TestWorld::new(&limits, &commands),
        commands,
        history: HistoryStore::new(HistoryBounds {
            max_steps: 1000,
            max_slices: crate::settings::defaults::HISTORY_MAX_SLICES,
            max_bytes: 1 << 20,
        }),
        limits,
        budget: BoundaryBudget {
            budget_permille: 0,
            ..BoundaryBudget::with_defaults(STEP_NS)
        },
        tick: 0,
    })
}

/// The players of the world of `track` that play.
fn playing(track: &mut Track) -> Outcome<Vec<u32>> {
    Ok(track
        .world
        .resource::<PlayerTable>()
        .ok_or("players")?
        .rows()
        .iter()
        .filter(|row| !row.removed)
        .map(|row| row.id.to_raw())
        .collect())
}

/// Calls `request` on the main track and runs one of its boundaries with `hook`: the first
/// answer of the call.
fn routed(
    registry: &Registry,
    track: &mut Track,
    request: CallRequest<'_>,
    hook: &mut dyn BoundaryHook,
) -> Outcome<Box<Envelope>> {
    let mut source = interface();
    let CallTicket::Queued(invocation) = registry.call(&mut source, request) else {
        return Err("a change of players waits for a boundary".into());
    };
    track.step_with(registry, Some(hook));
    KeptAnswers::default()
        .take(registry, invocation)
        .ok_or_else(|| NO_ANSWER.into())
}

/// The player a call of the commands of the players names in its result.
#[cfg(feature = "paired-tracks")]
fn player_of(envelope: &Envelope) -> Option<u32> {
    envelope
        .result_as::<crate::commands::PlayerList>()
        .map(|list| list.player)
}

#[cfg(feature = "paired-tracks")]
#[test]
fn dated_player_change_takes_32_bytes() {
    assert_eq!(core::mem::size_of::<DatedPlayerChange>(), 32);
}

#[cfg(feature = "paired-tracks")]
#[test]
fn dated_player_change_applies_at_its_step() -> Outcome {
    let registry = registry()?;
    let added = registry.topic("play.player.added").ok_or("the topic")?;
    registry
        .subscribe(crate::ids::SourceId::live(9), &[added])
        .ok_or("subscribed")?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut first = Track::open(&registry, TrackId::MAIN)?;
    let mut second = Track::open(&registry, SECOND)?;
    let group = [TrackId::MAIN, SECOND];
    let routing = (TickIndex(3), TrackId::MAIN);
    let mut hook = GroupHook::new(&registry, &group, routing);
    let pending = routed(
        &registry,
        &mut first,
        CallRequest::json("play.player.add", "{}"),
        &mut hook,
    )?;
    // Held by the boundary: `pending`, marked that its answer follows, no player yet.
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    assert!(pending.answer_follows);
    assert_eq!(pending.applied_at_tick, None, "no step applied it");
    let mut other = GroupHook::new(&registry, &group, routing);
    second.step_with(&registry, Some(&mut other));
    let mut answers = KeptAnswers::default();
    for _ in 1..3 {
        first.step_with(&registry, Some(&mut hook));
        second.step_with(&registry, Some(&mut other));
        assert_eq!(playing(&mut first)?, [0]);
        assert_eq!(playing(&mut second)?, [0]);
        assert!(answers.take(&registry, pending.invocation).is_none());
    }
    // Step 3: applied in both worlds, before the game actions of the step.
    first.step_with(&registry, Some(&mut hook));
    second.step_with(&registry, Some(&mut other));
    assert_eq!(playing(&mut first)?, [0, 1]);
    assert_eq!(playing(&mut second)?, [0, 1]);
    let ended = answers
        .take(&registry, pending.invocation)
        .ok_or(NO_ANSWER)?;
    assert_eq!(ended.status, Status::Done, "{ended:?}");
    assert_eq!(ended.applied_at_tick, Some(TickIndex(3)));
    assert_eq!(ended.late_by, 0);
    assert!(!ended.answer_follows);
    // Its event in each world, under the invocation of its call, at its step.
    registry.sort_events(&mut sorter);
    let events = registry.read_events(&[added], 0, 64).events;
    let mut tracks: Vec<u16> = events
        .iter()
        .filter(|event| event.tick == 3 && event.payload[1] == 1)
        .map(|event| event.track)
        .collect();
    tracks.sort_unstable();
    assert_eq!(tracks, [0, 1], "{events:?}");
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn dated_player_add_ends_its_call_with_the_player() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let group = [TrackId::MAIN];
    let mut hook = GroupHook::new(&registry, &group, (TickIndex(1), TrackId::MAIN));
    let pending = routed(
        &registry,
        &mut track,
        CallRequest::json("play.player.add", "{}"),
        &mut hook,
    )?;
    // Its result left with the call held: the `pending` names no player.
    assert_eq!(player_of(&pending), None);
    track.step_with(&registry, Some(&mut hook));
    let ended = KeptAnswers::default()
        .take(&registry, pending.invocation)
        .ok_or(NO_ANSWER)?;
    assert_eq!(player_of(&ended), Some(1), "{ended:?}");
    assert_eq!(playing(&mut track)?, [0, 1]);
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn a_group_ends_the_call_once() -> Outcome {
    let registry = registry()?;
    let mut first = Track::open(&registry, TrackId::MAIN)?;
    let mut second = Track::open(&registry, SECOND)?;
    let group = [TrackId::MAIN, SECOND];
    // Answered by the track that received it, ended there only.
    let routing = (TickIndex(2), TrackId::MAIN);
    let mut hook = GroupHook::new(&registry, &group, routing);
    let pending = routed(
        &registry,
        &mut first,
        CallRequest::json("play.player.add", "{}"),
        &mut hook,
    )?;
    assert_eq!(pending.status, Status::Pending);
    for _ in 0..3 {
        first.step_with(&registry, Some(&mut hook));
        second.step(&registry);
    }
    let ends = drain(&registry)
        .iter()
        .filter(|envelope| envelope.invocation == pending.invocation)
        .count();
    assert_eq!(ends, 1);
    // One record of its end in the rings of the group, beside its `pending`.
    let records: Vec<u8> = [TrackId::MAIN, SECOND]
        .into_iter()
        .flat_map(|track| registry.calls(track))
        .filter(|entry| entry.seq == pending.invocation.seq)
        .map(|entry| entry.status)
        .collect();
    assert_eq!(
        records,
        [Status::Pending as u8, Status::Done as u8],
        "{records:?}"
    );
    assert_eq!(playing(&mut first)?, [0, 1]);
    assert_eq!(playing(&mut second)?, [0, 1]);
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn another_track_to_answer_is_refused_before_any_deposit() -> Outcome {
    let registry = registry()?;
    let mut first = Track::open(&registry, TrackId::MAIN)?;
    let mut second = Track::open(&registry, SECOND)?;
    let group = [TrackId::MAIN, SECOND];
    // Answered by the second track, though the first received it: refused by the deposit, the
    // call failed by the refusal of the hook, never `command.internal` after a deposit made.
    let mut hook = GroupHook::new(&registry, &group, (TickIndex(1), SECOND));
    let refused = routed(
        &registry,
        &mut first,
        CallRequest::json("play.player.add", "{}"),
        &mut hook,
    )?;
    assert_eq!(
        refused.error_code(),
        Some(codes::INVALID_ARGUMENTS),
        "{refused:?}"
    );
    for _ in 0..2 {
        first.step(&registry);
        second.step(&registry);
    }
    assert_eq!(playing(&mut first)?, [0]);
    assert_eq!(playing(&mut second)?, [0]);
    Ok(())
}

#[test]
fn a_boundary_without_dated_change_pays_nothing() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    track.step(&registry);
    let before = crate::probe::counted(crate::probe::Probe::DatedChangePop);
    for _ in 0..16 {
        let counted = allocation_counter::measure(|| {
            track.step(&registry);
        })
        .count_total;
        assert_eq!(counted, 0);
    }
    // With the option as without: the queue never read when nothing was deposited.
    assert_eq!(
        crate::probe::counted(crate::probe::Probe::DatedChangePop),
        before
    );
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn a_full_table_refuses_the_whole_group() -> Outcome {
    let registry = registry()?;
    let few = crate::play::PLAY_MAX_PLAYERS_LEAST;
    let _first = track_with(&registry, TrackId::MAIN, few)?;
    let _second = track_with(&registry, SECOND, few)?;
    let dated = |seq| DatedPlayerChange {
        call: InvocationId {
            source: crate::ids::SourceId::live(7),
            seq,
        },
        change: PlayerChange::Add,
        at: TickIndex(4),
        answered_by: SECOND,
    };
    for seq in 0..few {
        registry.date_player_change(SECOND, &[SECOND], dated(seq))?;
    }
    let refused = registry
        .date_player_change(
            TrackId::MAIN,
            &[TrackId::MAIN, SECOND],
            DatedPlayerChange {
                answered_by: TrackId::MAIN,
                ..dated(few)
            },
        )
        .err()
        .ok_or("a full track refuses")?;
    assert_eq!(refused.0.code, codes::TOO_MANY_PENDING);
    assert!(refused.0.retryable);
    // The place taken in the first track given back: all its places free.
    for seq in 0..few {
        registry.date_player_change(
            TrackId::MAIN,
            &[TrackId::MAIN],
            DatedPlayerChange {
                answered_by: TrackId::MAIN,
                ..dated(seq)
            },
        )?;
    }
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn a_date_already_begun_is_refused() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    track.step(&registry);
    track.step(&registry);
    let dated = |at| DatedPlayerChange {
        call: InvocationId::NONE,
        change: PlayerChange::Add,
        at: TickIndex(at),
        answered_by: TrackId::MAIN,
    };
    let refused = registry
        .date_player_change(TrackId::MAIN, &[TrackId::MAIN], dated(1))
        .err()
        .ok_or("a step already open")?;
    assert_eq!(refused.0.code, codes::INVALID_STATE);
    // The step still to open is accepted.
    registry.date_player_change(TrackId::MAIN, &[TrackId::MAIN], dated(2))?;
    // A track that answers other than the one that received the call.
    let refused = registry
        .date_player_change(SECOND, &[TrackId::MAIN, SECOND], dated(3))
        .err()
        .ok_or("another track answers")?;
    assert_eq!(refused.0.code, codes::INVALID_ARGUMENTS);
    // A group refused as a whole: a track twice, an answerer out of it, a track unknown.
    for (group, code) in [
        (
            &[TrackId::MAIN, TrackId::MAIN][..],
            codes::INVALID_ARGUMENTS,
        ),
        (&[SECOND][..], codes::INVALID_ARGUMENTS),
        (&[TrackId::MAIN, SECOND][..], codes::NOT_FOUND),
    ] {
        let refused = registry
            .date_player_change(TrackId::MAIN, group, dated(3))
            .err()
            .ok_or("refused")?;
        assert_eq!(refused.0.code, code, "{group:?}");
    }
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn two_changes_of_a_step_apply_in_one_order() -> Outcome {
    let registry = registry()?;
    let mut first = Track::open(&registry, TrackId::MAIN)?;
    let mut second = Track::open(&registry, SECOND)?;
    let dated = |seq, answered_by| DatedPlayerChange {
        call: InvocationId {
            source: crate::ids::SourceId::live(7),
            seq,
        },
        change: PlayerChange::Add,
        at: TickIndex(1),
        answered_by,
    };
    // Deposited in the opposite orders in the two tracks.
    for seq in [5, 3] {
        registry.date_player_change(TrackId::MAIN, &[TrackId::MAIN], dated(seq, TrackId::MAIN))?;
    }
    for seq in [3, 5] {
        registry.date_player_change(SECOND, &[SECOND], dated(seq, SECOND))?;
    }
    let group = [TrackId::MAIN, SECOND];
    let mut heard = GroupHook::new(&registry, &group, (TickIndex(1), TrackId::MAIN));
    let mut also = GroupHook::new(&registry, &group, (TickIndex(1), TrackId::MAIN));
    for _ in 0..2 {
        first.step_with(&registry, Some(&mut heard));
        second.step_with(&registry, Some(&mut also));
    }
    let order = |told: &[Told]| -> Vec<(u32, Option<u32>)> {
        told.iter()
            .map(|(dated, _, outcome)| {
                (
                    dated.call.seq,
                    outcome.as_ref().ok().map(|done| done.player().to_raw()),
                )
            })
            .collect()
    };
    // The same order in both worlds, `(at, call)`: the same players for the same calls.
    assert_eq!(order(&heard.told), [(3, Some(1)), (5, Some(2))]);
    assert_eq!(order(&also.told), order(&heard.told));
    Ok(())
}

/// The numbers of the changes one source dates, `given` in this order, in the order they apply;
/// with the passes that put numbers started again after the last ones.
#[cfg(feature = "paired-tracks")]
fn order_applied(given: &[u32]) -> Outcome<(Vec<u32>, u64)> {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    for &seq in given {
        let source = crate::ids::SourceId::live(7);
        let dated = DatedPlayerChange {
            call: InvocationId { source, seq },
            change: PlayerChange::Add,
            at: TickIndex(1),
            answered_by: TrackId::MAIN,
        };
        registry.date_player_change(TrackId::MAIN, &[TrackId::MAIN], dated)?;
    }
    let group = [TrackId::MAIN];
    let mut heard = GroupHook::new(&registry, &group, (TickIndex(1), TrackId::MAIN));
    let before = crate::probe::counted(crate::probe::Probe::RestartPass);
    for _ in 0..2 {
        track.step_with(&registry, Some(&mut heard));
    }
    let passes = crate::probe::counted(crate::probe::Probe::RestartPass) - before;
    let applied = heard
        .told
        .iter()
        .map(|(dated, ..)| dated.call.seq)
        .collect();
    Ok((applied, passes))
}

/// Fault posed: the changes of a source sorted by the value of their numbers → the change after
/// the last number applies first, and takes the player of the one before it.
#[cfg(feature = "paired-tracks")]
#[test]
fn changes_past_the_last_number_apply_after_it() -> Outcome {
    let given = [u32::MAX - 1, u32::MAX, 0, 1];
    assert_eq!(order_applied(&given)?, (given.to_vec(), 1));
    // Numbers that cannot have started again: sorted alone, no pass after.
    assert_eq!(order_applied(&[3, 1, 2])?, (vec![1, 2, 3], 0));
    Ok(())
}

#[test]
fn a_route_without_its_receipt_fails_the_call() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut hook = RouteHook { forged: true };
    let failed = routed(
        &registry,
        &mut track,
        CallRequest::json("play.player.add", "{}"),
        &mut hook,
    )?;
    // Failed, never held: no call waits without end.
    assert_eq!(failed.status, Status::Failed, "{failed:?}");
    assert_eq!(failed.error_code(), Some(codes::INTERNAL));
    assert!(!failed.answer_follows);
    assert_eq!(playing(&mut track)?, [0]);
    Ok(())
}

#[test]
fn a_hook_refusal_fails_a_change_of_players() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut hook = RouteHook { forged: false };
    for request in [
        CallRequest::json("play.player.add", "{}"),
        CallRequest::json("play.player.remove", "{\"player\":0}"),
    ] {
        let failed = routed(&registry, &mut track, request, &mut hook)?;
        assert_eq!(failed.status, Status::Failed, "{failed:?}");
        assert_eq!(failed.error_code(), Some(codes::PAIR_QUEUE_FULL));
    }
    // Applied nowhere.
    assert_eq!(playing(&mut track)?, [0]);
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn each_world_tells_its_hook_its_outcome() -> Outcome {
    let registry = registry()?;
    let mut first = Track::open(&registry, TrackId::MAIN)?;
    // The world of the second track has its one player already: no place for another.
    let mut second = track_with(&registry, SECOND, crate::play::PLAY_MAX_PLAYERS_LEAST)?;
    let group = [TrackId::MAIN, SECOND];
    let routing = (TickIndex(1), TrackId::MAIN);
    let mut hook = GroupHook::new(&registry, &group, routing);
    let mut other = GroupHook::new(&registry, &group, routing);
    let pending = routed(
        &registry,
        &mut first,
        CallRequest::json("play.player.add", "{}"),
        &mut hook,
    )?;
    second.step_with(&registry, Some(&mut other));
    first.step_with(&registry, Some(&mut hook));
    second.step_with(&registry, Some(&mut other));
    let [(_, step, Ok(PlayerChangeOutcome::Added(added)))] = hook.told.as_slice() else {
        return Err(format!("{:?}", hook.told).into());
    };
    assert_eq!((*step, added.to_raw()), (TickIndex(1), 1));
    let [(_, step, Err(full))] = other.told.as_slice() else {
        return Err(format!("{:?}", other.told).into());
    };
    assert_eq!(
        (*step, full.0.code),
        (TickIndex(1), codes::TOO_MANY_PLAYERS)
    );
    // The call answers what its own world did.
    let ended = KeptAnswers::default()
        .take(&registry, pending.invocation)
        .ok_or(NO_ANSWER)?;
    assert_eq!(ended.status, Status::Done, "{ended:?}");
    Ok(())
}

/// A hook that deposits each change of players in the main track as a deposit whose check of
/// its date passed just before the track opened that step: its place taken and its change put
/// in the queue, the date unchecked.
#[cfg(feature = "paired-tracks")]
struct RacedHook<'r> {
    registry: &'r Registry,
    at: TickIndex,
}

#[cfg(feature = "paired-tracks")]
impl BoundaryHook for RacedHook<'_> {
    fn before_input(&mut self, _: &PlayStamp, _: CommandId) -> Result<(), CommandError> {
        Ok(())
    }

    fn after_input(&mut self, _: &PlayStamp, _: CommandId, _: &dyn PlayArgs) {}

    fn player_change(
        &mut self,
        call: InvocationId,
        change: &PlayerChange,
    ) -> Result<ChangeRoute, CommandError> {
        let (inbound, state) = self
            .registry
            .track_open(TrackId::MAIN)
            .ok_or_else(crate::gate::internal)?;
        let changes = &inbound.dated_changes;
        let generation = crate::registry::generation_of(state);
        let dated = DatedPlayerChange {
            call,
            change: *change,
            at: self.at,
            answered_by: TrackId::MAIN,
        };
        if !(changes.take_place(generation) && changes.push(dated)) {
            return Err(crate::gate::internal());
        }
        Ok(ChangeRoute::DatedForGroup(DepositedChange {
            call,
            answered_by: TrackId::MAIN,
        }))
    }
}

#[cfg(feature = "paired-tracks")]
#[test]
fn a_late_change_applies_at_the_first_step_opened() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    // Dated at the step the track opens now: its world applies it at the first step opened
    // after, late by one.
    let mut hook = RacedHook {
        registry: &registry,
        at: TickIndex(0),
    };
    let pending = routed(
        &registry,
        &mut track,
        CallRequest::json("play.player.add", "{}"),
        &mut hook,
    )?;
    assert!(pending.answer_follows, "{pending:?}");
    // A lot without a step applies nothing.
    track.lot_without_step(&registry);
    assert_eq!(playing(&mut track)?, [0]);
    track.step(&registry);
    assert_eq!(playing(&mut track)?, [0, 1]);
    let ended = KeptAnswers::default()
        .take(&registry, pending.invocation)
        .ok_or(NO_ANSWER)?;
    assert_eq!(ended.status, Status::Done, "{ended:?}");
    assert_eq!(ended.applied_at_tick, Some(TickIndex(1)));
    assert_eq!(ended.late_by, 1);
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn solo_and_group_answer_alike() -> Outcome {
    // The same calls, applied alone in one registry and dated for a group of one in another.
    let alone = registry()?;
    let dated = registry()?;
    let mut by_itself = Track::open(&alone, TrackId::MAIN)?;
    let mut in_group = Track::open(&dated, TrackId::MAIN)?;
    let group = [TrackId::MAIN];
    for (rank, request) in ["{}", "{\"player\":1}", "{\"player\":1}"]
        .into_iter()
        .enumerate()
    {
        let name = if rank == 0 {
            "play.player.add"
        } else {
            "play.player.remove"
        };
        let mut source = interface();
        let solo = call_on_track(
            &alone,
            &mut by_itself,
            &mut source,
            CallRequest::json(name, request),
        )?;
        let mut hook = GroupHook::new(
            &dated,
            &group,
            (TickIndex(in_group.tick + 1), TrackId::MAIN),
        );
        let pending = routed(
            &dated,
            &mut in_group,
            CallRequest::json(name, request),
            &mut hook,
        )?;
        in_group.step_with(&dated, Some(&mut hook));
        let grouped = KeptAnswers::default()
            .take(&dated, pending.invocation)
            .ok_or(NO_ANSWER)?;
        assert_eq!(
            (grouped.status, grouped.error_code(), player_of(&grouped)),
            (solo.status, solo.error_code(), player_of(&solo)),
            "{name} {request}"
        );
    }
    assert_eq!(playing(&mut by_itself)?, playing(&mut in_group)?);
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn a_dated_change_allocates_nothing_past_its_route() -> Outcome {
    let registry = registry()?;
    let mut first = Track::open(&registry, TrackId::MAIN)?;
    let mut second = Track::open(&registry, SECOND)?;
    // The deposit measured is made for the whole group, as a hook makes it.
    let group = [TrackId::MAIN, SECOND];
    allocates_nothing_past_its_route(&registry, (&mut first, &mut second), (&group, Status::Done))?;
    assert_eq!(playing(&mut first)?, [0, 1, 2]);
    assert_eq!(playing(&mut second)?, [0, 1, 2]);
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn a_dated_change_that_fails_allocates_nothing_past_its_route() -> Outcome {
    // The world that answers has no place for a player more: the end of the call is a failure.
    let registry = registry()?;
    let mut first = track_with(
        &registry,
        TrackId::MAIN,
        crate::play::PLAY_MAX_PLAYERS_LEAST,
    )?;
    let mut second = Track::open(&registry, SECOND)?;
    // The world that answers has no place left for the deposit measured either: made for the
    // second track alone.
    allocates_nothing_past_its_route(
        &registry,
        (&mut first, &mut second),
        (&[SECOND], Status::Failed),
    )?;
    assert_eq!(playing(&mut first)?, [0]);
    assert_eq!(playing(&mut second)?, [0, 1, 2]);
    Ok(())
}

/// A change of players routed to the group of `first` and `second`, answered by `first`, then a
/// deposit and the boundaries that take, apply and end both: nothing allocated past the route;
/// the call ends `ends`.
#[cfg(feature = "paired-tracks")]
fn allocates_nothing_past_its_route(
    registry: &Registry,
    (first, second): (&mut Track, &mut Track),
    (measured, ends): (&[TrackId], Status),
) -> Outcome {
    let group = [TrackId::MAIN, SECOND];
    let routing = (TickIndex(2), TrackId::MAIN);
    let mut hook = GroupHook::new(registry, &group, routing);
    let mut other = GroupHook::new(registry, &group, routing);
    first.step(registry);
    second.step(registry);
    let pending = routed(
        registry,
        first,
        CallRequest::json("play.player.add", "{}"),
        &mut hook,
    )?;
    // A deposit for the tracks `measured`, received and answered by the first of them, then the
    // boundaries that take, apply and end it: nothing allocated.
    let answers = *measured.first().ok_or("a track to answer")?;
    let mut deposited = None;
    let deposit = allocation_counter::measure(|| {
        deposited = Some(registry.date_player_change(
            answers,
            measured,
            DatedPlayerChange {
                call: InvocationId::NONE,
                change: PlayerChange::Add,
                at: TickIndex(2),
                answered_by: answers,
            },
        ));
    })
    .count_total;
    assert_eq!(deposit, 0);
    deposited.ok_or("the deposit")??;
    for _ in 0..2 {
        let counted = allocation_counter::measure(|| {
            first.step_with(registry, Some(&mut hook));
            second.step_with(registry, Some(&mut other));
        })
        .count_total;
        assert_eq!(counted, 0);
    }
    let ended = KeptAnswers::default()
        .take(registry, pending.invocation)
        .ok_or(NO_ANSWER)?;
    assert_eq!(ended.status, ends, "{ended:?}");
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn a_replaced_table_answers_what_it_held() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let group = [TrackId::MAIN];
    let mut hook = GroupHook::new(&registry, &group, (TickIndex(64), TrackId::MAIN));
    let pending = routed(
        &registry,
        &mut track,
        CallRequest::json("play.player.add", "{}"),
        &mut hook,
    )?;
    assert!(pending.answer_follows);
    registry.close_track_for_good(track.commands, None);
    let ended = KeptAnswers::default()
        .take_final(&registry, pending.invocation)
        .ok_or("the call held answered")?;
    assert_eq!(ended.error_code(), Some(codes::CANCELLED), "{ended:?}");
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn a_held_call_of_a_local_source_keeps_a_place_for_its_end() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let (mut local, _) = super::local_source::open_local(&registry)?;
    let CallTicket::Queued(invocation) =
        local.call(&registry, CallRequest::json("play.player.add", "{}"))
    else {
        return Err("a change of players waits for a boundary".into());
    };
    let group = [TrackId::MAIN];
    let mut hook = GroupHook::new(&registry, &group, (TickIndex(1), TrackId::MAIN));
    track.step_with(&registry, Some(&mut hook));
    track.step_with(&registry, Some(&mut hook));
    let answers: Vec<Box<Envelope>> =
        core::iter::from_fn(|| local.next_answer(&registry)).collect();
    let statuses: Vec<(Status, bool)> = answers
        .iter()
        .filter(|envelope| envelope.invocation == invocation)
        .map(|envelope| (envelope.status, envelope.answer_follows))
        .collect();
    // Its `pending`, then its end, each in a place of the source: none to its overflow.
    assert_eq!(statuses, [(Status::Pending, true), (Status::Done, false)]);
    let place = registry.local_place_of(local.id()).ok_or("its place")?;
    assert_eq!(
        place.unplaced.load(core::sync::atomic::Ordering::Relaxed),
        0
    );
    assert_eq!(place.held(), 0, "every place taken given back");
    local.close(&registry)?;
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn a_track_opened_again_starts_from_its_first_step_without_the_changes_before() -> Outcome {
    let registry = std::sync::Arc::new(registry()?);
    let mut before = Track::open(&registry, TrackId::MAIN)?;
    for _ in 0..3 {
        before.step(&registry);
    }
    // A change dated for the table before, which the opening forgets.
    deposit_on_main(&registry, PlayerChange::Add, TickIndex(8))?;
    // A deposit made as soon as the place is open again, before its opening goes on: it is of
    // the new generation, dated from its first step.
    let shared = std::sync::Arc::clone(&registry);
    let deposited = std::sync::Arc::new(std::sync::Mutex::new(None));
    let kept = std::sync::Arc::clone(&deposited);
    crate::boundary::AFTER_OPENING.with(|pause| {
        *pause.borrow_mut() = Some(Box::new(move || {
            let receipt = deposit_on_main(
                &shared,
                PlayerChange::Remove(PlayerId::from_raw(0)),
                TickIndex(0),
            );
            if let Ok(mut kept) = kept.lock() {
                *kept = Some(receipt.map(|_| ()).map_err(|error| error.0.code));
            }
        }));
    });
    let track = Track::open(&registry, TrackId::MAIN);
    crate::boundary::AFTER_OPENING.with(|pause| *pause.borrow_mut() = None);
    let mut track = track?;
    let deposited = deposited.lock().map_err(|_| "the deposit")?.take();
    assert_eq!(deposited, Some(Ok(())));
    for _ in 0..9 {
        track.step(&registry);
    }
    // The removal of the new generation applied at its first step; the addition of the table
    // before never.
    assert_eq!(playing(&mut track)?, Vec::<u32>::new());
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn a_change_waiting_for_its_step_leaves_the_queue_unread() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    deposit_on_main(&registry, PlayerChange::Add, TickIndex(64))?;
    // Taken by the first boundary, then held in its table until its step.
    track.step(&registry);
    let before = crate::probe::counted(crate::probe::Probe::DatedChangePop);
    for _ in 0..8 {
        track.step(&registry);
    }
    assert_eq!(
        crate::probe::counted(crate::probe::Probe::DatedChangePop),
        before
    );
    assert_eq!(playing(&mut track)?, [0]);
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn a_change_dated_at_the_step_to_open_applies_on_time() -> Outcome {
    // The least date a deposit admits: the step the track has still to open. How far past it a
    // group dates its changes, so that no track opens that step between the check of the date
    // and the deposit, is the margin the loop of the group sets.
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    track.step(&registry);
    track.step(&registry);
    deposit_on_main(&registry, PlayerChange::Add, TickIndex(track.tick))?;
    let group = [TrackId::MAIN];
    let mut hook = GroupHook::new(&registry, &group, (TickIndex(0), TrackId::MAIN));
    track.step_with(&registry, Some(&mut hook));
    let [(dated, step, Ok(_))] = hook.told.as_slice() else {
        return Err(format!("{:?}", hook.told).into());
    };
    assert_eq!(*step, dated.at, "applied at its own step, not late");
    assert_eq!(playing(&mut track)?, [0, 1]);
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn a_track_to_answer_out_of_the_group_is_refused_before_any_place() -> Outcome {
    let registry = registry()?;
    let _first = Track::open(&registry, TrackId::MAIN)?;
    let _second = Track::open(&registry, SECOND)?;
    let refused = registry
        .date_player_change(
            TrackId::MAIN,
            &[SECOND],
            DatedPlayerChange {
                call: InvocationId::NONE,
                change: PlayerChange::Add,
                at: TickIndex(4),
                answered_by: TrackId::MAIN,
            },
        )
        .err()
        .ok_or("an answerer out of the group")?;
    assert_eq!(refused.0.code, codes::INVALID_ARGUMENTS);
    // Nothing deposited: no place taken, no change queued, in either track.
    for track in [TrackId::MAIN, SECOND] {
        let changes = &registry.track(track).ok_or("open")?.dated_changes;
        assert_eq!(changes.taken(), 0);
        assert!(!changes.any());
    }
    Ok(())
}

/// The changes of players dated for `track`, at its place, open or not.
#[cfg(feature = "paired-tracks")]
fn changes_of(registry: &Registry, track: TrackId) -> Option<&crate::play::DatedChanges> {
    registry
        .track_place(track)
        .map(|inbound| &inbound.dated_changes)
}

/// A thread that opens the main track of `registry` again, four players at most, `flag` raised
/// when the opening waits for what it answers to: its handle.
#[cfg(feature = "paired-tracks")]
fn opener_pausing(
    registry: &std::sync::Arc<Registry>,
    flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> std::thread::JoinHandle<Result<(), String>> {
    let opening = std::sync::Arc::clone(registry);
    std::thread::spawn(move || {
        crate::boundary::WHILE_ANSWERING.with(|pause| {
            *pause.borrow_mut() = Some(Box::new(move || {
                flag.store(true, std::sync::atomic::Ordering::Release);
            }));
        });
        track_with(&opening, TrackId::MAIN, 4)
            .map(|_| ())
            .map_err(|error| error.to_string())
    })
}

/// The main track of `registry` opened again took no change of the table it replaced: nothing
/// in its queue, none of its places taken.
#[cfg(feature = "paired-tracks")]
#[track_caller]
fn assert_main_emptied(registry: &Registry) -> Outcome {
    let changes = changes_of(registry, TrackId::MAIN).ok_or("the place")?;
    assert!(!changes.any());
    assert_eq!(changes.taken(), 0);
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn an_opening_waits_for_the_deposits_in_flight() -> Outcome {
    use std::sync::atomic::{AtomicBool, Ordering};
    use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT, held_until, until_within};
    let registry = std::sync::Arc::new(registry()?);
    let _before = track_with(&registry, TrackId::MAIN, 4)?;
    let (in_flight, flying) = std::sync::mpsc::channel();
    // A deposit held between the take of its place and its push, let go when the test ends.
    let pushing = std::sync::Arc::new(AtomicBool::new(false));
    let release = Lift::releasing(&pushing);
    let go = std::sync::Arc::clone(&pushing);
    let depositing = std::sync::Arc::clone(&registry);
    let depositor = std::thread::spawn(move || {
        crate::boundary::BEFORE_DATED_PUSH.with(|pause| {
            *pause.borrow_mut() = Some(Box::new(move || {
                let _ = in_flight.send(());
                held_until(&go);
            }));
        });
        deposit_on_main(&depositing, PlayerChange::Add, TickIndex(0))
            .map(|_| ())
            .map_err(|error| error.0.code)
    });
    flying.recv().map_err(|_| "the deposit in flight")?;
    // The opening of the track again, meanwhile: it waits for the deposit.
    let waited = std::sync::Arc::new(AtomicBool::new(false));
    let opener = opener_pausing(&registry, std::sync::Arc::clone(&waited));
    let _came = until_within(TEST_WAIT_LIMIT, core::time::Duration::ZERO, &mut || {
        waited.load(Ordering::Acquire) || opener.is_finished()
    });
    assert!(waited.load(Ordering::Acquire), "the opening waits");
    drop(release);
    assert_eq!(depositor.join().map_err(|_| "the depositor")?, Ok(()));
    opener.join().map_err(|_| "the opener")??;
    // The change went with the table replaced, emptied by the opening: nothing of it in the
    // queue of the new one, no place of it taken.
    assert_main_emptied(&registry)
}

#[cfg(feature = "paired-tracks")]
#[test]
fn a_new_generation_takes_a_change_in_each_of_its_places() -> Outcome {
    let registry = registry()?;
    let _before = track_with(&registry, TrackId::MAIN, 4)?;
    // The table replaced left as many changes as it had places, never applied.
    for _ in 0..4 {
        deposit_on_main(&registry, PlayerChange::Add, TickIndex(8))?;
    }
    let mut track = track_with(&registry, TrackId::MAIN, 4)?;
    // Each of the four places of the new generation takes a change, and each applies.
    for _ in 0..3 {
        deposit_on_main(&registry, PlayerChange::Add, TickIndex(0))?;
    }
    deposit_on_main(
        &registry,
        PlayerChange::Remove(PlayerId::from_raw(0)),
        TickIndex(1),
    )?;
    for _ in 0..3 {
        track.step(&registry);
    }
    assert_eq!(playing(&mut track)?, [1, 2, 3]);
    let changes = changes_of(&registry, TrackId::MAIN).ok_or("the place")?;
    assert_eq!(changes.taken(), 0);
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn an_opening_waits_for_a_boundary_that_takes() -> Outcome {
    use std::sync::atomic::{AtomicBool, Ordering};
    let registry = std::sync::Arc::new(registry()?);
    let mut before = track_with(&registry, TrackId::MAIN, 4)?;
    deposit_on_main(&registry, PlayerChange::Add, TickIndex(8))?;
    // While the boundary of the table takes the change, the track is opened again on another
    // thread: the opening waits for the boundary, which takes the changes of its own table.
    let waited = std::sync::Arc::new(AtomicBool::new(false));
    let opener = std::sync::Arc::new(std::sync::Mutex::new(None));
    let (seen, opened, opening) = (
        std::sync::Arc::clone(&waited),
        std::sync::Arc::clone(&opener),
        std::sync::Arc::clone(&registry),
    );
    crate::boundary::WHILE_TAKING_DATED.with(|pause| {
        *pause.borrow_mut() = Some(Box::new(move || {
            let thread = opener_pausing(&opening, std::sync::Arc::clone(&seen));
            let _came = t3dd_base::test_support::until_within(
                t3dd_base::test_support::TEST_WAIT_LIMIT,
                core::time::Duration::ZERO,
                &mut || seen.load(Ordering::Acquire) || thread.is_finished(),
            );
            if let Ok(mut opened) = opened.lock() {
                *opened = Some(thread);
            }
        }));
    });
    before.step(&registry);
    crate::boundary::WHILE_TAKING_DATED.with(|pause| *pause.borrow_mut() = None);
    let thread = opener
        .lock()
        .map_err(|_| "the opener")?
        .take()
        .ok_or("the opener")?;
    thread.join().map_err(|_| "the opening")??;
    assert!(
        waited.load(Ordering::Acquire),
        "the opening waits for the boundary"
    );
    // The change went with the table replaced: nothing of it in the queue of the new one.
    assert_main_emptied(&registry)
}
