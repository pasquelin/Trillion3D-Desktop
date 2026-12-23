//! The control of a group of tracks (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 17 points 151 to 155,
//! amendment 19 points 174 and 177): the handlers hold the answers, the conductor judges each
//! order against the hold of the group and answers once; the tracks stop at one common step,
//! play their steps together, pass the check of the group in a lot of service of its first
//! track, and are realigned before they play when they were paused at different steps.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use t3dd_base::{TickIndex, TrackId};
use t3dd_command::{Envelope, InvocationId, Status};
use t3dd_ecs::{AuthorityCheck, World};
use t3dd_frame::clock::{ClockMode, StepMode};
use t3dd_frame::commands::{
    FrameIdleCheckCommand, FramePauseCommand, FrameResumeCommand, FrameStepCommand, HoldWord,
    LOOP_HELD_PLACES, MemberStep, PauseResult, ResumeResult, StepResult, TRACK_STEPPED,
    control_codes,
};
use t3dd_frame::conductor::{FrameSettings, LotKind};
use t3dd_frame::service::{GROUP_CHECK_NODE, ServiceTemplate, ServiceVariant};
use t3dd_frame::step::{BoundarySettingsReader, StepVariant};
use t3dd_frame::track::{FrameError, GroupCheck, TrackState};

use super::bench::{
    Bench, PAUSER, REPLAY_STEPS, Service, ServiceGate, assert_failed, detail, paused_at, result_of,
    script_of,
};
use super::holder::{GATE, holds};
use super::tally::{TALLY_READER, read_boundary, spent};
use crate::l2_common::{service_lots, wait_for, within, within_alone};
use t3dd_base::test_support::Lift;

/// Fixed (test): the steps of time played before a call, so that the tracks have played some.
const WARM: u32 = 4;

/// What a check of the tests saw, and whether it lets the group resume.
#[derive(Default)]
struct Seen {
    calls: AtomicUsize,
    worlds: AtomicUsize,
}

/// A check of the tests: counts its calls and the worlds it was given, and lets the group
/// resume when `pass` says so.
struct Counted {
    seen: Arc<Seen>,
    pass: bool,
}

impl GroupCheck for Counted {
    fn may_resume(&self, worlds: &[&World]) -> Result<(), FrameError> {
        self.seen.calls.fetch_add(1, Ordering::Relaxed);
        self.seen.worlds.store(worlds.len(), Ordering::Relaxed);
        if self.pass {
            Ok(())
        } else {
            Err(t3dd_base::EngineError::new(
                t3dd_frame::track::codes::GROUP_INVALID,
                t3dd_base::message!("the worlds of the pair differ"),
            ))
        }
    }
}

/// A pair `first`, `second`, both paused or both playing, without a check.
fn pair(bench: &mut Bench, name: &str, paused: bool) -> (TrackId, TrackId) {
    let first = bench.track(&format!("{name}.first"), paused);
    let second = bench.track(&format!("{name}.second"), paused);
    bench.group(&[first, second], None);
    (first, second)
}

/// A pair, both paused at step 0, whose check `pass` says whether it may resume: the first
/// track of the group has node S0 in its graph of service.
fn checked_pair(bench: &mut Bench, name: &str, pass: bool) -> (TrackId, TrackId, Arc<Seen>) {
    // The track added first is the main one: the checked track comes second, first of its group.
    let other = bench.track(&format!("{name}.other"), true);
    let first = bench.track_served(&format!("{name}.first"), true, Service::Checked);
    let seen = Arc::new(Seen::default());
    let check = Counted {
        seen: Arc::clone(&seen),
        pass,
    };
    bench.group(&[first, other], Some(Box::new(check)));
    (first, other, seen)
}

/// The members a pause of a group answered.
fn members(answer: &Envelope) -> Vec<MemberStep> {
    result_of::<PauseResult>(answer).members
}

/// `track` and its step, as an answer says them.
fn member(track: TrackId, tick: u64) -> MemberStep {
    MemberStep {
        track: u32::from(track.to_raw()),
        tick,
    }
}

#[test]
fn group_pause_stops_at_common_step() {
    within(|| {
        let mut bench = Bench::new();
        let (first, second) = pair(&mut bench, "l6b.group_pause", false);
        bench.steps_of_time(WARM);
        let pause = bench.call(first, FramePauseCommand::NAME, "{}");
        // Held: only the conductor sees the group.
        assert_eq!(bench.first_answer(pause).status, Status::Pending);
        let answer = bench.final_answer(pause);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        let at = paused_at(&answer);
        let result = result_of::<PauseResult>(&answer);
        assert!(result.aligned, "{result:?}");
        assert_eq!(result.members, [member(first, at), member(second, at)]);
        for track in [first, second] {
            assert_eq!(bench.state(track), TrackState::Paused { at: TickIndex(at) });
            assert_eq!(bench.steps(track), at, "each played up to the common step");
        }
        // Paused already: nothing changes.
        let again = bench.call(second, FramePauseCommand::NAME, "{}");
        let answer = bench.final_answer(again);
        assert_eq!(answer.status, Status::Unchanged, "{answer:?}");
        assert_eq!(paused_at(&answer), at);
        // A resume plays both again, from the same step.
        let resume = bench.call(second, FrameResumeCommand::NAME, "{}");
        let answer = bench.final_answer(resume);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        assert_eq!(result_of::<ResumeResult>(&answer).resumed_at, at);
        bench.steps_of_time(WARM);
        for track in [first, second] {
            assert_eq!(bench.state(track), TrackState::Awake);
            assert!(bench.steps(track) > at, "the group plays again");
        }
    });
}

/// A pause of a group while a track of it, at a fixed or a variable step, is out in a lot of
/// service at the common step: that track pauses there and the pause is answered; the lot failed,
/// the pause fails as at a lot of steps failed. Fault caught: that track awake at the step it stops
/// at, never paused, the pause never answered.
#[test]
fn a_group_pauses_a_track_out_in_its_service_at_the_common_step() {
    within(|| {
        for (step_mode, fails) in [
            (StepMode::Fixed, false),
            (StepMode::Variable, false),
            (StepMode::Fixed, true),
        ] {
            let mut bench = Bench::new();
            let first = bench.track("l6b.served.first", false);
            let second = bench.track_served("l6b.served.second", false, Service::Held);
            bench.group(&[first, second], None);
            bench.steps_of_time(WARM);
            let now = bench.rig.conductor.time();
            let sim = bench.rig.sim_mut(second);
            sim.clock.set_step_mode(step_mode, now);
            let gate = Arc::clone(&bench.gate);
            let lift = service_out(&mut bench, &gate, second);
            let out = bench.steps(second);
            if fails {
                // The other track ahead: the one out fails before the common step.
                wait_for("the other track ahead", || {
                    bench.cycle();
                    bench.leap(1);
                    bench.steps(first) > out + u64::from(WARM)
                });
            }
            let pause = bench.call(first, FramePauseCommand::NAME, "{}");
            // Read by the lot as it is let go.
            gate.fails.store(fails, Ordering::Release);
            let answer = answer_past_service(&mut bench, (pause, second), lift);
            if fails {
                assert_failed(&answer, control_codes::CONTROL_LOT_FAILED);
                continue;
            }
            assert_eq!(answer.status, Status::Done, "{step_mode:?}: {answer:?}");
            let at = paused_at(&answer);
            assert!(at >= out);
            for track in [first, second] {
                assert_eq!(bench.state(track), TrackState::Paused { at: TickIndex(at) });
            }
        }
    });
}

/// A lot of service of `track`, whose graph of service is `Service::Held`, out until the lift
/// given back falls.
fn service_out<'a>(bench: &mut Bench, gate: &'a ServiceGate, track: TrackId) -> Lift<'a> {
    let lift = Lift::holding(&gate.held);
    bench.rig.ask_service(track);
    let served = service_lots(&bench.rig, track);
    wait_for("the lot of service out", || {
        bench.cycle();
        service_lots(&bench.rig, track) > served
    });
    lift
}

/// Cycles with the lot of service of `out` still out until the first answer to `call`, then the
/// lot let go: the final answer.
fn answer_past_service(
    bench: &mut Bench,
    (call, out): (InvocationId, TrackId),
    lift: Lift<'_>,
) -> Box<Envelope> {
    wait_for("the order judged", || {
        bench.cycle();
        bench.leap(1);
        bench.answered(call)
    });
    assert!(bench.rig.conductor.in_flight_of(out), "still out");
    drop(lift);
    bench.final_answer(call)
}

/// A pause of a group while a track of it, asleep, is out in a lot of service: woken at once, the
/// steps it slept counted in the common step, it pauses there with the other. Fault caught: the
/// common step taken without its slept steps, or the track left asleep: never paused there, the
/// pause never answered.
#[test]
fn a_group_pauses_a_track_asleep_out_in_its_service() {
    within(|| {
        let mut bench = Bench::new();
        let first = bench.track("l6b.slept.first", false);
        let (second, _) = bench.track_of("l6b.slept.second", false, Service::Held, &[]);
        bench.group(&[first, second], None);
        bench.steps_of_time(WARM);
        assert!(matches!(bench.state(second), TrackState::Asleep { .. }));
        let gate = Arc::clone(&bench.gate);
        let lift = service_out(&mut bench, &gate, second);
        let pause = bench.call(first, FramePauseCommand::NAME, "{}");
        let answer = answer_past_service(&mut bench, (pause, second), lift);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        let at = TickIndex(paused_at(&answer));
        for track in [first, second] {
            assert_eq!(bench.state(track), TrackState::Paused { at });
        }
    });
}

/// A resume of a group paused at two steps while the track behind is out in a lot of service: it
/// plays up to the step of the other, then both play. Fault caught: that track left paused behind,
/// the resume never answered.
#[test]
fn a_group_realigns_a_track_out_in_its_service() {
    within(|| {
        let mut bench = Bench::new();
        let first = bench.track("l6b.behind.first", false);
        let second = bench.track_served("l6b.behind.second", true, Service::Held);
        bench.steps_of_time(WARM);
        let pause = bench.call(first, FramePauseCommand::NAME, "{}");
        let ahead = paused_at(&bench.final_answer(pause));
        assert!(ahead > 0);
        bench.group(&[first, second], None);
        let gate = Arc::clone(&bench.gate);
        let lift = service_out(&mut bench, &gate, second);
        let resume = bench.call(first, FrameResumeCommand::NAME, "{}");
        let answer = answer_past_service(&mut bench, (resume, second), lift);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        assert_eq!(result_of::<ResumeResult>(&answer).resumed_at, ahead);
        bench.steps_of_time(WARM);
        for track in [first, second] {
            assert_eq!(bench.state(track), TrackState::Awake);
        }
    });
}

/// A track of a group paused by a lot of service that failed, no control holding the group: a
/// pause called after it fails, as after a lot of steps that failed. Fault caught: the fault
/// forgotten, the track played again up to the common step.
#[test]
fn a_pause_after_a_failed_lot_of_service_of_the_group_fails() {
    within(|| {
        let mut bench = Bench::new();
        let first = bench.track("l6b.fault.first", false);
        let second = bench.track_served("l6b.fault.second", false, Service::Failing);
        bench.group(&[first, second], None);
        bench.steps_of_time(WARM);
        bench.rig.ask_service(second);
        bench.steps_of_time(WARM);
        let stopped = bench.state(second);
        assert!(matches!(stopped, TrackState::Paused { .. }));
        let pause = bench.call(first, FramePauseCommand::NAME, "{}");
        assert_failed(
            &bench.final_answer(pause),
            control_codes::CONTROL_LOT_FAILED,
        );
        assert_eq!(bench.state(second), stopped, "it stays at its fault");
    });
}

/// A lot of service of a track alone fails while it plays the steps of a `frame.step`: paused by
/// that fault, the track ends its steps and the call says the fault, as at a lot of steps failed.
/// Fault caught: the steps kept on a track paused, the call never answered.
#[test]
fn a_failed_lot_of_service_ends_the_steps_of_a_track_alone() {
    within(|| {
        let mut bench = Bench::new();
        let alone = bench.track_served("l6b.served.alone", true, Service::Failing);
        let step = bench.call(alone, FrameStepCommand::NAME, r#"{"steps":1000}"#);
        assert_eq!(bench.first_answer(step).status, Status::Pending);
        bench.steps_of_time(WARM);
        bench.rig.ask_service(alone);
        let answer = bench.final_answer(step);
        assert_failed(&answer, control_codes::CONTROL_LOT_FAILED);
        assert!(matches!(bench.state(alone), TrackState::Paused { .. }));
    });
}

/// A lot of service of a track of a group fails while the group plays the steps of a
/// `frame.step`: both tracks pause and the call says the fault, whichever track received it.
/// Fault caught: the other track playing on to the last step, the call never answered.
#[test]
fn a_failed_lot_of_service_ends_the_steps_of_a_group() {
    within(|| {
        for on_the_failing in [false, true] {
            let mut bench = Bench::new();
            let first = bench.track("l6b.step_fault.first", true);
            let second = bench.track_served("l6b.step_fault.second", true, Service::Failing);
            bench.group(&[first, second], None);
            let called = if on_the_failing { second } else { first };
            let step = bench.call(called, FrameStepCommand::NAME, r#"{"steps":1000}"#);
            assert_eq!(bench.first_answer(step).status, Status::Pending);
            bench.steps_of_time(WARM);
            bench.rig.ask_service(second);
            let answer = bench.final_answer(step);
            assert_failed(&answer, control_codes::CONTROL_LOT_FAILED);
            assert_both_stopped(&mut bench, [first, second], step);
        }
    });
}

/// `tracks` are paused, and `call`, answered, is not answered again.
fn assert_both_stopped(bench: &mut Bench, tracks: [TrackId; 2], call: InvocationId) {
    bench.steps_of_time(WARM);
    for track in tracks {
        let state = bench.state(track);
        assert!(matches!(state, TrackState::Paused { .. }), "{state:?}");
    }
    assert!(!bench.answered(call), "answered once");
}

/// Fixed (test): the steps of time an answer that needs no step of its track takes at most: the
/// lot of service that gives it back leaves one step after the refusal.
const SOON: u32 = 3;

/// The scheduler refuses the graph of steps of a new mode of authority while the steps of a
/// `frame.step` play: the track pauses, and the call says the refusal at once, though no lot of
/// steps can leave. On a track alone, and on a group, whichever track received the call. Fault
/// caught: the call left without an answer, its slot of steps empty.
#[test]
fn a_graph_of_steps_refused_ends_the_steps_of_a_control() {
    within(|| {
        for (grouped, on_the_refused) in [(false, true), (true, true), (true, false)] {
            let mut bench = Bench::new();
            let other = bench.track("l6b.unplaced.other", true);
            let refused = bench.track_served("l6b.unplaced.track", true, Service::Unplaced);
            if grouped {
                bench.group(&[other, refused], None);
            }
            let called = if on_the_refused { refused } else { other };
            let step = bench.call(called, FrameStepCommand::NAME, r#"{"steps":1000}"#);
            assert_eq!(bench.first_answer(step).status, Status::Pending);
            bench.steps_of_time(WARM);
            bench.refuse_steps(refused);
            let answer = bench.final_answer_within(step, SOON);
            assert_failed(&answer, control_codes::CONTROL_LOT_FAILED);
            let inbox = t3dd_tasks::graph_codes::INBOX_TOO_SMALL;
            assert_eq!(detail(&answer, "fault").as_deref(), Some(inbox.as_str()));
            assert!(
                bench.rig.conductor.status().events.step_graphs_refused > 0,
                "refused by the scheduler"
            );
            assert_both_stopped(&mut bench, [other, refused], step);
        }
    });
}

/// Node 1 fails right after a call left its order: the call is answered, and the order is not kept
/// for a later lot. On a track alone and on a group. Fault caught: the order left in the cell, its
/// call without an answer and the next one refused `frame.control_in_progress`.
#[test]
fn an_order_of_a_boundary_that_fails_is_answered() {
    within(|| {
        for grouped in [false, true] {
            let mut bench = Bench::new();
            // The main track, out in its service: it would take the list of returns of the other.
            let main = bench.track_served("l6b.broken.main", true, Service::Held);
            let track = bench.track("l6b.broken.track", true);
            if grouped {
                bench.group(&[main, track], None);
            }
            bench.steps_of_time(WARM);
            let gate = Arc::clone(&bench.gate);
            let lift = service_out(&mut bench, &gate, main);
            let home = |bench: &mut Bench| {
                bench.cycle();
                !bench.rig.conductor.in_flight_of(track)
            };
            wait_for("the track home", || home(&mut bench));
            bench.break_boundary(track);
            // A pause of a group holds its answer; that of a track alone answers at once, its step
            // holds one.
            let (name, args) = if grouped {
                (FramePauseCommand::NAME, "{}")
            } else {
                (FrameStepCommand::NAME, r#"{"steps":2}"#)
            };
            let call = bench.call(track, name, args);
            wait_for("node 1 failed", || {
                let failed = bench.rig.conductor.status().stage_failed;
                home(&mut bench) && failed.first().is_some_and(|steps| *steps > 0)
            });
            bench.mend_boundary(track);
            drop(lift);
            let answer = bench.final_answer(call);
            if grouped {
                assert_eq!(answer.status, Status::Unchanged, "{answer:?}");
            } else {
                assert_failed(&answer, control_codes::CONTROL_LOT_FAILED);
            }
            let next = bench.call(track, FrameStepCommand::NAME, r#"{"steps":2}"#);
            let answer = bench.final_answer(next);
            assert_eq!(answer.status, Status::Done, "{answer:?}");
            assert_eq!(result_of::<StepResult>(&answer).steps_played, 2);
        }
    });
}

/// Once the scheduler refused the graph of steps of a track, the calls sent after it are answered,
/// its slot of steps still empty: one that asks to play says the refusal, a pause finds the track
/// paused. On a track alone, and on a group, whichever track received the call. Fault caught: the
/// call left in the queue until a graph is installed, which never comes; or the other track of the
/// group played on until the next refusal.
#[test]
fn a_call_after_a_graph_of_steps_refused_says_the_refusal() {
    within(|| {
        for (grouped, on_the_refused) in [(false, true), (true, true), (true, false)] {
            let mut bench = Bench::new();
            let other = bench.track("l6b.after_refusal.other", true);
            let refused = bench.track_served("l6b.after_refusal.track", true, Service::Unplaced);
            if grouped {
                bench.group(&[other, refused], None);
            }
            bench.refuse_steps(refused);
            bench.steps_of_time(WARM);
            let called = if on_the_refused { refused } else { other };
            for (name, args) in [
                (FrameStepCommand::NAME, r#"{"steps":2}"#),
                (FrameResumeCommand::NAME, "{}"),
                (FrameIdleCheckCommand::NAME, r#"{"ticks":2}"#),
            ] {
                let played = bench.steps(other);
                let call = bench.call(called, name, args);
                let answer = bench.final_answer_within(call, SOON);
                assert_failed(&answer, control_codes::CONTROL_LOT_FAILED);
                if grouped {
                    assert_eq!(
                        bench.steps(other),
                        played,
                        "{name}: the other plays nothing"
                    );
                }
                let inbox = t3dd_tasks::graph_codes::INBOX_TOO_SMALL;
                assert_eq!(detail(&answer, "fault").as_deref(), Some(inbox.as_str()));
                let said = format!("{:?}", answer.error);
                assert!(said.contains("refused the graph of steps"), "{said}");
                assert_both_stopped(&mut bench, [other, refused], call);
            }
            let pause = bench.call(called, FramePauseCommand::NAME, "{}");
            let answer = bench.final_answer_within(pause, SOON);
            assert_eq!(answer.status, Status::Unchanged, "{answer:?}");
        }
    });
}

/// A good graph that comes after a refusal is installed, and the track plays again at a resume.
/// Fault caught: the refusal said of a track whose graph is in place, or its slot left empty.
#[test]
fn a_good_graph_after_a_refusal_lets_the_track_play_again() {
    within(|| {
        let mut bench = Bench::new();
        let _main = bench.track("l6b.good_graph.main", true);
        let track = bench.track_served("l6b.good_graph.track", false, Service::Unplaced);
        bench.steps_of_time(WARM);
        bench.refuse_steps(track);
        let stopped = bench.steps(track);
        assert!(matches!(bench.state(track), TrackState::Paused { .. }));
        assert_eq!(bench.describe(track).due, "graph");
        // The graph before frees the storage only when the scheduler frees its body: until then
        // the world waits for the mode, and the graphs given back are brought again.
        let mut back = bench.change_mode(track);
        wait_for("the good graph bound", || {
            let Some(graphs) = back.take() else {
                return true;
            };
            back = bench.hand_graphs(track, graphs);
            false
        });
        bench.steps_of_time(1);
        assert_ne!(bench.describe(track).due, "graph");
        assert_eq!(bench.steps(track), stopped, "paused until a resume");
        let resume = bench.call(track, FrameResumeCommand::NAME, "{}");
        assert_eq!(bench.final_answer(resume).status, Status::Done);
        bench.steps_of_time(WARM);
        assert!(bench.steps(track) > stopped);
    });
}

/// The mode of authority of a track waits, its world held bound, while the steps of a `frame.step`
/// play: the state says what the track waits for, and a pause or a resume ends the steps at once,
/// but a pause of a group, whose track behind never reaches the common step; that pause, and the
/// steps left alone, end stalled, saying the graph. Fault caught: the call without an answer as
/// long as the mode waits, and no call heard meanwhile.
#[test]
fn steps_that_wait_for_a_mode_of_authority_can_be_left() {
    within(|| {
        for grouped in [false, true] {
            for leave in [
                Some(FramePauseCommand::NAME),
                Some(FrameResumeCommand::NAME),
                None,
            ] {
                let mut bench = Bench::new();
                let other = bench.track("l6b.mode_waits.other", true);
                let track = bench.track_served("l6b.mode_waits.track", true, Service::Plain);
                if grouped {
                    bench.group(&[other, track], None);
                }
                let step = bench.call(track, FrameStepCommand::NAME, r#"{"steps":40}"#);
                assert_eq!(bench.first_answer(step).status, Status::Pending);
                bench.steps_of_time(WARM);
                let _held = match bench.rig.home_lot(track).world.storage_binding() {
                    Ok(binding) => binding,
                    Err(error) => panic!("a binding of the storage: {error}"),
                };
                assert!(bench.change_mode(track).is_some(), "the mode waits");
                bench.steps_of_time(WARM);
                let said = bench.describe(track);
                assert_eq!(said.due, "graph");
                assert_ne!(said.hold, HoldWord::Free.as_str());
                let Some(leave) = leave else {
                    let answer = bench.final_answer_within(step, PAST_A_STALL);
                    assert_failed(&answer, control_codes::CONTROL_STALLED);
                    let rank = usize::from(grouped);
                    assert_eq!(
                        detail(&answer, &format!("member_{rank}_waited")).as_deref(),
                        Some("graph")
                    );
                    assert_both_stopped(&mut bench, [track, track], step);
                    continue;
                };
                let call = bench.call(track, leave, "{}");
                if grouped && leave == FramePauseCommand::NAME {
                    // The track behind cannot reach the common step: the pause says so past the
                    // delay of a stall, and the steps it stopped too.
                    for waits in [call, step] {
                        let answer = bench.final_answer_within(waits, PAST_A_STALL);
                        assert_failed(&answer, control_codes::CONTROL_STALLED);
                        assert_both_stopped(&mut bench, [other, track], waits);
                    }
                    continue;
                }
                let answer = bench.final_answer_within(call, SOON);
                assert_eq!(answer.status, Status::Done, "{leave}: {answer:?}");
                let ended = result_of::<StepResult>(&bench.final_answer_within(step, SOON));
                assert!(ended.cut_short, "{ended:?}");
                let paused = matches!(bench.state(track), TrackState::Paused { .. });
                assert_eq!(paused, leave == FramePauseCommand::NAME);
            }
        }
    });
}

/// A pause of a track asleep whose mode of authority waits: woken first, the steps it slept counted,
/// as before a lot of no step. Fault caught: the track paused at the step it fell asleep at.
#[test]
fn a_track_asleep_that_waits_for_a_mode_pauses_past_its_sleep() {
    within(|| {
        let mut bench = Bench::new();
        let awake = bench.track("l6b.mode_asleep.awake", false);
        let (asleep, _) = bench.track_of("l6b.mode_asleep.asleep", false, Service::Plain, &[]);
        bench.steps_of_time(WARM);
        assert!(matches!(bench.state(asleep), TrackState::Asleep { .. }));
        let _held = match bench.rig.home_lot(asleep).world.storage_binding() {
            Ok(binding) => binding,
            Err(error) => panic!("a binding of the storage: {error}"),
        };
        assert!(bench.change_mode(asleep).is_some(), "the mode waits");
        bench.steps_of_time(WARM);
        let played = bench.steps(awake);
        let pause = bench.call(asleep, FramePauseCommand::NAME, "{}");
        let at = paused_at(&bench.final_answer_within(pause, SOON));
        assert!(at >= played, "{at} < {played}");
    });
}

/// One track of a group, or both, wait for a mode of authority, one at the common step, the other
/// behind: each takes lots of service without end, which play no step, and the pause ends stalled
/// all the same, calls sent meanwhile included. Fault caught: the delay started again at each lot
/// of service of the track paused, or at each call it plays.
#[test]
fn a_group_whose_tracks_both_wait_for_a_mode_stalls() {
    within(|| {
        for (both, polled) in [(true, false), (true, true), (false, true)] {
            let mut bench = Bench::new();
            let ahead = bench.track_served("l6b.both_wait.ahead", false, Service::Plain);
            let behind = bench.track_served("l6b.both_wait.behind", false, Service::Plain);
            bench.group(&[ahead, behind], None);
            bench.steps_of_time(WARM);
            let held = [Some(behind), both.then_some(ahead)].map(|track| {
                let track = track?;
                let binding = match bench.rig.home_lot(track).world.storage_binding() {
                    Ok(binding) => binding,
                    Err(error) => panic!("a binding of the storage: {error}"),
                };
                assert!(bench.change_mode(track).is_some(), "the mode waits");
                Some(binding)
            });
            bench.steps_of_time(WARM);
            assert!(bench.steps(ahead) > bench.steps(behind), "one is behind");
            let pause = bench.call(ahead, FramePauseCommand::NAME, "{}");
            let mut answer = None;
            for step in 0..PAST_A_STALL {
                if polled && step % POLL == 0 {
                    let _asked = bench.call(ahead, FramePauseCommand::NAME, "{}");
                }
                answer = bench.final_answer_at_step(pause);
                if answer.is_some() {
                    break;
                }
            }
            let Some(answer) = answer else {
                panic!("the pause never ends, both {both}, polled {polled}");
            };
            assert_failed(&answer, control_codes::CONTROL_STALLED);
            let waited = |rank: usize| detail(&answer, &format!("member_{rank}_waited"));
            assert_eq!(waited(0).as_deref(), Some("paused"));
            assert_eq!(waited(1).as_deref(), Some("graph"));
            drop(held);
        }
    });
}

/// A track that waits for a beat of a source that is not there is out in a lot of service, which
/// plays no step: its steps end stalled all the same, the lot still out, on a track alone and on a
/// group. Fault caught: the delay started again by each lot of service, never reached on a track
/// served more often than the delay.
#[test]
fn a_lot_of_service_out_does_not_put_off_a_stall() {
    within(|| {
        for grouped in [false, true] {
            let settings = FrameSettings {
                clock_mode: ClockMode::External,
                ..FrameSettings::default()
            };
            let mut bench = Bench::with(2, &settings);
            let gate = Arc::clone(&bench.gate);
            let other = bench.track("l6b.served_stall.other", true);
            let track = bench.track_served("l6b.served_stall.track", true, Service::Held);
            if grouped {
                bench.group(&[other, track], None);
            }
            let step = bench.call(track, FrameStepCommand::NAME, r#"{"steps":2}"#);
            assert_eq!(bench.first_answer(step).status, Status::Pending);
            let lift = service_out(&mut bench, &gate, track);
            for _ in 0..PAST_A_STALL {
                bench.cycle();
                bench.leap(1);
            }
            assert!(bench.rig.conductor.in_flight_of(track), "still out");
            assert!(matches!(bench.state(track), TrackState::Paused { .. }));
            drop(lift);
            let answer = bench.final_answer(step);
            assert_failed(&answer, control_codes::CONTROL_STALLED);
            let waited = detail(&answer, &format!("member_{}_waited", usize::from(grouped)));
            assert_eq!(waited.as_deref(), Some("beat"));
        }
    });
}

/// Fixed (test): the steps of time between two calls of a person who asks again.
const POLL: u32 = 60;

/// Every lot of service of a track whose slot of steps is empty fails before node S6: the steps in
/// progress and each call sent after are answered all the same, by the head of the lots that
/// follow, on a track alone and on a group. Fault caught: the answers left to a node no lot
/// reaches.
#[test]
fn lots_of_service_that_all_fail_still_answer() {
    within(|| {
        for grouped in [false, true] {
            let mut bench = Bench::new();
            let other = bench.track("l6b.all_fail.other", true);
            let track = bench.track_served("l6b.all_fail.track", true, Service::Breaking);
            if grouped {
                bench.group(&[other, track], None);
            }
            let step = bench.call(track, FrameStepCommand::NAME, r#"{"steps":1000}"#);
            assert_eq!(bench.first_answer(step).status, Status::Pending);
            let _held = match bench.rig.home_lot(track).world.storage_binding() {
                Ok(binding) => binding,
                Err(error) => panic!("a binding of the storage: {error}"),
            };
            assert!(bench.change_mode(track).is_some(), "the mode waits");
            bench.gate.breaks.store(true, Ordering::Release);
            let ended = bench.final_answer_within(step, PAST_A_STALL);
            assert_failed(&ended, control_codes::CONTROL_LOT_FAILED);
            for (name, args) in [
                (FrameStepCommand::NAME, r#"{"steps":2}"#),
                (FrameResumeCommand::NAME, "{}"),
                (FrameIdleCheckCommand::NAME, r#"{"ticks":2}"#),
            ] {
                let call = bench.call(track, name, args);
                let answer = bench.final_answer_within(call, PAST_A_STALL);
                assert_failed(&answer, control_codes::CONTROL_LOT_FAILED);
                assert!(!bench.answered(call), "answered once");
            }
            let pause = bench.call(track, FramePauseCommand::NAME, "{}");
            let answer = bench.final_answer_within(pause, PAST_A_STALL);
            assert_eq!(answer.status, Status::Unchanged, "{answer:?}");
            let read = bench.call(track, "tally.total.get", "{}");
            let answer = bench.final_answer_within(read, PAST_A_STALL);
            assert_eq!(answer.status, Status::Done, "{answer:?}");
        }
    });
}

/// The reads a boundary leaves, its budget spent, while the slot of steps is empty: the next lot of
/// service plays them, each answered. Fault caught: the reads left without a lot that plays them.
#[test]
fn reads_left_while_a_mode_waits_are_played() {
    within(|| {
        let mut bench = Bench::new();
        bench.reader = BoundarySettingsReader {
            read: |world, rate| {
                let (budget, limits) = read_boundary(world, rate);
                (spent(budget), limits)
            },
            ..TALLY_READER
        };
        let track = bench.track_served("l6b.reads_left.track", false, Service::Plain);
        bench.steps_of_time(WARM);
        let _held = match bench.rig.home_lot(track).world.storage_binding() {
            Ok(binding) => binding,
            Err(error) => panic!("a binding of the storage: {error}"),
        };
        assert!(bench.change_mode(track).is_some(), "the mode waits");
        let reads = [(); 4].map(|()| bench.call(track, "tally.total.get", "{}"));
        for read in reads {
            let answer = bench.final_answer(read);
            assert_eq!(answer.status, Status::Done, "{answer:?}");
        }
    });
}

/// A resume played by the lot of service that brings a new graph, after a refusal: judged on that
/// graph, once it is in place, or refused in its turn. Faults caught: the resume refused for the
/// graph before; the resume answered done before the new graph is refused.
#[test]
fn a_resume_is_judged_on_the_graph_that_comes_with_it() {
    within(|| {
        for good in [true, false] {
            let mut bench = Bench::new();
            let _main = bench.track("l6b.same_lot.main", true);
            let track = bench.track_served("l6b.same_lot.track", false, Service::Unplaced);
            bench.steps_of_time(WARM);
            bench.refuse_steps(track);
            bench.steps_of_time(WARM);
            let stopped = bench.steps(track);
            let resume = bench.call(track, FrameResumeCommand::NAME, "{}");
            if !good {
                bench.refuse_bound_steps(track);
                let answer = bench.final_answer(resume);
                assert_failed(&answer, control_codes::CONTROL_LOT_FAILED);
                continue;
            }
            let mut back = bench.change_mode(track);
            wait_for("the good graph bound", || {
                let Some(graphs) = back.take() else {
                    return true;
                };
                back = bench.hand_graphs(track, graphs);
                false
            });
            let answer = bench.final_answer(resume);
            assert_eq!(answer.status, Status::Done, "{answer:?}");
            assert_eq!(result_of::<ResumeResult>(&answer).resumed_at, stopped);
            bench.steps_of_time(WARM);
            assert!(bench.steps(track) > stopped);
        }
    });
}

/// A resume played by the lot of service that brings a new graph whose mode the world cannot take
/// yet (a binding of its storage held): the graphs come back, and the resume waits for them. Judged
/// on the graph once it is in place, or refused in its turn. Fault caught: the resume answered done
/// on the return of a lot that installed no graph, then the graph refused (issue #23).
#[test]
fn a_resume_waits_for_the_graph_its_world_could_not_take_yet() {
    within(|| {
        for good in [true, false] {
            let mut bench = Bench::new();
            let _main = bench.track("l6b.mode_waits.main", true);
            let track = bench.track_served("l6b.mode_waits.track", false, Service::Unplaced);
            bench.steps_of_time(WARM);
            bench.refuse_steps(track);
            bench.steps_of_time(WARM);
            let stopped = bench.steps(track);
            let resume = bench.call(track, FrameResumeCommand::NAME, "{}");
            let held = match bench.rig.home_lot(track).world.storage_binding() {
                Ok(binding) => binding,
                Err(error) => panic!("a binding of the storage: {error}"),
            };
            let waiting = bench.change_mode(track);
            assert!(waiting.is_some(), "the mode waits");
            drop(held);
            // Every end due given back: a resume answered on the lot that waited comes now.
            bench.steps_of_time(WARM);
            assert!(
                !bench.answered_for_good(resume),
                "the resume waits for its graph"
            );
            if !good {
                bench.refuse_bound_steps(track);
                let answer = bench.final_answer(resume);
                assert_failed(&answer, control_codes::CONTROL_LOT_FAILED);
                continue;
            }
            let mut back = waiting;
            wait_for("the good graph bound", || {
                let Some(graphs) = back.take() else {
                    return true;
                };
                back = bench.hand_graphs(track, graphs);
                false
            });
            let answer = bench.final_answer(resume);
            assert_eq!(answer.status, Status::Done, "{answer:?}");
            assert_eq!(result_of::<ResumeResult>(&answer).resumed_at, stopped);
            bench.steps_of_time(WARM);
            assert!(bench.steps(track) > stopped);
        }
    });
}

/// A graph of steps bound to the world and refused for good by the scheduler does not hold the
/// world: the graph of another mode of authority takes its place, and the track plays at a resume.
/// Fault caught: the graph refused kept bound, the world refusing every mode after it.
#[test]
fn another_mode_takes_the_place_of_a_graph_refused_for_good() {
    within(|| {
        let mut bench = Bench::new();
        let _main = bench.track("l6b.other_mode.main", true);
        let track = bench.track_served("l6b.other_mode.track", false, Service::Plain);
        bench.steps_of_time(WARM);
        bench.refuse_bound_steps(track);
        bench.steps_of_time(WARM);
        let stopped = bench.steps(track);
        assert_eq!(bench.describe(track).due, "graph");
        assert!(matches!(bench.state(track), TrackState::Paused { .. }));
        let mut back = bench.change_mode_to(track, AuthorityCheck::Off, StepVariant::default());
        wait_for("the graph of the other mode bound", || {
            let Some(graphs) = back.take() else {
                return true;
            };
            back = bench.hand_graphs(track, graphs);
            false
        });
        let resume = bench.call(track, FrameResumeCommand::NAME, "{}");
        assert_eq!(bench.final_answer(resume).status, Status::Done);
        bench.steps_of_time(WARM);
        assert!(bench.steps(track) > stopped);
    });
}

/// The lot of service that brings the graph of another mode after a refusal fails before it takes
/// the place of the graph refused, and no other graph comes: the refusal is still known, and a
/// resume says it. Fault caught: the graph refused lost with the lot, the resume answered done on
/// a track without a graph of steps.
#[test]
fn a_refusal_is_kept_past_a_lot_of_service_that_fails() {
    within(|| {
        let mut bench = Bench::new();
        let _main = bench.track("l6b.kept_refusal.main", true);
        let track = bench.track_served("l6b.kept_refusal.track", false, Service::Breaking);
        bench.steps_of_time(WARM);
        bench.refuse_bound_steps(track);
        bench.steps_of_time(WARM);
        bench.gate.breaks.store(true, Ordering::Release);
        let back = bench.change_mode_to(track, AuthorityCheck::Off, StepVariant::default());
        assert!(back.is_some(), "the lot failed before it bound the graph");
        bench.gate.breaks.store(false, Ordering::Release);
        assert_resume_says_the_refusal(&mut bench, track);
    });
}

/// The lot of service that brings the graph of another mode after a refusal does not leave, the
/// scheduler refusing it, and no other graph comes: the refusal is still known, and a resume says
/// it. Fault caught: the graph refused left in the lot, let go by the next one, the resume answered
/// done on a track without a graph of steps.
#[test]
fn a_refusal_is_kept_past_a_lot_of_service_that_does_not_leave() {
    within(|| {
        let mut bench = Bench::new();
        let _main = bench.track("l6b.not_left.main", true);
        let track = bench.track_served("l6b.not_left.track", false, Service::Plain);
        bench.steps_of_time(WARM);
        bench.refuse_bound_steps(track);
        bench.steps_of_time(WARM);
        // The graph of service of the track out of its slot: each launch of its lot of service is
        // refused, by construction.
        let Some(slot) = bench
            .rig
            .conductor
            .track_slots(track)
            .map(|slots| slots.service)
        else {
            panic!("the slots of the track");
        };
        let Ok(Some(service)) = bench.rig.scheduler.clear_graph(slot) else {
            panic!("the graph of service taken out");
        };
        let refused =
            |bench: &Bench| bench.rig.conductor.status().run_refused[LotKind::Service.rank()];
        let before = refused(&bench);
        let back = bench.change_mode_to(track, AuthorityCheck::Off, StepVariant::default());
        assert!(back.is_some(), "the graph came back with the lot refused");
        assert!(refused(&bench) > before, "the lot did not leave");
        assert!(bench.rig.scheduler.install_graph(slot, service).is_ok());
        assert_resume_says_the_refusal(&mut bench, track);
    });
}

/// A resume of `track`, whose graph of steps the scheduler refused, says the refusal, its slot of
/// steps still empty.
fn assert_resume_says_the_refusal(bench: &mut Bench, track: TrackId) {
    let resume = bench.call(track, FrameResumeCommand::NAME, "{}");
    let answer = bench.final_answer_within(resume, PAST_A_STALL);
    assert_failed(&answer, control_codes::CONTROL_LOT_FAILED);
    let said = format!("{:?}", answer.error);
    assert!(said.contains("refused the graph of steps"), "{said}");
    assert_eq!(bench.describe(track).due, "graph");
}

/// Fixed (test): the steps of time past `frame.command.hold_stall_ms` at its default, 5 s at 120
/// steps a second.
const PAST_A_STALL: u32 = 700;

/// A group realigned while the track behind is out in a lot of no step, which plays a call: that
/// track plays up to the step of the other, and the resume is answered. Alone: it raises `GATE`.
/// Fault caught: the track left paused behind, the resume never answered.
#[test]
fn a_group_realigns_a_track_out_in_a_lot_of_no_step() {
    within_alone(|| {
        let mut bench = Bench::new();
        let ahead = bench.track("l6b.no_step.ahead", false);
        let behind = bench.track("l6b.no_step.behind", true);
        bench.steps_of_time(WARM);
        let pause = bench.call(ahead, FramePauseCommand::NAME, "{}");
        let at = paused_at(&bench.final_answer(pause));
        assert!(at > 0);
        bench.group(&[ahead, behind], None);
        let gate = Lift::holding(&GATE);
        let held = bench.call(behind, holds::GateCommand::NAME, "{}");
        wait_for("the lot of the track behind out", || {
            bench.cycle();
            bench.rig.conductor.track_lot(behind).is_none()
        });
        let resume = bench.call(ahead, FrameResumeCommand::NAME, "{}");
        wait_for("the resume judged", || {
            bench.cycle();
            bench.describe(ahead).hold == HoldWord::GroupStopping.as_str()
        });
        drop(gate);
        let answer = bench.final_answer(resume);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        assert_eq!(result_of::<ResumeResult>(&answer).resumed_at, at);
        assert_eq!(bench.final_answer(held).status, Status::Done);
    });
}

/// A track that leaves its group during the steps of a `frame.step`, then resumed alone, plays on
/// past the last step asked. Fault caught: the stop of the group kept on the track, which pauses
/// there by itself.
#[test]
fn a_track_that_left_its_group_keeps_no_stop() {
    within(|| {
        let mut bench = Bench::new();
        let (first, second) = pair(&mut bench, "l6b.no_stop", true);
        let step = bench.call(first, FrameStepCommand::NAME, r#"{"steps":12}"#);
        assert_eq!(bench.first_answer(step).status, Status::Pending);
        let group = bench.rig.conductor.tracks().get(first);
        let group = group
            .and_then(t3dd_frame::track::SimTrack::group)
            .unwrap_or_else(|| panic!("the pair is a group"));
        assert!(bench.rig.conductor.dissolve_group(group).is_some());
        assert_failed(
            &bench.final_answer(step),
            control_codes::CONTROL_GROUP_CHANGED,
        );
        bench.steps_of_time(WARM);
        for track in [first, second] {
            assert!(bench.steps(track) < 12, "stopped before the last step");
            let resume = bench.call(track, FrameResumeCommand::NAME, "{}");
            assert_eq!(bench.final_answer(resume).status, Status::Done);
        }
        bench.steps_of_time(24);
        for track in [first, second] {
            assert_eq!(bench.state(track), TrackState::Awake);
            assert!(bench.steps(track) > 12);
        }
    });
}

/// A track that enters a group while it plays alone the steps of a `frame.step`: they end there,
/// cut short, the track paused; a pause of the group is then answered. Fault caught: the track
/// paused at its own last step, before the common step of the group, neither call answered.
#[test]
fn a_group_formed_ends_the_steps_of_a_track_alone() {
    within(|| {
        let mut bench = Bench::new();
        let first = bench.track("l6b.entering.first", false);
        let second = bench.track("l6b.entering.second", true);
        bench.steps_of_time(4 * WARM);
        let step = bench.call(second, FrameStepCommand::NAME, r#"{"steps":6}"#);
        assert_eq!(bench.first_answer(step).status, Status::Pending);
        bench.group(&[first, second], None);
        let pause = bench.call(first, FramePauseCommand::NAME, "{}");
        let paused = bench.final_answer(pause);
        let ended = result_of::<StepResult>(&bench.final_answer(step));
        assert!(ended.cut_short && ended.steps_played < 6, "{ended:?}");
        assert_eq!(paused.status, Status::Done, "{paused:?}");
        let at = TickIndex(paused_at(&paused));
        assert!(at.0 > 6);
        for track in [first, second] {
            assert_eq!(bench.state(track), TrackState::Paused { at });
        }
    });
}

/// A pause that stops a realigned group once the last step asked is planned: the answer of the
/// `frame.step` says every step played, not cut short, and where the group was realigned from.
/// Fault caught: `cut_short` said for steps all played, `realigned_from` forgotten.
#[test]
fn a_pause_at_the_last_step_of_a_group_cuts_nothing() {
    within(|| {
        let mut bench = Bench::new();
        let behind = bench.track("l6b.last_step.behind", true);
        let ahead = bench.track("l6b.last_step.ahead", false);
        bench.steps_of_time(WARM);
        let pause = bench.call(ahead, FramePauseCommand::NAME, "{}");
        let at = paused_at(&bench.final_answer(pause));
        bench.group(&[behind, ahead], None);
        let step = bench.call(behind, FrameStepCommand::NAME, r#"{"steps":2}"#);
        wait_for("the steps begun", || {
            bench.cycle();
            let begun = bench.describe(ahead).hold == HoldWord::GroupStepping.as_str();
            if !begun {
                bench.leap(1);
            }
            begun
        });
        // The last step due, both tracks home: one plans it, the pause cuts the lot of the other.
        bench.step();
        bench.leap(4);
        let pause = bench.call(ahead, FramePauseCommand::NAME, "{}");
        assert_eq!(paused_at(&bench.final_answer(pause)), at + 2);
        let ended = result_of::<StepResult>(&bench.final_answer(step));
        assert_eq!((ended.steps_played, ended.cut_short), (2, false));
        assert_eq!(
            ended.realigned_from,
            [member(behind, 0), member(ahead, at)],
            "{ended:?}"
        );
    });
}

#[test]
fn group_step_plays_its_steps_together() {
    within(|| {
        let mut bench = Bench::new();
        let (first, second) = pair(&mut bench, "l6b.group_step", true);
        let step = bench.call(second, FrameStepCommand::NAME, r#"{"steps":3}"#);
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
        for track in [first, second] {
            assert_eq!(bench.state(track), TrackState::Paused { at: TickIndex(3) });
            assert_eq!(bench.steps(track), 3);
        }
        // A step on a group that plays is refused.
        let resume = bench.call(first, FrameResumeCommand::NAME, "{}");
        assert_eq!(bench.final_answer(resume).status, Status::Done);
        let refused = bench.call(first, FrameStepCommand::NAME, r#"{"steps":1}"#);
        let answer = bench.final_answer(refused);
        assert_eq!(answer.error_code(), Some(control_codes::NOT_PAUSED));
    });
}

#[test]
fn crossed_controls_on_a_group_answer_once_each() {
    within(|| {
        let mut bench = Bench::new();
        let (first, second) = pair(&mut bench, "l6b.crossed", false);
        bench.steps_of_time(WARM);
        // Two pauses at once, one on each track: the second joins the first, the same step.
        let one = bench.call(first, FramePauseCommand::NAME, "{}");
        let two = bench.call(second, FramePauseCommand::NAME, "{}");
        let one = bench.final_answer(one);
        let two = bench.final_answer(two);
        assert_eq!(paused_at(&one), paused_at(&two), "{one:?} {two:?}");
        assert_eq!((one.status, two.status), (Status::Done, Status::Done));
        let at = paused_at(&one);
        // A pause during the steps of a `frame.step`: both answer, the steps cut short, the group
        // paused at one step.
        let step = bench.call(first, FrameStepCommand::NAME, r#"{"steps":1000}"#);
        assert_eq!(bench.first_answer(step).status, Status::Pending);
        bench.steps_of_time(WARM);
        let pause = bench.call(second, FramePauseCommand::NAME, "{}");
        let paused = bench.final_answer(pause);
        let stepped = bench.final_answer(step);
        assert_eq!(paused.status, Status::Done, "{paused:?}");
        assert_eq!(stepped.status, Status::Done, "{stepped:?}");
        let stop = paused_at(&paused);
        let ended = result_of::<StepResult>(&stepped);
        assert!(ended.cut_short, "{ended:?}");
        assert_eq!(ended.steps_played, stop - at);
        for track in [first, second] {
            assert_eq!(
                bench.state(track),
                TrackState::Paused {
                    at: TickIndex(stop)
                }
            );
        }
        // Each answered once.
        bench.steps_of_time(WARM);
        assert!(!bench.answered(pause) && !bench.answered(step));
    });
}

#[test]
fn pause_during_the_check_of_a_group_wins() {
    within(|| {
        // The pause must reach the conductor while the check is under way: from a lot that left
        // before the resume was judged and comes back after it. The order of two returns of one
        // cycle is the workers': the pair is tried again until it comes so, each try answering
        // each call once, whatever the order.
        let mut superseded = false;
        for attempt in 0..ATTEMPTS {
            let mut bench = Bench::with_workers(1);
            let name = format!("l6b.superseded.{attempt}");
            let (first, other, seen) = checked_pair(&mut bench, &name, true);
            let resume = bench.call(other, FrameResumeCommand::NAME, "{}");
            let pause = bench.call(first, FramePauseCommand::NAME, "{}");
            let resumed = bench.final_answer(resume);
            let paused = bench.final_answer(pause);
            // Paused already, either way: the pause changes nothing.
            assert_eq!(paused.status, Status::Unchanged, "{paused:?}");
            // Once at most: a pause that came before the check left wins at once, and the
            // check never runs.
            assert!(
                seen.calls.load(Ordering::Relaxed) <= 1,
                "the check ran once at most"
            );
            if resumed.status == Status::Done {
                // The pause came first: the resume followed it, checked.
                continue;
            }
            assert_eq!(
                resumed.error_code(),
                Some(control_codes::CONTROL_SUPERSEDED),
                "{resumed:?}"
            );
            // The pause that superseded it, named.
            assert_eq!(
                detail(&resumed, "superseded_by"),
                Some(pause.to_string()),
                "{resumed:?}"
            );
            for track in [first, other] {
                assert_eq!(bench.state(track), TrackState::Paused { at: TickIndex(0) });
            }
            superseded = true;
            break;
        }
        assert!(
            superseded,
            "no pause came during the check in {ATTEMPTS} tries"
        );
    });
}

/// A pause noted while the hold of a group checks, before the check left, wins at once: driven
/// cycle by cycle, the lot of the other track, which carries the pause, is held out at its
/// boundary (`GATE`) while the lot of the first track brings the resume and the group enters its
/// check, which waits for every track home; the pause comes home only then, and the check, whose
/// verdict it would set aside, never runs (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 69 point 20 (a)).
#[test]
fn a_pause_noted_before_the_check_leaves_wins_without_a_check() {
    within(|| {
        let mut bench = Bench::new();
        let (first, other, seen) = checked_pair(&mut bench, "l6b.superseded_by_hand", true);
        bench.steps_of_time(WARM);
        let gate = Lift::holding(&GATE);
        // The lot of the other track leaves first, held at its boundary, the pause after the
        // gate.
        let held = bench.call(other, holds::GateCommand::NAME, "{}");
        let pause = bench.call(other, FramePauseCommand::NAME, "{}");
        wait_for("the lot of the other track out", || {
            bench.cycle();
            bench.rig.conductor.track_lot(other).is_none()
        });
        // Then the resume, on the first track: the group enters its check, which waits for the
        // other track.
        let resume = bench.call(first, FrameResumeCommand::NAME, "{}");
        wait_for("the group checks", || {
            bench.cycle();
            bench.describe(first).hold == HoldWord::GroupChecking.as_str()
        });
        assert!(
            bench.rig.conductor.track_lot(other).is_none(),
            "the lot of the other track is still out"
        );
        assert_eq!(seen.calls.load(Ordering::Relaxed), 0, "no check left yet");
        drop(gate);
        let resumed = bench.final_answer(resume);
        assert_eq!(
            resumed.error_code(),
            Some(control_codes::CONTROL_SUPERSEDED),
            "{resumed:?}"
        );
        assert_eq!(
            detail(&resumed, "superseded_by"),
            Some(pause.to_string()),
            "{resumed:?}"
        );
        let paused = bench.final_answer(pause);
        assert_eq!(paused.status, Status::Unchanged, "{paused:?}");
        assert_eq!(bench.final_answer(held).status, Status::Done);
        assert_eq!(seen.calls.load(Ordering::Relaxed), 0, "the check never ran");
        for track in [first, other] {
            assert_eq!(bench.state(track), TrackState::Paused { at: TickIndex(0) });
        }
    });
}

/// Fixed (test): the tries of `pause_during_the_check_of_a_group_wins`.
const ATTEMPTS: u32 = 32;

#[test]
fn a_control_under_way_refuses_another() {
    within(|| {
        let mut bench = Bench::new();
        let (first, second) = pair(&mut bench, "l6b.under_way", true);
        let step = bench.call(first, FrameStepCommand::NAME, r#"{"steps":1000}"#);
        assert_eq!(bench.first_answer(step).status, Status::Pending);
        bench.step();
        for track in [first, second] {
            let again = bench.call(track, FrameStepCommand::NAME, r#"{"steps":1}"#);
            let answer = bench.final_answer(again);
            assert_failed(&answer, control_codes::CONTROL_IN_PROGRESS);
            // The hold that refused it, and the delay to wait.
            let hold = detail(&answer, "hold").unwrap_or_default();
            assert!(hold.contains("group_stepping"), "{answer:?}");
            assert!(detail(&answer, "retry_after_ms").is_some());
        }
        // A resume stops the steps: both answer.
        let resume = bench.call(second, FrameResumeCommand::NAME, "{}");
        assert_eq!(bench.final_answer(resume).status, Status::Done);
        let ended = result_of::<StepResult>(&bench.final_answer(step));
        assert!(ended.cut_short, "{ended:?}");
        bench.steps_of_time(WARM);
        for track in [first, second] {
            assert_eq!(bench.state(track), TrackState::Awake);
        }
    });
}

/// A call of control on a track of a group whose table of answers held is full (calls of
/// another module hold every place) is refused `frame.control_in_progress`, the hold
/// `answers_full` said: the conductor never receives an order it could not answer.
#[test]
fn a_control_with_every_answer_place_held_is_refused() {
    within(|| {
        let mut bench = Bench::new();
        let (first, second) = pair(&mut bench, "l6b.answers_full", true);
        // Every place of the table of the first track held, at one boundary.
        let held: Vec<_> = (0..LOOP_HELD_PLACES)
            .map(|_| bench.call(first, holds::HoldCommand::NAME, "{}"))
            .collect();
        for call in held {
            assert_eq!(bench.first_answer(call).status, Status::Pending);
        }
        let pause = bench.call(first, FramePauseCommand::NAME, "{}");
        let refused = bench.final_answer(pause);
        assert_failed(&refused, control_codes::CONTROL_IN_PROGRESS);
        assert_eq!(
            detail(&refused, "hold").as_deref(),
            Some("answers_full"),
            "{refused:?}"
        );
        assert!(detail(&refused, "retry_after_ms").is_some(), "{refused:?}");
        // The other track holds no answer: its own pause is held and answered.
        let other = bench.call(second, FramePauseCommand::NAME, "{}");
        let answer = bench.final_answer(other);
        assert_eq!(answer.status, Status::Unchanged, "{answer:?}");
    });
}

#[test]
fn group_resume_runs_its_check_in_a_service_lot() {
    within(|| {
        let mut bench = Bench::new();
        let (first, other, seen) = checked_pair(&mut bench, "l6b.checked", true);
        let resume = bench.call(other, FrameResumeCommand::NAME, "{}");
        let answer = bench.final_answer(resume);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        assert_eq!(seen.calls.load(Ordering::Relaxed), 1);
        assert_eq!(seen.worlds.load(Ordering::Relaxed), 2, "both worlds");
        bench.steps_of_time(WARM);
        for track in [first, other] {
            assert_eq!(bench.state(track), TrackState::Awake);
        }
        // A check that refuses: the group stays paused, its error the answer.
        let mut bench = Bench::new();
        let (first, other, seen) = checked_pair(&mut bench, "l6b.refused", false);
        let resume = bench.call(first, FrameResumeCommand::NAME, "{}");
        let answer = bench.final_answer(resume);
        assert_failed(&answer, t3dd_frame::track::codes::GROUP_INVALID);
        assert_eq!(seen.calls.load(Ordering::Relaxed), 1);
        for track in [first, other] {
            assert_eq!(bench.state(track), TrackState::Paused { at: TickIndex(0) });
        }
    });
}

#[test]
fn group_step_runs_its_check() {
    within(|| {
        let mut bench = Bench::new();
        let (first, other, seen) = checked_pair(&mut bench, "l6b.checked_step", true);
        let step = bench.call(first, FrameStepCommand::NAME, r#"{"steps":2}"#);
        let answer = bench.final_answer(step);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        assert_eq!(result_of::<StepResult>(&answer).steps_played, 2);
        assert_eq!(seen.calls.load(Ordering::Relaxed), 1);
        for track in [first, other] {
            assert_eq!(bench.state(track), TrackState::Paused { at: TickIndex(2) });
        }
    });
}

#[test]
fn no_group_check_node_without_a_checked_group() {
    within(|| {
        let names = |template: ServiceTemplate| -> Vec<&'static str> {
            template
                .assemble()
                .nodes
                .iter()
                .map(|node| node.name)
                .collect()
        };
        assert!(!names(ServiceTemplate::track()).contains(&GROUP_CHECK_NODE));
        let checked = names(ServiceTemplate::track().with_variant(ServiceVariant::CheckedGroup));
        // After the head node, which gives the answers a lot that failed left.
        assert_eq!(checked.get(1), Some(&GROUP_CHECK_NODE), "{checked:?}");
        // A checked group whose first track has no node S0: its resume fails, said.
        let mut bench = Bench::new();
        let other = bench.track("l6b.no_node.other", true);
        let first = bench.track_served("l6b.no_node.first", true, Service::Plain);
        let seen = Arc::new(Seen::default());
        let check = Counted {
            seen: Arc::clone(&seen),
            pass: true,
        };
        bench.group(&[first, other], Some(Box::new(check)));
        let resume = bench.call(first, FrameResumeCommand::NAME, "{}");
        let answer = bench.final_answer(resume);
        assert_eq!(
            answer.error_code(),
            Some(t3dd_command::codes::UNAVAILABLE),
            "{answer:?}"
        );
        assert_eq!(seen.calls.load(Ordering::Relaxed), 0);
    });
}

#[test]
fn a_member_leaving_ends_its_receipts() {
    within(|| {
        let mut bench = Bench::new();
        let first = bench.track("l6b.leaving.first", true);
        let second = bench.track("l6b.leaving.second", true);
        let group = bench.group(&[first, second], None);
        let step = bench.call(second, FrameStepCommand::NAME, r#"{"steps":1000}"#);
        assert_eq!(bench.first_answer(step).status, Status::Pending);
        bench.steps_of_time(WARM);
        assert!(bench.rig.conductor.dissolve_group(group).is_some());
        let answer = bench.final_answer(step);
        assert_failed(&answer, control_codes::CONTROL_GROUP_CHANGED);
        // Each stopped at its first step not planned.
        bench.steps_of_time(WARM);
        for track in [first, second] {
            assert!(
                matches!(bench.state(track), TrackState::Paused { .. }),
                "{:?}",
                bench.state(track)
            );
        }
    });
}

#[test]
fn misaligned_group_is_realigned_before_it_resumes() {
    within(|| {
        let mut bench = Bench::new();
        let behind = bench.track("l6b.misaligned.behind", true);
        let ahead = bench.track("l6b.misaligned.ahead", false);
        bench.steps_of_time(WARM);
        // Alone, the track ahead pauses at once where it is.
        let pause = bench.call(ahead, FramePauseCommand::NAME, "{}");
        let at = paused_at(&bench.final_answer(pause));
        assert!(at > 0);
        bench.group(&[behind, ahead], None);
        // A pause says the group is not aligned, and changes nothing.
        let pause = bench.call(behind, FramePauseCommand::NAME, "{}");
        let answer = bench.final_answer(pause);
        assert_eq!(answer.status, Status::Unchanged, "{answer:?}");
        let result = result_of::<PauseResult>(&answer);
        assert!(!result.aligned, "{result:?}");
        assert_eq!(members(&answer), [member(behind, 0), member(ahead, at)]);
        // The state says it too, for each track of the group.
        for track in [behind, ahead] {
            assert_eq!(bench.describe(track).aligned, Some(false));
        }
        // A resume realigns, then plays both from the same step.
        let resume = bench.call(behind, FrameResumeCommand::NAME, "{}");
        let answer = bench.final_answer(resume);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        let resumed = result_of::<ResumeResult>(&answer);
        assert_eq!(resumed.resumed_at, at);
        assert_eq!(
            resumed.realigned_from,
            [member(behind, 0), member(ahead, at)]
        );
        bench.steps_of_time(WARM);
        for track in [behind, ahead] {
            assert_eq!(bench.state(track), TrackState::Awake);
            assert!(bench.steps(track) > at);
            // A group that plays says no alignment.
            assert_eq!(bench.describe(track).aligned, None);
        }
    });
}

/// A `frame.resume` or a `frame.pause` that ends the steps of a `frame.step` of a group:
/// `frame.stepped` says the steps of the track called ended where the answer says, the step after
/// the last it played, though the board writes the track before its last lot of those steps
/// came back (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 69 point 17).
#[test]
fn the_steps_of_a_group_a_control_ends_are_said_where_the_answer_says() {
    within(|| {
        for (at, ends) in [
            ("l6b.ended.resume", FrameResumeCommand::NAME),
            ("l6b.ended.pause", FramePauseCommand::NAME),
        ] {
            let mut bench = Bench::new();
            let (first, second) = pair(&mut bench, at, true);
            let (topics, mut sorter) = t3dd_command::test_support::listen(
                &bench.status,
                &[TRACK_STEPPED.name],
                t3dd_command::SourceId::live(10),
            )
            .unwrap_or_else(|said| panic!("{said}"));
            let step = bench.call(first, FrameStepCommand::NAME, r#"{"steps":1000}"#);
            assert_eq!(bench.first_answer(step).status, Status::Pending);
            bench.steps_of_time(WARM);
            // Far behind: the lots out when the control comes hold several steps each.
            bench.leap(100);
            let control = bench.call(second, ends, "{}");
            let stepped = bench.final_answer(step);
            let _ = bench.final_answer(control);
            let ended = result_of::<StepResult>(&stepped);
            assert!(ended.cut_short, "{ends}: {ended:?}");
            let to = ended
                .last_tick
                .map(|last| last + 1)
                .unwrap_or_else(|| panic!("steps were played: {ended:?}"));
            bench.steps_of_time(WARM);
            bench.status.sort_events(&mut sorter);
            let events = bench.status.read_events(&topics, 0, usize::MAX).events;
            let raw = u64::from(first.to_raw());
            let said: Vec<u64> = events
                .iter()
                .filter(|event| event.payload[0] == raw)
                .map(|event| event.payload[2])
                .collect();
            assert_eq!(
                said,
                [to],
                "{ends}: said once, where the answer says: {events:?}"
            );
        }
    });
}

/// A track that leaves its group during the steps of a `frame.step`: `frame.stepped` says its
/// steps ended where it stopped, the step it is paused at (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 69
/// point 18).
#[test]
fn the_steps_of_a_track_that_leaves_end_where_it_stops() {
    within(|| {
        let mut bench = Bench::new();
        let (first, second) = pair(&mut bench, "l6b.left", true);
        let (topics, mut sorter) = t3dd_command::test_support::listen(
            &bench.status,
            &[TRACK_STEPPED.name],
            t3dd_command::SourceId::live(11),
        )
        .unwrap_or_else(|said| panic!("{said}"));
        let step = bench.call(first, FrameStepCommand::NAME, r#"{"steps":1000}"#);
        assert_eq!(bench.first_answer(step).status, Status::Pending);
        bench.steps_of_time(WARM);
        // Far behind: the lots out when the group goes hold several steps each.
        bench.leap(100);
        bench.step();
        let group = bench
            .rig
            .conductor
            .tracks()
            .get(first)
            .and_then(t3dd_frame::track::SimTrack::group)
            .unwrap_or_else(|| panic!("the pair is a group"));
        assert!(bench.rig.conductor.dissolve_group(group).is_some());
        let _ = bench.final_answer(step);
        bench.steps_of_time(WARM);
        bench.status.sort_events(&mut sorter);
        let events = bench.status.read_events(&topics, 0, usize::MAX).events;
        for track in [first, second] {
            let TrackState::Paused { at } = bench.state(track) else {
                panic!("{track:?} paused");
            };
            let raw = u64::from(track.to_raw());
            let said: Vec<u64> = events
                .iter()
                .filter(|event| event.payload[0] == raw)
                .map(|event| event.payload[2])
                .collect();
            assert_eq!(said, [at.0], "{track:?}: said where it stopped: {events:?}");
        }
    });
}

/// The call of a replay that asks nothing of control.
const PLAIN: &str = "tally.digit.add";

/// Plays `lines` on the bench `made` gives, whose main track is of a group that this pauses; then,
/// on another one, the same lines and a resume by `by` one step past the pause: the replay is over,
/// its group resumed.
fn assert_resumed_after_the_pause(
    made: impl Fn() -> Bench,
    lines: &[(u16, &str, &str, u64)],
    by: u16,
) {
    let mut bench = made();
    let run = bench.replay(&script_of(lines), REPLAY_STEPS);
    assert!(run.stopped().is_none(), "{lines:?}: {:?}", run.stopped());
    bench.steps_of_time(WARM);
    let TrackState::Paused { at } = bench.state(TrackId::MAIN) else {
        panic!("{lines:?}: {:?}", bench.state(TrackId::MAIN));
    };
    let mut lines = lines.to_vec();
    lines.push((by, FrameResumeCommand::NAME, "{}", at.0 + 1));
    let run = made().replay(&script_of(&lines), REPLAY_STEPS);
    assert!(run.is_done(), "{lines:?}: {:?}", run.results());
    assert!(run.stopped().is_none(), "{lines:?}: {:?}", run.stopped());
    // Done, not unchanged: the group stood paused.
    let last = run.results().last().map(|last| last.status);
    assert_eq!(last, Some(Status::Done), "{lines:?}");
}

/// A replay goes on after a pause of the group of the main track, whichever track the call names:
/// the line one step past the pause is given. Fault posed: the pause said for the track of the
/// call alone, or not for a call that holds no answer → the line waits for ever.
#[test]
fn a_replay_goes_on_after_a_pause_of_its_group() {
    within(|| {
        // A pair of tracks grouped, paused from its birth or not.
        let paired = |paused| {
            move || {
                let mut bench = Bench::new();
                pair(&mut bench, "l6b.replayed", paused);
                bench
            }
        };
        for (by, other) in [(1, 0), (0, 0), (0, 1)] {
            let pause = [(by, FramePauseCommand::NAME, "{}", 0)];
            assert_resumed_after_the_pause(paired(false), &pause, other);
        }
        // The last step of a `frame.step`, the group paused from its birth.
        let step = [(1, FrameStepCommand::NAME, r#"{"steps":3}"#, 0)];
        assert_resumed_after_the_pause(paired(true), &step, 0);
        // A pause a system of the other track sends: no answer is held for it.
        let sent = || {
            let mut bench = Bench::new();
            let first = bench.track("l6b.replayed.first", false);
            let systems = [t3dd_frame::step::StepSystem::core(&PAUSER)];
            let second = bench.track_with("l6b.replayed.second", false, &systems);
            bench.group(&[first, second], None);
            bench
        };
        let plain = [(0, PLAIN, r#"{"digit":1}"#, 0)];
        assert_resumed_after_the_pause(sent, &plain, 0);
    });
}

/// A replay goes on on a main track that stands paused since it entered a group, the steps of its
/// `frame.step` cut there. Fault posed: that pause not said → the line one step later waits for
/// ever.
#[test]
fn a_replay_goes_on_after_the_steps_a_group_cut() {
    within(|| {
        let mut bench = Bench::new();
        let first = bench.track("l6b.cut.first", true);
        let second = bench.track("l6b.cut.second", true);
        let step = bench.call(first, FrameStepCommand::NAME, r#"{"steps":40}"#);
        bench.steps_of_time(WARM);
        bench.group(&[first, second], None);
        let ended = result_of::<StepResult>(&bench.final_answer(step));
        assert!(ended.cut_short, "{ended:?}");
        assert!(matches!(bench.state(first), TrackState::Paused { .. }));
        let script = script_of(&[
            (0, PLAIN, r#"{"digit":1}"#, 0),
            (0, FrameResumeCommand::NAME, "{}", 1),
        ]);
        let run = bench.replay(&script, REPLAY_STEPS);
        assert!(run.is_done(), "{:?}", run.results());
        assert!(run.stopped().is_none(), "{:?}", run.stopped());
    });
}

/// The line after a resume of the group by its other track keeps its step: the step the resume
/// lets play goes before it, the main track out in its service when the answer comes. Fault
/// posed: the resume said for the track of the call alone → the main track still said paused, the
/// line applied a step early.
#[test]
fn a_replay_keeps_the_step_of_the_line_after_a_resume_of_its_group() {
    within(|| {
        let mut bench = Bench::new();
        let first = bench.track_served("l6b.kept.first", true, Service::Held);
        let second = bench.track("l6b.kept.second", true);
        bench.group(&[first, second], None);
        let gate = Arc::clone(&bench.gate);
        let lift = service_out(&mut bench, &gate, first);
        let mut run = Bench::replay_of(&script_of(&[
            (1, FrameResumeCommand::NAME, "{}", 0),
            (0, PLAIN, r#"{"digit":1}"#, 1),
        ]));
        wait_for("the resume answered", || {
            bench.replay_lines(&mut run);
            bench.cycle();
            !run.results().is_empty()
        });
        drop(lift);
        bench.replay_on(&mut run, REPLAY_STEPS);
        assert!(run.is_done(), "{:?}", run.results());
        let last = run.results().last().map(|last| last.envelope.clone());
        let envelope = last.unwrap_or_default();
        assert!(envelope.contains(r#""applied_at_tick":1,"#), "{envelope}");
    });
}
