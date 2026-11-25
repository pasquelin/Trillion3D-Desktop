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
    ConductorDrive, ConductorStatus, ConductorWaiter, FrameSettings, HelperSleepWaiter, LotChoice,
    MAIN_OUTPUT, ParkWaiter, TrackHook,
};
use t3dd_frame::ring::FrameRing;
use t3dd_tasks::{GraphSlot, Scheduler};

use crate::l2_common::{
    Holding, ImageProbe, LotSeen, MS, Probe, Rig, STEP_120, ServiceScript, TestStage, config,
    idle_service, image_graph, locked, main_service, spec, within, within_alone,
};

/// The bound of a loop of these tests: long past what each needs.
const BOUND: Duration = Duration::from_secs(10);

/// How late a lot of steps may start past its step in these tests: the precision of a park
/// here, of the timer of 15.6 ms under Windows.
#[cfg(not(windows))]
const LATE: Duration = Duration::from_millis(6);
#[cfg(windows)]
const LATE: Duration = Duration::from_millis(30);

/// The lots of `track`, after its first `skip`, that started more than `LATE` past the
/// instant their first step was due, and how many lots were looked at: `origin` pairs an
/// instant of real time with the engine's clock.
fn late_lots(
    rig: &Rig,
    probe: &Probe,
    track: TrackId,
    origin: (Instant, Nanos),
    skip: usize,
) -> Result<(usize, usize), String> {
    let Some(sim) = rig.conductor.tracks().get(track) else {
        panic!("the track");
    };
    let dropped = sim.clock.dropped().events;
    if dropped > 0 {
        return Err(format!("time dropped {dropped} times"));
    }
    let lots = locked(&probe.lots);
    let mine: Vec<Duration> = lots
        .iter()
        .filter(|lot| lot.track == track)
        .skip(skip)
        .map(|lot| {
            let due = sim.clock.due_at(t3dd_base::TickIndex(lot.first));
            let due = origin.0 + Duration::from_nanos(due.0.saturating_sub(origin.1.0));
            lot.start.saturating_duration_since(due)
        })
        .collect();
    Ok((mine.iter().filter(|late| **late > LATE).count(), mine.len()))
}

/// Whether at most one lot in ten of `track` started late: the steps keep their time, a
/// hitch of the machine aside; otherwise what was seen.
fn steps_on_time(
    rig: &Rig,
    probe: &Probe,
    track: TrackId,
    origin: (Instant, Nanos),
) -> Result<(), String> {
    let (late, seen) = late_lots(rig, probe, track, origin, 3)?;
    assert!(seen >= 10, "{seen} lots");
    if late * 10 <= seen {
        Ok(())
    } else {
        Err(format!("{late} lots of {seen} more than {LATE:?} late"))
    }
}

/// The tries of a test of real time. Why: it runs alone among the tests of this program
/// (`within_alone`), but the machine runs others beside it (other test programs, builds), and
/// their load may make a lot start late now and then, for no fault of the conductor. What
/// tells a real defect: it fails every try, as the code before each fix did (a lot late at
/// each image, or a track blocked); the last error is said.
const TRIES: usize = 3;

/// Runs `attempt` up to `TRIES` times, until one passes; the test runs alone
/// (`within_alone`).
fn in_real_time(mut attempt: impl FnMut() -> Result<(), String>) {
    let mut last = Ok(());
    for _ in 0..TRIES {
        last = attempt();
        if last.is_ok() {
            return;
        }
    }
    if let Err(error) = last {
        panic!("{error}");
    }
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
            counting.count_of(track) >= 30 && seen.images_count() >= 30
        });
        assert!(probe.count_of(track) >= 30, "the steps went on");
        assert!(images.images_count() >= 30, "the images went on");
    });
}

#[test]
#[ignore = "real-time timing, run at rest by the step frame-realtime of tools/check.sh"]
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
        let (steps, made) = (probe.count_of(track), images.images_count());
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
        rig.run_until(BOUND, move || seen.images_count() >= 30);
        assert!(
            images.images_count() >= 30,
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
#[ignore = "real-time timing, run at rest by the step frame-realtime of tools/check.sh"]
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
fn waits_per_image(tracks: u16) -> Result<f64, String> {
    let mut rig = Rig::new(4, &FrameSettings::default());
    let origin = (Instant::now(), rig.scheduler.clock().now());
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
    // The steps keep their time all along.
    steps_on_time(&rig, &probe, TrackId::from_raw(0), origin)?;
    Ok(rig.conductor.status().waits as f64 / made as f64)
}

/// While the loop waits for an image, a lot of steps that comes back, not due before its
/// deadline, wakes nothing: the waits do not grow with the lots of steps (`frame.md`
/// amendment 9, point 17).
#[test]
#[ignore = "real-time timing, run at rest by the step frame-realtime of tools/check.sh"]
fn step_lots_do_not_wake_a_conductor_waiting_for_an_image() {
    within_alone(|| {
        in_real_time(|| {
            let one = waits_per_image(1)?;
            let eight = waits_per_image(8)?;
            if eight <= one + 0.5 {
                Ok(())
            } else {
                Err(format!(
                    "{eight:.2} waits an image with eight tracks, {one:.2} with one"
                ))
            }
        });
    });
}

/// The stages of a try of `long_images_try`, under a track at 120 Hz.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stages {
    /// One stage at 144 Hz, its images 30 ms long, with `frame.pipeline.slots` asked.
    One(usize),
    /// The master at 144 Hz, its images 30 ms long; a second at 60 Hz, quick.
    MasterLong,
    /// The master at 144 Hz, quick; a second at 60 Hz, its images 30 ms long. On a loaded
    /// machine the master's images come back late: the master then leaves its newest slot
    /// rather than let the track want one (amendment 9, point 30; without that rule, a load of
    /// 70 to 100 blocked the track at every try).
    SecondLong,
    /// A stage at 144 Hz, quick, declared first; the master at 144 Hz, its images 30 ms long,
    /// declared second: it still reads first in the ring (amendment 9, point 29).
    MasterDeclaredSecond,
}

/// An image longer than the period of its stage never delays the steps: the loop sleeps at
/// most to the next pass of the stage, the ring keeps a free slot in reserve, and a stage
/// beyond the first skips steps rather than hold the track (`frame.md` amendment 9, points
/// 23, 27, 28, 29 and 30; DEC-069). One stage with the slots of the defaults, then with eight; two
/// stages, the master long, then the second long, then the master long and declared second.
///
/// Each runs in up to three tries (`TRIES`): the other tests of the program, beside it,
/// load the cores and may make a lot start late now and then; a defect of the conductor
/// fails every try (the code before the fix was late at every image, or blocked).
#[test]
#[ignore = "real-time timing, run at rest by the step frame-realtime of tools/check.sh"]
fn images_longer_than_their_period_never_delay_the_steps() {
    within_alone(|| {
        in_real_time(|| long_images_try(Stages::One(3)));
        in_real_time(|| long_images_try(Stages::One(8)));
        in_real_time(|| long_images_try(Stages::MasterLong));
        in_real_time(|| long_images_try(Stages::SecondLong));
        in_real_time(|| long_images_try(Stages::MasterDeclaredSecond));
    });
}

/// One try of `stages` under a track at 120 Hz: never blocked for want of a slot, the steps
/// at their time, the master never skipping a step, a single stage never skipping either.
fn long_images_try(stages: Stages) -> Result<(), String> {
    // Room for the steps published while an image is long: no back-pressure holds them.
    let defaults = FrameSettings::default();
    let asked = match stages {
        Stages::One(slots) => slots,
        Stages::MasterLong | Stages::SecondLong | Stages::MasterDeclaredSecond => {
            defaults.pipeline_slots
        }
    };
    let settings = FrameSettings {
        max_pending_ticks: Some(64),
        max_backlog_ticks: Some(256),
        pipeline_slots: asked,
        ..defaults
    };
    let mut rig = Rig::new(4, &settings);
    let probe = Arc::new(Probe::default());
    let service = idle_service(&rig.scheduler);
    let track = rig.add_track("l2.on_time", Rate::whole(120), false, &probe, service);
    let origin = (Instant::now(), rig.scheduler.clock().now());
    let start = rig.conductor.time();
    let long = Arc::new(ImageProbe::default());
    long.spin_ns.store(30 * MS, Ordering::Release);
    let quick = Arc::new(ImageProbe::default());
    let (first, second) = match stages {
        Stages::One(_) => (&long, None),
        Stages::MasterLong | Stages::MasterDeclaredSecond => (&long, Some(&quick)),
        Stages::SecondLong => (&quick, Some(&long)),
    };
    let declared_first = (stages == Stages::MasterDeclaredSecond).then(|| {
        let graph = rig.install(image_graph(&rig.scheduler, &quick));
        rig.add_stage(
            crate::l2_common::settings::key("wall"),
            TestStage::new(graph, 144, start),
        )
    });
    let graph = rig.install(image_graph(&rig.scheduler, first));
    let master = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 144, start));
    if declared_first.is_some() {
        assert_eq!(
            rig.conductor.phase_master().map(|(master, _)| master),
            Some(master),
            "the master, declared second"
        );
    }
    let wall = declared_first.or_else(|| {
        second.map(|images| {
            let graph = rig.install(image_graph(&rig.scheduler, images));
            rig.add_stage(
                crate::l2_common::settings::key("wall"),
                TestStage::new(graph, 60, start),
            )
        })
    });
    // One step an image of 144 Hz: 1 + 1 + the stages, or what was asked when more.
    let effective = (2 + rig.conductor.stage_count()).max(asked);
    assert_eq!(
        rig.conductor.pipeline_slots(track),
        Some((asked, effective))
    );
    let counting = Arc::clone(&probe);
    rig.run_until(BOUND, move || counting.count_of(track) >= 40);
    assert!(probe.count_of(track) >= 40);
    // Never blocked for want of a slot; the master never skips a step.
    let blocked = rig.conductor.status().slot_blocked;
    if blocked > 0 {
        return Err(format!(
            "{stages:?}: blocked {blocked} times for want of a slot"
        ));
    }
    assert_eq!(
        rig.conductor.steps_skipped(master),
        Some(0),
        "the master skips nothing"
    );
    if stages == Stages::SecondLong {
        // The second stage, long, skipped steps rather than hold the track; counted.
        let skipped = wall.and_then(|wall| rig.conductor.steps_skipped(wall));
        assert!(
            skipped.is_some_and(|skipped| skipped > 0),
            "{skipped:?} steps skipped"
        );
    }
    steps_on_time(&rig, &probe, track, origin).map_err(|late| format!("{stages:?}: {late}"))
}

/// A stage that must show every step never skips one: its slots are never taken back, and it
/// holds the track by two back-pressures, counted apart (`frame.md` amendment 9, points 28
/// and 30): `max_pending_ticks` (`pending_blocked`), shown here with slots to spare and few
/// steps pending allowed, and the want of a slot (`slot_blocked`). With the defaults, the
/// master's image leaves the lot its newest slot when the track has none (point 30): the
/// track runs on, and the recording still shows every step.
#[test]
#[ignore = "real-time timing, run at rest by the step frame-realtime of tools/check.sh"]
fn a_stage_of_every_step_skips_nothing() {
    within_alone(|| {
        let defaults = FrameSettings::default();
        // With the defaults, `max_pending_ticks` (16 steps at 120 Hz) never fills: the
        // recording takes its steps sooner.
        let status = every_step_try(&defaults);
        assert_eq!(status.pending_blocked, 0, "{status:?}");
        let settings = FrameSettings {
            max_pending_ticks: Some(4),
            pipeline_slots: 16,
            ..defaults
        };
        let status = every_step_try(&settings);
        assert_eq!(status.slot_blocked, 0, "{status:?}");
        assert!(status.pending_blocked > 0, "{status:?}");
    });
}

/// A track at 120 Hz under a quick master at 144 Hz and a recording at 60 Hz whose images
/// last 30 ms, with `settings`: the track goes on, the recording skips nothing and shows every
/// step played, never more steps wait than the limit in force on the track's clock; gives what
/// held the track.
fn every_step_try(settings: &FrameSettings) -> ConductorStatus {
    let mut rig = Rig::new(4, settings);
    let probe = Arc::new(Probe::default());
    let service = idle_service(&rig.scheduler);
    let track = rig.add_track("l2.recorded", Rate::whole(120), false, &probe, service);
    let start = rig.conductor.time();
    let quick = Arc::new(ImageProbe::default());
    let graph = rig.install(image_graph(&rig.scheduler, &quick));
    rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 144, start));
    let long = Arc::new(ImageProbe::default());
    long.spin_ns.store(30 * MS, Ordering::Release);
    let graph = rig.install(image_graph(&rig.scheduler, &long));
    let mut recording = TestStage::new(graph, 60, start);
    recording.every_step = true;
    let recorder = rig.add_stage(crate::l2_common::settings::key("recording"), recording);
    let counting = Arc::clone(&probe);
    rig.run_until(BOUND, move || counting.count_of(track) >= 40);
    assert!(probe.count_of(track) >= 40, "the track goes on");
    assert_eq!(
        rig.conductor.steps_skipped(recorder),
        Some(0),
        "nothing skipped"
    );
    let status = rig.conductor.status();
    let limit = rig
        .conductor
        .tracks()
        .get(track)
        .map(|track| track.clock.limits().max_pending_ticks);
    let Some(limit) = limit else {
        panic!("the track");
    };
    if let Some(asked) = settings.max_pending_ticks {
        assert_eq!(limit, asked, "the limit asked is the one in force");
    }
    let pending = rig.conductor.ring(track).map(FrameRing::pending_ticks);
    assert!(
        pending.is_some_and(|pending| pending <= limit),
        "{pending:?}"
    );
    // Paused, the track publishes nothing more: the recording shows every step played.
    if let Some(track) = rig.conductor.tracks_mut().get_mut(track) {
        let _ = track.pause();
    }
    let played = probe.count_of(track) as u64;
    let shown = |images: &ImageProbe| -> u64 {
        locked(&images.images)
            .iter()
            .map(|image| u64::from(image.ticks()))
            .sum()
    };
    crate::l2_common::wait_for("every step recorded", || {
        rig.cycle(rig.scheduler.clock().now());
        shown(&long) >= played
    });
    assert_eq!(shown(&long), played, "every step, once");
    status
}

/// The master's list of returns is gathered when its image comes back (`frame.md` amendment 9,
/// point 32): a master whose images last longer than its period leaves again as soon as it is
/// back, before the lots of the cycle, and is never home when the lot of service leaves. Its
/// returns still go back, and the service is never held back by them: twenty versions in a
/// row, one a lot of service, are all published.
#[test]
fn the_returns_of_a_long_master_go_back() {
    within_alone(|| {
        let mut rig = Rig::new(4, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let script = Arc::new(crate::l2_common::ServiceScript::new(rig.scheduler.clock()));
        let service = crate::l2_common::main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.main", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        images.spin_ns.store(30 * MS, Ordering::Release);
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let stage = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 144, start));
        let copies = locked(&script.settings).output_born("main");
        if let Some(input) = rig.conductor.image_input(stage) {
            input.copies = copies;
        }
        for value in 0..20 {
            script.write("trial.output.rate", 40 + value);
        }
        // Lots of service in a row, each asking for the next, each publishing one version.
        script.ask_again.store(true, Ordering::Release);
        rig.ask_service(main);
        let versions = Arc::clone(&script);
        rig.run_until(BOUND, move || locked(&versions.versions).len() >= 20);
        assert_eq!(
            locked(&script.versions).len(),
            20,
            "every version published"
        );
        assert!(images.images_count() >= 2);
    });
}
