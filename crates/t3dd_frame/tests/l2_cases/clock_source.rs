//! An external clock: a test source beats at 24000/1001, the steps follow its beats; it falls
//! silent, the track falls back to real time and says so; it beats again, the track follows
//! it again.

use core::sync::atomic::Ordering;
use core::time::Duration;
use std::sync::Arc;
use std::time::Instant;

use t3dd_base::ModuleName;
use t3dd_frame::clock::ClockMode;
use t3dd_frame::clock_source::ClockSourceKind;
use t3dd_frame::conductor::{FrameSettings, MAIN_OUTPUT};
use t3dd_tasks::{OwnedReport, TaskOwner};

use crate::l2_common::source::{FILM, cycle_until, external, pose_source, pose_source_of};
use crate::l2_common::{Probe, Rig, idle_service, wait_for, within};

/// The real time between two beats of the sources of these tests.
const BEAT: Duration = Duration::from_millis(1);

#[test]
fn external_clock_drives_steps() {
    within(|| {
        let mut rig = Rig::new(2, &external());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.film", FILM, false, &probe, service);
        let source = pose_source(&mut rig, BEAT, 48);
        // One step per beat: the track's rate is the source's.
        cycle_until(&mut rig, |rig| {
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.beats >= 48)
        });
        rig.settle(rig.scheduler.clock().now());
        assert_eq!(probe.steps_of(track), (0..48).collect::<Vec<_>>());
        let state = rig.conductor.clock_source();
        assert!(state.is_some_and(|state| !state.standing.lost
            && state.standing.kind == ClockSourceKind::Test
            && state.standing.cadence == FILM));
        assert_eq!(source.given.load(Ordering::Acquire), 48);
        assert_eq!(rig.track_clock(track).dropped().events, 0);
        source.beating.store(false, Ordering::Release);
    });
}

/// The thread of a source a module gives is the module's: what closes the module asks it to end,
/// and the tracks fall back to real time; a source of the host stays its own.
#[test]
fn the_source_of_a_module_ends_with_the_module() {
    within(|| {
        let mut rig = Rig::new(2, &external());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.film_module", FILM, false, &probe, service);
        let owner = TaskOwner {
            module: ModuleName("frame_test.sync"),
            instance: 1,
        };
        let source = pose_source_of(&mut rig, Some(owner), BEAT, u64::MAX);
        cycle_until(&mut rig, |rig| {
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.beats >= 10)
        });
        let opener = rig.scheduler.task_opener();
        let alive = || opener.threads_alive(owner.module, owner.instance + 1);
        assert_eq!(alive(), 1, "opened for the module");
        let mut report = OwnedReport::default();
        opener.close_owned(owner, &mut report);
        assert_eq!(report.threads_asked, 1);
        wait_for("the thread of the source ended", || alive() == 0);
        let given = source.given.load(Ordering::Acquire);
        cycle_until(&mut rig, |rig| {
            rig.track_clock(track).mode() == ClockMode::Realtime
        });
        assert_eq!(source.given.load(Ordering::Acquire), given);
        // Posed by the host: the thread is no module's.
        let _host = pose_source(&mut rig, BEAT, u64::MAX);
        assert_eq!(alive(), 0);
    });
}

#[test]
fn clock_source_loss_falls_back_visibly() {
    within(|| {
        let mut rig = Rig::new(2, &external());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.film", FILM, false, &probe, service);
        let source = pose_source(&mut rig, BEAT, u64::MAX);
        let mode = |rig: &Rig| rig.track_clock(track).mode();
        cycle_until(&mut rig, |rig| {
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.beats >= 10)
        });
        assert_eq!(mode(&rig), ClockMode::External);
        // Silent for more than four periods of the source: lost, the track runs in real time.
        source.beating.store(false, Ordering::Release);
        cycle_until(&mut rig, |rig| {
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.standing.lost)
        });
        assert_eq!(mode(&rig), ClockMode::Realtime);
        assert!(
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.tally.losses == 1)
        );
        let before = probe.steps_of(track).len();
        let resumed_at = Instant::now();
        cycle_until(&mut rig, |_| {
            resumed_at.elapsed() > Duration::from_millis(300)
        });
        assert!(
            probe.steps_of(track).len() > before + 3,
            "the steps go on in real time"
        );
        // The source beats again: the track follows it again.
        source.beating.store(true, Ordering::Release);
        cycle_until(&mut rig, |rig| {
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.tally.restorations == 1)
        });
        assert_eq!(mode(&rig), ClockMode::External);
        let played = probe.steps_of(track);
        assert_eq!(
            played,
            (0..played.len() as u64).collect::<Vec<_>>(),
            "no step lost nor doubled"
        );
        source.beating.store(false, Ordering::Release);
    });
}

#[test]
fn clock_source_loss_counts_from_its_pose() {
    within(|| {
        let mut rig = Rig::new(2, &external());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let _track = rig.add_track("l2.film", FILM, false, &probe, service);
        rig.settle(rig.scheduler.clock().now());
        // More than four periods of the source since the last cycle when it is posed.
        let clock = rig.scheduler.clock();
        let last = rig.conductor.time();
        wait_for("300 ms since the last cycle", || {
            clock.now().saturating_since(last).0 > 300_000_000
        });
        let source = pose_source(&mut rig, BEAT, u64::MAX);
        rig.settle(clock.now());
        cycle_until(&mut rig, |rig| {
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.beats >= 3)
        });
        // Never lost: its delay counts from its pose.
        assert!(
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.tally.losses == 0 && !state.standing.lost)
        );
        source.beating.store(false, Ordering::Release);
    });
}

#[test]
fn external_beats_pace_the_images() {
    within(|| {
        // A long delay of loss: the source is silent between two beats as long as the test
        // takes to see an image back, however loaded the machine.
        let settings = FrameSettings {
            external_timeout_periods: 1_000,
            ..external()
        };
        let mut rig = Rig::new(2, &settings);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.film", FILM, false, &probe, service);
        // The stage's own schedule is an image a second: its images come from the beats.
        let start = rig.conductor.time();
        let (images, _) = rig.add_image_stage(MAIN_OUTPUT, 1, start);
        let source = pose_source(&mut rig, BEAT, 0);
        // One beat at a time, each let go once the image of the one before came back: one
        // image a beat, whatever the load of the machine.
        for beat in 1..=48_u64 {
            source.limit.store(beat, Ordering::Release);
            cycle_until(&mut rig, |rig| {
                rig.conductor
                    .clock_source()
                    .is_some_and(|state| state.beats >= beat)
                    && images.images_count() as u64 >= beat
            });
        }
        rig.settle(rig.scheduler.clock().now());
        let made = images.images_count();
        assert_eq!(made, 48, "an image a beat");
        assert_eq!(probe.steps_of(track), (0..48).collect::<Vec<_>>());
        assert!(
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.tally.losses == 0)
        );
        source.beating.store(false, Ordering::Release);
    });
}

#[test]
fn external_track_without_a_source_keeps_its_images() {
    within(|| {
        let mut rig = Rig::new(2, &external());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let _track = rig.add_track("l2.film", FILM, false, &probe, service);
        let start = rig.conductor.time();
        let (images, _) = rig.add_image_stage(MAIN_OUTPUT, 120, start);
        // No source posed: the stage keeps its own schedule (`007-temps-du-film-et-horloges.md` A9.18).
        rig.play_steps(start, 0, 10);
        assert!(
            images.images_count() >= 9,
            "{} images",
            images.images_count()
        );
    });
}

#[test]
fn track_added_during_a_loss_keeps_the_images() {
    within(|| {
        let mut rig = Rig::new(2, &external());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let _first = rig.add_track("l2.film", FILM, false, &probe, service);
        let start = rig.conductor.time();
        let (images, _) = rig.add_image_stage(MAIN_OUTPUT, 120, start);
        let source = pose_source(&mut rig, BEAT, u64::MAX);
        cycle_until(&mut rig, |rig| {
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.beats >= 3)
        });
        source.beating.store(false, Ordering::Release);
        cycle_until(&mut rig, |rig| {
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.standing.lost)
        });
        // Born during the loss: in real time like the others, and the stage keeps its own
        // schedule (`007-temps-du-film-et-horloges.md` A9.18).
        let service = idle_service(&rig.scheduler);
        let second = rig.add_track("l2.late", FILM, false, &probe, service);
        let mode = |rig: &Rig| rig.track_clock(second).mode();
        assert_eq!(mode(&rig), ClockMode::Realtime);
        let made = images.images_count();
        cycle_until(&mut rig, |_| images.images_count() >= made + 5);
        // The source beats again: the late track follows it too.
        source.beating.store(true, Ordering::Release);
        cycle_until(&mut rig, |rig| {
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.tally.restorations == 1)
        });
        assert_eq!(mode(&rig), ClockMode::External);
        source.beating.store(false, Ordering::Release);
    });
}
