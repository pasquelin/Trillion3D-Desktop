//! The timed loops of the preparatory bench `prep-maths`, for one build: one CPU level, one set
//! of options. The bench's command (`bench/prep-maths/`) builds this program at each level and
//! runs it on a quiet machine; launched alone, it is not a measure.
//!
//! Usage: `prep-maths-kernels --variant <name> --output <file> [--timed all|glam|f32] [--trial]`
//!
//! Settings, environment variables with a default each:
//!
//! | Variable | Default | Meaning |
//! |----------|---------|---------|
//! | `T3DD_PREP_MATHS_SIZES` | `16,1024,65536,1048576` | element counts, each a multiple of 8 |
//! | `T3DD_PREP_MATHS_SAMPLES` | `21` | timed samples per case and size, at least 10 for a measure |
//! | `T3DD_PREP_MATHS_SAMPLE_MS` | `20` | least duration of one sample, in milliseconds |
//! | `T3DD_PREP_MATHS_WARMUP_MS` | `300` | warm-up of each case and size before its samples, untimed |
//! | `T3DD_PREP_MATHS_SEED` | `20261117` | seed of the inputs |
//!
//! For each loop and each size, every case is built (inputs laid out for its candidate), warmed
//! up and calibrated (passes per sample); then the samples of all the timed cases of the loop
//! are taken in turns, one sample of each case per round, the order shifted every round, so that
//! a drift of the machine falls on every candidate alike. A sample is the time of its passes
//! divided by the elements they computed.

mod cases;
mod data;
mod exact;
mod kernel;

use cases::{CANDIDATES, Case, LOOPS, Provided, absent_reason, precisions};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

const DEFAULT_SIZES: [usize; 4] = [16, 1024, 65_536, 1_048_576];
const DEFAULT_SAMPLES: usize = 21;
const DEFAULT_SAMPLE_MS: u64 = 20;
const DEFAULT_WARMUP_MS: u64 = 300;
const DEFAULT_SEED: u64 = 20_261_117;
/// The least number of samples of a measure (the demand: median and interquartile range of at
/// least ten samples).
const LEAST_SAMPLES: usize = 10;
/// The widest SIMD group of the loops: every size is a multiple of it.
const WIDEST_GROUP: usize = 8;

struct Params {
    sizes: Vec<usize>,
    samples: usize,
    sample_ms: u64,
    warmup_ms: u64,
    seed: u64,
    variant: String,
    timed: String,
    output: PathBuf,
    trial: bool,
}

fn setting<T: std::str::FromStr>(name: &str, default: T) -> Result<T, String> {
    match std::env::var(name) {
        Err(_) => Ok(default),
        Ok(value) => value
            .trim()
            .parse()
            .map_err(|_| format!("{name}: cannot read '{value}'")),
    }
}

fn params() -> Result<Params, String> {
    let sizes = match std::env::var("T3DD_PREP_MATHS_SIZES") {
        Err(_) => DEFAULT_SIZES.to_vec(),
        Ok(list) => list
            .split(',')
            .map(|s| {
                s.trim()
                    .parse()
                    .map_err(|_| format!("T3DD_PREP_MATHS_SIZES: cannot read '{s}'"))
            })
            .collect::<Result<_, _>>()?,
    };
    let mut p = Params {
        sizes,
        samples: setting("T3DD_PREP_MATHS_SAMPLES", DEFAULT_SAMPLES)?,
        sample_ms: setting("T3DD_PREP_MATHS_SAMPLE_MS", DEFAULT_SAMPLE_MS)?,
        warmup_ms: setting("T3DD_PREP_MATHS_WARMUP_MS", DEFAULT_WARMUP_MS)?,
        seed: setting("T3DD_PREP_MATHS_SEED", DEFAULT_SEED)?,
        variant: String::new(),
        timed: "all".into(),
        output: PathBuf::new(),
        trial: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--variant" => p.variant = value()?,
            "--timed" => p.timed = value()?,
            "--output" => p.output = value()?.into(),
            "--trial" => p.trial = true,
            _ => {
                return Err(format!(
                    "unknown argument '{arg}'; see the head of src/main.rs"
                ));
            }
        }
    }
    if p.variant.is_empty() || p.output.as_os_str().is_empty() {
        return Err("--variant and --output are required".into());
    }
    if !["all", "glam", "f32"].contains(&p.timed.as_str()) {
        return Err(format!(
            "--timed must be all, glam or f32, not '{}'",
            p.timed
        ));
    }
    if p.sizes.is_empty()
        || p.sizes
            .iter()
            .any(|n| *n < 2 * WIDEST_GROUP || n % WIDEST_GROUP != 0)
    {
        return Err(format!(
            "every size must be a multiple of {WIDEST_GROUP}, at least {}",
            2 * WIDEST_GROUP
        ));
    }
    if p.samples < 1 || (!p.trial && p.samples < LEAST_SAMPLES) {
        return Err(format!("a measure takes at least {LEAST_SAMPLES} samples"));
    }
    p.sizes.sort_unstable();
    p.sizes.dedup();
    Ok(p)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!(
                "prep-maths-kernels: a loop failed its result check; see `check_failed` in the output"
            );
            ExitCode::FAILURE
        }
        Err(message) => {
            eprintln!("prep-maths-kernels: {message}");
            ExitCode::from(2)
        }
    }
}

fn timed_here(case: &Case, timed: &str) -> bool {
    !case.reference_only
        && match timed {
            "glam" => case.candidate == cases::GLAM,
            "f32" => case.precision == "f32",
            _ => true,
        }
}

/// What the bench learns of one case over every size.
struct Record {
    id: String,
    op: &'static str,
    precision: &'static str,
    candidate: &'static str,
    reference_only: bool,
    meta: Value,
    timings: Vec<Value>,
    exactness: Vec<Value>,
    check_failed: Vec<usize>,
}

impl Record {
    fn new(case: &Case, timed: &str) -> Self {
        Record {
            id: case.id(),
            op: case.op,
            precision: case.precision,
            candidate: case.candidate,
            reference_only: case.reference_only,
            meta: meta(case, timed),
            timings: Vec::new(),
            exactness: Vec::new(),
            check_failed: Vec::new(),
        }
    }
}

fn run() -> Result<bool, String> {
    let p = params()?;
    let largest = p.sizes.iter().copied().max().unwrap_or(0);
    let mut records: Vec<Record> = Vec::new();
    for (name, build) in LOOPS {
        // A loop's builder gives the same cases in the same order at every size: the records
        // of the loop are those of its first size, read by index afterwards.
        let first = records.len();
        for &n in &p.sizes {
            eprintln!("prep-maths-kernels {}: {name}, n = {n}", p.variant);
            let mut cases = build(n, p.seed);
            if records.len() == first {
                records.extend(cases.iter().map(|case| Record::new(case, &p.timed)));
            }
            let loop_records = &mut records[first..];
            if loop_records.len() != cases.len()
                || loop_records.iter().zip(&cases).any(|(r, c)| r.id != c.id())
            {
                return Err(format!(
                    "{name}: the cases at n = {n} differ from the first size"
                ));
            }
            let timed: Vec<usize> = (0..cases.len())
                .filter(|&i| timed_here(&cases[i], &p.timed))
                .collect();
            let mut timings = measure(&mut cases, &timed, n, &p);
            for (case, timing) in cases.iter_mut().zip(&timings) {
                if timing.is_none() {
                    case.kernel.run(1);
                }
            }
            let exactness = if n == largest {
                let values: Vec<Vec<f64>> = cases.iter().map(|c| c.kernel.values()).collect();
                exact::exactness(&cases, &values)
            } else {
                vec![Vec::new(); cases.len()]
            };
            for (((case, record), exact), timing) in cases
                .iter()
                .zip(loop_records.iter_mut())
                .zip(exactness)
                .zip(timings.iter_mut())
            {
                record.timings.extend(timing.take());
                record.exactness.extend(exact);
                if !case.kernel.check() {
                    record.check_failed.push(n);
                }
            }
        }
    }
    let passed = records.iter().all(|r| r.check_failed.is_empty());
    let result = json!({
        "variant": p.variant,
        "trial": p.trial,
        "compiled": compiled(),
        "params": {
            "sizes": p.sizes,
            "samples": p.samples,
            "sample_ms": p.sample_ms,
            "warmup_ms": p.warmup_ms,
            "seed": p.seed,
            "timed": p.timed,
            "exactness_measured_at": largest,
        },
        "coverage": coverage(&records),
        "cases": records.into_iter().map(|r| {
            let mut out = r.meta;
            out["id"] = json!(r.id);
            out["timings"] = json!(r.timings);
            out["exactness"] = json!(r.exactness);
            out["check_failed"] = json!(r.check_failed);
            out
        }).collect::<Vec<_>>(),
    });
    let text = serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?;
    std::fs::write(&p.output, text + "\n").map_err(|e| format!("{}: {e}", p.output.display()))?;
    Ok(passed)
}

fn provided(case: &Case) -> Value {
    match case.provided {
        Provided::Offered => json!({ "how": "offered by the library" }),
        Provided::Reference(lines) => {
            json!({ "how": "reference loop written with the library's operations", "lines": lines })
        }
    }
}

fn meta(case: &Case, timed: &str) -> Value {
    json!({
        "op": case.op,
        "precision": case.precision,
        "candidate": case.candidate,
        "form": case.form,
        "layout": if case.soa() { "structure of arrays" } else { "one element after another" },
        "provided": provided(case),
        "reference_only": case.reference_only,
        "timed_in_this_build": timed_here(case, timed),
    })
}

/// For each loop, precision and candidate: the forms the bench measures, or why there is none.
fn coverage(records: &[Record]) -> Vec<Value> {
    let mut table = Vec::new();
    for (op, _) in LOOPS {
        for &precision in precisions(op) {
            for candidate in CANDIDATES {
                let forms: Vec<Value> = records
                    .iter()
                    .filter(|r| {
                        r.op == op
                            && r.precision == precision
                            && r.candidate == candidate
                            && !r.reference_only
                    })
                    .map(|r| json!({ "form": r.meta["form"], "provided": r.meta["provided"] }))
                    .collect();
                let mut cell = json!({ "op": op, "precision": precision, "candidate": candidate });
                if forms.is_empty() {
                    cell["absent"] = json!(absent_reason(op, precision, candidate));
                } else {
                    cell["forms"] = json!(forms);
                }
                table.push(cell);
            }
        }
    }
    table
}

/// The CPU features this build was compiled for, and its options: proof of the level asked for.
fn compiled() -> Value {
    json!({
        "target_features": {
            "neon": cfg!(target_feature = "neon"),
            "fp16": cfg!(target_feature = "fp16"),
            "dotprod": cfg!(target_feature = "dotprod"),
            "bf16": cfg!(target_feature = "bf16"),
            "i8mm": cfg!(target_feature = "i8mm"),
        },
        "glam_scalar_math": cfg!(feature = "glam-scalar"),
        "debug_assertions": cfg!(debug_assertions),
    })
}

/// Passes per sample: the warm-up runs batches of passes, doubling, until its duration is spent;
/// a sample then runs as many passes as fill its least duration at the warm-up's pace.
fn calibrate(kernel: &mut dyn kernel::Kernel, warmup: Duration, sample: Duration) -> u64 {
    let start = Instant::now();
    let (mut done, mut batch) = (0u64, 1u64);
    loop {
        kernel.run(batch);
        done += batch;
        if start.elapsed() >= warmup {
            break;
        }
        batch = batch.saturating_mul(2);
    }
    let per_pass = start.elapsed().as_secs_f64() / done as f64;
    (sample.as_secs_f64() / per_pass).ceil().max(1.0) as u64
}

/// The timings of the cases `timed`, indexed by case: `None` for a case not timed here.
fn measure(cases: &mut [Case], timed: &[usize], n: usize, p: &Params) -> Vec<Option<Value>> {
    let (warmup, sample) = (
        Duration::from_millis(p.warmup_ms),
        Duration::from_millis(p.sample_ms),
    );
    let passes: Vec<u64> = timed
        .iter()
        .map(|&i| calibrate(cases[i].kernel.as_mut(), warmup, sample))
        .collect();
    let mut samples: Vec<Vec<f64>> = timed
        .iter()
        .map(|_| Vec::with_capacity(p.samples))
        .collect();
    for round in 0..p.samples {
        for j in 0..timed.len() {
            let k = (j + round) % timed.len();
            let start = Instant::now();
            cases[timed[k]].kernel.run(passes[k]);
            let elapsed = start.elapsed().as_nanos() as f64;
            samples[k].push(elapsed / (passes[k] as f64 * n as f64));
        }
    }
    let mut timings = vec![None; cases.len()];
    for ((&i, mut s), passes) in timed.iter().zip(samples).zip(passes) {
        let raw = s.clone();
        s.sort_by(f64::total_cmp);
        let (q1, median, q3) = (quantile(&s, 0.25), quantile(&s, 0.5), quantile(&s, 0.75));
        timings[i] = Some(json!({
            "n": n,
            "passes_per_sample": passes,
            "ns_per_element": { "median": median, "q1": q1, "q3": q3, "iqr": q3 - q1 },
            "samples_ns_per_element": raw,
        }));
    }
    timings
}

/// The `q` quantile of sorted values, interpolated between the two nearest ranks.
fn quantile(sorted: &[f64], q: f64) -> f64 {
    let at = q * (sorted.len().saturating_sub(1)) as f64;
    let (low, high) = (at.floor() as usize, at.ceil() as usize);
    sorted[low] + (sorted[high] - sorted[low]) * (at - at.floor())
}
