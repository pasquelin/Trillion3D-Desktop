//! The clock mode changed in play (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9: `frame.clock_mode` takes effect at
//! the next boundary; §3.16 point 2): the conductor reads the mode in the copies of the main
//! track at the boundary after a version, and each track takes it at its own next boundary. A
//! track that passes to lockstep plays its steps per image under the phase master. With no stage
//! held, the switch is refused (`frame.lockstep_needs_output` said by the journal): the track
//! keeps its mode, every cycle goes on, and the track takes lockstep once a stage is added. A
//! track added after the refusal is born in the mode asked before lockstep, refused as the others.
//! Neither switch allocates on the thread of the conductor.

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::allocations_of;
use t3dd_base::{NanoDuration, Nanos, TrackId};
use t3dd_frame::clock::ClockMode;
use t3dd_frame::conductor::MAIN_OUTPUT;
use t3dd_frame::service::ServiceTemplate;
use t3dd_frame::settings::FrameTimeSettings;
use t3dd_frame::step::StepSystem;
use t3dd_settings::SettingType;

use super::home_settings::home_settings;
use super::service::{served, two_tracks_of};
use super::trial::{SECOND, add_served_track, service_graph};
use crate::l2_common::facts::named_session_write;
use crate::l2_common::journal::journal_lines_after;
use crate::l2_common::{Rig, STEP_120, within, within_alone};

/// Fixed (test): the steps played in real time, before the first switch and after the last.
const STEPS: u64 = 8;

/// Fixed (test): the images a second of the stage: half the 120 steps a second of the tracks,
/// two steps per image in lockstep by the rule `auto`.
const STAGE_HZ: u32 = 60;

/// Fixed (test): the steps per image the rule `auto` gives the tracks under the stage.
const SUBSTEPS: u32 = 2;

/// Fixed (test): the cycles a switch may take to be taken, or refused: a lot of service, a lot
/// of steps, a boundary, with room.
const SWITCH_CYCLES: u64 = 64;

/// Fixed (test): the images after the switch that may still show steps of real time: the one in
/// flight at the switch, and the one of the turn it began.
const SETTLE_IMAGES: usize = 2;

/// Fixed (test): the images in lockstep looked at: with the images that settle, each of three
/// cycles (two lots of steps, then the image), within `SWITCH_CYCLES`.
const LOCKSTEP_IMAGES: usize = 12;

/// Writes `mode` as the clock mode, by the session.
fn set_mode(rig: &mut Rig, mode: ClockMode) {
    let entry = named_session_write(FrameTimeSettings::CLOCK_MODE_NAME, mode.to_value());
    assert!(home_settings(rig).push(entry).is_ok());
}

/// Cycles `rig` from the step `from`, each lot back before the next cycle, the service of
/// `tracks` asked at each, until `done` says so: the step reached. A track in lockstep never
/// rests, so `served` would never end.
fn cycle_until(
    rig: &mut Rig,
    tracks: &[TrackId],
    (start, from): (Nanos, u64),
    what: &str,
    done: impl Fn(&Rig) -> bool,
) -> u64 {
    let mut step = from;
    while !done(rig) {
        assert!(step < from + SWITCH_CYCLES, "{what}");
        for &track in tracks {
            rig.ask_service(track);
        }
        rig.cycle_then_back(start.saturating_add(NanoDuration(step * STEP_120)));
        step += 1;
    }
    step
}

#[test]
fn the_clock_mode_follows_its_setting_at_the_boundary() {
    within(|| {
        let (mut rig, main, other) =
            two_tracks_of(&[("frame", FrameTimeSettings::DECL)], |_| {}, None);
        let tracks = [main, other];
        let start = rig.conductor.time();
        let (images, _) = rig.add_image_stage(MAIN_OUTPUT, STAGE_HZ, start);
        served(&mut rig, &tracks, start, 0..STEPS);
        assert_eq!(rig.track_clock(main).mode(), ClockMode::Realtime);
        set_mode(&mut rig, ClockMode::Lockstep);
        let in_mode = |mode| {
            move |rig: &Rig| {
                tracks
                    .iter()
                    .all(|&track| rig.track_clock(track).mode() == mode)
            }
        };
        let mut step = STEPS;
        let alloc = allocations_of!(|| {
            step = cycle_until(
                &mut rig,
                &tracks,
                (start, STEPS),
                "both tracks pass to lockstep at their boundary",
                in_mode(ClockMode::Lockstep),
            );
        });
        assert_eq!(
            alloc, 0,
            "the switch to lockstep allocates nothing on the conductor"
        );
        for track in tracks {
            assert_eq!(
                rig.track_clock(track).lockstep_substeps(),
                SUBSTEPS,
                "{track} plays its steps per image under the stage"
            );
        }
        // The images of the turns played whole in lockstep each show the steps of an image of
        // each track.
        let from = images.images_count() + SETTLE_IMAGES;
        step = cycle_until(
            &mut rig,
            &tracks,
            (start, step),
            "the images in lockstep",
            |_| images.images_count() >= from + LOCKSTEP_IMAGES,
        );
        let seen = images.images.locked().clone();
        let in_lockstep = seen.get(from..).unwrap_or_default();
        assert!(
            in_lockstep
                .iter()
                .all(|image| image.spans.len() == tracks.len()
                    && image.spans.iter().all(|&(_, ticks)| ticks == SUBSTEPS)),
            "each image shows the steps of an image of each track: {in_lockstep:?}"
        );
        assert!(
            in_lockstep
                .windows(2)
                .all(|pair| pair[1].image == pair[0].image + 1),
            "no image skipped: {in_lockstep:?}"
        );
        set_mode(&mut rig, ClockMode::Realtime);
        let alloc = allocations_of!(|| {
            step = cycle_until(
                &mut rig,
                &tracks,
                (start, step),
                "both tracks come back to real time at their boundary",
                in_mode(ClockMode::Realtime),
            );
        });
        assert_eq!(
            alloc, 0,
            "the switch to real time allocates nothing on the conductor"
        );
        // In real time again, the tracks rest between their steps.
        served(&mut rig, &tracks, start, step..step + STEPS);
    });
}

#[test]
fn a_switch_to_lockstep_with_no_stage_is_refused_then_taken_with_a_stage() {
    within(|| {
        let (mut rig, main, other) =
            two_tracks_of(&[("frame", FrameTimeSettings::DECL)], |_| {}, None);
        let tracks = [main, other];
        let start = rig.conductor.time();
        served(&mut rig, &tracks, start, 0..STEPS);
        set_mode(&mut rig, ClockMode::Lockstep);
        // Refused for want of a stage: every cycle goes on, the tracks keep real time and play.
        let played = rig.sim(main).clock.next_tick();
        for step in STEPS..STEPS + SWITCH_CYCLES {
            for &track in &tracks {
                rig.ask_service(track);
            }
            let now = start.saturating_add(NanoDuration(step * STEP_120));
            let cycled = rig.conductor.cycle(&rig.scheduler, &mut rig.services, now);
            assert!(cycled.is_ok(), "the refusal fails no cycle: {cycled:?}");
            rig.wait_lots_back("the lots back");
        }
        for track in tracks {
            assert_eq!(
                rig.track_clock(track).mode(),
                ClockMode::Realtime,
                "{track} keeps its mode without a stage"
            );
        }
        assert!(
            rig.sim(main).clock.next_tick() > played,
            "the main track still plays"
        );
        // A stage added: the tracks take the lockstep they asked.
        let now = start.saturating_add(NanoDuration((STEPS + SWITCH_CYCLES) * STEP_120));
        let _stage = rig.add_image_stage(MAIN_OUTPUT, STAGE_HZ, now);
        let in_lockstep = |rig: &Rig| {
            tracks
                .iter()
                .all(|&track| rig.track_clock(track).mode() == ClockMode::Lockstep)
        };
        let _step = cycle_until(
            &mut rig,
            &tracks,
            (start, STEPS + SWITCH_CYCLES),
            "both tracks pass to lockstep once a stage is added",
            in_lockstep,
        );
    });
}

#[test]
fn a_track_added_after_a_refused_lockstep_takes_the_mode_asked_before() {
    within(|| {
        let (mut rig, main, other) =
            two_tracks_of(&[("frame", FrameTimeSettings::DECL)], |_| {}, None);
        let start = rig.conductor.time();
        served(&mut rig, &[main, other], start, 0..STEPS);
        // The host runs the main track in a mode of its own: the two tracks refused then keep
        // two modes, and the track born takes neither of theirs but the mode asked before.
        let now = start.saturating_add(NanoDuration(STEPS * STEP_120));
        rig.sim_mut(main)
            .clock
            .set_mode(ClockMode::AsFastAsPossible, now);
        set_mode(&mut rig, ClockMode::Lockstep);
        let refused = |rig: &mut Rig, tracks: &[TrackId], from: u64| {
            for step in from..from + SWITCH_CYCLES {
                for &track in tracks {
                    rig.ask_service(track);
                }
                let now = start.saturating_add(NanoDuration(step * STEP_120));
                let cycled = rig.conductor.cycle(&rig.scheduler, &mut rig.services, now);
                assert!(cycled.is_ok(), "the refusal fails no cycle: {cycled:?}");
                rig.wait_lots_back("the lots back");
            }
        };
        refused(&mut rig, &[main, other], STEPS);
        // A track born now: in the mode asked before lockstep, never in the lockstep refused.
        let service = service_graph(&rig, ServiceTemplate::track());
        let (late, _) = add_served_track(
            &mut rig,
            "l3b.late",
            &[StepSystem::core(&SECOND)],
            false,
            service,
        );
        let tracks = [main, other, late];
        refused(&mut rig, &tracks, STEPS + SWITCH_CYCLES);
        assert_eq!(
            rig.track_clock(main).mode(),
            ClockMode::AsFastAsPossible,
            "the main track keeps its mode without a stage"
        );
        for track in [other, late] {
            assert_eq!(
                rig.track_clock(track).mode(),
                ClockMode::Realtime,
                "{track} in the mode asked before lockstep"
            );
        }
        // A stage added: the three take the lockstep asked.
        let from = STEPS + 2 * SWITCH_CYCLES;
        let now = start.saturating_add(NanoDuration(from * STEP_120));
        let _stage = rig.add_image_stage(MAIN_OUTPUT, STAGE_HZ, now);
        let _step = cycle_until(
            &mut rig,
            &tracks,
            (start, from),
            "the three tracks pass to lockstep once a stage is added",
            |rig: &Rig| {
                tracks
                    .iter()
                    .all(|&track| rig.track_clock(track).mode() == ClockMode::Lockstep)
            },
        );
    });
}

/// Cycles `rig` from the step `from` until `done`, each cycle `Ok`, the service of `tracks`
/// asked at each: the step reached.
fn cycle_ok_until(
    rig: &mut Rig,
    tracks: &[TrackId],
    (start, from): (Nanos, u64),
    what: &str,
    done: impl Fn(&Rig) -> bool,
) -> u64 {
    let mut step = from;
    while !done(rig) {
        assert!(step < from + SWITCH_CYCLES, "{what}");
        cycle_ok(rig, tracks, (start, step), what);
        step += 1;
    }
    step
}

/// Cycles `rig` once at the step `step`, the service of `tracks` asked: the cycle is `Ok`.
fn cycle_ok(rig: &mut Rig, tracks: &[TrackId], (start, step): (Nanos, u64), what: &str) {
    for &track in tracks {
        rig.ask_service(track);
    }
    let now = start.saturating_add(NanoDuration(step * STEP_120));
    let cycled = rig.conductor.cycle(&rig.scheduler, &mut rig.services, now);
    assert!(cycled.is_ok(), "{what}: no cycle fails: {cycled:?}");
    rig.wait_lots_back("the lots back");
}

/// Cycles `rig` `cycles` times from the step `from`, each cycle `Ok`: the step reached.
fn cycle_ok_for(
    rig: &mut Rig,
    tracks: &[TrackId],
    (start, from): (Nanos, u64),
    cycles: u64,
) -> u64 {
    for step in from..from + cycles {
        cycle_ok(rig, tracks, (start, step), "cycles go on");
    }
    from + cycles
}

/// Adds the track `l3b.late` to `rig`, served, playing: its identity.
fn add_late(rig: &mut Rig) -> TrackId {
    let service = service_graph(rig, ServiceTemplate::track());
    let (late, _) = add_served_track(
        rig,
        "l3b.late",
        &[StepSystem::core(&SECOND)],
        false,
        service,
    );
    late
}

/// Writes `mode` once every lot is back home, at the step `step` from `start`: the step
/// reached. The settings service written is then the one the next lot of service takes.
fn set_mode_at(rig: &mut Rig, mode: ClockMode, (start, step): (Nanos, u64)) -> u64 {
    rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
    set_mode(rig, mode);
    step
}

/// Whether every track of `tracks` runs in lockstep.
fn in_lockstep(rig: &Rig, tracks: &[TrackId]) -> bool {
    tracks
        .iter()
        .all(|&track| rig.track_clock(track).mode() == ClockMode::Lockstep)
}

/// Two tracks pass to lockstep under a stage deposited on the board; `refused_first`, the
/// switch read while no stage is held, refused, then taken at the stage. Lockstep is then in
/// force. The stage leaves, and a track is born: in lockstep, waiting as its sisters, every
/// cycle `Ok`; the three play lockstep at the next stage. A stage that leaves never ends
/// lockstep in force (A42.8).
fn a_track_born_once_the_stage_left_lockstep(refused_first: bool) {
    within(move || {
        let (mut rig, main, other) =
            two_tracks_of(&[("frame", FrameTimeSettings::DECL)], |_| {}, None);
        let pair = [main, other];
        let start = rig.conductor.time();
        served(&mut rig, &pair, start, 0..STEPS);
        let now = start.saturating_add(NanoDuration(STEPS * STEP_120));
        let mut step = STEPS;
        let stage = if refused_first {
            set_mode(&mut rig, ClockMode::Lockstep);
            step = cycle_ok_for(&mut rig, &pair, (start, step), SWITCH_CYCLES);
            for track in pair {
                assert_eq!(
                    rig.track_clock(track).mode(),
                    ClockMode::Realtime,
                    "refused"
                );
            }
            rig.deposit_image_stage(MAIN_OUTPUT, STAGE_HZ, now)
        } else {
            let stage = rig.deposit_image_stage(MAIN_OUTPUT, STAGE_HZ, now);
            step = cycle_ok_until(&mut rig, &pair, (start, step), "the stage added", |rig| {
                rig.conductor.stage_count() == 1
            });
            step = set_mode_at(&mut rig, ClockMode::Lockstep, (start, step));
            stage
        };
        step = cycle_ok_until(&mut rig, &pair, (start, step), "lockstep taken", |rig| {
            in_lockstep(rig, &pair)
        });
        drop(stage);
        step = cycle_ok_until(&mut rig, &pair, (start, step), "the stage left", |rig| {
            rig.conductor.stage_count() == 0
        });
        let late = add_late(&mut rig);
        let tracks = [main, other, late];
        let played = rig.sim(late).clock.next_tick();
        step = cycle_ok_for(&mut rig, &tracks, (start, step), SWITCH_CYCLES);
        assert_eq!(
            rig.track_clock(late).mode(),
            ClockMode::Lockstep,
            "born in lockstep in force"
        );
        assert_eq!(
            rig.sim(late).clock.next_tick(),
            played,
            "it waits without a stage, as its sisters"
        );
        let now = start.saturating_add(NanoDuration(step * STEP_120));
        let _again = rig.deposit_image_stage(MAIN_OUTPUT, STAGE_HZ, now);
        let _step = cycle_ok_until(
            &mut rig,
            &tracks,
            (start, step),
            "the three play again",
            |rig| in_lockstep(rig, &tracks) && rig.sim(late).clock.next_tick() > played,
        );
    });
}

#[test]
fn a_track_born_after_the_last_stage_left_a_lockstep_is_born_in_lockstep_and_waits() {
    a_track_born_once_the_stage_left_lockstep(false);
}

#[test]
fn a_track_born_after_a_refused_then_taken_lockstep_lost_its_stage_is_born_in_lockstep() {
    a_track_born_once_the_stage_left_lockstep(true);
}

/// Two switches to lockstep refused, the second from `external` (no source: its tracks rest,
/// where `as_fast_as_possible` would never let the settings service home in a test): a track
/// born then takes the mode asked before the last switch, never the first.
#[test]
fn a_track_born_after_two_refused_switches_takes_the_mode_before_the_last() {
    within(|| {
        let (mut rig, main, other) =
            two_tracks_of(&[("frame", FrameTimeSettings::DECL)], |_| {}, None);
        let pair = [main, other];
        let start = rig.conductor.time();
        served(&mut rig, &pair, start, 0..STEPS);
        let mut step = STEPS;
        for mode in [
            ClockMode::Lockstep,
            ClockMode::External,
            ClockMode::Lockstep,
        ] {
            step = set_mode_at(&mut rig, mode, (start, step));
            step = cycle_ok_for(&mut rig, &pair, (start, step), SWITCH_CYCLES);
        }
        for track in pair {
            assert_eq!(
                rig.track_clock(track).mode(),
                ClockMode::External,
                "{track} keeps the mode before the switch refused"
            );
        }
        let late = add_late(&mut rig);
        let _step = cycle_ok_for(&mut rig, &[main, other, late], (start, step), SWITCH_CYCLES);
        assert_eq!(
            rig.track_clock(late).mode(),
            ClockMode::External,
            "born in the mode asked before the last switch"
        );
    });
}

/// A switch to lockstep refused, then real time asked: a track born then is born in real time,
/// not refused: a stage added after leaves it in real time.
#[test]
fn a_track_born_once_a_refused_lockstep_was_left_takes_the_mode_asked() {
    within(|| {
        let (mut rig, main, other) =
            two_tracks_of(&[("frame", FrameTimeSettings::DECL)], |_| {}, None);
        let pair = [main, other];
        let start = rig.conductor.time();
        served(&mut rig, &pair, start, 0..STEPS);
        let mut step = STEPS;
        for mode in [ClockMode::Lockstep, ClockMode::Realtime] {
            step = set_mode_at(&mut rig, mode, (start, step));
            step = cycle_ok_for(&mut rig, &pair, (start, step), SWITCH_CYCLES);
        }
        let late = add_late(&mut rig);
        let tracks = [main, other, late];
        step = cycle_ok_for(&mut rig, &tracks, (start, step), SWITCH_CYCLES);
        let now = start.saturating_add(NanoDuration(step * STEP_120));
        let _stage = rig.deposit_image_stage(MAIN_OUTPUT, STAGE_HZ, now);
        step = cycle_ok_until(&mut rig, &tracks, (start, step), "the stage added", |rig| {
            rig.conductor.stage_count() == 1
        });
        let _step = cycle_ok_for(&mut rig, &tracks, (start, step), SWITCH_CYCLES);
        for track in tracks {
            assert_eq!(
                rig.track_clock(track).mode(),
                ClockMode::Realtime,
                "{track} in real time, never refused"
            );
        }
    });
}

/// What the journal says when the last stage leaves tracks already in lockstep.
const LAST_STAGE_LEFT: &str = "the last output stage left";

/// The code the journal gives a track in lockstep that waits for an output stage.
const NEEDS_OUTPUT: &str = "frame.lockstep_needs_output";

/// Fixed (test): the cycles after the switch at which the stage may leave: past the switch read,
/// and past every track in lockstep.
const LEAVE_CYCLES: u64 = 8;

/// Lockstep read with a stage held, the stage dropped `after` cycles later. When the tracks end
/// in lockstep and the stage that left said nothing (no track was in lockstep as it left, so it
/// left before they took it): the lines the journal wrote with `frame.lockstep_needs_output`
/// from the drop on. `None` otherwise: the switch refused (the stage left first), or a track in
/// lockstep as the stage left. The state is not read once the stage is gone: the tracks take
/// lockstep in the very cycle that removes it.
fn stage_left_after_the_switch(after: u64) -> Option<usize> {
    let (mut rig, main, other) = two_tracks_of(&[("frame", FrameTimeSettings::DECL)], |_| {}, None);
    let pair = [main, other];
    let start = rig.conductor.time();
    served(&mut rig, &pair, start, 0..STEPS);
    let now = start.saturating_add(NanoDuration(STEPS * STEP_120));
    let stage = rig.deposit_image_stage(MAIN_OUTPUT, STAGE_HZ, now);
    let mut step = cycle_ok_until(&mut rig, &pair, (start, STEPS), "the stage added", |rig| {
        rig.conductor.stage_count() == 1
    });
    step = set_mode_at(&mut rig, ClockMode::Lockstep, (start, step));
    step = cycle_ok_for(&mut rig, &pair, (start, step), after);
    let lines = || {
        (
            journal_lines_after(0, t3dd_frame::CHANNEL, NEEDS_OUTPUT),
            journal_lines_after(0, t3dd_frame::CHANNEL, LAST_STAGE_LEFT),
        )
    };
    let (said, left) = lines();
    drop(stage);
    step = cycle_ok_until(&mut rig, &pair, (start, step), "the stage left", |rig| {
        rig.conductor.stage_count() == 0
    });
    let _step = cycle_ok_for(&mut rig, &pair, (start, step), SWITCH_CYCLES);
    let (said_now, left_now) = lines();
    // The stage that leaves says nothing when no track is in lockstep yet: it left before they
    // took it.
    (left_now == left && in_lockstep(&rig, &pair)).then(|| said_now - said)
}

/// Lockstep read with a stage held, so in force; the stage leaves before any track took it. The
/// tracks take lockstep, never refused, and wait as paused; the journal says so with
/// `frame.lockstep_needs_output`, once. The stage leaves at each cycle after the switch in turn:
/// one of them falls between the switch read and the tracks taking it.
#[test]
fn tracks_that_enter_lockstep_after_the_stage_left_wait_and_the_journal_says_so() {
    within_alone(|| {
        let mut met = 0;
        for after in 0..LEAVE_CYCLES {
            if let Some(said) = stage_left_after_the_switch(after) {
                met += 1;
                assert_eq!(
                    said, 1,
                    "the wait said once (stage left {after} cycles after)"
                );
            }
        }
        assert!(
            met > 0,
            "the stage left between the switch and the tracks taking it"
        );
    });
}

/// A track still in lockstep when a switch to lockstep is refused (left in lockstep while its
/// sisters took another mode): it takes the mode asked before the switch, refused, and plays
/// with its sisters; it takes lockstep with them at the next stage.
#[test]
fn a_track_still_in_lockstep_at_a_refused_switch_takes_the_mode_asked_before() {
    within(|| {
        let (mut rig, main, other) =
            two_tracks_of(&[("frame", FrameTimeSettings::DECL)], |_| {}, None);
        let pair = [main, other];
        let start = rig.conductor.time();
        served(&mut rig, &pair, start, 0..STEPS);
        // A stage kept once, then gone: the start in lockstep is passed.
        let now = start.saturating_add(NanoDuration(STEPS * STEP_120));
        let stage = rig.deposit_image_stage(MAIN_OUTPUT, STAGE_HZ, now);
        let mut step = cycle_ok_until(&mut rig, &pair, (start, STEPS), "the stage added", |rig| {
            rig.conductor.stage_count() == 1
        });
        drop(stage);
        step = cycle_ok_until(&mut rig, &pair, (start, step), "the stage left", |rig| {
            rig.conductor.stage_count() == 0
        });
        // The other track left in lockstep, as one whose long lot was out at the switch away.
        let now = start.saturating_add(NanoDuration(step * STEP_120));
        rig.sim_mut(other).clock.set_mode(ClockMode::Lockstep, now);
        step = set_mode_at(&mut rig, ClockMode::Lockstep, (start, step));
        step = cycle_ok_for(&mut rig, &pair, (start, step), SWITCH_CYCLES);
        let played = rig.sim(other).clock.next_tick();
        step = cycle_ok_for(&mut rig, &pair, (start, step), SWITCH_CYCLES);
        for track in pair {
            assert_eq!(
                rig.track_clock(track).mode(),
                ClockMode::Realtime,
                "{track} in the mode asked before the refused switch"
            );
        }
        assert!(
            rig.sim(other).clock.next_tick() > played,
            "it plays with its sisters"
        );
        let now = start.saturating_add(NanoDuration(step * STEP_120));
        let _again = rig.deposit_image_stage(MAIN_OUTPUT, STAGE_HZ, now);
        let _step = cycle_ok_until(
            &mut rig,
            &pair,
            (start, step),
            "lockstep at the stage",
            |rig| in_lockstep(rig, &pair),
        );
    });
}
