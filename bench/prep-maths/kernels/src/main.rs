//! The timed loops of the preparatory bench `prep-maths`, for one build (one CPU level, one set
//! of options) and one launch. The bench's command (`bench/prep-maths/`) owns the settings and
//! their defaults, builds this program at each level, and runs it several times per build,
//! alternating the builds; launched alone, it is not a measure.
//!
//! ```text
//! prep-maths-kernels --describe
//! prep-maths-kernels --variant <name> --timed all|glam|f32 --sizes <n,n,…> --samples <k>
//!                    --sample-ms <ms> --warmup-ms <ms> --seed <s> --order-seed <s>
//!                    --output <file> [--exactness] [--loops <name,name,…>]
//! ```
//!
//! `--describe` prints what the build was compiled for. Each size is a multiple of 8 and at
//! least 16 (the widest group of a structure-of-arrays loop is 8). `--loops` keeps only the loops
//! named, in the order of the demand (every loop by default); an unknown name is refused.
//!
//! For each loop and each size, every case is described; only the cases this build times are
//! built (inputs laid out for their candidate), warmed up and calibrated (passes per sample).
//! With `--exactness`, at the largest size, every case is built besides, and those not timed
//! are computed once, untimed, for the exactness measures alone. The samples of the timed cases
//! of a loop are taken in rounds, one sample of each case per round, in an order shuffled at
//! every round from `--order-seed`; each sample is preceded by one untimed pass of its case, so
//! that it starts from its own data in the caches whatever ran before. A sample is the time of
//! its passes divided by the elements they computed. The statistics are the command's, over the
//! samples of every launch.

mod cases;
mod data;
mod exact;
mod kernel;
mod model;

use cases::LOOPS;
use data::Rng;
use model::{Candidate, Case, Provided, Timed, Want};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// The widest group of elements a structure-of-arrays loop takes at once: every size is a
/// multiple of it, and holds at least two groups.
const WIDEST_GROUP: usize = 8;

struct Params {
    variant: String,
    timed: Timed,
    sizes: Vec<usize>,
    samples: usize,
    /// The least duration of a sample, as given, in milliseconds.
    sample_ms: u64,
    /// The duration of the warm-up, as given, in milliseconds.
    warmup_ms: u64,
    seed: u64,
    order_seed: u64,
    output: PathBuf,
    exactness: bool,
    /// The loops this launch measures, in the order of [`LOOPS`].
    loops: Vec<&'static model::Loop>,
}

fn number<T: std::str::FromStr>(name: &str, text: &str) -> Result<T, String> {
    text.trim()
        .parse()
        .map_err(|_| format!("{name}: cannot read '{text}'"))
}

/// The arguments, or `None` for `--describe`.
fn params() -> Result<Option<Params>, String> {
    let mut args = std::env::args().skip(1);
    let mut given: Vec<(String, String)> = Vec::new();
    let mut exactness = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--describe" => return Ok(None),
            "--exactness" => exactness = true,
            "--variant" | "--timed" | "--sizes" | "--samples" | "--sample-ms" | "--warmup-ms"
            | "--seed" | "--order-seed" | "--output" | "--loops" => {
                let value = args.next().ok_or(format!("{arg} needs a value"))?;
                given.push((arg, value));
            }
            _ => {
                return Err(format!(
                    "unknown argument '{arg}'; see the head of src/main.rs"
                ));
            }
        }
    }
    let get = |name: &str| {
        given
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
            .ok_or(format!("{name} is required"))
    };
    let timed = get("--timed")?;
    let mut sizes: Vec<usize> = get("--sizes")?
        .split(',')
        .map(|s| number("--sizes", s))
        .collect::<Result<_, _>>()?;
    sizes.sort_unstable();
    sizes.dedup();
    if sizes.is_empty()
        || sizes
            .iter()
            .any(|n| *n < 2 * WIDEST_GROUP || n % WIDEST_GROUP != 0)
    {
        return Err(format!(
            "every size must be a multiple of {WIDEST_GROUP}, at least {}",
            2 * WIDEST_GROUP
        ));
    }
    let samples = number("--samples", &get("--samples")?)?;
    let sample_ms: u64 = number("--sample-ms", &get("--sample-ms")?)?;
    let warmup_ms: u64 = number("--warmup-ms", &get("--warmup-ms")?)?;
    if samples == 0 || sample_ms == 0 || warmup_ms == 0 {
        return Err("--samples, --sample-ms and --warmup-ms must be at least 1".into());
    }
    let loops = match given.iter().find(|(k, _)| k == "--loops") {
        None => LOOPS.iter().collect(),
        Some((_, list)) => chosen_loops(list)?,
    };
    Ok(Some(Params {
        variant: get("--variant")?,
        timed: Timed::parse(&timed).ok_or(format!("--timed: unknown '{timed}'"))?,
        sizes,
        samples,
        sample_ms,
        warmup_ms,
        seed: number("--seed", &get("--seed")?)?,
        order_seed: number("--order-seed", &get("--order-seed")?)?,
        output: get("--output")?.into(),
        exactness,
        loops,
    }))
}

/// The loops named in `list`, separated by commas, in the order of [`LOOPS`]: an unknown name is
/// refused, a name given twice kept once.
fn chosen_loops(list: &str) -> Result<Vec<&'static model::Loop>, String> {
    let names: Vec<&str> = list.split(',').map(str::trim).collect();
    if let Some(unknown) = names
        .iter()
        .find(|n| !LOOPS.iter().any(|lp| lp.name == **n))
    {
        return Err(format!(
            "--loops: unknown loop '{unknown}'; known: {}",
            LOOPS.map(|lp| lp.name).join(", ")
        ));
    }
    Ok(LOOPS.iter().filter(|lp| names.contains(&lp.name)).collect())
}

fn main() -> ExitCode {
    let outcome = params().and_then(|p| match p {
        None => {
            println!("{}", compiled());
            Ok(true)
        }
        Some(p) => run(&p),
    });
    match outcome {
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

/// What the bench learns of one case over every size.
struct Record {
    id: String,
    case_meta: Value,
    reference_only: bool,
    precision: model::Precision,
    candidate: Candidate,
    timings: Vec<Value>,
    exactness: Vec<Value>,
    check_failed: Vec<usize>,
}

fn run(p: &Params) -> Result<bool, String> {
    let largest = p.sizes.iter().copied().max().unwrap_or(0);
    let smallest = p.sizes.iter().copied().min().unwrap_or(0);
    // A loop's builder gives the same cases in the same order at every size: every loop is
    // described first, at the smallest size, and its coverage checked, before any measure (a
    // forgotten case or reason stops the launch at once, not after minutes of measures). The
    // records of a loop are read by index afterwards.
    let described = Want {
        timed: p.timed,
        everything: false,
    };
    let mut records: Vec<Record> = Vec::new();
    let mut spans = Vec::with_capacity(p.loops.len());
    let mut coverage = Vec::new();
    for &lp in &p.loops {
        let first = records.len();
        records.extend(
            (lp.build)(smallest, p.seed, &described)
                .iter()
                .map(|case| Record {
                    id: case.id(),
                    case_meta: meta(case, p.timed),
                    reference_only: case.reference_only,
                    precision: case.precision,
                    candidate: case.candidate,
                    timings: Vec::new(),
                    exactness: Vec::new(),
                    check_failed: Vec::new(),
                }),
        );
        coverage.extend(loop_coverage(lp, &records[first..])?);
        spans.push(first..records.len());
    }
    for (&lp, span) in p.loops.iter().zip(spans) {
        for &n in &p.sizes {
            eprintln!("prep-maths-kernels {}: {}, n = {n}", p.variant, lp.name);
            // A case not timed here is built only to serve the exactness measure.
            let exact_here = p.exactness && n == largest;
            let want = Want {
                timed: p.timed,
                everything: exact_here,
            };
            let mut cases = (lp.build)(n, p.seed, &want);
            let loop_records = &mut records[span.clone()];
            if loop_records.len() != cases.len()
                || loop_records.iter().zip(&cases).any(|(r, c)| r.id != c.id())
            {
                return Err(format!(
                    "{}: the cases at n = {n} differ from the first size",
                    lp.name
                ));
            }
            let mut timings = measure(&mut cases, n, lp.name, p);
            if exact_here {
                for (case, timing) in cases.iter_mut().zip(&timings) {
                    if let (None, Some(kernel)) = (timing, case.kernel.as_deref_mut()) {
                        kernel.run(1);
                    }
                }
            }
            let exactness = if exact_here {
                exact::exactness(lp, &cases, n)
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
                // Every case built here ran: timed, or once for the exactness.
                if case.kernel.as_ref().is_some_and(|k| !k.check()) {
                    record.check_failed.push(n);
                }
            }
        }
    }
    let passed = records.iter().all(|r| r.check_failed.is_empty());
    let result = json!({
        "variant": p.variant,
        "compiled": compiled(),
        "params": {
            "sizes": p.sizes,
            "samples": p.samples,
            "sample_ms": p.sample_ms,
            "warmup_ms": p.warmup_ms,
            "seed": p.seed,
            "order_seed": p.order_seed,
            "timed": p.timed.name(),
            "exactness_measured_at": p.exactness.then_some(largest),
            "loops": p.loops.iter().map(|lp| lp.name).collect::<Vec<_>>(),
        },
        "coverage": coverage,
        "protocol": data::protocol(),
        "cases": records.into_iter().map(|r| {
            let mut out = r.case_meta;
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
        Provided::Offered => json!({ "how": "offered by the library, one call per element" }),
        Provided::OfferedBatch => {
            json!({ "how": "offered by the library, one call per pass over whole buffers" })
        }
        Provided::Reference(lines) => json!({
            "how": "reference loop written with the library's operations",
            "lines": lines,
        }),
    }
}

fn meta(case: &Case, timed: Timed) -> Value {
    json!({
        "op": case.op,
        "precision": case.precision.name(),
        "candidate": case.candidate.name(),
        "form": case.form,
        "layout": case.layout.name(),
        "provided": provided(case),
        "reference_only": case.reference_only,
        "timed_in_this_build": timed.times(case),
    })
}

/// For each precision and candidate of `lp`: the forms the bench measures, or why there is
/// none. A cell with neither is an error: a case or a reason was forgotten.
fn loop_coverage(lp: &model::Loop, records: &[Record]) -> Result<Vec<Value>, String> {
    let mut table = Vec::new();
    for &precision in lp.precisions {
        for candidate in Candidate::ALL {
            let forms: Vec<Value> = records
                .iter()
                .filter(|r| {
                    r.precision == precision && r.candidate == candidate && !r.reference_only
                })
                .map(
                    |r| json!({ "form": r.case_meta["form"], "provided": r.case_meta["provided"] }),
                )
                .collect();
            let mut cell = json!({
                "op": lp.name,
                "precision": precision.name(),
                "candidate": candidate.name(),
            });
            match (forms.is_empty(), lp.absent_reason(precision, candidate)) {
                (false, None) => cell["forms"] = json!(forms),
                (true, Some(reason)) => cell["absent"] = json!(reason),
                (empty, _) => {
                    return Err(format!(
                        "{} {} {}: {}",
                        lp.name,
                        precision.name(),
                        candidate.name(),
                        if empty {
                            "neither a case nor a reason"
                        } else {
                            "both a case and a reason"
                        }
                    ));
                }
            }
            table.push(cell);
        }
    }
    Ok(table)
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

/// Passes per sample. The warm-up runs batches of passes, doubling, each batch cut so that it
/// ends near the end of the warm-up at the pace measured so far: the warm-up lasts its setting
/// plus at most one pass (the warm-up is at least 1 ms: its end is never at zero). A sample then
/// runs as many passes as fill its least duration at the warm-up's pace.
fn calibrate(kernel: &mut dyn kernel::Kernel, warmup: Duration, sample: Duration) -> u64 {
    let start = Instant::now();
    let (mut done, mut batch) = (0u64, 1u64);
    loop {
        kernel.run(batch);
        done += batch;
        let elapsed = start.elapsed();
        if elapsed >= warmup {
            break;
        }
        let per_pass = elapsed.as_secs_f64() / done as f64;
        let room = warmup.saturating_sub(elapsed).as_secs_f64();
        let fits = if per_pass > 0.0 {
            // Truncated on purpose: the whole passes that fit; `as` saturates, a ratio past
            // `u64::MAX` gives `u64::MAX`, cut by the doubling below.
            (room / per_pass) as u64
        } else {
            u64::MAX
        };
        batch = batch.saturating_mul(2).min(fits).max(1);
    }
    let per_pass = start.elapsed().as_secs_f64() / done as f64;
    // Rounded up on purpose (a sample lasts at least its setting), at least one pass; `as`
    // saturates, it never wraps.
    (sample.as_secs_f64() / per_pass).ceil().max(1.0) as u64
}

/// The samples of the timed cases, indexed by case: `None` for a case not timed here.
fn measure(cases: &mut [Case], n: usize, name: &str, p: &Params) -> Vec<Option<Value>> {
    let (warmup, sample) = (
        Duration::from_millis(p.warmup_ms),
        Duration::from_millis(p.sample_ms),
    );
    let count = cases.len();
    // The timed cases that were built, with their kernels: nothing below has to fall back.
    let mut timed: Vec<(usize, &mut dyn kernel::Kernel)> = cases
        .iter_mut()
        .enumerate()
        .filter(|(_, case)| p.timed.times(case))
        .filter_map(|(i, case)| case.kernel.as_deref_mut().map(|kernel| (i, kernel)))
        .collect();
    let passes: Vec<u64> = timed
        .iter_mut()
        .map(|(_, kernel)| calibrate(&mut **kernel, warmup, sample))
        .collect();
    let mut samples: Vec<Vec<f64>> = timed
        .iter()
        .map(|_| Vec::with_capacity(p.samples))
        .collect();
    let mut order: Vec<usize> = (0..timed.len()).collect();
    let mut shuffle = Rng::new(p.order_seed, &format!("order {name} {n}"));
    for _ in 0..p.samples {
        for k in (1..order.len()).rev() {
            order.swap(k, shuffle.below(k + 1));
        }
        for &k in &order {
            let kernel = &mut *timed[k].1;
            kernel.run(1);
            let start = Instant::now();
            kernel.run(passes[k]);
            let elapsed = start.elapsed().as_nanos() as f64;
            samples[k].push(elapsed / (passes[k] as f64 * n as f64));
        }
    }
    let mut timings = vec![None; count];
    for (((i, kernel), s), passes) in timed.into_iter().zip(samples).zip(passes) {
        let (read, written) = kernel.bytes();
        timings[i] = Some(json!({
            "n": n,
            "passes_per_sample": passes,
            "bytes_read_per_pass": read,
            "bytes_written_per_pass": written,
            "padding_bytes_per_pass": kernel.padding(),
            "samples_ns_per_element": s,
        }));
    }
    timings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loops_are_chosen_by_name_in_the_order_of_the_demand() {
        let names = |list| chosen_loops(list).map(|l| l.iter().map(|lp| lp.name).collect());
        assert_eq!(names("M4-rotate"), Ok(vec!["M4-rotate"]));
        assert_eq!(names("M8, M1,M8"), Ok(vec!["M1", "M8"]));
        assert!(names("M4").is_err());
        assert!(names("").is_err());
    }
}
