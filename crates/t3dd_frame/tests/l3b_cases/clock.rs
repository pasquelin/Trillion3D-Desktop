//! The settings of the clock read track by track (`docs/design/frame.md` amendment 12 point
//! 64): node 1 reads the nine settings of scope `track` in the copies of the world of its track,
//! only at a boundary whose version moved one of their sets; on the return of the lot, the
//! conductor sets at once what takes effect at the next boundary, and keeps the rest for the
//! next lot of service of the track, whose node S6 reserves the ring that the steps pending
//! need, put in place once the slots of the ring before are home. The nine settings take effect
//! when the host starts, as declared: the tests say the host started again after each write.

use t3dd_base::{Nanos, TrackId};
use t3dd_frame::conductor::{FrameSettings, LotKind};
use t3dd_frame::service::ServiceTemplate;
use t3dd_frame::settings::{
    FrameLockstepSettings, FramePipelineSettings, FrameSimSettings, FrameTimeSettings,
    FrameVariableStepSettings,
};
use t3dd_settings::{ReloadTarget, Reloaded, SettingSetDecl, SettingValue, SettingsEntry};

use super::commands::project_write;
use super::trial::{TestSettings, add_served_track, service_graph};
use crate::l2_common::facts::session_write;
use crate::l2_common::settings::TRIAL_TRACK_SET;
use crate::l2_common::{Rig, STEP_120, within};

/// The five sets of the clock of a track, and one set beside them.
const SETS: [(&str, &SettingSetDecl); 6] = [
    ("frame", FrameTimeSettings::DECL),
    ("frame", FrameSimSettings::DECL),
    ("frame", FramePipelineSettings::DECL),
    ("frame", FrameVariableStepSettings::DECL),
    ("frame", FrameLockstepSettings::DECL),
    ("trial", &TRIAL_TRACK_SET),
];

/// A conductor of two tracks, `one` and `two`, born in the settings of `SETS`, whose graphs of
/// service are the frame's; the settings of the tests.
fn two_tracks() -> (Rig, TestSettings, TrackId, TrackId) {
    let mut rig = Rig::new(2, &FrameSettings::default());
    let mut settings = TestSettings::new(&SETS);
    let mut add = |rig: &mut Rig, name: &str| {
        let service = service_graph(rig, ServiceTemplate::track());
        let (track, _) = add_served_track(rig, name, &[], false, service);
        settings.born(rig, track, name);
        track
    };
    let one = add(&mut rig, "one");
    let two = add(&mut rig, "two");
    (rig, settings, one, two)
}

/// Writes `value` to `name` in the session (in the file of the project when `project`), a
/// setting taken when the host starts, then says the host started again: what makes the value
/// effective; the buffer of `track` goes in its mailbox, dated at its next step.
fn write_then_restart(
    settings: &mut TestSettings,
    rig: &mut Rig,
    track: TrackId,
    (name, value): (&str, SettingValue),
    project: bool,
) {
    // Pending until the host starts again: no version yet.
    let _ = settings.apply_with(|index, made| {
        if project {
            project_write(index, name, value, made)
        } else {
            session_write(name, value)
        }
    });
    settings.publish(rig, track, name, |_, _| {
        SettingsEntry::Reloaded(Reloaded {
            target: ReloadTarget::Host,
            module: None,
            track: None,
        })
    });
}

/// The speed of the clock of `track`.
fn speed(rig: &Rig, track: TrackId) -> Option<f64> {
    rig.conductor
        .tracks()
        .get(track)
        .map(|sim| sim.clock.real_anchor().speed.as_f64())
}

/// The lots of service `track` launched.
fn service_lots(rig: &Rig, track: TrackId) -> u64 {
    rig.conductor
        .track_lots(track)
        .map_or(0, |(lots, _)| lots[LotKind::Service.rank()])
}

/// Plays the steps `from..to` of the tracks, each at its instant from `start`.
fn play(rig: &mut Rig, start: Nanos, steps: core::ops::Range<u64>) {
    for step in steps {
        rig.settle(Nanos(start.0 + step * STEP_120));
    }
}

#[test]
fn track_reads_its_own_clock_settings() {
    within(|| {
        let (mut rig, mut settings, one, two) = two_tracks();
        let start = rig.conductor.time();
        play(&mut rig, start, 0..2);
        write_then_restart(
            &mut settings,
            &mut rig,
            one,
            ("frame.time_scale@one", SettingValue::Float(2.0)),
            false,
        );
        play(&mut rig, start, 2..4);
        assert_eq!(speed(&rig, one), Some(2.0));
        assert_eq!(speed(&rig, two), Some(1.0));
        let read = |rig: &mut Rig, track| rig.home_lot(track).boundary.clock_settings();
        assert_eq!(read(&mut rig, one).time_scale.as_f64(), 2.0);
        assert_eq!(read(&mut rig, two).time_scale.as_f64(), 1.0);
    });
}

#[test]
fn next_boundary_clock_settings_apply_at_lot_return() {
    within(|| {
        let (mut rig, mut settings, one, _) = two_tracks();
        let start = rig.conductor.time();
        play(&mut rig, start, 0..2);
        let served = service_lots(&rig, one);
        write_then_restart(
            &mut settings,
            &mut rig,
            one,
            ("frame.time_scale@one", SettingValue::Float(0.5)),
            false,
        );
        // One lot: the step that applied the version comes back, and its speed is set then,
        // without a lot of service.
        play(&mut rig, start, 2..3);
        assert_eq!(speed(&rig, one), Some(0.5));
        assert_eq!(service_lots(&rig, one), served);
        assert!(!rig.home_lot(one).wants_service);
    });
}

#[test]
fn clock_settings_read_only_on_change() {
    within(|| {
        let (mut rig, mut settings, one, _) = two_tracks();
        let start = rig.conductor.time();
        let reads = |rig: &mut Rig| rig.home_lot(one).boundary.clock_reads();
        play(&mut rig, start, 0..4);
        assert_eq!(reads(&mut rig), 0, "nothing changed: nothing read");
        // A version of another set: the clock is not read.
        settings.write(
            &mut rig,
            one,
            "trial.track.weight@one",
            SettingValue::Unsigned(3),
        );
        play(&mut rig, start, 4..6);
        assert_eq!(reads(&mut rig), 0);
        // A version of a set of the clock: read once, then never again while nothing changes.
        write_then_restart(
            &mut settings,
            &mut rig,
            one,
            ("frame.sim.backlog_lots@one", SettingValue::Unsigned(3)),
            false,
        );
        play(&mut rig, start, 6..12);
        assert_eq!(reads(&mut rig), 1);
    });
}

#[test]
fn slot_settings_wait_for_the_ring_reload() {
    within(|| {
        let (mut rig, mut settings, one, two) = two_tracks();
        let start = rig.conductor.time();
        play(&mut rig, start, 0..2);
        let pending = |rig: &Rig, track: TrackId| {
            rig.conductor
                .tracks()
                .get(track)
                .map(|sim| sim.clock.limits().max_pending_ticks)
        };
        let before = pending(&rig, one);
        let served = service_lots(&rig, one);
        write_then_restart(
            &mut settings,
            &mut rig,
            one,
            (
                "frame.pipeline.max_pending_ticks",
                SettingValue::Unsigned(5),
            ),
            true,
        );
        // The lot that applied the version comes back and asks for the lot of service of the
        // track, whose node S6 reserves the ring; the ring takes its place once the slots of
        // the one before are home, and the steps pending with it.
        play(&mut rig, start, 2..6);
        assert!(service_lots(&rig, one) > served);
        assert_eq!(pending(&rig, one), Some(5));
        assert_eq!(pending(&rig, two), before);
        assert_eq!(rig.conductor.status().clock_reloads_refused, 0);
    });
}
