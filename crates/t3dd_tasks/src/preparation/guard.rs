//! The guard of the image, in the mode `guarded_all` (amendment 72 point 4 bis): it reads each
//! stage against its own deadline — the time of work of the stage of output against the period of
//! the image, the time of each step against the period of its track, never the gap between two
//! presentations —, keeps per stage the trend of the time of work « helpers off » (a sliding p95 of
//! the measures taken while `H = 0` and no creation of a helper is in flight), and blames the
//! helpers only for a stage late past that trend by `guard_blame_permille`. A blame puts `H` to zero
//! at once and keeps the level that failed (`H_fail`) and the last level held (`H_safe`); a repeated
//! failure at that level or above lowers `H_fail` by `guard_fail_factor_permille`, which returns
//! towards the ceiling only after `guard_memory_ms` without a blame. It climbs after
//! `guard_climb_images` calm measures: by a share of the ceiling while under `H_safe`, by halves
//! between `H_safe` and `H_fail − 1`, never past it, and above `H_safe` only after `guard_memory_ms`
//! of calm. A few comparisons per report, on the thread that reports: no allocation past the first
//! report of a stage, no lock — a report that finds the guard borrowed passes. Without any report,
//! `H` stays at zero.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use atomic_refcell::AtomicRefCell;
use t3dd_base::{NanoDuration, Nanos};

use t3dd_base::PERMILLE;

use super::{GuardConfig, GuardStage, HelperSet, InPlayMode};
use crate::participant::Shared;

/// Fixed (format): a duration in the word of a stage, in microseconds over 32 bits.
const NS_PER_US: u64 = t3dd_base::NS_PER_US;

/// Whether a stage is late: its work past its period and the slack (the margin of C-6). The rule
/// `late_stage`, written once.
#[inline]
pub(crate) fn late_stage(work: NanoDuration, period: NanoDuration, slack: NanoDuration) -> bool {
    work.0 > period.0.saturating_add(slack.0)
}

/// The sliding trend of one stage, « helpers off ».
struct Trend {
    samples: Box<[u32]>,
    next: usize,
    filled: usize,
}

/// What the guard keeps beside its words.
struct Inner {
    trends: Vec<Option<Trend>>,
    scratch: Vec<u32>,
    fail: Option<u32>,
    safe: u32,
    calm: u32,
    last_blame: Option<Nanos>,
    blames: u64,
}

/// The guard.
pub(crate) struct Guard {
    /// What it allows now: `H` in `guarded_all`, before the pressure of memory.
    allows: AtomicU32,
    /// The last report of each stage: its work and its period, in microseconds, in one word.
    stages: Box<[AtomicU64]>,
    slack_ns: AtomicU64,
    baseline: AtomicU32,
    blame: AtomicU32,
    memory_ns: AtomicU64,
    fail_factor: AtomicU32,
    climb_images: AtomicU32,
    climb: AtomicU32,
    inner: AtomicRefCell<Inner>,
}

/// What `task.preparation.status` says of the guard.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct GuardStatus {
    pub(crate) allows: u32,
    pub(crate) fail: Option<u32>,
    pub(crate) safe: u32,
    pub(crate) calm: u32,
    pub(crate) blames: u64,
    /// The highest of the trend « helpers off » of the stage of output, in microseconds, when it
    /// has one.
    pub(crate) output_trend_us: Option<u32>,
    /// The last report of the stage of output: its work and its period, in microseconds.
    pub(crate) output_last_us: (u32, u32),
}

impl Guard {
    pub(super) fn new() -> Self {
        Self {
            allows: AtomicU32::new(0),
            stages: (0..GuardStage::COUNT).map(|_| AtomicU64::new(0)).collect(),
            slack_ns: AtomicU64::new(0),
            baseline: AtomicU32::new(1),
            blame: AtomicU32::new(0),
            memory_ns: AtomicU64::new(0),
            fail_factor: AtomicU32::new(0),
            climb_images: AtomicU32::new(1),
            climb: AtomicU32::new(0),
            inner: AtomicRefCell::new(Inner {
                // One place per stage, empty: a trend is made at the first report of its stage.
                trends: (0..GuardStage::COUNT).map(|_| None).collect(),
                scratch: Vec::new(),
                fail: None,
                safe: 0,
                calm: 0,
                last_blame: None,
                blames: 0,
            }),
        }
    }

    pub(super) fn configure(&self, config: &GuardConfig) {
        self.slack_ns.store(config.slack.0, Ordering::Relaxed);
        self.blame.store(config.blame_permille, Ordering::Relaxed);
        self.memory_ns.store(config.memory.0, Ordering::Relaxed);
        self.fail_factor
            .store(config.fail_factor_permille, Ordering::Relaxed);
        self.climb_images
            .store(config.climb_images.max(1), Ordering::Relaxed);
        self.climb.store(config.climb_permille, Ordering::Relaxed);
        let baseline = config.baseline_images.max(1);
        if self.baseline.swap(baseline, Ordering::AcqRel) != baseline
            && let Ok(mut inner) = self.inner.try_borrow_mut()
        {
            // A new length of trend: the trends start again, off the frame.
            for trend in &mut inner.trends {
                *trend = None;
            }
        }
    }

    /// What it allows now: one load.
    #[inline]
    pub(crate) fn allows(&self) -> u32 {
        self.allows.load(Ordering::Acquire)
    }

    pub(crate) fn status(&self) -> GuardStatus {
        let word = self.stages[GuardStage::Output.index()].load(Ordering::Acquire);
        let mut status = GuardStatus {
            allows: self.allows(),
            output_last_us: (
                t3dd_base::noise::saturated_u32_of(word >> 32),
                t3dd_base::noise::saturated_u32_of(word & u64::from(u32::MAX)),
            ),
            ..GuardStatus::default()
        };
        if let Ok(inner) = self.inner.try_borrow() {
            status.fail = inner.fail;
            status.safe = inner.safe;
            status.calm = inner.calm;
            status.blames = inner.blames;
            status.output_trend_us = inner.trends[GuardStage::Output.index()]
                .as_ref()
                .filter(|trend| trend.filled > 0)
                .map(|trend| {
                    trend.samples[..trend.filled]
                        .iter()
                        .copied()
                        .max()
                        .unwrap_or(0)
                });
        }
        status
    }
}

/// A duration in microseconds over 32 bits, saturated.
fn micros(duration: NanoDuration) -> u32 {
    t3dd_base::noise::saturated_u32_of(duration.0 / NS_PER_US)
}

/// Fixed (math): the climb between `H_safe` and `H_fail − 1` goes by halves of the gap.
const HALVES: u32 = 2;

/// What one report gives the guard.
#[derive(Clone, Copy, Debug)]
struct Report {
    stage: GuardStage,
    work: NanoDuration,
    period: NanoDuration,
    now: Nanos,
    /// The ceiling of the set of play: `H` at most.
    ceiling: u32,
    /// A creation of a helper is in flight.
    helpers_in_flight: bool,
}

/// A report of the conductor (`PreparationWindow::report_stage`).
pub(super) fn report(shared: &Shared, stage: GuardStage, work: NanoDuration, period: NanoDuration) {
    let state = &shared.preparation;
    let guard = &state.guard;
    let word = (u64::from(micros(work)) << 32) | u64::from(micros(period));
    guard.stages[stage.index()].store(word, Ordering::Release);
    // The guard plays only under the rule of play, in `guarded_all`; its words feed the bench in
    // every mode.
    if state.rule() != Some(HelperSet::InPlay) || state.in_play_mode() != InPlayMode::GuardedAll {
        return;
    }
    let ceiling = shared
        .preparation_inputs()
        .born_size(HelperSet::InPlay)
        .min(t3dd_base::noise::saturated_u32(state.places_per_set));
    let changed = judge(
        guard,
        Report {
            stage,
            work,
            period,
            now: shared.clock.now(),
            ceiling,
            helpers_in_flight: state.helpers_in_flight.load(Ordering::Acquire) > 0,
        },
    );
    if changed {
        super::refresh(shared);
    }
}

/// Judges one report: whether what the guard allows changed.
fn judge(guard: &Guard, report: Report) -> bool {
    let Ok(mut inner) = guard.inner.try_borrow_mut() else {
        return false;
    };
    let inner = &mut *inner;
    let held = guard.allows();
    let slack = NanoDuration(guard.slack_ns.load(Ordering::Relaxed));
    let late = late_stage(report.work, report.period, slack);
    let work_us = micros(report.work);
    let baseline = usize::try_from(guard.baseline.load(Ordering::Relaxed)).unwrap_or(1);
    // The reference « helpers off »: the measures where `H = 0` and no creation of a helper is in
    // flight — the tail of a drop never enters it.
    if held == 0 && !report.helpers_in_flight {
        let trend = inner.trends[report.stage.index()].get_or_insert_with(|| Trend {
            samples: vec![0; baseline].into_boxed_slice(),
            next: 0,
            filled: 0,
        });
        let room = trend.samples.len();
        trend.samples[trend.next] = work_us;
        trend.next = (trend.next + 1) % room;
        trend.filled = (trend.filled + 1).min(room);
    }
    let memory = NanoDuration(guard.memory_ns.load(Ordering::Relaxed));
    if late && held > 0 {
        let trend = trend_p95(inner, report.stage);
        let blame = u64::from(guard.blame.load(Ordering::Relaxed));
        // No trend yet: no reference clears the helpers, and the image passes first.
        let blamed = trend.is_none_or(|trend| {
            u64::from(work_us) * PERMILLE > u64::from(trend) * (PERMILLE + blame)
        });
        if blamed {
            let factor = u64::from(guard.fail_factor.load(Ordering::Relaxed));
            inner.fail = Some(match inner.fail {
                // A failure repeated at the level that failed or above lowers it.
                Some(fail) if held >= fail => {
                    t3dd_base::noise::saturated_u32_of(u64::from(fail) * factor / PERMILLE).max(1)
                }
                _ => held,
            });
            let below = inner.fail.map_or(0, |fail| fail.saturating_sub(1));
            inner.safe = inner.safe.min(below);
            inner.calm = 0;
            inner.last_blame = Some(report.now);
            inner.blames += 1;
            guard.allows.store(0, Ordering::Release);
            return true;
        }
    }
    if late {
        // Late, the helpers not blamed: no calm measure, and no climb.
        inner.calm = 0;
        return false;
    }
    inner.calm = inner.calm.saturating_add(1);
    let since_blame = inner.last_blame.map(|at| report.now.saturating_since(at));
    if inner.fail.is_some() && since_blame.is_some_and(|since| since >= memory) {
        // `H_fail` returns towards the ceiling after `guard_memory_ms` without a blame.
        inner.fail = None;
    }
    let climb_images = guard.climb_images.load(Ordering::Relaxed);
    if inner.calm < climb_images {
        return false;
    }
    inner.calm = 0;
    inner.safe = inner.safe.max(held);
    let step = super::share_up(report.ceiling, guard.climb.load(Ordering::Relaxed)).max(1);
    let limit = inner
        .fail
        .map_or(report.ceiling, |fail| fail.saturating_sub(1))
        .min(report.ceiling);
    let converged = since_blame.is_some_and(|since| since < memory);
    let target = match inner.fail {
        // No level failed within the memory: by a share of the ceiling.
        None => held.saturating_add(step),
        // Under `H_safe`: by a share, up to it.
        Some(_) if held.saturating_add(step) <= inner.safe => held.saturating_add(step),
        Some(_) if held < inner.safe => inner.safe,
        // Converged at `H_safe`: above it only after `guard_memory_ms` of calm.
        Some(_) if converged => held,
        // Between `H_safe` and `H_fail − 1`: by halves, at least one thread.
        Some(_) => held + (limit.saturating_sub(held) / HALVES).max(1),
    };
    let target = target.min(limit);
    if target == held {
        return false;
    }
    guard.allows.store(target, Ordering::Release);
    true
}

/// The p95 of the trend of `stage`, when it has one: read only for a late stage, in the scratch
/// made at the first late stage.
fn trend_p95(inner: &mut Inner, stage: GuardStage) -> Option<u32> {
    let trend = inner.trends[stage.index()].as_ref()?;
    if trend.filled == 0 {
        return None;
    }
    let scratch = &mut inner.scratch;
    scratch.clear();
    scratch.extend_from_slice(&trend.samples[..trend.filled]);
    let last = scratch.len() - 1;
    let at =
        usize::try_from(u64::try_from(last).unwrap_or(0) * super::memory::P95_PERMILLE / PERMILLE)
            .unwrap_or(last);
    Some(*scratch.select_nth_unstable(at.min(last)).1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;

    fn config() -> GuardConfig {
        crate::participant::SchedulerConfig::default()
            .preparation
            .guard
    }

    fn guard() -> Guard {
        let guard = Guard::new();
        guard.configure(&config());
        guard
    }

    fn report(stage: GuardStage, work_ms: u64, period_ms: u64, at_ms: u64) -> Report {
        Report {
            stage,
            work: NanoDuration(work_ms * MS),
            period: NanoDuration(period_ms * MS),
            now: Nanos(at_ms * MS),
            ceiling: 16,
            helpers_in_flight: false,
        }
    }

    /// Calm images of `work_ms` against a period of 16 ms, from `from_ms`, one per 16 ms.
    fn calm(guard: &Guard, images: u64, work_ms: u64, from_ms: u64) -> u64 {
        let mut at = from_ms;
        for _ in 0..images {
            at += 16;
            let _ = judge(guard, report(GuardStage::Output, work_ms, 16, at));
        }
        at
    }

    /// The guard starts at zero and climbs on calm reports (`guarded_all_starts_at_zero_and_climbs_by_the_guard`).
    #[test]
    fn guarded_all_starts_at_zero_and_climbs_by_the_guard() {
        let guard = guard();
        assert_eq!(guard.allows(), 0);
        let images = u64::from(config().climb_images);
        calm(&guard, images, 8, 0);
        assert!(guard.allows() > 0, "climbed after {images} calm images");
    }

    /// The guard reads the time of work, never the gap between two presentations: an image whose
    /// work holds within its period is calm, though the presentations are a whole period apart
    /// (`guard_reads_work_time_not_present_interval`). Fault planted: a guard that reads the gap
    /// of the presentations (a full period plus the wait of the synchronisation) never climbs.
    #[test]
    fn guard_reads_work_time_not_present_interval() {
        let guard = guard();
        let images = u64::from(config().climb_images);
        calm(&guard, images, 9, 0);
        assert!(guard.allows() > 0);
        let faulty = Guard::new();
        faulty.configure(&config());
        // The gap of the presentations: one period and a little more, late each time.
        calm(&faulty, images, 17, 0);
        assert_eq!(
            faulty.allows(),
            0,
            "the gap of the presentations never lets it climb"
        );
    }

    /// Each stage is read against its own period: a step of 10 ms in a track of 16 ms is calm,
    /// though the image has a period of 4 ms (`guard_reads_each_stage_against_its_own_period`).
    #[test]
    fn guard_reads_each_stage_against_its_own_period() {
        let guard = guard();
        let mut at = 0;
        for _ in 0..config().climb_images {
            at += 4;
            let _ = judge(&guard, report(GuardStage::Output, 3, 4, at));
            let _ = judge(&guard, report(GuardStage::Track(0), 10, 16, at));
        }
        assert!(guard.allows() > 0);
    }

    /// A late stage drops `H` to zero at once (`late_stage_drops_guarded_helpers_to_zero_at_once`).
    #[test]
    fn late_stage_drops_guarded_helpers_to_zero_at_once() {
        let guard = guard();
        let at = calm(&guard, u64::from(config().climb_images), 8, 0);
        let before = guard.allows();
        assert!(before > 0);
        assert!(judge(&guard, report(GuardStage::Output, 30, 16, at + 16)));
        assert_eq!(guard.allows(), 0);
    }

    /// A stage late as much without helpers is not blamed on them: its trend « helpers off »
    /// clears them (`guard_blames_only_its_own_lateness`).
    #[test]
    fn guard_blames_only_its_own_lateness() {
        let guard = guard();
        // The reference: images of 20 ms on a period of 16 ms, late without any helper.
        let mut at = 0;
        for _ in 0..config().baseline_images {
            at += 16;
            let _ = judge(&guard, report(GuardStage::Output, 20, 16, at));
        }
        guard.allows.store(4, Ordering::Release);
        // As late as the trend: not blamed.
        assert!(!judge(&guard, report(GuardStage::Output, 20, 16, at + 16)));
        assert_eq!(guard.allows(), 4);
        // Far past the trend: blamed.
        assert!(judge(&guard, report(GuardStage::Output, 40, 16, at + 32)));
        assert_eq!(guard.allows(), 0);
    }

    /// Once a level failed, the guard climbs back below it, never to it, within its memory
    /// (`guard_stays_below_the_failing_level`).
    #[test]
    fn guard_stays_below_the_failing_level() {
        let guard = guard();
        let mut at = 0;
        // Climb to some level, then fail there.
        while guard.allows() < 8 {
            at = calm(&guard, u64::from(config().climb_images), 8, at);
        }
        let failed = guard.allows();
        at += 16;
        assert!(judge(&guard, report(GuardStage::Output, 40, 16, at)));
        for _ in 0..50 {
            at = calm(&guard, u64::from(config().climb_images), 8, at);
            assert!(guard.allows() < failed, "{} at {at} ms", guard.allows());
        }
    }

    /// A machine whose image misses from five helpers: the guard settles below without a miss
    /// per climb — at most one per period of its memory (`guard_converges_without_repeated_misses`).
    #[test]
    fn guard_converges_without_repeated_misses() {
        let guard = guard();
        let memory_ms = config().memory.0 / MS;
        let mut at = 0;
        let mut misses = 0;
        // Five minutes of images at 60 per second.
        while at < 5 * 60 * 1000 {
            at += 16;
            let work = if guard.allows() >= 5 { 30 } else { 8 };
            if work > 16 {
                misses += 1;
            }
            let _ = judge(&guard, report(GuardStage::Output, work, 16, at));
        }
        let most = 3 + at / memory_ms;
        assert!(misses <= most, "{misses} misses in {at} ms, at most {most}");
        assert!(guard.allows() < 5 && guard.allows() > 0);
    }
}
