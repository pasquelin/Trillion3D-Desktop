//! The lots of service (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.8): the saves due started at S1, the lot of a
//! deadline of the settings service launched at that deadline, the fan-out told at S2 of each
//! buffer of a track with the step it applies at; a lot without graphs that allocates nothing;
//! the budget of a lot read again on a change only, and an overrun counted; a track that plays
//! while another is served; the costs of the propagation given to each world once; the notes
//! of a series written once.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use t3dd_base::test_support::TEST_MODULE;
use t3dd_base::test_support::allocations_of;
use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT, held_while, until_within};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{NanoDuration, Nanos, TickIndex, TrackId};
use t3dd_command::Registry;
use t3dd_frame::commands::{FRAME_SET, StatusBoard};
use t3dd_frame::conductor::{
    FrameSettings, ServiceBundle, ServiceDemand, ServiceSource, WaitChange, WaitMethod,
};
use t3dd_frame::service::{ServiceGraph, ServiceTemplate, SettingsFanout};
use t3dd_frame::settings::{FrameServiceSettings, FrameWaitHelperSettings, FrameWaitSettings};
use t3dd_frame::step::StepSystem;
use t3dd_reflect::Reflect;
use t3dd_settings::commands::{FileSettings, SETTING_MODULE, SettingsService};
use t3dd_settings::{
    CombinationError, FactSet, FactValue, FactView, SettingSetDecl, SettingSetValue, SettingValue,
    Settings, SettingsEntry, SettingsVersion,
};
use t3dd_tasks::{ExclusiveOutcome, RunInput, TaskContext, TaskFault};

use super::boundary::AWAKE;
use super::commands::{project_write, test_commands, test_settings_service};
use super::home_settings::{FACADE_MEASURE, wait_calibrated};
use super::trial::{
    SECOND, add_served_track, add_track, install_born, main_settings, play, service_graph,
};
use crate::l2_common::facts::{named_session_write, registry_of};
use crate::l2_common::journal::journal_lines_after;
use crate::l2_common::settings::TrialTrack;
use crate::l2_common::{
    Rig, STEP_120, ServiceScript, lot, main_graph, main_service, service_lots, wait_for, within,
    within_alone,
};

/// What the fan-out of the tests was told: the track, the version, the step.
static TOLD: Mutex<Vec<(TrackId, u64, TickIndex)>> = Mutex::new(Vec::new());

/// A fan-out that writes down what it is told.
struct Told;

impl SettingsFanout for Told {
    fn deposited(&mut self, track: TrackId, version: &SettingsVersion, at: TickIndex) {
        TOLD.locked().push((track, version.number(), at));
    }
}

/// A rig with a main track and a second track, both born in the settings service of the sets
/// of the tests; the service, made by `prepare`, given to the conductor with `fanout`.
fn two_tracks(
    prepare: impl FnOnce(&mut SettingsService),
    fanout: Option<Box<dyn SettingsFanout>>,
) -> (Rig, TrackId, TrackId) {
    two_tracks_of(&[("trial", TrialTrack::DECL)], prepare, fanout)
}

/// `two_tracks`, the settings service of the sets `sets`.
pub(crate) fn two_tracks_of(
    sets: &[(&'static str, &'static SettingSetDecl)],
    prepare: impl FnOnce(&mut SettingsService),
    fanout: Option<Box<dyn SettingsFanout>>,
) -> (Rig, TrackId, TrackId) {
    two_tracks_with(sets, prepare, fanout, &[StepSystem::core(&SECOND)], |rig| {
        service_graph(rig, ServiceTemplate::track())
    })
}

/// The registry of the commands `frame.*` reading the status board `rig` publishes to.
pub(crate) fn status_registry(rig: &mut Rig) -> Registry {
    let (board, reader) = StatusBoard::new();
    let status = t3dd_command::test_support::test_registry(&[&FRAME_SET], vec![Box::new(reader)])
        .unwrap_or_else(|said| panic!("{said}"));
    rig.conductor.set_status_board(Some(Box::new(board)));
    status
}

/// `two_tracks_of`, the systems of the steps of the second track `systems`, its graph of
/// service the one `other` makes.
pub(crate) fn two_tracks_with(
    sets: &[(&'static str, &'static SettingSetDecl)],
    prepare: impl FnOnce(&mut SettingsService),
    fanout: Option<Box<dyn SettingsFanout>>,
    systems: &[StepSystem],
    other: impl FnOnce(&Rig) -> ServiceGraph,
) -> (Rig, TrackId, TrackId) {
    two_tracks_served(sets, (prepare, fanout), systems, service_graph, other)
}

/// `two_tracks_with`, the main graph of service the one `main` makes of the main template of the
/// commands of the tests.
pub(crate) fn two_tracks_served(
    sets: &[(&'static str, &'static SettingSetDecl)],
    (prepare, fanout): (
        impl FnOnce(&mut SettingsService),
        Option<Box<dyn SettingsFanout>>,
    ),
    systems: &[StepSystem],
    main: impl FnOnce(&Rig, ServiceTemplate) -> ServiceGraph,
    other: impl FnOnce(&Rig) -> ServiceGraph,
) -> (Rig, TrackId, TrackId) {
    let rig = Rig::new(2, &FrameSettings::default());
    two_tracks_in(rig, sets, (prepare, fanout), systems, main, other)
}

/// `two_tracks_served`, on the scheduler and the conductor of `rig`.
pub(crate) fn two_tracks_in(
    mut rig: Rig,
    sets: &[(&'static str, &'static SettingSetDecl)],
    (prepare, fanout): (
        impl FnOnce(&mut SettingsService),
        Option<Box<dyn SettingsFanout>>,
    ),
    systems: &[StepSystem],
    main: impl FnOnce(&Rig, ServiceTemplate) -> ServiceGraph,
    other: impl FnOnce(&Rig) -> ServiceGraph,
) -> (Rig, TrackId, TrackId) {
    // The registry on the clock of the scheduler, as the facade builds it.
    let registry = Arc::new(test_commands(Some(rig.scheduler.clock())));
    let main_service = ServiceTemplate::main(Arc::clone(&registry));
    let service = main(&rig, main_service);
    let (main, _) = add_served_track(
        &mut rig,
        "l3b.main",
        &[StepSystem::core(&SECOND)],
        false,
        service,
    );
    let service = other(&rig);
    let (other, _) = add_served_track(&mut rig, "l3b.other", systems, false, service);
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
        install_born(rig, &mut settings, track, name);
    }
    prepare(&mut settings);
    let mut given = main_settings(registry, settings);
    given.fanout = fanout;
    rig.conductor.set_settings_service(given);
}

/// Plays the steps `steps` of the tracks, each at its instant from `start`, each of `tracks`
/// asking for its lot of service before each step.
pub(crate) fn served(
    rig: &mut Rig,
    tracks: &[TrackId],
    start: Nanos,
    steps: core::ops::Range<u64>,
) {
    for step in steps {
        for &track in tracks {
            rig.ask_service(track);
        }
        rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
    }
}

/// Pauses `track` at the time of the conductor.
pub(crate) fn pause(rig: &mut Rig, track: TrackId) {
    let now = rig.conductor.time();
    let _ = rig.sim_mut(track).pause(now);
}

#[test]
fn fanout_gets_the_dated_step() {
    within(|| {
        TOLD.locked().clear();
        let (mut rig, main, other) = two_tracks(
            |service| {
                let entry =
                    named_session_write("trial.track.weight@other", SettingValue::Unsigned(7));
                assert!(service.push(entry).is_ok());
            },
            Some(Box::new(Told)),
        );
        let start = rig.conductor.time();
        // Three steps played first: the buffer of the other track is dated at its step 3.
        play(&mut rig, start, 0..3);
        rig.ask_service(main);
        rig.settle(start.saturating_add(NanoDuration(2 * STEP_120)));
        let told: Vec<(u64, TickIndex)> = TOLD
            .locked()
            .iter()
            .filter(|(track, ..)| *track == other)
            .map(|&(_, version, at)| (version, at))
            .collect();
        assert_eq!(
            told.iter().map(|&(_, at)| at).collect::<Vec<_>>(),
            [TickIndex(3)]
        );
        // The step it was told is the step the buffer waits for in the mailbox of the track.
        let waiting = rig
            .conductor
            .track_lot(other)
            .and_then(|lot| lot.mailbox.pop())
            .map(|(delta, at)| (delta.version(), at));
        assert_eq!(waiting, told.first().copied());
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
                due = match service.user_saves().first() {
                    Some(save) => save.due,
                    None => panic!("a save of the file of the player is due"),
                };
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

/// One lot of service of `main`, on the clock of the engine, taken back.
fn serve_now(rig: &mut Rig, main: TrackId) {
    rig.ask_service(main);
    let now = rig.scheduler.clock().now();
    rig.settle(now);
}

/// Cycles `rig` on the clock of the engine until the lot of service of the deadline `due` of
/// the settings service leaves, then takes it back: it never leaves before `due`, it leaves at
/// the first cycle past `due` that finds the main track `main` at home, and each cycle before
/// it sleeps to `due` at the latest.
fn opens_on_time(rig: &mut Rig, main: TrackId, due: Nanos) {
    // A cycle at each look, kept in the fact waited for.
    let left = until_within(TEST_WAIT_LIMIT, core::time::Duration::ZERO, &mut || {
        let home = !rig.conductor.in_flight_of(main);
        let lots = rig.conductor.status().service_due_lots;
        let now = rig.scheduler.clock().now();
        let report = rig.cycle(now);
        if rig.conductor.status().service_due_lots > lots {
            assert!(now >= due, "the lot of service left before its deadline");
            rig.settle(now);
            return true;
        }
        assert!(
            !(home && now >= due),
            "the lot of service did not leave at its deadline"
        );
        assert!(report.deadline.is_some_and(|deadline| deadline <= due));
        false
    });
    assert!(left, "the deadline never came");
}

#[test]
fn setting_due_opens_the_pass_on_time() {
    within(|| {
        // The settings of the waits of the service, short: what follows waits on the clock. The
        // registry declares its own (`setting.fact_settle_ms`); those of the files are added.
        let sets: [(&'static str, &'static SettingSetDecl); 2] = [
            ("trial", TrialTrack::DECL),
            (SETTING_MODULE.0, FileSettings::DECL),
        ];
        let (mut rig, main, other) = two_tracks_of(
            &sets,
            |service| {
                for name in [
                    t3dd_settings::RegistrySettings::FACT_SETTLE_MS_NAME,
                    FileSettings::USER_SAVE_DELAY_MS_NAME,
                ] {
                    let entry = named_session_write(name, SettingValue::Unsigned(1));
                    assert!(service.push(entry).is_ok());
                }
                let cores = FactSet::new().with(
                    t3dd_settings::fact_names::CPU_AVAILABLE_TOTAL,
                    FactValue::Unsigned(4),
                );
                assert!(service.push(SettingsEntry::Facts(cores)).is_ok());
            },
            None,
        );
        // Paused, the tracks play no step: the main track is home at every cycle.
        for track in [main, other] {
            pause(&mut rig, track);
        }
        serve_now(&mut rig, main);
        // A fact that gives cores back settles: its lot of service leaves when it is posed.
        let more = FactSet::new().with(
            t3dd_settings::fact_names::CPU_AVAILABLE_TOTAL,
            FactValue::Unsigned(8),
        );
        assert!(
            super::home_settings::home_settings(&mut rig)
                .push(SettingsEntry::Facts(more))
                .is_ok()
        );
        serve_now(&mut rig, main);
        let posed = super::home_settings::home_settings(&mut rig)
            .registry()
            .next_fact_due();
        let due = rig
            .conductor
            .main_service_load()
            .and_then(|load| load.due.0);
        assert!(posed.is_some());
        assert_eq!(due, posed);
        opens_on_time(&mut rig, main, due.unwrap_or(Nanos(u64::MAX)));
        assert_eq!(
            super::home_settings::home_settings(&mut rig)
                .registry()
                .next_fact_due(),
            None
        );
        // A file of the player changes: its lot of service leaves when it is due.
        super::home_settings::home_settings(&mut rig).mark_user_changed(None);
        serve_now(&mut rig, main);
        let saved = super::home_settings::home_settings(&mut rig)
            .user_saves()
            .first()
            .map(|save| save.due);
        let due = rig
            .conductor
            .main_service_load()
            .and_then(|load| load.due.0);
        assert!(saved.is_some());
        assert_eq!(due, saved);
        opens_on_time(&mut rig, main, due.unwrap_or(Nanos(u64::MAX)));
    });
}

#[test]
fn service_lot_without_graphs_allocates_nothing() {
    within(|| {
        let (mut rig, main, other) = two_tracks(|_| {}, None);
        let start = rig.conductor.time();
        served(&mut rig, &[main, other], start, 0..8);
        let lots = |rig: &Rig| [main, other].map(|track| service_lots(rig, track));
        let before = lots(&rig);
        // Lots of service with no graph, no birth, nothing of the facade: the conductor
        // launches and takes them back without one allocation. Only the thread of the
        // conductor is counted here; the nodes S1, S2 and S6, which run on the workers, are
        // counted by the test of the crate `service_at_rest_allocates_nothing`, which plays the
        // graph of service on the counted thread.
        let counted = allocations_of!(|| {
            served(&mut rig, &[main, other], start, 8..72);
        });
        assert_eq!(counted, 0);
        let after = lots(&rig);
        assert!(
            after
                .iter()
                .zip(before)
                .all(|(after, before)| *after > before)
        );
    });
}

/// The graph of service `template` assembles, a node of the test that runs `run` inserted at
/// `at` among its nodes: the main one when `main`.
pub(crate) fn service_with_node(
    rig: &Rig,
    template: ServiceTemplate,
    at: usize,
    main: bool,
    run: impl Fn(&TaskContext<'_>, &mut dyn RunInput) -> Result<ExclusiveOutcome, TaskFault>
    + Send
    + Sync
    + 'static,
) -> ServiceGraph {
    let mut spec = template.assemble();
    let node = t3dd_tasks::test_support::exclusive_node("test.inserted", TEST_MODULE, run);
    spec.nodes.insert(at, node);
    ServiceGraph {
        graph: t3dd_tasks::test_support::bound(&rig.scheduler, spec),
        main,
        trim: None,
    }
}

/// The graph of service `template` assembles, whose lot waits at its start while `hold` holds:
/// the main one when `main`.
pub(crate) fn service_held(
    rig: &Rig,
    template: ServiceTemplate,
    main: bool,
    hold: &Arc<AtomicBool>,
) -> ServiceGraph {
    let hold = Arc::clone(hold);
    service_with_node(rig, template, 0, main, move |_, _| {
        // Raised by a guard of the test (`Lift`), which lowers it as it falls; at most the bound
        // of a whole test, as a last resort (`held_while`).
        held_while(&hold);
        Ok(ExclusiveOutcome::Continue)
    })
}

/// The main graph of service, with a node after its intake that, once `overrun` is set, waits
/// until the clock of the lot passes the end of its budget: one lot that overruns, by a fact.
fn main_service_overrunning(
    rig: &Rig,
    registry: &Arc<Registry>,
    overrun: &Arc<AtomicBool>,
) -> ServiceGraph {
    // The clock the lot dates its budget on: the registry's.
    let clock = registry.clock();
    let overrun = Arc::clone(overrun);
    let template = ServiceTemplate::main(Arc::clone(registry));
    let run = move |_: &TaskContext<'_>, input: &mut dyn RunInput| {
        if overrun.swap(false, Ordering::AcqRel)
            && let Some(end) = lot(input)
                .service
                .main
                .as_ref()
                .map(|load| load.budget.end())
        {
            while clock.now() <= end {
                std::thread::yield_now();
            }
        }
        Ok(ExclusiveOutcome::Continue)
    };
    // After the head node and the intake, which dates the budget.
    service_with_node(rig, template, 2, true, run)
}

#[test]
fn service_respects_budget() {
    within(|| {
        let sets: [(&'static str, &'static SettingSetDecl); 2] = [
            ("trial", TrialTrack::DECL),
            ("frame", FrameServiceSettings::DECL),
        ];
        let mut rig = Rig::new(2, &FrameSettings::default());
        // The registry on the clock of the scheduler, as the facade builds it.
        let registry = Arc::new(test_commands(Some(rig.scheduler.clock())));
        let overrun = Arc::new(AtomicBool::new(false));
        let service = main_service_overrunning(&rig, &registry, &overrun);
        let (main, _) = add_served_track(
            &mut rig,
            "l3b.main",
            &[StepSystem::core(&SECOND)],
            false,
            service,
        );
        let prepare = |service: &mut SettingsService| {
            // Written in the file of the project, its only source.
            let index = service.registry().decl_index();
            let value = SettingValue::Unsigned(8);
            let entry = project_write(index, FrameServiceSettings::BUDGET_FRACTION_NAME, value, 1);
            assert!(service.push(entry).is_ok());
        };
        serve_settings(&mut rig, &registry, &[(main, "main")], &sets, prepare, None);
        let budget = |rig: &mut Rig| {
            rig.conductor
                .main_service_load()
                .map(|load| load.budget.duration.0)
        };
        let overran = |rig: &mut Rig| {
            rig.conductor
                .main_service_load()
                .map(|load| load.counts.overran)
        };
        let start = rig.conductor.time();
        // The first lot reads the declared default: a quarter of the nominal step; it makes the
        // version, which the main track applies at its next step.
        rig.ask_service(main);
        rig.settle(start);
        assert_eq!(budget(&mut rig), Some(STEP_120 / 4));
        play(&mut rig, start, 1..4);
        let before = overran(&mut rig).unwrap_or(0);
        // The next lot reads the value of the track, an eighth, and runs past it: counted.
        overrun.store(true, Ordering::Release);
        rig.ask_service(main);
        rig.settle(start.saturating_add(NanoDuration(4 * STEP_120)));
        assert_eq!(budget(&mut rig), Some(STEP_120 / 8));
        assert_eq!(overran(&mut rig), Some(before + 1));
    });
}

#[test]
fn the_lot_budget_is_read_again_on_a_change_only() {
    within(|| {
        let sets: [(&'static str, &'static SettingSetDecl); 2] = [
            ("trial", TrialTrack::DECL),
            ("frame", FrameServiceSettings::DECL),
        ];
        let write = |service: &mut SettingsService, value: u64, made: u64| {
            let index = service.registry().decl_index();
            let entry = project_write(
                index,
                FrameServiceSettings::BUDGET_FRACTION_NAME,
                SettingValue::Unsigned(value),
                made,
            );
            assert!(service.push(entry).is_ok());
        };
        let (mut rig, main, _) = two_tracks_of(&sets, |service| write(service, 8, 1), None);
        let read = |rig: &mut Rig| {
            rig.conductor
                .main_service_load()
                .map(|load| (load.counts.budget_reads, load.budget.duration.0))
        };
        let start = rig.conductor.time();
        // The first lot reads the budget: the declared default; its version goes to the main
        // track, which applies it at its next step.
        rig.ask_service(main);
        rig.settle(start);
        assert_eq!(read(&mut rig), Some((1, STEP_120 / 4)));
        play(&mut rig, start, 1..4);
        // Read again once, after that version; then never while nothing changes.
        served(&mut rig, &[main], start, 4..10);
        assert_eq!(read(&mut rig), Some((2, STEP_120 / 8)));
        // A change made during a pause: the lot of no step that applies it marks the budget,
        // and the next lot of service reads it again.
        let played = rig.conductor.track_steps(main);
        pause(&mut rig, main);
        write(super::home_settings::home_settings(&mut rig), 16, 2);
        let at = start.saturating_add(NanoDuration(10 * STEP_120));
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
        let (held, _) = add_served_track(&mut rig, "l3b.served", &[], false, service);
        let (other, _) = add_track(&mut rig, "l3b.playing", &[StepSystem::core(&AWAKE)], false);
        let start = rig.conductor.time();
        rig.settle(start);
        // A lot of service of the first track that does not end while it is held.
        let script_held = Lift::holding(&script.hold);
        rig.ask_service(held);
        let _ = rig.cycle(start.saturating_add(NanoDuration(STEP_120)));
        assert!(rig.conductor.in_flight_of(held));
        let before = rig.conductor.track_steps(other).unwrap_or(0);
        let mut step = 2;
        // The other track plays its steps meanwhile.
        wait_for("the other track plays", || {
            let _ = rig.cycle(start.saturating_add(NanoDuration(step * STEP_120)));
            step += 1;
            rig.conductor.track_steps(other).unwrap_or(0) > before + 2
        });
        assert!(rig.conductor.in_flight_of(held));
        drop(script_held);
        rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        assert!(!rig.conductor.in_flight_of(held));
    });
}

/// Two tracks of `two_tracks`, settled at the instant they start, once the scheduler has
/// calibrated its wake: the rig, the main track, the other and that instant.
fn calibrated_two_tracks() -> (Rig, TrackId, TrackId, Nanos) {
    let (mut rig, main, other) = two_tracks(|_| {}, None);
    let start = rig.conductor.time();
    rig.settle(start);
    wait_calibrated(&rig);
    (rig, main, other, start)
}

#[test]
fn propagation_costs_reach_each_world_once() {
    within(|| {
        let (mut rig, main, other, start) = calibrated_two_tracks();
        let lots = |rig: &Rig| [main, other].map(|track| service_lots(rig, track));
        let before = lots(&rig);
        // A measure of the facade, completed by the conductor with its workers and the wake.
        rig.conductor.set_propagation_costs(FACADE_MEASURE);
        play(&mut rig, start, 1..8);
        let frame = rig.scheduler.worker_counts().frame;
        assert!(
            rig.conductor
                .propagation_costs()
                .is_some_and(|costs| costs.workers == frame && costs.wake_ns > 0.0)
        );
        // One lot of service for each world to take it, then none.
        assert_eq!(lots(&rig), before.map(|lots| lots + 1));
    });
}

/// Fixed (test): the frame workers the tests of the costs of the propagation bring the
/// scheduler to in play, from the two of the rig, within the places of participants it started
/// with.
const MORE_FRAME_WORKERS: u32 = 3;

/// The costs of the propagation follow the frame workers in force: completed again with their
/// number when it changes in play, and given again to the worlds — the measure itself does not
/// depend on it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 38 point 9).
#[test]
fn propagation_costs_follow_the_frame_workers() {
    within(|| {
        let (mut rig, _main, _other, start) = calibrated_two_tracks();
        rig.conductor.set_propagation_costs(FACADE_MEASURE);
        play(&mut rig, start, 1..4);
        assert_eq!(
            rig.conductor.propagation_costs().map(|costs| costs.workers),
            Some(rig.scheduler.worker_counts().frame),
            "completed with the frame workers of the start"
        );
        let mut more = crate::l2_common::config(2, None);
        more.frame_workers = t3dd_tasks::Count::Set(MORE_FRAME_WORKERS);
        if let Err(error) = rig
            .scheduler
            .apply(&more, &t3dd_topology::test_support::one_level_machine(8))
        {
            panic!("the frame workers added: {error}");
        }
        play(&mut rig, start, 4..8);
        assert_eq!(
            rig.conductor.propagation_costs().map(|costs| costs.workers),
            Some(MORE_FRAME_WORKERS),
            "completed again with the frame workers in force"
        );
    });
}

/// Under two frame workers the costs of the propagation are taken back from every world, which
/// goes back to its propagation in series, without a refusal said; two workers again, the
/// costs come back, completed with them (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 35 point 9): 2, then 1, then 0,
/// then 2 workers in play.
#[test]
fn propagation_costs_are_taken_back_under_two_frame_workers() {
    within_alone(|| {
        let (mut rig, main, other, start) = calibrated_two_tracks();
        let refused = "the costs of the propagation were refused by a world";
        let refused_before = journal_lines_after(0, t3dd_frame::CHANNEL, refused);
        rig.conductor.set_propagation_costs(FACADE_MEASURE);
        play(&mut rig, start, 1..4);
        assert!(rig.conductor.propagation_costs().is_some(), "given at two");
        let lots = |rig: &Rig| [main, other].map(|track| service_lots(rig, track));
        let mut step = 4;
        for (workers, given) in [(1, false), (0, false), (2, true)] {
            let before = lots(&rig);
            let mut config = crate::l2_common::config(2, None);
            config.frame_workers = t3dd_tasks::Count::Set(workers);
            if let Err(error) = rig
                .scheduler
                .apply(&config, &t3dd_topology::test_support::one_level_machine(8))
            {
                panic!("{workers} frame workers applied: {error}");
            }
            play(&mut rig, start, step..step + 4);
            step += 4;
            assert_eq!(
                rig.conductor.propagation_costs().map(|costs| costs.workers),
                given.then_some(workers),
                "{workers} frame workers"
            );
            if workers != 0 {
                // Each world takes the change, given or taken back, by one lot of service.
                assert!(
                    lots(&rig).iter().zip(before).all(|(now, was)| *now > was),
                    "{workers} frame workers: each world took the change"
                );
            }
        }
        assert_eq!(
            journal_lines_after(0, t3dd_frame::CHANNEL, refused),
            refused_before,
            "no world refused its costs"
        );
    });
}

/// The memory under which the base of `trial.noted` passes its top.
const NOTED_LOW_MEMORY: u64 = 1 << 20;

/// A base a fact of the memory gives, and a top: under its top while the memory is unknown or
/// plenty, over it with little.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "trial.noted_settings", version = 1, default)]
#[settings(domain = "trial.noted", group = none, check = noted_valid)]
pub struct NotedSettings {
    /// A rule on the memory.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(base_of_memory, reads = [t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES]),
              origin = "fact: memory.allowed_bytes", sources = "project, session",
              writer = author)]
    pub base: u32,
    /// The top.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 8, machine = none, origin = "reasoning: a value of the tests",
              sources = "project, session", writer = author)]
    pub top: u32,
}

/// The base of `trial.noted`: past its top under `NOTED_LOW_MEMORY`, none otherwise.
fn base_of_memory(view: &FactView<'_>) -> SettingValue {
    let top = u64::from(NotedSettings::TOP_DEFAULT);
    SettingValue::Unsigned(
        match view.unsigned(t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES) {
            Some(bytes) if bytes < NOTED_LOW_MEMORY => top + 1,
            _ => 0,
        },
    )
}

/// The check of `trial.noted`: the base under the top.
fn noted_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let base = set.read(NotedSettings::BASE.field).as_unsigned();
    let top = set.read(NotedSettings::TOP.field).as_unsigned();
    match (base, top) {
        (Some(base), Some(top)) if base >= top => Err(CombinationError {
            settings: &["trial.noted.base"],
            reason: "the base must stay under the top",
        }),
        _ => Ok(()),
    }
}

#[test]
fn a_note_is_written_once_per_series() {
    within(|| {
        let noted = "trial.noted_settings";
        let said = journal_lines_after(0, t3dd_settings::CHANNEL, noted);
        // Less memory: the base its rule gives passes the top, and no line can leave; no answer
        // takes the refusal, so the series that takes the fact leaves a note.
        let sets: [(&'static str, &'static SettingSetDecl); 2] =
            [("trial", TrialTrack::DECL), ("trial", NotedSettings::DECL)];
        let (mut rig, main, other) = two_tracks_of(
            &sets,
            |service| {
                let little = FactSet::new().with(
                    t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES,
                    FactValue::Unsigned(NOTED_LOW_MEMORY / 2),
                );
                assert!(service.push(SettingsEntry::Facts(little)).is_ok());
            },
            None,
        );
        let start = rig.conductor.time();
        // The lot that closes the series writes its note; the lots after it write none.
        served(&mut rig, &[main, other], start, 0..8);
        assert_eq!(
            journal_lines_after(0, t3dd_settings::CHANNEL, noted),
            said + 1
        );
    });
}

/// Fixed (test): the margin of the wait a facade asks in play.
const NEW_MARGIN_US: u32 = 100;

/// A facade that serves nothing and asks, once, the wait `change`; it counts the waits the
/// conductor refused.
struct WaitFacade {
    change: Option<WaitChange>,
    refused: u32,
}

impl ServiceSource for WaitFacade {
    fn pending(&self, _track: TrackId) -> ServiceDemand {
        ServiceDemand::NONE
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        ServiceBundle::new(track, demand)
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}

    fn wait_change(&mut self) -> Option<WaitChange> {
        self.change.take()
    }

    fn wait_refused(&mut self) {
        self.refused += 1;
    }
}

/// `frame.wait.method` and `frame.wait.spin_margin_us` changed in play take effect at the next
/// boundary (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §9): the lot of service of the main track that comes back makes the
/// new wait, which the conductor and its window of lateness say from then on; the wait asked
/// once is made once.
#[test]
fn a_wait_changed_in_play_takes_effect_at_the_next_boundary() {
    within(|| {
        let (mut rig, main, _) = two_tracks(|_| {}, None);
        assert_eq!(rig.conductor.wait_precision().method, WaitMethod::Park);
        let wait = FrameWaitSettings {
            method: WaitMethod::ParkThenSpin,
            spin_margin_us: NEW_MARGIN_US,
            ..FrameWaitSettings::default()
        };
        let mut facade = WaitFacade {
            change: Some(WaitChange {
                wait,
                helpers: FrameWaitHelperSettings::default(),
            }),
            refused: 0,
        };
        // Not before a lot of service of the main track comes back.
        let start = rig.conductor.time();
        rig.ask_service(main);
        rig.settle_with(&mut facade, start);
        assert!(facade.change.is_none(), "the change was asked");
        assert_eq!(
            rig.conductor.wait_precision().method,
            WaitMethod::ParkThenSpin,
            "the new wait in force at the boundary"
        );
    });
}

/// Fixed (test): a slice of the play other than the default, within the bounds of its setting.
const NEW_SLICE_US: u32 = 2_000;

/// `frame.wait.play_slice_us` changed in play takes effect at the next boundary (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
/// amendment 35 point 5): the slice is the one of the next play, and the wait, whose method and
/// margin did not change, is not made again — the margin carried, past the bounds of its
/// setting, would refuse a wait made again.
#[test]
fn a_play_slice_changed_in_play_takes_effect_at_the_next_boundary() {
    within(|| {
        let (mut rig, main, _) = two_tracks(|_| {}, None);
        let before = rig.conductor.play_slice_in_force();
        let wait = FrameWaitSettings {
            method: WaitMethod::Park,
            spin_margin_us: u32::MAX,
            play_slice_us: NEW_SLICE_US,
            ..FrameWaitSettings::default()
        };
        let mut facade = WaitFacade {
            change: Some(WaitChange {
                wait,
                helpers: FrameWaitHelperSettings::default(),
            }),
            refused: 0,
        };
        assert_ne!(
            before.0,
            u64::from(NEW_SLICE_US) * t3dd_base::NS_PER_US,
            "the slice of the test is not the one in force"
        );
        let start = rig.conductor.time();
        rig.ask_service(main);
        rig.settle_with(&mut facade, start);
        assert!(facade.change.is_none(), "the change was asked");
        assert_eq!(facade.refused, 0, "the wait was not made again");
        assert_eq!(
            rig.conductor.play_slice_in_force().0,
            u64::from(NEW_SLICE_US) * t3dd_base::NS_PER_US,
            "the new slice in force at the boundary"
        );
        assert_eq!(rig.conductor.wait_precision().method, WaitMethod::Park);
    });
}

/// A slice of 0, or a timer slack past its bounds, changed in play is refused whole: told to the
/// facade, the slice in force and the wait as they were. A slice of 0 taken would have the
/// conductor play for ever without playing a task.
#[test]
fn a_slice_or_a_slack_out_of_its_bounds_is_refused_in_play() {
    within(|| {
        let (mut rig, main, _) = two_tracks(|_| {}, None);
        let slice = rig.conductor.play_slice_in_force();
        let slack = rig.conductor.timer_slack_in_force();
        let refused = [
            FrameWaitSettings {
                play_slice_us: 0,
                ..FrameWaitSettings::default()
            },
            FrameWaitSettings {
                play_slice_us: NEW_SLICE_US,
                timer_slack_ns: u32::MAX,
                ..FrameWaitSettings::default()
            },
        ];
        for wait in refused {
            let mut facade = WaitFacade {
                change: Some(WaitChange {
                    wait,
                    helpers: FrameWaitHelperSettings::default(),
                }),
                refused: 0,
            };
            let start = rig.conductor.time();
            rig.ask_service(main);
            rig.settle_with(&mut facade, start);
            assert!(facade.change.is_none(), "the change was asked");
            assert_eq!(facade.refused, 1, "the refusal told once");
            assert_eq!(rig.conductor.play_slice_in_force(), slice);
            assert_eq!(rig.conductor.timer_slack_in_force(), slack);
        }
    });
}

/// Fixed (test): a timer slack other than the default, within the bounds of its setting.
const NEW_SLACK_NS: u32 = 1_000;

/// `frame.wait.timer_slack_ns` changed in play takes effect at the next boundary (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
/// amendment 69): posed on the conductor's thread where the system has a timer slack, said in
/// the journal elsewhere; the wait, whose method did not change, is not made again.
#[test]
fn a_timer_slack_changed_in_play_takes_effect_at_the_next_boundary() {
    within(|| {
        let (mut rig, main, _) = two_tracks(|_| {}, None);
        assert_eq!(
            rig.conductor.timer_slack_in_force(),
            0,
            "the system's at first"
        );
        let wait = FrameWaitSettings {
            method: WaitMethod::Park,
            timer_slack_ns: NEW_SLACK_NS,
            ..FrameWaitSettings::default()
        };
        let mut facade = WaitFacade {
            change: Some(WaitChange {
                wait,
                helpers: FrameWaitHelperSettings::default(),
            }),
            refused: 0,
        };
        let start = rig.conductor.time();
        rig.ask_service(main);
        rig.settle_with(&mut facade, start);
        assert!(facade.change.is_none(), "the change was asked");
        assert_eq!(facade.refused, 0, "the wait was not made again");
        // In force only where the system took it: a slack refused is never said in force.
        let taken = if cfg!(any(target_os = "linux", target_os = "android")) {
            NEW_SLACK_NS
        } else {
            0
        };
        assert_eq!(
            rig.conductor.timer_slack_in_force(),
            taken,
            "the new slack in force at the boundary where the system has one"
        );
        assert_eq!(rig.conductor.wait_precision().method, WaitMethod::Park);
    });
}

/// Under `park_then_spin` with a margin of 0 — a wait that reads as a park —, a slice changed
/// alone does not make the wait again: the conductor compares with the method it asked, not with
/// the one its wait reads (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 35 point 5). The window carried, out of the
/// bounds of its setting, would refuse a wait made again.
#[test]
fn a_slice_alone_under_a_spin_of_no_margin_keeps_the_wait() {
    within(|| {
        let (mut rig, main, _) = two_tracks(|_| {}, None);
        let spin = FrameWaitSettings {
            method: WaitMethod::ParkThenSpin,
            spin_margin_us: 0,
            ..FrameWaitSettings::default()
        };
        let mut facade = WaitFacade {
            change: Some(WaitChange {
                wait: spin.clone(),
                helpers: FrameWaitHelperSettings::default(),
            }),
            refused: 0,
        };
        let start = rig.conductor.time();
        rig.ask_service(main);
        rig.settle_with(&mut facade, start);
        assert_eq!(facade.refused, 0, "the spin of no margin made");
        facade.change = Some(WaitChange {
            wait: FrameWaitSettings {
                play_slice_us: NEW_SLICE_US,
                precision_window: 0,
                ..spin
            },
            helpers: FrameWaitHelperSettings::default(),
        });
        let start = rig.conductor.time();
        rig.ask_service(main);
        rig.settle_with(&mut facade, start);
        assert!(facade.change.is_none(), "the change was asked");
        assert_eq!(facade.refused, 0, "the wait was not made again");
        assert_eq!(
            rig.conductor.play_slice_in_force().0,
            u64::from(NEW_SLICE_US) * t3dd_base::NS_PER_US
        );
    });
}

/// A wait refused in play (a margin past the bounds of its setting, refused on every system) is
/// told to the facade, once, and the wait in force stays: the facade no longer takes it for the
/// wait in force (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 34).
#[test]
fn a_wait_refused_in_play_is_told_to_the_facade() {
    within(|| {
        let (mut rig, main, _) = two_tracks(|_| {}, None);
        let wait = FrameWaitSettings {
            method: WaitMethod::ParkThenSpin,
            spin_margin_us: u32::MAX,
            ..FrameWaitSettings::default()
        };
        let mut facade = WaitFacade {
            change: Some(WaitChange {
                wait,
                helpers: FrameWaitHelperSettings::default(),
            }),
            refused: 0,
        };
        let start = rig.conductor.time();
        rig.ask_service(main);
        rig.settle_with(&mut facade, start);
        assert!(facade.change.is_none(), "the change was asked");
        assert_eq!(facade.refused, 1, "the refusal told once");
        assert_eq!(
            rig.conductor.wait_precision().method,
            WaitMethod::Park,
            "the wait in force stays"
        );
    });
}
