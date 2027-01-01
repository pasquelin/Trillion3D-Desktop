//! A replay at its recorded steps plays each line at its step
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/
//! 005-commandes-la-porte-unique-et-l-enveloppe.md, and
//! 008-commandes-les-commandes-de-jeu-une-estamp.md of the same folder): `script.run` dates
//! each line at the step it was recorded at, and its job is woken by the boundary of the step
//! before, so that the line reaches its track before its step begins.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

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

/// A line given while the boundary of the step before reads its queue waits for its own step: the
/// turn of the replay, woken by that boundary, runs beside it. Fault posed: the boundary applies
/// every line it reads → the line is applied a step early; were it a pause, the line after it would
/// wait for a step that never comes.
#[test]
fn a_line_read_by_the_boundary_before_its_step_waits_for_it() -> Outcome {
    let registry = registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let line = set_line(TrackId::MAIN, 5, 2);
    let mut run = replay_of(REPLAY_RUN, &[&line], Grants::interface())?;
    let _ = run.submit_due(&registry, TickIndex(main.tick));
    main.step(&registry);
    // The turn of the step 2, before the boundary of the step 1.
    let _ = run.submit_due(&registry, TickIndex(2));
    assert!(run.answers_awaited(), "given");
    main.step(&registry);
    assert_eq!(main.world.value, 0, "the boundary of the step 1 keeps it");
    main.step(&registry);
    assert_eq!(main.world.value, 5, "the boundary of the step 2 applies it");
    collect_answers(&registry, &mut run);
    assert!(run.is_done(), "{:?}", run.results());
    run.end(&registry);
    Ok(())
}

/// A track born during a replay is held from its birth at the step it applied a version at, then let
/// go when the replay ends. Fault posed: the opening of its table forgets the hold → it plays past
/// that step before the line of the version.
#[test]
fn a_track_born_during_a_replay_is_held_at_the_step_of_its_version() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let line = r#"{"call":"demo.set","args":{"value":3},"track":0,"tick":2,"applied":{"1":6}}"#;
    let script = script_text(&[line]);
    let args = serde_json::json!({ "script": script }).to_string();
    let pending = called_at_once(&registry, &mut interface(), "script.run", &args)?;
    runner.run_once(&registry);
    let _other = Track::open(&registry, OTHER)?;
    assert_eq!(registry.replay_hold(OTHER), Some(TickIndex(6)));
    run_until_answered(&registry, &runner, &mut main, pending.invocation, ROUNDS)
        .ok_or("a report")?;
    assert_eq!(registry.replay_hold(OTHER), None, "let go");
    Ok(())
}

/// A replay that ends while a track is born, between the read of the step it holds the track at and its
/// write: the lock makes that end wait for the write. Fault posed: the step read under the lock, then
/// written out of it → the end falls between, and the track is held for a replay gone.
#[test]
fn a_replay_that_ends_while_a_track_is_born_holds_it_no_more() -> Outcome {
    let registry = Arc::new(registry()?);
    let runner = held_jobs(&registry);
    let _main = Track::open(&registry, TrackId::MAIN)?;
    let line = r#"{"call":"demo.set","args":{"value":3},"track":0,"tick":2,"applied":{"1":6}}"#;
    let args = serde_json::json!({ "script": script_text(&[line]) }).to_string();
    let pending = called_at_once(&registry, &mut interface(), "script.run", &args)?;
    let job = pending.job.ok_or("the job of the replay")?;
    runner.run_once(&registry);
    let met = Arc::new(AtomicBool::new(false));
    let (shared, jobs, seen) = (Arc::clone(&registry), Arc::clone(&runner), Arc::clone(&met));
    crate::boundary::AT_BIRTH_HOLD.with(|pause| {
        *pause.borrow_mut() = Some(Box::new(move || {
            seen.store(true, Ordering::Release);
            // Under the lock, the end waits: it comes once the track is born.
            if !shared.scripts.inboxes_locked() {
                let _asked = shared.cancel_job(job);
                jobs.run_once(&shared);
            }
        }));
    });
    let other = Track::open(&registry, OTHER);
    crate::boundary::AT_BIRTH_HOLD.with(|pause| *pause.borrow_mut() = None);
    let _other = other?;
    assert!(met.load(Ordering::Acquire), "the pause met");
    let _asked = registry.cancel_job(job);
    runner.run_once(&registry);
    assert_eq!(registry.replay_hold(OTHER), None, "let go");
    Ok(())
}

/// The file of a script may be damaged: `applied` that is no step for a number of a track, or that
/// names the main track, refuses the script. Fault posed: what does not read left out → the replay
/// runs without the step it lost. A track nobody opens, a step nobody reaches, hold nothing back.
#[test]
fn applied_steps_that_do_not_read_refuse_the_script() -> Outcome {
    let line = |applied: &str| {
        script_text(&[&format!(
            r#"{{"call":"demo.set","args":{{"value":3}},"track":0,"tick":0,"applied":{applied}}}"#
        )])
    };
    for applied in [
        "6",
        "[6]",
        r#"{"0":6}"#,
        r#"{"one":6}"#,
        r#"{"65536":6}"#,
        r#"{"1":-6}"#,
        r#"{"1":"6"}"#,
    ] {
        assert!(Script::parse(&line(applied)).is_err(), "{applied}");
    }

    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let script = line(r#"{"1":18446744073709551615,"65535":1}"#);
    let args = serde_json::json!({ "script": script }).to_string();
    let pending = called_at_once(&registry, &mut interface(), "script.run", &args)?;
    let answer = run_until_answered(&registry, &runner, &mut main, pending.invocation, ROUNDS)
        .ok_or("a report")?;
    let report = answer.result_as::<ScriptReport>().ok_or("the report")?;
    assert_eq!((report.status.as_str(), report.lines_late), ("done", 0));
    Ok(())
}

/// The step before a line plays while the replay falls asleep until it: the boundary of that step,
/// which reads the sleepers before the replay is among them, wakes nobody, and a track held at the line
/// plays no other. The replay reads the step again and gives its line. Fault posed: that step not read
/// again → the replay sleeps until `script.hold_max_ms` lets the track go, for ever on a paused track.
#[test]
fn a_step_played_while_the_replay_falls_asleep_gives_its_line() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let main = Arc::new(Mutex::new(Track::open(&registry, TrackId::MAIN)?));
    let script = script_text(&[&set_line(TrackId::MAIN, 3, 1)]);
    let args = serde_json::json!({ "script": script }).to_string();
    called_at_once(&registry, &mut interface(), "script.run", &args)?;
    let (beside, met) = (Arc::clone(&main), AtomicBool::new(false));
    let hook: crate::jobs::SleepPointHook = Box::new(move |registry, reached| {
        if reached == crate::jobs::SleepPoint::StateWritten
            && !met.swap(true, Ordering::AcqRel)
            && let Ok(mut main) = beside.lock()
        {
            main.step(registry);
        }
    });
    registry
        .jobs
        .at_sleep_point
        .set(hook)
        .map_err(|_| "one hook")?;
    runner.run_once(&registry);
    let mut main = main.lock().map_err(|_| "the track")?;
    assert_eq!(main.tick, 1, "the step before the line played");
    // No step wakes the replay from here: the track waits for the line.
    runner.run_once(&registry);
    main.step(&registry);
    assert_eq!(main.world.value, 3, "the line at its step");
    Ok(())
}

/// Leaves an order to the loop, as a pause or a resume does.
fn order(_: &dyn Reflect, _: &mut dyn Reflect, ctx: &mut ControlCtx<'_>) -> HandlerResult {
    ctx.site().orders_the_track();
    Ok(Applied::Done)
}

/// Two orders of one replay, a pause then a resume, both read by one boundary: the second waits for
/// the next one, where the loop took the first. Two orders of a person are both tried at once: the
/// second is theirs to ask again. Fault posed: the second applied in the same boundary → the loop
/// refuses it with `frame.control_in_progress`.
#[test]
fn a_replay_gives_one_order_to_the_loop_at_a_boundary() -> Outcome {
    static ORDER: CommandDecl = CommandDecl::new(
        "gi.pause",
        "Leave an order to the loop.",
        desc!(crate::commands::NoArgs),
        desc!(crate::commands::NoResult),
        Entry::Control(order),
    )
    .examples(&[Example {
        args: "{}",
        result: None,
    }])
    .plan(plan);
    static ORDER_SET: CommandSet = CommandSet {
        module: Some(ModuleName("gi")),
        commands: &[&ORDER],
        topics: &[],
    };
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&ORDER_SET)
    })?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let line = r#"{"call":"gi.pause","args":{},"track":0,"tick":0}"#;
    let mut run = replay_of(REPLAY_RUN, &[line, line], Grants::interface())?;
    let _ = run.submit_due(&registry, TickIndex(main.tick));
    main.step(&registry);
    assert_eq!(drain(&registry).len(), 1, "the first alone");
    main.step(&registry);
    assert_eq!(drain(&registry).len(), 1, "the second at the next boundary");
    run.end(&registry);

    let mut person = interface();
    for _ in 0..2 {
        let request = crate::gate::CallRequest::json("gi.pause", "{}");
        let _queued = registry.call(&mut person, request);
    }
    main.step(&registry);
    assert_eq!(drain(&registry).len(), 2, "a person is answered at once");
    Ok(())
}

/// Fixed (test): the steps the main track played before the replay, past those of the other.
const MAIN_AHEAD: u64 = 64;

/// Fixed (test): the steps the main track plays for each step of the other track.
const OTHER_PACE: usize = 2;

/// Fixed (test): the other track of the tests.
const OTHER: TrackId = TrackId::from_raw(1);

/// The answers that came back, collected by `run`.
fn collect_answers(registry: &Registry, run: &mut ScriptRun) {
    for envelope in drain(registry) {
        run.collect(registry, &envelope);
    }
}

/// A person approves the request `token` the replay waits for.
fn approve(registry: &Registry, token: u64) -> Outcome {
    let approved = called_at_once(
        registry,
        &mut interface(),
        "confirmation.approve",
        &format!("{{\"token\":\"{token:x}\"}}"),
    )?;
    assert_eq!(approved.status, Status::Done, "{approved:?}");
    Ok(())
}

/// A call line of `demo.set` to `value` on `track` at its step `tick`.
fn set_line(track: TrackId, value: u64, tick: u64) -> String {
    let track = track.to_raw();
    format!(r#"{{"call":"demo.set","args":{{"value":{value}}},"track":{track},"tick":{tick}}}"#)
}

/// The answers of `report`, its report checked done.
fn done_report(report: &Envelope) -> Outcome<ScriptReport> {
    let report = report
        .result_as::<ScriptReport>()
        .ok_or("the report")?
        .clone();
    assert_eq!(report.status, "done", "{report:?}");
    Ok(report)
}

/// Runs jobs, the main track one step a round and `other` one step every `OTHER_PACE` rounds,
/// until the report of `pending` comes back.
fn run_both_until_answered(
    registry: &Registry,
    runner: &HeldJobs,
    (main, other): (&mut Track, &mut Track),
    pending: crate::ids::InvocationId,
) -> Outcome<ScriptReport> {
    let mut answers = KeptAnswers::default();
    for round in 0..ROUNDS * OTHER_PACE {
        runner.run_once(registry);
        main.step(registry);
        if round % OTHER_PACE == 0 {
            other.step(registry);
        }
        if let Some(envelope) = answers.take_final(registry, pending) {
            return done_report(&envelope);
        }
    }
    Err("a report".into())
}

/// A line of another track is dated on the steps of its own track, counted from the step that
/// track plays next at the start, and the replay wakes on that track: the main track, far ahead
/// and faster, does not pace it. Fault posed: the line paced or dated by the main track → it
/// applies before its step on its own track.
#[test]
fn a_line_of_another_track_is_dated_on_the_steps_of_its_track() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut other = Track::open(&registry, OTHER)?;
    for _ in 0..MAIN_AHEAD {
        main.step(&registry);
    }
    let move_line =
        format!(r#"{{"call":"demo.move","args":{{"dx":1}},"track":1,"tick":{MOVE_AT}}}"#);
    let set_line =
        format!(r#"{{"call":"demo.set","args":{{"value":5}},"track":1,"tick":{SET_AT}}}"#);
    let script = script_text(&[&move_line, &set_line]);
    let args = serde_json::json!({ "script": script }).to_string();
    let pending = called_at_once(&registry, &mut interface(), "script.run", &args)?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    let other_start = other.tick;
    let report = run_both_until_answered(
        &registry,
        &runner,
        (&mut main, &mut other),
        pending.invocation,
    )?;
    assert_eq!(
        applied_steps(&report)?,
        [other_start + MOVE_AT, other_start + SET_AT],
        "{report:?}"
    );
    Ok(())
}

/// Fixed (test): the steps recorded between the two calls of the export on the other track.
const GAP: u64 = 3;

/// An export of another track counts its steps from the first step of that track exported, and
/// its replay keeps them on that track, the main track far ahead and faster. Fault posed: the
/// lines paced by the main track → the second line comes fewer steps of its track after the first.
#[test]
fn an_export_of_another_track_replays_on_its_steps() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut other = Track::open(&registry, OTHER)?;
    for _ in 0..MAIN_AHEAD {
        main.step(&registry);
    }
    let mut source = interface();
    for value in [3, 5] {
        let args = format!("{{\"value\":{value}}}");
        let request = crate::gate::CallRequest::json("demo.set", &args).on(OTHER);
        let set = call_on_track(&registry, &mut other, &mut source, request)?;
        assert_eq!(set.status, Status::Done, "{set:?}");
        for _ in 1..GAP {
            other.step(&registry);
        }
    }
    let exported = exported_with(&registry, &mut source, "{\"track\":1}")?;
    let steps: Vec<Option<u64>> = Script::parse(&exported.script)?
        .lines
        .iter()
        .map(|line| match line {
            crate::record::ScriptLine::Call(call) => call.tick,
            _ => None,
        })
        .collect();
    assert_eq!(steps, [Some(0), Some(GAP)], "{}", exported.script);
    let args = serde_json::json!({ "script": exported.script }).to_string();
    let pending = called_at_once(&registry, &mut interface(), "script.run", &args)?;
    let other_start = other.tick;
    let report = run_both_until_answered(
        &registry,
        &runner,
        (&mut main, &mut other),
        pending.invocation,
    )?;
    assert_eq!(
        applied_steps(&report)?,
        [other_start, other_start + GAP],
        "{report:?}"
    );
    Ok(())
}

/// A global command of the host applies at node S2, on the steps of the main track, whatever the
/// track its line names: the main track paces it. Fault posed: the line paced by the track it
/// names, which plays no step → it is never given.
#[test]
fn a_global_line_naming_another_track_is_paced_by_the_main_track() -> Outcome {
    static GLOBAL_SET: CommandDecl = CommandDecl::new(
        "gi.set",
        "Set the value every track shares.",
        desc!(ValueArgs),
        desc!(ValueResult),
        Entry::Control(super::gi_set),
    )
    .examples(&[Example {
        args: "{\"value\":1}",
        result: None,
    }])
    .plan(plan)
    .global();
    static GLOBAL_SET_OF: CommandSet = CommandSet {
        module: Some(ModuleName("gi")),
        commands: &[&GLOBAL_SET],
        topics: &[],
    };
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&GLOBAL_SET_OF)
    })?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let _other = Track::open(&registry, OTHER)?;
    let line = format!(r#"{{"call":"gi.set","args":{{"value":2}},"track":1,"tick":{SET_AT}}}"#);
    let mut run = replay_of(REPLAY_RUN, &[&line], Grants::interface())?;
    let given = |run: &ScriptRun| run.answers_awaited() || !run.results().is_empty();
    for _ in 0..SET_AT {
        let _ = run.submit_due(&registry, TickIndex(main.tick));
        assert!(!given(&run), "given before its step");
        main.step(&registry);
    }
    let _ = run.submit_due(&registry, TickIndex(main.tick));
    assert!(given(&run), "given at its step of the main track");
    run.end(&registry);
    Ok(())
}

/// A line of a command of the program dated on the main track, as a script exported before the
/// program held a track of its own, is paced by the track the gate gives it to, alone or in a batch:
/// the main track plays no step here. Fault posed: the line paced by the main track → it is never
/// given.
#[test]
fn a_main_line_of_the_program_is_paced_by_its_track() -> Outcome {
    static PROGRAM_SETS: [&CommandSet; 1] = [&DEMO_SET_OF];
    let batch = format!(
        r#"{{"call":"command.run_batch","args":{{"steps":[{{"name":"demo.set","args":{{"value":3}}}}]}},"track":0,"tick":{SET_AT}}}"#
    );
    for line in [set_line(TrackId::MAIN, 2, SET_AT), batch] {
        let registry = registry_with(&settings(), host(true), |builder| {
            builder.program_track(OTHER, &PROGRAM_SETS);
            Ok(())
        })?;
        let main = Track::open(&registry, TrackId::MAIN)?;
        let mut program = Track::open(&registry, OTHER)?;
        let mut run = replay_of(REPLAY_RUN, &[&line], Grants::interface())?;
        let given = |run: &ScriptRun| run.answers_awaited() || !run.results().is_empty();
        for _ in 0..SET_AT {
            let _ = run.submit_due(&registry, TickIndex(main.tick));
            assert!(!given(&run), "given before its step: {line}");
            program.step(&registry);
        }
        let _ = run.submit_due(&registry, TickIndex(main.tick));
        assert!(given(&run), "given at its step of the program: {line}");
        run.end(&registry);
    }
    Ok(())
}

/// Fixed (test): the steps of the other track a person takes to approve the first line.
const HELD: u64 = 5;

/// A pause of the replay on a person moves the start of another track by the steps that track
/// played during the pause: the line after it keeps its recorded spacing on its own track. Fault
/// posed: the pause counted on the main track, or the line paced by it → the second line comes
/// fewer steps of its track after the approval.
#[test]
fn a_pause_on_a_person_counts_on_the_steps_of_the_track_of_the_line() -> Outcome {
    let registry = registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut other = Track::open(&registry, OTHER)?;
    for _ in 0..MAIN_AHEAD {
        main.step(&registry);
    }
    let grants = Grants::NONE
        .grant(crate::decl::Effect::Observe)
        .under_confirmation(crate::decl::Effect::Control);
    let first = r#"{"call":"demo.move","args":{"dx":1},"track":1,"tick":0}"#;
    let second = format!(r#"{{"call":"demo.get","args":{{}},"track":1,"tick":{GAP}}}"#);
    let mut run = replay_of(REPLAY_RUN, &[first, &second], grants)?;
    let _ = run.submit_due(&registry, TickIndex(main.tick));
    let (token, _) = run.waits_for_person().ok_or("the first line waits")?;
    for _ in 0..HELD {
        main.step(&registry);
        main.step(&registry);
        other.step(&registry);
    }
    approve(&registry, token)?;
    run.take_approved(&registry);
    let resumed = other.tick;
    for round in 0..ROUNDS * OTHER_PACE {
        let _ = run.submit_due(&registry, TickIndex(main.tick));
        main.step(&registry);
        if round % OTHER_PACE == 0 {
            other.step(&registry);
        }
        collect_answers(&registry, &mut run);
        if run.is_done() {
            break;
        }
    }
    assert!(run.is_done(), "{:?}", run.results());
    let applied: Vec<u64> = run
        .results()
        .iter()
        .map(|line| {
            serde_json::from_str::<serde_json::Value>(&line.envelope)
                .ok()
                .and_then(|envelope| envelope["applied_at_tick"].as_u64())
        })
        .collect::<Option<_>>()
        .ok_or("a step applied")?;
    assert_eq!(
        applied.last(),
        Some(&(resumed + GAP)),
        "{:?}",
        run.results()
    );
    run.end(&registry);
    Ok(())
}

/// Another track closed and opened again at its number while its lines are replayed: the table
/// born plays its steps from 0, and the lines after count from that start. Fault posed: the
/// start read at the first line kept → the line after waits the steps the old table had played.
#[test]
fn a_track_opened_again_starts_its_lines_at_its_first_step() -> Outcome {
    let registry = registry()?;
    let main = Track::open(&registry, TrackId::MAIN)?;
    let mut other = Track::open(&registry, OTHER)?;
    for _ in 0..MAIN_AHEAD {
        other.step(&registry);
    }
    let line = |value: u64, tick: u64| set_line(OTHER, value, tick);
    let mut run = replay_of(
        REPLAY_RUN,
        &[&line(3, 0), &line(5, GAP)],
        crate::endpoint::Grants::interface(),
    )?;
    let _ = run.submit_due(&registry, TickIndex(main.tick));
    other.step(&registry);
    collect_answers(&registry, &mut run);
    assert_eq!(other.world.value, 3);
    assert!(registry.close_track(OTHER));
    let mut other = Track::open(&registry, OTHER)?;
    for _ in 0..ROUNDS {
        let _ = run.submit_due(&registry, TickIndex(main.tick));
        other.step(&registry);
        collect_answers(&registry, &mut run);
        if run.is_done() {
            break;
        }
    }
    assert!(
        run.is_done(),
        "the line after waits the steps of the old table"
    );
    assert_eq!(other.world.value, 5);
    run.end(&registry);
    Ok(())
}

/// Another track opened again between the `submit_due` of a turn and its `next_due`: the step
/// `next_due` gives is still counted on the old table, so the table the replay counts in, read
/// after the sleep is written, says it is not the one open, and the host takes a turn more
/// (`script.run`), which counts from the first step of the table born. Fault posed: only whether
/// the track is open read → the replay sleeps until the step of the old start.
#[test]
fn a_track_opened_again_before_the_sleep_is_seen_after_it() -> Outcome {
    let registry = registry()?;
    let main = Track::open(&registry, TrackId::MAIN)?;
    let mut other = Track::open(&registry, OTHER)?;
    for _ in 0..MAIN_AHEAD {
        other.step(&registry);
    }
    let mut run = replay_of(
        REPLAY_RUN,
        &[&set_line(OTHER, 3, 0), &set_line(OTHER, 5, GAP)],
        crate::endpoint::Grants::interface(),
    )?;
    let _ = run.submit_due(&registry, TickIndex(main.tick));
    assert!(run.paces_current_table(&registry, OTHER));
    assert!(registry.close_track(OTHER));
    let _other = Track::open(&registry, OTHER)?;
    assert_eq!(
        run.next_due(&registry),
        Some((OTHER, TickIndex(MAIN_AHEAD + GAP))),
        "the step of the old start, until the next turn"
    );
    assert!(
        !run.paces_current_table(&registry, OTHER),
        "the table born is seen after the sleep: a turn more"
    );
    let _ = run.submit_due(&registry, TickIndex(main.tick));
    assert_eq!(run.next_due(&registry), Some((OTHER, TickIndex(GAP))));
    assert!(run.paces_current_table(&registry, OTHER));
    run.end(&registry);
    Ok(())
}

/// Fixed (test): the steps the table born plays while the replay waits for the end of a job.
const BORN_STEPS: u64 = 5;

/// Another track opened again while the replay waits for the end of a job: the steps of the
/// table born up to that end count in the pause, and the line after keeps its recorded spacing
/// to the end on that table. Fault posed: the step of the end, read on the table born, taken for
/// one of the table before and dropped → the line after comes too early.
#[test]
fn a_track_opened_again_during_a_pause_counts_its_steps_in_it() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let _other = Track::open(&registry, OTHER)?;
    let job = r#"{"call":"demo.run","args":{},"track":0,"tick":0}"#;
    let end = r#"{"job_end":{"of":2,"at":0}}"#;
    let after = set_line(OTHER, 5, GAP);
    let mut run = replay_of(
        REPLAY_RUN,
        &[job, end, &after],
        crate::endpoint::Grants::interface(),
    )?;
    // The job starts, held by its runner; the line of its end waits for it: the pause begins.
    for _ in 0..GAP {
        let _ = run.submit_due(&registry, TickIndex(main.tick));
        main.step(&registry);
        collect_answers(&registry, &mut run);
    }
    assert!(run.answers_awaited(), "the line of end waits");
    let mut other = Track::open(&registry, OTHER)?;
    for _ in 0..BORN_STEPS {
        other.step(&registry);
    }
    // The job ends and its end is collected: the pause ends, the table born at its step
    // `BORN_STEPS`.
    for _ in 0..GAP {
        runner.finish(&registry);
        main.step(&registry);
        collect_answers(&registry, &mut run);
    }
    assert!(!run.answers_awaited(), "the end of the job comes");
    for _ in 0..ROUNDS {
        let _ = run.submit_due(&registry, TickIndex(main.tick));
        other.step(&registry);
        collect_answers(&registry, &mut run);
        if run.is_done() {
            break;
        }
    }
    assert!(run.is_done(), "{:?}", run.results());
    let applied = run
        .results()
        .last()
        .and_then(|line| serde_json::from_str::<serde_json::Value>(&line.envelope).ok())
        .and_then(|envelope| envelope["applied_at_tick"].as_u64());
    assert_eq!(applied, Some(BORN_STEPS + GAP), "{:?}", run.results());
    run.end(&registry);
    Ok(())
}

/// A line approved by a person on another track that stands paused, the line after it one step
/// later: the approval moves the start of that track by the steps it played, none, and the line
/// after it is given on the paused track. Fault posed: the pause measured at the step held back
/// for the next line, one step past the one the track plays → the line after it waits for ever.
#[test]
fn a_line_after_an_approval_on_a_paused_track_is_given() -> Outcome {
    let registry = registry()?;
    let _main = Track::open(&registry, TrackId::MAIN)?;
    let mut other = Track::open(&registry, OTHER)?;
    for _ in 0..GAP {
        other.step(&registry);
    }
    registry.track_paused_at(OTHER, TickIndex(other.tick));
    let grants = Grants::NONE
        .grant(crate::decl::Effect::Observe)
        .under_confirmation(crate::decl::Effect::Control);
    let first = r#"{"call":"demo.set","args":{"value":3},"track":1,"tick":0}"#;
    let second = r#"{"call":"demo.get","args":{},"track":1,"tick":1}"#;
    let mut run = replay_of(REPLAY_RUN, &[first, second], grants)?;
    let _ = run.submit_due(&registry, TickIndex(0));
    let (token, _) = run.waits_for_person().ok_or("the first line waits")?;
    approve(&registry, token)?;
    run.take_approved(&registry);
    for _ in 0..ROUNDS {
        other.lot_without_step(&registry);
        collect_answers(&registry, &mut run);
        if run.is_done() {
            break;
        }
        let _ = run.submit_due(&registry, TickIndex(0));
    }
    assert!(run.is_done(), "the line after the approval waits for ever");
    assert_eq!(other.world.value, 3);
    run.end(&registry);
    Ok(())
}

/// The same on the main track, the replay given the step `step_now` says: the approval moves the
/// start of the main track by the steps it played, none, never by the step held back for the line
/// after (request 72). Fault posed: the pause measured at the step `submit_due` is given, one step
/// past the one the main track plays → the line after it waits for ever.
#[test]
fn a_line_after_an_approval_on_the_paused_main_track_is_given() -> Outcome {
    let registry = registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    for _ in 0..GAP {
        main.step(&registry);
    }
    registry.track_paused_at(TrackId::MAIN, TickIndex(main.tick));
    let grants = Grants::NONE
        .grant(crate::decl::Effect::Observe)
        .under_confirmation(crate::decl::Effect::Control);
    let first = r#"{"call":"demo.set","args":{"value":3},"track":0,"tick":0}"#;
    let second = r#"{"call":"demo.get","args":{},"track":0,"tick":1}"#;
    let mut run = replay_of(REPLAY_RUN, &[first, second], grants)?;
    let _ = run.submit_due(&registry, run.step_now(&registry));
    let (token, _) = run.waits_for_person().ok_or("the first line waits")?;
    approve(&registry, token)?;
    run.take_approved(&registry);
    for _ in 0..ROUNDS {
        main.lot_without_step(&registry);
        collect_answers(&registry, &mut run);
        if run.is_done() {
            break;
        }
        let _ = run.submit_due(&registry, run.step_now(&registry));
    }
    assert!(run.is_done(), "the line after the approval waits for ever");
    assert_eq!(main.world.value, 3);
    run.end(&registry);
    Ok(())
}

/// A pause of another track by a pass without a step: the line one step later is given on that
/// track, which plays no step any more. Fault posed: the pause of another track left out of
/// `ScriptRun::step_now_on` → the line after the pause waits for ever.
#[test]
fn a_line_after_a_pause_of_another_track_is_given() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let _main = Track::open(&registry, TrackId::MAIN)?;
    let mut other = Track::open(&registry, OTHER)?;
    let line = |value: u64, tick: u64| set_line(OTHER, value, tick);
    let script = script_text(&[&line(3, SET_AT), &line(5, SET_AT + 1)]);
    let args = serde_json::json!({ "script": script }).to_string();
    let pending = called_at_once(&registry, &mut interface(), "script.run", &args)?;
    while other.tick < SET_AT {
        runner.run_once(&registry);
        other.step(&registry);
    }
    runner.run_once(&registry);
    registry.track_paused_at(OTHER, TickIndex(other.tick));
    let mut answers = KeptAnswers::default();
    let mut report = None;
    for _ in 0..ROUNDS {
        other.lot_without_step(&registry);
        if let Some(envelope) = answers.take_final(&registry, pending.invocation) {
            report = Some(envelope);
            break;
        }
        runner.run_once(&registry);
    }
    let report = report.ok_or("the replay waits for ever after the pause")?;
    assert_eq!(applied_steps(&done_report(&report)?)?, [SET_AT, SET_AT]);
    assert_eq!(other.world.value, 5);
    Ok(())
}

/// The track that paces the next line closes while the replay sleeps until its step: the replay
/// wakes at the closing, with no step of any track, its line is given at once and answered by
/// the gate, and the replay ends: it never waits for ever on a step that no track will play.
#[test]
fn a_replay_asleep_on_a_track_that_closes_ends() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut other = Track::open(&registry, OTHER)?;
    let line = |value: u64, tick: u64| set_line(OTHER, value, tick);
    let script = script_text(&[&line(3, 0), &line(5, SET_AT)]);
    let args = serde_json::json!({ "script": script }).to_string();
    let pending = called_at_once(&registry, &mut interface(), "script.run", &args)?;
    // The first line applied: the replay sleeps until the step before the second on `OTHER`.
    while other.world.value != 3 {
        runner.run_once(&registry);
        main.step(&registry);
        other.step(&registry);
        if other.tick > SET_AT {
            return Err("the first line is not applied".into());
        }
    }
    // Its answer collected, the replay sleeps on `OTHER` alone, no answer awaited.
    let mut answers = KeptAnswers::default();
    assert!(answers.take_final(&registry, pending.invocation).is_none());
    runner.run_once(&registry);
    assert!(answers.take_final(&registry, pending.invocation).is_none());
    assert_eq!(runner.run_once(&registry), 0, "the replay sleeps");
    assert!(registry.close_track(OTHER));
    for _ in 0..ROUNDS {
        runner.run_once(&registry);
        if answers.take_final(&registry, pending.invocation).is_some() {
            return Ok(());
        }
    }
    Err("the replay waits for ever on a track closed".into())
}

/// The track that paces the next line is opened again, its table still open, while the replay
/// sleeps until a step of the table before: the opening wakes it, and the line after counts from
/// the first step of the table born. Fault posed: no wake at the opening → the replay sleeps until
/// the step of the old start on the table born, far past its line.
#[test]
fn a_replay_asleep_on_a_track_opened_again_counts_from_its_first_step() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut other = Track::open(&registry, OTHER)?;
    for _ in 0..MAIN_AHEAD {
        other.step(&registry);
    }
    let script = script_text(&[&set_line(OTHER, 3, 0), &set_line(OTHER, 5, GAP)]);
    let args = serde_json::json!({ "script": script }).to_string();
    let pending = called_at_once(&registry, &mut interface(), "script.run", &args)?;
    while other.world.value != 3 {
        runner.run_once(&registry);
        main.step(&registry);
        other.step(&registry);
        if other.tick > MAIN_AHEAD + GAP {
            return Err("the first line is not applied".into());
        }
    }
    // Its answer collected, the replay sleeps on `OTHER` alone, no answer awaited.
    let mut answers = KeptAnswers::default();
    assert!(answers.take_final(&registry, pending.invocation).is_none());
    runner.run_once(&registry);
    assert!(answers.take_final(&registry, pending.invocation).is_none());
    assert_eq!(runner.run_once(&registry), 0, "the replay sleeps");
    let mut other = Track::open(&registry, OTHER)?;
    for _ in 0..ROUNDS {
        runner.run_once(&registry);
        other.step(&registry);
        if let Some(envelope) = answers.take_final(&registry, pending.invocation) {
            let report = done_report(&envelope)?;
            assert_eq!(applied_steps(&report)?.last(), Some(&GAP), "{report:?}");
            return Ok(());
        }
    }
    Err("the replay sleeps until the old start on the table born".into())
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
    let line = |value: u64, tick: u64| set_line(TrackId::MAIN, value, tick);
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
    let line = |value: u64, tick: u64| set_line(TrackId::MAIN, value, tick);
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

/// Fixed (test): the steps a lot of the main track planned while the replay waited for the end
/// of a job.
const PLANNED_OUT: u32 = 16;

/// The end of a job comes at once, a lot of the main track out planned far past it, and the line
/// after the end is on another track: the next line of the main track, after it, still falls past
/// the steps that lot planned, for a host that holds the main track (005-commandes-la-porte-unique-
/// et-l-enveloppe.md, « La piste principale attend la ligne de son pas »). Fault posed: the pause
/// counted on the next line alone, of another track → the main start kept, and its line falls on
/// a step the lot out opens without reading the hold.
#[test]
fn the_main_line_after_a_pause_falls_past_the_steps_a_lot_out_planned() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let _other = Track::open(&registry, OTHER)?;
    let job = r#"{"call":"demo.run","args":{},"track":0,"tick":0}"#;
    let end = r#"{"job_end":{"of":2,"at":0}}"#;
    let on_other = set_line(OTHER, 5, GAP);
    let on_main = set_line(TrackId::MAIN, 6, GAP + 1);
    let mut run = replay_of(
        REPLAY_RUN,
        &[job, end, &on_other, &on_main],
        crate::endpoint::Grants::interface(),
    )?
    .holding_main();
    // The job starts, held by its runner; the line of its end waits for it: the pause begins.
    let _ = run.submit_due(&registry, TickIndex(main.tick));
    collect_answers(&registry, &mut run);
    assert!(run.answers_awaited(), "the line of end waits");
    // A lot leaves while nothing is held, then the job ends at once.
    let planned = main.tick + u64::from(PLANNED_OUT);
    assert_eq!(
        registry.plan_steps(TrackId::MAIN, TickIndex(main.tick), PLANNED_OUT),
        None
    );
    for _ in 0..GAP {
        runner.finish(&registry);
        collect_answers(&registry, &mut run);
        if !run.answers_awaited() {
            break;
        }
        main.step(&registry);
    }
    assert!(!run.answers_awaited(), "the end of the job comes");
    assert!(
        run.starts_now(),
        "the turn of the end holds the track first"
    );
    let _ = run.submit_due(&registry, TickIndex(main.tick));
    let hold = run.main_hold(&registry);
    assert!(
        hold.is_some_and(|hold| hold.0 >= planned),
        "{hold:?} before {planned}"
    );
    run.end(&registry);
    Ok(())
}
