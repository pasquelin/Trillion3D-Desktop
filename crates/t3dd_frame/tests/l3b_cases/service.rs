//! Nodes S1 and S2 of the main track's lots of service (`docs/design/frame.md` §3.8,
//! amendment 13 points 82, 86 and 88 (b)): the saves due started at S1, the fan-out told at S2
//! of each buffer of a track with the step it applies at, the settings given while the main
//! service state is out placed when it comes back.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use t3dd_base::{Nanos, TickIndex, TrackId};
use t3dd_command::Registry;
use t3dd_ecs::spatial::PropagationCosts;
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::service::{ServiceGraph, ServiceTemplate, SettingsFanout};
use t3dd_frame::settings::FrameServiceSettings;
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{SettingSetDecl, SettingValue, SettingsVersion};

use super::commands::{project_write, test_commands, test_settings_service};
use super::trial::{
    SECOND, add_served_track, add_track, core, install_copies, main_settings, service_graph,
};
use crate::l2_common::facts::{registry_of, session_write};
use crate::l2_common::settings::{TRIAL_TRACK_SET, key};
use crate::l2_common::{
    Rig, STEP_120, ServiceScript, locked, main_graph, main_service, wait_for, within,
};
use t3dd_frame::conductor::LotKind;

/// What the fan-out of the tests was told: the track, the version, the step.
static TOLD: Mutex<Vec<(TrackId, u64, TickIndex)>> = Mutex::new(Vec::new());

/// A fan-out that writes down what it is told.
struct Told;

impl SettingsFanout for Told {
    fn deposited(&mut self, track: TrackId, version: &SettingsVersion, at: TickIndex) {
        locked(&TOLD).push((track, version.number(), at));
    }
}

/// A rig with a main track and a second track, both born in the settings service of the sets
/// of the tests; the service, made by `prepare`, given to the conductor with `fanout`.
fn two_tracks(
    prepare: impl FnOnce(&mut SettingsService),
    fanout: Option<Box<dyn SettingsFanout>>,
) -> (Rig, TrackId, TrackId) {
    two_tracks_of(&[("trial", &TRIAL_TRACK_SET)], prepare, fanout)
}

/// `two_tracks`, the settings service of the sets `sets`.
pub(crate) fn two_tracks_of(
    sets: &[(&'static str, &'static SettingSetDecl)],
    prepare: impl FnOnce(&mut SettingsService),
    fanout: Option<Box<dyn SettingsFanout>>,
) -> (Rig, TrackId, TrackId) {
    two_tracks_with(sets, prepare, fanout, |rig| {
        service_graph(rig, ServiceTemplate::track())
    })
}

/// `two_tracks_of`, the graph of service of the second track the one `other` makes.
pub(crate) fn two_tracks_with(
    sets: &[(&'static str, &'static SettingSetDecl)],
    prepare: impl FnOnce(&mut SettingsService),
    fanout: Option<Box<dyn SettingsFanout>>,
    other: impl FnOnce(&Rig) -> ServiceGraph,
) -> (Rig, TrackId, TrackId) {
    let mut rig = Rig::new(2, &FrameSettings::default());
    let registry = Arc::new(test_commands());
    let main_service = ServiceTemplate::main(Arc::clone(&registry), rig.scheduler.clock());
    let service = service_graph(&rig, main_service);
    let (main, _) = add_served_track(&mut rig, "l3b.main", &[core(&SECOND)], false, service);
    let service = other(&rig);
    let (other, _) = add_served_track(&mut rig, "l3b.other", &[core(&SECOND)], false, service);
    let tracks = [(main, "main"), (other, "other")];
    serve_settings(&mut rig, &registry, &tracks, sets, prepare, fanout);
    (rig, main, other)
}

/// Gives the main track of `rig` a settings service of the sets `sets` and the commands of
/// `registry`, in which each of `tracks` is born under its name, its copies installed; the
/// service, made by `prepare`, given to the conductor with `fanout`.
pub(crate) fn serve_settings(
    rig: &mut Rig,
    registry: &Registry,
    tracks: &[(TrackId, &str)],
    sets: &[(&'static str, &'static SettingSetDecl)],
    prepare: impl FnOnce(&mut SettingsService),
    fanout: Option<Box<dyn SettingsFanout>>,
) {
    let mut settings = Box::new(test_settings_service(registry_of(sets)));
    for &(track, name) in tracks {
        let copies = settings
            .registry_mut()
            .track_born(track, Some(key(name)), None);
        install_copies(rig, track, copies);
    }
    prepare(&mut settings);
    let mut given = main_settings(registry, settings);
    given.fanout = fanout;
    rig.conductor.set_settings_service(given);
}

#[test]
fn fanout_gets_the_dated_step() {
    within(|| {
        locked(&TOLD).clear();
        let (mut rig, main, other) = two_tracks(
            |service| {
                let entry = session_write("trial.track.weight@other", SettingValue::Unsigned(7));
                assert!(service.push(entry).is_ok());
            },
            Some(Box::new(Told)),
        );
        let start = rig.conductor.time();
        // Three steps played first: the buffer of the other track is dated at its step 3.
        for step in 0..3 {
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        rig.ask_service(main);
        rig.settle(Nanos(start.0 + 2 * STEP_120));
        let told = locked(&TOLD).clone();
        let of_other: Vec<TickIndex> = told
            .iter()
            .filter(|(track, ..)| *track == other)
            .map(|&(_, _, at)| at)
            .collect();
        assert_eq!(of_other, vec![TickIndex(3)]);
        // The step it was told is the step the buffer waits for in the mailbox of the track.
        let waiting = rig
            .conductor
            .track_lot(other)
            .and_then(|lot| lot.mailbox.pop())
            .map(|(delta, at)| (delta.version(), at));
        let version = told.first().map(|&(_, version, _)| version);
        assert_eq!(waiting, version.map(|version| (version, TickIndex(3))));
    });
}

#[test]
fn user_save_never_spins_the_service() {
    within(|| {
        let mut due = Nanos(0);
        let (mut rig, main, _) = two_tracks(
            |service| {
                // The file of the player changed: its save is due after the delay.
                service.mark_user_changed(None);
                due = service
                    .user_saves()
                    .first()
                    .map_or(Nanos(0), |save| save.due);
            },
            None,
        );
        let start = rig.conductor.time();
        rig.ask_service(main);
        rig.settle(start);
        // At the instant the save is due, the lot of service it launches starts it: the save
        // is no longer due, and the cycles that follow at that instant launch no lot.
        let at = Nanos(start.0.max(due.0));
        rig.settle(at);
        let launched: u32 = (0..8).map(|_| rig.cycle(at).launched).sum();
        assert_eq!(launched, 0, "a save due launched lots of service");
        let next = rig
            .conductor
            .main_service_load()
            .and_then(|load| load.due.0);
        assert!(next.is_none_or(|next| next > at), "{next:?}");
    });
}

/// Plays `rounds` rounds from step `from` of `start`: at each, both tracks ask for their lot
/// of service, then the steps due play.
fn served_rounds(rig: &mut Rig, tracks: [TrackId; 2], start: Nanos, from: u64, rounds: u64) {
    for step in from..from + rounds {
        for track in tracks {
            rig.ask_service(track);
        }
        rig.settle(Nanos(start.0 + step * STEP_120));
    }
}

#[test]
fn service_lot_without_graphs_allocates_nothing() {
    within(|| {
        let (mut rig, main, other) = two_tracks(|_| {}, None);
        let start = rig.conductor.time();
        served_rounds(&mut rig, [main, other], start, 0, 8);
        let lots = |rig: &Rig| {
            [main, other].map(|track| {
                rig.conductor
                    .track_lots(track)
                    .map_or(0, |(lots, _)| lots[LotKind::Service.rank()])
            })
        };
        let before = lots(&rig);
        // Lots of service with no graph, no birth, nothing of the facade: the conductor
        // launches and takes them back without one allocation. Only the thread of the
        // conductor is counted here; the nodes S1, S2 and S6, which run on the workers, are
        // counted by the test of the crate `service_at_rest_allocates_nothing`, which plays the
        // graph of service on the counted thread.
        let counted = allocation_counter::measure(|| {
            served_rounds(&mut rig, [main, other], start, 8, 64);
        });
        assert_eq!(counted.count_total, 0);
        let after = lots(&rig);
        assert!(
            after
                .iter()
                .zip(before)
                .all(|(after, before)| *after > before)
        );
    });
}

#[test]
fn service_respects_budget() {
    within(|| {
        let sets: [(&'static str, &'static SettingSetDecl); 2] = [
            ("trial", &TRIAL_TRACK_SET),
            ("frame", FrameServiceSettings::DECL),
        ];
        let (mut rig, main, _) = two_tracks_of(
            &sets,
            |service| {
                // Written in the file of the project, its only source.
                let index = service.registry().decl_index();
                let entry = project_write(
                    index,
                    "frame.service.budget_fraction",
                    SettingValue::Unsigned(8),
                    1,
                );
                assert!(service.push(entry).is_ok());
            },
            None,
        );
        let budget = |rig: &mut Rig| {
            rig.conductor
                .main_service_load()
                .map(|load| load.budget.duration.0)
        };
        let start = rig.conductor.time();
        // The first lot reads the declared default: a quarter of the nominal step; it makes the
        // version, which the main track applies at its next step.
        rig.ask_service(main);
        rig.settle(start);
        assert_eq!(budget(&mut rig), Some(STEP_120 / 4));
        for step in 1..4 {
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        // The next lot reads the value of the track: an eighth.
        rig.ask_service(main);
        rig.settle(Nanos(start.0 + 4 * STEP_120));
        assert_eq!(budget(&mut rig), Some(STEP_120 / 8));
        let load = rig.conductor.main_service_load();
        assert!(load.is_some_and(|load| load.s2_ns > 0 || load.overran == 0));
    });
}

#[test]
fn the_lot_budget_is_read_again_on_a_change_only() {
    within(|| {
        let sets: [(&'static str, &'static SettingSetDecl); 2] = [
            ("trial", &TRIAL_TRACK_SET),
            ("frame", FrameServiceSettings::DECL),
        ];
        let write = |service: &mut SettingsService, value: u64, made: u64| {
            let index = service.registry().decl_index();
            let entry = project_write(
                index,
                "frame.service.budget_fraction",
                SettingValue::Unsigned(value),
                made,
            );
            assert!(service.push(entry).is_ok());
        };
        let (mut rig, main, _) = two_tracks_of(&sets, |service| write(service, 8, 1), None);
        let read = |rig: &mut Rig| {
            rig.conductor
                .main_service_load()
                .map(|load| (load.budget_reads, load.budget.duration.0))
        };
        let start = rig.conductor.time();
        // The first lot reads the budget: the declared default; its version goes to the main
        // track, which applies it at its next step.
        rig.ask_service(main);
        rig.settle(start);
        assert_eq!(read(&mut rig), Some((1, STEP_120 / 4)));
        for step in 1..4 {
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        // Read again once, after that version; then never while nothing changes.
        for step in 4..10 {
            rig.ask_service(main);
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        assert_eq!(read(&mut rig), Some((2, STEP_120 / 8)));
        // A change made during a pause: the lot of no step that applies it marks the budget,
        // and the next lot of service reads it again.
        let played = rig.conductor.track_steps(main);
        if let Some(sim) = rig.conductor.tracks_mut().get_mut(main) {
            let _ = sim.pause();
        }
        if let Some(service) = rig
            .conductor
            .main_service_load()
            .and_then(|load| load.settings.as_deref_mut())
        {
            write(service, 16, 2);
        }
        let at = Nanos(start.0 + 10 * STEP_120);
        rig.ask_service(main);
        rig.settle(at);
        rig.settle(at);
        rig.ask_service(main);
        rig.settle(at);
        assert_eq!(read(&mut rig), Some((3, STEP_120 / 16)));
        assert_eq!(
            rig.conductor.track_steps(main),
            played,
            "no step in the pause"
        );
    });
}

#[test]
fn service_does_not_stop_other_tracks() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_graph(main_service(&rig.scheduler, &script));
        let (served, _) = add_served_track(&mut rig, "l3b.served", &[], false, service);
        let (other, _) = add_track(&mut rig, "l3b.playing", &[], false);
        let start = rig.conductor.time();
        rig.settle(start);
        // A lot of service of the first track that does not end while it is held.
        script.hold.store(true, Ordering::Release);
        rig.ask_service(served);
        let _ = rig.cycle(Nanos(start.0 + STEP_120));
        assert!(rig.conductor.in_flight_of(served));
        let before = rig.conductor.track_steps(other).unwrap_or(0);
        let mut step = 2;
        // The other track plays its steps meanwhile.
        wait_for("the other track plays", || {
            let _ = rig.cycle(Nanos(start.0 + step * STEP_120));
            step += 1;
            rig.conductor.track_steps(other).unwrap_or(0) > before + 2
        });
        assert!(rig.conductor.in_flight_of(served));
        script.hold.store(false, Ordering::Release);
        rig.settle(Nanos(start.0 + step * STEP_120));
        assert!(!rig.conductor.in_flight_of(served));
    });
}

#[test]
fn propagation_costs_reach_each_world_once() {
    within(|| {
        let (mut rig, main, other) = two_tracks(|_| {}, None);
        let start = rig.conductor.time();
        rig.settle(start);
        wait_for("the calibrated wake", || {
            rig.scheduler.wake_cost().is_some()
        });
        let service_lots = |rig: &Rig| {
            [main, other].map(|track| {
                rig.conductor
                    .track_lots(track)
                    .map_or(0, |(lots, _)| lots[LotKind::Service.rank()])
            })
        };
        let before = service_lots(&rig);
        // A measure of the facade, completed by the conductor with its workers and the wake.
        rig.conductor.set_propagation_costs(PropagationCosts {
            dirty_trees_ns: 1.0,
            levels_ns: 1.0,
            workers: 0,
            wake_ns: 0.0,
        });
        for step in 1..8 {
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        let frame = rig.scheduler.worker_counts().frame;
        assert!(
            rig.conductor
                .propagation_costs()
                .is_some_and(|costs| costs.workers == frame && costs.wake_ns > 0.0)
        );
        // One lot of service for each world to take it, then none.
        assert_eq!(service_lots(&rig), before.map(|lots| lots + 1));
    });
}
