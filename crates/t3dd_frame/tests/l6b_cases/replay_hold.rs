//! A track a replay of `script.run` holds plans no step from the step of the line the replay
//! still owes (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md,
//! §3.11, point 379): its lots stop before that step, it waits there for the line, at most
//! `script.hold_max_ms`, and it goes on once the hold rises.

use t3dd_base::test_support::allocations_of;
use t3dd_base::{NS_PER_MS, TickIndex, TrackId};
use t3dd_command::Status;
use t3dd_command::settings::defaults;
use t3dd_command::test_support::hold_for_replay;
use t3dd_frame::commands::FramePauseCommand;

use super::bench::Bench;
use crate::l2_common::{STEP_120, within};

/// Fixed (test): the step the replay of the tests holds the track at.
const HELD_AT: u64 = 5;

/// Fixed (test): the step the replay of the tests holds the track at once it gave the line.
const HELD_NEXT: u64 = 12;

/// Fixed (test): the steps of time played, far past the hold.
const PLAYED: u32 = 20;

/// The main track of a bench, its steps kept awake.
fn main_track(bench: &mut Bench) -> TrackId {
    let track = bench.track("l6b.replay_hold", false);
    assert_eq!(track, TrackId::MAIN, "the first track is the main one");
    track
}

/// Held at a step, the track plays the steps before it and none from it, though more are due;
/// it waits there once, counted; the hold raised, it plays up to the new one; gone, it plays on.
/// Fault posed: the lots read no hold → the track plays every step due.
#[test]
fn a_track_plans_no_step_past_the_hold_of_a_replay() {
    within(|| {
        let mut bench = Bench::new();
        let track = main_track(&mut bench);
        hold_for_replay(bench.registry(), track, Some(TickIndex(HELD_AT)));
        bench.steps_of_time(PLAYED);
        assert_eq!(bench.steps(track), HELD_AT, "no step from the hold");
        assert_eq!(bench.rig.conductor.status().holds.replay_waits, 1);
        hold_for_replay(bench.registry(), track, Some(TickIndex(HELD_NEXT)));
        bench.steps_of_time(PLAYED);
        assert_eq!(bench.steps(track), HELD_NEXT, "up to the hold raised");
        assert_eq!(bench.rig.conductor.status().holds.replay_waits, 2);
        hold_for_replay(bench.registry(), track, None);
        bench.step();
        assert!(
            bench.steps(track) > HELD_NEXT,
            "on, once no replay holds it"
        );
    });
}

/// Fixed (test): the steps of time kept from the bound on each side, against the cycle the wait
/// begins at.
const MARGIN: u64 = 4;

/// Held at a step that never comes, the track waits `script.hold_max_ms` of the time of the
/// bench there, the conductor asleep until then, then plays on though the hold stays. Fault
/// posed: no bound → it waits for ever; the step due read as the deadline → the conductor spins.
#[test]
fn a_track_waits_no_longer_than_script_hold_max_ms() {
    within(|| {
        let mut bench = Bench::new();
        let track = main_track(&mut bench);
        hold_for_replay(bench.registry(), track, Some(TickIndex(HELD_AT)));
        // Up to the hold, then the step of time its wait begins at.
        while bench.steps(track) < HELD_AT {
            bench.step();
        }
        bench.step();
        assert_eq!(bench.steps(track), HELD_AT);
        // Held, the conductor sleeps until the bound or a wake, never spins on the step due.
        let (now, report) = bench.cycle_report();
        assert!(
            report.deadline.is_some_and(|deadline| deadline > now),
            "{report:?} at {now:?}"
        );
        let bound = u64::from(defaults::SCRIPT_HOLD_MAX_MS) * NS_PER_MS;
        let steps_of_bound = bound / STEP_120;
        // A few steps of time before the bound: still held.
        bench.leap(steps_of_bound - MARGIN);
        bench.step();
        assert_eq!(bench.steps(track), HELD_AT, "held within the bound");
        // A few past it: on.
        bench.leap(2 * MARGIN);
        bench.step();
        assert!(bench.steps(track) > HELD_AT, "on past the bound");
    });
}

/// Fixed (test): the steps of time the track stays held while the allocations are counted.
const HELD_STEPS: u32 = 64;

/// While a replay holds it, the track and its conductor allocate nothing, cycle after cycle.
#[test]
fn a_track_held_for_a_replay_allocates_nothing() {
    within(|| {
        let mut bench = Bench::new();
        let track = main_track(&mut bench);
        hold_for_replay(bench.registry(), track, Some(TickIndex(HELD_AT)));
        bench.steps_of_time(PLAYED);
        assert_eq!(bench.steps(track), HELD_AT);
        let counted = allocations_of!(|| {
            for _ in 0..HELD_STEPS {
                bench.step();
            }
        });
        assert_eq!(bench.steps(track), HELD_AT, "held all along");
        assert_eq!(counted, 0, "the conductor allocated while held");
    });
}

/// A lot cut short by a pause gives back the steps it planned and did not play: the first step
/// no lot planned is the step the track plays next, where a replay that starts then starts.
/// Fault posed: the steps of a lot back not given back → the replay would start past the pause,
/// at a step never opened.
#[test]
fn a_lot_cut_short_plans_its_steps_left_no_more() {
    within(|| {
        let mut bench = Bench::new();
        let track = main_track(&mut bench);
        bench.steps_of_time(4);
        let pause = bench.call(track, FramePauseCommand::NAME, "{}");
        assert_eq!(bench.first_answer(pause).status, Status::Done);
        bench.steps_of_time(4);
        assert_eq!(
            bench.registry().planned_next(track),
            bench.steps(track),
            "planned up to the step it plays next"
        );
    });
}

/// A call reaches a track a replay holds: a lot of no step plays it, as for a track paused, and
/// the person never waits for the line of the replay. Fault posed: a track held plans no lot →
/// the call waits up to `script.hold_max_ms`.
#[test]
fn a_call_reaches_a_track_held_for_a_replay() {
    within(|| {
        let mut bench = Bench::new();
        let track = main_track(&mut bench);
        hold_for_replay(bench.registry(), track, Some(TickIndex(HELD_AT)));
        bench.steps_of_time(PLAYED);
        assert_eq!(bench.steps(track), HELD_AT);
        let pause = bench.call(track, FramePauseCommand::NAME, "{}");
        bench.step();
        assert_eq!(bench.first_answer(pause).status, Status::Done);
        assert_eq!(bench.steps(track), HELD_AT, "still held");
    });
}

/// Fixed (test): the steps of time played with no hold, between two holds.
const SETTLE: u32 = 4;

/// A hold past its bound, then gone: a hold at the same step later, as the first turn of the
/// next replay poses, waits its own bound. Fault posed: the wait of the hold before kept → its
/// bound, long passed, lets the lots go whole at once.
#[test]
fn a_hold_at_the_same_step_later_waits_again() {
    within(|| {
        let mut bench = Bench::new();
        let track = main_track(&mut bench);
        hold_for_replay(bench.registry(), track, Some(TickIndex(HELD_AT)));
        bench.steps_of_time(PLAYED);
        let bound = u64::from(defaults::SCRIPT_HOLD_MAX_MS) * NS_PER_MS;
        bench.leap(bound / STEP_120 + MARGIN);
        bench.step();
        assert!(bench.steps(track) > HELD_AT, "on past the bound");
        hold_for_replay(bench.registry(), track, None);
        bench.steps_of_time(SETTLE);
        hold_for_replay(bench.registry(), track, Some(TickIndex(HELD_AT)));
        bench.step();
        let held = bench.steps(track);
        bench.steps_of_time(PLAYED);
        assert_eq!(bench.steps(track), held, "held again");
    });
}

/// A hold past its bound, then raised to a step a lot reaches with steps before it: a hold at
/// the first step later, as the end of a pause poses, waits its own bound. Fault posed: the wait
/// kept through a lot cut at another step → its bound, long passed, lets the lots go whole.
#[test]
fn a_hold_after_a_cut_elsewhere_waits_again() {
    within(|| {
        let mut bench = Bench::new();
        let track = main_track(&mut bench);
        hold_for_replay(bench.registry(), track, Some(TickIndex(HELD_AT)));
        bench.steps_of_time(PLAYED);
        let bound = u64::from(defaults::SCRIPT_HOLD_MAX_MS) * NS_PER_MS;
        bench.leap(bound / STEP_120 + MARGIN);
        bench.step();
        let ahead = bench.steps(track) + u64::from(SETTLE);
        hold_for_replay(bench.registry(), track, Some(TickIndex(ahead)));
        bench.steps_of_time(PLAYED);
        assert_eq!(bench.steps(track), ahead, "held at the hold raised");
        hold_for_replay(bench.registry(), track, Some(TickIndex(HELD_AT)));
        bench.step();
        let held = bench.steps(track);
        bench.steps_of_time(PLAYED);
        assert_eq!(bench.steps(track), held, "held again");
    });
}
