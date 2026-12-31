//! `frame.idle.check`
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` A14.131, `005-scene-immobile-et-latence.md` A14.131, A66.16): the steps of a
//! `frame.step`, each watched as `frame.idle.verify` watches them; the answer says the first step
//! the sleep would have skipped and each system that wrote in such a step, at its first. On a track
//! of a group, the whole group plays the steps, each track watched.

use t3dd_base::TickIndex;
use t3dd_command::Status;
use t3dd_ecs::{ResourceWrite, system};
use t3dd_frame::commands::{
    FrameIdleCheckCommand, FrameResumeCommand, IdleCheckResult, control_codes,
};
use t3dd_frame::settings::FrameCommandSettings;
use t3dd_frame::step::StepSystem;
use t3dd_frame::track::TrackState;

use super::bench::{Bench, assert_failed, result_of};
use super::tally::Tally;
use crate::l2_common::within;

/// Fixed (test): the steps a check plays.
const TICKS: u64 = 16;

/// Fixed (test): the digits written by hand during a check.
const WRITTEN: u64 = 7;

/// Copies the digits of the tally into its order when they differ: it runs on a change only,
/// and writes only when something outside the systems changed the digits, which no system
/// declared.
#[system(module = "tally")]
pub(crate) fn copy_digits(mut tally: ResourceWrite<'_, Tally>) {
    if tally.order != tally.digits {
        tally.order = tally.digits;
    }
}

#[test]
fn a_quiet_track_would_sleep_and_nothing_writes() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track_with("l6b.check.quiet", true, &[]);
        let call = bench.call(
            track,
            FrameIdleCheckCommand::NAME,
            &format!(r#"{{"ticks":{TICKS}}}"#),
        );
        let answer = bench.final_answer(call);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        let result = result_of::<IdleCheckResult>(&answer);
        assert_eq!(result.ticks_played, TICKS);
        assert!(!result.cut_short);
        assert!(result.would_sleep_from.is_some(), "{result:?}");
        assert!(result.writers.is_empty(), "{result:?}");
        assert_eq!(
            bench.state(track),
            TrackState::Paused {
                at: TickIndex(TICKS)
            }
        );
    });
}

#[test]
fn a_check_names_the_system_that_wrote() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track_with("l6b.check.writer", true, &[StepSystem::core(&COPY_DIGITS)]);
        let call = bench.call(
            track,
            FrameIdleCheckCommand::NAME,
            &format!(r#"{{"ticks":{TICKS}}}"#),
        );
        assert_eq!(bench.first_answer(call).status, Status::Pending);
        bench.steps_of_time(4);
        // A change no system declared, which a system copies: the step wrote, which the sleep
        // would have skipped.
        match bench.rig.home_lot(track).world.resource_mut::<Tally>() {
            Ok(mut tally) => tally.digits = WRITTEN,
            Err(error) => panic!("the tally: {error}"),
        }
        let answer = bench.final_answer(call);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        let result = result_of::<IdleCheckResult>(&answer);
        assert_eq!(result.ticks_played, TICKS);
        let Some(from) = result.would_sleep_from else {
            panic!("the track would sleep after a step it wrote nothing in: {result:?}");
        };
        // Once, at its first step that the sleep would have skipped.
        assert_eq!(result.writers.len(), 1, "{result:?}");
        let writer = &result.writers[0];
        assert_eq!(writer.system.as_deref(), Some("tally.copy_digits"));
        assert_eq!(writer.cause, "system");
        assert!(writer.tick >= from, "{result:?}");
    });
}

#[test]
fn a_check_asks_a_pause_and_its_bound() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track_with("l6b.check.refused", false, &[]);
        let call = bench.call(track, FrameIdleCheckCommand::NAME, r#"{"ticks":4}"#);
        let answer = bench.final_answer(call);
        assert_failed(&answer, control_codes::NOT_PAUSED);
        // Past `frame.command.idle_check_max_ticks`, within the range of the argument.
        let over = FrameCommandSettings::default().idle_check_max_ticks + 1;
        let call = bench.call(
            track,
            FrameIdleCheckCommand::NAME,
            &format!(r#"{{"ticks":{over}}}"#),
        );
        let answer = bench.final_answer(call);
        assert_failed(&answer, t3dd_command::codes::INVALID_ARGUMENTS);
    });
}

#[test]
fn a_resume_cuts_a_check_short() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track_with("l6b.check.cut", true, &[]);
        let call = bench.call(track, FrameIdleCheckCommand::NAME, r#"{"ticks":10000}"#);
        assert_eq!(bench.first_answer(call).status, Status::Pending);
        bench.steps_of_time(4);
        let resume = bench.call(track, FrameResumeCommand::NAME, "{}");
        let answer = bench.final_answer(call);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        let result = result_of::<IdleCheckResult>(&answer);
        assert!(result.cut_short, "{result:?}");
        assert!(result.ticks_played < 10_000, "{result:?}");
        assert_eq!(bench.final_answer(resume).status, Status::Done);
    });
}

#[test]
fn a_check_on_a_group_plays_the_group_together() {
    within(|| {
        let mut bench = Bench::new();
        let quiet = bench.track_with("l6b.check.group.quiet", true, &[]);
        let other = bench.track_with("l6b.check.group.other", true, &[]);
        bench.group(&[quiet, other], None);
        let call = bench.call(
            quiet,
            FrameIdleCheckCommand::NAME,
            &format!(r#"{{"ticks":{TICKS}}}"#),
        );
        let answer = bench.final_answer(call);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        let result = result_of::<IdleCheckResult>(&answer);
        assert_eq!(result.track, u32::from(quiet.to_raw()));
        assert_eq!(result.ticks_played, TICKS, "{result:?}");
        assert!(!result.cut_short, "{result:?}");
        assert!(result.would_sleep_from.is_some(), "{result:?}");
        assert!(result.writers.is_empty(), "{result:?}");
        // Both tracks played the steps, and pause again at the same step.
        for track in [quiet, other] {
            assert_eq!(
                bench.state(track),
                TrackState::Paused {
                    at: TickIndex(TICKS)
                },
                "{track:?}"
            );
        }
        // A check on a group that plays is refused, as a step is.
        let resume = bench.call(other, FrameResumeCommand::NAME, "{}");
        assert_eq!(bench.final_answer(resume).status, Status::Done);
        let refused = bench.call(quiet, FrameIdleCheckCommand::NAME, r#"{"ticks":1}"#);
        let answer = bench.final_answer(refused);
        assert_eq!(answer.error_code(), Some(control_codes::NOT_PAUSED));
    });
}

/// A track that leaves its group during a check, then is checked in a new group: the answer says
/// what the new steps found alone. Fault caught: the check of the first group kept on the track,
/// its notes answered by the next one.
#[test]
fn a_check_keeps_nothing_of_the_group_the_track_left() {
    within(|| {
        let mut bench = Bench::new();
        let first = bench.track_with("l6b.check.left.first", true, &[]);
        let second = bench.track_with("l6b.check.left.second", true, &[]);
        let group = bench.group(&[first, second], None);
        let cut = bench.call(first, FrameIdleCheckCommand::NAME, r#"{"ticks":1000}"#);
        assert_eq!(bench.first_answer(cut).status, Status::Pending);
        bench.steps_of_time(8);
        assert!(bench.rig.conductor.dissolve_group(group).is_some());
        assert_failed(
            &bench.final_answer(cut),
            control_codes::CONTROL_GROUP_CHANGED,
        );
        bench.steps_of_time(4);
        let from = bench.steps(first).min(bench.steps(second));
        assert!(from > 4);
        bench.group(&[first, second], None);
        let call = bench.call(
            first,
            FrameIdleCheckCommand::NAME,
            &format!(r#"{{"ticks":{TICKS}}}"#),
        );
        let answer = bench.final_answer(call);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        let found = result_of::<IdleCheckResult>(&answer).would_sleep_from;
        assert!(found.is_some_and(|tick| tick >= from), "{found:?} < {from}");
    });
}
