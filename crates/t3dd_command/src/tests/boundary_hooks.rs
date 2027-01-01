//! The boundary as the loop of the engine sees it: the hook called around each game action and
//! before each change of players, the sink of the commands the systems send and its one order of
//! ranks, what node S2 holds of its own.

use core::sync::atomic::{AtomicUsize, Ordering};
use t3dd_base::test_support::{Outcome, TEST_WAIT_LIMIT, allocations_of, until_within};

use t3dd_base::{NanoDuration, StableId};

use super::*;
use crate::RUN_BATCH;
use crate::boundary::{GlobalCommands, SentCommandSink, apply_global_writes, run_sent_erased};
use crate::codes;
use crate::decl::{CommandId, PlayArgs};
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};
use crate::ids::{InvocationId, SourceId};
use crate::play::{BoundaryHook, ChangeRoute, PlayStamp, PlayerChange};

/// What a hook of test saw, its tables reserved before the boundary.
struct RecordingHook<'r> {
    /// The stamps of the actions before they are applied.
    before: Vec<PlayStamp>,
    /// The stamps and moves of the actions applied.
    after: Vec<(PlayStamp, i32)>,
    /// The changes of players asked, each with its call.
    changes: Vec<(InvocationId, PlayerChange)>,
    /// The player whose actions it refuses.
    refused: Option<PlayerId>,
    /// The registry it dates a change of players in, for the group of the main track alone, far
    /// past any step a test plays; none, it applies it here.
    group: Option<&'r Registry>,
}

/// Places of the tables of a hook of test, past what a test sends.
const HOOK_PLACES: usize = 512;

/// The steps past the next one a change of players dated by a hook of test aims at: past any
/// step a test of this file plays.
#[cfg(feature = "paired-tracks")]
const FAR_STEPS: u64 = 1 << 20;

impl<'r> RecordingHook<'r> {
    /// A hook that applies every change of players here.
    fn new() -> Self {
        Self {
            before: Vec::with_capacity(HOOK_PLACES),
            after: Vec::with_capacity(HOOK_PLACES),
            changes: Vec::with_capacity(HOOK_PLACES),
            refused: None,
            group: None,
        }
    }

    /// A hook that dates every change of players in `registry`, for the group of the main
    /// track alone.
    #[cfg(feature = "paired-tracks")]
    fn grouped(registry: &'r Registry) -> Self {
        Self {
            group: Some(registry),
            ..Self::new()
        }
    }
}

impl BoundaryHook for RecordingHook<'_> {
    fn before_input(&mut self, stamp: &PlayStamp, _command: CommandId) -> Result<(), CommandError> {
        self.before.push(*stamp);
        if self.refused == Some(stamp.player) {
            return Err(CommandError::new(
                codes::PAIR_QUEUE_FULL,
                t3dd_base::message!("no place left in the queue of the pair"),
            ));
        }
        Ok(())
    }

    fn after_input(&mut self, stamp: &PlayStamp, command: CommandId, args: &dyn PlayArgs) {
        assert_eq!(args.command(), command);
        let dx = args
            .as_any()
            .downcast_ref::<MoveArgs>()
            .map_or(i32::MIN, |args| args.dx);
        self.after.push((*stamp, dx));
    }

    fn player_change(
        &mut self,
        call: InvocationId,
        change: &PlayerChange,
    ) -> Result<ChangeRoute, CommandError> {
        self.changes.push((call, *change));
        let Some(registry) = self.group else {
            return Ok(ChangeRoute::Here);
        };
        #[cfg(feature = "paired-tracks")]
        {
            let next = registry
                .track(TrackId::MAIN)
                .map_or(0, |inbound| inbound.next_tick.load(Ordering::Acquire));
            let receipt = registry.date_player_change(
                TrackId::MAIN,
                &[TrackId::MAIN],
                crate::play::DatedPlayerChange {
                    call,
                    change: *change,
                    at: TickIndex(next + FAR_STEPS),
                    answered_by: TrackId::MAIN,
                },
            )?;
            Ok(ChangeRoute::DatedForGroup(receipt))
        }
        #[cfg(not(feature = "paired-tracks"))]
        {
            let _ = registry;
            Ok(ChangeRoute::Here)
        }
    }
}

/// An agent's source linked through the tool, bound to `player` on the main track; its
/// author is `linked_agent`'s, which none of these tests reads.
fn agent(number: u32, player: u32) -> CallSource {
    let mut source = linked_agent(number);
    source
        .bindings
        .set(TrackId::MAIN, PlayerId::from_raw(player));
    source
}

/// A track of `players` players, its first boundary passed (what a first call makes is made).
fn track_of(registry: &Registry, players: u32) -> Outcome<Track> {
    let mut track = Track::open(registry, TrackId::MAIN)?;
    {
        let table = track.world.resource::<PlayerTable>().ok_or("players")?;
        for _ in 1..players {
            table.add(true).ok_or("a place for a player")?;
        }
    }
    let mut warm = interface();
    moved(registry, &mut warm, 0)?;
    track.step(registry);
    let _ = drain(registry);
    track.world.moves.clear();
    Ok(track)
}

#[test]
fn boundary_hook_sees_each_action_in_stamp_order() -> Outcome {
    let registry = registry()?;
    let mut track = track_of(&registry, 4)?;
    let mut sources: Vec<CallSource> = (0..4).map(|player| agent(30 + player, player)).collect();
    // Sent from the last player to the first, two rounds: the stamps order them back.
    for round in 0..2 {
        for player in (0..4_u32).rev() {
            let dx = i32::try_from(player)? * 10 + round;
            moved(&registry, &mut sources[usize::try_from(player)?], dx)?;
        }
    }
    let mut hook = RecordingHook::new();
    let report = track.step_with(&registry, Some(&mut hook));
    assert_eq!(report.play_applied, 8);
    assert_eq!(hook.before.len(), 8);
    assert!(
        hook.before
            .windows(2)
            .all(|pair| pair[0].order_key() < pair[1].order_key()),
        "before each action, in the order of the stamps: {:?}",
        hook.before
    );
    // After each, in the same order, with its own arguments; the world saw the same order.
    let stamps: Vec<PlayStamp> = hook.after.iter().map(|(stamp, _)| *stamp).collect();
    assert_eq!(stamps, hook.before);
    let moves: Vec<(u32, i32)> = hook
        .after
        .iter()
        .map(|(stamp, dx)| (stamp.player.to_raw(), *dx))
        .collect();
    assert_eq!(moves, track.world.moves);
    Ok(())
}

#[test]
fn boundary_hook_refusal_fails_the_call() -> Outcome {
    let registry = registry()?;
    let mut track = track_of(&registry, 3)?;
    let mut sources: Vec<CallSource> = (0..3).map(|player| agent(40 + player, player)).collect();
    let mut invocations = Vec::new();
    for player in 0..3_u32 {
        invocations.push(moved(
            &registry,
            &mut sources[usize::try_from(player)?],
            i32::try_from(player)? + 1,
        )?);
    }
    let mut hook = RecordingHook::new();
    hook.refused = Some(PlayerId::from_raw(1));
    let report = track.step_with(&registry, Some(&mut hook));
    assert_eq!((report.play_applied, report.play_refused), (2, 1));
    let out = drain(&registry);
    let refused = out
        .iter()
        .find(|envelope| envelope.invocation == invocations[1])
        .ok_or("the refused call is answered")?;
    assert_eq!(refused.status, Status::Failed);
    assert_eq!(refused.error_code(), Some(codes::PAIR_QUEUE_FULL));
    // Applied nowhere: neither the world nor the hook after it.
    assert_eq!(track.world.moves, [(0, 1), (2, 3)]);
    assert!(
        hook.after
            .iter()
            .all(|(stamp, _)| stamp.player != PlayerId::from_raw(1))
    );
    for applied in [invocations[0], invocations[2]] {
        let envelope = out
            .iter()
            .find(|envelope| envelope.invocation == applied)
            .ok_or("answered")?;
        assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    }
    Ok(())
}

/// The players of the world of `track`, removed ones included.
fn players(track: &mut Track) -> Outcome<Vec<(u32, bool)>> {
    Ok(track
        .world
        .resource::<PlayerTable>()
        .ok_or("players")?
        .rows()
        .iter()
        .map(|row| (row.id.to_raw(), row.removed))
        .collect())
}

/// Calls `request` and runs one boundary of `track` with `hook`; the envelope of the call.
fn change_players(
    registry: &Registry,
    track: &mut Track,
    request: CallRequest<'_>,
    hook: &mut RecordingHook<'_>,
) -> Outcome<Box<Envelope>> {
    let mut source = interface();
    let CallTicket::Queued(invocation) = registry.call(&mut source, request) else {
        return Err("a change of players waits for a boundary".into());
    };
    track.step_with(registry, Some(hook));
    KeptAnswers::default()
        .take(registry, invocation)
        .ok_or_else(|| "no envelope".into())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn player_change_dated_for_group_is_not_applied_here() -> Outcome {
    let registry = registry()?;
    let mut track = track_of(&registry, 1)?;
    let before = players(&mut track)?;
    let mut group = RecordingHook::grouped(&registry);
    let added = change_players(
        &registry,
        &mut track,
        CallRequest::json("play.player.add", "{}"),
        &mut group,
    )?;
    let removed = change_players(
        &registry,
        &mut track,
        CallRequest::json("play.player.remove", "{\"player\":0}"),
        &mut group,
    )?;
    // Handed to the hook under the invocation of each call, answered `pending` (its end
    // comes when the dated change applies), this world left as it is.
    assert_eq!(
        group.changes,
        [
            (added.invocation, PlayerChange::Add),
            (removed.invocation, PlayerChange::Remove(PLAYER_0))
        ]
    );
    assert_eq!(
        (added.status, removed.status),
        (Status::Pending, Status::Pending)
    );
    assert_eq!(players(&mut track)?, before);
    Ok(())
}

#[test]
fn player_change_routed_here_is_applied_here() -> Outcome {
    let registry = registry()?;
    let mut track = track_of(&registry, 1)?;
    // Applied here when the hook says so.
    let mut here = RecordingHook::new();
    let added = change_players(
        &registry,
        &mut track,
        CallRequest::json("play.player.add", "{}"),
        &mut here,
    )?;
    assert_eq!(added.status, Status::Done, "{added:?}");
    assert_eq!(here.changes, [(added.invocation, PlayerChange::Add)]);
    assert_eq!(players(&mut track)?, [(0, false), (1, false)]);
    // A command that changes no player never reaches the hook.
    let set = change_players(
        &registry,
        &mut track,
        CallRequest::json("demo.set", "{\"value\":4}"),
        &mut here,
    )?;
    assert_eq!(set.status, Status::Done);
    assert_eq!(here.changes.len(), 1);
    Ok(())
}

#[test]
fn registry_finds_the_player_commands_at_its_freeze() -> Outcome {
    let registry = registry()?;
    // Found once, by their declarations: the same numbers as their names give.
    assert!(registry.player_add.is_some() && registry.player_remove.is_some());
    assert_eq!(registry.player_add, registry.find("play.player.add"));
    assert_eq!(registry.player_remove, registry.find("play.player.remove"));
    Ok(())
}

#[test]
fn player_removal_unread_fails_the_call() -> Outcome {
    removal_unread_fails_the_call(|_| RecordingHook::new())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn player_removal_unread_fails_the_call_in_a_group() -> Outcome {
    removal_unread_fails_the_call(|registry| RecordingHook::grouped(registry))
}

/// A removal whose arguments hold no player fails its call before the hook `hook` makes, which
/// dates its changes for a group or not: never deposited for a group, never applied.
fn removal_unread_fails_the_call(hook: for<'r> fn(&'r Registry) -> RecordingHook<'r>) -> Outcome {
    let registry = registry()?;
    let mut track = track_of(&registry, 1)?;
    let before = players(&mut track)?;
    // A removal whose arguments hold no player: a call no gate lets through, put in the
    // queue of the track by hand.
    let mut envelope = numbered(70, 1);
    let invocation = envelope.invocation;
    envelope.command = registry.find("play.player.remove");
    envelope.args = Some(Box::new(MoveArgs { dx: 1 }));
    envelope.result = Some(Box::new(crate::commands::PlayerList::default()));
    registry
        .track(TrackId::MAIN)
        .ok_or("the track")?
        .inbound
        .push(envelope)
        .map_err(|_| "a place in the queue")?;
    let mut group = hook(&registry);
    let report = track.step_with(&registry, Some(&mut group));
    let answered = KeptAnswers::default()
        .take(&registry, invocation)
        .ok_or("answered")?;
    // Refused: applied nowhere, never past the hook.
    assert_eq!(answered.status, Status::Failed, "{answered:?}");
    assert_eq!(report.applied, 0);
    assert!(group.changes.is_empty());
    assert_eq!(players(&mut track)?, before);
    Ok(())
}

#[test]
fn batch_refuses_a_change_of_players() -> Outcome {
    let registry = registry()?;
    let mut track = track_of(&registry, 1)?;
    let before = players(&mut track)?;
    let mut source = interface();
    for atomic in [false, true] {
        for step in [
            r#"{"name":"play.player.add","args":{}}"#,
            r#"{"name":"play.player.remove","args":{"player":0}}"#,
        ] {
            let batch = format!(r#"{{"atomic":{atomic},"steps":[{step}]}}"#);
            let envelope = call_on_track(
                &registry,
                &mut track,
                &mut source,
                CallRequest::json(RUN_BATCH, &batch),
            )?;
            assert_eq!(
                envelope.error_code(),
                Some(codes::INVALID_ARGUMENTS),
                "{batch}: {envelope:?}"
            );
            // The refusal says why, in both kinds of batch.
            assert!(
                envelope
                    .to_json(&registry)
                    .contains("a change of players passes alone, at the boundary"),
                "{batch}: {envelope:?}"
            );
        }
    }
    // The players did not change: a change passes alone, at the boundary, past its hook.
    assert_eq!(players(&mut track)?, before);
    Ok(())
}

#[test]
fn boundary_with_and_without_hook_allocates_nothing() -> Outcome {
    let registry = registry()?;
    let mut track = track_of(&registry, 2)?;
    let mut first = agent(50, 0);
    let mut second = agent(51, 1);
    let mut source = interface();
    let mut hook = RecordingHook::new();
    for round in 0..32 {
        moved(&registry, &mut first, 1)?;
        moved(&registry, &mut second, -1)?;
        let _ = registry.call(
            &mut source,
            CallRequest::json("demo.set", &format!("{{\"value\":{}}}", round + 2)),
        );
        // Every other step through a hook that allocates nothing: neither does the boundary.
        let counted = if round % 2 == 0 {
            allocations_of!(|| {
                track.step(&registry);
            })
        } else {
            allocations_of!(|| {
                track.step_with(&registry, Some(&mut hook));
            })
        };
        assert_eq!(counted, 0, "round {round}");
        let _ = drain(&registry);
        hook.before.clear();
        hook.after.clear();
    }
    // An empty boundary does nothing either.
    let counted = allocations_of!(|| {
        track.step(&registry);
    });
    assert_eq!(counted, 0);
    Ok(())
}

/// Runs, as the systems of `track` sent them for the step it begins, a move then a set;
/// the identity a system drew through the sink first.
fn send_from_systems(registry: &Registry, track: &mut Track) -> StableId {
    let tick = TickIndex(track.tick);
    let mut sink = track
        .commands
        .sent_calls(registry, tick, track.id, &mut track.history, None);
    let drawn = sink.ids().next();
    let mut moved = crate::commands::NoResult::default();
    run_sent_erased(
        &DEMO_MOVE,
        &MoveArgs { dx: 5 },
        &mut moved,
        &mut track.world,
        &mut sink,
    );
    let mut set = ValueResult::default();
    run_sent_erased(
        &DEMO_SET,
        &ValueArgs { value: 9 },
        &mut set,
        &mut track.world,
        &mut sink,
    );
    drawn
}

/// One record of a step: its rank, its source, whether it carries a stamp, the number of
/// the stamp.
type RankedCall = (u32, SourceId, bool, u32);

/// The records of `tick` on the main track, by rank.
fn ranks_at(registry: &Registry, tick: u64) -> Vec<RankedCall> {
    let mut ranks: Vec<RankedCall> = registry
        .calls_page(TrackId::MAIN, 0, usize::MAX)
        .calls
        .iter()
        .filter(|call| call.tick == tick)
        .map(|call| {
            (
                call.rank,
                SourceId::from_word(call.source),
                call.stamped,
                call.stamp_seq,
            )
        })
        .collect();
    ranks.sort_by_key(|(rank, ..)| *rank);
    ranks
}

/// One step played on a fresh registry: the commands of the systems, then a game action of
/// an agent and a call of the interface.
struct PlayedStep {
    registry: Registry,
    track: Track,
    ui: CallSource,
    player: CallSource,
    /// The step played.
    tick: u64,
    /// The identity a system drew through the sink.
    drawn: StableId,
}

impl PlayedStep {
    fn play() -> Outcome<Self> {
        let registry = registry()?;
        let mut track = track_of(&registry, 1)?;
        let mut ui = interface();
        let mut player = agent(60, 0);
        let _ = registry.call(&mut ui, CallRequest::json("demo.set", "{\"value\":2}"));
        moved(&registry, &mut player, 1)?;
        let tick = track.tick;
        // (a) the commands of the systems, then (a′) and (b) at the same boundary.
        let drawn = send_from_systems(&registry, &mut track);
        track.step_with(&registry, None);
        Ok(Self {
            registry,
            track,
            ui,
            player,
            tick,
            drawn,
        })
    }

    /// What a replay must give again: the ranks of the step, the identity a system drew, the
    /// identity the track draws next.
    fn outcome(&mut self) -> (Vec<RankedCall>, StableId, StableId) {
        (
            ranks_at(&self.registry, self.tick),
            self.drawn,
            self.track.commands.ids.next(),
        )
    }
}

#[test]
fn sent_commands_rank_before_surface_calls() -> Outcome {
    let PlayedStep {
        registry,
        mut track,
        mut ui,
        player,
        tick,
        ..
    } = PlayedStep::play()?;
    let ranks = ranks_at(&registry, tick);
    let numbers: Vec<u32> = ranks.iter().map(|(rank, ..)| *rank).collect();
    assert_eq!(numbers, [0, 1, 2, 3], "one order, no rank twice: {ranks:?}");
    // The systems' first: the move numbered by its rank, then the set.
    assert_eq!(ranks[0], (0, SourceId::SYSTEM, true, 0));
    assert_eq!(ranks[1], (1, SourceId::SYSTEM, false, 0));
    // Then the game action of the agent, stamped, then the call of the interface.
    assert_eq!(ranks[2], (2, player.id(), true, 0));
    assert_eq!(ranks[3], (3, ui.id(), false, 0));
    // A boundary no sink opened starts its ranks again.
    let _ = registry.call(&mut ui, CallRequest::json("demo.set", "{\"value\":3}"));
    let next = track.tick;
    track.step_with(&registry, None);
    let numbers: Vec<u32> = ranks_at(&registry, next)
        .iter()
        .map(|(rank, ..)| *rank)
        .collect();
    assert_eq!(numbers, [0]);
    Ok(())
}

#[test]
fn second_sink_of_a_step_goes_on_with_its_ranks() -> Outcome {
    let registry = registry()?;
    let mut track = track_of(&registry, 1)?;
    let mut ui = interface();
    let _ = registry.call(&mut ui, CallRequest::json("demo.set", "{\"value\":2}"));
    let tick = track.tick;
    // Two sinks for the same step, then its boundary: one order, no rank twice.
    send_from_systems(&registry, &mut track);
    send_from_systems(&registry, &mut track);
    track.step_with(&registry, None);
    let numbers: Vec<u32> = ranks_at(&registry, tick)
        .iter()
        .map(|(rank, ..)| *rank)
        .collect();
    assert_eq!(numbers, [0, 1, 2, 3, 4]);
    Ok(())
}

#[test]
fn two_boundaries_of_a_step_share_one_run_of_ranks() -> Outcome {
    let registry = registry()?;
    let mut track = track_of(&registry, 1)?;
    let mut ui = interface();
    let mut player = agent(60, 0);
    let tick = track.tick;
    // A lot without a step, at the step still to open: the calls of the interface; the game
    // action dated for that step waits.
    moved(&registry, &mut player, 1)?;
    for value in 1..=2 {
        let _ = registry.call(
            &mut ui,
            CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
        );
    }
    track.lot_without_step(&registry);
    // Then the commands of the systems for that step, and the lot that opens it, which plays
    // the game action, with one call more: their ranks go on from those of the lot without
    // a step.
    send_from_systems(&registry, &mut track);
    let _ = registry.call(&mut ui, CallRequest::json("demo.set", "{\"value\":3}"));
    track.step(&registry);
    let ranks = ranks_at(&registry, tick);
    let sources: Vec<(u32, SourceId)> = ranks
        .iter()
        .map(|(rank, source, ..)| (*rank, *source))
        .collect();
    assert_eq!(
        sources,
        [
            (0, ui.id()),
            (1, ui.id()),
            (2, SourceId::SYSTEM),
            (3, SourceId::SYSTEM),
            (4, player.id()),
            (5, ui.id()),
        ],
        "one order for the step, no gap, no rank twice: {ranks:?}"
    );
    Ok(())
}

#[test]
fn a_lot_without_step_plays_no_dated_action() -> Outcome {
    let registry = registry()?;
    let mut track = track_of(&registry, 1)?;
    let mut player = agent(60, 0);
    let tick = track.tick;
    let action = moved(&registry, &mut player, 7)?;
    // A lot without a step: nothing played, nothing answered, nothing lost.
    let report = track.lot_without_step(&registry);
    assert_eq!(report.play_applied, 0);
    assert!(track.world.moves.is_empty());
    assert_eq!(track.commands.dated(), 1);
    assert!(drain(&registry).is_empty());
    // The lot that opens its step plays it there.
    let report = track.step(&registry);
    assert_eq!(report.play_applied, 1);
    assert_eq!(track.world.moves, [(0, 7)]);
    assert_eq!(track.commands.dated(), 0);
    let answered = KeptAnswers::default().take(&registry, action);
    assert!(
        answered
            .as_ref()
            .is_some_and(|envelope| envelope.applied_at_tick == Some(TickIndex(tick))),
        "{answered:?}"
    );
    assert_eq!(ranks_at(&registry, tick), [(0, player.id(), true, 0)]);
    Ok(())
}

#[test]
fn an_undated_action_in_a_pause_plays_at_the_first_step_opened() -> Outcome {
    let registry = registry()?;
    let mut track = track_of(&registry, 1)?;
    let mut player = agent(60, 0);
    let tick = track.tick;
    // A pause: a lot without a step, then a game action without a date.
    track.lot_without_step(&registry);
    let action = moved(&registry, &mut player, 7)?;
    // The lot that opens the step plays it there, not a step later.
    let report = track.step(&registry);
    assert_eq!(report.play_applied, 1);
    assert_eq!(track.world.moves, [(0, 7)]);
    let answered = KeptAnswers::default().take(&registry, action);
    assert!(
        answered
            .as_ref()
            .is_some_and(|envelope| envelope.applied_at_tick == Some(TickIndex(tick))),
        "{answered:?}"
    );
    Ok(())
}

#[test]
fn same_ranks_and_identities_on_replay() -> Outcome {
    let played = PlayedStep::play()?.outcome();
    assert_eq!(played.0.len(), 4);
    // Played again from the start: the same ranks, sources, stamps, identities.
    assert_eq!(PlayedStep::play()?.outcome(), played);
    Ok(())
}

#[test]
fn sent_calls_allocate_nothing() -> Outcome {
    let registry = registry()?;
    let mut track = track_of(&registry, 1)?;
    let mut ui = interface();
    let mut player = agent(61, 0);
    // Warm: a first step that begins with commands of the systems.
    send_from_systems(&registry, &mut track);
    track.step_with(&registry, None);
    let _ = drain(&registry);
    for round in 0..16 {
        let _ = registry.call(
            &mut ui,
            CallRequest::json("demo.set", &format!("{{\"value\":{}}}", round + 2)),
        );
        moved(&registry, &mut player, 1)?;
        let counted = allocations_of!(|| {
            send_from_systems(&registry, &mut track);
            track.step_with(&registry, None);
        });
        assert_eq!(counted, 0, "round {round}");
        let _ = drain(&registry);
    }
    Ok(())
}

/// Four identities of a fresh track: the first three drawn by its systems through the sink
/// (or, `through_sink` false, by its boundary), the last by its boundary.
fn drawn_on_a_fresh_track(through_sink: bool) -> Outcome<Vec<StableId>> {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let tick = TickIndex(track.tick);
    let mut drawn: Vec<StableId> = if through_sink {
        let mut sink =
            track
                .commands
                .sent_calls(&registry, tick, TrackId::MAIN, &mut track.history, None);
        (0..3).map(|_| sink.ids().next()).collect()
    } else {
        (0..3).map(|_| track.commands.ids.next()).collect()
    };
    drawn.push(track.commands.ids.next());
    Ok(drawn)
}

#[test]
fn sent_calls_draw_track_identities() -> Outcome {
    let drawn = drawn_on_a_fresh_track(true)?;
    // Replayed: the same identities, in the same order.
    assert_eq!(drawn_on_a_fresh_track(true)?, drawn);
    // They are the track's own: the same as its boundary would draw, and it goes on after.
    assert_eq!(drawn_on_a_fresh_track(false)?, drawn);
    Ok(())
}

/// A global command of test that stands for the stop of the host: it sets the value every track
/// shares, so that a test sees it ran.
static GI_STOP: CommandDecl = CommandDecl::new(
    "gi.stop",
    "Stop the host of the tests.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Control(gi_set),
)
.examples(&[Example {
    args: "{\"value\":1}",
    result: None,
}])
.plan(gi_set_plan)
.global();

static GLOBAL_SET_OF: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&GI_SET, &GI_STOP],
    topics: &[],
};

/// One pass of node S2 on what `global` holds, measured: its allocations.
fn counted_pass(
    registry: &Registry,
    global: &mut GlobalCommands,
    main: &mut Track,
    lent: &mut TestWorld,
    tick: TickIndex,
) -> u64 {
    reported_pass(registry, global, main, lent, tick).0
}

/// One pass of node S2 on what `global` holds, measured: its allocations and its report.
fn reported_pass(
    registry: &Registry,
    global: &mut GlobalCommands,
    main: &mut Track,
    lent: &mut TestWorld,
    tick: TickIndex,
) -> (u64, BoundaryReport) {
    let mut report = BoundaryReport::default();
    let counted = allocations_of!(|| {
        report = apply_global_writes(
            registry,
            global.input(lent, &mut main.history, tick, None, None),
        );
    });
    (counted, report)
}

/// What the page `command.status` counts as left for want of a place for answers: the
/// field published.
fn room_on_the_page(registry: &Registry) -> Outcome<u64> {
    let mut source = interface();
    let page = called_at_once(registry, &mut source, "command.status", "{}")?;
    let page: serde_json::Value = serde_json::from_str(&page.to_json(registry))?;
    // A number of 64 bits travels as text.
    Ok(page
        .pointer("/result/deferred_by_room")
        .and_then(serde_json::Value::as_str)
        .ok_or("the count on the page")?
        .parse()?)
}

/// The parts of a service lot of test: the registry, its main track, what the lot lends,
/// what node S2 holds.
struct BoundedService {
    registry: Registry,
    main: Track,
    lent: TestWorld,
    global: GlobalCommands,
}

impl BoundedService {
    /// A registry whose global queue and outbound queue hold their least places, its main
    /// track, what the lot lends, and what node S2 holds, opened once and warmed (what the
    /// storage of test makes at its first service is made); a stop passes the calls stuck
    /// before it after `STOP_WAIT_OF_TESTS_MS`.
    fn open() -> Outcome<Self> {
        Self::open_with_wait(STOP_WAIT_OF_TESTS_MS)
    }

    /// `open`, a stop passing the calls stuck before it after `wait_ms`
    /// (`command.stop_wait_max_ms`).
    fn open_with_wait(wait_ms: u32) -> Outcome<Self> {
        let mut values = settings();
        least_queues(&mut values);
        values.stop_wait_max_ms = wait_ms;
        let registry = registry_with(&values, host(true), |builder| {
            builder.add_set(&GLOBAL_SET_OF)?;
            builder.stop_command(&GI_STOP);
            Ok(())
        })?;
        let mut main = Track::open(&registry, TrackId::MAIN)?;
        let mut lent = TestWorld::lent(&main.limits);
        let mut global = registry.open_global().ok_or("a range of identities")?;
        counted_pass(&registry, &mut global, &mut main, &mut lent, TickIndex(0));
        Ok(Self {
            registry,
            main,
            lent,
            global,
        })
    }

    /// One pass of node S2, measured: its allocations and its report.
    fn pass(&mut self) -> (u64, BoundaryReport) {
        let played = TickIndex(self.main.tick);
        reported_pass(
            &self.registry,
            &mut self.global,
            &mut self.main,
            &mut self.lent,
            played,
        )
    }

    /// The table full: the outbound queue filled, then as many answers as the global queue
    /// holds calls, left in the table by a pass.
    fn fill_the_table(&mut self) -> Outcome {
        while self.registry.outbound.push(filler()).is_ok() {}
        let mut source = interface();
        for value in 0..i64::try_from(self.registry.global_queue.capacity())? {
            let _ = self.registry.call(
                &mut source,
                CallRequest::json("gi.set", &format!("{{\"value\":{value}}}")),
            );
        }
        self.main.step(&self.registry);
        self.pass();
        assert_eq!(self.global.waiting(), self.registry.global_queue.capacity());
        Ok(())
    }

    /// The table full (`fill_the_table`), then a first stop run by a pass, its answer in the
    /// place reserved for it: the places of the global queue.
    fn first_stop_holds_the_reserved_place(&mut self) -> Outcome<usize> {
        self.fill_the_table()?;
        let places = self.registry.global_queue.capacity();
        let CallTicket::Queued(_) = self.call("gi.stop", HALTED) else {
            return Err("the first stop is queued".into());
        };
        self.main.step(&self.registry);
        self.pass();
        assert_eq!(self.lent.value, HALTED);
        assert_eq!(self.global.waiting(), places + 1);
        Ok(places)
    }
}

#[test]
fn global_table_bound_holds_for_ends_and_retries() -> Outcome {
    let mut service = BoundedService::open()?;
    service.fill_the_table()?;
    let registry = &service.registry;
    // Ends applied in slices, and commands that wait for a retry, while the table is full.
    for number in 1..=3 {
        registry
            .poses
            .push(numbered(80, number))
            .map_err(|_| "a pose")?;
    }
    for number in 4..=5 {
        registry
            .later
            .push(numbered(80, number))
            .map_err(|_| "a place")?;
    }
    registry.retry_carried.store(true, Ordering::Release);
    let (counted, report) = service.pass();
    assert_eq!(counted, 0);
    // Each stays in its list, in its order; each counted, once, as left for want of a
    // place: the three ends and the two retries.
    let registry = &service.registry;
    assert_eq!((registry.poses.len(), registry.later.len()), (3, 2));
    assert_eq!((report.deferred_by_room, report.deferred_by_budget), (5, 0));
    assert_eq!(service.global.waiting(), registry.global_queue.capacity());
    // Nothing a pass may begin until a take makes room: no lot runs for them.
    assert!(
        !registry.global_work(),
        "the ends and the retry wait for room"
    );
    // Room made: the table goes out, then they come, the retry first, each list in order.
    let _ = drain(registry);
    let (counted, _) = service.pass();
    assert_eq!(counted, 0);
    let _ = drain(&service.registry);
    service.pass();
    let came: Vec<u32> = drain(&service.registry)
        .iter()
        .map(|envelope| envelope.invocation.seq)
        .collect();
    assert_eq!(came, [4, 5, 1, 2, 3]);
    Ok(())
}

#[test]
fn global_calls_behind_a_full_table_wait_for_a_take() -> Outcome {
    let mut service = BoundedService::open()?;
    service.fill_the_table()?;
    // Global calls handed to node S2 while its table is full: it can begin none of them.
    for value in 0..i64::try_from(service.registry.global_queue.capacity())? {
        let CallTicket::Queued(_) = service.call("gi.set", value) else {
            return Err("gi.set is queued".into());
        };
    }
    service.main.step(&service.registry);
    let (counted, _) = service.pass();
    assert_eq!(counted, 0);
    let registry = &service.registry;
    assert!(registry.global_queue.is_full());
    // A host that asks whether node S2 has work would run lots for nothing: none until a take.
    assert!(
        !registry.global_work(),
        "calls node S2 cannot begin are no work"
    );
    let _ = registry.take_outbound();
    assert!(registry.global_work(), "a take makes room");
    service.pass();
    assert!(
        service.registry.global_queue.len() < service.registry.global_queue.capacity(),
        "the pass a take brings moves on"
    );
    Ok(())
}

#[test]
fn global_commands_open_once_and_never_grow() -> Outcome {
    let BoundedService {
        registry,
        mut main,
        mut lent,
        mut global,
    } = BoundedService::open()?;
    // Opened once, before the first lot of service; its identities are a range of its own.
    let drawn = global
        .input(&mut lent, &mut main.history, TickIndex(0), None, None)
        .ids
        .next();
    assert_ne!(drawn, main.commands.ids.next());
    // The outbound queue full: every answer of a pass waits in its table.
    while registry.outbound.push(filler()).is_ok() {}
    let mut source = interface();
    let places = registry.global_queue.capacity();
    let batch = i64::try_from(places)?;
    // A batch of calls of the main track for S2, its values from `first` on: the global
    // queue full.
    let mut queue_batch = |main: &mut Track, first: i64| -> Outcome {
        for value in first..first + batch {
            let _ = registry.call(
                &mut source,
                CallRequest::json("gi.set", &format!("{{\"value\":{value}}}")),
            );
        }
        main.step(&registry);
        assert_eq!(registry.global_queue.len(), places);
        Ok(())
    };
    for round in 0..2 {
        let played = TickIndex(main.tick);
        queue_batch(&mut main, 0)?;
        // As many answers as the global queue held calls: the table reserved holds them.
        let counted = counted_pass(&registry, &mut global, &mut main, &mut lent, played);
        assert_eq!(counted, 0, "round {round}");
        assert_eq!(global.waiting(), places);
        // A second batch while the table and the outbound queue are full: it waits in the
        // global queue, the table never grows.
        queue_batch(&mut main, batch)?;
        let counted_before = room_on_the_page(&registry)?;
        for pass in 0..3 {
            let (counted, report) =
                reported_pass(&registry, &mut global, &mut main, &mut lent, played);
            assert_eq!(counted, 0, "round {round}, pass {pass}");
            assert_eq!(global.waiting(), places);
            assert_eq!(registry.global_queue.len(), places);
            // Left for want of a place, never by the budget.
            assert_eq!(
                (report.deferred_by_room, report.deferred_by_budget),
                (u32::try_from(places)?, 0)
            );
        }
        // Counted once however many passes they wait.
        assert_eq!(
            room_on_the_page(&registry)? - counted_before,
            u64::try_from(places)?
        );
        // Room made: the first batch goes out in its order, the second takes the table.
        let _ = drain(&registry);
        let counted = counted_pass(&registry, &mut global, &mut main, &mut lent, played);
        assert_eq!(counted, 0, "round {round}");
        assert_eq!(global.waiting(), places);
        assert_eq!(
            set_values(&drain(&registry)),
            (0..batch).collect::<Vec<_>>()
        );
        // Then the second, in its order.
        let counted = counted_pass(&registry, &mut global, &mut main, &mut lent, played);
        assert_eq!(counted, 0, "round {round}");
        assert_eq!(global.waiting(), 0);
        let out = drain(&registry);
        assert_eq!(set_values(&out), (batch..2 * batch).collect::<Vec<_>>());
        // Full again for the next round.
        for _ in 0..out.len() {
            registry
                .outbound
                .push(filler())
                .map_err(|_| "a place out")?;
        }
    }
    Ok(())
}

/// The values the answers of `gi.set` among `out` set, in their order.
fn set_values(out: &[Box<Envelope>]) -> Vec<i64> {
    out.iter()
        .filter_map(|envelope| envelope.result_as::<ValueResult>().map(|set| set.value))
        .collect()
}

#[test]
fn code_outside_the_registry_is_recorded_as_no_code() -> Outcome {
    let registry = registry()?;
    let outside = t3dd_base::ErrorCode::declare("demo.never_declared");
    // The one marker of the record, whoever writes it.
    assert_eq!(registry.code_rank(outside), crate::record::NO_CODE);
    assert_ne!(
        registry.code_rank(codes::INVALID_ARGUMENTS),
        crate::record::NO_CODE
    );
    Ok(())
}

/// Fixed (test): how long the calls before a stop may stay stuck, nothing taken, before the
/// stop passes them (`command.stop_wait_max_ms`) in the services of these tests: short, so that
/// a test waits little, and far past the time a few boundaries and passes take one after the
/// other, so that none of them sees it run out.
const STOP_WAIT_OF_TESTS_MS: u32 = 250;

impl BoundedService {
    /// A boundary of the main track that finds a stop held behind calls a blocking holds, then,
    /// nothing taken, the wait of `command.stop_wait_max_ms` run out, a boundary that releases
    /// it and a pass of node S2 that runs it ahead of them (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §5). What the pass allocated.
    fn past_a_blocking(&mut self) -> u64 {
        self.main.step(&self.registry);
        self.until_the_stop_is_due();
        self.main.step(&self.registry);
        self.pass().0
    }

    /// A boundary of the main track, measured: its allocations.
    fn counted_step(&mut self) -> u64 {
        let (main, registry) = (&mut self.main, &self.registry);
        allocations_of!(|| {
            main.step(registry);
        })
    }

    /// Waits until no due of the stop is ahead (`Registry::stop_due`): sleeps until the due read,
    /// never a sleep of a fixed length, then looks again.
    fn until_the_stop_is_due(&self) {
        while let Some(due) = self.registry.stop_due() {
            if self.until(due) {
                return;
            }
        }
    }

    /// Sleeps until the clock of the registry reads `at`, as long as it says is left: whether it
    /// was past already.
    fn until(&self, at: Nanos) -> bool {
        let mut past = true;
        loop {
            let left = at.saturating_since(self.registry.clock.now());
            if left.0 == 0 {
                return past;
            }
            past = false;
            std::thread::sleep(std::time::Duration::from_nanos(left.0));
        }
    }

    /// Passes of node S2, each after the due of the stop it found, until the stop of test has
    /// written `value`: whether it did within `ROUNDS_AFTER` passes.
    fn passes_until_the_stop_runs(&mut self, value: i64) -> bool {
        for _ in 0..ROUNDS_AFTER {
            self.pass();
            if self.lent.value == value {
                return true;
            }
            self.until_the_stop_is_due();
        }
        false
    }

    /// Calls `name` with the value `value` as a person.
    fn call(&self, name: &str, value: i64) -> CallTicket {
        self.registry.call(
            &mut interface(),
            CallRequest::json(name, &format!("{{\"value\":{value}}}")),
        )
    }

    /// Every queue on the way of a global call full, as a caller that never reads its answers
    /// leaves them: the outbound queue and the table of node S2 (`fill_the_table`), the global
    /// queue behind them, then the main track, whose boundary keeps the answers it refuses
    /// until its tables are full, and its queue: the gate refuses `gi.set`, `busy`.
    fn fill_every_queue(&mut self) -> Outcome {
        self.fill_the_table()?;
        let places = i64::try_from(self.registry.global_queue.capacity())?;
        // The global queue, the waiting table of the main track, then its queue.
        for _ in 0..3 {
            for value in 0..places {
                let _ = self.call("gi.set", value);
            }
            self.main.step(&self.registry);
        }
        while let CallTicket::Queued(_) = self.call("gi.set", 0) {}
        self.pass();
        assert!(self.registry.global_queue.is_full());
        assert_eq!(self.global.waiting(), self.registry.global_queue.capacity());
        match self.call("gi.set", 0) {
            CallTicket::Ready(refused) => {
                assert_eq!(refused.error_code(), Some(codes::BUSY));
            }
            CallTicket::Queued(_) => return Err("a place left for gi.set".into()),
        }
        Ok(())
    }
}

/// The value the stop of test writes.
const HALTED: i64 = 77;

#[test]
fn a_stop_passes_every_queue_filled_by_a_caller_that_never_reads() -> Outcome {
    let mut service = BoundedService::open()?;
    service.fill_every_queue()?;
    // The stop takes its own place; the boundary of the main track, which can read no call,
    // holds it once, then, nothing read nor taken since, releases it, and asks for node S2.
    let CallTicket::Queued(stop) = service.call("gi.stop", HALTED) else {
        return Err("the stop is refused while the queues are full".into());
    };
    assert!(service.registry.stop_waits_for_the_read());
    let clock = service.registry.clock;
    let before = clock.now();
    let held = service.counted_step();
    let after = clock.now();
    assert_eq!(held, 0, "the boundary that holds the stop allocated");
    // The wait runs from the boundary that found the blocking, a time and not a count of lots:
    // the boundaries and passes that come meanwhile, nothing taken, let the stop wait.
    let wait = NanoDuration::from_millis(u64::from(STOP_WAIT_OF_TESTS_MS));
    let due = service.registry.stop_due().ok_or("a due of the stop")?;
    assert!(due >= before.saturating_add(wait) && due <= after.saturating_add(wait));
    // Each judged only when it ended before the due: a machine that holds the test past it
    // may let the stop pass, as it should.
    for _ in 0..3 {
        assert_eq!(
            service.counted_step(),
            0,
            "a boundary that keeps the stop held allocated"
        );
        let (counted, _) = service.pass();
        if clock.now() >= due {
            break;
        }
        assert!(
            service.registry.stop_waits_for_the_read(),
            "the stop held before its due"
        );
        assert_eq!(counted, 0);
        assert_ne!(service.lent.value, HALTED, "the stop run before its due");
        assert_eq!(service.registry.stop_due(), Some(due), "nothing moved");
    }
    service.until_the_stop_is_due();
    assert_eq!(
        service.counted_step(),
        0,
        "the boundary that releases the stop allocated"
    );
    assert!(!service.registry.stop_waits_for_the_read());
    // Node S2 finds the global calls before it held by the same blocking, judged already: it
    // runs the stop ahead of them at once, its answer in the place reserved, nothing allocated.
    let (counted, _) = service.pass();
    assert_eq!(counted, 0);
    assert_eq!(service.lent.value, HALTED, "the stop ran");
    assert_eq!(service.registry.stop_due(), None);
    let places = service.registry.global_queue.capacity();
    assert_eq!(service.global.waiting(), places + 1);
    assert!(service.registry.stop_lane.is_empty());
    // Its answer goes out in the order of the table, once room is made.
    let mut answered = None;
    let mut answers = KeptAnswers::default();
    for _ in 0..4 {
        if let Some(envelope) = answers.take(&service.registry, stop) {
            answered = Some(envelope.status);
            break;
        }
        service.pass();
    }
    assert_eq!(answered, Some(Status::Done));
    Ok(())
}

#[test]
fn two_stops_take_one_place() -> Outcome {
    let mut service = BoundedService::open()?;
    service.fill_every_queue()?;
    let places = service.registry.global_queue.capacity();
    // The first takes the place; the second goes the way of any call, and the queues are full.
    let CallTicket::Queued(_) = service.call("gi.stop", HALTED) else {
        return Err("the first stop is refused".into());
    };
    match service.call("gi.stop", HALTED + 1) {
        CallTicket::Ready(refused) => {
            assert_eq!(refused.error_code(), Some(codes::BUSY));
        }
        CallTicket::Queued(_) => return Err("the second stop took a place".into()),
    }
    assert_eq!(service.registry.stop_lane.len(), 1);
    service.past_a_blocking();
    assert_eq!(service.lent.value, HALTED);
    assert_eq!(service.global.waiting(), places + 1);
    // A stop again while the answer of the first holds the reserved place: it waits in its
    // place, the table never past its reserve, and asks for no lot until a take.
    let CallTicket::Queued(_) = service.call("gi.stop", HALTED + 2) else {
        return Err("the place of the stop is free".into());
    };
    let counted = service.past_a_blocking();
    assert_eq!(counted, 0);
    assert_eq!(service.lent.value, HALTED, "no place for its answer yet");
    assert_eq!(service.global.waiting(), places + 1);
    assert_eq!(service.registry.stop_lane.len(), 1);
    assert!(!service.registry.global_work());
    assert_eq!(service.registry.stop_due(), None);
    // Room made: the calls before it go on, then, once they find no room again and the wait
    // ran out, none taken, it runs ahead of them.
    let _ = drain(&service.registry);
    assert!(service.passes_until_the_stop_runs(HALTED + 2));
    assert!(service.registry.stop_lane.is_empty());
    Ok(())
}

#[test]
fn a_stop_runs_after_the_calls_before_it() -> Outcome {
    let mut service = BoundedService::open()?;
    // A call, then the stop, from the same source.
    let CallTicket::Queued(_) = service.call("gi.set", HALTED + 1) else {
        return Err("the call is queued".into());
    };
    let CallTicket::Queued(_) = service.call("gi.stop", HALTED) else {
        return Err("the stop is queued".into());
    };
    // Node S2 before the boundary of the main track has read the call: the stop waits.
    service.pass();
    assert_eq!(
        service.lent.value, 0,
        "nothing ran before the call was read"
    );
    assert!(!service.registry.global_work());
    // The boundary hands the call to node S2 and releases the stop: the call runs, then the
    // stop.
    service.main.step(&service.registry);
    service.pass();
    assert_eq!(service.lent.value, HALTED);
    assert!(service.registry.stop_lane.is_empty());
    // A dry run of the stop takes no place of its own.
    let ticket = service.registry.call(
        &mut interface(),
        CallRequest::json("gi.stop", "{\"value\":1}").dry_run(),
    );
    assert!(matches!(ticket, CallTicket::Queued(_)));
    assert!(service.registry.stop_lane.is_empty());
    Ok(())
}

/// The preparation of `gi.stop_prepared`: it answers alone.
fn stop_prepared(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    _ctx: &mut ControlCtx<'_>,
) -> Result<crate::decl::Prepared, CommandError> {
    Ok(crate::decl::Prepared::Answered(Applied::Done))
}

/// The handler of `gi.stop_saved`: it writes nothing.
fn stop_saved(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    _ctx: &mut crate::context::PersistCtx<'_>,
) -> HandlerResult {
    Ok(Applied::Done)
}

/// The step of the job of `gi.stop_in_a_job`: done at once.
fn stop_in_a_job(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    _ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    Ok(JobStep::Done)
}

/// The example of the stops of test out of their rules.
const STOP_EXAMPLES: &[Example] = &[Example {
    args: "{\"value\":1}",
    result: None,
}];

/// A global command run at the boundary, without a job, but prepared at node S2.
static GI_STOP_PREPARED: CommandDecl = CommandDecl::new(
    "gi.stop_prepared",
    "Stop the host after a preparation.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Destroy(demo_erase),
)
.examples(STOP_EXAMPLES)
.plan(gi_set_plan)
.destructive(VALUE_LOST)
.global()
.prepared_at_boundary(stop_prepared);

/// A global command run at the boundary, without a preparation, of class persist.
static GI_STOP_SAVED: CommandDecl = CommandDecl::new(
    "gi.stop_saved",
    "Stop the host by writing files.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Persist(stop_saved),
)
.examples(STOP_EXAMPLES)
.plan(gi_set_plan)
.global();

/// A global command run at the boundary, without a preparation, as a job.
static GI_STOP_IN_A_JOB: CommandDecl = CommandDecl::new(
    "gi.stop_in_a_job",
    "Stop the host in a job.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: crate::decl::Effect::Control,
        run: stop_in_a_job,
    },
)
.examples(STOP_EXAMPLES)
.plan(gi_set_plan)
.global();

/// A global command without a preparation nor a job, but played at once.
static GI_STOP_AT_ONCE: CommandDecl = CommandDecl::new(
    "gi.stop_at_once",
    "Stop the host at once.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Control(gi_set),
)
.examples(STOP_EXAMPLES)
.plan(gi_set_plan)
.phase(Phase::Immediate)
.global();

/// Commands that each break one rule of the stop of the host, and only that one.
static STOPS_OUT_OF_RULES: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[
        &GI_STOP_PREPARED,
        &GI_STOP_SAVED,
        &GI_STOP_IN_A_JOB,
        &GI_STOP_AT_ONCE,
    ],
    topics: &[],
};

#[test]
fn a_stop_command_out_of_its_rules_is_refused_at_the_freeze() {
    // The code of the refusal of the freeze, if any, of `set` with `stop` as the stop.
    let frozen = |set: &'static CommandSet, stop: Option<&'static CommandDecl>| {
        registry_with(&settings(), host(true), |builder| {
            builder.add_set(set)?;
            if let Some(decl) = stop {
                builder.stop_command(decl);
            }
            Ok(())
        })
        .err()
        .map(|error| error.code())
    };
    // A command of a track, and a command of no set added.
    assert_eq!(
        frozen(&GLOBAL_SET_OF, Some(&DEMO_SET)),
        Some(codes::DECLARATION_INVALID)
    );
    assert_eq!(
        frozen(&super::gate_extra::EXTRA, Some(&GI_STOP)),
        Some(codes::DECLARATION_INVALID)
    );
    // Each other rule alone: a preparation, a class persist, a job, a phase other than the
    // boundary. Each command is a valid one, the set freezing without a stop; only as the stop
    // is it refused.
    assert_eq!(frozen(&STOPS_OUT_OF_RULES, None), None);
    for &decl in STOPS_OUT_OF_RULES.commands {
        assert_eq!(
            frozen(&STOPS_OUT_OF_RULES, Some(decl)),
            Some(codes::DECLARATION_INVALID),
            "{}",
            decl.name
        );
    }
}

#[test]
fn a_stop_waits_for_the_calls_the_budget_cut() -> Outcome {
    let mut service = BoundedService::open()?;
    // One call applied per boundary: the others wait, read before the stop.
    service.main.budget = crate::settings::BoundaryBudget {
        budget_permille: 1,
        ..crate::settings::BoundaryBudget::with_defaults(1)
    };
    let places = i64::try_from(service.registry.global_queue.capacity())?;
    let CallTicket::Queued(_) = service.registry.call(
        &mut interface(),
        CallRequest::json("demo.set", "{\"value\":1}"),
    ) else {
        return Err("demo.set is queued".into());
    };
    for value in 1..places {
        let CallTicket::Queued(_) = service.call("gi.set", value) else {
            return Err("gi.set is queued".into());
        };
    }
    let CallTicket::Queued(_) = service.call("gi.stop", HALTED) else {
        return Err("the stop is queued".into());
    };
    // The read fills the tables of the boundary, which applies one call and keeps the others:
    // the stop waits for them.
    let report = service.main.step(&service.registry);
    assert!(report.deferred_by_budget > 0);
    assert!(
        service.registry.stop_waits_for_the_read(),
        "the stop waits for the calls the budget cut"
    );
    // The next boundary hands them to node S2, which runs them, then the stop.
    service.main.step(&service.registry);
    assert!(!service.registry.stop_waits_for_the_read());
    service.pass();
    assert_eq!(service.lent.value, HALTED, "the stop ran after them");
    assert!(service.registry.global_queue.is_empty());
    assert!(service.registry.stop_lane.is_empty());
    Ok(())
}

#[test]
fn a_stop_waits_its_turn_behind_a_slow_reader() -> Outcome {
    // A wait no turn of the test comes near, whatever holds the machine: the reader moves the
    // calls on long before.
    let mut service = BoundedService::open_with_wait(SLOW_READER_WAIT_MS)?;
    service.fill_every_queue()?;
    let CallTicket::Queued(_) = service.call("gi.stop", HALTED) else {
        return Err("the stop is refused while the queues are full".into());
    };
    // A reader that takes one answer a turn, while several boundaries and passes run, far
    // within the wait: every blocking ahead of the stop moves on, and the stop runs once the
    // calls before it ran.
    for _ in 0..SLOW_TURNS {
        let _ = service.registry.take_outbound();
        for _ in 0..LOTS_PER_TAKE {
            service.main.step(&service.registry);
            service.pass();
        }
        if service.lent.value == HALTED {
            let registry = &service.registry;
            assert!(
                registry.global_queue.is_empty() && registry.global_front.is_empty(),
                "the stop ran ahead of the global calls before it"
            );
            // Every answer taken now: no call before the stop is left to run after it.
            for _ in 0..SLOW_TURNS {
                let _ = drain(&service.registry);
                service.main.step(&service.registry);
                service.pass();
            }
            assert_eq!(service.lent.value, HALTED, "a call ran after the stop");
            return Ok(());
        }
    }
    Err("the stop never ran".into())
}

/// Fixed (test): how many turns a reader that takes one answer a turn is given to let the
/// stop run: far past the places of every queue on its way.
const SLOW_TURNS: usize = 1000;

/// Fixed (test): the boundaries and passes that run between two takes of a slow reader: more
/// than one, so that a blocking judged by a count of lots would let the stop pass.
const LOTS_PER_TAKE: usize = 3;

/// Fixed (test): the wait of the stop behind a slow reader (`command.stop_wait_max_ms`), a
/// minute: never reached, since the calls before the stop, which each take moves on, start it
/// again.
const SLOW_READER_WAIT_MS: u32 = 60_000;

#[test]
fn a_stop_waiting_for_the_place_of_its_answer_is_no_work() -> Outcome {
    let mut service = BoundedService::open()?;
    service.first_stop_holds_the_reserved_place()?;
    // A second one, released, waits for that place: no lot runs for it until a take.
    let CallTicket::Queued(_) = service.call("gi.stop", HALTED + 1) else {
        return Err("the second stop is queued".into());
    };
    service.main.step(&service.registry);
    service.pass();
    assert_eq!(service.lent.value, HALTED, "no place for its answer yet");
    assert!(
        !service.registry.global_work(),
        "a stop with no place for its answer is no work"
    );
    let _ = service.registry.take_outbound();
    assert!(service.registry.global_work(), "room made");
    service.pass();
    assert_eq!(service.lent.value, HALTED + 1);
    assert!(service.registry.stop_lane.is_empty());
    Ok(())
}

#[test]
fn a_stop_without_the_place_of_its_answer_follows_no_due() -> Outcome {
    let mut service = BoundedService::open()?;
    let places = service.first_stop_holds_the_reserved_place()?;
    // Global calls handed to the global queue, then a second stop behind them, released.
    for value in 0..i64::try_from(places)? {
        let CallTicket::Queued(_) = service.call("gi.set", value) else {
            return Err("gi.set is queued".into());
        };
    }
    service.main.step(&service.registry);
    assert!(service.registry.global_queue.is_full());
    let CallTicket::Queued(_) = service.call("gi.stop", HALTED + 1) else {
        return Err("the second stop is queued".into());
    };
    service.main.step(&service.registry);
    assert!(!service.registry.stop_waits_for_the_read());
    // Node S2 finds no place for its answer: it follows no due of a wait behind the calls
    // before it, so that no lot is asked for when it would come; a take wakes it.
    service.pass();
    assert_eq!(service.lent.value, HALTED, "no place for its answer yet");
    assert_eq!(service.registry.stop_due(), None);
    assert_eq!(service.registry.stop_due_or_wake(), None);
    assert!(!service.registry.global_work());
    Ok(())
}

#[test]
fn a_stop_held_behind_a_full_table_wakes_the_main_track_at_its_due() -> Outcome {
    let mut service = BoundedService::open()?;
    let wakes = super::count_service_wakes(&service.registry);
    service.fill_every_queue()?;
    let CallTicket::Queued(_) = service.call("gi.stop", HALTED) else {
        return Err("the stop is refused while the queues are full".into());
    };
    // The boundary finds the stop held behind its table full of answers waiting for room, writes
    // the due of the wait, and lowers the mark: no deposit can wake the track now.
    service.main.step(&service.registry);
    assert!(service.registry.stop_waits_for_the_read());
    let table_full = service
        .registry
        .track(TrackId::MAIN)
        .is_some_and(|main| main.table_full.load(Ordering::Relaxed));
    assert!(table_full, "the table of the main track is full");
    assert!(!service.registry.calls_waiting(TrackId::MAIN));
    service.until_the_stop_is_due();
    // The due past: the main track is woken by its mark as it is, its table full or not, once.
    let before = super::global_service::wakes_of(&wakes);
    assert_eq!(service.registry.stop_due_or_wake(), None);
    assert!(
        service.registry.calls_waiting(TrackId::MAIN),
        "the lot that judges the stop is asked for"
    );
    assert_eq!(super::global_service::wakes_of(&wakes), before + 1);
    Ok(())
}

/// In a host without a waker of the service, which reads the marks itself: the due past, the
/// mark of the main track says the lot that judges the stop.
#[test]
fn a_stop_held_past_its_due_marks_the_main_track_without_a_waker() -> Outcome {
    let mut service = BoundedService::open()?;
    service.fill_every_queue()?;
    let CallTicket::Queued(_) = service.call("gi.stop", HALTED) else {
        return Err("the stop is refused while the queues are full".into());
    };
    service.main.step(&service.registry);
    assert!(!service.registry.calls_waiting(TrackId::MAIN));
    service.until_the_stop_is_due();
    assert_eq!(service.registry.stop_due_or_wake(), None);
    assert!(service.registry.calls_waiting(TrackId::MAIN));
    service.main.step(&service.registry);
    assert!(
        !service.registry.stop_waits_for_the_read(),
        "the stop is released"
    );
    Ok(())
}

#[test]
fn a_stop_passes_a_reader_that_takes_only_what_another_track_gives() -> Outcome {
    let mut service = BoundedService::open()?;
    service.fill_every_queue()?;
    let CallTicket::Queued(_) = service.call("gi.stop", HALTED) else {
        return Err("the stop is refused while the queues are full".into());
    };
    let clock = service.registry.clock;
    let wait = NanoDuration::from_millis(u64::from(STOP_WAIT_OF_TESTS_MS));
    let began = clock.now();
    // A reader takes an answer far more often than the wait, and another track gives one more
    // each time: the outbound queue stays full, no call before the stop moves, and the stop
    // passes them once the wait ran out.
    let pace = NanoDuration::from_millis(u64::from(STOP_WAIT_OF_TESTS_MS / READER_PACES));
    let mut next_take = began;
    for _ in 0..READER_TURNS {
        let _ = service.registry.take_outbound();
        service
            .registry
            .outbound
            .push(filler())
            .map_err(|_| "the place the take made")?;
        service.main.step(&service.registry);
        service.pass();
        if service.lent.value == HALTED {
            assert!(
                clock.now() >= began.saturating_add(wait),
                "the stop ran before its wait"
            );
            return Ok(());
        }
        next_take = next_take.saturating_add(pace);
        service.until(next_take);
    }
    Err("the takes of a reader held the stop back".into())
}

/// Fixed (test): how many takes of a reader come within the wait of the stop: the pace of the
/// reader, a part of `STOP_WAIT_OF_TESTS_MS`.
const READER_PACES: u32 = 5;

/// Fixed (test): how many takes the reader makes before the stop must have passed: eight
/// times the wait.
const READER_TURNS: u32 = READER_PACES * 8;

#[test]
fn a_stop_released_before_its_deposit_is_no_work() -> Outcome {
    let service = BoundedService::open()?;
    let registry = &service.registry;
    // The boundary released the place the gate took, before the gate deposited the stop: no lot
    // runs for a lane still empty; the deposit is work.
    registry
        .stop_state
        .store(crate::registry::STOP_RELEASED, Ordering::Release);
    assert!(!registry.global_work(), "an empty lane is no work");
    registry
        .stop_lane
        .push(filler())
        .map_err(|_| "the place of the stop")?;
    assert!(registry.global_work(), "the stop deposited");
    Ok(())
}

#[test]
fn a_stop_waits_for_the_reads_before_it() -> Outcome {
    let mut service = BoundedService::open()?;
    let _wakes = super::count_service_wakes(&service.registry);
    let read = |service: &BoundedService| {
        service
            .registry
            .call(&mut interface(), CallRequest::json("demo.get", "{}"))
    };
    // A read with node 2 already, then a read and the stop in the queue.
    let CallTicket::Queued(_) = read(&service) else {
        return Err("demo.get is queued".into());
    };
    service.main.step_leaving_reads(&service.registry);
    let CallTicket::Queued(_) = read(&service) else {
        return Err("demo.get is queued".into());
    };
    let CallTicket::Queued(_) = service.call("gi.stop", HALTED) else {
        return Err("the stop is queued".into());
    };
    // Both reads still with node 2: the stop waits for them, and the next lot is asked for.
    service.main.step_leaving_reads(&service.registry);
    assert_eq!(crate::boundary::boundary_read_count(&service.main.world), 2);
    assert!(
        service.registry.stop_waits_for_the_read(),
        "the stop waits for the reads before it"
    );
    assert!(
        service.registry.calls_waiting(TrackId::MAIN),
        "the next lot is asked for"
    );
    service.pass();
    assert_ne!(service.lent.value, HALTED);
    // Node 2 plays them in the lot after; the boundary after it releases the stop.
    service.main.step(&service.registry);
    assert!(service.registry.stop_waits_for_the_read());
    service.main.step(&service.registry);
    assert!(!service.registry.stop_waits_for_the_read());
    service.pass();
    assert_eq!(service.lent.value, HALTED);
    Ok(())
}

#[test]
fn a_stop_passes_reads_before_it_that_node_2_never_plays() -> Outcome {
    let mut service = BoundedService::open()?;
    let _wakes = super::count_service_wakes(&service.registry);
    let CallTicket::Queued(_) = service
        .registry
        .call(&mut interface(), CallRequest::json("demo.get", "{}"))
    else {
        return Err("demo.get is queued".into());
    };
    service.main.step_leaving_reads(&service.registry);
    let CallTicket::Queued(_) = service.call("gi.stop", HALTED) else {
        return Err("the stop is queued".into());
    };
    let clock = service.registry.clock;
    let wait = NanoDuration::from_millis(u64::from(STOP_WAIT_OF_TESTS_MS));
    let began = clock.now();
    // Node 2 never plays the read before the stop, lot after lot, as when the writes of other
    // sources leave it no time: the stop waits for it, then passes it once the wait ran out,
    // never before.
    for _ in 0..ROUNDS_AFTER {
        service.main.step_leaving_reads(&service.registry);
        assert_eq!(crate::boundary::boundary_read_count(&service.main.world), 1);
        if !service.registry.stop_waits_for_the_read() {
            assert!(
                clock.now() >= began.saturating_add(wait),
                "the stop passed the read before its wait"
            );
            service.pass();
            assert_eq!(service.lent.value, HALTED);
            return Ok(());
        }
        assert!(
            service.registry.calls_waiting(TrackId::MAIN),
            "the next lot is asked for"
        );
        service.until_the_stop_is_due();
    }
    Err("a read node 2 never plays held the stop back".into())
}

#[test]
fn a_stop_released_counts_the_head_of_the_global_queue() -> Outcome {
    let service = BoundedService::open()?;
    let registry = &service.registry;
    registry
        .global_front
        .push(filler())
        .map_err(|_| "the head of the global queue")?;
    registry
        .global_queue
        .push(filler())
        .map_err(|_| "a place of the global queue")?;
    registry
        .stop_state
        .store(crate::registry::STOP_HELD, Ordering::Release);
    registry.release_stop();
    assert_eq!(registry.stop_ahead.load(Ordering::Relaxed), 2);
    Ok(())
}

/// Fixed (test): how many stops each of the two callers of `stops_asked_at_once_are_each_answered`
/// asks at once.
const RACING_STOPS: usize = 300;
/// Fixed (test): the most rounds a test of the stop gives the service before it judges:
/// rounds of a boundary and a pass to answer every stop once asked
/// (`stops_asked_at_once_are_each_answered`), passes of node S2 until the stop runs
/// (`BoundedService::passes_until_the_stop_runs`), and lots that leave the read before the
/// stop unplayed until the stop passes it
/// (`a_stop_passes_reads_before_it_that_node_2_never_plays`).
const ROUNDS_AFTER: usize = 1000;

#[test]
fn stops_asked_at_once_are_each_answered() -> Outcome {
    let BoundedService {
        registry,
        mut main,
        mut lent,
        mut global,
    } = BoundedService::open()?;
    let asked_done = AtomicUsize::new(0);
    let mut answered = std::collections::HashSet::new();
    let queued = std::thread::scope(|scope| {
        let callers: Vec<_> = (2..4)
            .map(|number| {
                let (registry, asked_done) = (&registry, &asked_done);
                scope.spawn(move || {
                    let mut source = CallSource::interface(number);
                    let mut queued = Vec::with_capacity(RACING_STOPS);
                    for value in 0..RACING_STOPS {
                        let ticket = registry.call(
                            &mut source,
                            CallRequest::json("gi.stop", &format!("{{\"value\":{value}}}")),
                        );
                        if let CallTicket::Queued(invocation) = ticket {
                            queued.push(invocation);
                        }
                    }
                    asked_done.fetch_add(1, Ordering::Release);
                    queued
                })
            })
            .collect();
        // The service turns while they ask, at most the bound of a wait: a caller that failed is
        // said by its join.
        let _asked = until_within(TEST_WAIT_LIMIT, core::time::Duration::ZERO, &mut || {
            if asked_done.load(Ordering::Acquire) >= callers.len() {
                return true;
            }
            main.step(&registry);
            let played = TickIndex(main.tick);
            reported_pass(&registry, &mut global, &mut main, &mut lent, played);
            answered.extend(drain(&registry).iter().map(|envelope| envelope.invocation));
            false
        });
        callers
            .into_iter()
            .flat_map(|caller| caller.join().unwrap_or_else(|_| panic!("a caller ends")))
            .collect::<Vec<_>>()
    });
    for _ in 0..ROUNDS_AFTER {
        if queued
            .iter()
            .all(|invocation| answered.contains(invocation))
        {
            break;
        }
        main.step(&registry);
        let played = TickIndex(main.tick);
        reported_pass(&registry, &mut global, &mut main, &mut lent, played);
        answered.extend(drain(&registry).iter().map(|envelope| envelope.invocation));
    }
    let lost = queued
        .iter()
        .filter(|invocation| !answered.contains(invocation))
        .count();
    assert_eq!(lost, 0, "stops queued and never answered");
    assert!(registry.stop_lane.is_empty());
    Ok(())
}
