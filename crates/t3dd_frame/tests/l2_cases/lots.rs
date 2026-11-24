//! The lots of the conductor: two tracks at once, the back-pressure of a stalled output, a lot
//! refused and retried, the lockstep cycle, and the probe of the scheduler that never runs on
//! the conductor.

use core::sync::atomic::Ordering;
use core::time::Duration;
use std::sync::Arc;
use std::time::Instant;

use t3dd_base::{Nanos, Rate};
use t3dd_frame::clock::ClockMode;
use t3dd_frame::conductor::{ConductorDrive, FrameSettings, LockstepPhase, MAIN_OUTPUT};
use t3dd_tasks::{
    AttachedRole, Band, Count, Counter, TaskContext, TaskKind, TaskPayload, TaskTraits, ThreadKind,
};

use crate::l2_common::{
    ImageProbe, MS, Probe, Rig, STEP_120, TestStage, config, idle_service, image_graph, locked,
    overlap, within,
};

#[test]
fn tracks_run_concurrently() {
    within(|| {
        let mut rig = Rig::new(4, &FrameSettings::default());
        let first = Arc::new(Probe::default());
        let second = Arc::new(Probe::default());
        // Each step turns for two milliseconds: two lots launched at once overlap.
        first.spin_ns.store(2 * MS, Ordering::Release);
        second.spin_ns.store(2 * MS, Ordering::Release);
        let service = idle_service(&rig.scheduler);
        let a = rig.add_track("l2.first", Rate::whole(120), false, &first, service);
        let service = idle_service(&rig.scheduler);
        let b = rig.add_track("l2.second", Rate::whole(120), false, &second, service);
        let start = rig.conductor.time();
        for step in 0..20 {
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        let lots_a = locked(&first.lots).clone();
        let lots_b = locked(&second.lots).clone();
        assert_eq!(first.steps_of(a), (0..20).collect::<Vec<_>>());
        assert_eq!(second.steps_of(b), (0..20).collect::<Vec<_>>());
        let overlapped = lots_a.iter().any(|lot_a| {
            lots_b
                .iter()
                .any(|lot_b| overlap(lot_a, lot_b) && lot_a.thread != lot_b.thread)
        });
        assert!(overlapped, "the lots of two tracks never ran at once");
    });
}

#[test]
fn output_stall_bounded() {
    within(|| {
        // Four steps pending at most, eight of lag before time is dropped: a stall of five
        // steps is caught up, one of twenty drops time.
        let settings = FrameSettings {
            max_backlog_ticks: Some(8),
            max_pending_ticks: Some(4),
            ..FrameSettings::default()
        };
        let mut rig = Rig::new(2, &settings);
        let probe = Arc::new(Probe::default());
        let images = Arc::new(ImageProbe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.stall", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let stage = TestStage::new(graph, 120, start);
        let stalled = Arc::clone(&stage.stalled);
        if let Err(error) =
            rig.conductor
                .add_output_stage(&rig.scheduler, MAIN_OUTPUT, Box::new(stage))
        {
            panic!("{error}");
        }
        let mut step = 0;
        let mut run = |rig: &mut Rig, count: u64| {
            for _ in 0..count {
                step += 1;
                rig.settle(Nanos(start.0 + step * STEP_120));
            }
        };
        run(&mut rig, 10);
        let dropped = |rig: &Rig| {
            rig.conductor
                .tracks()
                .get(track)
                .map_or(u64::MAX, |track| track.clock.dropped().events)
        };
        stalled.store(true, Ordering::Release);
        run(&mut rig, 5);
        stalled.store(false, Ordering::Release);
        run(&mut rig, 10);
        assert_eq!(dropped(&rig), 0, "a stall of five steps drops nothing");
        let played = probe.steps_of(track);
        assert_eq!(
            played,
            (0..played.len() as u64).collect::<Vec<_>>(),
            "no step lost"
        );
        let caught_up = played.len();
        stalled.store(true, Ordering::Release);
        run(&mut rig, 20);
        stalled.store(false, Ordering::Release);
        run(&mut rig, 10);
        assert!(dropped(&rig) >= 1, "a stall of twenty steps drops time");
        let played = probe.steps_of(track);
        assert!(played.len() > caught_up);
        assert_eq!(
            played,
            (0..played.len() as u64).collect::<Vec<_>>(),
            "no step played twice"
        );
        // No slot ever held more steps than its index was reserved for.
        assert!(locked(&images.images).iter().all(|seen| seen.ticks <= 4));
    });
}

/// A task that counts nothing: what fills the queues.
fn fill(_: &TaskContext<'_>, _: TaskPayload) {}

static FILL: TaskKind = TaskKind {
    name: "test.fill",
    run: fill,
};

#[test]
fn refused_run_is_retried() {
    within(|| {
        let mut config = config(1, None);
        config.global_queue_slots = Count::Set(4);
        config.local_queue_slots = 4;
        let mut rig = Rig::with(&config, &FrameSettings::default(), ConductorDrive::Owned);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.refused", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        rig.settle(start);
        // Every worker held, every queue of the bands of a frame full: the next lot is
        // refused.
        let release = Arc::new(core::sync::atomic::AtomicBool::new(false));
        for band in [Band::Frame, Band::Deferred] {
            let release = Arc::clone(&release);
            let held = rig.scheduler.spawn_boxed(
                band,
                TaskTraits::default(),
                Box::new(move |_| {
                    while !release.load(Ordering::Acquire) {
                        std::thread::yield_now();
                    }
                }),
            );
            assert!(held.is_ok());
        }
        std::thread::sleep(Duration::from_millis(20));
        while rig
            .scheduler
            .spawn_fixed(&FILL, TaskPayload::default(), Band::Frame)
            .is_ok()
        {}
        rig.cycle(Nanos(start.0 + STEP_120));
        let refused = rig
            .conductor
            .track_lots(track)
            .map_or(0, |(_, refused)| refused[0]);
        assert!(refused >= 1, "the lot was refused");
        assert_eq!(rig.conductor.status().run_refused[0], refused);
        assert!(!rig.conductor.in_flight_of(track), "the input came back");
        release.store(true, Ordering::Release);
        let started = Instant::now();
        while probe.steps_of(track).len() < 2 {
            rig.settle(Nanos(start.0 + STEP_120));
            assert!(
                started.elapsed() < Duration::from_secs(60),
                "the lot was never retried"
            );
            std::thread::yield_now();
        }
        assert_eq!(
            probe.steps_of(track),
            vec![0, 1],
            "no step lost nor played twice"
        );
    });
}

#[test]
fn lockstep_alternates_steps_and_images() {
    within(|| {
        let settings = FrameSettings {
            clock_mode: ClockMode::Lockstep,
            lockstep_substeps: Some(2),
            ..FrameSettings::default()
        };
        let mut rig = Rig::new(2, &settings);
        let probe = Arc::new(Probe::default());
        let images = Arc::new(ImageProbe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.lockstep", Rate::whole(120), false, &probe, service);
        // Without an output, the mode is refused.
        let refused = rig
            .conductor
            .cycle(&rig.scheduler, &mut rig.services, rig.conductor.time());
        assert!(refused.is_err());
        let start = rig.conductor.time();
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let stage = TestStage::new(graph, 60, start);
        if let Err(error) =
            rig.conductor
                .add_output_stage(&rig.scheduler, MAIN_OUTPUT, Box::new(stage))
        {
            panic!("{error}");
        }
        // Whatever the time, each image shows two steps, and the next steps wait for it.
        let started = Instant::now();
        // The cycle never rests: a lot is always in flight, steps or image.
        while locked(&images.images).len() < 50 {
            rig.cycle(start);
            std::thread::yield_now();
            assert!(started.elapsed() < Duration::from_secs(60));
        }
        let seen = locked(&images.images).clone();
        assert!(seen.iter().all(|image| image.ticks == 2), "{seen:?}");
        assert!(
            seen.windows(2)
                .all(|pair| pair[1].image == pair[0].image + 1),
            "no image skipped"
        );
        let played = probe.steps_of(track).len() as u64;
        assert!(played == 2 * seen.len() as u64 || played == 2 * seen.len() as u64 + 2);
        assert!(matches!(
            rig.conductor.lockstep_phase(),
            LockstepPhase::Steps | LockstepPhase::Image
        ));
    });
}

#[test]
fn conductor_never_runs_the_probe() {
    within(|| {
        let mut rig = Rig::with(
            &config(2, Some(1)),
            &FrameSettings::default(),
            ConductorDrive::Owned,
        );
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.probe", Rate::whole(120), false, &probe, service);
        let stop = rig.conductor.stop_handle();
        let stopper = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            stop.request();
        });
        if let Err(error) = rig.conductor.run(&rig.scheduler, &mut rig.services) {
            panic!("{error}");
        }
        assert!(stopper.join().is_ok());
        assert!(
            probe.steps_of(track).len() > 10,
            "the track played in real time"
        );
        let status = rig.scheduler.status();
        let probes = Counter::ALL
            .iter()
            .position(|counter| *counter == Counter::ProbesRun)
            .map_or(0, |at| status.counters[at]);
        assert!(probes > 0, "the probe ran, on the workers");
        // The conductor has no place of participant: it runs no task, the probe neither.
        let threads = rig.scheduler.thread_list();
        let conductor = threads
            .iter()
            .find(|record| record.kind == ThreadKind::Attached(AttachedRole::Conductor));
        assert!(conductor.is_some_and(|record| record.participant.is_none()));
    });
}

#[test]
fn close_takes_back_its_lots_and_unregisters_its_port() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.close", Rate::whole(120), false, &probe, service);
        let Some(slots) = rig.conductor.track_slots(track).cloned() else {
            panic!("the slots of the track");
        };
        let port = rig.conductor.port_id();
        // A lot in flight when the conductor closes: it waits for it.
        probe.hold.store(true, Ordering::Release);
        rig.cycle(rig.conductor.time());
        assert!(rig.conductor.in_flight_of(track));
        let holding = Arc::clone(&probe);
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            holding.hold.store(false, Ordering::Release);
        });
        let Rig {
            conductor,
            scheduler,
            mut services,
        } = rig;
        if let Err(error) = conductor.close(&scheduler, &mut services) {
            panic!("{error}");
        }
        assert!(releaser.join().is_ok());
        assert_eq!(
            probe.steps_of(track),
            vec![0],
            "the lot came back before the close"
        );
        // The port and the slots are the scheduler's again: unknown to it now.
        assert!(scheduler.unregister_port(port).is_err());
        assert!(scheduler.release_graph_slot(slots.step).is_err());
        assert!(scheduler.release_graph_slot(slots.service).is_err());
    });
}

/// The messages of the channel `frame` of the journal that hold a text.
struct Holding<'a> {
    text: &'a str,
    found: bool,
}

impl t3dd_journal::JournalSink for Holding<'_> {
    fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
        let mut message = String::new();
        if entry.write_message(&mut message).is_ok() && message.contains(self.text) {
            self.found = true;
        }
    }

    fn gap(&mut self, _: &t3dd_journal::JournalGap) {}
}

/// Whether the channel `frame` of the journal holds `text`, once the records written so far
/// are drained into its history.
fn in_journal(text: &str) -> bool {
    let filter = t3dd_journal::JournalFilter {
        channel: Some("frame"),
        ..t3dd_journal::JournalFilter::ALL
    };
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(10) {
        let _ = t3dd_journal::drain();
        let mut holding = Holding { text, found: false };
        let _ = t3dd_journal::read_after(0, &filter, &mut holding);
        if holding.found {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

#[test]
fn lockstep_raise_of_pending_ticks_is_journaled() {
    within(|| {
        let settings = FrameSettings {
            clock_mode: ClockMode::Lockstep,
            lockstep_substeps: Some(6),
            max_pending_ticks: Some(3),
            ..FrameSettings::default()
        };
        let mut rig = Rig::new(2, &settings);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.raised", Rate::whole(120), false, &probe, service);
        let limits = rig
            .conductor
            .tracks()
            .get(track)
            .map(|track| track.clock.limits().max_pending_ticks);
        assert_eq!(limits, Some(6), "raised to the steps of one image");
        assert!(in_journal("max_pending_ticks raised from 3 to 6"));
        // Without lockstep, nothing is raised.
        let plain = FrameSettings {
            max_pending_ticks: Some(3),
            ..FrameSettings::default()
        };
        assert_eq!(plain.lockstep_raise(Rate::whole(120), None), None);
    });
}
