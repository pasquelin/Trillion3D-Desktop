//! How a control ends when its tracks cannot finish it (`docs/design/frame.md` amendment 17
//! point 155, amendment 19 point 175): a lot that fails ends it `frame.control_lot_failed`, the
//! tracks paused; a control whose tracks all wait for what will not come ends
//! `frame.control_stalled` past `frame.command.hold_stall_ms`; a slow one never stalls.

use t3dd_base::TickIndex;
use t3dd_base::test_support::allocations_of;
use t3dd_command::Status;
use t3dd_frame::clock::{ClockMode, SimSpeed};
use t3dd_frame::commands::{FrameStepCommand, StepResult, control_codes};
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::settings::FrameCommandSettings;
use t3dd_frame::track::TrackState;

use super::bench::{Bench, detail, result_of};
use crate::l2_common::{STEP_120, within};

/// Fixed (test): the steps of time played before a fault.
const WARM: u32 = 4;

/// The steps of time of 1/120 s that `ms` milliseconds last, and one more.
fn steps_of_ms(ms: u64) -> u32 {
    let steps = ms * 1_000_000 / STEP_120 + 1;
    u32::try_from(steps).unwrap_or(u32::MAX)
}

#[test]
fn a_failed_lot_ends_the_control() {
    within(|| {
        // A track alone: its `frame.step` answers the fault.
        let mut bench = Bench::new();
        let (alone, world) = bench.track_breaking("l6b.failed.alone", true);
        let step = bench.call(alone, FrameStepCommand::NAME, r#"{"steps":1000}"#);
        assert_eq!(bench.first_answer(step).status, Status::Pending);
        bench.steps_of_time(WARM);
        Bench::break_next(world);
        let answer = bench.final_answer(step);
        assert_eq!(answer.status, Status::Failed, "{answer:?}");
        assert_eq!(answer.error_code(), Some(control_codes::CONTROL_LOT_FAILED));
        assert!(matches!(bench.state(alone), TrackState::Paused { .. }));
        // Its details, built by node 1: the fault, its step, its code, the step of pause of
        // the track, the steps played.
        let paused_at = match bench.state(alone) {
            TrackState::Paused { at } => at.0.to_string(),
            other => panic!("{other:?}"),
        };
        assert_eq!(detail(&answer, "track"), Some(alone.to_raw().to_string()));
        assert_eq!(detail(&answer, "tick"), Some(paused_at.clone()));
        assert!(detail(&answer, "fault").is_some(), "{answer:?}");
        assert_eq!(detail(&answer, "member_0_paused_at"), Some(paused_at));
        assert!(detail(&answer, "steps_played").is_some(), "{answer:?}");
        // A group: the other track stops at its first step not planned, then the call fails.
        let first = bench.track("l6b.failed.first", true);
        let (second, world) = bench.track_breaking("l6b.failed.second", true);
        bench.group(&[first, second], None);
        let step = bench.call(first, FrameStepCommand::NAME, r#"{"steps":1000}"#);
        assert_eq!(bench.first_answer(step).status, Status::Pending);
        bench.steps_of_time(WARM);
        Bench::break_next(world);
        let answer = bench.final_answer(step);
        assert_eq!(answer.status, Status::Failed, "{answer:?}");
        assert_eq!(answer.error_code(), Some(control_codes::CONTROL_LOT_FAILED));
        for track in [first, second] {
            assert!(
                matches!(bench.state(track), TrackState::Paused { .. }),
                "{:?}",
                bench.state(track)
            );
        }
        // The step of pause of each track of the group, at its rank.
        for (rank, track) in [first, second].into_iter().enumerate() {
            let TrackState::Paused { at } = bench.state(track) else {
                panic!("{track:?} paused");
            };
            assert_eq!(
                detail(&answer, &format!("member_{rank}_track")),
                Some(track.to_raw().to_string())
            );
            assert_eq!(
                detail(&answer, &format!("member_{rank}_paused_at")),
                Some(at.0.to_string())
            );
        }
        assert_eq!(detail(&answer, "track"), Some(second.to_raw().to_string()));
        assert!(detail(&answer, "fault").is_some(), "{answer:?}");
        assert!(detail(&answer, "steps_played").is_some(), "{answer:?}");
    });
}

/// Fixed (test): the steps of time that bring a fault of a group to the end of its call.
const STEPS_TO_FAIL: u32 = 24;

#[test]
fn a_failed_control_allocates_nothing_on_the_conductor() {
    within(|| {
        // The conductor posts the facts of a failure, never a text: its thread allocates
        // nothing from the fault to the end posted; node 1 builds the error on a worker, in the
        // lot without a step (`frame.md` amendment 69 point 14 (c)).
        let mut bench = Bench::new();
        let first = bench.track("l6b.failed_quiet.first", true);
        let (second, world) = bench.track_breaking("l6b.failed_quiet.second", true);
        bench.group(&[first, second], None);
        let step = bench.call(first, FrameStepCommand::NAME, r#"{"steps":1000}"#);
        assert_eq!(bench.first_answer(step).status, Status::Pending);
        bench.steps_of_time(WARM);
        Bench::break_next(world);
        let counted = allocations_of!(|| bench.steps_of_time(STEPS_TO_FAIL));
        assert_eq!(
            counted, 0,
            "the conductor allocated from the fault to the end posted"
        );
        // The fault came, and the hold ended, within the steps counted.
        for track in [first, second] {
            assert!(
                matches!(bench.state(track), TrackState::Paused { .. }),
                "{:?}",
                bench.state(track)
            );
        }
        let answer = bench.final_answer(step);
        assert_eq!(answer.error_code(), Some(control_codes::CONTROL_LOT_FAILED));
        assert!(
            detail(&answer, "member_1_paused_at").is_some(),
            "{answer:?}"
        );
    });
}

#[test]
fn a_stalled_control_ends() {
    within(|| {
        // Under an external source that is not there, a track plays no step: the steps of the
        // group never come.
        let settings = FrameSettings {
            clock_mode: ClockMode::External,
            ..FrameSettings::default()
        };
        let mut bench = Bench::with(2, &settings);
        let stall = FrameCommandSettings::default().hold_stall_ms;
        // A track alone: its steps never come either.
        let alone = bench.track("l6b.stalled.alone", true);
        bench.steps_of_time(WARM);
        let step = bench.call(alone, FrameStepCommand::NAME, r#"{"steps":2}"#);
        // From the call to the end posted, past the delay of a stall: nothing allocated on the
        // conductor's thread.
        let counted = allocations_of!(|| bench.steps_of_time(steps_of_ms(stall) * 2));
        assert_eq!(
            counted, 0,
            "the conductor allocated for the stall of a track alone"
        );
        let answer = bench.final_answer(step);
        assert_eq!(answer.status, Status::Failed, "{answer:?}");
        assert_eq!(answer.error_code(), Some(control_codes::CONTROL_STALLED));
        assert_eq!(bench.state(alone), TrackState::Paused { at: TickIndex(0) });
        // What it waited for: a beat of a source that is not there; no step played.
        assert_eq!(detail(&answer, "member_0_waited"), Some("beat".to_owned()));
        assert_eq!(detail(&answer, "steps_played"), Some("0".to_owned()));
        // A group.
        let first = bench.track("l6b.stalled.first", true);
        let second = bench.track("l6b.stalled.second", true);
        bench.group(&[first, second], None);
        bench.steps_of_time(WARM);
        let step = bench.call(first, FrameStepCommand::NAME, r#"{"steps":2}"#);
        let counted = allocations_of!(|| bench.steps_of_time(steps_of_ms(stall) * 2));
        assert_eq!(
            counted, 0,
            "the conductor allocated for the stall of a group"
        );
        let answer = bench.final_answer(step);
        assert_eq!(answer.status, Status::Failed, "{answer:?}");
        assert_eq!(answer.error_code(), Some(control_codes::CONTROL_STALLED));
        for track in [first, second] {
            assert_eq!(bench.state(track), TrackState::Paused { at: TickIndex(0) });
        }
        for rank in 0..2 {
            assert_eq!(
                detail(&answer, &format!("member_{rank}_paused_at")),
                Some("0".to_owned())
            );
            assert!(
                detail(&answer, &format!("member_{rank}_waited")).is_some(),
                "{answer:?}"
            );
        }
        assert_eq!(detail(&answer, "stall_after_ms"), Some(stall.to_string()));
    });
}

#[test]
fn a_slow_control_does_not_stall() {
    within(|| {
        // A thousand times slower: a step each 8.3 s of real time, longer than the delay of a
        // stall; a wait for the hour never stalls.
        let Some(slow) = SimSpeed::new(0.001) else {
            panic!("a speed of 0.001 is valid");
        };
        let mut settings = FrameSettings::default();
        settings.track_clock.time_scale = slow;
        let mut bench = Bench::with(2, &settings);
        let alone = bench.track("l6b.slow.alone", true);
        let first = bench.track("l6b.slow.first", true);
        let second = bench.track("l6b.slow.second", true);
        bench.group(&[first, second], None);
        // The steps of a track alone and of a group, played together.
        let alone_step = bench.call(alone, FrameStepCommand::NAME, r#"{"steps":2}"#);
        let step = bench.call(first, FrameStepCommand::NAME, r#"{"steps":2}"#);
        // Two steps at 8.3 s each, and the delay of a stall twice over.
        let stall = FrameCommandSettings::default().hold_stall_ms;
        let answer = bench.final_answer_within(step, steps_of_ms(20_000 + 2 * stall));
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        assert_eq!(result_of::<StepResult>(&answer).steps_played, 2);
        let answer = bench.final_answer_within(alone_step, steps_of_ms(2 * stall));
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        assert_eq!(result_of::<StepResult>(&answer).steps_played, 2);
        for track in [alone, first, second] {
            assert_eq!(bench.state(track), TrackState::Paused { at: TickIndex(2) });
        }
    });
}
