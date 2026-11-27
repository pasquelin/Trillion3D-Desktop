//! The boundary as the loop of the engine sees it (docs/design/commandes.md, amendment 34):
//! the hook called around each game action and before each change of players, the sink of
//! the commands the systems send and its one order of ranks, what node S2 holds of its own.

use t3dd_base::{Nanos, StableId};

use super::*;
use crate::boundary::{
    GlobalCommands, SentCommandSink, apply_global_writes, apply_surface_writes,
    boundary_read_count, play_boundary_reads, run_sent_erased,
};
use crate::codes;
use crate::decl::{CommandId, PlayArgs};
use crate::endpoint::Grants;
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};
use crate::ids::{AuthorKind, CallOrigin, SourceId};
use crate::play::{BoundaryHook, ChangeRoute, PlayStamp, PlayerChange};

/// What a hook of test saw, its tables reserved before the boundary.
struct RecordingHook {
    /// The stamps of the actions before they are applied.
    before: Vec<PlayStamp>,
    /// The stamps and moves of the actions applied.
    after: Vec<(PlayStamp, i32)>,
    /// The changes of players asked.
    changes: Vec<PlayerChange>,
    /// The player whose actions it refuses.
    refused: Option<PlayerId>,
    /// Where it sends a change of players.
    route: ChangeRoute,
}

/// Places of the tables of a hook of test, past what a test sends.
const HOOK_PLACES: usize = 512;

impl RecordingHook {
    fn new(route: ChangeRoute) -> Self {
        Self {
            before: Vec::with_capacity(HOOK_PLACES),
            after: Vec::with_capacity(HOOK_PLACES),
            changes: Vec::with_capacity(HOOK_PLACES),
            refused: None,
            route,
        }
    }
}

impl BoundaryHook for RecordingHook {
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

    fn player_change(&mut self, change: &PlayerChange) -> ChangeRoute {
        self.changes.push(*change);
        self.route
    }
}

/// One step of `track`, node 1 with `hook`, then node 2 with every read.
fn step_with(
    registry: &Registry,
    track: &mut Track,
    hook: Option<&mut dyn BoundaryHook>,
) -> BoundaryReport {
    let report = apply_surface_writes(
        registry,
        BoundaryInput {
            world: &mut track.world,
            steps: &mut track.history,
            tick: TickIndex(track.tick),
            track: track.id,
            budget: track.budget,
            play_limits: track.limits,
            commands: &mut track.commands,
            // Lent for this boundary only.
            hook: match hook {
                Some(hook) => Some(&mut *hook),
                None => None,
            },
        },
    );
    let reads = boundary_read_count(&track.world);
    play_boundary_reads(registry, &track.world, 0..reads, Nanos(u64::MAX));
    track.tick += 1;
    report
}

/// An agent's source linked through the tool, bound to `player` on the main track.
fn agent(number: u32, player: u32) -> CallSource {
    let mut source = CallSource::new(
        number,
        CallOrigin::Link,
        Grants::NONE.grant_all(),
        (AuthorKind::Agent, number),
        false,
    );
    source.bindings.set(MAIN, PlayerId::from_raw(player));
    source
}

/// Queues a move of `dx` from `source`; its invocation.
fn moved(
    registry: &Registry,
    source: &mut CallSource,
    dx: i32,
) -> Result<crate::ids::InvocationId, Box<dyn std::error::Error>> {
    match registry.call(
        source,
        CallRequest::json("demo.move", &format!("{{\"dx\":{dx}}}")),
    ) {
        CallTicket::Queued(invocation) => Ok(invocation),
        CallTicket::Ready(envelope) => Err(format!("{envelope:?}").into()),
    }
}

/// A track of `players` players, its first boundary passed (what a first call makes is made).
fn track_of(registry: &Registry, players: u32) -> Result<Track, Box<dyn std::error::Error>> {
    let mut track = Track::open(registry, MAIN)?;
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
    let mut hook = RecordingHook::new(ChangeRoute::Here);
    let report = step_with(&registry, &mut track, Some(&mut hook));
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
    let mut hook = RecordingHook::new(ChangeRoute::Here);
    hook.refused = Some(PlayerId::from_raw(1));
    let report = step_with(&registry, &mut track, Some(&mut hook));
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
fn players(track: &mut Track) -> Result<Vec<(u32, bool)>, Box<dyn std::error::Error>> {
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
    hook: &mut RecordingHook,
) -> Result<Box<Envelope>, Box<dyn std::error::Error>> {
    let mut source = interface();
    let CallTicket::Queued(invocation) = registry.call(&mut source, request) else {
        return Err("a change of players waits for a boundary".into());
    };
    step_with(registry, track, Some(hook));
    drain(registry)
        .into_iter()
        .find(|envelope| envelope.invocation == invocation)
        .ok_or_else(|| "no envelope".into())
}

#[test]
fn player_change_dated_for_group_is_not_applied_here() -> Outcome {
    let registry = registry()?;
    let mut track = track_of(&registry, 1)?;
    let before = players(&mut track)?;
    let mut group = RecordingHook::new(ChangeRoute::DatedForGroup);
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
    // Handed to the hook, answered, this world left as it is.
    assert_eq!(
        group.changes,
        [PlayerChange::Add, PlayerChange::Remove(PLAYER_0)]
    );
    assert_eq!((added.status, removed.status), (Status::Done, Status::Done));
    assert_eq!(players(&mut track)?, before);
    // Applied here when the hook says so.
    let mut here = RecordingHook::new(ChangeRoute::Here);
    let added = change_players(
        &registry,
        &mut track,
        CallRequest::json("play.player.add", "{}"),
        &mut here,
    )?;
    assert_eq!(added.status, Status::Done, "{added:?}");
    assert_eq!(here.changes, [PlayerChange::Add]);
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
fn boundary_without_hook_allocates_nothing() -> Outcome {
    let registry = registry()?;
    let mut track = track_of(&registry, 2)?;
    let mut first = agent(50, 0);
    let mut second = agent(51, 1);
    let mut source = interface();
    let mut hook = RecordingHook::new(ChangeRoute::Here);
    for round in 0..32 {
        moved(&registry, &mut first, 1)?;
        moved(&registry, &mut second, -1)?;
        let _ = registry.call(
            &mut source,
            CallRequest::json("demo.set", &format!("{{\"value\":{}}}", round + 2)),
        );
        // Every other step through a hook that allocates nothing: neither does the boundary.
        let counted = if round % 2 == 0 {
            allocation_counter::measure(|| {
                track.step(&registry);
            })
        } else {
            allocation_counter::measure(|| {
                step_with(&registry, &mut track, Some(&mut hook));
            })
        }
        .count_total;
        assert_eq!(counted, 0, "round {round}");
        let _ = drain(&registry);
        hook.before.clear();
        hook.after.clear();
    }
    // An empty boundary does nothing either.
    let counted = allocation_counter::measure(|| {
        track.step(&registry);
    })
    .count_total;
    assert_eq!(counted, 0);
    Ok(())
}

/// Runs, as the systems of `track` sent them for the step it begins, a move then a set.
fn send_from_systems(registry: &Registry, track: &mut Track) {
    let tick = TickIndex(track.tick);
    let mut sink = track
        .commands
        .sent_calls(registry, tick, track.id, &mut track.history);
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
}

/// The records of `tick` on the main track: (rank, source, stamped, number of the stamp).
fn ranks_at(registry: &Registry, tick: u64) -> Vec<(u32, SourceId, bool, u32)> {
    let mut ranks: Vec<(u32, SourceId, bool, u32)> = registry
        .calls_page(MAIN, 0, usize::MAX)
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

#[test]
fn sent_commands_rank_before_surface_calls() -> Outcome {
    let registry = registry()?;
    let mut track = track_of(&registry, 1)?;
    let mut ui = interface();
    let mut player = agent(60, 0);
    let _ = registry.call(&mut ui, CallRequest::json("demo.set", "{\"value\":2}"));
    moved(&registry, &mut player, 1)?;
    let tick = track.tick;
    // (a) the commands of the systems, then (a′) and (b) at the same boundary.
    send_from_systems(&registry, &mut track);
    step_with(&registry, &mut track, None);
    let ranks = ranks_at(&registry, tick);
    let numbers: Vec<u32> = ranks.iter().map(|(rank, ..)| *rank).collect();
    assert_eq!(numbers, [0, 1, 2, 3], "one order, no rank twice: {ranks:?}");
    // The systems' first: the move numbered by its rank, then the set.
    assert_eq!(ranks[0], (0, SourceId::SYSTEM, true, 0));
    assert_eq!(ranks[1], (1, SourceId::SYSTEM, false, 0));
    assert!(
        ranks[2..]
            .iter()
            .all(|(_, source, ..)| *source != SourceId::SYSTEM)
    );
    // A boundary no sink opened starts its ranks again.
    let _ = registry.call(&mut ui, CallRequest::json("demo.set", "{\"value\":3}"));
    let next = track.tick;
    step_with(&registry, &mut track, None);
    let numbers: Vec<u32> = ranks_at(&registry, next)
        .iter()
        .map(|(rank, ..)| *rank)
        .collect();
    assert_eq!(numbers, [0]);
    Ok(())
}

/// The identities the systems of a fresh track draw through its sink, then the one its
/// boundary draws next.
fn drawn_by_systems() -> Result<(Vec<StableId>, StableId), Box<dyn std::error::Error>> {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
    let tick = TickIndex(track.tick);
    let drawn = {
        let mut sink = track
            .commands
            .sent_calls(&registry, tick, MAIN, &mut track.history);
        (0..3).map(|_| sink.ids().next()).collect()
    };
    Ok((drawn, track.commands.ids.next()))
}

#[test]
fn sent_calls_draw_track_identities() -> Outcome {
    let (drawn, next) = drawn_by_systems()?;
    // Replayed: the same identities, in the same order.
    assert_eq!(drawn_by_systems()?, (drawn.clone(), next));
    // They are the track's own: the same as its boundary would draw, and it goes on after.
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
    let own: Vec<StableId> = (0..4).map(|_| track.commands.ids.next()).collect();
    assert_eq!(own[..3], drawn[..]);
    assert_eq!(own[3], next);
    Ok(())
}

/// A global command of test: sets the value of what the service lot lends.
fn global_tune(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    let value = value_as::<ValueArgs>(raw)
        .ok_or_else(crate::gate::internal)?
        .value;
    world_of(ctx.world()?)?.value = value;
    value_as_mut::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value = value;
    Ok(Applied::Done)
}

static GLOBAL_TUNE: CommandDecl = CommandDecl::new(
    "gi.set",
    "Set the value every track shares.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Control(global_tune),
)
.examples(&[Example {
    args: "{\"value\":1}",
    result: None,
}])
.plan(plan)
.global();

static GLOBAL_SET_OF: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&GLOBAL_TUNE],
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
    allocation_counter::measure(|| {
        apply_global_writes(
            registry,
            global.input(lent, &mut main.history, tick, None, Nanos(u64::MAX)),
        );
    })
    .count_total
}

#[test]
fn global_commands_open_once_and_never_grow() -> Outcome {
    let mut values = settings();
    values.inbound_capacity = crate::settings::bounds::INBOUND_CAPACITY_LEAST;
    values.outbound_capacity = crate::settings::bounds::OUTBOUND_CAPACITY_LEAST;
    let registry = registry_with(&values, host(true), |builder| {
        builder.add_set(&GLOBAL_SET_OF)
    })?;
    let mut main = Track::open(&registry, MAIN)?;
    let mut lent = TestWorld::new(&main.limits, LEAST_INBOUND_PLACES);
    // Opened once, before the first lot of service; its identities are a range of its own.
    let mut global = registry.open_global().ok_or("a range of identities")?;
    let drawn = global
        .input(&mut lent, &mut main.history, TickIndex(0), None, Nanos(0))
        .ids
        .next();
    assert_ne!(drawn, main.commands.ids.next());
    // Warm: what the storage of test makes at its first service is made.
    counted_pass(&registry, &mut global, &mut main, &mut lent, TickIndex(0));
    // The outbound queue full: every answer of a pass waits in its table.
    while registry
        .outbound
        .push(Box::new(Envelope::new(
            crate::ids::InvocationId::NONE,
            MAIN,
            CallOrigin::Local,
            crate::ids::Author::FIRST_PERSON,
        )))
        .is_ok()
    {}
    let mut source = interface();
    let places = registry.global_queue.capacity();
    for round in 0..2 {
        for value in 0..places {
            let _ = registry.call(
                &mut source,
                CallRequest::json("gi.set", &format!("{{\"value\":{value}}}")),
            );
        }
        let played = TickIndex(main.tick);
        main.step(&registry);
        assert_eq!(registry.global_queue.len(), places, "round {round}");
        // As many answers as the global queue held calls: the table reserved holds them.
        for pass in 0..3 {
            let counted = counted_pass(&registry, &mut global, &mut main, &mut lent, played);
            assert_eq!(counted, 0, "round {round}, pass {pass}");
            assert_eq!(global.waiting(), places);
        }
        // Room made: they go out, in their order.
        let _ = drain(&registry);
        let counted = counted_pass(&registry, &mut global, &mut main, &mut lent, played);
        assert_eq!(counted, 0, "round {round}");
        let out = drain(&registry);
        assert_eq!((out.len(), global.waiting()), (places, 0));
        assert!(out.iter().all(|envelope| envelope.status == Status::Done));
        // Full again for the next round.
        for _ in 0..out.len() {
            registry
                .outbound
                .push(Box::new(Envelope::new(
                    crate::ids::InvocationId::NONE,
                    MAIN,
                    CallOrigin::Local,
                    crate::ids::Author::FIRST_PERSON,
                )))
                .map_err(|_| "a place out")?;
        }
    }
    Ok(())
}
