//! A replay at its recorded steps plays each line at its step
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/
//! 005-commandes-la-porte-unique-et-l-enveloppe.md, and
//! 008-commandes-les-commandes-de-jeu-une-estamp.md of the same folder): `script.run` dates
//! each line at the step it was recorded at, and its job is woken by the boundary of the step
//! before, so that the line reaches its track before its step begins.

use super::*;
use crate::envelope::Status;
use crate::scripts::ScriptReport;
use t3dd_base::test_support::Outcome;

/// Fixed (test): the step a game action of the script was recorded at, past the first steps.
const MOVE_AT: u64 = 10;

/// Fixed (test): the step a call of the script that is not a game action was recorded at.
const SET_AT: u64 = 12;

/// Fixed (test): the turns of jobs and steps a replay is given, past its last line.
const ROUNDS: usize = 32;

/// The answers of the lines of `report`, in their order: the step each was applied at.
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

#[test]
fn a_replay_applies_each_line_at_its_recorded_step() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let move_line =
        format!(r#"{{"call":"demo.move","args":{{"dx":1}},"track":0,"tick":{MOVE_AT}}}"#);
    let set_line =
        format!(r#"{{"call":"demo.set","args":{{"value":5}},"track":0,"tick":{SET_AT}}}"#);
    let script = script_text(&[&move_line, &set_line]);
    let args = serde_json::json!({ "script": script }).to_string();
    let pending = called_at_once(&registry, &mut interface(), "script.run", &args)?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    // Its first turn reads the step the track plays next: the start of the replay.
    let start = track.tick;
    let report = run_until_answered(&registry, &runner, &mut track, pending.invocation, ROUNDS)
        .ok_or("a report")?;
    let report = report
        .result_as::<ScriptReport>()
        .ok_or("the report")?
        .clone();
    assert_eq!(report.status, "done", "{report:?}");
    assert_eq!(
        applied_steps(&report)?,
        [start + MOVE_AT, start + SET_AT],
        "{report:?}"
    );
    Ok(())
}

/// Fixed (test): the steps the main track played before the replay, past those of the other.
const MAIN_AHEAD: u64 = 64;

/// Fixed (test): the steps the main track plays for each step of the other track.
const OTHER_PACE: usize = 2;

#[test]
fn a_line_of_another_track_takes_the_next_step_of_its_track() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut other = Track::open(&registry, TrackId::from_raw(1))?;
    for _ in 0..MAIN_AHEAD {
        main.step(&registry);
    }
    let move_line =
        format!(r#"{{"call":"demo.move","args":{{"dx":1}},"track":1,"tick":{MOVE_AT}}}"#);
    let script = script_text(&[&move_line]);
    let args = serde_json::json!({ "script": script }).to_string();
    let pending = called_at_once(&registry, &mut interface(), "script.run", &args)?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    // The main track paces the script: the line is given at its step of the main track, and
    // carries no date, neither one counted on the steps of the main track nor one counted on
    // those of its own track, which runs slower (one step every `OTHER_PACE` rounds).
    let other_start = other.tick;
    let mut answers = KeptAnswers::default();
    let mut report = None;
    for round in 0..ROUNDS {
        runner.run_once(&registry);
        main.step(&registry);
        if round % OTHER_PACE == 0 {
            other.step(&registry);
        }
        if let Some(envelope) = answers.take_final(&registry, pending.invocation) {
            report = Some(envelope);
            break;
        }
    }
    let report = report.ok_or("a report")?;
    let report = report
        .result_as::<ScriptReport>()
        .ok_or("the report")?
        .clone();
    assert_eq!(report.status, "done", "{report:?}");
    let [applied] = applied_steps(&report)?[..] else {
        return Err(format!("one line: {report:?}").into());
    };
    assert!(
        applied < other_start + MOVE_AT,
        "dated on the steps of a track: {applied}, {report:?}"
    );
    Ok(())
}

/// A pause recorded at a step, the line after it one step later, replayed on a track whose pause
/// comes by a pass that opens no step: no step comes any more, and the replay ends all the same.
/// Fault posed: the step the pause was said at left out of `ScriptRun::step_now` → the line after
/// the pause waits for ever.
#[test]
fn a_line_after_a_pause_of_a_pass_without_a_step_is_given() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let line = |value: u64, tick: u64| {
        format!(r#"{{"call":"demo.set","args":{{"value":{value}}},"track":0,"tick":{tick}}}"#)
    };
    let script = script_text(&[&line(3, SET_AT), &line(5, SET_AT + 1)]);
    let args = serde_json::json!({ "script": script }).to_string();
    let pending = called_at_once(&registry, &mut interface(), "script.run", &args)?;
    while track.tick < SET_AT {
        runner.run_once(&registry);
        track.step(&registry);
    }
    runner.run_once(&registry);
    // The first line is the pause: the pass that plays it opens no step, and says the pause
    // before its answer goes out, as `frame.pause` does.
    registry.track_paused_at(TrackId::MAIN, TickIndex(track.tick));
    let mut answers = KeptAnswers::default();
    let mut report = None;
    for _ in 0..ROUNDS {
        track.lot_without_step(&registry);
        if let Some(envelope) = answers.take_final(&registry, pending.invocation) {
            report = Some(envelope);
            break;
        }
        runner.run_once(&registry);
    }
    let report = report.ok_or("the replay waits for ever after the pause")?;
    let report = report.result_as::<ScriptReport>().ok_or("the report")?;
    assert_eq!(report.status, "done", "{report:?}");
    assert_eq!(applied_steps(report)?, [SET_AT, SET_AT], "{report:?}");
    assert_eq!(track.world.value, 5);
    Ok(())
}

/// The line that follows a resume keeps its recorded step, the track paused without opening the
/// step before it: never given with the resume, nor between the answer of the resume and the step
/// it lets play. Faults posed: the calls awaited, or the lines due, left out of
/// `ScriptRun::step_now`, or the resume not said → the last line is applied a step early.
#[test]
fn a_line_after_a_resume_keeps_its_recorded_step() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let line = |value: u64, tick: u64| {
        format!(r#"{{"call":"demo.set","args":{{"value":{value}}},"track":0,"tick":{tick}}}"#)
    };
    let script = script_text(&[&line(3, SET_AT), &line(5, SET_AT + 1)]);
    let args = serde_json::json!({ "script": script }).to_string();
    let pending = called_at_once(&registry, &mut interface(), "script.run", &args)?;
    while track.tick < SET_AT {
        runner.run_once(&registry);
        track.step(&registry);
    }
    // The track stands paused when the replay gives the first line, the resume.
    registry.track_paused_at(TrackId::MAIN, TickIndex(track.tick));
    runner.run_once(&registry);
    runner.run_once(&registry);
    // The pass that plays it says it before its answer goes out, as `frame.resume` does.
    registry.track_resumed(TrackId::MAIN);
    track.lot_without_step(&registry);
    assert_eq!(track.world.value, 3, "the resume alone");
    // Its answer handed to the replay, whose turn comes before the step the resume lets play.
    assert!(drain(&registry).is_empty(), "the replay goes on");
    runner.run_once(&registry);
    let report = run_until_answered(&registry, &runner, &mut track, pending.invocation, ROUNDS)
        .ok_or("a report")?;
    let report = report.result_as::<ScriptReport>().ok_or("the report")?;
    assert_eq!(report.status, "done", "{report:?}");
    assert_eq!(applied_steps(report)?, [SET_AT, SET_AT + 1], "{report:?}");
    Ok(())
}
