//! A replay driven by its host whose line waits for a person (docs/design/commandes.md
//! §3.8.3, §3.9.2): the replay pauses on that line, takes the call a person approved again
//! itself (`ScriptRun::take_approved`), keeps the recorded spacing of the lines after it, and
//! its end takes what the table of confirmations keeps of it out (`ScriptRun::end`).

use serde_json::Value;
use t3dd_base::test_support::Outcome;

use super::*;
use crate::CONFIRMATION_LIST;
use crate::decl::Effect;
use crate::endpoint::Grants;
use crate::envelope::Status;
use crate::record::{Script, ScriptRun};

/// A line that writes a script to a path: `persist`, under confirmation for the replay.
const WRITE_LINE: &str = r#"{"call":"session.export_script","args":{"path":"project:replayed.jsonl"},"track":0,"tick":0}"#;

/// The replay of `lines` under `grants`, driven by its host.
fn replay_of(run: u32, lines: &[&str], grants: Grants) -> Result<ScriptRun, CommandError> {
    let mut text = format!("{SCRIPT_HEADER}\n");
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    Ok(ScriptRun::new(Script::parse(&text)?, run, grants, true))
}

/// The replay of `lines`, `persist` under confirmation: a line that writes waits for a person.
fn paused_replay(run: u32, lines: &[&str]) -> Result<ScriptRun, CommandError> {
    let grants = Grants::NONE
        .grant(Effect::Observe)
        .under_confirmation(Effect::Persist);
    replay_of(run, lines, grants)
}

/// A registry whose jobs a runner takes, and the source of the person.
fn person_and_registry() -> Outcome<(Registry, CallSource)> {
    let registry = registry()?;
    held_jobs(&registry);
    Ok((registry, interface()))
}

/// What `name` answers to the person, as JSON.
fn asked_by(
    registry: &Registry,
    person: &mut CallSource,
    name: &str,
    args: &str,
) -> Outcome<Value> {
    let envelope = super::called_at_once(registry, person, name, args)?;
    Ok(serde_json::from_str(&envelope.to_json(registry))?)
}

/// The tokens `confirmation.list` gives.
fn listed(registry: &Registry, person: &mut CallSource) -> Outcome<Vec<String>> {
    let list = asked_by(registry, person, CONFIRMATION_LIST, "{}")?;
    Ok(list["result"]["confirmations"]
        .as_array()
        .ok_or_else(|| format!("a list: {list}"))?
        .iter()
        .filter_map(|entry| entry["token"].as_str().map(str::to_owned))
        .collect())
}

/// The person approves the request `token`.
fn approve(registry: &Registry, person: &mut CallSource, token: u64) -> Outcome {
    let approved = asked_by(
        registry,
        person,
        "confirmation.approve",
        &format!("{{\"token\":\"{token:x}\"}}"),
    )?;
    assert_eq!(approved["status"], "done", "{approved}");
    Ok(())
}

#[test]
fn a_paused_replay_keeps_its_recorded_spacing() -> Outcome {
    let (registry, mut person) = person_and_registry()?;
    // The line that waits, then a line two steps after it.
    let mut run = paused_replay(
        1,
        &[
            WRITE_LINE,
            r#"{"call":"demo.read","args":{"seed":"1","small":2},"track":0,"tick":2}"#,
        ],
    )?;
    // Five steps of pause; the person approves at the fifth.
    let mut played_at = None;
    for tick in 0..10 {
        if tick == 5 {
            let (token, _) = run.waits_for_person().ok_or("the replay waits")?;
            approve(&registry, &mut person, token)?;
        }
        run.take_approved(&registry);
        let _ = run.submit_due(&registry, TickIndex(tick));
        if tick < 5 {
            assert!(run.waits_for_person().is_some(), "paused at step {tick}");
            assert!(run.results().is_empty(), "nothing given at step {tick}");
        }
        if played_at.is_none() && run.results().len() == 2 {
            played_at = Some(tick);
        }
    }
    // Taken again at step 5: the second line keeps its two steps from it.
    assert_eq!(played_at, Some(7), "{:?}", run.results());
    assert!(run.is_done());
    Ok(())
}

#[test]
fn a_host_driven_replay_takes_its_approved_call() -> Outcome {
    let (registry, mut person) = person_and_registry()?;
    let mut run = paused_replay(1, &[WRITE_LINE])?;
    let _ = run.submit_due(&registry, TickIndex(0));
    let (token, line) = run.waits_for_person().ok_or("the replay waits")?;
    assert_eq!(line, 2, "the first call, after the header");
    assert_eq!(listed(&registry, &mut person)?, [format!("{token:x}")]);
    approve(&registry, &mut person, token)?;
    // Counted apart from the calls the endpoints serve.
    assert_eq!(registry.confirmations.replay_approved_count(), 1);
    assert_eq!(registry.approved_calls_to_take(), 0);
    // Taken again: the answer of the line enters the results, the job of the write started.
    run.take_approved(&registry);
    assert_eq!(run.waits_for_person(), None);
    assert_eq!(registry.confirmations.replay_approved_count(), 0);
    let results = run.results();
    assert_eq!(results.len(), 1, "{results:?}");
    assert_eq!(results[0].status, Status::Pending, "{results:?}");
    assert!(run.is_done());
    run.end(&registry);
    assert!(listed(&registry, &mut person)?.is_empty());

    // A second replay ends with its call approved, not taken again: the count falls back.
    let mut run = paused_replay(2, &[WRITE_LINE])?;
    let _ = run.submit_due(&registry, TickIndex(1));
    let (token, _) = run.waits_for_person().ok_or("the replay waits")?;
    approve(&registry, &mut person, token)?;
    assert_eq!(registry.confirmations.replay_approved_count(), 1);
    run.end(&registry);
    assert_eq!(registry.confirmations.replay_approved_count(), 0);

    // A third replay ends while its line waits: its request leaves the list.
    let mut run = paused_replay(3, &[WRITE_LINE])?;
    let _ = run.submit_due(&registry, TickIndex(2));
    let (token, _) = run.waits_for_person().ok_or("the replay waits")?;
    assert_eq!(listed(&registry, &mut person)?, [format!("{token:x}")]);
    run.end(&registry);
    assert!(listed(&registry, &mut person)?.is_empty());
    assert_eq!(registry.confirmations_time_left(), None, "no call waits");
    Ok(())
}

/// A line that waits for an event that never comes: `observe`, under confirmation for the
/// replay of `an_approved_line_that_waits_for_an_event_ends_its_replay`.
const EVENT_WAIT_LINE: &str = r#"{"call":"event.read","args":{"topics":["job.finished"],"after":0,"wait_ms":1000},"track":0,"tick":0}"#;

#[test]
fn an_approved_line_that_waits_for_an_event_ends_its_replay() -> Outcome {
    let (registry, mut person) = person_and_registry()?;
    let grants = Grants::NONE.under_confirmation(Effect::Observe);
    let mut run = replay_of(1, &[EVENT_WAIT_LINE], grants)?;
    let _ = run.submit_due(&registry, TickIndex(0));
    let (token, _) = run.waits_for_person().ok_or("the replay waits")?;
    approve(&registry, &mut person, token)?;
    // Taken again, the call leaves a wait on the source of the replay, which never serves it:
    // the wait is let go, its `pending` is the result of the line, and the replay ends.
    run.take_approved(&registry);
    assert!(run.is_done());
    let results = run.results();
    assert_eq!(results.len(), 1, "{results:?}");
    assert_eq!(results[0].status, Status::Pending, "{results:?}");
    let envelope: Value = serde_json::from_str(&results[0].envelope)?;
    assert!(envelope.get("answer_follows").is_none(), "{envelope}");
    run.end(&registry);
    Ok(())
}
