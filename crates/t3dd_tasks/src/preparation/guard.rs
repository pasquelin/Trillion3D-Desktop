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

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use atomic_refcell::AtomicRefCell;
use t3dd_base::{NS_PER_US, NanoDuration, Nanos, PERMILLE};

use super::{GuardConfig, GuardStage, HelperSet, InPlayMode};
use crate::participant::Shared;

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

impl Trend {
    /// An empty trend of `length` samples.
    fn empty(length: usize) -> Self {
        Self {
            samples: vec![0; length].into_boxed_slice(),
            next: 0,
            filled: 0,
        }
    }
}

/// Fixed (structure): the stages the guard keeps a trend of — the stage of output and the first
/// tracks that report —, each made with its room off the image (`configure`): a report never
/// allocates (amendment 76, round 4 G3). A stage past them has no trend: no reference clears the
/// helpers for it, and the image passes first.
const TREND_PLACES: usize = 32;

/// Fixed (structure): a stage that has no place of trend.
const NO_TREND: u8 = u8::MAX;

// Every place of trend is named by a byte, past which `NO_TREND` says none.
const _: () = assert!(TREND_PLACES < NO_TREND as usize);

/// Fixed (structure): the words of the stages seen in a period of climb, one bit per stage.
const STAGE_WORDS: usize = GuardStage::COUNT.div_ceil(u64::BITS as usize);

/// The load the guard saw over a period of climb: what a change of it is read against
/// (amendment 72 point 4 bis (d), amendment 76 round 4 G2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Load {
    /// The stages that reported.
    stages: u32,
    /// The mean time of work of the stage of output, in microseconds; 0 without its report.
    output_us: u32,
}

/// What the guard keeps beside its words.
struct Inner {
    /// The trends, made off the image, `TREND_PLACES` of them; the place of each stage, by its
    /// index, given at its first report.
    trends: Box<[Trend]>,
    place_of: Box<[u8]>,
    /// The places of trend given: the next one given, `TREND_PLACES` once all are — a report
    /// past them reads one byte, never the places (amendment 76, round 5 point 3).
    places_taken: u8,
    scratch: Vec<u32>,
    /// The stages that reported in the period of climb under way, one bit each.
    seen: [u64; STAGE_WORDS],
    /// The time of work of the stage of output summed over that period, and its reports.
    output_sum_us: u64,
    output_reports: u32,
    /// The load at the last probe or the last blame: the guard probes above `H_safe` only on a
    /// change of it.
    mark: Option<Load>,
    /// `H_fail`: the level the guard stays under, raised back towards the ceiling by a step per
    /// `guard_memory_ms` of calm, never forgotten at once (amendment 76 point 8).
    fail: Option<u32>,
    /// The level the helpers were blamed at last: a failure at it or above lowers `H_fail` by
    /// `guard_fail_factor_permille`.
    failed_at: Option<u32>,
    safe: u32,
    calm: u32,
    last_blame: Option<Nanos>,
    /// When `H_fail` was raised last: the next raise waits `guard_memory_ms` more.
    fail_raised: Option<Nanos>,
    blames: u64,
}

impl Inner {
    /// Every trend made again at `length`, empty, the places of the stages given back, and the
    /// scratch of their p95 with its room: off the image (`Guard::configure`).
    fn remake_trends(&mut self, length: usize) {
        self.trends = (0..TREND_PLACES).map(|_| Trend::empty(length)).collect();
        self.place_of.fill(NO_TREND);
        self.places_taken = 0;
        self.scratch = Vec::with_capacity(length);
    }

    /// Every place of trend given back and every trend emptied, their room kept: a new window
    /// learns its stages anew. Nothing allocated (amendment 76, round 5 point 14).
    fn empty_trends(&mut self) {
        for trend in &mut self.trends {
            trend.next = 0;
            trend.filled = 0;
        }
        self.place_of.fill(NO_TREND);
        self.places_taken = 0;
    }

    /// The trend of `stage`, given a place at its first report while one is free; none past
    /// them. Nothing allocated.
    fn trend_of(&mut self, stage: GuardStage) -> Option<&mut Trend> {
        let index = stage.index();
        if self.place_of[index] == NO_TREND {
            let taken = self.places_taken;
            if usize::from(taken) >= self.trends.len() {
                return None;
            }
            self.place_of[index] = taken;
            self.places_taken = taken + 1;
        }
        self.trends.get_mut(usize::from(self.place_of[index]))
    }

    /// The trend of `stage`, when it has one.
    fn trend(&self, stage: GuardStage) -> Option<&Trend> {
        self.trends.get(usize::from(self.place_of[stage.index()]))
    }

    /// Notes a report of `stage` of `work_us` in the period of climb under way.
    fn note(&mut self, stage: GuardStage, work_us: u32) {
        let index = stage.index();
        self.seen[index / u64::BITS as usize] |= 1 << (index % u64::BITS as usize);
        if stage == GuardStage::Output {
            self.output_sum_us = self.output_sum_us.saturating_add(u64::from(work_us));
            self.output_reports = self.output_reports.saturating_add(1);
        }
    }

    /// The load of the period of climb under way; the period starts again.
    fn period_load(&mut self) -> Load {
        let load = self.load_now();
        self.restart_period();
        load
    }

    /// The period of climb starts again: its count of calm, and the load it saw — a load read
    /// over a period cut by a late stage would show a change that is none (amendment 76, round 5
    /// point 2).
    fn restart_period(&mut self) {
        self.calm = 0;
        self.seen = [0; STAGE_WORDS];
        self.output_sum_us = 0;
        self.output_reports = 0;
    }

    /// The load of the period of climb under way, the period kept.
    fn load_now(&self) -> Load {
        Load {
            stages: self.seen.iter().map(|word| word.count_ones()).sum(),
            output_us: t3dd_base::noise::saturated_u32_of(
                self.output_sum_us / u64::from(self.output_reports.max(1)),
            ),
        }
    }

    /// Back to what a guard knows before its first report, its trends kept.
    fn forget(&mut self) {
        self.fail = None;
        self.failed_at = None;
        self.safe = 0;
        self.last_blame = None;
        self.fail_raised = None;
        self.mark = None;
        self.restart_period();
    }
}

/// Whether the load changed from `mark` to `now`: the stages that report, or the mean work of the
/// stage of output past `threshold_permille` of the marked one.
fn load_changed(mark: Load, now: Load, threshold_permille: u32) -> bool {
    if mark.stages != now.stages {
        return true;
    }
    let gap = u64::from(mark.output_us.abs_diff(now.output_us));
    gap * PERMILLE > u64::from(mark.output_us) * u64::from(threshold_permille)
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
    /// `task.preparation.guard_load_change_permille`.
    load_change: AtomicU32,
    /// A reset asked while a report held the guard: the next report forgets first, and a report
    /// that holds it now writes nothing but zero (amendment 76, round 2 point 3).
    reset_asked: AtomicBool,
    /// The number of the window the guard learns for: a report of another writes nothing.
    window: AtomicU64,
    /// Tests only: a reset made from inside the next report, just before it writes, as a reset
    /// from another thread while the report holds the guard.
    #[cfg(test)]
    reset_inside_report: AtomicBool,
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
            load_change: AtomicU32::new(0),
            reset_asked: AtomicBool::new(false),
            window: AtomicU64::new(0),
            #[cfg(test)]
            reset_inside_report: AtomicBool::new(false),
            inner: AtomicRefCell::new(Inner {
                // Made with their room by the first `configure`, off the image.
                trends: Box::new([]),
                place_of: vec![NO_TREND; GuardStage::COUNT].into_boxed_slice(),
                places_taken: 0,
                scratch: Vec::new(),
                seen: [0; STAGE_WORDS],
                output_sum_us: 0,
                output_reports: 0,
                mark: None,
                fail: None,
                failed_at: None,
                safe: 0,
                calm: 0,
                last_blame: None,
                fail_raised: None,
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
        self.load_change
            .store(config.load_change_permille, Ordering::Relaxed);
        // A new length of trend — the first `configure` included —: the trends are made here, off
        // the image, at that length (amendment 76, round 4 G3), waiting out a report that holds
        // the guard for its few comparisons: a report never makes one.
        let baseline = config.baseline_images.max(1);
        let new_length = self.baseline.swap(baseline, Ordering::AcqRel) != baseline;
        let length = usize::try_from(baseline).unwrap_or(1);
        // Whether the trends were made is read under the hold too: a report that holds the guard
        // never makes this look fail (amendment 76, round 5 point 8).
        self.with_inner(|inner| {
            if new_length || inner.trends.is_empty() {
                inner.remake_trends(length);
            }
        });
    }

    /// `work` on what the guard keeps, waiting out a report that holds it for its few
    /// comparisons. Off the image only.
    fn with_inner(&self, work: impl FnOnce(&mut Inner)) {
        loop {
            if let Ok(mut inner) = self.inner.try_borrow_mut() {
                work(&mut inner);
                return;
            }
            std::thread::yield_now();
        }
    }

    /// The window closed: no helper allowed. What it learned stays with its number, which the next
    /// window replaces (`reset_for`); a report of it written later is refused by that number.
    pub(crate) fn close(&self) {
        self.allows.store(0, Ordering::SeqCst);
    }

    /// A new window, numbered `window`: back to zero, and what a report of an older one would
    /// write is refused (amendment 76 point 8).
    pub(crate) fn reset_for(&self, window: u64) {
        self.window.store(window, Ordering::SeqCst);
        self.reset();
        // Off the image, at the first opening: the places of the stages given back, so that the
        // stages of the new window find theirs (amendment 76, round 5 point 14).
        self.with_inner(Inner::empty_trends);
    }

    /// Back to zero: no helper allowed, nothing learned of a level — a new window opens
    /// (`reset_for`), or the mode of play changed (amendment 76 point 8 (b)). A report that holds
    /// the guard meanwhile writes zero over what it judged (`write_allows`), and the next one
    /// forgets.
    pub(crate) fn reset(&self) {
        self.reset_asked.store(true, Ordering::SeqCst);
        self.allows.store(0, Ordering::SeqCst);
        if let Ok(mut inner) = self.inner.try_borrow_mut()
            && self.reset_asked.swap(false, Ordering::AcqRel)
        {
            inner.forget();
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
        // A report holds the guard a few comparisons: read again once before saying nothing.
        let inner = self.inner.try_borrow().ok().or_else(|| {
            core::hint::spin_loop();
            self.inner.try_borrow().ok()
        });
        if let Some(inner) = inner {
            status.fail = inner.fail;
            status.safe = inner.safe;
            status.calm = inner.calm;
            status.blames = inner.blames;
            status.output_trend_us = inner
                .trend(GuardStage::Output)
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
    /// The number of the window it reports for.
    window: u64,
}

/// A report of the conductor (`PreparationWindow::report_stage`).
pub(super) fn report(
    shared: &Shared,
    window: u64,
    stage: GuardStage,
    work: NanoDuration,
    period: NanoDuration,
) {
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
            window,
        },
    );
    if changed {
        super::refresh(shared);
    }
}

/// Writes what the guard allows after a report of the window `window`: then, a reset asked
/// meanwhile — by a thread that found the guard held — or a window changed wins, and zero is
/// written over it (amendment 76, round 2 point 3). Whether `value` stayed.
fn write_allows(guard: &Guard, inner: &mut Inner, window: u64, value: u32) -> bool {
    #[cfg(test)]
    if guard.reset_inside_report.swap(false, Ordering::AcqRel) {
        guard.reset();
    }
    guard.allows.store(value, Ordering::SeqCst);
    let reset = guard.reset_asked.swap(false, Ordering::SeqCst);
    if reset || guard.window.load(Ordering::SeqCst) != window {
        if reset {
            inner.forget();
        }
        guard.allows.store(0, Ordering::SeqCst);
        return false;
    }
    true
}

/// Judges one report: whether what the guard allows changed.
fn judge(guard: &Guard, report: Report) -> bool {
    let Ok(mut inner) = guard.inner.try_borrow_mut() else {
        return false;
    };
    let inner = &mut *inner;
    if guard.reset_asked.swap(false, Ordering::AcqRel) {
        inner.forget();
    }
    // A report of a window closed since writes nothing.
    if guard.window.load(Ordering::SeqCst) != report.window {
        return false;
    }
    let held = guard.allows();
    let slack = NanoDuration(guard.slack_ns.load(Ordering::Relaxed));
    let late = late_stage(report.work, report.period, slack);
    let work_us = micros(report.work);
    inner.note(report.stage, work_us);
    // The reference « helpers off »: the measures where `H = 0` and no creation of a helper is in
    // flight — the tail of a drop never enters it. Its trend, made off the image.
    if held == 0
        && !report.helpers_in_flight
        && let Some(trend) = inner.trend_of(report.stage)
    {
        super::memory::push_sliding(
            &mut trend.samples,
            &mut trend.next,
            &mut trend.filled,
            work_us,
        );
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
            inner.fail = Some(match inner.failed_at {
                // A failure repeated at the level that failed last or above lowers that level by
                // the factor.
                Some(failed) if held >= failed => {
                    t3dd_base::noise::saturated_u32_of(u64::from(failed) * factor / PERMILLE).max(1)
                }
                _ => held,
            });
            inner.failed_at = Some(held);
            let below = inner.fail.map_or(0, |fail| fail.saturating_sub(1));
            inner.safe = inner.safe.min(below);
            inner.restart_period();
            inner.last_blame = Some(report.now);
            inner.fail_raised = None;
            inner.blames += 1;
            // The load is marked again at the first period of calm after it: a probe above
            // `H_safe` waits for a change of that one.
            inner.mark = None;
            let _ = write_allows(guard, inner, report.window, 0);
            return true;
        }
    }
    if late {
        // Late, the helpers not blamed: no calm measure, and no climb; the period starts again.
        inner.restart_period();
        return false;
    }
    inner.calm = inner.calm.saturating_add(1);
    let since_blame = inner.last_blame.map(|at| report.now.saturating_since(at));
    let step = super::share_up(report.ceiling, guard.climb.load(Ordering::Relaxed)).max(1);
    // `H_fail` returns towards the ceiling by a step per `guard_memory_ms` without a blame, so
    // that the climb by halves under it, then the factor of a repeated failure, still apply.
    let since_raise = inner
        .fail_raised
        .or(inner.last_blame)
        .map(|at| report.now.saturating_since(at));
    if let Some(fail) = inner.fail
        && since_raise.is_some_and(|since| since >= memory)
    {
        let raised = fail.saturating_add(step);
        inner.fail = (raised <= report.ceiling).then_some(raised);
        inner.fail_raised = Some(report.now);
    }
    let climb_images = guard.climb_images.load(Ordering::Relaxed);
    if inner.calm < climb_images {
        return false;
    }
    inner.safe = inner.safe.max(held);
    let load = inner.period_load();
    let changed = match inner.mark {
        // The first period of calm after a blame marks the load, and probes nothing.
        None => {
            inner.mark = Some(load);
            false
        }
        Some(mark) => load_changed(mark, load, guard.load_change.load(Ordering::Relaxed)),
    };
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
        // Converged at `H_safe`: above it only after `guard_memory_ms` of calm, and only if the
        // load changed — the stages that report, or the work of the output (amendment 72 point
        // 4 bis (d)).
        Some(_) if converged || !changed => held,
        // Between `H_safe` and `H_fail − 1`: by halves, at least one thread.
        Some(_) => held + (limit.saturating_sub(held) / HALVES).max(1),
    };
    let target = target.min(limit);
    if target > inner.safe && inner.fail.is_some() {
        // A probe above `H_safe`: the load it probes under.
        inner.mark = Some(load);
    }
    if target == held {
        return false;
    }
    write_allows(guard, inner, report.window, target)
}

/// The p95 of the trend of `stage`, when it has one: read only for a late stage, in the scratch
/// made with the first trend.
fn trend_p95(inner: &mut Inner, stage: GuardStage) -> Option<u32> {
    let trend = inner
        .trends
        .get(usize::from(inner.place_of[stage.index()]))?;
    let scratch = &mut inner.scratch;
    scratch.clear();
    scratch.extend_from_slice(&trend.samples[..trend.filled]);
    super::memory::p95_of(scratch)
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
            window: 0,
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
    /// Fault planted: a guard that never climbed on calm reports would leave `H` at zero.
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
    /// Fault planted: every stage read against the period of the image, the track late every time, the
    /// guard never climbing.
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
    /// Fault planted: a drop by one step would leave helpers at work after a late stage.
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
    /// Fault planted: every late stage blamed on the helpers, the guard dropping to zero on a load it
    /// did not make.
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
    /// Fault planted: `H_fail` forgotten at once, the guard climbing back to the level that failed.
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

    /// Climbs `guard` until it allows `level` or more.
    fn climb_to(guard: &Guard, level: u32, at: u64) -> u64 {
        climb_to_with(guard, level, at, 8)
    }

    /// Climbs `guard` until it allows `level` or more, the output working `work_ms`.
    fn climb_to_with(guard: &Guard, level: u32, mut at: u64, work_ms: u64) -> u64 {
        while guard.allows() < level {
            at = calm(guard, u64::from(config().climb_images), work_ms, at);
        }
        at
    }

    /// Converged after a blame, the guard probes above `H_safe` only on a change of the load: the
    /// same stages working as much, it stays there however long the calm lasts (amendment 72
    /// point 4 bis (d), amendment 76 round 4 G2). Fault planted before it: a probe after every
    /// period of memory, whatever the load.
    #[test]
    fn guard_probes_only_on_a_change_of_the_load() {
        let guard = guard();
        let memory_ms = config().memory.0 / MS;
        let at = climb_to(&guard, 6, 0) + 16;
        assert!(judge(&guard, report(GuardStage::Output, 40, 16, at)));
        let safe = guard.status().safe;
        // The same load, four periods of memory: never above `H_safe`.
        let mut at = at;
        let mut most = 0;
        while at < 4 * memory_ms {
            at = calm(&guard, u64::from(config().climb_images), 8, at);
            most = most.max(guard.allows());
        }
        assert!(
            most <= safe,
            "{most} above `H_safe` {safe} without a change of the load"
        );
        // The load changes: a probe above `H_safe`.
        let mut most = 0;
        let until = at + memory_ms;
        while at < until {
            at = calm(&guard, u64::from(config().climb_images), 4, at);
            most = most.max(guard.allows());
        }
        assert!(most > safe, "no probe on a change of the load");
    }

    /// Past its memory, the guard climbs from `H_safe` towards `H_fail − 1` by halves, never to
    /// the level that failed; a failure repeated at that level or above lowers it by the factor
    /// (amendment 72 point 4 bis (c) and (d); fault planted before amendment 76: `H_fail` forgotten
    /// at the memory, the guard went straight back to the level that failed).
    #[test]
    fn guard_climbs_by_halves_and_lowers_by_the_factor() {
        let guard = guard();
        let memory_ms = config().memory.0 / MS;
        let at = climb_to(&guard, 6, 0);
        let failed = guard.allows();
        let mut at = at + 16;
        assert!(judge(&guard, report(GuardStage::Output, 40, 16, at)));
        // Within the memory: never at the level that failed.
        let blamed_at = at;
        let mut most = 0;
        while at < blamed_at + memory_ms - 1000 {
            at = calm(&guard, u64::from(config().climb_images), 8, at);
            most = most.max(guard.allows());
        }
        assert!(
            most < failed,
            "{most} at the level that failed, {failed}, within the memory"
        );
        // Past it, `H_fail` raised by one step, and the load changing at each period (the output
        // works by turns 5 and 3 ms): the climb goes by halves up to `H_fail − 1`, never past it.
        let step = super::super::share_up(16, config().climb_permille).max(1);
        let mut most = 0;
        let mut work = 5;
        while at < blamed_at + memory_ms + memory_ms / 2 {
            at = calm(&guard, u64::from(config().climb_images), work, at);
            work = if work == 5 { 3 } else { 5 };
            most = most.max(guard.allows());
        }
        assert!(
            most < failed + step,
            "{most} past `H_fail − 1`, {}",
            failed + step - 1
        );
        assert!(
            most >= failed,
            "the halves reach past the old level: {most}"
        );
        // The level raised back past the memory; a failure at the level that failed lowers it.
        let at = climb_to_with(&guard, failed, at, 3) + 16;
        assert!(judge(&guard, report(GuardStage::Output, 40, 16, at)));
        let status = guard.status();
        let lowered = u64::from(failed) * u64::from(config().fail_factor_permille) / PERMILLE;
        assert_eq!(
            status.fail,
            Some(u32::try_from(lowered).unwrap_or(0).max(1))
        );
    }

    /// A reset forgets what was learned: nothing allowed, no level that failed (amendment 76 point
    /// 8 (b)).
    /// Fault planted: a reset that kept `H_fail` would hold the next window under the level of the last
    /// one.
    #[test]
    fn guard_reset_forgets_its_levels() {
        let guard = guard();
        let at = climb_to(&guard, 4, 0) + 16;
        assert!(judge(&guard, report(GuardStage::Output, 40, 16, at)));
        assert!(guard.status().fail.is_some());
        guard.reset();
        let status = guard.status();
        assert_eq!(status.allows, 0);
        assert_eq!(status.fail, None);
        assert_eq!(status.calm, 0);
    }

    /// A reset from another thread while a report holds the guard wins over what the report
    /// writes (amendment 76, round 2 point 3). Fault planted before it: the report wrote its
    /// level over the reset.
    #[test]
    fn a_reset_during_a_report_wins() {
        let guard = guard();
        let at = calm(&guard, u64::from(config().climb_images) - 1, 8, 0);
        guard.reset_inside_report.store(true, Ordering::Release);
        let _ = judge(&guard, report(GuardStage::Output, 8, 16, at + 16));
        assert_eq!(guard.allows(), 0, "the report wrote over the reset");
        assert_eq!(guard.status().fail, None);
    }

    /// A report of a window closed since writes nothing in the next one.
    /// Fault planted: a report of a window closed since would climb in the next one.
    #[test]
    fn a_report_of_another_window_writes_nothing() {
        let guard = guard();
        guard.reset_for(1);
        let _ = calm(&guard, u64::from(config().climb_images), 8, 0);
        assert_eq!(
            guard.allows(),
            0,
            "a report of window 0 climbed in window 1"
        );
    }

    /// A new length of the trends makes them again in `configure`, off the image: the next
    /// report finds them at the new length and allocates nothing (amendment 76, round 2).
    /// Fault planted: the trends kept at their old length until a report makes them, which allocates.
    #[test]
    fn a_new_baseline_remakes_the_trends_in_configure() {
        let guard = guard();
        let _ = calm(&guard, 4, 8, 0);
        let mut shorter = config();
        shorter.baseline_images = 8;
        guard.configure(&shorter);
        let inner = guard.inner.borrow();
        assert!(
            inner.trends.iter().all(|trend| trend.samples.len() == 8),
            "the trends were not made again at the new length"
        );
    }

    /// A machine whose image misses from five helpers: the guard settles below without a miss
    /// per climb — at most one per period of its memory (`guard_converges_without_repeated_misses`).
    /// Fault planted: a probe at each period of calm would miss the image again and again.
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

    /// After a blame cut a period of climb, the load stays the same: the guard never probes
    /// above `H_safe` — the period cut by the blame is never read as a change (amendment 76,
    /// round 5 point 2). Fault planted: the period kept through the blame, the images before it
    /// marked with the calm ones, the next period read as a change and probed at each memory.
    #[test]
    fn a_steady_load_after_a_blame_is_never_probed() {
        let guard = guard();
        let memory_ms = config().memory.0 / MS;
        let images = u64::from(config().climb_images);
        let at = climb_to(&guard, 6, 0);
        // Most of a period of heavier work, not late, then the blame cuts it.
        let at = calm(&guard, images - 1, 14, at) + 16;
        assert!(judge(&guard, report(GuardStage::Output, 40, 16, at)));
        let safe = guard.status().safe;
        let mut at = at;
        let mut most = 0;
        while at < 4 * memory_ms {
            at = calm(&guard, images, 8, at);
            most = most.max(guard.allows());
        }
        assert!(
            most <= safe,
            "{most} above `H_safe` {safe} under a steady load"
        );
    }

    /// Thirty-three stages report: the first thirty-two have a trend of their own, the last
    /// none, and no trend is shared (amendment 76, round 5 point 12). Fault planted: a place given
    /// past the last by wrapping, the first stage's trend written by the thirty-third too.
    #[test]
    fn a_stage_past_the_places_has_no_trend() {
        let guard = guard();
        let stages = TREND_PLACES + 1;
        for track in 0..stages {
            let stage = GuardStage::Track(u8::try_from(track).unwrap_or(u8::MAX));
            let _ = judge(&guard, report(stage, 20, 16, 16));
        }
        let inner = guard.inner.borrow();
        for track in 0..TREND_PLACES {
            let stage = GuardStage::Track(u8::try_from(track).unwrap_or(u8::MAX));
            assert_eq!(
                inner.trend(stage).map(|trend| trend.filled),
                Some(1),
                "track {track}"
            );
        }
        let last = GuardStage::Track(u8::try_from(TREND_PLACES).unwrap_or(u8::MAX));
        assert!(inner.trend(last).is_none(), "the last stage took a trend");
        assert_eq!(usize::from(inner.places_taken), TREND_PLACES);
    }

    /// A first `configure` while a report holds the guard still makes the trends: it waits out
    /// the hold (amendment 76, round 5 point 8). Fault planted: one try, the trends never made,
    /// and the first report found none.
    #[test]
    fn configure_makes_the_trends_past_a_held_guard() {
        let guard = std::sync::Arc::new(Guard::new());
        let held = std::sync::Arc::new(std::sync::Barrier::new(2));
        let holder = {
            let guard = std::sync::Arc::clone(&guard);
            let held = std::sync::Arc::clone(&held);
            std::thread::spawn(move || {
                let _inner = guard.inner.borrow_mut();
                held.wait();
                std::thread::sleep(std::time::Duration::from_millis(20));
            })
        };
        held.wait();
        guard.configure(&config());
        assert!(holder.join().is_ok());
        assert_eq!(guard.inner.borrow().trends.len(), TREND_PLACES);
    }

    /// A new window gives back the places of the stages and empties their trends, their room
    /// kept (amendment 76, round 5 point 14). Fault planted: the places kept from window to
    /// window, the stages of the new one sharing the trends of the old.
    #[test]
    fn a_new_window_gives_the_places_back() {
        let guard = guard();
        let _ = judge(&guard, report(GuardStage::Track(3), 8, 16, 16));
        let _ = judge(&guard, report(GuardStage::Track(7), 8, 16, 32));
        guard.reset_for(1);
        let inner = guard.inner.borrow();
        assert_eq!(inner.places_taken, 0);
        assert!(inner.place_of.iter().all(|place| *place == NO_TREND));
        assert!(inner.trends.iter().all(|trend| trend.filled == 0));
        assert_eq!(inner.trends.len(), TREND_PLACES);
    }
}
