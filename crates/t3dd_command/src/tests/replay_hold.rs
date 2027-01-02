//! A replay at its recorded steps holds the main track at the step of its next line
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/
//! 005-commandes-la-porte-unique-et-l-enveloppe.md, « La piste principale attend la ligne de son
//! pas »): no lot of the main track plans that step before the line is given, so that the replay
//! stays exact when the track runs far ahead of the job of the replay, a machine late.

use super::*;
use crate::envelope::Status;
use crate::ids::InvocationId;
use crate::scripts::ScriptReport;
use t3dd_base::TickIndex;
use t3dd_base::test_support::Outcome;

/// Fixed (test): the most steps a lot of the main track plans: the track runs that far between
/// two turns of the job of the replay, as on a machine whose jobs are late.
const LOT: u32 = 8;

/// Fixed (test): the step a game action of the scripts was recorded at, past a lot.
const MOVE_AT: u64 = 10;

/// Fixed (test): the step a call of the scripts that is not a game action was recorded at.
const SET_AT: u64 = 12;

/// Fixed (test): the rounds of a job turn and a lot a replay is given, past its last line.
const ROUNDS: usize = 32;

/// A game action of the main track at its step `tick`.
fn move_line(tick: u64) -> String {
    format!(r#"{{"call":"demo.move","args":{{"dx":1}},"track":0,"tick":{tick}}}"#)
}

/// A call of the main track that is not a game action, setting `value` at its step `tick`.
fn set_line(value: u64, tick: u64) -> String {
    format!(r#"{{"call":"demo.set","args":{{"value":{value}}},"track":0,"tick":{tick}}}"#)
}

/// `source` calls `script.run` on `script` at its recorded steps: its invocation, checked
/// pending.
fn run_script(registry: &Registry, source: &mut CallSource, script: &str) -> Outcome<InvocationId> {
    let args = serde_json::json!({ "script": script }).to_string();
    let pending = called_at_once(registry, source, "script.run", &args)?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    Ok(pending.invocation)
}

/// Plays a lot of `LOT` steps of `track` at most, as the loop plans it: cut at the step a replay
/// holds the track at (`Registry::plan_steps`).
fn lot_as_the_loop(registry: &Registry, track: &mut Track) {
    let first = TickIndex(track.tick);
    let steps = registry
        .plan_steps(track.id, first, LOT)
        .map_or(LOT, |hold| {
            registry.planned_up_to(track.id, TickIndex(hold.0.max(first.0)));
            t3dd_base::saturated_u32_of(hold.0.saturating_sub(first.0))
        });
    for _ in 0..steps {
        track.step(registry);
    }
}

/// Plays `LOT` steps of `track`, whatever a replay holds: a loop that reads no hold.
fn lot_blind(registry: &Registry, track: &mut Track) {
    for _ in 0..LOT {
        track.step(registry);
    }
}

/// Runs a turn of the jobs then a lot of `track` by `lot`, round after round, until the report
/// of `pending` comes back: the report, checked done.
fn report_of(
    registry: &Registry,
    runner: &HeldJobs,
    track: &mut Track,
    pending: InvocationId,
    lot: fn(&Registry, &mut Track),
) -> Outcome<ScriptReport> {
    let mut answers = KeptAnswers::default();
    for _ in 0..ROUNDS {
        runner.run_once(registry);
        lot(registry, track);
        if let Some(envelope) = answers.take_final(registry, pending) {
            let report = envelope
                .result_as::<ScriptReport>()
                .ok_or("the report")?
                .clone();
            assert_eq!(report.status, "done", "{report:?}");
            return Ok(report);
        }
    }
    Err("a report".into())
}

/// The step each line of `report` was applied at, in their order.
fn applied_steps(report: &ScriptReport) -> Outcome<Vec<u64>> {
    let mut steps = Vec::new();
    for line in &report.lines {
        let envelope: serde_json::Value = serde_json::from_str(line)?;
        assert_eq!(envelope["status"], "done", "{envelope}");
        steps.push(
            envelope["applied_at_tick"]
                .as_u64()
                .ok_or("a step applied")?,
        );
    }
    Ok(steps)
}

/// The main track runs a lot ahead of the job of the replay at each round: held at the step of
/// the next line, it waits there for that line, and each line applies at its recorded step.
/// Fault posed: the job holds nothing → the track runs past the step of the line before the job
/// gives it, and the line applies late.
#[test]
fn a_late_job_holds_the_main_track_at_the_step_of_its_line() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let script = script_text(&[&move_line(MOVE_AT), &set_line(5, SET_AT)]);
    let pending = run_script(&registry, &mut interface(), &script)?;
    let start = main.tick;
    let report = report_of(&registry, &runner, &mut main, pending, lot_as_the_loop)?;
    assert_eq!(
        applied_steps(&report)?,
        [start + MOVE_AT, start + SET_AT],
        "{report:?}"
    );
    assert_eq!(report.lines_late, 0, "{report:?}");
    Ok(())
}

/// Fixed (test): the steps of a lot out the main track opened before the first turn of the
/// replay.
const OPENED: u32 = 3;

/// A lot out planned steps before the first turn of the replay: the replay starts at the first
/// step no lot planned, past them, and its first line keeps its step though that lot opens them
/// all without reading the hold. Fault posed: the start read as the step the track plays next →
/// the line after the first one, held only from that start, is given once the lot out passed its
/// step, and applies late.
#[test]
fn the_first_turn_starts_past_the_steps_a_lot_out_planned() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    // A lot of `LOT` steps leaves, with no hold yet, and opens its first steps.
    let first = TickIndex(main.tick);
    assert_eq!(registry.plan_steps(TrackId::MAIN, first, LOT), None);
    for _ in 0..OPENED {
        main.step(&registry);
    }
    let gap = 2;
    let script = script_text(&[&move_line(0), &set_line(5, gap)]);
    let pending = run_script(&registry, &mut interface(), &script)?;
    // Its first turn, while that lot is out; then the lot opens its other steps.
    runner.run_once(&registry);
    for _ in OPENED..LOT {
        main.step(&registry);
    }
    let start = first.0 + u64::from(LOT);
    let report = report_of(&registry, &runner, &mut main, pending, lot_as_the_loop)?;
    assert_eq!(applied_steps(&report)?, [start, start + gap], "{report:?}");
    assert_eq!(report.lines_late, 0, "{report:?}");
    Ok(())
}

/// Two replays hold the main track at once: it holds at the nearer step, whichever replay
/// holds last; once both ended, no step is held. Fault posed: each replay publishes its own hold
/// → the track holds at the step of the replay that held last, the farther one.
#[test]
fn the_main_track_holds_at_the_nearest_line_of_its_replays() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let start = main.tick;
    let near = run_script(
        &registry,
        &mut source,
        &script_text(&[&set_line(4, MOVE_AT)]),
    )?;
    runner.run_once(&registry);
    assert_eq!(
        registry.replay_hold(TrackId::MAIN),
        Some(TickIndex(start + MOVE_AT))
    );
    let far = run_script(
        &registry,
        &mut source,
        &script_text(&[&set_line(3, SET_AT)]),
    )?;
    runner.run_once(&registry);
    assert_eq!(
        registry.replay_hold(TrackId::MAIN),
        Some(TickIndex(start + MOVE_AT)),
        "the nearer step holds"
    );
    let mut answers = KeptAnswers::default();
    let mut ended = (false, false);
    for _ in 0..ROUNDS {
        runner.run_once(&registry);
        lot_as_the_loop(&registry, &mut main);
        ended.0 |= answers.take_final(&registry, near).is_some();
        ended.1 |= answers.take_final(&registry, far).is_some();
        if ended == (true, true) {
            break;
        }
    }
    assert_eq!(ended, (true, true), "both replays ended");
    assert_eq!(registry.replay_hold(TrackId::MAIN), None);
    Ok(())
}

/// A replay stopped while it holds the main track, before its line: its hold goes with it.
/// Fault posed: the hold of a replay ended kept → the track stays held.
#[test]
fn a_replay_stopped_lets_the_main_track_go() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let _main = Track::open(&registry, TrackId::MAIN)?;
    let args = serde_json::json!({ "script": script_text(&[&set_line(3, SET_AT)]) }).to_string();
    let pending = called_at_once(&registry, &mut interface(), "script.run", &args)?;
    let job = pending.job.ok_or("the job of the replay")?;
    runner.run_once(&registry);
    assert!(registry.replay_hold(TrackId::MAIN).is_some(), "held");
    assert!(registry.cancel_job(job)?, "the replay stops");
    runner.run_once(&registry);
    assert_eq!(registry.replay_hold(TrackId::MAIN), None);
    Ok(())
}

/// A loop that reads no hold runs past the steps of the lines: the report counts the lines given
/// late. Fault posed: nothing counted → 0.
#[test]
fn the_report_counts_the_lines_given_late() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let script = script_text(&[&move_line(MOVE_AT), &set_line(5, SET_AT)]);
    let pending = run_script(&registry, &mut interface(), &script)?;
    let report = report_of(&registry, &runner, &mut main, pending, lot_blind)?;
    assert_eq!(report.lines_late, 2, "{report:?}");
    Ok(())
}

/// As soon as possible, a line has no step: the replay holds no step of the main track. Fault
/// posed: the steps of the lines read as soon as possible too → the track is held.
#[test]
fn a_replay_as_soon_as_possible_holds_nothing() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let _main = Track::open(&registry, TrackId::MAIN)?;
    // The second line waits for the answer of the first.
    let script = script_text(&[&set_line(3, MOVE_AT), &set_line(4, SET_AT)]);
    let args = serde_json::json!({ "script": script, "timing": "asap" }).to_string();
    let pending = called_at_once(&registry, &mut interface(), "script.run", &args)?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    runner.run_once(&registry);
    assert_eq!(registry.replay_hold(TrackId::MAIN), None);
    Ok(())
}

/// A hold of a replay counted on the steps of a table closed holds no step of the table born
/// again at the same number: that table starts again at its first step. Fault posed: the hold
/// kept at the opening → the table born again is held at a step of the table before.
#[test]
fn a_table_born_again_keeps_no_hold_of_the_table_before() -> Outcome {
    let registry = registry()?;
    let main = Track::open(&registry, TrackId::MAIN)?;
    crate::test_support::hold_for_replay(&registry, TrackId::MAIN, Some(TickIndex(SET_AT)));
    assert!(registry.close_track(TrackId::MAIN));
    drop(main);
    let _main = Track::open(&registry, TrackId::MAIN)?;
    assert_eq!(registry.replay_hold(TrackId::MAIN), None);
    Ok(())
}

/// A track beside the main one waits at the step of a version, and no more once it played it: the
/// version then applies at once. Fault posed: the hold read whatever the step → a track ahead stands
/// still until the line is given. The main track waits at any step: its first turn holds it at 0.
#[test]
fn a_track_past_the_step_of_a_version_does_not_wait() -> Outcome {
    let registry = registry()?;
    let beside = TrackId::from_raw(1);
    let _tracks = [
        Track::open(&registry, TrackId::MAIN)?,
        Track::open(&registry, beside)?,
    ];
    let held = TickIndex(SET_AT);
    for track in [TrackId::MAIN, beside] {
        crate::test_support::hold_for_replay(&registry, track, Some(held));
        assert_eq!(registry.plan_steps(track, held, LOT), Some(held), "{track}");
    }
    let past = TickIndex(SET_AT + 1);
    assert_eq!(registry.plan_steps(beside, past, LOT), None);
    assert_eq!(registry.plan_steps(TrackId::MAIN, past, LOT), Some(held));
    Ok(())
}
