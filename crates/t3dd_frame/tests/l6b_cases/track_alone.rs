//! The control of a track alone (`docs/design/frame.md` amendment 14 points 121 to 127,
//! amendment 17 points 149 to 156): `frame.pause` cuts the lot at the step of its boundary and
//! answers at once; `frame.step` holds its answer, plays its steps at the time of the track and
//! answers from node 1 of a lot without a step once the track is paused again; a pause or a
//! resume stops it, its answer saying so; a second control is refused while one holds; a step
//! that plays no command reads nothing of the cell.

use t3dd_base::test_support::allocations_of;
use t3dd_base::{TickIndex, TrackId};
use t3dd_command::Status;
use t3dd_frame::commands::{
    FramePauseCommand, FrameResumeCommand, FrameStepCommand, ResumeResult, StepResult,
    control_codes,
};
use t3dd_frame::settings::FrameCommandSettings;
use t3dd_frame::track::TrackState;

use super::bench::{Bench, assert_failed, detail, paused_at, result_of};
use crate::l2_common::within;

/// Fixed (test): the steps of time two tracks play before the pause.
const PLAYED: u32 = 12;

#[test]
fn asleep_track_pauses_where_awake_would() {
    within(|| {
        let mut bench = Bench::new();
        // Born together at the same rate: one kept awake, one of no system, which falls asleep.
        let awake = bench.track("l6b.where.awake", false);
        let asleep = bench.track_with("l6b.where.asleep", false, &[]);
        bench.steps_of_time(PLAYED);
        assert!(
            matches!(bench.state(asleep), TrackState::Asleep { .. }),
            "{:?}",
            bench.state(asleep)
        );
        // Called at the same step of time: the call wakes the track asleep, which pauses at
        // the step the track awake pauses at.
        let first = bench.call(awake, FramePauseCommand::NAME, "{}");
        let second = bench.call(asleep, FramePauseCommand::NAME, "{}");
        let at_awake = paused_at(&bench.final_answer(first));
        let at_asleep = paused_at(&bench.final_answer(second));
        assert_eq!(at_asleep, at_awake);
        assert_eq!(
            bench.state(asleep),
            TrackState::Paused {
                at: TickIndex(at_awake)
            }
        );
    });
}

#[test]
fn status_says_the_hold_of_a_step() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.status.step", true);
        bench.step();
        let free = bench.describe(track);
        assert_eq!(free.hold, "none");
        assert_eq!((free.hold_until, free.held_answers), (None, 0));
        let step = bench.call(track, FrameStepCommand::NAME, r#"{"steps":1000}"#);
        assert_eq!(bench.first_answer(step).status, Status::Pending);
        bench.step();
        let held = bench.describe(track);
        assert_eq!(held.hold, "stepping", "{held:?}");
        assert_eq!((held.hold_until, held.held_answers), (Some(1000), 1));
        assert_eq!(held.aligned, None, "a track alone");
        let pause = bench.call(track, FramePauseCommand::NAME, "{}");
        assert_eq!(bench.final_answer(step).status, Status::Done);
        assert_eq!(bench.final_answer(pause).status, Status::Done);
        bench.step();
        assert_eq!(bench.describe(track).hold, "none");
    });
}

#[test]
fn pause_cuts_the_lot_at_its_step() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.pause", false);
        for _ in 0..4 {
            bench.step();
        }
        let pause = bench.call(track, FramePauseCommand::NAME, "{}");
        let answer = bench.first_answer(pause);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        let at = paused_at(&answer);
        // Paused at the step of the boundary that played the call: it played up to the one
        // before, and never opened it.
        assert_eq!(bench.state(track), TrackState::Paused { at: TickIndex(at) });
        assert_eq!(bench.steps(track), at);
        for _ in 0..8 {
            bench.step();
        }
        assert_eq!(bench.steps(track), at, "a paused track plays no step");
        // Paused already: nothing changes, the step said.
        let again = bench.call(track, FramePauseCommand::NAME, "{}");
        let answer = bench.first_answer(again);
        assert_eq!(answer.status, Status::Unchanged, "{answer:?}");
        assert_eq!(paused_at(&answer), at);
    });
}

#[test]
fn resume_plays_again_from_the_pause() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.resume", true);
        let resume = bench.call(track, FrameResumeCommand::NAME, "{}");
        let answer = bench.first_answer(resume);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        assert_eq!(result_of::<ResumeResult>(&answer).resumed_at, 0);
        for _ in 0..4 {
            bench.step();
        }
        assert_eq!(bench.state(track), TrackState::Awake);
        assert!(bench.steps(track) > 0, "the track plays again");
        // A track that plays: nothing changes.
        let again = bench.call(track, FrameResumeCommand::NAME, "{}");
        assert_eq!(bench.first_answer(again).status, Status::Unchanged);
    });
}

#[test]
fn step_answers_after_its_steps() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.step", true);
        let step = bench.call(track, FrameStepCommand::NAME, r#"{"steps":3}"#);
        let first = bench.first_answer(step);
        assert_eq!(first.status, Status::Pending, "{first:?}");
        let answer = bench.final_answer(step);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        assert_eq!(
            result_of::<StepResult>(&answer),
            StepResult {
                steps_played: 3,
                last_tick: Some(2),
                cut_short: false,
                ..StepResult::default()
            }
        );
        assert_eq!(bench.state(track), TrackState::Paused { at: TickIndex(3) });
        assert_eq!(bench.steps(track), 3);
        for _ in 0..8 {
            bench.step();
        }
        assert_eq!(bench.steps(track), 3, "paused again after its steps");
    });
}

#[test]
fn pause_ends_a_step_short() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.step_paused", true);
        let step = bench.call(track, FrameStepCommand::NAME, r#"{"steps":1000}"#);
        assert_eq!(bench.first_answer(step).status, Status::Pending);
        for _ in 0..4 {
            bench.step();
        }
        let pause = bench.call(track, FramePauseCommand::NAME, "{}");
        let paused = bench.first_answer(pause);
        assert_eq!(paused.status, Status::Done, "{paused:?}");
        let at = paused_at(&paused);
        let answer = bench.final_answer(step);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        assert_eq!(
            result_of::<StepResult>(&answer),
            StepResult {
                steps_played: at,
                last_tick: at.checked_sub(1),
                cut_short: true,
                ..StepResult::default()
            }
        );
        assert_eq!(bench.state(track), TrackState::Paused { at: TickIndex(at) });
    });
}

#[test]
fn resume_ends_a_step_short() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.step_resumed", true);
        let step = bench.call(track, FrameStepCommand::NAME, r#"{"steps":1000}"#);
        assert_eq!(bench.first_answer(step).status, Status::Pending);
        for _ in 0..4 {
            bench.step();
        }
        let resume = bench.call(track, FrameResumeCommand::NAME, "{}");
        assert_eq!(bench.first_answer(resume).status, Status::Done);
        let answer = bench.final_answer(step);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        let ended = result_of::<StepResult>(&answer);
        assert!(ended.cut_short, "{ended:?}");
        assert!(ended.steps_played < 1000, "{ended:?}");
        let before = bench.steps(track);
        for _ in 0..4 {
            bench.step();
        }
        assert_eq!(bench.state(track), TrackState::Awake);
        assert!(bench.steps(track) > before, "the track plays on");
    });
}

#[test]
fn second_control_is_refused_while_one_holds() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.second", true);
        let step = bench.call(track, FrameStepCommand::NAME, r#"{"steps":1000}"#);
        assert_eq!(bench.first_answer(step).status, Status::Pending);
        bench.step();
        let second = bench.call(track, FrameStepCommand::NAME, r#"{"steps":1}"#);
        let refused = bench.first_answer(second);
        assert_failed(&refused, control_codes::CONTROL_IN_PROGRESS);
        // Stopped by a pause, the first answers once.
        let pause = bench.call(track, FramePauseCommand::NAME, "{}");
        assert_eq!(bench.first_answer(pause).status, Status::Done);
        assert_eq!(bench.final_answer(step).status, Status::Done);
    });
}

/// A second call of control at the boundary that already applied an order is refused
/// `frame.control_in_progress`, the hold `order_at_boundary` said: one order per boundary.
#[test]
fn a_second_order_at_one_boundary_is_refused() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.order_at_boundary", false);
        bench.steps_of_time(PLAYED);
        // Both queued before the next boundary: they are applied at the same one.
        let first = bench.call(track, FramePauseCommand::NAME, "{}");
        let second = bench.call(track, FramePauseCommand::NAME, "{}");
        let paused = bench.first_answer(first);
        assert_eq!(paused.status, Status::Done, "{paused:?}");
        let refused = bench.final_answer(second);
        assert_failed(&refused, control_codes::CONTROL_IN_PROGRESS);
        assert_eq!(
            detail(&refused, "hold").as_deref(),
            Some("order_at_boundary"),
            "{refused:?}"
        );
        assert!(detail(&refused, "retry_after_ms").is_some(), "{refused:?}");
        assert_eq!(
            bench.state(track),
            TrackState::Paused {
                at: TickIndex(paused_at(&paused))
            }
        );
    });
}

#[test]
fn step_on_a_track_that_plays_is_refused() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.not_paused", false);
        let step = bench.call(track, FrameStepCommand::NAME, r#"{"steps":1}"#);
        let refused = bench.first_answer(step);
        assert_failed(&refused, control_codes::NOT_PAUSED);
        // Past `frame.command.step_max`: refused at the boundary, before anything else, the
        // field said.
        let most = FrameCommandSettings::default().step_max + 1;
        let many = bench.call(
            track,
            FrameStepCommand::NAME,
            &format!(r#"{{"steps":{most}}}"#),
        );
        let refused = bench.first_answer(many);
        assert_eq!(
            refused.error_code(),
            Some(t3dd_command::codes::INVALID_ARGUMENTS),
            "{refused:?}"
        );
        assert_eq!(bench.state(track), TrackState::Awake);
    });
}

/// Fixed (test): the steps played before the steps counted, so that every reserve is made.
const WARM_STEPS: u32 = 32;

/// Fixed (test): the steps counted without a call (`frame-L6b`: a thousand).
const QUIET_STEPS: u32 = 1000;

#[test]
fn control_costs_nothing_without_a_call() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.quiet", false);
        for _ in 0..WARM_STEPS {
            bench.step();
        }
        let before = bench.rig.home_lot(track).control.reads();
        let steps = bench.steps(track);
        let counted = allocations_of!(|| {
            for _ in 0..QUIET_STEPS {
                bench.step();
            }
        });
        let after = bench.rig.home_lot(track).control.reads();
        assert!(bench.steps(track) >= steps + u64::from(QUIET_STEPS) / 2);
        // Node 1 never tested the order nor read the ends; the conductor never read the cell of
        // a lot that ran its steps out.
        assert_eq!(after, before, "the cell read without a call");
        assert_eq!(counted, 0, "the conductor allocated without a call");
    });
}

#[test]
fn status_says_what_keeps_a_track_awake_and_the_values_asked() {
    within(|| {
        let mut bench = Bench::new();
        let kept = bench.track("l6b.alone.kept_awake", false);
        let free = bench.track_with("l6b.alone.free", false, &[]);
        bench.steps_of_time(PLAYED);
        // The system of the bench runs at each step: it keeps its track awake, said by name
        // (`frame.md` amendment 14 point 137 (a)).
        let said = bench.describe(kept);
        assert_eq!(said.awake_system_count, 1, "{said:?}");
        assert_eq!(said.awake_systems.len(), 1, "{said:?}");
        assert!(
            said.awake_systems
                .first()
                .is_some_and(|name| name.ends_with("awake")),
            "{said:?}"
        );
        // A track of no system has nothing that keeps it awake.
        let alone = bench.describe(free);
        assert_eq!(alone.awake_system_count, 0, "{alone:?}");
        assert!(alone.awake_systems.is_empty(), "{alone:?}");
        // Nothing asked: every value that may be `auto` is the rule `auto`, beside the values in
        // effect (point 137 (b)).
        assert_eq!(said.asked.max_ticks_per_job_asked, None);
        assert_eq!(said.asked.max_backlog_ticks_asked, None);
        assert_eq!(said.asked.max_pending_ticks_asked, None);
        assert!(said.counts.max_ticks_per_job > 0, "{said:?}");
    });
}

/// Fixed (test): the steps of time a replay of a few lines is given.
const REPLAY_STEPS: u32 = 64;

/// The script of `lines`, each a call of the main track: its name, its arguments, its step.
fn script_of(lines: &[(&str, &str, u64)]) -> String {
    let mut script = String::from(
        r#"{"format":"t3dd.script.v1","api_level":0,"catalog":"","modules":[],"seed":"000000000000002a","next":0}"#,
    );
    for (name, args, tick) in lines {
        script.push_str(&format!(
            "\n{{\"call\":\"{name}\",\"args\":{args},\"track\":0,\"tick\":{tick}}}"
        ));
    }
    script
}

/// A replay goes on after a pause, whatever paused the track without opening the step after it: a
/// `frame.pause` played by a pass without a step, or the last step of a `frame.step`. Each line
/// after a pause is recorded one step later, as after a pause that cut the step it opened. Fault
/// posed: the pause not said to the registry → the line that follows waits for ever.
#[test]
fn a_replay_goes_on_after_a_pause_that_opened_no_step() {
    within(|| {
        for lines in [
            [("frame.pause", "{}", 0), ("frame.resume", "{}", 1)],
            [
                ("frame.step", r#"{"steps":3}"#, 0),
                ("frame.resume", "{}", 4),
            ],
        ] {
            let mut bench = Bench::new();
            // Paused from its birth: the passes that play its calls open no step.
            let track = bench.track("l6b.replay", true);
            assert_eq!(track, TrackId::MAIN);
            let script = script_of(&lines);
            let run = bench.replay(&script, REPLAY_STEPS);
            assert!(run.is_done(), "{lines:?}: {:?}", run.results());
            assert!(run.stopped().is_none(), "{lines:?}: {:?}", run.stopped());
            bench.step();
            assert_eq!(bench.state(track), TrackState::Awake, "{lines:?}");
        }
    });
}

/// The line after a resume is played at its recorded step, the track paused by the last step of a
/// `frame.step`: the step the resume lets play goes before it. Fault posed: the line given with
/// the resume, the track standing paused → played a step early, the pause at step 3.
#[test]
fn a_replay_keeps_the_step_of_the_line_after_a_resume() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.replay", true);
        let script = script_of(&[
            ("frame.step", r#"{"steps":3}"#, 0),
            ("frame.resume", "{}", 3),
            ("frame.pause", "{}", 4),
        ]);
        let run = bench.replay(&script, REPLAY_STEPS);
        assert!(
            run.is_done() && run.stopped().is_none(),
            "{:?}",
            run.results()
        );
        bench.step();
        assert_eq!(bench.state(track), TrackState::Paused { at: TickIndex(4) });
    });
}
