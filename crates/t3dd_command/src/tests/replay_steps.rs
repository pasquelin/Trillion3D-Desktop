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
