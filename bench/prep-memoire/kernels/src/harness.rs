//! What every part shares: the settings given by the command, the pseudo-random draws, the
//! samples bounded by time, the records of the cases, the rounds that interleave the cases of a
//! group, and the histogram of single timings.

use serde_json::{Map, Value, json};
use std::fmt::Write;
use std::hint::black_box;
use std::sync::Barrier;
use std::time::{Duration, Instant};

/// The settings of a launch, as the command wrote them (a JSON object, keys in lower case).
pub struct Params {
    values: Map<String, Value>,
}

impl Params {
    pub fn new(values: Map<String, Value>) -> Self {
        Self { values }
    }

    pub fn text(&self, key: &str) -> Result<&str, String> {
        self.values
            .get(key)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("setting '{key}' missing or not text"))
    }

    pub fn whole(&self, key: &str) -> Result<u64, String> {
        self.values
            .get(key)
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("setting '{key}' missing or not a whole number"))
    }

    /// A yes or no.
    pub fn flag(&self, key: &str) -> Result<bool, String> {
        self.values
            .get(key)
            .and_then(Value::as_bool)
            .ok_or_else(|| format!("setting '{key}' missing or not true or false"))
    }

    /// A number, whole or not.
    pub fn number(&self, key: &str) -> Result<f64, String> {
        self.values
            .get(key)
            .and_then(Value::as_f64)
            .ok_or_else(|| format!("setting '{key}' missing or not a number"))
    }

    /// A whole number used as a count or a size in memory.
    pub fn size(&self, key: &str) -> Result<usize, String> {
        usize::try_from(self.whole(key)?).map_err(|_| format!("setting '{key}' too large"))
    }

    fn list(&self, key: &str) -> Result<&[Value], String> {
        self.values
            .get(key)
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .ok_or_else(|| format!("setting '{key}' missing or not a list"))
    }

    pub fn sizes(&self, key: &str) -> Result<Vec<usize>, String> {
        self.list(key)?
            .iter()
            .map(|v| {
                v.as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or_else(|| format!("setting '{key}': not a whole number"))
            })
            .collect()
    }

    pub fn names(&self, key: &str) -> Result<Vec<String>, String> {
        self.list(key)?
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("setting '{key}': not text"))
            })
            .collect()
    }

    pub fn millis(&self, key: &str) -> Result<Duration, String> {
        Ok(Duration::from_millis(self.whole(key)?))
    }

    pub fn as_json(&self) -> Value {
        Value::Object(self.values.clone())
    }
}

/// SplitMix64: the same draws on every machine for a seed and a label.
pub struct Rng(u64);

impl Rng {
    /// A stream of its own for `label`: the seed mixed with the bytes of the label.
    pub fn new(seed: u64, label: &str) -> Self {
        let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
        for byte in label.bytes() {
            state = (state ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3);
        }
        Self(state)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A draw in `0..bound` (`bound` at least 1); the small bias of the modulo does not matter
    /// for an order or a choice of keys.
    pub fn below(&mut self, bound: usize) -> usize {
        // `bound` fits in u64 on every target this bench builds for; the remainder is below it.
        (self.next() % bound.max(1) as u64) as usize
    }

    /// The numbers `0..n` in a shuffled order.
    pub fn permutation(&mut self, n: usize) -> Vec<usize> {
        let mut order: Vec<usize> = (0..n).collect();
        for k in (1..n).rev() {
            order.swap(k, self.below(k + 1));
        }
        order
    }
}

/// `into` made `from` taken in `order`: the keys of a shuffled lookup laid out before its timing,
/// so that the timed loop reads them in turn rather than each through a random index (a cost
/// that the lookups of absent keys would not pay). `into` keeps its storage.
pub fn laid_out<K: Copy>(from: &[K], order: &[usize], into: &mut Vec<K>) {
    into.clear();
    into.extend(order.iter().map(|&i| from[i]));
}

/// Runs `step` until `duration` has passed (at least once); returns nothing: a warm-up.
pub fn warm(duration: Duration, mut step: impl FnMut() -> u64) {
    let start = Instant::now();
    loop {
        black_box(step());
        if start.elapsed() >= duration {
            break;
        }
    }
}

/// One sample bounded by time: `step` runs until `duration` has passed (at least once); each
/// call returns the operations it did. The sample is the elapsed time divided by the
/// operations, in nanoseconds; it comes with the operations, over which the step of the clock
/// gives its resolution ([`Record::timed_samples`]).
pub fn sample(duration: Duration, mut step: impl FnMut() -> u64) -> (f64, u64) {
    let start = Instant::now();
    let mut done = 0u64;
    loop {
        done += step();
        let elapsed = start.elapsed();
        if elapsed >= duration {
            let done = done.max(1);
            return (elapsed.as_nanos() as f64 / done as f64, done);
        }
    }
}

/// The bytes [`OwnLine`] aligns to: the cache line of the Apple chips of the reference machine
/// (`hw.cachelinesize` reads 128 on the M2 Max). A constant of the type, not a setting: an
/// alignment is fixed at compile time (`repr(align)` takes a literal, which a test ties to this
/// value). A launch that runs the loads which rely on it reads the line of its machine and
/// refuses one wider than this ([`check_own_lines`]).
pub const LINE_BYTES: usize = 128;

/// A value on cache lines of its own: aligned to [`LINE_BYTES`], so its size is a multiple of
/// it and no other value of a slice of them shares one of its lines. What one thread writes in a
/// load timed beside other threads lives in one (the producers of G, the workers of B), so that
/// no write of a thread invalidates a line another reads.
#[derive(Default)]
#[repr(align(128))]
pub struct OwnLine<T>(pub T);

impl<T> std::ops::Deref for OwnLine<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> std::ops::DerefMut for OwnLine<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

/// Each of `values` in an [`OwnLine`].
pub fn own_lines<T>(values: impl IntoIterator<Item = T>) -> Vec<OwnLine<T>> {
    values.into_iter().map(OwnLine).collect()
}

/// The cache line of this machine, in bytes, when it is not wider than [`LINE_BYTES`]; an error
/// otherwise, or when it cannot be read: the loads that put what each thread writes in an
/// [`OwnLine`] would then share lines between threads.
pub fn check_own_lines(machine_line: &Result<u64, String>) -> Result<u64, String> {
    let line = machine_line.clone()?;
    if line > LINE_BYTES as u64 {
        return Err(format!(
            "the cache line of this machine is {line} bytes, wider than the {LINE_BYTES} the \
             loads of B and G align what each thread writes to: their threads would share lines"
        ));
    }
    Ok(line)
}

/// Whether every value of type `T` starts on a line of [`LINE_BYTES`] and fills whole lines, so
/// that no two of a slice, nor a value and its neighbour in a struct, share one: its alignment
/// is the line, its size a multiple of it. For the tests of the loads, read from the type alone.
#[cfg(test)]
pub fn alone_on_lines<T>() -> bool {
    align_of::<T>() == LINE_BYTES && size_of::<T>().is_multiple_of(LINE_BYTES)
}

/// [`alone_on_lines`] for the type of the values of `values`, which a load built: for its tests.
#[cfg(test)]
pub fn each_alone<T>(_values: &[T]) -> bool {
    alone_on_lines::<T>()
}

/// Whether, of three values of type `T` side by side in a slice, two share a line whatever the
/// address of the slice: so when a value's size is not a whole number of lines, since the two
/// boundaries between them, one value apart, cannot then both fall on the start of a line, and
/// the line that holds the other holds the end of one value and the start of the next. For the
/// tests of the loads.
#[cfg(test)]
pub fn neighbours_share_a_line<T>() -> bool {
    !size_of::<T>().is_multiple_of(LINE_BYTES)
}

/// Runs `body` on `n` threads started together, each given its index and a barrier shared by
/// all; the results in the order of the indices.
pub fn on_threads<T: Send>(
    n: usize,
    body: impl Fn(usize, &Barrier) -> T + Sync,
) -> Result<Vec<T>, String> {
    let barrier = Barrier::new(n);
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..n)
            .map(|t| {
                let (barrier, body) = (&barrier, &body);
                scope.spawn(move || body(t, barrier))
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .map_err(|_| "a thread of the load panicked".to_owned())
            })
            .collect()
    })
}

/// The part `index` of `total` split over `parts`: the first parts take one more when it does
/// not divide.
pub fn split(total: usize, parts: usize, index: usize) -> usize {
    let parts = parts.max(1);
    total / parts + usize::from(index < total % parts)
}

/// What the bench learns of one case in one launch.
pub struct Record {
    pub id: String,
    pub part: &'static str,
    pub candidate: String,
    pub params: Value,
    metrics: Map<String, Value>,
    info: Vec<Value>,
}

impl Record {
    pub fn new(part: &'static str, candidate: &str, params: Value) -> Self {
        let mut id = format!("{part}/{candidate}");
        if let Some(map) = params.as_object() {
            for (key, value) in map {
                // Writing into a String cannot fail.
                let _ = write!(id, "/{key}={value}");
            }
        }
        Self {
            id,
            part,
            candidate: candidate.to_owned(),
            params,
            metrics: Map::new(),
            info: Vec::new(),
        }
    }

    /// The list `kind` of the metric `name`, made empty in `unit` at its first use.
    fn metric(&mut self, name: &str, unit: &str, kind: &str) -> Option<&mut Vec<Value>> {
        self.metrics
            .entry(name.to_owned())
            .or_insert_with(|| json!({ "unit": unit, kind: [] }))[kind]
            .as_array_mut()
    }

    /// Appends samples to the metric `name`, in `unit`.
    pub fn samples(&mut self, name: &str, unit: &str, values: &[f64]) {
        if let Some(list) = self.metric(name, unit, "samples") {
            list.extend(values.iter().map(|v| json!(v)));
        }
    }

    /// Appends samples bounded by time to the metric `name`, in `unit`, each given with the
    /// operations it held ([`sample`]); its resolution is that of the coarsest sample: `step`,
    /// the step of the clock in `unit`, over the fewest operations.
    pub fn timed_samples(&mut self, name: &str, unit: &str, taken: &[(f64, u64)], step: f64) {
        let values: Vec<f64> = taken.iter().map(|&(value, _)| value).collect();
        self.samples(name, unit, &values);
        if let Some(fewest) = taken.iter().map(|&(_, ops)| ops).min() {
            self.resolution(name, step / fewest as f64);
        }
    }

    /// Adds the counts of `histogram` to the metric `name`, in nanoseconds.
    pub fn histogram(&mut self, name: &str, histogram: &Histogram) {
        if let Some(list) = self.metric(name, "ns", "histogram") {
            list.extend(histogram.buckets());
        }
    }

    /// The resolution of the metric `name`, in its unit: the step of the clock divided by the
    /// operations one timing holds; the largest given over the rounds, the coarsest sample's.
    /// The command writes no ratio for a median at or below it.
    pub fn resolution(&mut self, name: &str, value: f64) {
        if let Some(metric) = self.metrics.get_mut(name) {
            let coarsest = metric["resolution"]
                .as_f64()
                .map_or(value, |kept| kept.max(value));
            metric["resolution"] = json!(coarsest);
        }
    }

    /// A fact of this launch that is not a sample (a reading, a count, a check).
    pub fn note(&mut self, value: Value) {
        self.info.push(value);
    }

    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "part": self.part,
            "candidate": self.candidate,
            "params": self.params,
            "metrics": self.metrics,
            "info": self.info,
        })
    }
}

/// A case of a group: called once per round, with the round's index; it adds its samples to
/// its record.
pub type Job<'a> = Box<dyn FnMut(&mut Record, usize) -> Result<(), String> + 'a>;

/// Runs the cases of a group in `rounds` rounds, each case once per round, in an order shuffled
/// at every round from `order_seed`: a drift of the machine during the group falls on every
/// case, not on one.
pub fn interleave(
    rounds: usize,
    order_seed: u64,
    label: &str,
    mut cases: Vec<(Record, Job<'_>)>,
) -> Result<Vec<Record>, String> {
    let mut shuffle = Rng::new(order_seed, label);
    for round in 0..rounds {
        for k in shuffle.permutation(cases.len()) {
            let (record, job) = &mut cases[k];
            eprintln!("prep-memoire-kernels: round {round}: {}", record.id);
            job(record, round)?;
        }
    }
    Ok(cases.into_iter().map(|(record, _)| record).collect())
}

/// A histogram of single durations in nanoseconds: exact below 1 024 ns, then 64 buckets per
/// power of two (a relative step under 1.6 %). Its storage is allocated once, before any
/// timing.
///
/// Its resolution and extent are constants of the bench, not settings (README.md, « Restent
/// des constantes »): a step under 1.6 % is finer than any gap the questions read (10 % at
/// least), and 2^41 ns (about 36 minutes) is longer than any timing of the bench.
pub struct Histogram {
    counts: Vec<u64>,
}

const EXACT_BITS: u32 = 10;
const EXACT_BELOW: u64 = 1 << EXACT_BITS;
const SUB_BITS: u32 = 6;
const SUB_BUCKETS: u64 = 1 << SUB_BITS;
/// The power of two of the last bucket: a duration of 2^41 ns or more is counted in it.
const HIGHEST_BIT: u32 = 40;

impl Histogram {
    pub fn new() -> Self {
        let len = EXACT_BELOW + u64::from(HIGHEST_BIT - EXACT_BITS + 1) * SUB_BUCKETS;
        // A few thousand buckets: fits in usize.
        Self {
            counts: vec![0; len as usize],
        }
    }

    fn index(ns: u64) -> usize {
        // Longer than the last power of two: counted in the last bucket.
        let ns = ns.min((1 << (HIGHEST_BIT + 1)) - 1);
        if ns < EXACT_BELOW {
            return ns as usize;
        }
        let bit = 63 - ns.leading_zeros();
        let sub = (ns >> (bit - SUB_BITS)) & (SUB_BUCKETS - 1);
        (EXACT_BELOW + u64::from(bit - EXACT_BITS) * SUB_BUCKETS + sub) as usize
    }

    /// The lowest duration of a bucket.
    fn lower(index: usize) -> u64 {
        let i = index as u64;
        if i < EXACT_BELOW {
            return i;
        }
        let bit = (i - EXACT_BELOW) / SUB_BUCKETS + u64::from(EXACT_BITS);
        let sub = (i - EXACT_BELOW) % SUB_BUCKETS;
        (1u64 << bit) + (sub << (bit - u64::from(SUB_BITS)))
    }

    #[inline]
    pub fn add(&mut self, ns: u64) {
        // `index` is below the length the histogram was made with.
        if let Some(count) = self.counts.get_mut(Self::index(ns)) {
            *count += 1;
        }
    }

    pub fn merge(&mut self, other: &Histogram) {
        for (a, b) in self.counts.iter_mut().zip(&other.counts) {
            *a += b;
        }
    }

    pub fn total(&self) -> u64 {
        self.counts.iter().sum()
    }

    /// The bucket that holds the `q` quantile (its rank rounded down), read by [`bucket_value`],
    /// in ns; `None` when the histogram is empty.
    pub fn quantile(&self, q: f64) -> Option<f64> {
        let total = self.total();
        if total == 0 {
            return None;
        }
        let rank = (q * (total - 1) as f64) as u64;
        let mut seen = 0;
        for (i, &n) in self.counts.iter().enumerate() {
            seen += n;
            if seen > rank {
                return Some(bucket_value(Self::lower(i), Self::lower(i + 1)));
            }
        }
        None
    }

    /// The buckets that hold a count, as `[lowest ns, first ns above the bucket, count]`: the
    /// command reads each bucket as [`bucket_value`] does.
    pub fn buckets(&self) -> Vec<Value> {
        self.counts
            .iter()
            .enumerate()
            .filter(|(_, c)| **c > 0)
            .map(|(i, c)| json!([Self::lower(i), Self::lower(i + 1), c]))
            .collect()
    }
}

impl Default for Histogram {
    fn default() -> Self {
        Self::new()
    }
}

/// The value a bucket of a histogram stands for, from `lower` to `upper` (excluded): an exact
/// bucket (one ns wide) is its own value; a wider one, its middle. The command reads the
/// buckets of the output the same way.
pub fn bucket_value(lower: u64, upper: u64) -> f64 {
    if upper.saturating_sub(lower) == 1 {
        lower as f64
    } else {
        (lower + upper) as f64 / 2.0
    }
}

/// The step of `Instant` on this machine, in ns. A duration timed alone is a whole number of
/// steps.
#[derive(Clone, Copy, Debug)]
pub struct ClockStep {
    /// The median over [`CLOCK_PROBES`] probes of the time [`CLOCK_SPAN_STEPS`] successive
    /// changes of the clock span, over the ticks they hold: the true step (41.67 ns on the
    /// reference machine, whose clock ticks at 24 MHz and gives whole nanoseconds, so 41 or 42
    /// between two changes). The one every resolution reads.
    pub median_ns: f64,
    /// The smallest gap seen between two successive changes (41 ns there), the tick the probes
    /// count in: published beside it.
    pub smallest_ns: f64,
}

/// The first reading of the clock that differs from `from`.
fn next_change(from: Instant) -> Instant {
    let mut next = Instant::now();
    while next == from {
        next = Instant::now();
    }
    next
}

/// [`ClockStep`] of this machine; nothing is allocated. First the smallest gap between two
/// changes, over [`CLOCK_PROBES`] pairs: one tick, to the nanosecond below. Then each probe
/// starts on a change and times the [`CLOCK_SPAN_STEPS`] changes that follow; a gap of several
/// ticks (the probe held up by the system, or a reading of the clock slower than a tick) counts
/// as many ([`ticks_in`]), so that a probe's mean is the step whether it saw every tick or not.
pub fn clock_step() -> ClockStep {
    let mut smallest = Duration::MAX;
    for _ in 0..CLOCK_PROBES {
        let edge = next_change(Instant::now());
        smallest = smallest.min(next_change(edge) - edge);
    }
    let tick = smallest.as_nanos() as f64;
    let mut means = [0.0f64; CLOCK_PROBES];
    for mean in &mut means {
        let first = next_change(Instant::now());
        let (mut edge, mut ticks) = (first, 0u64);
        for _ in 0..CLOCK_SPAN_STEPS {
            let next = next_change(edge);
            ticks += ticks_in((next - edge).as_nanos() as f64, tick);
            edge = next;
        }
        *mean = (edge - first).as_nanos() as f64 / ticks.max(1) as f64;
    }
    ClockStep {
        median_ns: median(&mut means),
        smallest_ns: tick,
    }
}

/// The ticks of `tick` ns a gap of `gap` ns between two changes holds: the nearest whole number,
/// at least one. The smallest gap seen is the tick to the nanosecond below (41 for 41.67), which
/// counts right up to some thirty ticks; a gap longer than that, an interruption, is rare enough
/// that the median over the probes does not see it.
fn ticks_in(gap: f64, tick: f64) -> u64 {
    // A count of ticks, small and positive: it fits in u64.
    (gap / tick.max(1.0)).round().max(1.0) as u64
}

/// The median of `values` (the mean of the two middle ones for an even count), sorted in place;
/// NaN when empty.
fn median(values: &mut [f64]) -> f64 {
    values.sort_unstable_by(f64::total_cmp);
    let n = values.len();
    match n {
        0 => f64::NAN,
        _ if n % 2 == 1 => values[n / 2],
        _ => (values[n / 2 - 1] + values[n / 2]) / 2.0,
    }
}

/// Probes that find the step of the clock, and the changes each one times: constants of the
/// probe (README.md, « Restent des constantes »). Each gap counts as the ticks it holds
/// ([`ticks_in`]); when the smallest gap is close to the step, as on the Apple chips (41 ns for
/// 41.67 at 24 MHz), every gap up to some thirty ticks is counted right (a longer one, an
/// interruption, is rare, and the median absorbs it), and the mean of a probe, a span in whole
/// nanoseconds over at least thirty ticks, is right to within 1/30 ns; thirty makes it exact at
/// 24 MHz, where three ticks are 125 whole nanoseconds. A thousand
/// probes give a median that a few interrupted ones do not move, in a few milliseconds.
const CLOCK_PROBES: usize = 1000;
const CLOCK_SPAN_STEPS: u32 = 30;

/// The low byte of `i` (`i` modulo 256), the value a load writes into a block it touches.
pub fn low_byte(i: usize) -> u8 {
    i.to_le_bytes()[0]
}

/// A duration in whole nanoseconds, for a histogram; held at `u64::MAX` beyond it (some 584
/// years).
pub fn whole_nanos(d: Duration) -> u64 {
    u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)
}

/// Mebibytes, for the readings of memory.
pub fn mib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

/// [`mib`] of a reading, NaN where the reading failed.
pub fn mib_or_nan(bytes: Option<u64>) -> f64 {
    bytes.map_or(f64::NAN, mib)
}

/// `a` less `b`, in MiB (a growth: now less before; given back: peak less now); NaN when either
/// reading failed.
pub fn difference_mib(a: Option<u64>, b: Option<u64>) -> f64 {
    mib_or_nan(a) - mib_or_nan(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histogram_buckets_hold_their_values() {
        for ns in [0, 1, 1023, 1024, 1025, 2047, 2048, 1_000_000, 123_456_789] {
            let i = Histogram::index(ns);
            assert!(Histogram::lower(i) <= ns, "{ns}");
            assert!(Histogram::lower(i + 1) > ns, "{ns}");
        }
        let mut h = Histogram::new();
        h.add(5);
        h.add(5);
        h.add(u64::MAX);
        h.add(1 << 41);
        assert_eq!(h.total(), 4);
        assert_eq!(h.buckets()[0], json!([5, 6, 2]));
        // Both of the longest land in the last bucket.
        let last = Histogram::index(u64::MAX);
        assert_eq!(last, Histogram::index(1 << 41));
        assert_eq!(last + 1, Histogram::new().counts.len());
        // An exact bucket is its own value; a wider one, its middle.
        assert_eq!(h.quantile(0.0), Some(5.0));
        assert_eq!(bucket_value(1024, 1040), 1032.0);
    }

    #[test]
    fn a_resolution_keeps_the_coarsest_round() {
        let mut r = Record::new("X", "x", json!({}));
        r.samples("m", "ns", &[1.0]);
        r.resolution("m", 4.0);
        r.resolution("m", 2.0);
        assert_eq!(r.metrics["m"]["resolution"], json!(4.0));
        r.resolution("m", 8.0);
        assert_eq!(r.metrics["m"]["resolution"], json!(8.0));
    }

    #[test]
    fn the_clock_has_a_step() {
        let step = clock_step();
        assert!(step.smallest_ns > 0.0 && step.median_ns < 1e6, "{step:?}");
        assert!(step.median_ns >= step.smallest_ns, "{step:?}");
        // A clock of 24 MHz in whole nanoseconds (the Apple chips): 41 or 42 ns between two
        // changes, 41.67 ns its step, which the median finds and the smallest gap, the step the
        // first measure took, does not. Within 0.1 %, also in a build for tests, whose probes
        // skip ticks.
        if [41.0, 42.0].contains(&step.smallest_ns) {
            assert!((step.median_ns - 125.0 / 3.0).abs() < 0.04, "{step:?}");
        }
    }

    #[test]
    fn a_median_is_the_middle_value() {
        assert_eq!(median(&mut [3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&mut [4.0, 1.0, 3.0, 2.0]), 2.5);
        assert!(median(&mut []).is_nan());
    }

    #[test]
    fn a_gap_of_several_ticks_counts_as_many() {
        // The gaps of a 24 MHz clock in whole nanoseconds, counted in its smallest gap (41).
        for (gap, ticks) in [
            (41.0, 1),
            (42.0, 1),
            (83.0, 2),
            (84.0, 2),
            (125.0, 3),
            (166.0, 4),
            (167.0, 4),
            (1250.0, 30),
        ] {
            assert_eq!(ticks_in(gap, 41.0), ticks, "{gap}");
        }
        // Never zero, whatever the gap.
        assert_eq!(ticks_in(10.0, 41.0), 1);
        assert_eq!(ticks_in(10.0, 0.0), 10);
    }

    #[test]
    fn an_own_line_holds_its_value_alone() {
        // The literal of `repr(align)` is the constant the loads and the README name.
        assert_eq!(align_of::<OwnLine<u8>>(), LINE_BYTES);
        assert_eq!(size_of::<OwnLine<[u8; 40]>>(), LINE_BYTES);
        assert_eq!(size_of::<OwnLine<[u8; 129]>>(), 2 * LINE_BYTES);
        // Values of 40 and 48 bytes, side by side, share lines; each in its own, none does.
        assert!(neighbours_share_a_line::<[u8; 40]>() && neighbours_share_a_line::<[u8; 48]>());
        assert!(!alone_on_lines::<[u8; 48]>());
        assert!(alone_on_lines::<OwnLine<[u8; 40]>>() && alone_on_lines::<OwnLine<[u8; 129]>>());
        assert!(!neighbours_share_a_line::<OwnLine<[u8; 40]>>());
        let own = own_lines(vec![[0u8; 48]; 12]);
        assert!(own.iter().all(|v| v.len() == 48));
    }

    #[test]
    fn a_machine_line_wider_than_the_alignment_is_refused() {
        assert_eq!(check_own_lines(&Ok(128)), Ok(128));
        assert_eq!(check_own_lines(&Ok(64)), Ok(64));
        assert!(check_own_lines(&Ok(256)).is_err());
        assert!(check_own_lines(&Err("unread".into())).is_err());
    }

    #[test]
    fn a_split_adds_up() {
        assert_eq!((0..3).map(|i| split(10, 3, i)).sum::<usize>(), 10);
        assert_eq!(split(10, 3, 0), 4);
        assert_eq!(split(0, 3, 0), 0);
    }

    #[test]
    fn keys_are_laid_out_in_their_order_within_their_capacity() {
        let from = [10u64, 11, 12, 13];
        let mut into = Vec::with_capacity(8);
        laid_out(&from, &[2, 0, 3, 1], &mut into);
        assert_eq!(into, [12, 10, 13, 11]);
        laid_out(&from, &[1, 1], &mut into);
        assert_eq!(into, [11, 11]);
        // Laid out again within its capacity: the storage kept, never grown.
        assert_eq!(into.capacity(), 8);
    }

    #[test]
    fn a_permutation_holds_every_index_once() {
        let mut p = Rng::new(1, "x").permutation(100);
        p.sort_unstable();
        assert_eq!(p, (0..100).collect::<Vec<_>>());
    }
}
