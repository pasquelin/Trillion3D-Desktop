//! An external clock: a test source beats at 24000/1001, the steps follow its beats; it falls
//! silent, the track falls back to real time and says so; it beats again, the track follows
//! it again.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::Arc;
use std::time::Instant;

use t3dd_base::{MonotonicClock, Nanos, Rate, TimecodeFormat};
use t3dd_collections::SpscRing;
use t3dd_frame::clock::ClockMode;
use t3dd_frame::clock_source::{ClockSourceKind, ExternalClockSource, ExternalTick, StopToken};
use t3dd_frame::conductor::{FrameSettings, MAIN_OUTPUT, WakeHandle};

use crate::l2_common::{
    INNER_LIMIT, ImageProbe, Probe, Rig, STEP_120, TestStage, idle_service, image_graph, wait_for,
    within,
};

/// The film's rate.
const FILM: Rate = Rate::new_const(24_000, 1_001);

/// A source of the tests: it beats every `period` of real time while `beating`, numbering its
/// images, until it has given `limit` beats (a test raises it to let beats go one by one).
struct TestSource {
    clock: MonotonicClock,
    beating: Arc<AtomicBool>,
    given: Arc<AtomicU64>,
    limit: Arc<AtomicU64>,
    /// The real time between two beats.
    period: Duration,
}

impl ExternalClockSource for TestSource {
    fn kind(&self) -> ClockSourceKind {
        ClockSourceKind::Test
    }

    fn cadence(&self) -> Rate {
        FILM
    }

    fn timecode_format(&self) -> Option<TimecodeFormat> {
        None
    }

    fn run(&mut self, out: &mut SpscRing<ExternalTick>, wake: &WakeHandle, stop: &StopToken<'_>) {
        let mut image = 0_u64;
        while !stop.should_stop() {
            std::thread::sleep(self.period);
            if !self.beating.load(Ordering::Acquire) || image >= self.limit.load(Ordering::Acquire)
            {
                continue;
            }
            let tick = ExternalTick {
                at: self.clock.now(),
                image: Some(image),
                timecode: None,
                wall: None,
                display_at: None,
            };
            if out.push(tick).is_ok() {
                image += 1;
                self.given.store(image, Ordering::Release);
                wake.wake();
            }
        }
    }
}

/// The settings of a loop driven by a source. The source of the tests beats far faster in
/// real time than its cadence says: a lot may cover many beats, and no lag is dropped.
fn external() -> FrameSettings {
    FrameSettings {
        clock_mode: ClockMode::External,
        max_ticks_per_job: Some(64),
        max_backlog_ticks: Some(4_096),
        ..FrameSettings::default()
    }
}

/// Cycles at real time until `done`, a millisecond apart.
fn cycle_until(rig: &mut Rig, mut done: impl FnMut(&Rig) -> bool) {
    let started = Instant::now();
    while !done(rig) {
        let now = rig.scheduler.clock().now();
        rig.settle(now);
        std::thread::sleep(Duration::from_micros(300));
        assert!(started.elapsed() < INNER_LIMIT, "the condition never came");
    }
}

#[test]
fn external_clock_drives_steps() {
    within(|| {
        let mut rig = Rig::new(2, &external());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.film", FILM, false, &probe, service);
        let beating = Arc::new(AtomicBool::new(true));
        let given = Arc::new(AtomicU64::new(0));
        let source = TestSource {
            clock: rig.scheduler.clock(),
            beating: Arc::clone(&beating),
            given: Arc::clone(&given),
            limit: Arc::new(AtomicU64::new(48)),
            period: Duration::from_millis(1),
        };
        if let Err(error) = rig
            .conductor
            .set_clock_source(&rig.scheduler, Box::new(source))
        {
            panic!("{error}");
        }
        // One step per beat: the track's rate is the source's.
        cycle_until(&mut rig, |rig| {
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.beats >= 48)
        });
        rig.settle(rig.scheduler.clock().now());
        assert_eq!(probe.steps_of(track), (0..48).collect::<Vec<_>>());
        let state = rig.conductor.clock_source();
        assert!(state.is_some_and(|state| !state.lost
            && state.kind == ClockSourceKind::Test
            && state.cadence == FILM));
        assert_eq!(given.load(Ordering::Acquire), 48);
        assert!(
            rig.conductor
                .tracks()
                .get(track)
                .is_some_and(|track| track.clock.dropped().events == 0)
        );
        beating.store(false, Ordering::Release);
    });
}

#[test]
fn clock_source_loss_falls_back_visibly() {
    within(|| {
        let mut rig = Rig::new(2, &external());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.film", FILM, false, &probe, service);
        let beating = Arc::new(AtomicBool::new(true));
        let given = Arc::new(AtomicU64::new(0));
        let source = TestSource {
            clock: rig.scheduler.clock(),
            beating: Arc::clone(&beating),
            given: Arc::clone(&given),
            limit: Arc::new(AtomicU64::new(u64::MAX)),
            period: Duration::from_millis(1),
        };
        if let Err(error) = rig
            .conductor
            .set_clock_source(&rig.scheduler, Box::new(source))
        {
            panic!("{error}");
        }
        let mode = |rig: &Rig| {
            rig.conductor
                .tracks()
                .get(track)
                .map(|track| track.clock.mode())
        };
        cycle_until(&mut rig, |rig| {
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.beats >= 10)
        });
        assert_eq!(mode(&rig), Some(ClockMode::External));
        // Silent for more than four periods of the source: lost, the track runs in real time.
        beating.store(false, Ordering::Release);
        cycle_until(&mut rig, |rig| {
            rig.conductor.clock_source().is_some_and(|state| state.lost)
        });
        assert_eq!(mode(&rig), Some(ClockMode::Realtime));
        assert!(
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.losses == 1)
        );
        let before = probe.steps_of(track).len();
        let resumed_at = Instant::now();
        cycle_until(&mut rig, |_| {
            resumed_at.elapsed() > Duration::from_millis(300)
        });
        assert!(
            probe.steps_of(track).len() > before + 3,
            "the steps go on in real time"
        );
        // The source beats again: the track follows it again.
        beating.store(true, Ordering::Release);
        cycle_until(&mut rig, |rig| {
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.restorations == 1)
        });
        assert_eq!(mode(&rig), Some(ClockMode::External));
        let played = probe.steps_of(track);
        assert_eq!(
            played,
            (0..played.len() as u64).collect::<Vec<_>>(),
            "no step lost nor doubled"
        );
        beating.store(false, Ordering::Release);
    });
}

#[test]
fn clock_source_loss_counts_from_its_pose() {
    within(|| {
        let mut rig = Rig::new(2, &external());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let _track = rig.add_track("l2.film", FILM, false, &probe, service);
        rig.settle(rig.scheduler.clock().now());
        // More than four periods of the source since the last cycle when it is posed.
        let clock = rig.scheduler.clock();
        let last = rig.conductor.time();
        wait_for("300 ms since the last cycle", || {
            clock.now().saturating_since(last).0 > 300_000_000
        });
        let beating = Arc::new(AtomicBool::new(true));
        let source = TestSource {
            clock,
            beating: Arc::clone(&beating),
            given: Arc::new(AtomicU64::new(0)),
            limit: Arc::new(AtomicU64::new(u64::MAX)),
            period: Duration::from_millis(1),
        };
        if let Err(error) = rig
            .conductor
            .set_clock_source(&rig.scheduler, Box::new(source))
        {
            panic!("{error}");
        }
        rig.settle(clock.now());
        cycle_until(&mut rig, |rig| {
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.beats >= 3)
        });
        // Never lost: its delay counts from its pose.
        assert!(
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.losses == 0 && !state.lost)
        );
        beating.store(false, Ordering::Release);
    });
}

#[test]
fn external_beats_pace_the_images() {
    within(|| {
        // A long delay of loss: the source is silent between two beats as long as the test
        // takes to see an image back, however loaded the machine.
        let settings = FrameSettings {
            external_timeout_periods: 1_000,
            ..external()
        };
        let mut rig = Rig::new(2, &settings);
        let probe = Arc::new(Probe::default());
        let images = Arc::new(ImageProbe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.film", FILM, false, &probe, service);
        // The stage's own schedule is an image a second: its images come from the beats.
        let start = rig.conductor.time();
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 1, start));
        let beating = Arc::new(AtomicBool::new(true));
        let limit = Arc::new(AtomicU64::new(0));
        let source = TestSource {
            clock: rig.scheduler.clock(),
            beating: Arc::clone(&beating),
            given: Arc::new(AtomicU64::new(0)),
            limit: Arc::clone(&limit),
            period: Duration::from_millis(1),
        };
        if let Err(error) = rig
            .conductor
            .set_clock_source(&rig.scheduler, Box::new(source))
        {
            panic!("{error}");
        }
        // One beat at a time, each let go once the image of the one before came back: one
        // image a beat, whatever the load of the machine.
        for beat in 1..=48_u64 {
            limit.store(beat, Ordering::Release);
            cycle_until(&mut rig, |rig| {
                rig.conductor
                    .clock_source()
                    .is_some_and(|state| state.beats >= beat)
                    && images.images_count() as u64 >= beat
            });
        }
        rig.settle(rig.scheduler.clock().now());
        let made = images.images_count();
        assert_eq!(made, 48, "an image a beat");
        assert_eq!(probe.steps_of(track), (0..48).collect::<Vec<_>>());
        assert!(
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.losses == 0)
        );
        beating.store(false, Ordering::Release);
    });
}

#[test]
fn external_track_without_a_source_keeps_its_images() {
    within(|| {
        let mut rig = Rig::new(2, &external());
        let probe = Arc::new(Probe::default());
        let images = Arc::new(ImageProbe::default());
        let service = idle_service(&rig.scheduler);
        let _track = rig.add_track("l2.film", FILM, false, &probe, service);
        let start = rig.conductor.time();
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        // No source posed: the stage keeps its own schedule (amendment 9, point 18).
        for step in 0..10 {
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        assert!(
            images.images_count() >= 9,
            "{} images",
            images.images_count()
        );
    });
}

#[test]
fn track_added_during_a_loss_keeps_the_images() {
    within(|| {
        let mut rig = Rig::new(2, &external());
        let probe = Arc::new(Probe::default());
        let images = Arc::new(ImageProbe::default());
        let service = idle_service(&rig.scheduler);
        let _first = rig.add_track("l2.film", FILM, false, &probe, service);
        let start = rig.conductor.time();
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        let beating = Arc::new(AtomicBool::new(true));
        let source = TestSource {
            clock: rig.scheduler.clock(),
            beating: Arc::clone(&beating),
            given: Arc::new(AtomicU64::new(0)),
            limit: Arc::new(AtomicU64::new(u64::MAX)),
            period: Duration::from_millis(1),
        };
        if let Err(error) = rig
            .conductor
            .set_clock_source(&rig.scheduler, Box::new(source))
        {
            panic!("{error}");
        }
        cycle_until(&mut rig, |rig| {
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.beats >= 3)
        });
        beating.store(false, Ordering::Release);
        cycle_until(&mut rig, |rig| {
            rig.conductor.clock_source().is_some_and(|state| state.lost)
        });
        // Born during the loss: in real time like the others, and the stage keeps its own
        // schedule (amendment 9, point 18).
        let service = idle_service(&rig.scheduler);
        let second = rig.add_track("l2.late", FILM, false, &probe, service);
        let mode = |rig: &Rig| {
            rig.conductor
                .tracks()
                .get(second)
                .map(|track| track.clock.mode())
        };
        assert_eq!(mode(&rig), Some(ClockMode::Realtime));
        let made = images.images_count();
        cycle_until(&mut rig, |_| images.images_count() >= made + 5);
        // The source beats again: the late track follows it too.
        beating.store(true, Ordering::Release);
        cycle_until(&mut rig, |rig| {
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.restorations == 1)
        });
        assert_eq!(mode(&rig), Some(ClockMode::External));
        beating.store(false, Ordering::Release);
    });
}
