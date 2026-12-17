//! The loop that stops by itself (`docs/design/frame.md` amendment 17 point 164):
//! `frame.run.stop_after_ticks` stops it once its main track played that many steps, read by the
//! conductor in the copies of the main track after a version; `frame.run.stop_after_ms` stops it
//! that long after its first cycle; at 0, it runs until it is told.

use std::time::{Duration, Instant};

use t3dd_frame::settings::FrameRunSettings;
use t3dd_settings::SettingValue;

use super::service::two_tracks_of;
use crate::l2_common::facts::named_session_write;
use crate::l2_common::within;

/// Fixed (test): the steps after which the loop stops.
const STEPS: u64 = 30;
/// Fixed (test): the milliseconds after which the loop stops.
const MS: u64 = 300;
/// Fixed (test): how long the test lets the loop run before it asks the stop itself.
const BOUND: Duration = Duration::from_secs(60);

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
    });
}
