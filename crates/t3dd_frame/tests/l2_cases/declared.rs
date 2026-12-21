//! The settings of the conductor, read from their declarations (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
//! amendment 11 points 38 to 41): a conductor made without a registry refuses a value out of
//! the bounds its setting declares, and cites them.

use core::num::NonZeroU32;
use core::ops::RangeInclusive;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use t3dd_settings::test_support::project_file;

use t3dd_base::test_support::name_key;
use t3dd_base::{FrameIndex, HostKind, HostProfile, NanoDuration, Rate};
use t3dd_frame::clock::SimSpeed;
use t3dd_frame::conductor::{
    ConductorDrive, FrameConductor, FrameSettings, MAIN_OUTPUT, ParkWaiter,
};
use t3dd_frame::pacing::{PacingMarker, PacingMarkers};
use t3dd_frame::settings::{
    FrameClockSourceSettings, FrameConductorSettings, FrameLockstepSettings, FrameMailboxSettings,
    FrameOutputSettings, FramePacingSettings, FramePipelineSettings, FrameSimSettings,
    FrameTimeSettings, FrameTracksSettings, FrameVariableStepSettings, FrameWaitSettings,
};
use t3dd_frame::step::FRAME_MODULE;
use t3dd_settings::{SettingRef, SettingSetDecl, SettingTexts, SettingsBuilder, SettingsRegistry};
use t3dd_tasks::{AttachedRole, CoreOccupancy, Scheduler};

use crate::l2_common::{
    ImageProbe, Probe, Rig, TestStage, config, idle_service, image_graph, wakes, within,
};

/// What making a conductor of `settings` gives: its error, if it is refused.
fn made(settings: &FrameSettings) -> Option<t3dd_frame::track::FrameError> {
    let scheduler = match Scheduler::start(
        &config(2, None),
        &t3dd_topology::test_support::one_level_machine(8),
    ) {
        Ok(scheduler) => scheduler,
        Err(error) => panic!("the scheduler did not start: {error}"),
    };
    let attached =
        match scheduler.attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping) {
            Ok(attached) => attached,
            Err(error) => panic!("the conductor was not attached: {error}"),
        };
    let waiter = Box::new(ParkWaiter::new(
        scheduler.clock(),
        NanoDuration(0),
        wakes(settings.wait_precision_window),
    ));
    FrameConductor::new(
        settings,
        waiter,
        attached,
        &scheduler,
        ConductorDrive::Owned,
    )
    .err()
}

/// A mailbox of fewer places than `frame.settings.mailbox_slots` admits, and a slice of the
/// helpers past `frame.wait.helper_slice_ms`, are refused with their bounds: the first used
/// to be raised to one place, the second brought back to its bound, in silence.
#[test]
fn conductor_refuses_a_value_out_of_its_bounds() {
    within(|| {
        let mailbox = FrameMailboxSettings::MAILBOX_SLOTS_RANGE;
        let fewest = usize::from(*mailbox.start());
        let settings = FrameSettings {
            settings_mailbox_slots: fewest - 1,
            ..FrameSettings::default()
        };
        let Some(error) = made(&settings) else {
            panic!("a mailbox under its bounds is refused");
        };
        assert_eq!(error.code, t3dd_settings::codes::OUT_OF_RANGE);
        let text = error.to_string();
        assert!(
            text.contains(FrameMailboxSettings::MAILBOX_SLOTS_NAME),
            "{text}"
        );
        assert!(
            text.contains(&format!("{} to {}", mailbox.start(), mailbox.end())),
            "{text}"
        );

        let slice = FrameWaitSettings::HELPER_SLICE_MS_RANGE;
        let settings = FrameSettings {
            wait_helper_slice_ms: *slice.end() + 1,
            ..FrameSettings::default()
        };
        let Some(error) = made(&settings) else {
            panic!("a slice past its bounds is refused");
        };
        assert!(
            error
                .to_string()
                .contains(FrameWaitSettings::HELPER_SLICE_MS_NAME)
        );
        assert!(made(&FrameSettings::default()).is_none());
    });
}

/// Just outside `range`: one under its lower bound, or one above its upper bound.
fn outside_u32(range: &RangeInclusive<u32>, above: bool) -> u32 {
    if above {
        *range.end() + 1
    } else {
        *range.start() - 1
    }
}

/// The same for a bound held in 16 bits, as the conductor counts it.
fn outside_u16(range: &RangeInclusive<u16>, above: bool) -> usize {
    if above {
        usize::from(*range.end()) + 1
    } else {
        usize::from(*range.start()) - 1
    }
}

/// The same for a bound of 32 bits the conductor counts in `usize`.
fn outside_count(range: &RangeInclusive<u32>, above: bool) -> usize {
    usize::try_from(outside_u32(range, above)).unwrap_or(usize::MAX)
}

/// The smallest step a `SimSpeed` holds, as a number: the smallest speed, found by halving
/// one until the next half is no speed.
fn speed_unit() -> f64 {
    let mut smallest = SimSpeed::NORMAL.as_f64();
    while SimSpeed::new(smallest / 2.0).is_some() {
        smallest /= 2.0;
    }
    match SimSpeed::new(smallest) {
        Some(speed) => speed.as_f64(),
        None => panic!("the smallest speed is a speed"),
    }
}

/// A speed just outside the bounds of `frame.time_scale`: one step of a speed away from the
/// speed of the bound.
fn outside_speed(above: bool) -> SimSpeed {
    let range = FrameTimeSettings::TIME_SCALE_RANGE;
    let away = if above {
        *range.end() + speed_unit()
    } else {
        *range.start() - speed_unit()
    };
    match SimSpeed::new(away) {
        Some(speed) => speed,
        None => panic!("a speed next to a bound of frame.time_scale"),
    }
}

/// Each field of the conductor's values, set just outside its bounds.
type Outside = fn(&mut FrameSettings, bool);

/// Every line of bounds of `FrameSettings::check`: the setting, how its field is set just
/// outside its bounds (the lower one with `false`, the upper one with `true`), and whether
/// both sides can be written: a divisor of a variable step under its lower bound cannot, its
/// type refuses zero; a timer slack under its lower bound, 0, cannot either.
fn every_line() -> [(SettingRef, Outside, bool); 21] {
    [
        (
            FrameTracksSettings::INITIAL,
            |s, above| s.tracks_initial = outside_u16(&FrameTracksSettings::INITIAL_RANGE, above),
            true,
        ),
        (
            FrameTracksSettings::LIMIT,
            |s, above| s.tracks_limit = outside_u16(&FrameTracksSettings::LIMIT_RANGE, above),
            true,
        ),
        (
            FramePipelineSettings::SLOTS,
            |s, above| s.pipeline_slots = outside_u16(&FramePipelineSettings::SLOTS_RANGE, above),
            true,
        ),
        (
            FrameTimeSettings::TIME_SCALE,
            |s, above| s.track_clock.time_scale = outside_speed(above),
            true,
        ),
        (
            FrameSimSettings::CATCHUP_SPAN_MS,
            |s, above| {
                s.track_clock.catchup_span_ms =
                    outside_u32(&FrameSimSettings::CATCHUP_SPAN_MS_RANGE, above)
            },
            true,
        ),
        (
            FrameSimSettings::MAX_TICKS_PER_JOB,
            |s, above| {
                s.track_clock.max_ticks_per_job = Some(outside_u32(
                    &FrameSimSettings::MAX_TICKS_PER_JOB_RANGE,
                    above,
                ))
            },
            true,
        ),
        (
            FrameSimSettings::MAX_BACKLOG_TICKS,
            |s, above| {
                s.track_clock.max_backlog_ticks = Some(outside_u32(
                    &FrameSimSettings::MAX_BACKLOG_TICKS_RANGE,
                    above,
                ))
            },
            true,
        ),
        (
            FrameSimSettings::BACKLOG_LOTS,
            |s, above| {
                s.track_clock.backlog_lots =
                    outside_u32(&FrameSimSettings::BACKLOG_LOTS_RANGE, above)
            },
            true,
        ),
        (
            FramePipelineSettings::MAX_PENDING_TICKS,
            |s, above| {
                s.track_clock.max_pending_ticks = Some(outside_u32(
                    &FramePipelineSettings::MAX_PENDING_TICKS_RANGE,
                    above,
                ))
            },
            true,
        ),
        (
            FrameVariableStepSettings::MIN_STEP_FRACTION,
            |s, above| {
                let outside =
                    outside_u32(&FrameVariableStepSettings::MIN_STEP_FRACTION_RANGE, above);
                let Some(fraction) = NonZeroU32::new(outside) else {
                    panic!("a divisor outside its bounds is written only when not zero");
                };
                s.track_clock.min_step_fraction = fraction;
            },
            NonZeroU32::new(outside_u32(
                &FrameVariableStepSettings::MIN_STEP_FRACTION_RANGE,
                false,
            ))
            .is_some(),
        ),
        (
            FrameVariableStepSettings::MAX_STEP_TICKS,
            |s, above| {
                s.track_clock.max_step_ticks = Some(outside_u32(
                    &FrameVariableStepSettings::MAX_STEP_TICKS_RANGE,
                    above,
                ))
            },
            true,
        ),
        (
            FrameLockstepSettings::SUBSTEPS,
            |s, above| {
                s.track_clock.lockstep_substeps =
                    Some(outside_u32(&FrameLockstepSettings::SUBSTEPS_RANGE, above))
            },
            true,
        ),
        (
            FrameMailboxSettings::MAILBOX_SLOTS,
            |s, above| {
                s.settings_mailbox_slots =
                    outside_u16(&FrameMailboxSettings::MAILBOX_SLOTS_RANGE, above)
            },
            true,
        ),
        (
            FrameClockSourceSettings::EXTERNAL_TIMEOUT_PERIODS,
            |s, above| {
                s.external_timeout_periods = outside_u32(
                    &FrameClockSourceSettings::EXTERNAL_TIMEOUT_PERIODS_RANGE,
                    above,
                )
            },
            true,
        ),
        (
            FrameOutputSettings::HIDDEN_AFTER_MS,
            |s, above| {
                s.hidden_after_ms = outside_u32(&FrameOutputSettings::HIDDEN_AFTER_MS_RANGE, above)
            },
            true,
        ),
        (
            FrameOutputSettings::HIDDEN_AFTER_PERIODS,
            |s, above| {
                s.hidden_after_periods =
                    outside_u32(&FrameOutputSettings::HIDDEN_AFTER_PERIODS_RANGE, above)
            },
            true,
        ),
        (
            FrameOutputSettings::NAMES_LIMIT,
            |s, above| {
                s.output_names_limit = outside_u32(&FrameOutputSettings::NAMES_LIMIT_RANGE, above)
            },
            true,
        ),
        (
            FrameOutputSettings::GRAPH_RETRY_MS,
            |s, above| {
                s.output_graph_retry_ms =
                    outside_u32(&FrameOutputSettings::GRAPH_RETRY_MS_RANGE, above)
            },
            true,
        ),
        (
            FrameWaitSettings::PRECISION_WINDOW,
            |s, above| {
                s.wait_precision_window =
                    outside_count(&FrameWaitSettings::PRECISION_WINDOW_RANGE, above)
            },
            true,
        ),
        (
            FrameWaitSettings::HELPER_SLICE_MS,
            |s, above| {
                s.wait_helper_slice_ms =
                    outside_u32(&FrameWaitSettings::HELPER_SLICE_MS_RANGE, above)
            },
            true,
        ),
        (
            FrameWaitSettings::PLAY_SLICE_US,
            |s, above| {
                s.wait_play_slice_us = outside_u32(&FrameWaitSettings::PLAY_SLICE_US_RANGE, above)
            },
            true,
        ),
        (
            FrameWaitSettings::TIMER_SLACK_NS,
            |s, above| {
                s.wait_timer_slack_ns = outside_u32(&FrameWaitSettings::TIMER_SLACK_NS_RANGE, above)
            },
            false,
        ),
    ]
}

/// Each line of `FrameSettings::check` refuses its field just outside each of its bounds,
/// naming its setting (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 11 point 52 (c)): a line forgotten or wrong does
/// not pass the suite.
#[test]
fn each_line_of_the_check_refuses_its_field() {
    for (setting, outside, both_sides) in every_line() {
        let Some(name) = setting.decl().map(|decl| decl.name) else {
            panic!("a setting of the conductor is declared");
        };
        let sides: &[bool] = if both_sides { &[false, true] } else { &[true] };
        for &above in sides {
            let mut settings = FrameSettings::default();
            outside(&mut settings, above);
            let Err(error) = settings.check() else {
                panic!("{name}, above {above}: refused");
            };
            assert_eq!(error.code, t3dd_settings::codes::OUT_OF_RANGE, "{name}");
            let text = error.to_string();
            assert!(text.contains(name), "{name}, above {above}: {text}");
        }
    }
}

/// Every set the conductor reads, with the texts of its declarations.
fn declared() -> [(&'static SettingSetDecl, &'static [SettingTexts]); 11] {
    [
        (FrameTimeSettings::DECL, FrameTimeSettings::DECL_TEXTS),
        (FrameTracksSettings::DECL, FrameTracksSettings::DECL_TEXTS),
        (
            FramePipelineSettings::DECL,
            FramePipelineSettings::DECL_TEXTS,
        ),
        (FrameSimSettings::DECL, FrameSimSettings::DECL_TEXTS),
        (
            FrameVariableStepSettings::DECL,
            FrameVariableStepSettings::DECL_TEXTS,
        ),
        (
            FrameLockstepSettings::DECL,
            FrameLockstepSettings::DECL_TEXTS,
        ),
        (FrameMailboxSettings::DECL, FrameMailboxSettings::DECL_TEXTS),
        (
            FrameClockSourceSettings::DECL,
            FrameClockSourceSettings::DECL_TEXTS,
        ),
        (FrameOutputSettings::DECL, FrameOutputSettings::DECL_TEXTS),
        (FramePacingSettings::DECL, FramePacingSettings::DECL_TEXTS),
        (FrameWaitSettings::DECL, FrameWaitSettings::DECL_TEXTS),
    ]
}

/// The bounded settings of the sets of the conductor that the conductor does not check.
const NOT_CHECKED_BY_THE_CONDUCTOR: [&str; 2] = [
    // The wait checks it when it is made (`FrameWaitSettings::make_waiter`).
    FrameWaitSettings::SPIN_MARGIN_US_NAME,
    // Node S5 reads it in the copies of the world of its track, which the settings service
    // bounds (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 21 point 5 (d)).
    FramePipelineSettings::TRIM_KEEP_PERMILLE_NAME,
];

/// The table of the lines of the check holds every setting of the conductor that declares
/// bounds, each once, and nothing else (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 11 point 53 (b)): a check added
/// for a setting without its line in the table fails here.
#[test]
fn the_table_holds_every_bounded_setting() {
    let mut bounded = BTreeSet::new();
    for (set, texts) in declared() {
        assert_eq!(set.settings.len(), texts.len(), "{}", set.domain);
        for (setting, text) in set.settings.iter().zip(texts) {
            if text.range.is_some() && !NOT_CHECKED_BY_THE_CONDUCTOR.contains(&setting.name) {
                bounded.insert(setting.name);
            }
        }
    }
    let lines = every_line();
    let mut in_table = BTreeSet::new();
    for (setting, _, _) in lines {
        let Some(decl) = setting.decl() else {
            panic!("a setting of the conductor is declared");
        };
        assert!(
            in_table.insert(decl.name),
            "{} twice in the table",
            decl.name
        );
    }
    assert_eq!(in_table, bounded);
}

/// A room at start above the most tracks is refused, both settings named; at the most
/// tracks, it is taken (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 11 point 52 (c)).
#[test]
fn initial_above_limit_is_refused() {
    let most = usize::from(*FrameTracksSettings::LIMIT_RANGE.start());
    let above = FrameSettings {
        tracks_initial: most + 1,
        tracks_limit: most,
        ..FrameSettings::default()
    };
    let Err(error) = above.check() else {
        panic!("a room at start above the most tracks is refused");
    };
    assert_eq!(error.code, t3dd_settings::codes::INVALID_COMBINATION);
    let text = error.to_string();
    // Both settings are named, and the figure after the limit is said to be its value.
    let (Some(initial), Some(limit)) = (
        FrameTracksSettings::INITIAL.decl(),
        FrameTracksSettings::LIMIT.decl(),
    ) else {
        panic!("the settings of the tracks are declared");
    };
    let said = format!(
        "{} is {}, above {}, which is {most}",
        initial.name,
        most + 1,
        limit.name
    );
    assert!(text.contains(&said), "{text}");
    let equal = FrameSettings {
        tracks_initial: most,
        tracks_limit: most,
        ..FrameSettings::default()
    };
    assert!(equal.check().is_ok());
}

/// A registry that holds the set `frame.output`.
fn output_registry() -> SettingsRegistry {
    t3dd_settings::test_support::registry_of_sets(
        HostKind::Game,
        &[("frame", FrameOutputSettings::DECL)],
        t3dd_settings::FactSet::new(),
        None,
    )
    .unwrap_or_else(|error| panic!("the registry of the set frame.output: {error}"))
}

/// `frame.output.phase_master` is a name key (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 11 point 51 (c)): a text
/// that is no key is refused when it is written, as of a wrong type, instead of falling back
/// to the main stage in silence; a key is taken.
#[test]
fn phase_master_refuses_a_text_that_is_no_key() {
    let registry = output_registry();
    let read = |argument: &str| {
        t3dd_settings::file::read_command_line(
            &[argument],
            registry.decl_index(),
            registry.registry_settings(),
        )
    };
    let refused = read("--set=frame.output.phase_master=Side");
    let [error] = refused.errors.as_slice() else {
        panic!("a text that is no key is refused: {:?}", refused.errors);
    };
    assert_eq!(error.code, t3dd_settings::codes::WRONG_TYPE);
    let taken = read("--set=frame.output.phase_master=side");
    assert!(taken.errors.is_empty(), "{:?}", taken.errors);
}

/// The value of `frame.output.phase_master` chooses the stage that locks the phase: the main
/// stage at its default, the stage it names otherwise, read from the declarations.
#[test]
fn phase_master_chooses_the_master_stage() {
    within(|| {
        let side = name_key("side");
        for (named, side_leads) in [(MAIN_OUTPUT, false), (side, true)] {
            let sets = FrameConductorSettings {
                output: FrameOutputSettings {
                    phase_master: named,
                    ..FrameOutputSettings::default()
                },
                ..FrameConductorSettings::default()
            };
            let settings = match FrameSettings::read(&sets) {
                Ok(settings) => settings,
                Err(error) => panic!("the settings are read: {error}"),
            };
            let mut rig = Rig::new(2, &settings);
            let start = rig.conductor.time();
            let images = Arc::new(ImageProbe::default());
            let graph = image_graph(&rig.scheduler, &images);
            let main = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, start));
            let graph = image_graph(&rig.scheduler, &images);
            let other = rig.add_stage(side, TestStage::new(graph, 30, start));
            let leader = if side_leads { other } else { main };
            assert_eq!(rig.conductor.phase_master(), Some((leader, false)));
        }
    });
}

/// Pacing markers that count what they are given.
struct CountedMarkers(Arc<Mutex<Vec<PacingMarker>>>);

impl PacingMarkers for CountedMarkers {
    fn mark(&self, marker: PacingMarker, _image: FrameIndex) {
        if let Ok(mut marks) = self.0.lock() {
            marks.push(marker);
        }
    }
}

/// `frame.pacing.markers` decides whether the conductor places its markers: with a sink of
/// markers placed, the steps and images of a track give markers at the declared default, and
/// none once the setting is off.
#[test]
fn pacing_markers_follow_their_setting() {
    within(|| {
        let placed = |markers: bool| {
            let settings = FrameSettings {
                pacing_markers: markers,
                ..FrameSettings::default()
            };
            let mut rig = Rig::new(2, &settings);
            let probe = Arc::new(Probe::default());
            let service = idle_service(&rig.scheduler);
            rig.add_track("l2.markers", Rate::whole(120), false, &probe, service);
            let start = rig.conductor.time();
            let images = Arc::new(ImageProbe::default());
            let graph = image_graph(&rig.scheduler, &images);
            rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
            let marks = Arc::new(Mutex::new(Vec::new()));
            rig.conductor
                .set_pacing_markers(Some(Box::new(CountedMarkers(Arc::clone(&marks)))));
            rig.play_steps(start, 0, 10);
            match marks.lock() {
                Ok(marks) => marks.len(),
                Err(_) => panic!("the markers are counted"),
            }
        };
        // At the declared default, on: markers placed; off, none.
        const { assert!(FramePacingSettings::MARKERS_DEFAULT) };
        assert!(placed(FramePacingSettings::MARKERS_DEFAULT) > 0);
        assert_eq!(placed(false), 0);
    });
}

/// The refusals of the combinations the registry of the set `frame.tracks` makes at its
/// freeze, given `initial` and `limit` by a file of the project.
fn tracks_refusals(initial: u16, limit: u16) -> Vec<t3dd_settings::FileError> {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    if let Err(error) = builder.add_set(FRAME_MODULE, FrameTracksSettings::DECL) {
        panic!("the set frame.tracks is taken: {error}");
    }
    let name = |setting: SettingRef| match setting.decl() {
        Some(decl) => decl.name,
        None => panic!("a setting of the conductor is declared"),
    };
    let file = project_file(
        builder.decl_index(),
        &[
            (
                name(FrameTracksSettings::INITIAL),
                t3dd_settings::SettingType::to_value(&initial),
            ),
            (
                name(FrameTracksSettings::LIMIT),
                t3dd_settings::SettingType::to_value(&limit),
            ),
        ],
    );
    builder.add_source_file(file);
    match builder.freeze() {
        Ok((_, report)) => report
            .file_errors
            .into_iter()
            .map(|(_, _, error)| error)
            .filter(|error| error.code == t3dd_settings::codes::INVALID_COMBINATION)
            .collect(),
        Err(error) => panic!("the registry freezes: {error}"),
    }
}

/// The registry judges a room at start above the most tracks as the conductor does, by the
/// same function (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 11 point 54 (c)): refused, both settings named; taken
/// when the two are equal.
#[test]
fn the_registry_refuses_a_room_above_the_most_tracks() {
    let most = *FrameTracksSettings::INITIAL_RANGE.end();
    let refused = tracks_refusals(most, most - 1);
    let [error] = refused.as_slice() else {
        panic!("a room at start above the most tracks is refused: {refused:?}");
    };
    for setting in [FrameTracksSettings::INITIAL, FrameTracksSettings::LIMIT] {
        let Some(decl) = setting.decl() else {
            panic!("a setting of the conductor is declared");
        };
        assert!(error.message.contains(decl.name), "{}", error.message);
    }
    assert!(tracks_refusals(most, most).is_empty());
}
