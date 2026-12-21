//! A replay driven by its host whose line waits for a person
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/
//! 005-commandes-la-porte-unique-et-l-enveloppe.md, and 006-commandes-securite.md of the same
//! folder): the replay pauses on that line, takes the call a person approved again
//! itself (`ScriptRun::take_approved`), keeps the recorded spacing of the lines after it, and
//! its end takes what the table of confirmations keeps of it out (`ScriptRun::end`).

use serde_json::Value;
use t3dd_base::test_support::Outcome;

use super::*;
use crate::CONFIRMATION_LIST;
use crate::decl::Effect;
use crate::endpoint::Grants;
use crate::envelope::Status;
use crate::record::ScriptRun;

/// A line that writes a script to a path: `persist`, under confirmation for the replay.
const WRITE_LINE: &str = r#"{"call":"session.export_script","args":{"path":"project:replayed.jsonl"},"track":0,"tick":0}"#;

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
        REPLAY_RUN,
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

/// The person refuses the line once the step 3 gave its calls: the answer comes before the step 4.
/// The steps the line at each of `lines`, given after the line that waits, is answered at.
fn played_after_a_refusal(lines: &[&str]) -> Outcome<Vec<u64>> {
    let (registry, mut person) = person_and_registry()?;
    let mut script = vec![WRITE_LINE];
    script.extend(lines);
    // The refusal fails its line and does not stop the replay.
    let grants = Grants::NONE
        .grant(Effect::Observe)
        .under_confirmation(Effect::Persist);
    let script = crate::record::Script::parse(&script_text(&script))?;
    let mut run = ScriptRun::new(script, REPLAY_RUN, grants, false);
    let mut played = Vec::new();
    for tick in 0..12 {
        run.take_approved(&registry);
        let _ = run.submit_due(&registry, TickIndex(tick));
        while played.len() + 1 < run.results().len() {
            played.push(tick);
        }
        if tick == 3 {
            let (token, _) = run.waits_for_person().ok_or("the replay waits")?;
            let refused = asked_by(
                &registry,
                &mut person,
                "confirmation.reject",
                &format!("{{\"token\":\"{token:x}\"}}"),
            )?;
            assert_eq!(refused["status"], "done", "{refused}");
            for answer in drain(&registry) {
                run.collect(&registry, &answer);
            }
            assert!(run.waits_for_person().is_none());
        }
    }
    assert!(run.is_done());
    Ok(played)
}

/// A pause that ends by an answer ends at the step of that answer: the lines after it keep their
/// spacing to it, not to the next step.
#[test]
fn a_line_refused_at_the_end_of_a_step_shifts_no_line_after_it() -> Outcome {
    let after = |tick: u64| {
        format!(r#"{{"call":"demo.read","args":{{"seed":"1","small":2}},"track":0,"tick":{tick}}}"#)
    };
    assert_eq!(
        played_after_a_refusal(&[&after(1), &after(2), &after(4)])?,
        [4, 5, 7]
    );
    // A line of the step of the one refused: that step has begun, the next takes it, and the
    // lines after it keep their spacing to it.
    assert_eq!(
        played_after_a_refusal(&[&after(0), &after(1), &after(3)])?,
        [4, 5, 7]
    );
    Ok(())
}

#[test]
fn a_host_driven_replay_takes_its_approved_call() -> Outcome {
    let (registry, mut person) = person_and_registry()?;
    let mut run = paused_replay(REPLAY_RUN, &[WRITE_LINE])?;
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
    let mut run = paused_replay(REPLAY_RUN + 1, &[WRITE_LINE])?;
    let _ = run.submit_due(&registry, TickIndex(1));
    let (token, _) = run.waits_for_person().ok_or("the replay waits")?;
    approve(&registry, &mut person, token)?;
    assert_eq!(registry.confirmations.replay_approved_count(), 1);
    run.end(&registry);
    assert_eq!(registry.confirmations.replay_approved_count(), 0);

    // A third replay ends while its line waits: its request leaves the list.
    let mut run = paused_replay(REPLAY_RUN + 2, &[WRITE_LINE])?;
    let _ = run.submit_due(&registry, TickIndex(2));
    let (token, _) = run.waits_for_person().ok_or("the replay waits")?;
    assert_eq!(listed(&registry, &mut person)?, [format!("{token:x}")]);
    run.end(&registry);
    assert!(listed(&registry, &mut person)?.is_empty());
    assert_eq!(registry.confirmations_time_left(), None, "no call waits");
    Ok(())
}

#[test]
fn an_approved_line_that_waits_for_an_event_ends_its_replay() -> Outcome {
    let (registry, mut person) = person_and_registry()?;
    // A line that waits for an event that never comes: `observe`, under confirmation.
    let grants = Grants::NONE.under_confirmation(Effect::Observe);
    let mut run = replay_of(REPLAY_RUN, &[event_wait_line().as_str()], grants)?;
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

/// Fixed (test): the steps a lot of the main track planned while the replay waited for a person.
const LOT_OUT: u32 = 8;

/// Nothing is held while the replay waits for a person, and a lot of the main track plans steps
/// meanwhile. Once the person approves, the line after the pause keeps its recorded spacing from
/// the first step no lot planned, never from a step that lot may open before the line comes
/// (005-commandes-la-porte-unique-et-l-enveloppe.md, « La piste principale attend la ligne de son
/// pas »). Fault posed: the pause counted up to the step the track plays next → the line held at a
/// step the lot out opens without reading the hold.
#[test]
fn the_end_of_a_pause_starts_past_the_steps_a_lot_out_planned() -> Outcome {
    let (registry, mut person) = person_and_registry()?;
    let main = Track::open(&registry, TrackId::MAIN)?;
    let gap = 2;
    let read_line =
        format!(r#"{{"call":"demo.read","args":{{"seed":"1","small":2}},"track":0,"tick":{gap}}}"#);
    let mut run = paused_replay(REPLAY_RUN, &[WRITE_LINE, &read_line])?.holding_main();
    let _ = run.submit_due(&registry, TickIndex(main.tick));
    let (token, _) = run.waits_for_person().ok_or("the replay waits")?;
    assert_eq!(
        run.main_hold(&registry),
        None,
        "nothing held during the pause"
    );
    // A lot leaves while the replay waits: it reads no hold.
    let first = TickIndex(main.tick);
    assert_eq!(registry.plan_steps(TrackId::MAIN, first, LOT_OUT), None);
    approve(&registry, &mut person, token)?;
    run.take_approved(&registry);
    assert!(
        run.starts_now(),
        "the turn of the answer holds the track first"
    );
    let _ = run.submit_due(&registry, TickIndex(main.tick));
    assert_eq!(
        run.main_hold(&registry),
        Some(TickIndex(first.0 + u64::from(LOT_OUT) + gap))
    );
    Ok(())
}
