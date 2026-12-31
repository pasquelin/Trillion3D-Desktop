//! The end of a replay gives back the places its sources took in the windows of duplicates
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/008-commandes-les-commandes-de-jeu-une-estamp.md §3.16, the window of duplicates): whatever the end, once node 1
//! is done with every game action the replay gave, a mark of its end goes to each track that
//! took one, and node 1 frees the places at the step it reads it.

use super::*;
use crate::JOB_CANCEL;
use crate::codes;
use crate::envelope::Status;
use crate::scripts::ScriptReport;
use t3dd_base::test_support::Outcome;

/// A move of the player of the replay, on the main track, with no stamp recorded: the source
/// of the replay itself stamps it.
const MOVE: &str = "{\"call\":\"demo.move\",\"args\":{\"dx\":1},\"track\":0}";

/// A registry of the tests, its runner and its main track open.
fn opened() -> Outcome<(Registry, std::sync::Arc<HeldJobs>, Track)> {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let track = Track::open(&registry, TrackId::MAIN)?;
    Ok((registry, runner, track))
}

/// As `opened`, and the script of one `MOVE`.
fn one_move() -> Outcome<(Registry, std::sync::Arc<HeldJobs>, Track, String)> {
    let (registry, runner, track) = opened()?;
    Ok((registry, runner, track, script_text(&[MOVE])))
}

/// The places of a player in the windows of duplicates of the main track.
fn places(track: &Track) -> u64 {
    u64::from(track.limits.seq_sources_per_player)
}

/// Starts a replay of `script` with `script.run` and `args` besides: its answer, `pending`.
fn start(registry: &Registry, script: &str, args: serde_json::Value) -> Outcome<Box<Envelope>> {
    let mut args = args;
    args["script"] = serde_json::Value::from(script);
    let pending = called_at_once(registry, &mut interface(), "script.run", &args.to_string())?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    Ok(pending)
}

/// Asks the stop of the job of `pending`.
fn cancel(registry: &Registry, pending: &Envelope) -> Outcome {
    let job = pending.job.ok_or("a job")?;
    let stopped = called_at_once(
        registry,
        &mut interface(),
        JOB_CANCEL,
        &format!("{{\"id\":\"{job}\"}}"),
    )?;
    assert_ne!(stopped.status, Status::Failed, "{stopped:?}");
    Ok(())
}

/// Turns of jobs and steps, with what comes out read, `turns` times.
fn settle(registry: &Registry, runner: &HeldJobs, track: &mut Track, turns: usize) {
    for _ in 0..turns {
        runner.run_once(registry);
        track.step(registry);
        let _ = drain(registry);
    }
}

/// Replays `script` with `script.run`, as soon as possible, until its report comes back.
fn replay(
    registry: &Registry,
    runner: &HeldJobs,
    track: &mut Track,
    script: &str,
) -> Outcome<ScriptReport> {
    let asap = serde_json::json!({"timing": "asap"});
    replay_with(registry, runner, track, script, asap)
}

/// Replays `script` with `script.run` and `args` besides, until its report comes back.
fn replay_with(
    registry: &Registry,
    runner: &HeldJobs,
    track: &mut Track,
    script: &str,
    args: serde_json::Value,
) -> Outcome<ScriptReport> {
    let pending = start(registry, script, args)?;
    let report = run_until_answered(registry, runner, track, pending.invocation, 16);
    let report = report.ok_or("a report")?;
    Ok(report
        .result_as::<ScriptReport>()
        .ok_or("the report")?
        .clone())
}

#[test]
fn a_finished_replay_gives_back_its_places() -> Outcome {
    let (registry, runner, mut track, script) = one_move()?;
    // One replay more than a player has places: each one finished before the next.
    for round in 1..=places(&track) + 1 {
        let report = replay(&registry, &runner, &mut track, &script)?;
        assert_eq!(report.status, "done", "replay {round}: {report:?}");
        assert_eq!(
            track.world.value,
            i64::try_from(round)?,
            "replay {round}: {report:?}"
        );
    }
    Ok(())
}

#[test]
fn a_cancelled_replay_gives_back_its_places() -> Outcome {
    let (registry, runner, mut track, script) = one_move()?;
    for round in 1..=places(&track) + 1 {
        // Its move given, still in the queue of the track when the stop comes.
        let pending = start(&registry, &script, serde_json::json!({}))?;
        runner.run_once(&registry);
        cancel(&registry, &pending)?;
        settle(&registry, &runner, &mut track, 4);
        assert_eq!(track.world.value, i64::try_from(round)?, "replay {round}");
    }
    assert_eq!(registry.scripts.owed_count(), 0);
    Ok(())
}

#[test]
fn a_replay_stopped_at_a_failure_gives_back_its_places() -> Outcome {
    let (registry, runner, mut track) = opened()?;
    // Its move given, then a line that stops it: past the gate, its handler, played at once on
    // the caller's thread, refuses an unknown player; the move is still to apply.
    let refused = "{\"call\":\"play.binding.set\",\"args\":{\"player\":40},\"track\":0}";
    let script = script_text(&[MOVE, refused]);
    for round in 1..=places(&track) + 1 {
        let stop = serde_json::json!({"stop_on_error": true});
        let report = replay_with(&registry, &runner, &mut track, &script, stop)?;
        assert_eq!(report.status, "stopped", "replay {round}: {report:?}");
        assert_eq!(
            report.stopped,
            codes::UNKNOWN_PLAYER.as_str(),
            "replay {round}"
        );
        settle(&registry, &runner, &mut track, 2);
        assert_eq!(track.world.value, i64::try_from(round)?, "replay {round}");
    }
    Ok(())
}

#[test]
fn every_source_of_a_replay_ends_with_it() -> Outcome {
    let (registry, runner, mut track) = opened()?;
    // Two sources recorded, each a place of the player in each replay.
    let first = "{\"call\":\"demo.move\",\"args\":{\"dx\":1},\"track\":0,\"player\":0,\"source\":\"3\",\"seq\":0}";
    let second = "{\"call\":\"demo.move\",\"args\":{\"dx\":1},\"track\":0,\"player\":0,\"source\":\"4\",\"seq\":0}";
    let script = script_text(&[first, second]);
    for round in 1..=places(&track) / 2 + 1 {
        let report = replay(&registry, &runner, &mut track, &script)?;
        assert_eq!(report.status, "done", "replay {round}: {report:?}");
        assert_eq!(
            track.world.value,
            2 * i64::try_from(round)?,
            "replay {round}: {report:?}"
        );
    }
    Ok(())
}

#[test]
fn an_action_applied_after_the_end_holds_no_place_for_ever() -> Outcome {
    let (registry, runner, mut track, script) = one_move()?;
    for round in 1..=places(&track) + 1 {
        let pending = start(&registry, &script, serde_json::json!({}))?;
        runner.run_once(&registry);
        // A lot without a step: node 1 holds the move among its dated actions, unapplied.
        track.lot_without_step(&registry);
        cancel(&registry, &pending)?;
        runner.run_once(&registry);
        let _ = drain(&registry);
        // The track has the mark it is owed only once the move is answered: a lot without a
        // step reads nothing of it, the move applies at the next step, the mark after.
        track.lot_without_step(&registry);
        assert_eq!(registry.scripts.owed_count(), 1, "replay {round}");
        settle(&registry, &runner, &mut track, 3);
        assert_eq!(registry.scripts.owed_count(), 0, "replay {round}");
        assert_eq!(track.world.value, i64::try_from(round)?, "replay {round}");
    }
    Ok(())
}

#[test]
fn a_mark_refused_by_a_full_queue_is_deposited_again() -> Outcome {
    let (registry, runner, mut track, script) = one_move()?;
    let pending = start(&registry, &script, serde_json::json!({"timing": "asap"}))?;
    // The move given and applied; its answer wakes the replay, whose next turn ends it.
    runner.run_once(&registry);
    track.step(&registry);
    let _ = drain(&registry);
    assert_eq!(track.world.value, 1);
    let inbound = registry.track(TrackId::MAIN).ok_or("the track")?;
    while inbound.inbound.push(filler()).is_ok() {}
    runner.run_once(&registry);
    assert!(
        KeptAnswers::default()
            .take(&registry, pending.invocation)
            .is_some(),
        "the replay ended"
    );
    assert_eq!(
        registry.scripts.owed_count(),
        1,
        "the queue refused the mark"
    );
    // The service deposits it again once a boundary made room.
    for _ in 0..64 {
        track.step(&registry);
        let _ = drain(&registry);
        registry.service_storage();
        if registry.scripts.owed_count() == 0 {
            break;
        }
    }
    assert_eq!(registry.scripts.owed_count(), 0);
    assert_eq!(
        places_taken(&mut track)?,
        1,
        "the place of the replay is held"
    );
    // Node 1 reads the mark deposited again, after what fills its queue still: the place goes.
    let inbound = registry.track(TrackId::MAIN).ok_or("the track")?;
    for _ in 0..64 {
        if inbound.inbound.is_empty() {
            break;
        }
        track.step(&registry);
        let _ = drain(&registry);
    }
    assert!(inbound.inbound.is_empty(), "the queue read to its end");
    assert_eq!(places_taken(&mut track)?, 0, "the mark gave the place back");
    Ok(())
}

#[test]
fn a_game_action_called_by_name_gives_back_its_place() -> Outcome {
    let (registry, runner, mut track) = opened()?;
    // The gate says the call it unwraps is a game action: the replay marks its track.
    let by_name = "{\"call\":\"command.call\",\"args\":{\"name\":\"demo.move\",\"args\":{\"dx\":1}},\"track\":0}";
    let script = script_text(&[by_name]);
    for round in 1..=places(&track) + 1 {
        let report = replay(&registry, &runner, &mut track, &script)?;
        assert_eq!(report.status, "done", "replay {round}: {report:?}");
        assert_eq!(track.world.value, i64::try_from(round)?, "replay {round}");
    }
    Ok(())
}

/// The places the table of players of `track` has taken in its windows of duplicates.
fn places_taken(track: &mut Track) -> Outcome<usize> {
    Ok(track
        .world
        .resource::<PlayerTable>()
        .ok_or("players")?
        .places_taken())
}

/// How the person answers the request `token`: approved or refused.
fn answer(registry: &Registry, token: u64, approve: bool) -> Outcome {
    let name = if approve {
        "confirmation.approve"
    } else {
        "confirmation.reject"
    };
    let answered = called_at_once(
        registry,
        &mut interface(),
        name,
        &format!("{{\"token\":\"{token:x}\"}}"),
    )?;
    assert_eq!(answered.status, Status::Done, "{answered:?}");
    Ok(())
}

/// A replay driven by its host whose two moves each wait for a person: the first approved and
/// sent to its track, the second still waiting for its person, the first not applied yet.
fn first_sent_second_waiting(registry: &Registry) -> Outcome<(crate::record::ScriptRun, u64)> {
    let grants = crate::endpoint::Grants::NONE
        .grant(crate::decl::Effect::Observe)
        .under_confirmation(crate::decl::Effect::Control);
    let script = crate::record::Script::parse(&script_text(&[MOVE, MOVE]))?;
    let mut run = crate::record::ScriptRun::new(script, REPLAY_RUN, grants, true);
    let tick = t3dd_base::TickIndex(0);
    let _ = run.submit_due(registry, tick);
    let (first, _) = run.waits_for_person().ok_or("the first move waits")?;
    answer(registry, first, true)?;
    run.take_approved(registry);
    let _ = run.submit_due(registry, tick);
    let (second, line) = run.waits_for_person().ok_or("the second move waits")?;
    assert_eq!(line, 3, "the second move waits");
    Ok((run, second))
}

/// After the end of a replay whose first move is still to apply and whose second, stamped
/// already, is answered without ever reaching its track: the mark waits for the first move,
/// then frees every place of the replay.
fn the_mark_waits_for_the_first_move(registry: &Registry, track: &mut Track) -> Outcome {
    // The answer of the second comes out after the end: it is not one the mark waits for.
    let _ = drain(registry);
    assert_eq!(
        registry.scripts.owed_count(),
        1,
        "the first move is still to answer"
    );
    track.step(registry);
    assert_eq!(track.world.value, 1);
    let _ = drain(registry);
    assert_eq!(registry.scripts.owed_count(), 0);
    track.step(registry);
    assert_eq!(places_taken(track)?, 0, "no place of the replay is held");
    Ok(())
}

#[test]
fn a_refused_call_answered_after_the_end_does_not_send_the_mark() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let (mut run, second) = first_sent_second_waiting(&registry)?;
    answer(&registry, second, false)?;
    run.end(&registry);
    the_mark_waits_for_the_first_move(&registry, &mut track)
}

#[test]
fn an_expired_call_answered_after_the_end_does_not_send_the_mark() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let (mut run, _) = first_sent_second_waiting(&registry)?;
    // A table of no place lets the second go, told as no person confirmed it in time.
    let mut let_go = Vec::new();
    registry.confirmations.resize(0, &mut let_go);
    assert_eq!(let_go.len(), 1, "the second move expires");
    registry.tell_expired(let_go);
    run.end(&registry);
    the_mark_waits_for_the_first_move(&registry, &mut track)
}

#[test]
fn a_mark_frees_the_places_of_its_own_source_alone() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    track.limits.max_per_tick = 1000;
    // Two replays and a live source, each a place of the one player.
    let script = crate::record::Script::parse(&script_text(&[MOVE]))?;
    let grants = crate::endpoint::Grants::interface();
    let mut first = crate::record::ScriptRun::new(script.clone(), REPLAY_RUN, grants, true);
    let mut second = crate::record::ScriptRun::new(script, REPLAY_RUN + 1, grants, true);
    let tick = t3dd_base::TickIndex(0);
    let _ = first.submit_due(&registry, tick);
    let _ = second.submit_due(&registry, tick);
    let mut held = agent_source(9, crate::ids::CallOrigin::Network);
    moved(&registry, &mut held, 1)?;
    track.step(&registry);
    for envelope in drain(&registry) {
        let _ = first.collect(&registry, &envelope) || second.collect(&registry, &envelope);
    }
    assert_eq!(places_taken(&mut track)?, 3);
    // The end of the first replay frees its place, and that one alone.
    first.end(&registry);
    track.step(&registry);
    assert_eq!(
        places_taken(&mut track)?,
        2,
        "the second replay and the live source keep theirs"
    );
    // The mark of a live source frees its place alone, another live source holding one.
    let mut other = agent_source(10, crate::ids::CallOrigin::Network);
    moved(&registry, &mut other, 1)?;
    track.step(&registry);
    let _ = drain(&registry);
    assert_eq!(places_taken(&mut track)?, 3);
    let live = crate::ids::SourceId::live(9);
    assert!(crate::boundary::source_ended(
        &registry,
        live,
        TrackId::MAIN
    ));
    track.step(&registry);
    assert_eq!(
        places_taken(&mut track)?,
        2,
        "the second replay and the other live source keep theirs"
    );
    Ok(())
}

#[test]
fn a_mark_is_done_with_on_a_closed_track_and_kept_by_a_full_queue() -> Outcome {
    let registry = registry()?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let inbound = registry.track(TrackId::MAIN).ok_or("the track")?;
    while inbound.inbound.push(filler()).is_ok() {}
    let source = crate::ids::SourceId::replay(7, crate::ids::SourceId::live(0));
    assert!(
        !crate::boundary::source_ended(&registry, source, TrackId::MAIN),
        "a full queue refuses the mark: its owner keeps it"
    );
    registry.close_track(TrackId::MAIN);
    assert!(
        crate::boundary::source_ended(&registry, source, TrackId::MAIN),
        "a closed track needs no mark"
    );
    Ok(())
}

#[test]
fn a_mark_owed_to_a_closed_track_is_given_up() -> Outcome {
    let (registry, runner, _track) = opened()?;
    // Stopped with its move still in the queue: the mark waits for the move.
    let pending = start(&registry, &script_text(&[MOVE]), serde_json::json!({}))?;
    runner.run_once(&registry);
    cancel(&registry, &pending)?;
    runner.run_once(&registry);
    let _ = drain(&registry);
    assert_eq!(registry.scripts.owed_count(), 1);
    // The track closes before the move is answered: nothing reads its queue any more.
    registry.close_track(TrackId::MAIN);
    registry.service_storage();
    assert_eq!(registry.scripts.owed_count(), 0);
    Ok(())
}

/// The track closed and opened again before the service looks: the mark owed to the table before
/// goes too, the answer it awaits never read.
#[test]
fn a_mark_owed_to_a_track_opened_again_is_given_up() -> Outcome {
    let (registry, runner, track) = opened()?;
    let pending = start(&registry, &script_text(&[MOVE]), serde_json::json!({}))?;
    runner.run_once(&registry);
    cancel(&registry, &pending)?;
    runner.run_once(&registry);
    let _ = drain(&registry);
    assert_eq!(registry.scripts.owed_count(), 1);
    registry.close_track(TrackId::MAIN);
    let _again = registry.open_track(TrackId::MAIN, &track.limits)?;
    registry.service_storage();
    assert_eq!(registry.scripts.owed_count(), 0);
    Ok(())
}

/// A command played at once, on the caller's thread, whose handler panics.
fn faulty_now(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    _ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    panic!("a handler of the test panics")
}

static FAULTY_NOW: CommandDecl = CommandDecl::new(
    "demo.fault.get",
    "Panic at once.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Observe(faulty_now),
)
.phase(Phase::Immediate)
.examples(ONE);

static FAULTY_NOW_SET: CommandSet = CommandSet {
    module: Some(ModuleName("demo")),
    commands: &[&FAULTY_NOW],
    topics: &[],
};

#[test]
fn a_replay_whose_job_panics_gives_back_its_places() -> Outcome {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&FAULTY_NOW_SET).map(|_| ())
    })?;
    let runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    // Its move given, then a line whose handler panics in the step of the job.
    let fault = "{\"call\":\"demo.fault.get\",\"args\":{},\"track\":0}";
    let pending = start(
        &registry,
        &script_text(&[MOVE, fault]),
        serde_json::json!({}),
    )?;
    let job = pending.job.ok_or("a job")?;
    runner.run_once(&registry);
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(crate::jobs::JobState::Failed)
    );
    assert_eq!(
        registry.scripts.owed_count(),
        1,
        "the mark waits for the move"
    );
    settle(&registry, &runner, &mut track, 3);
    assert_eq!(track.world.value, 1);
    assert_eq!(registry.scripts.owed_count(), 0);
    assert_eq!(places_taken(&mut track)?, 0);
    Ok(())
}

/// A replay whose two lines carry one key of request, in the arguments of `command.call`, ends:
/// its source keeps no key (it gives no answer to `remember`), and both lines apply.
#[test]
fn a_replay_of_two_lines_of_one_key_ends() -> Outcome {
    let (registry, runner, mut track) = opened()?;
    let keyed = "{\"call\":\"command.call\",\"args\":{\"name\":\"demo.move\",\"args\":{\"dx\":1},\"request_key\":\"twice\"},\"track\":0}";
    let report = replay(
        &registry,
        &runner,
        &mut track,
        &script_text(&[keyed, keyed]),
    )?;
    assert_eq!(report.status, "done", "{report:?}");
    assert_eq!(track.world.value, 2, "{report:?}");
    Ok(())
}
