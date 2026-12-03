//! The settings on their way to the worlds and stages (amendment 7): mailboxes and lists of
//! returns that move without allocation, the deadline of the service that wakes the conductor
//! once, a paused track that takes its settings, and the back-pressure of a full mailbox.

use core::sync::atomic::Ordering;
use core::time::Duration;
use std::sync::Arc;

use t3dd_base::{Nanos, Rate, TrackId};
use t3dd_frame::clock::{ClockMode, StepMode};
use t3dd_frame::conductor::{FrameSettings, LockstepPhase, LotKind, MAIN_OUTPUT};
use t3dd_frame::settings::FrameMailboxSettings;
use t3dd_frame::track::TrackState;

use crate::l2_common::settings::key;
use crate::l2_common::{
    ImageProbe, Lift, MS, Probe, Rig, STEP_120, ServiceScript, TestStage, idle_service,
    image_graph, locked, main_service, spec, wait_for, within,
};

#[test]
fn settings_mailbox_moves_allocate_nothing() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let main_probe = Arc::new(Probe::default());
        let other_probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.main", Rate::whole(120), false, &main_probe, service);
        let service = idle_service(&rig.scheduler);
        let other = rig.add_track("l2.other", Rate::whole(120), false, &other_probe, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let stage = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        {
            let mut settings = locked(&script.settings);
            let _ = settings.track_born(main, "main");
            let _ = settings.track_born(other, "other");
            let copies = settings.output_born("main");
            if let Some(input) = rig.conductor.image_input(stage) {
                input.copies = copies;
            }
        }
        let versions = 1_000_u64;
        for value in 0..versions + 20 {
            script.write("trial.track.weight@other", value + 1);
        }
        let mut step = 0;
        let mut play = |rig: &mut Rig, lots: u64| {
            for _ in 0..lots {
                step += 1;
                rig.ask_service(main);
                rig.settle(Nanos(start.0 + step * STEP_120));
                // The step after: the version reaches the other track's mailbox, then its lot.
                step += 1;
                rig.settle(Nanos(start.0 + step * STEP_120));
            }
        };
        play(&mut rig, 20);
        let allocations = allocation_counter::measure(|| play(&mut rig, versions));
        assert_eq!(
            allocations.count_total, 0,
            "the moves of the buffers allocate nothing"
        );
        // Every version made reached its track, in its order, and came back; none stayed on
        // the route or was refused there.
        let applied: Vec<u64> = locked(&other_probe.applied)
            .iter()
            .map(|(_, version, _)| *version)
            .collect();
        let made = locked(&script.versions).clone();
        assert_eq!(applied, made, "every version applied, in order");
        assert_eq!(made.len() as u64, versions + 20);
        assert_eq!(script.route_leftovers.load(Ordering::Acquire), 0);
        assert_eq!(script.route_refused.load(Ordering::Acquire), 0);
        assert!(script.given_back.load(Ordering::Acquire) >= versions);
    });
}

/// A track at 120 Hz that falls asleep after each step, its service played by the script
/// given back.
fn asleep_track() -> (Rig, Arc<ServiceScript>, TrackId) {
    let mut rig = Rig::new(2, &FrameSettings::default());
    let probe = Arc::new(Probe::default());
    probe.sleep_after.store(true, Ordering::Release);
    let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
    let service = main_service(&rig.scheduler, &script);
    let main = rig.add_track("l2.asleep", Rate::whole(120), false, &probe, service);
    (rig, script, main)
}

/// The deadline of the settings service is the loop's deadline, once its track sleeps, and the
/// lot of service leaves at it, not before (amendment 7, point 13), in simulated time: the
/// cycles at given instants, one just before the deadline, one at it.
#[test]
fn service_due_is_the_deadline_in_simulated_time() {
    within(|| {
        let (mut rig, script, main) = asleep_track();
        let start = rig.conductor.time();
        // The first lot of service gives a deadline 80 ms later; the second, none.
        let due = Nanos(start.0 + 80 * MS);
        locked(&script.dues).push_back(Some(due));
        rig.ask_service(main);
        rig.settle(start);
        let report = rig.cycle(start);
        assert!(matches!(
            rig.conductor.tracks().get(main).map(|track| track.state),
            Some(TrackState::Asleep { .. })
        ));
        assert_eq!(locked(&script.lots).len(), 1, "the lot asked");
        assert_eq!(report.deadline, Some(due), "the deadline of the service");
        // Nothing out: the loop would sleep to the deadline, woken by nothing.
        assert_eq!(rig.conductor.in_flight(), 0);
        assert_eq!(rig.conductor.wakes_awaited(report.deadline).1, Some(due));
        // Just before it, no lot of service; at it, one.
        rig.settle(Nanos(due.0 - 1));
        assert_eq!(locked(&script.lots).len(), 1, "not before its deadline");
        rig.settle(due);
        let lots = locked(&script.lots).clone();
        assert_eq!(lots.len(), 2, "{lots:?}");
        assert_eq!(rig.conductor.status().service_due_lots, 1);
        // The second gave no deadline: none any more.
        let report = rig.cycle(due);
        assert_eq!(report.deadline, None, "{report:?}");
    });
}

#[test]
#[ignore = "real-time timing, run at rest by the step frame-realtime of tools/check.sh"]
fn service_due_wakes_the_conductor_once() {
    within(|| {
        let (mut rig, script, main) = asleep_track();
        // The first lot of service gives a deadline 80 ms later; the second, none.
        let due = Nanos(rig.scheduler.clock().now().0 + 80 * MS);
        locked(&script.dues).push_back(Some(due));
        rig.ask_service(main);
        // Stopped once the second lot of service ran: a state, not a pause.
        let lots = Arc::clone(&script);
        rig.run_until(Duration::from_secs(10), move || {
            locked(&lots.lots).len() >= 2
        });
        // The track fell asleep after its first lot, and the loop slept until the deadline:
        // one wake at it, which launched the second lot of service, at the deadline or after.
        assert!(matches!(
            rig.conductor.tracks().get(main).map(|track| track.state),
            Some(TrackState::Asleep { .. })
        ));
        let lots = locked(&script.lots).clone();
        assert_eq!(lots.len(), 2, "{lots:?}");
        assert!(lots[1] >= due);
        let status = rig.conductor.status();
        assert_eq!(status.wakes_at_deadline, 1, "{status:?}");
        // No wake before the deadline but the returns of its lots and the stop (amendment 7,
        // point 13): a cycle per wake, no more.
        let launched = rig
            .conductor
            .track_lots(main)
            .map_or(0, |(lots, _)| lots[0] + lots[1]);
        assert!(status.wakes_woken <= launched + 1, "{status:?}");
        // A cycle per wait, or per sleep skipped because a lot was back already, plus the
        // last: no cycle for nothing.
        assert!(
            status.cycles <= status.waits + status.sleeps_skipped + 1,
            "{status:?}"
        );
        assert_eq!(status.service_due_lots, 1);
    });
}

#[test]
fn paused_track_takes_its_settings() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let main_probe = Arc::new(Probe::default());
        let paused_probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.main", Rate::whole(120), false, &main_probe, service);
        let service = idle_service(&rig.scheduler);
        let paused = rig.add_track("l2.paused", Rate::whole(120), true, &paused_probe, service);
        let _ = locked(&script.settings).track_born(paused, "paused");
        let start = rig.conductor.time();
        rig.settle(start);
        script.write("trial.track.weight@paused", 9);
        rig.ask_service(main);
        rig.settle(Nanos(start.0 + STEP_120));
        rig.settle(Nanos(start.0 + 2 * STEP_120));
        // A lot of no step applied the version to the paused world, and it stays paused at
        // its step 0.
        let versions = locked(&script.versions).clone();
        let applied = locked(&paused_probe.applied).clone();
        assert_eq!(applied.len(), 1);
        assert_eq!(applied[0].0, paused);
        assert_eq!(Some(applied[0].1), versions.first().copied());
        assert_eq!(locked(&paused_probe.empty_lots).clone(), vec![(paused, 0)]);
        assert!(paused_probe.steps_of(paused).is_empty());
        assert!(matches!(
            rig.conductor.tracks().get(paused).map(|track| track.state),
            Some(TrackState::Paused { .. })
        ));
        assert!(
            rig.conductor
                .track_lot(paused)
                .is_some_and(|lot| lot.mailbox.is_empty())
        );
        assert_eq!(rig.conductor.status().settings_only_lots, 1);
    });
}

#[test]
fn full_mailbox_holds_back_the_main_service() {
    within(|| {
        let settings = FrameSettings {
            settings_mailbox_slots: 2,
            ..FrameSettings::default()
        };
        let mut rig = Rig::new(2, &settings);
        let main_probe = Arc::new(Probe::default());
        let held_probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.main", Rate::whole(120), false, &main_probe, service);
        let service = idle_service(&rig.scheduler);
        let held = rig.add_track("l2.held", Rate::whole(120), false, &held_probe, service);
        let _ = locked(&script.settings).track_born(held, "held");
        let holding = rig.hold_at_home(held, main);
        for value in 1..=6 {
            script.write("trial.track.weight@held", value);
        }
        let start = rig.conductor.time();
        let mut step = 0;
        for _ in 0..10 {
            step += 1;
            rig.ask_service(main);
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        // Two versions fill the held track's mailbox, the third waits on the route: no lot of
        // service of the main track leaves while it waits, and it is counted.
        assert_eq!(
            locked(&script.lots).len(),
            3,
            "the lots of service before the hold"
        );
        assert!(
            rig.conductor
                .track_lot(held)
                .is_some_and(|lot| lot.mailbox.is_full())
        );
        assert!(rig.conductor.status().settings_held_back > 0);
        assert!(held_probe.steps_of(held).is_empty());
        // The track plays again: it takes its mailbox, the route empties, the service goes on.
        holding.store(false, Ordering::Release);
        for _ in 0..10 {
            step += 1;
            rig.ask_service(main);
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        assert!(locked(&script.lots).len() >= 6);
        let applied: Vec<u64> = locked(&held_probe.applied)
            .iter()
            .map(|(_, version, _)| *version)
            .collect();
        let versions = locked(&script.versions).clone();
        assert_eq!(
            applied,
            versions[..applied.len()].to_vec(),
            "every version, in order"
        );
        assert!(applied.len() >= 6);
    });
}

/// A track before the main one in the table, home with its list of returns over half full, and
/// the main track, whose next lot of service is due at the step after `now` if it was asked.
struct BeforeOverHalf {
    rig: Rig,
    before: TrackId,
    main: TrackId,
    now: u64,
    /// The probes of the track before and of the main track.
    probes: [Arc<Probe>; 2],
    _script: Arc<ServiceScript>,
}

/// The lots of service `track` launched.
fn services_of(rig: &Rig, track: TrackId) -> u64 {
    rig.conductor
        .track_lots(track)
        .map_or(0, |(lots, _)| lots[LotKind::Service.rank()])
}

/// Sets up a `BeforeOverHalf`, its service due at the step after `now` if `due_next`.
fn before_over_half(due_next: bool) -> BeforeOverHalf {
    let settings = FrameSettings {
        settings_mailbox_slots: 2,
        ..FrameSettings::default()
    };
    let mut rig = Rig::new(2, &settings);
    let before_probe = Arc::new(Probe::default());
    let main_probe = Arc::new(Probe::default());
    let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
    // The track before the main one in the table, then the main track.
    let service = idle_service(&rig.scheduler);
    let before = rig.add_track("l2.before", Rate::whole(120), false, &before_probe, service);
    let service = main_service(&rig.scheduler, &script);
    let main = rig.add_track("l2.main", Rate::whole(120), false, &main_probe, service);
    if let Err(error) = rig.conductor.set_main_track(main) {
        panic!("{error}");
    }
    let _ = locked(&script.settings).track_born(before, "before");
    let mut now = rig.conductor.time().0;
    // One buffer more than half the list of returns (twice the places of the mailbox): each
    // version applied by the track before, taken out of its list while it is home.
    let mut kept: Vec<t3dd_settings::TrackDelta> = Vec::new();
    // The last lot of service sets the deadline of the next at the step after: the main track
    // asks for it there, by its deadline alone.
    let due = Nanos(now + 7 * STEP_120);
    for value in 1..=3 {
        if value == 3 && due_next {
            locked(&script.dues).push_back(Some(due));
        }
        script.write("trial.track.weight@before", value);
        rig.ask_service(main);
        now += STEP_120;
        rig.settle(Nanos(now));
        now += STEP_120;
        rig.settle(Nanos(now));
        let lot = rig.home_lot(before);
        while let Some(delta) = lot.returns.pop() {
            kept.push(delta);
        }
    }
    assert_eq!(kept.len(), 3, "a buffer applied per version");
    let lot = rig.home_lot(before);
    for delta in kept {
        assert!(lot.returns.push(delta).is_ok());
    }
    assert!(lot.returns.over_half());
    assert_eq!(Nanos(now + STEP_120), due);
    BeforeOverHalf {
        rig,
        before,
        main,
        now,
        probes: [before_probe, main_probe],
        _script: script,
    }
}

/// A track out on a lot that left, at a cycle before, with its list of returns over half full
/// holds back the service the main track asks for, until the lot is home; the lot of service
/// that then leaves takes the list.
#[test]
fn a_lot_out_with_its_list_over_half_holds_the_main_service() {
    within(|| {
        let BeforeOverHalf {
            mut rig,
            before,
            main,
            mut now,
            probes,
            ..
        } = before_over_half(false);
        let services = services_of(&rig, main);
        let held = rig.conductor.status().settings_held_back;
        {
            let [before_probe, _] = &probes;
            let _hold = Lift::holding(&before_probe.hold);
            // The track before leaves with its list and stays out; nothing asks for the service.
            now += STEP_120;
            rig.cycle(Nanos(now));
            assert!(rig.conductor.in_flight_of(before), "the track before left");
            assert_eq!(services_of(&rig, main), services);
            wait_for("the main track home", || {
                rig.cycle(Nanos(now));
                !rig.conductor.in_flight_of(main)
            });
            // At a later cycle, the main track asks for its service: the lot out holds it back.
            rig.ask_service(main);
            rig.cycle(Nanos(now));
            assert!(
                rig.conductor.in_flight_of(before),
                "the track before is out"
            );
            assert_eq!(
                services_of(&rig, main),
                services,
                "held back while the lot is out"
            );
            assert!(rig.conductor.status().settings_held_back > held);
        }
        // Let go: the lot comes home, the service leaves and takes the list.
        rig.settle(Nanos(now));
        assert_eq!(
            services_of(&rig, main),
            services + 1,
            "the service left once the lot was home"
        );
        assert!(
            rig.home_lot(before).returns.is_empty(),
            "the lot of service took the list"
        );
    });
}

/// The hold of the main service lot is read as the cycle finds it before any lot of the cycle
/// leaves: a track before the main one in the table, home with its list of returns over half
/// full, that leaves with it in the same cycle, does not hold back the service the main track
/// asks for in that cycle. Home again, its list over half full asks for one more lot of service
/// by itself, which takes it.
#[test]
fn the_hold_of_the_main_service_is_read_before_the_lots_of_the_cycle() {
    within(|| {
        let BeforeOverHalf {
            mut rig,
            before,
            main,
            mut now,
            ..
        } = before_over_half(true);
        let services = services_of(&rig, main);
        let held = rig.conductor.status().settings_held_back;
        // One cycle: the track before leaves first, its list over half full; the main track asks
        // for its service, due now.
        now += STEP_120;
        rig.cycle(Nanos(now));
        assert!(
            rig.conductor.in_flight_of(before),
            "the track before left first"
        );
        assert_eq!(
            services_of(&rig, main),
            services + 1,
            "the service left in the same cycle"
        );
        assert_eq!(rig.conductor.status().settings_held_back, held);
        rig.settle(Nanos(now));
        assert_eq!(
            services_of(&rig, main),
            services + 2,
            "the list back over half full asked for the service"
        );
        assert!(
            rig.home_lot(before).returns.is_empty(),
            "the lot of service took the list"
        );
    });
}

/// A list of returns over half full at home asks for the service of the main track by itself,
/// even when it was filled from outside the conductor (`track_lot`); the lot of service takes it.
#[test]
fn a_list_of_returns_filled_at_home_asks_for_the_main_service() {
    within(|| {
        let BeforeOverHalf {
            mut rig,
            before,
            main,
            now,
            ..
        } = before_over_half(false);
        let services = services_of(&rig, main);
        // At the same instant: no step is due, and nothing else asks for the service.
        rig.settle(Nanos(now));
        assert_eq!(
            services_of(&rig, main),
            services + 1,
            "the list over half full asked for the service"
        );
        assert!(
            rig.home_lot(before).returns.is_empty(),
            "the lot of service took the list"
        );
        rig.settle(Nanos(now));
        assert_eq!(services_of(&rig, main), services + 1, "and asks no more");
    });
}

#[test]
fn sleeping_track_is_woken_by_its_settings() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let main_probe = Arc::new(Probe::default());
        let sleeping_probe = Arc::new(Probe::default());
        sleeping_probe.sleep_after.store(true, Ordering::Release);
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.main", Rate::whole(120), false, &main_probe, service);
        let service = idle_service(&rig.scheduler);
        let sleeping = rig.add_track(
            "l2.sleeping",
            Rate::whole(120),
            false,
            &sleeping_probe,
            service,
        );
        let _ = locked(&script.settings).track_born(sleeping, "sleeping");
        let start = rig.conductor.time();
        rig.settle(start);
        rig.settle(Nanos(start.0 + STEP_120));
        assert!(matches!(
            rig.conductor
                .tracks()
                .get(sleeping)
                .map(|track| track.state),
            Some(TrackState::Asleep { .. })
        ));
        let before = sleeping_probe.count_of(sleeping);
        // A version for it: it wakes, and its next lot applies the version.
        script.write("trial.track.weight@sleeping", 3);
        rig.ask_service(main);
        for step in 2..5 {
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        assert_eq!(rig.conductor.status().woken_by_settings, 1);
        let applied = locked(&sleeping_probe.applied).clone();
        assert_eq!(applied.len(), 1);
        assert_eq!(applied[0].0, sleeping);
        assert!(
            sleeping_probe.count_of(sleeping) > before,
            "it played once woken"
        );
    });
}

/// The versions written so far, and those a probe applied, in order.
fn versions_of(script: &ServiceScript, probe: &Probe) -> (Vec<u64>, Vec<u64>) {
    let made = locked(&script.versions).clone();
    let applied = locked(&probe.applied)
        .iter()
        .map(|(_, version, _)| *version)
        .collect();
    (made, applied)
}

#[test]
fn main_track_own_full_mailbox_never_holds_its_service_for_ever() {
    within(|| {
        let settings = FrameSettings {
            settings_mailbox_slots: 2,
            ..FrameSettings::default()
        };
        let mut rig = Rig::new(2, &settings);
        let probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.main", Rate::whole(120), false, &probe, service);
        let _ = locked(&script.settings).track_born(main, "main");
        for value in 1..=3 {
            script.write("trial.track.weight@main", value);
        }
        // Three lots of service at the same instant, no step due between them: two versions
        // fill the main track's own mailbox, the third waits on the route for it.
        let start = rig.conductor.time();
        rig.settle(start);
        for _ in 0..3 {
            rig.ask_service(main);
            rig.settle(start);
        }
        assert_eq!(locked(&script.lots).len(), 3);
        assert!(
            rig.conductor
                .track_lot(main)
                .is_some_and(|lot| lot.mailbox.is_full())
        );
        // Its lot asks for its service again (a lot of service refused by the scheduler asks
        // the same): its steps wait for it, and only its own lots empty its mailbox. A lot of
        // no step empties it: the route, then the service, go on (amendment 9, point 16).
        rig.ask_service(main);
        let (lots, applying) = (Arc::clone(&script), Arc::clone(&probe));
        rig.run_until(Duration::from_secs(10), move || {
            locked(&lots.lots).len() >= 4 && locked(&applying.applied).len() >= 3
        });
        assert!(locked(&script.lots).len() >= 4, "the service went on");
        let (made, applied) = versions_of(&script, &probe);
        assert_eq!(applied, made, "every version applied, in order");
        assert!(rig.conductor.status().settings_only_lots >= 1);
    });
}

#[test]
fn variable_main_track_waiting_for_its_service_plays_nothing() {
    within(|| {
        let settings = FrameSettings {
            settings_mailbox_slots: 2,
            ..FrameSettings::default()
        };
        let mut rig = Rig::new(2, &settings);
        let main_probe = Arc::new(Probe::default());
        let held_probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let spec = spec("l2.main", Rate::whole(120), StepMode::Variable, false);
        let main = rig.add_track_with(spec, &main_probe, service, Vec::new());
        let service = idle_service(&rig.scheduler);
        let held = rig.add_track("l2.held", Rate::whole(120), false, &held_probe, service);
        let _ = locked(&script.settings).track_born(held, "held");
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        let holding = rig.hold_at_home(held, main);
        // The held track's mailbox fills, a third version waits on the route: the main
        // service is held back by the held track, not by the main one.
        for value in 1..=3 {
            script.write("trial.track.weight@held", value);
        }
        let mut step = 0;
        for _ in 0..6 {
            step += 1;
            rig.ask_service(main);
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        assert_eq!(locked(&script.lots).len(), 3);
        // The main track asks for its service: neither the passage of the fixed steps nor the
        // one after the master's image lets it play, though images leave.
        rig.ask_service(main);
        let (played, made) = (main_probe.count_of(main), images.images_count());
        for _ in 0..6 {
            step += 1;
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        assert!(images.images_count() > made, "images left");
        assert_eq!(
            main_probe.count_of(main),
            played,
            "no step before its service"
        );
        // Let go, the held track empties its mailbox, the service passes, and the main track
        // plays again.
        holding.store(false, Ordering::Release);
        for _ in 0..12 {
            step += 1;
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        assert!(locked(&script.lots).len() >= 4, "the service passed");
        assert!(
            main_probe.count_of(main) > played,
            "the main track plays again"
        );
    });
}

/// The fewest places of a mailbox that `frame.settings.mailbox_slots` admits.
fn fewest_places() -> u16 {
    *FrameMailboxSettings::MAILBOX_SLOTS_RANGE.start()
}

#[test]
fn full_mailbox_of_the_master_never_blocks_lockstep() {
    within(|| {
        let places = fewest_places();
        // Two versions more than the mailbox has places.
        let versions = u64::from(places) + 2;
        let settings = FrameSettings {
            clock_mode: ClockMode::Lockstep,
            lockstep_substeps: Some(1),
            settings_mailbox_slots: usize::from(places),
            ..FrameSettings::default()
        };
        let mut rig = Rig::new(2, &settings);
        let probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.main", Rate::whole(120), false, &probe, service);
        // A second track in lockstep, held at home by its hook for a while: its turn is not
        // done, no image leaves, and a version waits on the route, which holds the service of
        // the main track back.
        let other_probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let other = rig.add_track("l2.other", Rate::whole(120), false, &other_probe, service);
        let _ = locked(&script.settings).track_born(other, "other");
        let holding = rig.hold_at_home(other, main);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let stage = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, start));
        let copies = locked(&script.settings).output_born("main");
        if let Some(input) = rig.conductor.image_input(stage) {
            input.copies = copies;
        }
        for value in 50..50 + versions {
            script.write("trial.output.rate", value);
            script.write("trial.track.weight@other", value);
        }
        // Lots of service each asking for the next, two versions more than the master's mailbox
        // has places, and as many for the other track: a lot of steps between two lots of service
        // (§3.8). The other track held, no image leaves: a version waits on the route, and holds
        // the service back (point 3).
        script.ask_again.store(true, Ordering::Release);
        rig.ask_service(main);
        wait_for("the service held back", || {
            rig.cycle(start);
            rig.conductor.status().settings_held_back > 0
        });
        // Let go, the other track plays its turn, each turn its image, which empties the
        // master's mailbox. The route, the service, the steps and the images go on (amendment 9,
        // points 3, 24, 32).
        holding.store(false, Ordering::Release);
        wait_for("the versions shown, the steps and the images on", || {
            rig.cycle(start);
            locked(&script.versions).len() >= 2 * usize::from(places) + 4
                && probe.count_of(main) >= 3
                && images.images_count() >= 3
                && images.applied_count() >= u32::from(places) + 2
                && locked(&other_probe.applied).len() >= usize::from(places) + 2
        });
        script.ask_again.store(false, Ordering::Release);
        assert_eq!(locked(&script.versions).len(), 2 * usize::from(places) + 4);
    });
}

/// The main track held back for its service, its own mailbox empty, never holds the image of
/// its turn back in lockstep (`frame.md` amendment 9, point 24): a second stage that shows
/// every step is stopped, so that every slot waits for it and the main track cannot play its
/// turn. Lots of service fill the master's mailbox, of the fewest places its setting admits;
/// the next, behind steps that found no slot, puts the next version on the route, where it
/// waits for the master's image: the service is held back, the main track with it. Only the
/// image of the turn empties the master's mailbox: it leaves, and the versions on the route
/// reach it; once the second stage goes on, the steps and the last version too.
#[test]
fn a_main_track_held_for_its_service_never_holds_the_image_back() {
    within(|| {
        let places = fewest_places();
        // Twice the places of the mailbox, and one: the mailbox filled twice, each time with a
        // version on the route behind it.
        let versions = 2 * u64::from(places) + 1;
        let settings = FrameSettings {
            clock_mode: ClockMode::Lockstep,
            lockstep_substeps: Some(1),
            settings_mailbox_slots: usize::from(places),
            ..FrameSettings::default()
        };
        let mut rig = Rig::new(2, &settings);
        let probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.main", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let stage = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, start));
        let copies = locked(&script.settings).output_born("main");
        if let Some(input) = rig.conductor.image_input(stage) {
            input.copies = copies;
        }
        let recorded = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &recorded));
        let mut recording = TestStage::new(graph, 120, start);
        recording.every_step = true;
        recording.stalled.store(true, Ordering::Release);
        let stalled = Arc::clone(&recording.stalled);
        rig.add_stage(key("recording"), recording);
        // The turns go on until every slot waits for the recording.
        let mut now = start.0;
        while rig
            .conductor
            .ring(main)
            .is_some_and(|ring| ring.free_slots() > 0)
        {
            now += STEP_120;
            rig.settle(Nanos(now));
            assert!(now < start.0 + 64 * STEP_120, "the ring never filled");
        }
        for _ in 0..4 {
            now += STEP_120;
            rig.settle(Nanos(now));
        }
        let (played, shown) = (probe.count_of(main), images.images_count());
        assert_eq!(
            rig.conductor.lockstep_phase(),
            LockstepPhase::Steps,
            "the turn waits for a slot"
        );
        // The versions for the master, each lot of service asking for the next.
        for value in 50..50 + versions {
            script.write("trial.output.rate", value);
        }
        script.ask_again.store(true, Ordering::Release);
        rig.ask_service(main);
        // A lot of service is always out: one cycle at a time, each lot back before the next.
        // Without the hold of the main track counted (point 24), no image leaves: the bound.
        let mut cycles = 0;
        while images.applied_count() < 2 * u32::from(places) {
            now += STEP_120;
            cycle_then_back(&mut rig, Nanos(now));
            cycles += 1;
            assert!(cycles < 200, "the versions on the route never shown");
        }
        assert!(rig.conductor.status().settings_held_back > 0, "held back");
        assert_eq!(probe.count_of(main), played, "no slot: no step");
        assert!(images.images_count() > shown, "the images left");
        // The recording goes on: the slots come back, the steps, their images and the last
        // version too.
        stalled.store(false, Ordering::Release);
        for _ in 0..30 {
            now += STEP_120;
            cycle_then_back(&mut rig, Nanos(now));
        }
        script.ask_again.store(false, Ordering::Release);
        assert!(probe.count_of(main) >= played + 3, "the steps went on");
        assert_eq!(
            images.applied_count(),
            2 * u32::from(places) + 1,
            "every version shown"
        );
        assert_eq!(locked(&script.versions).len(), 2 * usize::from(places) + 1);
    });
}

/// A lot that will write no step takes no slot and takes none back (`frame.md` amendment 9,
/// point 29): with every slot of the paused track waiting for a stage that may skip, its lot of
/// settings alone leaves the ring as it was, and that stage skips nothing.
#[test]
fn a_lot_of_settings_alone_takes_no_slot() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let main_probe = Arc::new(Probe::default());
        let probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        // The main track steps once a second: what the second stage skips is the other's.
        let main = rig.add_track("l2.main", Rate::whole(1), false, &main_probe, service);
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.short", Rate::whole(120), false, &probe, service);
        let _ = locked(&script.settings).track_born(track, "short");
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        // The second stage draws nothing: the slots the master read wait for it.
        let wall_images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &wall_images));
        let wall = TestStage::new(graph, 120, start);
        wall.stalled.store(true, Ordering::Release);
        let wall = rig.add_stage(key("wall"), wall);
        let ring = |rig: &Rig| {
            rig.conductor.ring(track).map(|ring| {
                (
                    ring.free_slots(),
                    ring.waiting_slots(),
                    ring.pending_ticks(),
                )
            })
        };
        let mut now = start.0;
        while ring(&rig).is_some_and(|(free, _, _)| free > 0) {
            now += STEP_120;
            rig.settle(Nanos(now));
            assert!(now < start.0 + 64 * STEP_120, "the ring never filled");
        }
        if let Some(track) = rig.conductor.tracks_mut().get_mut(track) {
            let _ = track.pause(Nanos(now));
        }
        // The master reads what is left for it: every slot then waits for the second stage.
        now += STEP_120;
        rig.settle(Nanos(now));
        let before = ring(&rig);
        assert_eq!(before, Some((0, 4, 0)));
        let skipped = rig.conductor.steps_skipped(wall);
        script.write("trial.track.weight@short", 9);
        rig.ask_service(main);
        rig.settle(Nanos(now + STEP_120));
        rig.settle(Nanos(now + 2 * STEP_120));
        // The settings were applied by a lot of no step, which took nothing.
        assert_eq!(locked(&probe.applied).len(), 1);
        assert!(locked(&probe.empty_lots).iter().any(|(of, _)| *of == track));
        assert_eq!(ring(&rig), before, "the ring as it was");
        assert_eq!(
            rig.conductor.steps_skipped(wall),
            skipped,
            "nothing skipped"
        );
        assert_eq!(skipped, Some(0));
    });
}

/// One cycle at `now`, then every lot back before the next: the order of a cycle decides.
fn cycle_then_back(rig: &mut Rig, now: Nanos) {
    rig.cycle(now);
    wait_for("the lots back", || {
        rig.conductor.lots_back() >= rig.conductor.in_flight()
    });
}

/// In lockstep, a service asked at each return never holds the image back (`frame.md`
/// amendment 9, point 32): the switch to the image is decided in the master's pass, before
/// any lot, once every track in lockstep has done its turn and is home. The service of the
/// main track falls due at each cycle from some instant on (its deadline always past), for a
/// while: whatever the cycle it starts at, even just as the main track has done its turn, the
/// image of that turn leaves; once the service is no longer due, the images and the steps go
/// on. (A lot of steps of the main track comes between two of its lots of service: §3.8.)
#[test]
fn a_service_due_at_every_cycle_never_holds_lockstep() {
    within(|| {
        for offset in 1..=6_u64 {
            let settings = FrameSettings {
                clock_mode: ClockMode::Lockstep,
                lockstep_substeps: Some(1),
                ..FrameSettings::default()
            };
            let mut rig = Rig::new(2, &settings);
            let probe = Arc::new(Probe::default());
            let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
            let service = main_service(&rig.scheduler, &script);
            let main = rig.add_track("l2.main", Rate::whole(120), false, &probe, service);
            let start = rig.conductor.time();
            let images = Arc::new(ImageProbe::default());
            let graph = rig.install(image_graph(&rig.scheduler, &images));
            rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, start));
            let now = core::cell::Cell::new(start.0);
            let cycle = |rig: &mut Rig| {
                now.set(now.get() + MS);
                cycle_then_back(rig, Nanos(now.get()));
            };
            for _ in 0..8 {
                cycle(&mut rig);
            }
            // A first lot of service: its deadline falls `offset` cycles later, then each lot
            // of service gives a deadline already past, twelve times.
            {
                let mut dues = locked(&script.dues);
                dues.push_back(Some(Nanos(now.get() + offset * MS)));
                for _ in 0..12 {
                    dues.push_back(Some(Nanos(0)));
                }
            }
            let service_lots = |rig: &Rig| {
                rig.conductor
                    .track_lots(main)
                    .map_or(0, |(lots, _)| lots[1])
            };
            let first = service_lots(&rig);
            rig.ask_service(main);
            let mut cycles = 0;
            while service_lots(&rig) < first + 13 {
                cycle(&mut rig);
                cycles += 1;
                assert!(cycles < 200, "offset {offset}: the lots of service");
            }
            // Every turn played has its image, the service due at every cycle or not.
            assert_eq!(
                images.images_count(),
                probe.count_of(main),
                "offset {offset}: a turn without its image"
            );
            // The service no longer due: the images and the steps go on.
            let (images_due, steps_due) = (images.images_count(), probe.count_of(main));
            for _ in 0..20 {
                cycle(&mut rig);
            }
            assert!(images.images_count() >= images_due + 3, "offset {offset}");
            assert!(probe.count_of(main) >= steps_due + 3, "offset {offset}");
        }
    });
}

/// A point of service is between two lots of steps (`frame.md` §3.8): a lot of service that
/// asks for the next one (what is left of its commands, its loading) never starves the steps
/// of its track. Each lot of service asks again; at each step, the step goes first, then the
/// next lot of service.
#[test]
fn a_service_asked_again_never_starves_the_steps() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.main", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        script.ask_again.store(true, Ordering::Release);
        rig.ask_service(main);
        // Three cycles at each step: a lot of service keeps asking, so lots are never all back
        // for long.
        for step in 1..=30 {
            for _ in 0..3 {
                cycle_then_back(&mut rig, Nanos(start.0 + step * STEP_120));
            }
        }
        script.ask_again.store(false, Ordering::Release);
        assert!(probe.count_of(main) >= 29, "{} steps", probe.count_of(main));
        assert!(
            locked(&script.lots).len() >= 29,
            "{} lots of service",
            locked(&script.lots).len()
        );
    });
}

/// `service_due_lots` counts the lots of service that leave for the deadline of the settings
/// service, once each: with a lot of steps going first after each lot of service (point 33),
/// the cycles where the steps go first count nothing.
#[test]
fn service_due_lots_counts_each_lot_once() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.main", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        // The first lot of service asked; each of the next ten gives a deadline already past.
        {
            let mut dues = locked(&script.dues);
            for _ in 0..11 {
                dues.push_back(Some(Nanos(0)));
            }
        }
        rig.ask_service(main);
        for step in 1..=40 {
            for _ in 0..3 {
                cycle_then_back(&mut rig, Nanos(start.0 + step * STEP_120));
            }
        }
        let lots = rig
            .conductor
            .track_lots(main)
            .map_or(0, |(lots, _)| lots[1]);
        assert_eq!(lots, 12, "the lot asked, then eleven for the deadline");
        assert_eq!(rig.conductor.status().service_due_lots, 11);
        assert!(probe.count_of(main) >= 39, "the steps went on");
    });
}
