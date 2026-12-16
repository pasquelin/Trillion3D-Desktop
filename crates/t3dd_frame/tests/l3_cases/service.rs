//! The service lot of the main track (`docs/design/frame.md` §3.8): one version
//! at most per lot, published at the end of S2 through the route, dated at the first step not
//! planned of each track, applied by node 1 of the track, and given back to the service.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{NanoDuration, TickIndex, TrackId};
use t3dd_frame::conductor::{FrameSettings, SettingsMailbox};
use t3dd_frame::service::codes::MAIN_SERVICE_MISSING;
use t3dd_frame::service::{ServiceGraph, ServiceTemplate};
use t3dd_frame::settings::FrameReloadSettings;
use t3dd_frame::step::StepSystem;
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{SettingValue, SettingsEntry};
use t3dd_tasks::ExclusiveOutcome;

use super::commands::{test_commands, test_settings_service};
use super::trial::{
    ENTERED, HOLD, HOLDER, SECOND, add_served_track, install_born, main_settings, service_graph,
};
use crate::l2_common::facts::{named_session_write, registry_of};
use crate::l2_common::settings::{TrialOutput, TrialTrack, world_value};
use crate::l2_common::{Rig, STEP_120, graph_of, idle_service, lot, wait_for, within};
use t3dd_base::test_support::Lift;

/// A settings service of the sets of the tests.
fn settings() -> SettingsService {
    test_settings_service(registry_of(&[
        ("trial", TrialTrack::DECL),
        ("trial", TrialOutput::DECL),
        ("frame", FrameReloadSettings::DECL),
    ]))
}

/// The entry that writes `value` to `name`, in the session.
fn write(name: &str, value: u64) -> SettingsEntry {
    named_session_write(name, SettingValue::Unsigned(value))
}

/// The versions and steps of the buffers in `mailbox`, put back in their order.
fn waiting(mailbox: &mut SettingsMailbox) -> Vec<(u64, TickIndex)> {
    let mut seen = Vec::new();
    let mut held = Vec::new();
    while let Some((delta, at)) = mailbox.pop() {
        seen.push((delta.version(), at));
        held.push((delta, at));
    }
    for (delta, at) in held {
        if mailbox.push(delta, at).is_err() {
            panic!("a mailbox takes back what it held");
        }
    }
    seen
}

/// The versions of the buffers a track holds, waiting or applied, put back in their order.
fn held(rig: &mut Rig, track: TrackId) -> Vec<u64> {
    let lot = rig.home_lot(track);
    let mut versions: Vec<u64> = waiting(&mut lot.mailbox)
        .into_iter()
        .map(|(version, _)| version)
        .collect();
    let mut applied = Vec::new();
    while let Some(delta) = lot.returns.pop() {
        versions.push(delta.version());
        applied.push(delta);
    }
    for delta in applied {
        if lot.returns.push(delta).is_err() {
            panic!("a list of returns takes back what it held");
        }
    }
    versions
}

/// The value of the set of the tests in the world of `track`, at home.
fn weight(rig: &mut Rig, track: TrackId) -> Option<SettingValue> {
    world_value(&rig.home_lot(track).world, TrialTrack::WEIGHT)
}

/// A rig with a main track and a second track, both born in a settings service that the
/// conductor holds, with `entries` waiting in it.
fn two_tracks(entries: Vec<SettingsEntry>) -> (Rig, TrackId, TrackId) {
    two_tracks_of(entries, &[StepSystem::core(&SECOND)], false)
}

/// As `two_tracks`, the second track playing `systems`.
fn two_tracks_of(
    entries: Vec<SettingsEntry>,
    systems: &[StepSystem],
    other_main: bool,
) -> (Rig, TrackId, TrackId) {
    let mut rig = Rig::new(2, &FrameSettings::default());
    // The registry on the clock of the scheduler, as the facade builds it.
    let registry = Arc::new(test_commands(Some(rig.scheduler.clock())));
    let main_service = ServiceTemplate::main(Arc::clone(&registry));
    let service = service_graph(&rig, main_service);
    let (main, _) = add_served_track(
        &mut rig,
        "l3.main",
        &[StepSystem::core(&SECOND)],
        false,
        service,
    );
    let other_service = if other_main {
        ServiceTemplate::main(Arc::clone(&registry))
    } else {
        ServiceTemplate::track()
    };
    let service = service_graph(&rig, other_service);
    let (other, _) = add_served_track(&mut rig, "l3.other", systems, false, service);
    let mut settings = Box::new(settings());
    for (track, name) in [(main, "main"), (other, "other")] {
        install_born(&mut rig, &mut settings, track, name);
    }
    for entry in entries {
        if settings.push(entry).is_err() {
            panic!("the service takes the entry");
        }
    }
    rig.conductor
        .set_settings_service(main_settings(&registry, settings));
    (rig, main, other)
}

#[test]
fn one_version_per_service_lot_published_after_s2() {
    within(|| {
        let (mut rig, main, other) = two_tracks(vec![
            write("trial.track.weight@main", 5),
            write("trial.track.weight@other", 7),
        ]);
        rig.ask_service(main);
        let start = rig.conductor.time();
        rig.settle(start);
        // The two writes of the lot made one version, whose buffers reached each track when
        // the lot came back: waiting in its mailbox, or applied by its next step.
        let in_main = held(&mut rig, main);
        let in_other = held(&mut rig, other);
        assert_eq!(in_main.len(), 1);
        assert_eq!(in_other.len(), 1);
        assert_eq!(in_main, in_other, "one version for the lot");
        rig.settle(start.saturating_add(NanoDuration(STEP_120)));
        assert_eq!(weight(&mut rig, main), Some(SettingValue::Unsigned(5)));
        assert_eq!(weight(&mut rig, other), Some(SettingValue::Unsigned(7)));
        assert!(
            rig.conductor
                .main_service_load()
                .is_some_and(|load| load.route.is_empty())
        );
    });
}

#[test]
fn version_dated_at_first_unplanned_step() {
    within(|| {
        let (mut rig, main, other) = two_tracks(vec![write("trial.track.weight@other", 7)]);
        let start = rig.conductor.time();
        // Three steps played first: the version is born when the track's step 3 is the first
        // it has not planned.
        for step in 0..3 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        rig.ask_service(main);
        rig.settle(start.saturating_add(NanoDuration(2 * STEP_120)));
        let dated = rig
            .conductor
            .track_lot(other)
            .map(|lot| waiting(&mut lot.mailbox));
        assert_eq!(
            dated.map(|seen| seen.iter().map(|(_, at)| *at).collect::<Vec<_>>()),
            Some(vec![TickIndex(3)])
        );
        assert_eq!(weight(&mut rig, other), Some(SettingValue::Unsigned(0)));
        // Step 3 applies it: node 1 of the track's next lot.
        rig.settle(start.saturating_add(NanoDuration(3 * STEP_120)));
        assert_eq!(weight(&mut rig, other), Some(SettingValue::Unsigned(7)));
    });
}

#[test]
fn applied_settings_go_back_to_the_service() {
    within(|| {
        let (mut rig, main, other) = two_tracks(vec![write("trial.track.weight@other", 7)]);
        let start = rig.conductor.time();
        rig.ask_service(main);
        rig.settle(start);
        rig.settle(start.saturating_add(NanoDuration(STEP_120)));
        // Applied: the buffer is in the track's list of returns, until the next lot of service.
        assert_eq!(weight(&mut rig, other), Some(SettingValue::Unsigned(7)));
        assert_eq!(
            rig.conductor.track_lot(other).map(|lot| lot.returns.len()),
            Some(1)
        );
        rig.ask_service(main);
        rig.settle(start.saturating_add(NanoDuration(STEP_120)));
        // Exchanged at the launch of the lot, given back by S1: the lists are empty again.
        assert_eq!(
            rig.conductor.track_lot(other).map(|lot| lot.returns.len()),
            Some(0)
        );
        assert!(
            rig.conductor
                .main_service_load()
                .is_some_and(|load| load.returned.iter().all(|list| list.is_empty()))
        );
    });
}

#[test]
fn version_dated_at_first_unplanned_step_of_a_track_in_flight() {
    within(|| {
        let (mut rig, main, other) = two_tracks_of(
            vec![write("trial.track.weight@other", 7)],
            &[StepSystem::core(&HOLDER)],
            false,
        );
        let start = rig.conductor.time();
        for step in 0..3 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        // The second track takes a lot of three steps, 3 to 5, and is held in its first.
        // Lifted even if an assertion below fails: the worker never spins forever.
        let lift = Lift::holding(&HOLD);
        let now = start.saturating_add(NanoDuration(5 * STEP_120));
        rig.cycle(now);
        wait_for("the lot of the second track is in flight", || {
            ENTERED.load(Ordering::Acquire)
        });
        // The main track serves while the second is in flight.
        wait_for("the main track is home", || {
            rig.cycle(now);
            rig.conductor.track_lot(main).is_some()
        });
        rig.ask_service(main);
        wait_for("the lot of service came back", || {
            rig.cycle(now);
            rig.conductor.track_lot(main).is_some()
                && rig.conductor.main_service_load().is_some()
                && rig.conductor.in_flight() == 1
        });
        drop(lift);
        rig.settle(now);
        // Dated at the first step the lot in flight had not planned: 6, never 3.
        let next = rig
            .conductor
            .tracks()
            .get(other)
            .map(|sim| sim.clock.next_tick());
        assert_eq!(next, Some(TickIndex(6)));
        let dated = rig
            .conductor
            .track_lot(other)
            .map(|lot| waiting(&mut lot.mailbox));
        assert_eq!(
            dated.map(|seen| seen.iter().map(|(_, at)| *at).collect::<Vec<_>>()),
            Some(vec![TickIndex(6)])
        );
        assert_eq!(weight(&mut rig, other), Some(SettingValue::Unsigned(0)));
        rig.settle(start.saturating_add(NanoDuration(6 * STEP_120)));
        assert_eq!(weight(&mut rig, other), Some(SettingValue::Unsigned(7)));
    });
}

#[test]
fn main_track_needs_the_main_service_graph() {
    within(|| {
        let (mut rig, main, other) = two_tracks(Vec::new());
        // The second track has the graph of service of a track: it cannot be main.
        let refused = rig.conductor.set_main_track(other);
        assert!(matches!(refused, Err(error) if error.code == MAIN_SERVICE_MISSING));
        assert_eq!(rig.conductor.main_track(), Some(main));
        assert!(rig.conductor.set_main_track(main).is_ok());
    });
}

#[test]
fn default_main_track_is_the_first_main_one() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let service = service_graph(&rig, ServiceTemplate::track());
        let (first, _) = add_served_track(
            &mut rig,
            "l3.first",
            &[StepSystem::core(&SECOND)],
            false,
            service,
        );
        assert_eq!(rig.conductor.main_track(), None);
        // The registry on the clock of the scheduler, as the facade builds it.
        let main_service =
            ServiceTemplate::main(Arc::new(test_commands(Some(rig.scheduler.clock()))));
        let service = service_graph(&rig, main_service);
        let (second, _) = add_served_track(
            &mut rig,
            "l3.second",
            &[StepSystem::core(&SECOND)],
            false,
            service,
        );
        assert_ne!(first, second);
        assert_eq!(rig.conductor.main_track(), Some(second));
    });
}

#[test]
fn main_track_change_keeps_settings_served() {
    within(|| {
        let (mut rig, _, other) = two_tracks_of(
            vec![write("trial.track.weight@other", 7)],
            &[StepSystem::core(&SECOND)],
            true,
        );
        assert!(rig.conductor.set_main_track(other).is_ok());
        // The lot of service of the new main track carries the settings service: the write
        // waiting makes its version, applied by the next step of the track.
        rig.ask_service(other);
        let start = rig.conductor.time();
        rig.settle(start);
        rig.settle(start.saturating_add(NanoDuration(STEP_120)));
        assert_eq!(weight(&mut rig, other), Some(SettingValue::Unsigned(7)));
    });
}

#[test]
fn global_version_dated_for_each_track() {
    within(|| {
        let (mut rig, main, other) = two_tracks(vec![named_session_write(
            FrameReloadSettings::MAX_PAUSE_STEPS_NAME,
            SettingValue::Unsigned(5),
        )]);
        let start = rig.conductor.time();
        rig.settle(start);
        // The second track pauses at its step 1; the main track plays on.
        if let Some(sim) = rig.conductor.tracks_mut().get_mut(other) {
            let _ = sim.pause(start);
        }
        for step in 1..4 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        let main_next = rig
            .conductor
            .tracks()
            .get(main)
            .map(|sim| sim.clock.next_tick());
        rig.ask_service(main);
        rig.settle(start.saturating_add(NanoDuration(3 * STEP_120)));
        // One buffer of the global version for each track, each dated at its own first step
        // not planned: the main track's waits for its next step; the paused track's, dated at
        // the step it is paused at, is applied by its lot of no step at once.
        let in_main = rig
            .conductor
            .track_lot(main)
            .map(|lot| waiting(&mut lot.mailbox))
            .unwrap_or_default();
        assert_eq!(in_main.len(), 1);
        assert_eq!(in_main.first().map(|(_, at)| *at), main_next);
        assert_ne!(main_next, Some(TickIndex(1)));
        assert_eq!(
            world_value(
                &rig.home_lot(other).world,
                FrameReloadSettings::MAX_PAUSE_STEPS
            ),
            Some(SettingValue::Unsigned(5))
        );
    });
}

/// The graph of service a test node of service gives its track to install at the return of its
/// lot, by track.
static NEXT_GRAPHS: std::sync::Mutex<Vec<(TrackId, ServiceGraph)>> =
    std::sync::Mutex::new(Vec::new());

/// A graph of service of the tests whose node gives its track the graph `NEXT_GRAPHS` holds for
/// it, as a lot of service that compiled a new graph would.
fn giving_graph(rig: &Rig, main: bool) -> ServiceGraph {
    let graph = graph_of(&rig.scheduler, "test.giving_service", |_, input| {
        let lot = lot(input);
        let track = lot.track();
        let mut held = NEXT_GRAPHS.locked();
        if let Some(at) = held.iter().position(|(of, _)| *of == track) {
            let (_, graph) = held.swap_remove(at);
            lot.service.next_service_graph = Some(graph);
        }
        Ok(ExclusiveOutcome::Finish)
    });
    ServiceGraph {
        graph,
        main,
        trim: None,
    }
}

#[test]
fn service_graph_installed_at_the_return() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let service = giving_graph(&rig, true);
        let (main, _) = add_served_track(
            &mut rig,
            "l3.giving_main",
            &[StepSystem::core(&SECOND)],
            false,
            service,
        );
        let service = giving_graph(&rig, false);
        let (other, _) = add_served_track(
            &mut rig,
            "l3.giving_other",
            &[StepSystem::core(&SECOND)],
            false,
            service,
        );
        assert_eq!(rig.conductor.main_track(), Some(main));
        assert!(rig.conductor.set_main_track(other).is_err());
        let refused_before = rig.conductor.status().holds.service_graphs_refused;
        // The main track is given a graph that is not the main one: refused, the one before
        // stays and the count says it.
        let idle = ServiceGraph {
            graph: idle_service(&rig.scheduler),
            main: false,
            trim: None,
        };
        NEXT_GRAPHS.locked().push((main, idle));
        let start = rig.conductor.time();
        rig.ask_service(main);
        rig.settle(start);
        assert!(NEXT_GRAPHS.locked().is_empty(), "the lot of service ran");
        assert_eq!(
            rig.conductor.status().holds.service_graphs_refused,
            refused_before + 1
        );
        assert!(rig.conductor.set_main_track(main).is_ok());
        // The other track is given a main graph: installed, it may then be the main track.
        let given = ServiceGraph {
            graph: idle_service(&rig.scheduler),
            main: true,
            trim: None,
        };
        NEXT_GRAPHS.locked().push((other, given));
        rig.ask_service(other);
        rig.settle(start);
        assert!(NEXT_GRAPHS.locked().is_empty(), "the lot of service ran");
        assert_eq!(
            rig.conductor.status().holds.service_graphs_refused,
            refused_before + 1
        );
        assert!(rig.conductor.set_main_track(other).is_ok());
    });
}
