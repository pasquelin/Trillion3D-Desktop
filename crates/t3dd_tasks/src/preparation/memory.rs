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
use t3dd_base::sync::MutexThroughPoison;

use t3dd_base::PERMILLE;

use super::{HelperSet, PreparationConfig};
use crate::fixed::{TaskKind, TaskPayload};
use crate::participant::{Shared, TaskContext};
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
    /// The resident memory at its start, and the most it read since.
    resident_base: u64,
    resident_most: u64,
    /// The high water mark at its start and last, where the system keeps one.
    peak_base: Option<u64>,
    peak_last: Option<u64>,
    /// The most creations in flight together.
    most: u32,
    /// The creations ended before it.
    ended_before: u64,
    /// A reading went missing: the burst gives nothing.
    spoiled: bool,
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
    /// Tests only: the resets of the high water mark asked, by this bound alone.
    #[cfg(test)]
    pub(crate) resets: AtomicU32,
    /// Tests only: the sampler armed whatever the system.
    #[cfg(test)]
    pub(crate) measure_in_tests: AtomicBool,
}

impl MemoryBound {
    pub(super) fn new(config: &PreparationConfig) -> Self {
        Self {
            pressure: AtomicU8::new(MemoryPressure::Normal.code()),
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
            #[cfg(test)]
            resets: AtomicU32::new(0),
            #[cfg(test)]
            measure_in_tests: AtomicBool::new(false),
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
        self.pressure.store(pressure.code(), Ordering::Relaxed);
        self.allowed.store(allowed, Ordering::Relaxed);
        self.resident.store(resident, Ordering::Relaxed);
        self.given.store(true, Ordering::Release);
    }

    /// The pressure the facade gave last; `normal` before it gave any.
    pub(super) fn pressure(&self) -> MemoryPressure {
        MemoryPressure::from_code(self.pressure.load(Ordering::Relaxed))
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

/// The task of the timer of the samples.
static SAMPLE: TaskKind = TaskKind {
    name: "task.preparation.memory_sample",
    run: sample_task,
};

/// Whether this system measures the cost of a creation in the resident memory of the process:
/// not under the systems of Apple, whose compilation runs in a service of the system.
const MEASURES_HERE: bool = !cfg!(target_vendor = "apple");

/// Whether a creation is measured here: `MEASURES_HERE`, or, in a test, where the test asks it —
/// a system of Apple tries the sampler too.
fn measures_here(shared: &Shared) -> bool {
    #[cfg(test)]
    if shared
        .preparation
        .memory
        .measure_in_tests
        .load(Ordering::Acquire)
    {
        return true;
    }
    #[cfg(not(test))]
    let _ = shared;
    MEASURES_HERE
}

/// Makes the places of the samples at the opening of a window, where a creation is measured here:
/// off the frame, never per sample.
pub(super) fn prepare_samples(shared: &Shared) {
    if !measures_here(shared) {
        return;
    }
    let bound = &shared.preparation.memory;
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

/// A burst begins — the creations in flight went from none to one —: the timer of the samples is
/// armed, while a window is open, where a creation is measured here (D16: it runs only while a
/// burst does). The decision is taken under the lock of the timer, the window read again there,
/// so that a close or the end of a burst at the same moment never leaves a timer armed for
/// nothing, nor arms a second one. Off the image: a take of the shelf of preparation.
pub(super) fn burst_begins(shared: &Shared) {
    if !measures_here(shared) {
        return;
    }
    let state = &shared.preparation;
    let mut held = state.sampler.locked();
    if held.is_some() || !state.window_open() {
        return;
    }
    let bound = &state.memory;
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
        Ok(timer) => *held = Some(timer),
        Err(refused) => t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the samples of memory of the window of preparation were not armed: {}",
            refused.to_string()
        ),
    }
}

/// Disarms the timer of the samples, under its lock, when `ended` says so there: the close of the
/// last opening, the stop, the end of a burst.
fn disarm_when(shared: &Shared, ended: impl FnOnce() -> bool) {
    let mut held = shared.preparation.sampler.locked();
    if !ended() {
        return;
    }
    if let Some(timer) = held.take() {
        let _ = crate::timer::disarm_timer(shared, timer, None);
    }
}

/// Disarms the timer of the samples: the close of the last opening — the window read again under
/// its lock —, or the stop.
pub(super) fn disarm_sampler(shared: &Shared) {
    disarm_when(shared, || {
        !shared.preparation.window_open() || shared.stopping.load(Ordering::Acquire)
    });
}

/// One sample: what the resident memory says while creations are in flight.
fn sample_task(ctx: &TaskContext<'_>, _payload: TaskPayload) {
    sample(ctx.shared);
}

/// One sample on `shared`; a burst ended gives its samples per creation, the estimate read again
/// once `measure_window` were taken, and the timer disarmed until the next burst.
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
                reset_peak(bound);
            }
            // A reading missing: no burst measured, rather than a rise of nothing counted.
            measure.burst = read_status().map(|(resident, peak)| Burst {
                resident_base: resident,
                resident_most: resident,
                peak_base: peak,
                peak_last: peak,
                most: in_flight,
                ended_before: state.ended.load(Ordering::Acquire),
                spoiled: false,
            });
        }
        None => {
            drop(measure);
            disarm_when(shared, || state.in_flight.load(Ordering::SeqCst) == 0);
        }
        Some(mut burst) => {
            match read_status() {
                Some((resident, peak)) => {
                    burst.resident_most = burst.resident_most.max(resident);
                    burst.peak_last = peak.or(burst.peak_last);
                }
                None => burst.spoiled = true,
            }
            burst.most = burst.most.max(in_flight);
            if in_flight > 0 {
                measure.burst = Some(burst);
                return;
            }
            measure.burst = None;
            let lowered = burst_ended(
                bound,
                &mut measure,
                &burst,
                state.ended.load(Ordering::Acquire),
            );
            drop(measure);
            disarm_when(shared, || state.in_flight.load(Ordering::SeqCst) == 0);
            if lowered {
                // `M` read again on the new estimate.
                super::refresh(shared);
            }
        }
    }
}

/// A burst ended: its rise per creation, one sample per creation ended in it; whether the
/// estimate was read again. A burst with a reading missing gives nothing.
fn burst_ended(bound: &MemoryBound, measure: &mut Measure, burst: &Burst, ended_now: u64) -> bool {
    if burst.spoiled {
        return false;
    }
    let ended = ended_now - burst.ended_before;
    // In play under Linux and Android the high water mark is not reset: its rise over the burst
    // counts, beside the most the resident memory rose (amendment 76 point 9 (a)).
    let peak_rise = match (burst.peak_base, burst.peak_last) {
        (Some(base), Some(last)) => last.saturating_sub(base),
        _ => 0,
    };
    let rise = peak_rise.max(burst.resident_most.saturating_sub(burst.resident_base));
    let per = rise / u64::from(burst.most.max(1));
    let room = measure.samples.len();
    if room == 0 {
        return false;
    }
    for _ in 0..ended.min(u64::try_from(room).unwrap_or(u64::MAX)) {
        push_sliding(
            &mut measure.samples,
            &mut measure.next,
            &mut measure.filled,
            per,
        );
    }
    if measure.filled < room {
        return false;
    }
    measure.scratch.clear();
    measure.scratch.extend_from_slice(&measure.samples);
    let Some(p95) = p95_of(&mut measure.scratch) else {
        return false;
    };
    lower_the_estimate(bound, p95);
    true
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

/// The resident memory of the process now, and the high water mark of it the system keeps since
/// its last reset (Linux, Android; none elsewhere): one reading.
fn read_status() -> Option<(u64, Option<u64>)> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        let (resident, peak) = read_proc_status()?;
        Some((resident?, peak))
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    {
        t3dd_alloc::resident_bytes().map(|resident| (resident, None))
    }
}

/// Fixed (format): the line of the high water mark of the resident memory in `/proc/self/status`.
#[cfg(any(target_os = "linux", target_os = "android", test))]
const STATUS_PEAK: &[u8] = b"VmHWM:";
/// Fixed (format): the line of the resident memory in `/proc/self/status`.
#[cfg(any(target_os = "linux", target_os = "android", test))]
const STATUS_RESIDENT: &[u8] = b"VmRSS:";
/// Fixed (format): the unit `/proc/self/status` writes its sizes in, kibibytes.
#[cfg(any(target_os = "linux", target_os = "android", test))]
const STATUS_UNIT_BYTES: u64 = 1024;
/// Fixed (format): what resets the high water mark, written to `/proc/self/clear_refs`.
#[cfg(any(target_os = "linux", target_os = "android"))]
const RESET_PEAK: &[u8] = b"5";
/// Fixed (structure): the bytes of `/proc/self/status` read, on the stack: its lines of the memory
/// come within its first kibibytes.
#[cfg(any(target_os = "linux", target_os = "android"))]
const STATUS_BYTES: usize = 4096;

/// `/proc/self/status`, read once into a buffer of fixed size: the resident memory and its high
/// water mark, in bytes. Off the image: a task of service; nothing allocated.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn read_proc_status() -> Option<(Option<u64>, Option<u64>)> {
    use std::io::Read as _;
    let mut file = std::fs::File::open("/proc/self/status").ok()?;
    let mut bytes = [0_u8; STATUS_BYTES];
    let mut read = 0;
    while read < bytes.len() {
        match file.read(&mut bytes[read..]) {
            Ok(0) => break,
            Ok(more) => read += more,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    Some(parse_status(&bytes[..read]))
}

/// The resident memory and its high water mark a text of `/proc/self/status` writes, in bytes.
#[cfg(any(target_os = "linux", target_os = "android", test))]
fn parse_status(text: &[u8]) -> (Option<u64>, Option<u64>) {
    let field = |name: &[u8]| {
        text.split(|byte| *byte == b'\n')
            .find_map(|line| line.strip_prefix(name))
            .and_then(|rest| {
                let digits = rest.trim_ascii_start();
                let end = digits
                    .iter()
                    .position(|byte| !byte.is_ascii_digit())
                    .unwrap_or(digits.len());
                let kib: u64 = core::str::from_utf8(&digits[..end]).ok()?.parse().ok()?;
                kib.checked_mul(STATUS_UNIT_BYTES)
            })
    };
    (field(STATUS_RESIDENT), field(STATUS_PEAK))
}

/// Resets the high water mark of the resident memory: at the screen of loading only.
fn reset_peak(bound: &MemoryBound) {
    #[cfg(test)]
    bound.resets.fetch_add(1, Ordering::AcqRel);
    #[cfg(not(test))]
    let _ = bound;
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
    /// Fault planted: a bound that took the measure as it is, above the default.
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
    /// Fault planted: a bound counted on the memory allowed alone, without the share, would admit
    /// sixteen creations on 32 GiB.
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

    /// `/proc/self/status` read: the resident memory and its high water mark in bytes, a line
    /// missing missing (amendment 76 point 9 (e)).
    /// Fault planted: the peak said in place of the resident memory.
    #[test]
    fn the_status_gives_resident_and_peak() {
        let text = b"Name:\tt3dd\nVmPeak:\t  900 kB\nVmHWM:\t     512 kB\nVmRSS:\t     256 kB\n";
        assert_eq!(parse_status(text), (Some(256 * 1024), Some(512 * 1024)));
        assert_eq!(parse_status(b"VmRSS:\t 1 kB\n"), (Some(1024), None));
        assert_eq!(parse_status(b"VmRSS: x kB\n"), (None, None));
    }

    /// A burst whose high water mark was not reset counts its rise, beside the most the resident
    /// memory rose; a burst with a reading missing gives nothing (amendment 76 point 9 (a), (b)).
    /// Fault planted: the rise of the resident memory taken in place of that of the peak, 100 MiB
    /// per creation.
    #[test]
    fn a_burst_counts_the_rise_of_the_peak_and_drops_a_missing_reading() {
        let config = crate::participant::SchedulerConfig::default().preparation;
        let bound = MemoryBound::new(&config);
        let mut measure = Measure {
            burst: None,
            samples: vec![0; 1],
            scratch: Vec::with_capacity(1),
            next: 0,
            filled: 0,
        };
        let mib = 1_u64 << 20;
        let burst = Burst {
            resident_base: 100 * mib,
            resident_most: 300 * mib,
            peak_base: Some(400 * mib),
            peak_last: Some(1000 * mib),
            most: 2,
            ended_before: 0,
            spoiled: false,
        };
        assert!(burst_ended(&bound, &mut measure, &burst, 1));
        // The rise of the peak, 600 MiB over two creations, not the 200 MiB the resident rose.
        assert_eq!(measure.samples[0], 300 * mib);
        let spoiled = Burst {
            spoiled: true,
            ..burst
        };
        measure.samples[0] = 0;
        assert!(!burst_ended(&bound, &mut measure, &spoiled, 2));
        assert_eq!(
            measure.samples[0], 0,
            "a burst with a reading missing gave a sample"
        );
    }

    /// The 95th centile of the samples. Fault planted: the median read in place of the high tail.
    #[test]
    fn p95_reads_the_high_tail() {
        let mut values: Vec<u64> = (1..=100).collect();
        assert_eq!(p95_of(&mut values), Some(95));
        assert_eq!(p95_of::<u64>(&mut []), None);
    }
}
