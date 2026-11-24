//! What the conductor reserves when a track or a stage is added (`frame.md` amendment 9,
//! points 4 to 6): room for every track and stage, what is in flight included; nothing kept
//! by an `add_track` that fails; the steps per image of lockstep that follow a stage added
//! after its track.

use core::sync::atomic::Ordering;
use core::time::Duration;
use std::sync::Arc;
use std::time::Instant;

use t3dd_base::{Nanos, Rate};
use t3dd_frame::clock::{ClockMode, StepMode};
use t3dd_frame::conductor::{ConductorDrive, FrameSettings, MAIN_OUTPUT, TrackGraphs, codes};

use crate::l2_common::{
    ImageProbe, Lift, Probe, Rig, STEP_120, ServiceScript, TestStage, config, idle_service,
    image_graph, locked, main_service, spec, step_graph, wait_for, within,
};

/// The tracks added past the room of the start: name, and the address of its setting.
const MORE: [(&str, &str); 5] = [
    ("more0", "trial.track.weight@more0"),
    ("more1", "trial.track.weight@more1"),
    ("more2", "trial.track.weight@more2"),
    ("more3", "trial.track.weight@more3"),
    ("more4", "trial.track.weight@more4"),
];

#[test]
fn tracks_added_past_the_initial_room_are_reserved() {
    within(|| {
        let settings = FrameSettings {
            tracks_initial: 2,
            ..FrameSettings::default()
        };
        let mut rig = Rig::new(2, &settings);
        let main_probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.main", Rate::whole(120), false, &main_probe, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let stage = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        rig.settle(start);
        // The main service lot and an image in flight while five tracks are added.
        script.hold.store(true, Ordering::Release);
        images.hold.store(true, Ordering::Release);
        let _service = Lift::new(&script.hold, false);
        let _image = Lift::new(&images.hold, false);
        rig.ask_service(main);
        rig.cycle(Nanos(start.0 + STEP_120));
        assert!(rig.conductor.in_flight_of(main));
        assert!(
            rig.conductor.image_input(stage).is_none(),
            "the image is in flight"
        );
        let probes: Vec<Arc<Probe>> = MORE.iter().map(|_| Arc::new(Probe::default())).collect();
        let mut tracks = Vec::new();
        for ((name, _), probe) in MORE.iter().zip(&probes) {
            let service = idle_service(&rig.scheduler);
            let track = rig.add_track(
                &format!("l2.{name}"),
                Rate::whole(120),
                false,
                probe,
                service,
            );
            let _ = locked(&script.settings).track_born(track, name);
            tracks.push(track);
        }
        script.hold.store(false, Ordering::Release);
        images.hold.store(false, Ordering::Release);
        rig.settle(Nanos(start.0 + STEP_120));
        // Every container sized for every track and stage, from the one rule.
        let owners = rig.conductor.tracks().capacity() + 1;
        let image_slots = rig.conductor.tracks().capacity() * settings.pipeline_slots;
        let Some(load) = rig.conductor.main_service_load() else {
            panic!("the main service load is home");
        };
        assert!(
            load.returned.capacity() >= owners,
            "{} < {owners}",
            load.returned.capacity()
        );
        assert!(load.first_unplanned.capacity() >= owners);
        assert!(load.route.capacity() >= owners);
        assert!(
            rig.conductor
                .image_input(stage)
                .is_some_and(|input| input.taken.capacity() >= image_slots)
        );
        // A version for each new track, all applied at once, all given back by one lot: no
        // buffer refused, nothing allocated on the conductor.
        for (_, address) in MORE {
            script.write(address, 7);
        }
        let mut step = 1;
        let allocations = allocation_counter::measure(|| {
            for _ in 0..MORE.len() {
                rig.ask_service(main);
                rig.settle(Nanos(start.0 + step * STEP_120));
            }
            for _ in 0..3 {
                step += 1;
                rig.settle(Nanos(start.0 + step * STEP_120));
            }
            rig.ask_service(main);
            rig.settle(Nanos(start.0 + step * STEP_120));
        });
        assert_eq!(
            allocations.count_total, 0,
            "nothing allocated on the conductor"
        );
        assert_eq!(script.route_refused.load(Ordering::Acquire), 0);
        assert_eq!(script.route_leftovers.load(Ordering::Acquire), 0);
        for (track, probe) in tracks.iter().zip(&probes) {
            assert_eq!(
                locked(&probe.applied).len(),
                1,
                "{track:?} applied its version"
            );
        }
        assert_eq!(script.given_back.load(Ordering::Acquire), 5);
        assert_eq!(rig.conductor.port_lost(), 0);
    });
}

#[test]
fn failed_add_track_gives_back_its_slots() {
    within(|| {
        // Room for three graphs: a track takes two, the second track's graph of service
        // finds none.
        let mut config = config(2, None);
        config.graph.graphs_initial = 3;
        config.graph.graphs_limit = 3;
        let mut rig = Rig::with(&config, &FrameSettings::default(), ConductorDrive::Owned);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let _first = rig.add_track("l2.first", Rate::whole(120), false, &probe, service);
        let graphs = TrackGraphs {
            step: step_graph(&rig.scheduler, &probe),
            service: idle_service(&rig.scheduler),
            more: Vec::new(),
        };
        let spec = spec("l2.refused", Rate::whole(120), StepMode::Fixed, false);
        let refused =
            rig.conductor
                .add_track(&rig.scheduler, spec, crate::l2_common::world(), graphs);
        assert!(refused.is_err_and(|error| error.code == codes::SCHEDULER_REFUSED));
        assert_eq!(rig.conductor.tracks().len(), 1, "the track is gone");
        // The slot its graph of steps took is the scheduler's again.
        let slot = rig.scheduler.reserve_graph_slot();
        assert!(
            slot.is_ok(),
            "the slot of the graph of steps was given back"
        );
        if let Ok(slot) = slot {
            assert!(rig.scheduler.release_graph_slot(slot).is_ok());
        }
    });
}

#[test]
fn lockstep_track_added_before_its_stage_follows_it() {
    within(|| {
        let settings = FrameSettings {
            clock_mode: ClockMode::Lockstep,
            max_pending_ticks: Some(1),
            ..FrameSettings::default()
        };
        let mut rig = Rig::new(2, &settings);
        let probe = Arc::new(Probe::default());
        let images = Arc::new(ImageProbe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.before", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, start));
        // Two steps of 120 per image of 60, from the first image: the stage added after the
        // track set them, and the slots hold them.
        let limit = rig
            .conductor
            .tracks()
            .get(track)
            .map(|track| track.clock.limits().max_pending_ticks);
        assert_eq!(limit, Some(2));
        let started = Instant::now();
        while locked(&images.images).len() < 20 {
            rig.cycle(start);
            std::thread::yield_now();
            assert!(started.elapsed() < Duration::from_secs(60));
        }
        wait_for("the lots back", || {
            rig.conductor.lots_back() >= rig.conductor.in_flight()
        });
        let seen = locked(&images.images).clone();
        assert!(seen.iter().all(|image| image.ticks == 2), "{seen:?}");
    });
}
