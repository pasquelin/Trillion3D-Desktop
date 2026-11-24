//! The settings on their way to the worlds and stages (amendment 7): mailboxes and lists of
//! returns that move without allocation, the deadline of the service that wakes the conductor
//! once, a paused track that takes its settings, and the back-pressure of a full mailbox.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use t3dd_base::{Nanos, Rate, TrackId};
use t3dd_frame::conductor::{FrameSettings, LotChoice, MAIN_OUTPUT, TrackHook};
use t3dd_frame::track::TrackState;
use t3dd_tasks::GraphSlot;

use crate::l2_common::{
    ImageProbe, MS, Probe, Rig, STEP_120, ServiceScript, TestStage, idle_service, image_graph,
    locked, main_service, wait_for, within,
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

#[test]
fn service_due_wakes_the_conductor_once() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        probe.sleep_after.store(true, Ordering::Release);
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.asleep", Rate::whole(120), false, &probe, service);
        // The first lot of service gives a deadline 80 ms later; the second, none.
        let due = Nanos(rig.scheduler.clock().now().0 + 80 * MS);
        locked(&script.dues).push_back(Some(due));
        rig.ask_service(main);
        let stop = rig.conductor.stop_handle();
        let lots = Arc::clone(&script);
        let stopper = std::thread::spawn(move || {
            // Stopped once the second lot of service ran: a state, not a pause.
            wait_for("the second lot of service", || {
                locked(&lots.lots).len() >= 2
            });
            stop.request();
        });
        if let Err(error) = rig.conductor.run(&rig.scheduler, &mut rig.services) {
            panic!("{error}");
        }
        assert!(stopper.join().is_ok());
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
        assert!(status.cycles <= status.waits + 1, "{status:?}");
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

/// A hook that holds its track at home while `holding`.
struct Holding {
    graph: GraphSlot,
    wake_on: TrackId,
    holding: Arc<AtomicBool>,
}

impl TrackHook for Holding {
    fn next_lot(&mut self, _track: TrackId) -> LotChoice {
        if self.holding.load(Ordering::Acquire) {
            LotChoice::NotYet {
                wake_on: self.wake_on,
            }
        } else {
            LotChoice::Run {
                graph: self.graph,
                max_ticks: u32::MAX,
            }
        }
    }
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
        let holding = Arc::new(AtomicBool::new(true));
        let Some(graph) = rig.conductor.track_slots(held).map(|slots| slots.step) else {
            panic!("the slots");
        };
        let hook = Holding {
            graph,
            wake_on: main,
            holding: Arc::clone(&holding),
        };
        if let Err(error) = rig.conductor.set_track_hook(held, Some(Box::new(hook))) {
            panic!("{error}");
        }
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
