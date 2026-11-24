//! What wakes the conductor's own loop (`frame.md` §3.5, amendment 9 points 1 to 3): an image
//! in flight whatever the mode of the tracks, a lot another track waits on, never a service
//! held back; and a lot that comes back just before a wait, for each way of waiting.

use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::sync::Arc;
use std::time::Instant;

use t3dd_base::{Nanos, Rate, TrackId};
use t3dd_frame::clock::StepMode;
use t3dd_frame::conductor::{
    ConductorDrive, ConductorWaiter, FrameSettings, HelperSleepWaiter, LotChoice, MAIN_OUTPUT,
    ParkWaiter, TrackHook,
};
use t3dd_tasks::{GraphSlot, Scheduler};

use crate::l2_common::{
    Holding, ImageProbe, LotSeen, MS, Probe, Rig, STEP_120, ServiceScript, TestStage, config,
    idle_service, image_graph, locked, main_service, spec, within,
};

/// The bound of a loop of these tests: long past what each needs.
const BOUND: Duration = Duration::from_secs(10);

/// The images a stage made.
fn images_of(probe: &ImageProbe) -> usize {
    locked(&probe.images).len()
}

#[test]
fn variable_step_track_with_a_stage_keeps_running() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let spec = spec("l2.variable", Rate::whole(120), StepMode::Variable, false);
        let track = rig.add_track_with(spec, &probe, service, Vec::new());
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        // One step per image of the phase master: each image that comes back wakes the
        // loop, and the step leaves with the next image.
        let (counting, seen) = (Arc::clone(&probe), Arc::clone(&images));
        rig.run_until(BOUND, move || {
            counting.count_of(track) >= 30 && images_of(&seen) >= 30
        });
        assert!(probe.count_of(track) >= 30, "the steps went on");
        assert!(images_of(&images) >= 30, "the images went on");
    });
}

#[test]
fn stage_faster_than_steps_keeps_its_rate() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.slow", Rate::whole(30), false, &probe, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        // A late image is still asked for: the images count periods, whatever the load.
        let mut stage = TestStage::new(graph, 240, start);
        stage.catch_up = true;
        rig.add_stage(MAIN_OUTPUT, stage);
        let counting = Arc::clone(&probe);
        rig.run_until(BOUND, move || counting.count_of(track) >= 10);
        // Eight images a step at those cadences: each image that comes back wakes the loop
        // in time for the next, not at the next step.
        let (steps, made) = (probe.count_of(track), images_of(&images));
        assert!(steps >= 10);
        assert!(made >= 4 * steps, "{made} images for {steps} steps");
    });
}

#[test]
fn paused_tracks_never_stop_a_redrawing_stage() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let _track = rig.add_track("l2.paused", Rate::whole(120), true, &probe, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let mut stage = TestStage::new(graph, 120, start);
        stage.redraw = true;
        rig.add_stage(MAIN_OUTPUT, stage);
        let seen = Arc::clone(&images);
        rig.run_until(BOUND, move || images_of(&seen) >= 30);
        assert!(
            images_of(&images) >= 30,
            "the stage redrew, every track paused"
        );
    });
}

/// A hook that answers « not yet » once, waiting on `wake_on`, then plays.
struct OnceNotYet {
    graph: GraphSlot,
    wake_on: TrackId,
    asked: u64,
}

impl TrackHook for OnceNotYet {
    fn next_lot(&mut self, _track: TrackId) -> LotChoice {
        self.asked += 1;
        if self.asked == 1 {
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
fn returned_lot_wakes_the_conductor_in_run() {
    within(|| {
        let mut rig = Rig::new(4, &FrameSettings::default());
        let waiting = Arc::new(Probe::default());
        let awaited = Arc::new(Probe::default());
        let pacing = Arc::new(Probe::default());
        // The awaited track's step turns 20 ms; its next step is a second later. A third
        // track gives the loop a deadline every 250 ms.
        awaited.spin_ns.store(20 * MS, Ordering::Release);
        let service = idle_service(&rig.scheduler);
        let a = rig.add_track("l2.waiting", Rate::whole(120), false, &waiting, service);
        let service = idle_service(&rig.scheduler);
        let b = rig.add_track("l2.awaited", Rate::whole(1), false, &awaited, service);
        let service = idle_service(&rig.scheduler);
        let _c = rig.add_track("l2.pacing", Rate::whole(4), false, &pacing, service);
        let Some(graph) = rig.conductor.track_slots(a).map(|slots| slots.step) else {
            panic!("the slots");
        };
        let hook = OnceNotYet {
            graph,
            wake_on: b,
            asked: 0,
        };
        if let Err(error) = rig.conductor.set_track_hook(a, Some(Box::new(hook))) {
            panic!("{error}");
        }
        let started = Instant::now();
        let counting = Arc::clone(&waiting);
        rig.run_until(BOUND, move || counting.count_of(a) >= 1);
        // The lot of the awaited track came back after 20 ms: it woke the loop, the hook was
        // asked again, and the waiting track played well before the deadline of 250 ms.
        let first: Option<LotSeen> = locked(&waiting.lots).first().copied();
        let Some(first) = first else {
            panic!("the waiting track never played");
        };
        let after = first.start.saturating_duration_since(started);
        assert!(
            after < Duration::from_millis(150),
            "played {after:?} after the start"
        );
    });
}

#[test]
fn held_service_sleeps_instead_of_spinning() {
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
        let Some(graph) = rig.conductor.track_slots(held).map(|slots| slots.step) else {
            panic!("the slots");
        };
        let hook = Holding {
            graph,
            wake_on: main,
            holding: Arc::new(AtomicBool::new(true)),
        };
        if let Err(error) = rig.conductor.set_track_hook(held, Some(Box::new(hook))) {
            panic!("{error}");
        }
        // Three versions for the held track: two fill its mailbox, the third waits on the
        // route; the third lot of service gives a deadline already past.
        for value in 1..=3 {
            script.write("trial.track.weight@held", value);
        }
        {
            let mut dues = locked(&script.dues);
            dues.push_back(None);
            dues.push_back(None);
            dues.push_back(Some(Nanos(1)));
        }
        let start = rig.conductor.time();
        for step in 1..=6 {
            rig.ask_service(main);
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        assert_eq!(locked(&script.lots).len(), 3);
        if let Some(lot) = rig.conductor.track_lot(main) {
            lot.wants_service = false;
        }
        // The service is due and held back: the loop sleeps to the steps of the main track,
        // it never spins on the deadline of the service.
        let cycles = rig.conductor.status().cycles;
        let before = main_probe.count_of(main);
        let counting = Arc::clone(&main_probe);
        rig.run_until(BOUND, move || counting.count_of(main) >= before + 20);
        let status = rig.conductor.status();
        assert!(main_probe.count_of(main) >= before + 20);
        let spent = status.cycles - cycles;
        assert!(spent < 200, "{spent} cycles for 20 steps");
        assert!(status.settings_held_back > 0);
        assert_eq!(locked(&script.lots).len(), 3, "held back all along");
    });
}

/// Closes a conductor whose lot is launched just before: the lot comes back about when the
/// close begins to wait for it, ten times over, for the waiter `waiter` makes.
fn close_with_a_lot_coming_back(waiter: fn(&Scheduler) -> Box<dyn ConductorWaiter>) {
    for round in 0..10 {
        let mut rig = Rig::with_waiter(
            &config(2, None),
            &FrameSettings::default(),
            ConductorDrive::Owned,
            waiter,
        );
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.closing", Rate::whole(120), false, &probe, service);
        rig.cycle(rig.conductor.time());
        let Rig {
            conductor,
            scheduler,
            mut services,
        } = rig;
        if let Err(error) = conductor.close(&scheduler, &mut services) {
            panic!("round {round}: {error}");
        }
        assert_eq!(probe.steps_of(track), vec![0], "round {round}");
    }
}

#[test]
fn close_takes_back_a_lot_back_before_its_wait() {
    within(|| {
        close_with_a_lot_coming_back(|scheduler| {
            Box::new(ParkWaiter::new(
                scheduler.clock(),
                t3dd_base::NanoDuration(0),
                16,
            ))
        });
        close_with_a_lot_coming_back(|scheduler| {
            match HelperSleepWaiter::new(scheduler, 2, FrameSettings::default().helper_slice(), 16)
            {
                Ok(waiter) => Box::new(waiter),
                Err(error) => panic!("{error}"),
            }
        });
        #[cfg(any(target_os = "linux", target_os = "android"))]
        close_with_a_lot_coming_back(|scheduler| {
            Box::new(t3dd_frame::conductor::FutexDeadlineWaiter::new(
                scheduler.clock(),
                16,
            ))
        });
    });
}

/// The waits of the loop per image, with `tracks` tracks at 120 steps a second whose lots
/// turn 300 µs each, and a stage at 240 images a second whose images turn 2 ms: the lots of
/// steps come back while an image is in flight.
fn waits_per_image(tracks: u16) -> f64 {
    let mut rig = Rig::new(2, &FrameSettings::default());
    let probe = Arc::new(Probe::default());
    probe.spin_ns.store(300_000, Ordering::Release);
    for rank in 0..tracks {
        let service = idle_service(&rig.scheduler);
        let _ = rig.add_track(
            &format!("l2.many{rank}"),
            Rate::whole(120),
            false,
            &probe,
            service,
        );
    }
    let start = rig.conductor.time();
    let images = Arc::new(ImageProbe::default());
    images.spin_ns.store(2 * MS, Ordering::Release);
    let graph = rig.install(image_graph(&rig.scheduler, &images));
    let mut stage = TestStage::new(graph, 240, start);
    stage.catch_up = true;
    rig.add_stage(MAIN_OUTPUT, stage);
    let seen = Arc::clone(&images);
    rig.run_until(BOUND, move || seen.images_count() >= 240);
    let made = images.images_count();
    assert!(made >= 240);
    rig.conductor.status().waits as f64 / made as f64
}

/// While the loop waits for an image, a lot of steps that comes back, not due before its
/// deadline, wakes nothing: the waits do not grow with the lots of steps (`frame.md`
/// amendment 9, point 17).
#[test]
fn step_lots_do_not_wake_a_conductor_waiting_for_an_image() {
    within(|| {
        let one = waits_per_image(1);
        let eight = waits_per_image(8);
        assert!(
            eight <= one * 1.5 + 0.25,
            "{eight:.2} waits an image with eight tracks, {one:.2} with one"
        );
    });
}
