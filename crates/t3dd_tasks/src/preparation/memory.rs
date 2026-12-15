//! The bound of memory of the creations (amendment 72 point 6): a creation starts only while the
//! margin covers it — `allowed × memory_share / 1000 − resident ≥ estimate` —, which gives `M`, the
//! creations admitted at once, counted by every taker. The cost of a creation is no constant: the
//! prudent default `task.preparation.creation_bytes` holds until a measure lowers it. While
//! creations are in flight, a timer of service of the window samples the resident memory of the
//! process and keeps its peak; a burst ended, its rise divided by the creations it held at most is
//! one sample per creation, and the p95 of the last `measure_window`, with its margin and its
//! floor, lowers the estimate — never raises it past the default. Under Linux and Android the
//! peak is the high water mark of `/proc/self/status`; its reset, which takes the lock of writing
//! of the space of addresses, is made only at the screen of loading. Under the systems of Apple
//! the compilation runs out of the process (the service of compilation of Metal): the resident
//! memory does not see it, and the estimate keeps its default.

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};

use atomic_refcell::AtomicRefCell;
use t3dd_alloc::MemoryPressure;

use t3dd_base::PERMILLE;

use super::{HelperSet, PreparationConfig};
use crate::fixed::{TaskKind, TaskPayload};
use crate::participant::{Shared, TaskContext, lock};
use crate::timer::TimerSpec;

/// Where the estimate of a creation comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum EstimateSource {
    /// `task.preparation.creation_bytes`, no measure yet.
    Default,
    /// Measured in this run.
    Measured,
}

t3dd_base::define_choice_table!(pub(crate) EstimateSource { Default, Measured } read byte);

impl EstimateSource {
    /// Its name, as `task.preparation.status` writes it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Measured => "measured",
        }
    }
}

/// A burst of creations the sampler follows: from the first sample that sees one in flight to the
/// first that sees none.
#[derive(Clone, Copy, Debug)]
struct Burst {
    base: u64,
    peak: u64,
    most: u32,
    ended_before: u64,
}

/// What only the sampler writes: the burst followed, the samples per creation, and the scratch
/// their p95 is read in — both made at the first window, of `measure_window` places.
struct Measure {
    burst: Option<Burst>,
    samples: Vec<u64>,
    scratch: Vec<u64>,
    next: usize,
    filled: usize,
}

/// The bound of memory.
pub(crate) struct MemoryBound {
    /// What the facade gave last (`PreparationWindow::set_memory`): the pressure, by its rank;
    /// the memory allowed and the resident memory.
    pressure: AtomicU8,
    allowed: AtomicU64,
    resident: AtomicU64,
    given: AtomicBool,
    /// The estimate of one creation now, and its source.
    estimate: AtomicU64,
    source: AtomicU8,
    /// `task.preparation.creation_bytes`, `creation_floor_bytes`, `measure_window`,
    /// `measure_margin_permille`, `memory_sample_ms` in nanoseconds.
    default_bytes: AtomicU64,
    floor_bytes: AtomicU64,
    window: AtomicU32,
    margin: AtomicU32,
    sample_ns: AtomicU64,
    measure: AtomicRefCell<Measure>,
}

impl MemoryBound {
    pub(super) fn new(config: &PreparationConfig) -> Self {
        Self {
            pressure: AtomicU8::new(rank_of(MemoryPressure::Normal)),
            allowed: AtomicU64::new(0),
            resident: AtomicU64::new(0),
            given: AtomicBool::new(false),
            estimate: AtomicU64::new(config.creation_bytes),
            source: AtomicU8::new(EstimateSource::Default.byte()),
            default_bytes: AtomicU64::new(config.creation_bytes),
            floor_bytes: AtomicU64::new(config.creation_floor_bytes),
            window: AtomicU32::new(config.measure_window),
            margin: AtomicU32::new(config.measure_margin_permille),
            sample_ns: AtomicU64::new(config.memory_sample.0),
            measure: AtomicRefCell::new(Measure {
                burst: None,
                samples: Vec::new(),
                scratch: Vec::new(),
                next: 0,
                filled: 0,
            }),
        }
    }

    pub(super) fn configure(&self, config: &PreparationConfig) {
        self.default_bytes
            .store(config.creation_bytes, Ordering::Relaxed);
        self.floor_bytes
            .store(config.creation_floor_bytes, Ordering::Relaxed);
        self.window.store(config.measure_window, Ordering::Relaxed);
        self.margin
            .store(config.measure_margin_permille, Ordering::Relaxed);
        self.sample_ns
            .store(config.memory_sample.0, Ordering::Relaxed);
        // The estimate never passes the default: a default lowered takes it down at once.
        self.estimate
            .fetch_min(config.creation_bytes, Ordering::AcqRel);
        if self.source() == EstimateSource::Default {
            self.estimate
                .store(config.creation_bytes, Ordering::Release);
        }
    }

    pub(super) fn set_given(&self, pressure: MemoryPressure, allowed: u64, resident: u64) {
        self.pressure.store(rank_of(pressure), Ordering::Relaxed);
        self.allowed.store(allowed, Ordering::Relaxed);
        self.resident.store(resident, Ordering::Relaxed);
        self.given.store(true, Ordering::Release);
    }

    /// The pressure the facade gave last; `normal` before it gave any.
    pub(super) fn pressure(&self) -> MemoryPressure {
        // A word past the last reads as the most pressing.
        let word = usize::from(self.pressure.load(Ordering::Relaxed));
        PRESSURES
            .get(word)
            .copied()
            .unwrap_or(MemoryPressure::Critical)
    }

    /// The estimate of one creation now.
    pub(crate) fn estimate(&self) -> u64 {
        self.estimate.load(Ordering::Acquire)
    }

    /// Its source.
    pub(crate) fn source(&self) -> EstimateSource {
        EstimateSource::from_byte(self.source.load(Ordering::Acquire))
            .unwrap_or(EstimateSource::Default)
    }

    /// `M` (amendment 72 point 6 (c)): the creations the margin `allowed × share / 1000 −
    /// resident` covers, at least one; one at `critical`; no bound before the facade gave the
    /// memory (a tool without a facade, which opens its window itself).
    pub(super) fn admitted_most(&self, share_permille: u32) -> u32 {
        if !self.given.load(Ordering::Acquire) {
            return u32::MAX;
        }
        if self.pressure() == MemoryPressure::Critical {
            return 1;
        }
        let allowed = self.allowed.load(Ordering::Relaxed);
        let budget =
            u64::try_from(u128::from(allowed) * u128::from(share_permille) / u128::from(PERMILLE))
                .unwrap_or(u64::MAX);
        let margin = budget.saturating_sub(self.resident.load(Ordering::Relaxed));
        let estimate = self.estimate().max(1);
        t3dd_base::noise::saturated_u32_of(margin / estimate).max(1)
    }
}

/// Fixed (structure): every pressure, in the order of their words.
const PRESSURES: &[MemoryPressure] = &[
    MemoryPressure::Normal,
    MemoryPressure::Warning,
    MemoryPressure::Critical,
];

/// The word of a pressure: its place in `PRESSURES`.
fn rank_of(pressure: MemoryPressure) -> u8 {
    let at = PRESSURES
        .iter()
        .position(|each| *each == pressure)
        .unwrap_or(PRESSURES.len() - 1);
    u8::try_from(at).unwrap_or(u8::MAX)
}

/// The task of the timer of the samples.
static SAMPLE: TaskKind = TaskKind {
    name: "task.preparation.memory_sample",
    run: sample_task,
};

/// Whether this system measures the cost of a creation in the resident memory of the process:
/// not under the systems of Apple, whose compilation runs in a service of the system.
const MEASURES_HERE: bool = !cfg!(target_vendor = "apple");

/// Arms the timer of the samples at the first opening of a window, where a creation is measured
/// here: off the frame.
pub(super) fn arm_sampler(shared: &Shared) {
    if !MEASURES_HERE {
        return;
    }
    let bound = &shared.preparation.memory;
    {
        // The places of the samples, made at the first window, off the frame: never per sample.
        if let Ok(mut measure) = bound.measure.try_borrow_mut() {
            let window = usize::try_from(bound.window.load(Ordering::Relaxed)).unwrap_or(0);
            if measure.samples.len() != window {
                measure.samples = vec![0; window];
                measure.scratch = Vec::with_capacity(window);
                measure.next = 0;
                measure.filled = 0;
            }
            measure.burst = None;
        }
    }
    let period = t3dd_base::NanoDuration(bound.sample_ns.load(Ordering::Relaxed).max(1));
    let armed = crate::timer::arm_timer(
        shared,
        TimerSpec {
            name: SAMPLE.name,
            module: crate::commands::TASK_MODULE,
            kind: &SAMPLE,
            payload: TaskPayload::default(),
            first_due: shared.clock.now(),
            period: Some(period),
            tolerance_ns: None,
        },
        None,
    );
    match armed {
        Ok(timer) => *lock(&shared.preparation.sampler) = Some(timer),
        Err(refused) => t3dd_journal::journal!(
            warn,
            "task",
            "the samples of memory of the window of preparation were not armed: {}",
            refused.to_string()
        ),
    }
}

/// Disarms the timer of the samples, at the close of the last opening or at the stop.
pub(super) fn disarm_sampler(shared: &Shared) {
    if let Some(timer) = lock(&shared.preparation.sampler).take() {
        let _ = crate::timer::disarm_timer(shared, timer, None);
    }
}

/// One sample: what the resident memory says while creations are in flight.
fn sample_task(ctx: &TaskContext<'_>, _payload: TaskPayload) {
    sample(ctx.shared);
}

/// One sample on `shared`; a burst ended gives its samples per creation, and the estimate is
/// read again once `measure_window` were taken.
pub(crate) fn sample(shared: &Shared) {
    let state = &shared.preparation;
    let bound = &state.memory;
    let Ok(mut measure) = bound.measure.try_borrow_mut() else {
        return;
    };
    let in_flight = state.in_flight.load(Ordering::Acquire);
    let loading = state.rule() == Some(HelperSet::LoadingScreen);
    match measure.burst {
        None if in_flight > 0 => {
            // The reset of the peak takes the lock of writing of the space of addresses: at the
            // screen of loading only, never in play (amendment 72 point 6 (b)).
            if loading {
                reset_peak();
            }
            let resident = resident_now().unwrap_or(0);
            measure.burst = Some(Burst {
                base: resident,
                peak: resident,
                most: in_flight,
                ended_before: state.ended.load(Ordering::Acquire),
            });
        }
        None => {}
        Some(mut burst) => {
            burst.peak = burst.peak.max(peak_now().unwrap_or(burst.peak));
            burst.most = burst.most.max(in_flight);
            if in_flight > 0 {
                measure.burst = Some(burst);
                return;
            }
            measure.burst = None;
            let ended = state.ended.load(Ordering::Acquire) - burst.ended_before;
            let per = burst.peak.saturating_sub(burst.base) / u64::from(burst.most.max(1));
            let room = measure.samples.len();
            if room == 0 {
                return;
            }
            let held = &mut *measure;
            for _ in 0..ended.min(u64::try_from(room).unwrap_or(u64::MAX)) {
                push_sliding(&mut held.samples, &mut held.next, &mut held.filled, per);
            }
            if held.filled == room {
                held.scratch.clear();
                held.scratch.extend_from_slice(&held.samples);
                if let Some(p95) = p95_of(&mut held.scratch) {
                    lower_the_estimate(bound, p95);
                }
                drop(measure);
                // `M` read again on the new estimate.
                super::refresh(shared);
            }
        }
    }
}

/// Puts `value` in the sliding window `samples` (not empty), over its oldest once full.
pub(super) fn push_sliding<T>(samples: &mut [T], next: &mut usize, filled: &mut usize, value: T) {
    let room = samples.len();
    samples[*next] = value;
    *next = (*next + 1) % room;
    *filled = (*filled + 1).min(room);
}

/// The p95 of `values`, sorted in place by a selection; `None` when empty.
pub(super) fn p95_of<T: Copy + Ord>(values: &mut [T]) -> Option<T> {
    let last = values.len().checked_sub(1)?;
    let at = usize::try_from(u64::try_from(last).unwrap_or(u64::MAX) * P95_PERMILLE / PERMILLE)
        .unwrap_or(last)
        .min(last);
    Some(*values.select_nth_unstable(at).1)
}

/// Fixed (math): the 95th percentile, in thousandths.
const P95_PERMILLE: u64 = 950;

/// The estimate from the p95 `p95` measured: with its margin, at least its floor, never past the
/// default — the measure only lowers the bound (amendment 72 point 6 (b)).
fn lower_the_estimate(bound: &MemoryBound, p95: u64) {
    let margin = u64::from(bound.margin.load(Ordering::Relaxed));
    let with_margin =
        u64::try_from(u128::from(p95) * u128::from(PERMILLE + margin) / u128::from(PERMILLE))
            .unwrap_or(u64::MAX);
    let floor = bound.floor_bytes.load(Ordering::Relaxed);
    let default = bound.default_bytes.load(Ordering::Relaxed);
    let estimate = with_margin.max(floor).min(default);
    bound.estimate.store(estimate, Ordering::Release);
    bound
        .source
        .store(EstimateSource::Measured.byte(), Ordering::Release);
}

/// The resident memory of the process now.
fn resident_now() -> Option<u64> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        status_field(STATUS_RESIDENT)
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    {
        t3dd_alloc::resident_bytes()
    }
}

/// The peak of the resident memory since its last reset, where the system keeps one; else the
/// resident memory now, which the sampler keeps the most of.
fn peak_now() -> Option<u64> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        status_field(STATUS_PEAK)
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    {
        t3dd_alloc::resident_bytes()
    }
}

/// Fixed (format): the line of the high water mark of the resident memory in `/proc/self/status`.
#[cfg(any(target_os = "linux", target_os = "android"))]
const STATUS_PEAK: &str = "VmHWM:";
/// Fixed (format): the line of the resident memory in `/proc/self/status`.
#[cfg(any(target_os = "linux", target_os = "android"))]
const STATUS_RESIDENT: &str = "VmRSS:";
/// Fixed (format): the unit `/proc/self/status` writes its sizes in, kibibytes.
#[cfg(any(target_os = "linux", target_os = "android"))]
const STATUS_UNIT_BYTES: u64 = 1024;
/// Fixed (format): what resets the high water mark, written to `/proc/self/clear_refs`.
#[cfg(any(target_os = "linux", target_os = "android"))]
const RESET_PEAK: &[u8] = b"5";

/// A size of `/proc/self/status`, in bytes. Off the frame: a task of service.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn status_field(name: &str) -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = text.lines().find(|line| line.starts_with(name))?;
    let kib: u64 = line[name.len()..].split_whitespace().next()?.parse().ok()?;
    Some(kib * STATUS_UNIT_BYTES)
}

/// Tests only: the resets of the high water mark asked.
#[cfg(test)]
pub(crate) static RESETS: AtomicU32 = AtomicU32::new(0);

/// Resets the high water mark of the resident memory: at the screen of loading only.
fn reset_peak() {
    #[cfg(test)]
    RESETS.fetch_add(1, Ordering::AcqRel);
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        let _ = std::fs::write("/proc/self/clear_refs", RESET_PEAK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The measured peak only lowers the bound: its p95 with the margin, at least the floor,
    /// never past the default (`measured_peak_only_lowers_the_bound`).
    #[test]
    fn measured_peak_only_lowers_the_bound() {
        let config = crate::participant::SchedulerConfig::default().preparation;
        let bound = MemoryBound::new(&config);
        let default = bound.estimate();
        // A measure above the default does not raise it.
        lower_the_estimate(&bound, default.saturating_mul(4));
        assert_eq!(bound.estimate(), default);
        // A measure below lowers it, with its margin, to its floor at the least.
        lower_the_estimate(&bound, 1);
        assert_eq!(bound.estimate(), config.creation_floor_bytes);
        let mid = config.creation_floor_bytes * 2;
        lower_the_estimate(&bound, mid);
        let with_margin = mid + mid * u64::from(config.measure_margin_permille) / PERMILLE;
        assert_eq!(bound.estimate(), with_margin.min(default));
        assert_eq!(bound.source(), EstimateSource::Measured);
        // Fault planted: a bound that would take the measure as it is, above the default.
        assert!(bound.estimate() <= default);
    }

    /// `M` is at least one; one at `critical`; none before the facade gave the memory.
    #[test]
    fn the_margin_gives_the_creations_admitted() {
        let config = crate::participant::SchedulerConfig::default().preparation;
        let bound = MemoryBound::new(&config);
        assert_eq!(bound.admitted_most(500), u32::MAX);
        let gib = 1 << 30;
        // 32 GiB allowed, half for the creations, 2 GiB each: eight.
        bound.set_given(MemoryPressure::Normal, 32 * gib, 0);
        assert_eq!(bound.admitted_most(500), 8);
        // 4 GiB: one.
        bound.set_given(MemoryPressure::Normal, 4 * gib, 0);
        assert_eq!(bound.admitted_most(500), 1);
        bound.set_given(MemoryPressure::Critical, 32 * gib, 0);
        assert_eq!(bound.admitted_most(500), 1);
    }

    #[test]
    fn p95_reads_the_high_tail() {
        let mut values: Vec<u64> = (1..=100).collect();
        assert_eq!(p95_of(&mut values), Some(95));
        assert_eq!(p95_of::<u64>(&mut []), None);
    }
}
