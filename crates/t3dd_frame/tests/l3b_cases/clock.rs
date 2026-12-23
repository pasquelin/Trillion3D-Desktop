//! The settings of the clock read track by track (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.5): node 1 reads the
//! nine settings of scope `track` in the copies of the world of its track, only at a boundary
//! whose version moved one of their sets; on the return of the lot, the conductor sets at once
//! the three that take effect at the next boundary. The six others wait for the reload of the
//! ring or of the clock of the track: node S2 of the main track reads the values that wait, the
//! conductor has the next lot of service of the track reload with them — node S6 reserves the
//! ring that the steps pending need, put in place once the slots of the ring before are home —
//! then says the target reloaded, and the value becomes the running one. A reload the world
//! refuses at node S6 leaves the world, the clock and the ring as they were, and goes again with
//! the next lot of service.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use t3dd_base::test_support::allocations_of;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::name_key;
use t3dd_base::{HasErrorCode, NameKey, NanoDuration, Nanos, Rate, TickIndex, TrackId};
use t3dd_ecs::change::{VersionRange, WorldVersion};
use t3dd_frame::clock::{CatchupLimits, ClockMode, SimSpeed, StepMode};
use t3dd_frame::conductor::{
    FrameSettings, LotKind, MAIN_OUTPUT, NoServices, ServiceBundle, ServiceDemand, ServiceSource,
    TrackClockSettings,
};
use t3dd_frame::ring::FrameRing;
use t3dd_frame::service::{ServiceGraph, ServiceTemplate};
use t3dd_frame::settings::{
    FrameLockstepSettings, FramePipelineSettings, FrameSimSettings, FrameTimeSettings,
    FrameVariableStepSettings,
};
use t3dd_frame::step::StepSystem;
use t3dd_frame::track::TrackState;
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{Address, SettingSetDecl, SettingType, SettingValue, SettingsEntry, TrackName};
use t3dd_tasks::{ExclusiveOutcome, RunInput, TaskContext, TaskFault};

use super::STEPS_TO_SLEEP;
use super::boundary::AWAKE;
use super::commands::project_write;
use super::service::{
    pause, served, service_held, service_with_node, two_tracks_of, two_tracks_served,
    two_tracks_with,
};
use super::trial::{
    HOLD, HOLDER, SECOND, TestSettings, add_served_track, born_copies, install_copies, play,
    service_graph,
};
use crate::l2_common::facts::named_session_write;
use crate::l2_common::journal::journal_lines_after;
use crate::l2_common::settings::TrialTrack;
use crate::l2_common::{
    ImageProbe, ImageSeen, Rig, STEP_120, TestStage, cycle_with, first_step_time, image_graph, lot,
    service_lots, settle_but_held, wait_for, within, within_alone,
};
use t3dd_base::test_support::Lift;
use t3dd_settings::test_support::project_swap;

/// The five sets of the clock of a track, and one set beside them.
const SETS: [(&str, &SettingSetDecl); 6] = [
    ("frame", FrameTimeSettings::DECL),
    ("frame", FrameSimSettings::DECL),
    ("frame", FramePipelineSettings::DECL),
    ("frame", FrameVariableStepSettings::DECL),
    ("frame", FrameLockstepSettings::DECL),
    ("trial", TrialTrack::DECL),
];

/// A conductor of two tracks, `one` and `two`, born in the settings of `SETS`, kept awake so
/// that they play each step, whose graphs of service are the frame's; the settings of the
/// tests, which give versions to the tracks without a lot of service.
fn two_tracks_born() -> (Rig, TestSettings, TrackId, TrackId) {
    let mut rig = Rig::new(2, &FrameSettings::default());
    let mut settings = TestSettings::new(&SETS);
    let mut add = |rig: &mut Rig, name: &str| {
        let service = service_graph(rig, ServiceTemplate::track());
        let (track, _) = add_served_track(rig, name, &[StepSystem::core(&AWAKE)], false, service);
        settings.born(rig, track, name);
        track
    };
    let one = add(&mut rig, "one");
    let two = add(&mut rig, "two");
    (rig, settings, one, two)
}

/// The speed of the clock of `track`.
fn speed(rig: &Rig, track: TrackId) -> Option<f64> {
    rig.conductor
        .tracks()
        .get(track)
        .map(|sim| sim.clock.real_anchor().speed.as_f64())
}

/// The bounds of catching up of the clock of `track`.
fn limits(rig: &Rig, track: TrackId) -> Option<CatchupLimits> {
    rig.conductor
        .tracks()
        .get(track)
        .map(|sim| sim.clock.limits())
}

#[test]
fn track_reads_its_own_clock_settings() {
    within(|| {
        let (mut rig, mut settings, one, two) = two_tracks_born();
        let start = rig.conductor.time();
        play(&mut rig, start, 0..2);
        settings.write(
            &mut rig,
            one,
            "frame.time_scale@one",
            SettingValue::Float(2.0),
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
        let (mut rig, mut settings, one, _) = two_tracks_born();
        let start = rig.conductor.time();
        play(&mut rig, start, 0..2);
        let lots = service_lots(&rig, one);
        settings.write(
            &mut rig,
            one,
            "frame.time_scale@one",
            SettingValue::Float(0.5),
        );
        // One lot: the step that applied the version comes back, and its speed is set then,
        // without a lot of service.
        play(&mut rig, start, 2..3);
        assert_eq!(speed(&rig, one), Some(0.5));
        assert_eq!(service_lots(&rig, one), lots);
        assert!(!rig.home_lot(one).wants_service);
    });
}

#[test]
fn clock_settings_read_only_on_change() {
    within(|| {
        let (mut rig, mut settings, one, _) = two_tracks_born();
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
        settings.write(
            &mut rig,
            one,
            "frame.time_scale@one",
            SettingValue::Float(1.5),
        );
        play(&mut rig, start, 6..12);
        assert_eq!(reads(&mut rig), 1);
    });
}

/// A conductor whose main track carries the settings service of `SETS`, a value `value`
/// written to `name` before its first lot of service (in the file of the project when
/// `project`, else in the session), and a second track: the rig, the main track, the second.
fn written(name: &str, value: SettingValue, project: bool) -> (Rig, TrackId, TrackId) {
    two_tracks_of(
        &SETS,
        |service| {
            let entry = if project {
                project_write(service.registry().decl_index(), name, value, 1)
            } else {
                named_session_write(name, value)
            };
            assert!(service.push(entry).is_ok());
        },
        None,
    )
}

/// The running value of `name` for `track`, as the settings service of the main track says.
fn running(rig: &mut Rig, track: TrackId, name: &str) -> Option<SettingValue> {
    running_at(rig, Address::Track(TrackName::Id(track)), name)
}

/// The running value of `name` at `address`, as the settings service of the main track says.
pub(super) fn running_at(rig: &mut Rig, address: Address, name: &str) -> Option<SettingValue> {
    let service = rig
        .conductor
        .main_service_load()
        .and_then(|load| load.settings.as_deref())?;
    let registry = service.registry();
    let key = match registry.decl_index().lookup(name) {
        t3dd_settings::Lookup::Found { key, .. } => key,
        _ => return None,
    };
    registry.running(key, address).cloned()
}

/// The clock every track reads by default, `change` made to it.
fn clock_with(change: impl FnOnce(&mut TrackClockSettings)) -> TrackClockSettings {
    let mut clock = FrameSettings::default().track_clock;
    change(&mut clock);
    clock
}

#[test]
fn clock_settings_take_effect_as_declared() {
    within(|| {
        let rate = Rate::whole(120);
        // At the next boundary of each track: the speed, the bounds of a variable step.
        let cases: [(&str, SettingValue, bool); 3] = [
            (
                FrameTimeSettings::TIME_SCALE_NAME,
                SettingValue::Float(2.0),
                false,
            ),
            (
                FrameVariableStepSettings::MIN_STEP_FRACTION_NAME,
                SettingValue::Unsigned(8),
                true,
            ),
            (
                FrameVariableStepSettings::MAX_STEP_TICKS_NAME,
                SettingValue::Unsigned(3),
                true,
            ),
        ];
        for (name, value, project) in cases {
            let (mut rig, main, other) = written(name, value.clone(), project);
            let start = rig.conductor.time();
            served(&mut rig, &[main], start, 0..4);
            let clock = rig.home_lot(other).boundary.clock_settings();
            let taken = match name {
                FrameTimeSettings::TIME_SCALE_NAME => speed(&rig, other) == value.as_float(),
                FrameVariableStepSettings::MIN_STEP_FRACTION_NAME => {
                    Some(u64::from(clock.min_step_fraction.get())) == value.as_unsigned()
                }
                _ => clock.max_step_ticks.map(u64::from) == value.as_unsigned(),
            };
            assert!(taken, "{name}");
            assert_eq!(running(&mut rig, other, name), Some(value), "{name}");
        }
        // With the ring or the clock of the track, at its next lot of service: the bounds of
        // catching up, the steps pending, the steps per image.
        let reloaded: [(&str, u64, TrackClockSettings); 6] = [
            (
                FrameSimSettings::CATCHUP_SPAN_MS_NAME,
                200,
                clock_with(|clock| clock.catchup_span_ms = 200),
            ),
            (
                FrameSimSettings::MAX_TICKS_PER_JOB_NAME,
                4,
                clock_with(|clock| clock.max_ticks_per_job = Some(4)),
            ),
            (
                FrameSimSettings::MAX_BACKLOG_TICKS_NAME,
                30,
                clock_with(|clock| clock.max_backlog_ticks = Some(30)),
            ),
            (
                FrameSimSettings::BACKLOG_LOTS_NAME,
                4,
                clock_with(|clock| clock.backlog_lots = 4),
            ),
            (
                FramePipelineSettings::MAX_PENDING_TICKS_NAME,
                5,
                clock_with(|clock| clock.max_pending_ticks = Some(5)),
            ),
            (
                FrameLockstepSettings::SUBSTEPS_NAME,
                3,
                clock_with(|clock| clock.lockstep_substeps = Some(3)),
            ),
        ];
        for (name, value, wanted) in reloaded {
            let (mut rig, main, other) = written(name, SettingValue::Unsigned(value), true);
            let before = service_lots(&rig, other);
            let start = rig.conductor.time();
            served(&mut rig, &[main], start, 0..8);
            let sim = rig.conductor.tracks().get(other);
            let wanted_limits = wanted.catchup_limits(rate);
            assert_eq!(
                sim.map(|sim| sim.clock.limits()),
                Some(wanted_limits),
                "{name}"
            );
            if name == FrameLockstepSettings::SUBSTEPS_NAME {
                assert_eq!(sim.map(|sim| sim.clock.lockstep_substeps()), Some(3));
            }
            // Its own lot of service reloaded it, and the value runs.
            assert!(service_lots(&rig, other) > before, "{name}");
            assert_eq!(
                running(&mut rig, other, name),
                Some(SettingValue::Unsigned(value)),
                "{name}"
            );
            assert_eq!(
                rig.conductor.status().events.clock_reloads_refused,
                0,
                "{name}"
            );
        }
    });
}

#[test]
fn a_track_keeps_its_own_substeps_when_a_stage_is_added() {
    within(|| {
        // The steps per image of the second track set to 3 for it, where every track reads
        // `auto` (2 steps of 1/120 s per image of 1/60 s).
        let name = FrameLockstepSettings::SUBSTEPS_NAME;
        let (mut rig, main, other) = written(name, SettingValue::Unsigned(3), true);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = image_graph(&rig.scheduler, &images);
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, start));
        served(&mut rig, &[main], start, 0..8);
        assert_eq!(substeps_of(&rig, other), Some(3));
        let read = rig.home_lot(other).boundary.clock_settings();
        assert_eq!(read.lockstep_substeps, Some(3), "read in its copies");
        // In lockstep, a stage added: the steps per image follow the phase master, as the
        // track reads them.
        let now = rig.conductor.time();
        rig.sim_mut(other).clock.set_mode(ClockMode::Lockstep, now);
        let graph = image_graph(&rig.scheduler, &images);
        rig.add_stage(name_key("side"), TestStage::new(graph, 30, start));
        assert_eq!(substeps_of(&rig, other), Some(3));
    });
}

/// The steps per image of `track`.
fn substeps_of(rig: &Rig, track: TrackId) -> Option<u32> {
    rig.conductor
        .tracks()
        .get(track)
        .map(|sim| sim.clock.lockstep_substeps())
}

/// Adds to `rig` the stage `name`, `hz` images a second from the time of the conductor, its
/// images seen by `images`.
fn image_stage(rig: &mut Rig, name: NameKey, hz: u32, images: &Arc<ImageProbe>) {
    let start = rig.conductor.time();
    let graph = image_graph(&rig.scheduler, images);
    rig.add_stage(name, TestStage::new(graph, hz, start));
}

/// Puts `track` of `rig` in lockstep under a first phase master of 60 images a second: its steps
/// of 1/120 s, `auto`, are 2 per image.
fn in_lockstep_at_60(rig: &mut Rig, track: TrackId, images: &Arc<ImageProbe>) {
    let start = rig.conductor.time();
    rig.sim_mut(track)
        .clock
        .set_mode(ClockMode::Lockstep, start);
    image_stage(rig, name_key("first"), 60, images);
    assert_eq!(substeps_of(rig, track), Some(2));
}

/// A track in lockstep that reads `auto`, whose reload, made under the first master, waits at
/// home, refused by its world: the new master gives it 4 steps per image at once, and the reload
/// that waited, made for 2, is never applied over them.
#[test]
fn master_moved_with_a_reload_waiting() {
    within(|| {
        let open = Arc::new(AtomicBool::new(false));
        let (mut rig, main, track) = two_tracks_with(
            &SETS,
            |service| {
                let index = service.registry().decl_index();
                let entry = project_write(
                    index,
                    FrameSimSettings::MAX_BACKLOG_TICKS_NAME,
                    SettingValue::Unsigned(30),
                    1,
                );
                assert!(service.push(entry).is_ok());
            },
            None,
            &[StepSystem::core(&SECOND)],
            |rig| service_opening_a_step(rig, &open),
        );
        // Paused: no lot of steps meets the step its lot of service leaves open.
        pause(&mut rig, track);
        let images = Arc::new(ImageProbe::default());
        in_lockstep_at_60(&mut rig, track, &images);
        open.store(true, Ordering::Release);
        rig.ask_service(main);
        // The track paused paces nothing: the master follows its cadence, and the conductor rests.
        let at = rig.conductor.time();
        rig.settle(at);
        assert_eq!(rig.conductor.status().events.clock_reloads_refused, 1);
        // The main output, 30 images a second, becomes the phase master.
        image_stage(&mut rig, MAIN_OUTPUT, 30, &images);
        assert_eq!(substeps_of(&rig, track), Some(4));
        // The next lot of service of the track reloads its clock under the new master.
        open.store(false, Ordering::Release);
        rig.ask_service(track);
        rig.settle(at);
        assert_eq!(
            limits(&rig, track).map(|limits| limits.max_backlog_ticks),
            Some(30)
        );
        assert_eq!(substeps_of(&rig, track), Some(4));
    });
}

/// A track in lockstep that reads `auto`, whose lot of steps is out when the new master comes:
/// it takes its 4 steps per image when that lot comes back, before any lot of service.
#[test]
fn master_moved_with_steps_out() {
    within(|| {
        let (mut rig, _, track) = two_tracks_with(
            &SETS,
            |_| {},
            None,
            &[StepSystem::core(&SECOND), StepSystem::core(&HOLDER)],
            |rig| service_graph(rig, ServiceTemplate::track()),
        );
        let images = Arc::new(ImageProbe::default());
        in_lockstep_at_60(&mut rig, track, &images);
        let start = rig.conductor.time();
        let served_before = service_lots(&rig, track);
        let mut step = 0;
        {
            let _held = Lift::holding(&HOLD);
            wait_for("a lot of steps of the track out", || {
                step += 1;
                rig.cycle(start.saturating_add(NanoDuration(step * STEP_120)));
                // No lot of service launched: the lot out is a lot of steps.
                assert_eq!(
                    service_lots(&rig, track),
                    served_before,
                    "a lot of service out"
                );
                rig.conductor.in_flight_of(track)
            });
            image_stage(&mut rig, MAIN_OUTPUT, 30, &images);
            assert_eq!(substeps_of(&rig, track), Some(2), "out: followed when back");
        }
        let at = start.saturating_add(NanoDuration(step * STEP_120));
        wait_for("the lot of steps of the track back", || {
            rig.cycle(at);
            !rig.conductor.in_flight_of(track) || service_lots(&rig, track) > served_before
        });
        assert_eq!(substeps_of(&rig, track), Some(4));
    });
}

#[test]
fn slot_settings_wait_for_the_ring_reload() {
    within(|| {
        let (mut rig, main, other) = written(
            FramePipelineSettings::MAX_PENDING_TICKS_NAME,
            SettingValue::Unsigned(5),
            true,
        );
        let pending = |rig: &Rig, track: TrackId| {
            rig.conductor
                .tracks()
                .get(track)
                .map(|sim| sim.clock.limits().max_pending_ticks)
        };
        let before = pending(&rig, other);
        let served_before = service_lots(&rig, other);
        let start = rig.conductor.time();
        // The lot of service of the main track reads the value that waits; the lot of service
        // of the track that follows reserves the ring at node S6; the ring takes its place once
        // the slots of the one before are home, and the steps pending with it.
        served(&mut rig, &[main], start, 0..6);
        assert_ne!(before, Some(5));
        assert_eq!(pending(&rig, other), Some(5));
        assert!(service_lots(&rig, other) > served_before);
        assert_eq!(rig.conductor.status().events.clock_reloads_refused, 0);
    });
}

/// The reloads of the ring and of the clock a test counts, the first one included: the lists
/// they fill have their room from the moment the tracks were added.
const RELOADS_COUNTED: u64 = 6;

/// The steps served for each reload of the ring: it takes three (the lot of service of the main
/// track that reads the value, the lot of service of the track that reserves the ring, the step
/// that puts it in place); the others are the margin of the test.
const RELOAD_STEPS: u64 = 6;

/// Writes, reload after reload, a new count of steps pending and of steps per image for every
/// track, which reload both the ring and the clock of each, and serves the main track `main` from
/// the step `first` of `start`, until each of `tracks` runs them: none of these cycles allocates
/// on the conductor, the first reload included.
fn reloads_allocate_nothing(
    rig: &mut Rig,
    main: TrackId,
    tracks: &[TrackId],
    start: Nanos,
    first: u64,
) {
    let mut step = first;
    // No track nor stage added between them: only the reloads retire rings. The new ring is
    // reserved by node S6, on a worker; the conductor only keeps the rings it retires.
    for round in 0..RELOADS_COUNTED {
        let (pending, substeps) = if round % 2 == 0 { (6, 2) } else { (5, 3) };
        let service = super::home_settings::home_settings(rig);
        let entry = project_swap(
            service.registry().decl_index(),
            &[
                (
                    FramePipelineSettings::MAX_PENDING_TICKS_NAME,
                    SettingValue::Unsigned(pending),
                ),
                (
                    FrameLockstepSettings::SUBSTEPS_NAME,
                    SettingValue::Unsigned(substeps),
                ),
            ],
            round + 1,
        );
        assert!(service.push(entry).is_ok());
        let steps = step..step + RELOAD_STEPS;
        step += RELOAD_STEPS;
        let allocations = allocations_of!(|| {
            served(rig, &[main], start, steps);
        });
        assert_eq!(
            allocations, 0,
            "the conductor allocated while it reloaded, reload {round}"
        );
        for &track in tracks {
            let held = limits(rig, track).map(|limits| u64::from(limits.max_pending_ticks));
            assert_eq!(held, Some(pending), "reload {round}");
            assert_eq!(
                running(rig, track, FrameLockstepSettings::SUBSTEPS_NAME),
                Some(SettingValue::Unsigned(substeps)),
                "reload {round}"
            );
        }
    }
}

#[test]
fn ring_reloads_allocate_nothing_on_the_conductor() {
    within(|| {
        let (mut rig, main, other) = two_tracks_of(&SETS, |_| {}, None);
        let start = rig.conductor.time();
        reloads_allocate_nothing(&mut rig, main, &[main, other], start, 0);
    });
}

#[test]
fn reloads_after_tracks_added_while_the_main_lot_is_out_allocate_nothing() {
    within(|| {
        let hold = Arc::new(AtomicBool::new(false));
        let (mut rig, main, other) = two_tracks_served(
            &SETS,
            (|_: &mut SettingsService| {}, None),
            &[StepSystem::core(&SECOND)],
            |rig, template| service_held(rig, template, true, &hold),
            |rig| service_graph(rig, ServiceTemplate::track()),
        );
        let start = rig.conductor.time();
        let at = start.saturating_add(NanoDuration(2 * STEP_120));
        play(&mut rig, start, 0..2);
        let mut tracks = vec![main, other];
        let mut names = Vec::new();
        {
            let _held = Lift::holding(&hold);
            let lots = service_lots(&rig, main);
            rig.ask_service(main);
            wait_for("the lot of service of the main track out", || {
                rig.cycle(at);
                service_lots(&rig, main) > lots
            });
            // Tracks added while the main service state is out, until the table of the tracks
            // grows past its first room and the tracks fill the new one: the lists of reloads
            // take theirs in exchange at its return.
            let room = rig.conductor.tracks().capacity();
            let limit = rig.conductor.tracks().limit();
            while (tracks.len() < rig.conductor.tracks().capacity() || tracks.len() <= room)
                && tracks.len() < limit
            {
                let name = format!("added{}", tracks.len());
                let service = service_graph(&rig, ServiceTemplate::track());
                let label = format!("l3b.{name}");
                let (track, _) = add_served_track(
                    &mut rig,
                    &label,
                    &[StepSystem::core(&SECOND)],
                    false,
                    service,
                );
                tracks.push(track);
                names.push(name);
            }
            assert!(
                rig.conductor.tracks().capacity() > room,
                "the table of the tracks grew while the main lot was out"
            );
        }
        // Home: the tracks added are born in the settings service.
        rig.settle(at);
        assert!(!rig.conductor.in_flight_of(main));
        for (&track, name) in tracks[2..].iter().zip(&names) {
            let service = super::home_settings::home_settings(&mut rig);
            let copies = born_copies(service, track, name);
            let index = service.registry().decl_index().clone();
            install_copies(&mut rig, track, copies, &index);
        }
        reloads_allocate_nothing(&mut rig, main, &tracks, start, 2);
    });
}

#[test]
fn a_reload_said_leaves_with_the_first_main_lot_launched_after_a_refusal() {
    within(|| {
        let name = FramePipelineSettings::MAX_PENDING_TICKS_NAME;
        let hold = Arc::new(AtomicBool::new(false));
        let (mut rig, main, other) = two_tracks_with(
            &SETS,
            |service| {
                let entry = project_write(
                    service.registry().decl_index(),
                    name,
                    SettingValue::Unsigned(5),
                    1,
                );
                assert!(service.push(entry).is_ok());
            },
            None,
            &[StepSystem::core(&SECOND)],
            |rig| service_held(rig, ServiceTemplate::track(), false, &hold),
        );
        let start = rig.conductor.time();
        let five = Some(SettingValue::Unsigned(5));
        let refused = |rig: &Rig| rig.conductor.status().run_refused[LotKind::Service.rank()];
        let (slot, graph) = {
            // The lot of service of the main track reads the value that waits; the lot of service
            // of the track leaves with the reload of its ring, held.
            let _held = Lift::holding(&hold);
            rig.ask_service(main);
            wait_for("the reload of the ring out", || {
                rig.cycle(start);
                rig.conductor.in_flight_of(other) && !rig.conductor.in_flight_of(main)
            });
            // The graph of service of the main track out of its slot: each launch of its lot of
            // service is refused, by construction.
            let Some(slot) = rig.conductor.track_slots(main).map(|slots| slots.service) else {
                panic!("the slots of the main track");
            };
            let Ok(Some(graph)) = rig.scheduler.clear_graph(slot) else {
                panic!("the graph of service of the main track taken out");
            };
            (slot, graph)
        };
        // The ring reloaded and put in place: the conductor says it reloaded.
        let mut step = 0;
        let mut before_place = refused(&rig);
        while !five_pending(&rig, other) && step < CATCH_STEPS {
            before_place = refused(&rig);
            step += 1;
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        assert!(five_pending(&rig, other), "the ring took its place");
        // The lot of the main track that would push it is refused, once the ring is in place.
        let placed = step;
        while refused(&rig) == before_place && step < placed + CATCH_STEPS {
            step += 1;
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        assert!(
            refused(&rig) > before_place,
            "the lot of the main track refused after the ring took its place"
        );
        assert_ne!(running(&mut rig, other, name), five);
        // The graph back in its slot: the first lot of the main track launched pushes what was
        // said reloaded, and no lot follows it for that.
        let lots = service_lots(&rig, main);
        assert!(rig.scheduler.install_graph(slot, graph).is_ok());
        rig.settle(start.saturating_add(NanoDuration((step + 1) * STEP_120)));
        assert_eq!(
            service_lots(&rig, main),
            lots + 1,
            "one lot of the main track"
        );
        assert_eq!(running(&mut rig, other, name), five);
    });
}

#[test]
fn a_reload_is_running_once_the_ring_is_in_place() {
    within(|| {
        let name = FramePipelineSettings::MAX_PENDING_TICKS_NAME;
        let (mut rig, main, other) = written(name, SettingValue::Unsigned(5), true);
        let start = rig.conductor.time();
        let five = Some(SettingValue::Unsigned(5));
        assert_ne!(running(&mut rig, other, name), five);
        let in_place = |rig: &Rig| {
            rig.conductor
                .tracks()
                .get(other)
                .is_some_and(|sim| sim.clock.limits().max_pending_ticks == 5)
        };
        // A stage whose images take the slots of the rings: a few steps go through it.
        let images = Arc::new(ImageProbe::default());
        let graph = image_graph(&rig.scheduler, &images);
        let output = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        play(&mut rig, start, 0..3);
        // The track pauses, a slot of its ring published; the next image takes it and is held.
        pause(&mut rig, other);
        let held = Lift::holding(&images.hold);
        let at = start.saturating_add(NanoDuration(3 * STEP_120));
        // The lot of service of the main track reads the value that waits; the lot of service
        // of the track reserves the ring, which cannot take its place while a slot is out.
        let reserved = service_lots(&rig, other);
        rig.ask_service(main);
        settle_but_held(&mut rig, at, output, &images);
        assert!(
            service_lots(&rig, other) > reserved,
            "the ring was reserved"
        );
        // A lot of service of the main track after it says nothing reloaded.
        rig.ask_service(main);
        settle_but_held(&mut rig, at, output, &images);
        assert!(!in_place(&rig));
        assert_ne!(
            running(&mut rig, other, name),
            five,
            "running before the ring is in place"
        );
        // The image comes back, the next ones read the slots left: the ring takes its place
        // once all of them are home, and the value runs then, never before.
        drop(held);
        let mut runs = false;
        for step in 3..3 + CATCH_STEPS {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
            runs = running(&mut rig, other, name) == five;
            assert!(
                in_place(&rig) || !runs,
                "running before the ring is in place"
            );
            if runs {
                break;
            }
        }
        assert!(runs, "the value never ran");
    });
}

/// `frame.sim.max_ticks_per_job` raised in play, by the session as `setting.set` writes it: the
/// track plays under the bound before while a slot of its ring is out, and under the new one from
/// the instant the ring is in place, the value running then and never before. The lag kept,
/// `frame.sim.max_backlog_ticks`, raised with it, is in force on the clock while the slot is still
/// out.
#[test]
fn a_raised_job_cap_waits_for_the_ring() {
    within(|| {
        let name = FrameSimSettings::MAX_TICKS_PER_JOB_NAME;
        let (mut rig, main, other) = two_tracks_of(&SETS, |_| {}, None);
        let start = rig.conductor.time();
        let cap = |rig: &Rig| limits(rig, other).map_or(0, |limits| limits.max_ticks_per_job);
        let slot_steps =
            |rig: &Rig| limits(rig, other).map_or(0, |limits| limits.max_pending_ticks);
        let images = Arc::new(ImageProbe::default());
        let graph = image_graph(&rig.scheduler, &images);
        let output = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        play(&mut rig, start, 0..3);
        let before = cap(&rig);
        let raised = before.max(slot_steps(&rig)) + 1;
        let value = SettingValue::Unsigned(u64::from(raised));
        let wanted = Some(value.clone());
        // The track pauses, a slot of its ring published; the next image takes it and is held.
        pause(&mut rig, other);
        let held = Lift::holding(&images.hold);
        let at = start.saturating_add(NanoDuration(3 * STEP_120));
        let backlog = |rig: &Rig| limits(rig, other).map_or(0, |limits| limits.max_backlog_ticks);
        let lag_kept = backlog(&rig) + 1;
        for (name, value) in [
            (name, value),
            (
                FrameSimSettings::MAX_BACKLOG_TICKS_NAME,
                SettingValue::Unsigned(u64::from(lag_kept)),
            ),
        ] {
            let entry = named_session_write(name, value);
            assert!(
                super::home_settings::home_settings(&mut rig)
                    .push(entry)
                    .is_ok()
            );
        }
        for _ in 0..2 {
            rig.ask_service(main);
            settle_but_held(&mut rig, at, output, &images);
        }
        assert_eq!(cap(&rig), before, "in force before the ring is in place");
        assert_eq!(backlog(&rig), lag_kept, "the lag kept waits for the ring");
        assert_ne!(running(&mut rig, other, name), wanted);
        drop(held);
        let mut runs = false;
        for step in 3..3 + CATCH_STEPS {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
            runs = running(&mut rig, other, name) == wanted;
            assert!(
                cap(&rig) == raised || !runs,
                "running before the ring is in place"
            );
            if runs {
                break;
            }
        }
        assert!(runs, "the value never ran");
    });
}

/// The steps a test of the ring plays at most once the slots of its ring may come home: past
/// them, the value never ran.
const CATCH_STEPS: u64 = 16;

#[test]
fn a_stage_added_while_a_ring_reload_waits_or_is_out_loses_nothing() {
    within(|| {
        stage_added_while_a_ring_reload_waits();
        stage_added_while_a_ring_reload_is_out();
    });
}

/// The rings of `track` and of `main`, the track whose reload never waited, alike: as many
/// slots, the same order of the stages.
fn rings_alike(rig: &Rig, track: TrackId, main: TrackId) {
    let shape = |track| {
        rig.conductor
            .ring(track)
            .map(|ring| (ring.slots(), ring.order()))
    };
    assert!(shape(track).is_some());
    assert_eq!(shape(track), shape(main));
}

/// The steps pending of `track` are 5: its ring is in place.
fn five_pending(rig: &Rig, track: TrackId) -> bool {
    limits(rig, track).is_some_and(|limits| limits.max_pending_ticks == 5)
}

/// The reload of a ring of 5 steps pending waits at home, refused by the world of the track, when
/// the second stage comes: the ring put in place has the slots and the order of the two stages.
fn stage_added_while_a_ring_reload_waits() {
    let open = Arc::new(AtomicBool::new(false));
    let (mut rig, main, track) = two_tracks_with(
        &SETS,
        |service| {
            let values = [
                (
                    FrameSimSettings::MAX_BACKLOG_TICKS_NAME,
                    SettingValue::Unsigned(30),
                ),
                (
                    FramePipelineSettings::MAX_PENDING_TICKS_NAME,
                    SettingValue::Unsigned(5),
                ),
            ];
            let entry = project_swap(service.registry().decl_index(), &values, 1);
            assert!(service.push(entry).is_ok());
        },
        None,
        &[StepSystem::core(&SECOND)],
        |rig| service_opening_a_step(rig, &open),
    );
    // Paused: no lot of steps meets the step its lot of service leaves open.
    pause(&mut rig, track);
    let images = Arc::new(ImageProbe::default());
    image_stage(&mut rig, MAIN_OUTPUT, 60, &images);
    open.store(true, Ordering::Release);
    rig.ask_service(main);
    let at = rig.conductor.time();
    rig.settle(at);
    assert_eq!(
        rig.conductor.status().events.clock_reloads_refused,
        1,
        "the reload waits"
    );
    image_stage(&mut rig, name_key("side"), 30, &images);
    open.store(false, Ordering::Release);
    rig.ask_service(track);
    rig.settle(at);
    assert!(five_pending(&rig, track));
    rings_alike(&rig, track, main);
}

/// The reload of a ring of 5 steps pending is out in the lot of service of the track, held, when
/// the second stage comes: the ring put in place has the slots and the order of the two stages,
/// and both stages take the steps of the track.
fn stage_added_while_a_ring_reload_is_out() {
    let hold = Arc::new(AtomicBool::new(false));
    let (mut rig, main, track) = two_tracks_with(
        &SETS,
        |_| {},
        None,
        &[StepSystem::core(&AWAKE)],
        |rig| service_held(rig, ServiceTemplate::track(), false, &hold),
    );
    let first = Arc::new(ImageProbe::default());
    let second = Arc::new(ImageProbe::default());
    image_stage(&mut rig, MAIN_OUTPUT, 60, &first);
    let start = rig.conductor.time();
    served(&mut rig, &[main, track], start, 0..2);
    let at = start.saturating_add(NanoDuration(2 * STEP_120));
    let served_before = service_lots(&rig, track);
    {
        let _held = Lift::holding(&hold);
        write_project(
            &mut rig,
            FramePipelineSettings::MAX_PENDING_TICKS_NAME,
            5,
            1,
        );
        // The lot of service of the main track reads the value that waits; the lot of service of
        // the track leaves with the reload, held before node S6 reserves its ring.
        serve_main(&mut rig, main, at);
        wait_for(
            "the lot of service of the track out with its reload",
            || {
                rig.cycle(at);
                service_lots(&rig, track) > served_before && rig.conductor.in_flight_of(track)
            },
        );
        image_stage(&mut rig, name_key("side"), 30, &second);
    }
    // Paused, its slots come home through the images: the ring takes its place then.
    pause(&mut rig, track);
    let mut step = 2;
    while !five_pending(&rig, track) && step < 2 + CATCH_STEPS {
        step += 1;
        rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
    }
    assert!(five_pending(&rig, track), "the ring never took its place");
    assert_eq!(
        service_lots(&rig, track),
        served_before + 1,
        "reloaded by the lot that was out"
    );
    rings_alike(&rig, track, main);
    let taken = |probe: &ImageProbe| {
        probe
            .images
            .locked()
            .iter()
            .map(ImageSeen::ticks)
            .sum::<u32>()
    };
    let before = [taken(&first), taken(&second)];
    let now = rig.conductor.time();
    rig.sim_mut(track).resume(now);
    play(&mut rig, start, step + 1..step + 1 + CATCH_STEPS);
    assert!(taken(&first) > before[0] && taken(&second) > before[1]);
}

/// The graph of service of a track, the frame's, after a node that, while `open` holds, opens
/// a step on the world of the lot, and otherwise leaves the step it opened: node S6 then finds
/// the world inside a step, and the world refuses the facts of the step.
fn service_opening_a_step(rig: &Rig, open: &Arc<AtomicBool>) -> ServiceGraph {
    let open = Arc::clone(open);
    service_with_node(
        rig,
        ServiceTemplate::track(),
        0,
        false,
        move |ctx: &TaskContext<'_>, input: &mut dyn RunInput| {
            let lot = lot(input);
            let time = first_step_time(lot);
            let world = &mut lot.world;
            if !open.load(Ordering::Acquire) {
                world.abandon_step();
            } else if world.step().is_none() {
                // As node 1 opens a step: one version past the boundary, at the step of the lot.
                let version = ctx.version();
                let step = VersionRange {
                    start: WorldVersion(version.saturating_add(1)),
                    end: WorldVersion(version.saturating_add(2)),
                };
                world
                    .open_step(step, time)
                    .map_err(|error| TaskFault { code: error.code() })?;
            }
            Ok(ExclusiveOutcome::Continue)
        },
    )
}

/// Cycles at `at` until the main track of `rig` played one more lot of service and is home
/// again, asked for whenever it is home.
fn serve_main(rig: &mut Rig, main: TrackId, at: Nanos) {
    let wanted = service_lots(rig, main) + 1;
    wait_for("a lot of service of the main track", || {
        if service_lots(rig, main) >= wanted && !rig.conductor.in_flight_of(main) {
            return true;
        }
        rig.ask_service(main);
        rig.cycle(at);
        false
    });
}

/// The setting the tests of the waits write: reloaded with the ring of the track.
const LOTS: &str = "frame.sim.backlog_lots@other";

/// The bounds of catching up of a track: before the writes, once its first lot of service
/// after them came back, and once it played and was served after that; the lots of service the
/// track asked for itself once home, to reload what waits; the reloads of its clock the
/// conductor put in place from the writes to the end, the ring among them; and the value of the
/// setting the settings service says runs then.
struct Written {
    before: Option<CatchupLimits>,
    first: Option<CatchupLimits>,
    last: Option<CatchupLimits>,
    reloads: u64,
    clock_reloads: u64,
    running: u64,
}

/// Two lots of service of the main track write `values` in turn to `frame.sim.backlog_lots` of
/// the second track while the lot of service of that track is out, held; then the track comes
/// home and plays, served.
fn written_while_out(values: [u32; 2]) -> Written {
    let hold = Arc::new(AtomicBool::new(false));
    let (mut rig, main, other) = two_tracks_with(
        &SETS,
        |_| {},
        None,
        &[StepSystem::core(&SECOND)],
        |rig| service_held(rig, ServiceTemplate::track(), false, &hold),
    );
    let start = rig.conductor.time();
    play(&mut rig, start, 0..2);
    let before = limits(&rig, other);
    let clock_reloads = |rig: &Rig| rig.conductor.status().events.clock_reloads;
    let reloaded_before = clock_reloads(&rig);
    let at = start.saturating_add(NanoDuration(2 * STEP_120));
    {
        let _held = Lift::holding(&hold);
        rig.ask_service(other);
        wait_for("the lot of service of the second track out", || {
            rig.cycle(at);
            rig.conductor.in_flight_of(other)
        });
        for value in values {
            let write = named_session_write(LOTS, SettingValue::Unsigned(u64::from(value)));
            assert!(
                super::home_settings::home_settings(&mut rig)
                    .push(write)
                    .is_ok()
            );
            serve_main(&mut rig, main, at);
            assert!(rig.conductor.in_flight_of(other), "still out");
        }
    }
    // Home: the lot of service that follows takes what waits, if anything does.
    let home = service_lots(&rig, other);
    rig.settle(at);
    let reloads = service_lots(&rig, other) - home;
    let first = limits(&rig, other);
    served(&mut rig, &[main, other], start, 3..8);
    let running = running(&mut rig, other, FrameSimSettings::BACKLOG_LOTS_NAME)
        .and_then(|value| value.as_unsigned())
        .unwrap_or(0);
    Written {
        before,
        first,
        last: limits(&rig, other),
        reloads,
        clock_reloads: clock_reloads(&rig) - reloaded_before,
        running,
    }
}

#[test]
fn a_pending_clock_value_put_back_reloads_nothing() {
    within(|| {
        let declared = FrameSimSettings::BACKLOG_LOTS_DEFAULT;
        let written = written_while_out([4, declared]);
        // The wait began, then ended when the value came back: the ring and the bounds stay,
        // never reloaded, with the value that waited nor with the same one: the ring in place
        // stays the same.
        assert_eq!(written.reloads, 0);
        assert_eq!(written.clock_reloads, 0);
        assert_eq!(written.first, written.before);
        assert_eq!(written.last, written.before);
        assert_eq!(written.running, u64::from(declared));
    });
}

#[test]
fn a_pending_clock_value_changed_reloads_the_last() {
    within(|| {
        let written = written_while_out([4, 6]);
        // The value that waits changed: the first reload takes the last one, which then runs.
        let wanted = with_lots(6);
        assert_ne!(written.before, Some(wanted));
        assert_eq!(written.reloads, 1);
        assert_eq!(written.clock_reloads, 1);
        assert_eq!(written.first, Some(wanted));
        assert_eq!(written.last, Some(wanted));
        assert_eq!(written.running, 6);
    });
}

/// Writes `value` to `name` in the `made`-th file of the project, in the settings service of
/// `rig`, at home.
fn write_project(rig: &mut Rig, name: &str, value: u64, made: u64) {
    let service = super::home_settings::home_settings(rig);
    let index = service.registry().decl_index();
    let entry = project_write(index, name, SettingValue::Unsigned(value), made);
    assert!(service.push(entry).is_ok());
}

/// The bounds of catching up of a track of 120 steps a second whose `frame.sim.backlog_lots` is
/// `lots`.
fn with_lots(lots: u32) -> CatchupLimits {
    clock_with(|clock| clock.backlog_lots = lots).catchup_limits(Rate::whole(120))
}

/// A facade whose entries of the settings service go with the next lot of service of the main
/// track, behind what the conductor says reloaded; a facade with nothing to serve otherwise.
struct EntriesFacade {
    main: TrackId,
    entries: Vec<SettingsEntry>,
}

impl ServiceSource for EntriesFacade {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        NoServices.pending(track)
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        NoServices.take(track, demand)
    }

    fn give_back(&mut self, bundle: ServiceBundle) {
        NoServices.give_back(bundle);
    }

    fn settings_entries(&mut self, track: TrackId, entries: &mut Vec<SettingsEntry>) {
        if track == self.main {
            entries.append(&mut self.entries);
        }
    }
}

/// The file of the project `made` holding `value` for `frame.sim.backlog_lots`, as `service`
/// reads it.
fn backlog_lots_file(service: &SettingsService, value: u64, made: u64) -> SettingsEntry {
    project_write(
        service.registry().decl_index(),
        FrameSimSettings::BACKLOG_LOTS_NAME,
        SettingValue::Unsigned(value),
        made,
    )
}

/// The holds of the lots of service of the two tracks of
/// `reload_said_while_the_main_lot_is_out`, owned by the test: the lots of service of each track
/// wait while its hold is raised.
#[derive(Default)]
struct ServiceHolds {
    main: Arc<AtomicBool>,
    track: Arc<AtomicBool>,
}

/// A rig of two tracks served, the reload of the second said while the lot of service of the
/// main track is out, held: what `reload_said_while_the_main_lot_is_out` leaves. Each hold is
/// raised by a guard (`Lift`) the rig keeps; the guards come first, to fall before the rig, even
/// when an assertion fails before.
struct SaidWhileOut<'a> {
    main_held: Option<Lift<'a>>,
    track_held: Option<Lift<'a>>,
    holds: &'a ServiceHolds,
    rig: Rig,
    main: TrackId,
    track: TrackId,
    start: Nanos,
    at: Nanos,
}

/// A rig of two tracks served, whose lots of service wait while their holds are set: 4 is
/// written to `frame.sim.backlog_lots` of the second track, whose lot of service leaves with its
/// reload, held; `before_out` is given the settings service at home, and the lot of service of the
/// main track that reads what it pushed leaves, held; the reload of 4 comes back, said reloaded
/// while that lot is out.
fn reload_said_while_the_main_lot_is_out(
    holds: &ServiceHolds,
    before_out: impl FnOnce(&mut SettingsService),
) -> SaidWhileOut<'_> {
    let (rig, main, track) = two_tracks_served(
        &SETS,
        (|_: &mut SettingsService| {}, None),
        &[StepSystem::core(&SECOND)],
        |rig, template| service_held(rig, template, true, &holds.main),
        |rig| service_held(rig, ServiceTemplate::track(), false, &holds.track),
    );
    let start = rig.conductor.time();
    let mut said = SaidWhileOut {
        main_held: None,
        track_held: None,
        holds,
        rig,
        main,
        track,
        start,
        at: start.saturating_add(NanoDuration(2 * STEP_120)),
    };
    let at = said.at;
    let rig = &mut said.rig;
    play(rig, start, 0..2);
    write_project(rig, FrameSimSettings::BACKLOG_LOTS_NAME, 4, 1);
    let track_lots = service_lots(rig, track);
    said.track_held = Some(Lift::holding(&holds.track));
    serve_main(rig, main, at);
    wait_for("the reload of 4 out", || {
        rig.cycle(at);
        service_lots(rig, track) > track_lots && rig.conductor.in_flight_of(track)
    });
    before_out(super::home_settings::home_settings(rig));
    let main_lots = service_lots(rig, main);
    said.main_held = Some(Lift::holding(&holds.main));
    rig.ask_service(main);
    wait_for("the lot of the main track out", || {
        rig.cycle(at);
        service_lots(rig, main) > main_lots
    });
    said.track_held = None;
    wait_for("the reload of 4 taken", || {
        rig.cycle(at);
        limits(rig, track) == Some(with_lots(4)) && !rig.conductor.in_flight_of(track)
    });
    said
}

/// The main lot held, then `facade` given what to push, comes back while the lots of service of
/// the second track are held; then a lot of service of the main track pushes what was said
/// reloaded with what `facade` gives: 6, which the clock did not reload, is not in force while
/// it runs 4; released, the track reloads 6, which then runs.
fn six_waits_for_its_reload(mut said: SaidWhileOut<'_>, facade: &mut EntriesFacade) {
    let (main, track, start, at, holds) = (said.main, said.track, said.start, said.at, said.holds);
    let rig = &mut said.rig;
    said.track_held = Some(Lift::holding(&holds.track));
    said.main_held = None;
    wait_for("the lot of the main track back", || {
        cycle_with(&mut rig.conductor, &rig.scheduler, facade, at);
        !rig.conductor.in_flight_of(main)
    });
    let main_lots = service_lots(rig, main);
    rig.ask_service(main);
    let six = Some(SettingValue::Unsigned(6));
    wait_for("one more lot of the main track, or 6 in force", || {
        cycle_with(&mut rig.conductor, &rig.scheduler, facade, at);
        (service_lots(rig, main) > main_lots && !rig.conductor.in_flight_of(main))
            || running(rig, track, FrameSimSettings::BACKLOG_LOTS_NAME) == six
    });
    assert!(facade.entries.is_empty(), "the facade gave its entries");
    assert_eq!(limits(rig, track), Some(with_lots(4)));
    assert_ne!(
        running(rig, track, FrameSimSettings::BACKLOG_LOTS_NAME),
        six
    );
    said.track_held = None;
    served(rig, &[main, track], start, 3..8);
    assert_eq!(limits(rig, track), Some(with_lots(6)));
    assert_eq!(
        running(rig, track, FrameSimSettings::BACKLOG_LOTS_NAME),
        six
    );
}

#[test]
fn a_reload_said_before_a_change_puts_only_what_was_reloaded_in_force() {
    within(|| {
        // 6 is read by the lot of the main track out when 4 is said reloaded.
        let holds = ServiceHolds::default();
        let said = reload_said_while_the_main_lot_is_out(&holds, |service| {
            assert!(service.push(backlog_lots_file(service, 6, 2)).is_ok());
        });
        let mut facade = EntriesFacade {
            main: said.main,
            entries: Vec::new(),
        };
        six_waits_for_its_reload(said, &mut facade);
    });
}

#[test]
fn a_reload_is_told_before_the_entries_of_the_facade() {
    within(|| {
        // 6 comes from the facade, in the lot that pushes what says 4 reloaded: behind it.
        let mut entries = Vec::new();
        let holds = ServiceHolds::default();
        let said = reload_said_while_the_main_lot_is_out(&holds, |service| {
            entries.push(backlog_lots_file(service, 6, 2));
        });
        let mut facade = EntriesFacade {
            main: said.main,
            entries,
        };
        six_waits_for_its_reload(said, &mut facade);
    });
}

#[test]
fn a_value_told_again_unchanged_keeps_its_reloaded() {
    within(|| {
        // The lot of the main track out puts the running value back, then 4 again: it tells 4,
        // as it waited when the reload left.
        let declared = u64::from(FrameSimSettings::BACKLOG_LOTS_DEFAULT);
        let holds = ServiceHolds::default();
        let mut said = reload_said_while_the_main_lot_is_out(&holds, |service| {
            for (value, made) in [(declared, 2), (4, 3)] {
                assert!(
                    service
                        .push(backlog_lots_file(service, value, made))
                        .is_ok()
                );
            }
        });
        let (main, track, at) = (said.main, said.track, said.at);
        let rig = &mut said.rig;
        let track_lots = service_lots(rig, track);
        said.main_held = None;
        wait_for("the lot of the main track back", || {
            rig.cycle(at);
            !rig.conductor.in_flight_of(main)
        });
        // The next lot of service of the main track pushes what was said: 4 runs, with no
        // reload asked again.
        serve_main(rig, main, at);
        assert_eq!(limits(rig, track), Some(with_lots(4)));
        assert_eq!(
            running(rig, track, FrameSimSettings::BACKLOG_LOTS_NAME),
            Some(SettingValue::Unsigned(4))
        );
        assert_eq!(service_lots(rig, track), track_lots);
    });
}

#[test]
fn a_refused_reload_waits_for_the_next_lot_of_service() {
    // Alone: the refusal it counts in the journal is written by other tests of a waiting reload.
    within_alone(|| {
        let name = FrameSimSettings::MAX_BACKLOG_TICKS_NAME;
        let wanted: u32 = 30;
        let open = Arc::new(AtomicBool::new(false));
        let (mut rig, main, track) = two_tracks_with(
            &SETS,
            |service| {
                let index = service.registry().decl_index();
                let value = SettingValue::Unsigned(u64::from(wanted));
                let entry = project_write(index, name, value, 1);
                assert!(service.push(entry).is_ok());
            },
            None,
            &[StepSystem::core(&SECOND)],
            |rig| service_opening_a_step(rig, &open),
        );
        // Paused: no lot of steps meets the step its lot of service leaves open.
        pause(&mut rig, track);
        let backlog = |rig: &mut Rig| rig.home_lot(track).world.rules().facts.max_backlog_ticks;
        let slots = |rig: &Rig| rig.conductor.ring(track).map(FrameRing::slots);
        let (limits_before, backlog_before, slots_before) =
            (limits(&rig, track), backlog(&mut rig), slots(&rig));
        assert!(limits_before.is_some_and(|limits| limits.max_backlog_ticks != wanted));
        let refusal = "its world refused the facts of its step";
        let said = journal_lines_after(0, t3dd_frame::CHANNEL, refusal);
        // The lot of service of the main track reads the steps tolerated late that wait for
        // the reload; the lot of service of the track that takes it finds its world inside a
        // step at node S6.
        open.store(true, Ordering::Release);
        rig.ask_service(main);
        let at = rig.conductor.time();
        rig.settle(at);
        // Refused: the world, the clock and the ring as they were; counted and said.
        assert_eq!(rig.conductor.status().events.clock_reloads_refused, 1);
        assert_eq!(limits(&rig, track), limits_before);
        assert_eq!(backlog(&mut rig), backlog_before);
        assert_eq!(slots(&rig), slots_before);
        assert_eq!(
            journal_lines_after(0, t3dd_frame::CHANNEL, refusal),
            said + 1
        );
        // The next lot of service takes it.
        open.store(false, Ordering::Release);
        rig.ask_service(track);
        rig.settle(at);
        assert!(limits(&rig, track).is_some_and(|limits| limits.max_backlog_ticks == wanted));
        assert_eq!(backlog(&mut rig), wanted);
        assert_eq!(rig.conductor.status().events.clock_reloads_refused, 1);
    });
}

#[test]
fn a_clock_setting_change_wakes_the_track_first() {
    within(|| {
        // A value of the ring waits for the second track, a track of nothing that falls asleep.
        let (mut rig, main, track) = two_tracks_with(
            &SETS,
            |service| {
                let index = service.registry().decl_index();
                let entry = project_write(
                    index,
                    FrameSimSettings::BACKLOG_LOTS_NAME,
                    SettingValue::Unsigned(4),
                    1,
                );
                assert!(service.push(entry).is_ok());
            },
            None,
            &[],
            |rig| service_graph(rig, ServiceTemplate::track()),
        );
        let start = rig.conductor.time();
        // Its speed set apart from what its copies say, as a host sets it, while awake.
        let half = SimSpeed::new(0.5).unwrap_or_else(|| panic!("a speed of one half"));
        rig.sim_mut(track).clock.set_speed(half, start);
        play(&mut rig, start, 0..STEPS_TO_SLEEP);
        let state = |rig: &Rig| rig.conductor.tracks().get(track).map(|sim| sim.state);
        let Some(TrackState::Asleep { since, .. }) = state(&rig) else {
            panic!("the track asleep");
        };
        let slept = rig.conductor.tracks().get(track).map(|sim| sim.clock);
        // Much later, the lot of service of the main track hands the value that waits: the
        // conductor follows the settings of the clock of the track, which set its speed back.
        let later = start.saturating_add(NanoDuration(4 * STEPS_TO_SLEEP * STEP_120));
        rig.ask_service(main);
        rig.settle(later);
        // Woken first, at the speed it slept with: its game time is the one it would have
        // played awake, never behind and never past one step more.
        assert_eq!(state(&rig), Some(TrackState::Awake));
        assert_eq!(speed(&rig, track), Some(1.0));
        let Some(slept) = slept else {
            panic!("the clock of the track");
        };
        let due = (0..)
            .map(TickIndex)
            .take_while(|&tick| slept.due_at(tick) <= later)
            .last()
            .map_or(0, |tick| tick.0);
        // At the same instant, the step it was woken at is played: the steps before it were
        // slept, none skipped nor played twice.
        rig.settle(later);
        let next = rig
            .conductor
            .tracks()
            .get(track)
            .map(|sim| sim.clock.next_tick().0);
        assert_eq!(next, Some(due + 1));
        assert_eq!(rig.conductor.steps_slept(track), Some(due - since.0));
    });
}

/// A new `frame.sim.rate_hz` for the main track alone: the period of an image it gives the
/// scheduler follows at the next cycle, and the ring of its history alone is reserved anew,
/// for the steps its span covers at the new rate; no reserve of every ring is opened, the ring
/// of the other track kept (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 69 point 17).
#[test]
fn a_new_rate_retargets_and_reserves_the_ring_of_its_track_alone() {
    within(|| {
        let sixty = SettingValue::Rate(Rate::whole(60));
        let (mut rig, main, other) = two_tracks_of(
            &SETS,
            |service| {
                let name = format!("{}@main", FrameSimSettings::RATE_HZ_NAME);
                assert!(
                    service
                        .push(named_session_write(&name, sixty.clone()))
                        .is_ok()
                );
            },
            None,
        );
        let start = rig.conductor.time();
        let reserves = rig.conductor.history_reserves();
        let other_steps = rig.conductor.history_steps(other);
        let main_steps = rig.conductor.history_steps(main);
        served(&mut rig, &[main, other], start, 0..CATCH_STEPS);
        let rate = |track| {
            rig.conductor
                .tracks()
                .get(track)
                .map(|sim| sim.clock.rate())
        };
        assert_eq!(rate(main), Some(Rate::whole(60)), "the main track at 60 Hz");
        assert_eq!(rate(other), Some(Rate::whole(120)), "the other track kept");
        let step = rig
            .conductor
            .tracks()
            .get(main)
            .map(|sim| NanoDuration(sim.clock.step().duration_ns));
        assert!(
            step.is_some_and(|step| step.0 > STEP_120),
            "a step of 60 Hz"
        );
        assert_eq!(
            rig.conductor.target_frame_period(),
            step,
            "the period of an image follows the step of the main track"
        );
        assert_eq!(
            rig.conductor.history_reserves(),
            reserves,
            "no reserve of every ring for the rate of one track"
        );
        assert_eq!(rig.conductor.history_steps(other), other_steps);
        assert_eq!(
            rig.conductor.history_steps(main),
            main_steps.map(|steps| steps.div_ceil(2)),
            "the ring of the main track holds its span at 60 Hz"
        );
    });
}

/// `frame.sim.rate_hz` changed in play waits for the reload of the clock of each track: the
/// first step not played is the first at the new rate, and the value runs once the clock is
/// reloaded; `frame.sim.step_mode` takes effect at the next boundary (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 14
/// point 134).
#[test]
fn rate_and_step_mode_follow_their_settings_in_play() {
    within(|| {
        let name = FrameSimSettings::RATE_HZ_NAME;
        let sixty = SettingValue::Rate(Rate::whole(60));
        let (mut rig, main, other) = written(name, sixty.clone(), true);
        let start = rig.conductor.time();
        served(&mut rig, &[main, other], start, 0..CATCH_STEPS);
        for track in [main, other] {
            assert_eq!(
                rig.conductor
                    .tracks()
                    .get(track)
                    .map(|sim| sim.clock.rate()),
                Some(Rate::whole(60)),
                "the clock of the track reloaded at the new rate"
            );
            assert_eq!(
                running(&mut rig, track, name),
                Some(sixty.clone()),
                "the rate runs once the clock is reloaded"
            );
        }
        let name = FrameSimSettings::STEP_MODE_NAME;
        let (mut rig, main, other) = written(name, StepMode::Variable.to_value(), true);
        // Cycle by cycle: a track at a variable step without a stage plays a step each cycle,
        // so the lots are never all home at once.
        let start = rig.conductor.time();
        let mut step = 0;
        rig.ask_service(main);
        let taken = t3dd_base::test_support::until_within(
            t3dd_base::test_support::TEST_WAIT_LIMIT,
            core::time::Duration::ZERO,
            &mut || {
                step += 1;
                let _ = rig.cycle(start.saturating_add(NanoDuration(step * STEP_120)));
                rig.conductor
                    .tracks()
                    .get(other)
                    .is_some_and(|sim| sim.clock.step_mode() == StepMode::Variable)
            },
        );
        assert!(taken, "the step mode at the next boundary");
    });
}
