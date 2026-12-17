//! The loop that stops by itself (`docs/design/frame.md` amendment 17 point 164, amendment 69
//! point 17): `frame.run.stop_after_ticks` stops it once its main track played that many steps
//! in the run, read by the conductor in the copies of the main track after a version;
//! `frame.run.stop_after_ms` stops it that long after the run started; at 0, it runs until it is
//! told. Outside `run`, the end is said in the report of the cycle, and no stop is asked of a
//! loop that is not there.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use t3dd_base::NanoDuration;
use t3dd_base::test_support::allocations_of;
use t3dd_frame::service::ServiceTemplate;
use t3dd_frame::settings::FrameRunSettings;
use t3dd_frame::step::StepSystem;
use t3dd_settings::SettingValue;
use t3dd_settings::commands::SettingsService;

use super::service::{service_held, two_tracks_of, two_tracks_served};
use super::trial::{SECOND, service_graph};
use crate::l2_common::facts::named_session_write;
use crate::l2_common::{Rig, STEP_120, within};

/// Fixed (test): the steps after which the loop stops.
const STEPS: u64 = 30;
/// Fixed (test): the milliseconds after which the loop stops.
const MS: u64 = 300;
/// Fixed (test): how long the test lets the loop run before it asks the stop itself.
const BOUND: Duration = Duration::from_secs(60);
/// Fixed (test): how long the lot of service that carries `frame.run.stop_after_ms` is held
/// out, the loop running meanwhile.
const LATE: Duration = Duration::from_millis(1_000);
/// Fixed (test): the milliseconds after which the loop whose value comes late stops: shorter
/// than `LATE`, so that the run is already past them when the value comes.
const LATE_MS: u64 = 500;

/// Pushes `name` at `value` into `service`, written for the session.
fn write(service: &mut SettingsService, name: &str, value: u64) {
    let entry = named_session_write(name, SettingValue::Unsigned(value));
    assert!(service.push(entry).is_ok());
}

/// A run of the loop of `rig` that stops by itself, its allocations on the conductor's thread
/// counted: the count. No stopper of the tests beside it (its thread would be counted): a run
/// that never stops is cut by the bound of the test.
fn counted_run(rig: &mut Rig) -> u64 {
    let mut ran = None;
    let counted =
        allocations_of!(|| ran = Some(rig.conductor.run(&rig.scheduler, &mut rig.services)));
    if let Some(Err(error)) = ran {
        panic!("the loop failed: {error}");
    }
    counted
}

/// The steps the main track `main` of `rig` played.
fn played(rig: &Rig, main: t3dd_base::TrackId) -> u64 {
    rig.conductor.track_steps(main).unwrap_or_default()
}

#[test]
fn a_loop_stops_after_its_steps() {
    within(|| {
        let (mut rig, main, _) = two_tracks_of(
            &[("frame", FrameRunSettings::DECL)],
            |service| {
                let entry = named_session_write(
                    FrameRunSettings::STOP_AFTER_TICKS_NAME,
                    SettingValue::Unsigned(STEPS),
                );
                assert!(service.push(entry).is_ok());
            },
            None,
        );
        // The write leaves with the next lot of service of the main track.
        rig.ask_service(main);
        let began = Instant::now();
        rig.run_until(BOUND, || false);
        assert!(
            began.elapsed() < BOUND,
            "the loop stopped by itself, before the test asked it"
        );
        let played = rig.conductor.track_steps(main).unwrap_or_default();
        assert!(
            played >= STEPS,
            "it stopped once its steps were played: {played}"
        );
    });
}

#[test]
fn a_loop_stops_after_its_time() {
    within(|| {
        let (mut rig, main, _) = two_tracks_of(
            &[("frame", FrameRunSettings::DECL)],
            |service| {
                let entry = named_session_write(
                    FrameRunSettings::STOP_AFTER_MS_NAME,
                    SettingValue::Unsigned(MS),
                );
                assert!(service.push(entry).is_ok());
            },
            None,
        );
        rig.ask_service(main);
        let began = Instant::now();
        rig.run_until(BOUND, || false);
        let ran = began.elapsed();
        assert!(
            ran < BOUND,
            "the loop stopped by itself, before the test asked it"
        );
        assert!(
            ran >= Duration::from_millis(MS),
            "it stopped no sooner than its time: {ran:?}"
        );
        // A second run, every reserve made by the first: its stop by its time allocates nothing
        // on the conductor's thread.
        let began = Instant::now();
        let counted = counted_run(&mut rig);
        assert!(
            began.elapsed() >= Duration::from_millis(MS),
            "the second run counted its own time"
        );
        assert_eq!(
            counted, 0,
            "the conductor allocated in a run stopped by its time"
        );
    });
}

/// `frame.run.stop_after_ticks` counts the steps of the run: a second run plays as many again,
/// never stopped at once by the steps of the first.
#[test]
fn a_second_run_counts_its_own_steps() {
    within(|| {
        let (mut rig, main, _) = two_tracks_of(
            &[("frame", FrameRunSettings::DECL)],
            |service| write(service, FrameRunSettings::STOP_AFTER_TICKS_NAME, STEPS),
            None,
        );
        rig.ask_service(main);
        rig.run_until(BOUND, || false);
        let first = played(&rig, main);
        assert!(first >= STEPS, "the first run played its steps: {first}");
        // The second run, every reserve made by the first: its stop by its steps allocates
        // nothing on the conductor's thread.
        let counted = counted_run(&mut rig);
        assert_eq!(
            counted, 0,
            "the conductor allocated in a run stopped by its steps"
        );
        let second = played(&rig, main) - first;
        assert!(
            second >= STEPS,
            "the second run played its own steps: {second}"
        );
    });
}

/// `frame.run.stop_after_ms` counts from the start of the run, not from the cycle its value
/// came at: a value that comes past it stops the loop at once.
#[test]
fn a_run_counts_its_time_from_its_start() {
    within(|| {
        let hold = Arc::new(AtomicBool::new(true));
        let (mut rig, main, _) = two_tracks_served(
            &[("frame", FrameRunSettings::DECL)],
            (
                |service: &mut SettingsService| {
                    write(service, FrameRunSettings::STOP_AFTER_MS_NAME, LATE_MS);
                },
                None,
            ),
            &[StepSystem::core(&SECOND)],
            |rig, template| service_held(rig, template, true, &hold),
            |rig| service_graph(rig, ServiceTemplate::track()),
        );
        // The lot of service that carries the value is held out for `LATE`, the loop running.
        rig.ask_service(main);
        let release = Arc::clone(&hold);
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(LATE);
            release.store(false, Ordering::SeqCst);
        });
        let began = Instant::now();
        rig.run_until(BOUND, || false);
        let ran = began.elapsed();
        assert!(releaser.join().is_ok());
        assert!(ran >= LATE, "the value came after `LATE`: {ran:?}");
        assert!(
            ran < LATE + Duration::from_millis(LATE_MS),
            "the loop stopped once the value came, the run past it: {ran:?}"
        );
    });
}

/// Cycles called outside `run` say the end of the run in their report, once, and ask no stop:
/// a run after them plays its own steps.
#[test]
fn cycles_outside_the_run_say_its_end_and_ask_no_stop() {
    within(|| {
        let (mut rig, main, _) = two_tracks_of(
            &[("frame", FrameRunSettings::DECL)],
            |service| write(service, FrameRunSettings::STOP_AFTER_TICKS_NAME, STEPS),
            None,
        );
        let start = rig.conductor.time();
        let mut ended = 0;
        for step in 0..3 * STEPS {
            rig.ask_service(main);
            let at = start.saturating_add(NanoDuration(step * STEP_120));
            let back = t3dd_base::test_support::until_within(
                t3dd_base::test_support::TEST_WAIT_LIMIT,
                Duration::ZERO,
                &mut || {
                    ended += u32::from(rig.cycle(at).run_ended);
                    rig.conductor.in_flight() == 0
                },
            );
            assert!(back, "the lots came back");
        }
        assert!(
            played(&rig, main) >= 2 * STEPS,
            "the cycles played on past the end of the run"
        );
        assert!(ended >= 1, "the end of the run was said");
        let before = played(&rig, main);
        rig.run_until(BOUND, || false);
        let run = played(&rig, main) - before;
        assert!(run >= STEPS, "no stop was left for the run: {run}");
    });
}

/// The end of a run said once: the lots the stop takes back after it end nothing more, and a
/// cycle called after the run starts its own (`docs/design/frame.md` amendment 69 point 18).
#[test]
fn the_end_of_a_run_is_not_said_again_after_it() {
    within(|| {
        let (mut rig, main, _) = two_tracks_of(
            &[("frame", FrameRunSettings::DECL)],
            |service| write(service, FrameRunSettings::STOP_AFTER_TICKS_NAME, STEPS),
            None,
        );
        rig.ask_service(main);
        rig.run_until(BOUND, || false);
        assert!(played(&rig, main) >= STEPS);
        let at = rig.conductor.time();
        assert!(
            !rig.cycle(at).run_ended,
            "the end of the run before is not said again"
        );
    });
}
