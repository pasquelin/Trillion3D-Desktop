//! The end of a replay gives back the places its sources took in the windows of duplicates
//! (docs/design/commandes.md §3.16, the window of duplicates): whatever the end, once node 1
//! is done with every game action the replay gave, a mark of its end goes to each track that
//! took one, and node 1 frees the places at the step it reads it.

use super::lot::{run_until_answered, runner_of};
use super::*;
use crate::codes;
use crate::envelope::Status;
use crate::gate::CallRequest;
use crate::scripts::ScriptReport;

/// The header of a script of test.
const HEADER: &str = "{\"format\":\"t3dd.script.v1\",\"seed\":\"00000000000000a1\"}";

/// A move of the player of the replay, on the main track, with no stamp recorded: the source
/// of the replay itself stamps it.
const MOVE: &str = "{\"call\":\"demo.move\",\"args\":{\"dx\":1},\"track\":0}";

/// A script of `lines`, after its header.
fn script_of(lines: &[&str]) -> String {
    let mut text = HEADER.to_owned();
    for line in lines {
        text.push('\n');
        text.push_str(line);
    }
    text
}

/// The places of a player in the windows of duplicates of the main track.
fn places(track: &Track) -> u64 {
    u64::from(track.limits.seq_sources_per_player)
}

/// Starts a replay of `script` with `script.run` and `args` besides: its answer, `pending`.
fn start(
    registry: &Registry,
    script: &str,
    args: serde_json::Value,
) -> Result<Box<Envelope>, Box<dyn std::error::Error>> {
    let mut args = args;
    args["script"] = serde_json::Value::from(script);
    let pending = registry
        .call(
            &mut interface(),
            CallRequest::json("script.run", &args.to_string()),
        )
        .ready()
        .ok_or("now")?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    Ok(pending)
}

/// Asks the stop of the job of `pending`.
fn cancel(registry: &Registry, pending: &Envelope) -> Outcome {
    let job = pending.job.ok_or("a job")?;
    let stopped = registry
        .call(
            &mut interface(),
            CallRequest::json("job.cancel", &format!("{{\"id\":\"{job}\"}}")),
        )
        .ready()
        .ok_or("now")?;
    assert_ne!(stopped.status, Status::Failed, "{stopped:?}");
    Ok(())
}

/// Turns of jobs and steps, with what comes out read, `turns` times.
fn settle(registry: &Registry, runner: &RecordingRunner, track: &mut Track, turns: usize) {
    for _ in 0..turns {
        runner.run_once(registry);
        track.step(registry);
        let _ = drain(registry);
    }
}

/// Replays `script` with `script.run`, as soon as possible, until its report comes back.
fn replay(
    registry: &Registry,
    runner: &RecordingRunner,
    track: &mut Track,
    script: &str,
) -> Result<ScriptReport, Box<dyn std::error::Error>> {
    let asap = serde_json::json!({"timing": "asap"});
    replay_with(registry, runner, track, script, asap)
}

/// Replays `script` with `script.run` and `args` besides, until its report comes back.
fn replay_with(
    registry: &Registry,
    runner: &RecordingRunner,
    track: &mut Track,
    script: &str,
    args: serde_json::Value,
) -> Result<ScriptReport, Box<dyn std::error::Error>> {
    let pending = start(registry, script, args)?;
    let (report, _) = run_until_answered(registry, runner, track, pending.invocation, 16);
    let report = report.ok_or("a report")?;
    Ok(report
        .result_as::<ScriptReport>()
        .ok_or("the report")?
        .clone())
}

#[test]
fn a_finished_replay_gives_back_its_places() -> Outcome {
    let registry = registry()?;
    let runner = runner_of(&registry);
    let mut track = Track::open(&registry, MAIN)?;
    let script = script_of(&[MOVE]);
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
    let registry = registry()?;
    let runner = runner_of(&registry);
    let mut track = Track::open(&registry, MAIN)?;
    let script = script_of(&[MOVE]);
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
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
    let runner = runner_of(&registry);
    // Its move given, then a line refused at once that stops it, the move still to apply.
    let refused = "{\"call\":\"play.binding.set\",\"args\":{\"player\":40},\"track\":0}";
    let script = script_of(&[MOVE, refused]);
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
    let registry = registry()?;
    let runner = runner_of(&registry);
    let mut track = Track::open(&registry, MAIN)?;
    // Two sources recorded, each a place of the player in each replay.
    let first = "{\"call\":\"demo.move\",\"args\":{\"dx\":1},\"track\":0,\"player\":0,\"source\":\"3\",\"seq\":0}";
    let second = "{\"call\":\"demo.move\",\"args\":{\"dx\":1},\"track\":0,\"player\":0,\"source\":\"4\",\"seq\":0}";
    let script = script_of(&[first, second]);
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
    let registry = registry()?;
    let runner = runner_of(&registry);
    let mut track = Track::open(&registry, MAIN)?;
    let script = script_of(&[MOVE]);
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
    let registry = registry()?;
    let runner = runner_of(&registry);
    let mut track = Track::open(&registry, MAIN)?;
    let script = script_of(&[MOVE]);
    let pending = start(&registry, &script, serde_json::json!({"timing": "asap"}))?;
    // The move given and applied; its answer wakes the replay, whose next turn ends it.
    runner.run_once(&registry);
    track.step(&registry);
    let _ = drain(&registry);
    assert_eq!(track.world.value, 1);
    let inbound = registry.track(MAIN).ok_or("the track")?;
    while inbound.inbound.push(filler()).is_ok() {}
    runner.run_once(&registry);
    assert!(
        drain(&registry)
            .iter()
            .any(|envelope| envelope.invocation == pending.invocation),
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
    for round in 2..=places(&track) + 1 {
        let report = replay(&registry, &runner, &mut track, &script)?;
        assert_eq!(report.status, "done", "replay {round}: {report:?}");
        assert_eq!(track.world.value, i64::try_from(round)?, "replay {round}");
    }
    Ok(())
}

#[test]
fn a_game_action_called_by_name_gives_back_its_place() -> Outcome {
    let registry = registry()?;
    let runner = runner_of(&registry);
    let mut track = Track::open(&registry, MAIN)?;
    // The gate says the call it unwraps is a game action: the replay marks its track.
    let by_name = "{\"call\":\"command.call\",\"args\":{\"name\":\"demo.move\",\"args\":{\"dx\":1}},\"track\":0}";
    let script = script_of(&[by_name]);
    for round in 1..=places(&track) + 1 {
        let report = replay(&registry, &runner, &mut track, &script)?;
        assert_eq!(report.status, "done", "replay {round}: {report:?}");
        assert_eq!(track.world.value, i64::try_from(round)?, "replay {round}");
    }
    Ok(())
}
