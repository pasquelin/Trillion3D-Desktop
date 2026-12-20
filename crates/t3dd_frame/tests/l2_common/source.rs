//! The external clock source of the tests, which the tests of the conductor and of the sleep
//! share: it beats while told to, numbering its images; the settings of a loop it drives; and
//! the cycles of such a loop at real time.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::Arc;
use t3dd_base::test_support::TEST_WAIT_LIMIT;

use t3dd_base::{MonotonicClock, Rate, TimecodeFormat};
use t3dd_collections::SpscRing;
use t3dd_frame::clock::ClockMode;
use t3dd_frame::clock_source::{ClockSourceKind, ExternalClockSource, ExternalTick};
use t3dd_frame::conductor::{FrameSettings, TrackClockSettings, WakeHandle};
use t3dd_tasks::{DedicatedContext, TaskOwner};

use super::Rig;

/// The film's rate.
pub const FILM: Rate = Rate::new_const(24_000, 1_001);

/// A source of the tests: it beats every `period` of real time while `beating`, numbering its
/// images, until it has given `limit` beats (a test raises it to let beats go one by one).
pub struct TestSource {
    /// The clock its beats are dated by.
    pub clock: MonotonicClock,
    /// Whether it beats.
    pub beating: Arc<AtomicBool>,
    /// The beats it gave.
    pub given: Arc<AtomicU64>,
    /// The beats it gives at most.
    pub limit: Arc<AtomicU64>,
    /// The real time between two beats.
    pub period: Duration,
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

    fn run(
        &mut self,
        out: &mut SpscRing<ExternalTick>,
        wake: &WakeHandle,
        stop: &DedicatedContext,
    ) {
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

/// What a test holds of a source it posed: the switches it beats by, the beats it gave.
pub struct PosedSource {
    /// Whether it beats.
    pub beating: Arc<AtomicBool>,
    /// The beats it gave.
    pub given: Arc<AtomicU64>,
    /// The beats it gives at most.
    pub limit: Arc<AtomicU64>,
}

/// Poses on the conductor of `rig` a source of the tests, beating every `period` of real time
/// up to `limit` beats: what the test holds of it.
pub fn pose_source(rig: &mut Rig, period: Duration, limit: u64) -> PosedSource {
    pose_source_of(rig, None, period, limit)
}

/// Poses a source as `pose_source` does, of the life `owner` of a module.
pub fn pose_source_of(
    rig: &mut Rig,
    owner: Option<TaskOwner>,
    period: Duration,
    limit: u64,
) -> PosedSource {
    let posed = PosedSource {
        beating: Arc::new(AtomicBool::new(true)),
        given: Arc::new(AtomicU64::new(0)),
        limit: Arc::new(AtomicU64::new(limit)),
    };
    let source = TestSource {
        clock: rig.scheduler.clock(),
        beating: Arc::clone(&posed.beating),
        given: Arc::clone(&posed.given),
        limit: Arc::clone(&posed.limit),
        period,
    };
    if let Err(error) = rig
        .conductor
        .set_clock_source(&rig.scheduler, owner, Box::new(source))
    {
        panic!("{error}");
    }
    posed
}

/// The settings of a loop driven by a source. The source of the tests beats far faster in
/// real time than its cadence says: a lot may cover many beats, and no lag is dropped.
pub fn external() -> FrameSettings {
    FrameSettings {
        clock_mode: ClockMode::External,
        track_clock: TrackClockSettings {
            max_ticks_per_job: Some(64),
            max_backlog_ticks: Some(4_096),
            ..FrameSettings::default().track_clock
        },
        ..FrameSettings::default()
    }
}

/// The settings of a loop in lockstep, `substeps` steps per image of the output, all else at
/// its default.
pub fn lockstep(substeps: u32) -> FrameSettings {
    FrameSettings {
        clock_mode: ClockMode::Lockstep,
        track_clock: TrackClockSettings {
            lockstep_substeps: Some(substeps),
            ..FrameSettings::default().track_clock
        },
        ..FrameSettings::default()
    }
}

/// The real time `cycle_until` leaves between two cycles.
const CYCLE_GAP: Duration = Duration::from_micros(300);

/// Cycles at real time until `done`, `CYCLE_GAP` apart.
pub fn cycle_until(rig: &mut Rig, mut done: impl FnMut(&Rig) -> bool) {
    let came = t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, CYCLE_GAP, &mut || {
        if done(rig) {
            return true;
        }
        let now = rig.scheduler.clock().now();
        rig.settle(now);
        false
    });
    assert!(came, "the condition never came");
}
