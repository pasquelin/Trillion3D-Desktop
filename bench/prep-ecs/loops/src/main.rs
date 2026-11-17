//! The timed loads of the preparatory bench `prep-ecs`, for one build and one launch. The
//! bench's command (`bench/prep-ecs/`) owns the settings and their defaults, builds this
//! program once per variant, and runs it several times, alternating the launches; launched
//! alone, it is not a measure.
//!
//! ```text
//! prep-ecs-loops --describe
//! prep-ecs-loops --params <file.json> --output <file.json>
//! ```
//!
//! `--describe` prints what the build was compiled for. The parameters (written by the command)
//! say the mode: `timed` (the groups of the parts asked), `allocations` (the heap allocations
//! of a pass of A4 and A5, in the build that counts them, untimed) or `memory` (A8, one
//! candidate per launch).
//!
//! A group is one load at one size: its cases (one per candidate and form) are built together
//! on the same inputs, warmed up and calibrated one by one, then sampled in rounds, one sample of
//! each case per round, in an order shuffled at every round; each sample is preceded by one
//! untimed pass of its case. A sample is the time of its passes divided by the units they
//! processed. Each case is checked after its samples, outside the timed region. The statistics
//! are the command's, over the samples of every launch. The group is then dropped before the
//! next one is built.

mod alloc_count;
mod components;
mod data;
mod kernel;
mod part_a;
mod part_a7;
mod part_b;
mod part_c;
mod part_e;
mod part_f;
mod pool;
mod t1;
mod t1b;
mod worlds;

use data::{Population, Rng};
use kernel::Case;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use t1::ChunkRule;
use worlds::Shape;

fn main() -> ExitCode {
    match launch() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!("prep-ecs-loops: a load failed its check; see `check_failed` in the output");
            ExitCode::FAILURE
        }
        Err(message) => {
            eprintln!("prep-ecs-loops: {message}");
            ExitCode::from(2)
        }
    }
}

/// What this build was compiled for: proof of the variant asked for.
fn compiled() -> Value {
    json!({
        "target_features": {
            "neon": cfg!(target_feature = "neon"),
            "bf16": cfg!(target_feature = "bf16"),
            "i8mm": cfg!(target_feature = "i8mm"),
        },
        "bevy_multi_threaded": cfg!(feature = "bevy-multi-threaded"),
        "count_allocations": alloc_count::COUNTS,
        "debug_assertions": cfg!(debug_assertions),
    })
}

fn launch() -> Result<bool, String> {
    let mut args = std::env::args().skip(1);
    let (mut params, mut output) = (None, None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--describe" => {
                println!("{}", compiled());
                return Ok(true);
            }
            "--params" => params = Some(PathBuf::from(args.next().ok_or("--params needs a file")?)),
            "--output" => output = Some(PathBuf::from(args.next().ok_or("--output needs a file")?)),
            other => {
                return Err(format!(
                    "unknown argument '{other}'; see the head of src/main.rs"
                ));
            }
        }
    }
    let params_file = params.ok_or("--params is required")?;
    let output = output.ok_or("--output is required")?;
    let text = std::fs::read_to_string(&params_file)
        .map_err(|e| format!("{}: {e}", params_file.display()))?;
    let p: Value =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", params_file.display()))?;
    let (result, passed) = match p["mode"].as_str() {
        Some("timed") => timed(&p)?,
        Some("allocations") => allocations(&p)?,
        Some("memory") => {
            let candidate = text_of(&p["memory"]["candidate"], "memory.candidate")?;
            let n = whole(&p["memory"]["n"], "memory.n")?;
            let memory = part_a::memory(
                candidate,
                n,
                whole(&p["seed"], "seed")? as u64,
                rule(&p, &p["chunk"]["target_bytes"])?,
            )?;
            (
                json!({ "mode": "memory", "compiled": compiled(), "memory": memory }),
                true,
            )
        }
        other => return Err(format!("unknown mode {other:?}")),
    };
    let text = serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?;
    std::fs::write(&output, text + "\n").map_err(|e| format!("{}: {e}", output.display()))?;
    Ok(passed)
}

fn whole(v: &Value, name: &str) -> Result<usize, String> {
    v.as_u64()
        .map(|x| x as usize)
        .ok_or_else(|| format!("{name}: a whole number is required, not {v}"))
}

fn real(v: &Value, name: &str) -> Result<f64, String> {
    v.as_f64()
        .ok_or_else(|| format!("{name}: a number is required, not {v}"))
}

fn text_of<'a>(v: &'a Value, name: &str) -> Result<&'a str, String> {
    v.as_str()
        .ok_or_else(|| format!("{name}: a text is required, not {v}"))
}

fn wholes(v: &Value, name: &str) -> Result<Vec<usize>, String> {
    v.as_array()
        .ok_or(format!("{name}: a list is required"))?
        .iter()
        .map(|x| whole(x, name))
        .collect()
}

fn reals(v: &Value, name: &str) -> Result<Vec<f64>, String> {
    v.as_array()
        .ok_or(format!("{name}: a list is required"))?
        .iter()
        .map(|x| real(x, name))
        .collect()
}

/// The chunk rule of the parameters, its target size taken from `target` (bytes, or `null`
/// for no chunks).
fn rule(p: &Value, target: &Value) -> Result<ChunkRule, String> {
    Ok(ChunkRule {
        target_bytes: if target.is_null() {
            None
        } else {
            Some(whole(target, "target_bytes")?)
        },
        min_rows: whole(&p["chunk"]["min_rows"], "chunk.min_rows")?,
        max_rows: whole(&p["chunk"]["max_rows"], "chunk.max_rows")?,
        spare_per_column: whole(&p["chunk"]["spare_per_column"], "chunk.spare_per_column")?,
    })
}

/// The chunk sizes of a list `[{label, target_bytes}]`.
fn chunk_sizes(p: &Value, key: &str) -> Result<Vec<part_b::ChunkSize>, String> {
    p[key]
        .as_array()
        .ok_or(format!("{key}: a list is required"))?
        .iter()
        .map(|c| {
            Ok(part_b::ChunkSize {
                label: text_of(&c["label"], key)?.to_owned(),
                rule: rule(p, &c["target_bytes"])?,
            })
        })
        .collect()
}

/// A group to measure: its name and how to build its cases.
type Group = (String, Box<dyn FnOnce() -> Result<Vec<Case>, String>>);

/// The groups of the parts asked, in the order of the parts.
fn groups(p: &Value) -> Result<Vec<Group>, String> {
    let seed = whole(&p["seed"], "seed")? as u64;
    let default_rule = rule(p, &p["chunk"]["target_bytes"])?;
    let sizes = wholes(&p["sizes"], "sizes")?;
    let parts: Vec<String> = p["parts"]
        .as_array()
        .ok_or("parts: a list is required")?
        .iter()
        .map(|x| text_of(x, "parts").map(str::to_owned))
        .collect::<Result<_, _>>()?;
    let mut out: Vec<Group> = Vec::new();
    for part in &parts {
        match part.as_str() {
            "A1" | "A2" => {
                let (op, shape, stream): (&'static str, Shape, &'static str) = if part == "A1" {
                    ("A1", Shape::Moving, "A1")
                } else {
                    ("A2", Shape::Tagged, "A2")
                };
                for &n in &sizes {
                    out.push((
                        format!("{op} n={n}"),
                        Box::new(move || {
                            part_a::integration_cases(
                                "A",
                                op,
                                &Population::draw(n, seed, stream),
                                shape,
                                default_rule,
                                &part_a::Forms {
                                    t0: true,
                                    t1: &[
                                        part_a::T1Form::RawSlices,
                                        part_a::T1Form::TrackedSlices,
                                        part_a::T1Form::Rows,
                                    ],
                                    t1b: true,
                                    libraries: true,
                                },
                                "",
                            )
                        }),
                    ));
                }
            }
            "A3" => {
                for &n in &sizes {
                    out.push((
                        format!("A3 n={n}"),
                        Box::new(move || {
                            part_a::read_cases(
                                "A",
                                &Population::draw(n, seed, "A3"),
                                seed,
                                default_rule,
                                "",
                                true,
                            )
                        }),
                    ));
                }
            }
            "A4" => {
                let fraction = real(&p["a4_fraction"], "a4_fraction")?;
                for &n in &sizes {
                    out.push((
                        format!("A4 n={n}"),
                        Box::new(move || {
                            part_a::change_cases(
                                "A",
                                &Population::draw(n, seed, "A4"),
                                fraction,
                                seed,
                                default_rule,
                                "",
                                true,
                            )
                        }),
                    ));
                }
            }
            "A5" => {
                let churn = whole(&p["a5_churn"], "a5_churn")?;
                for &n in &sizes {
                    out.push((
                        format!("A5 n={n}"),
                        Box::new(move || {
                            part_a::lifecycle_cases(
                                &Population::draw(n, seed, "A5"),
                                churn,
                                seed,
                                default_rule,
                            )
                        }),
                    ));
                }
            }
            "A6" => {
                let n = whole(&p["a6_n"], "a6_n")?;
                for fraction in reals(&p["a6_fractions"], "a6_fractions")? {
                    out.push((
                        format!("A6 n={n} written={fraction}"),
                        Box::new(move || {
                            part_a::change_detection_cases(
                                &Population::draw(n, seed, "A6"),
                                fraction,
                                seed,
                                default_rule,
                            )
                        }),
                    ));
                }
            }
            "A7" => {
                let threads = whole(&p["threads"], "threads")?;
                if !part_a7::size_bevy_pool(threads) {
                    return Err(format!(
                        "the pool of bevy_ecs could not be sized to {threads} threads"
                    ));
                }
                for n in wholes(&p["a7_sizes"], "a7_sizes")? {
                    out.push((
                        format!("A7 n={n} threads={threads}"),
                        Box::new(move || {
                            part_a7::cases(&Population::draw(n, seed, "A1"), threads, default_rule)
                        }),
                    ));
                }
            }
            "B1" => {
                let n = whole(&p["b_n"], "b_n")?;
                let fraction = real(&p["a4_fraction"], "a4_fraction")?;
                for op in ["A1", "A2", "A3", "A4"] {
                    let sizes = chunk_sizes(p, "b1_chunks")?;
                    out.push((
                        format!("B1 {op} n={n}"),
                        Box::new(move || part_b::chunk_size_cases(op, n, seed, &sizes, fraction)),
                    ));
                }
            }
            "B2" => {
                let n = whole(&p["b_n"], "b_n")?;
                for fraction in reals(&p["b2_fractions"], "b2_fractions")? {
                    out.push((
                        format!("B2 n={n} changed={fraction}"),
                        Box::new(move || part_b::marking_cases(n, fraction, seed, default_rule)),
                    ));
                }
            }
            "C" => {
                for op in ["C1", "C2", "C3"] {
                    for n in wholes(&p["c_sizes"], "c_sizes")? {
                        out.push((
                            format!("{op} n={n}"),
                            Box::new(move || part_c::cases(op, n, seed)),
                        ));
                    }
                }
            }
            "E" => {
                let n = whole(&p["b_n"], "b_n")?;
                let threads = whole(&p["e_threads"], "e_threads")?;
                let batches = wholes(&p["e_batches"], "e_batches")?;
                for size in chunk_sizes(p, "e_chunks")? {
                    let batches = batches.clone();
                    out.push((
                        format!("E n={n} threads={threads} chunk={}", size.label),
                        Box::new(move || {
                            part_e::cases(n, seed, threads, size.rule, &size.label, &batches)
                        }),
                    ));
                }
            }
            "F" => {
                let threads = whole(&p["f_threads"], "f_threads")?;
                let exponent = real(&p["f_exponent"], "f_exponent")?;
                let sizes_f = chunk_sizes(p, "f_chunks")?;
                let rows: Vec<(usize, String)> = sizes_f
                    .iter()
                    .map(|s| (1usize << s.rule.shift(size_of::<f32>()), s.label.clone()))
                    .collect();
                for n in wholes(&p["f_sizes"], "f_sizes")? {
                    let rows = rows.clone();
                    out.push((
                        format!("F n={n}"),
                        Box::new(move || {
                            let mut cases = Vec::new();
                            for (r, label) in &rows {
                                for t in [1, threads] {
                                    cases.extend(part_f::cases(n, seed, exponent, *r, label, t)?);
                                }
                            }
                            Ok(cases)
                        }),
                    ));
                }
            }
            other => return Err(format!("unknown part '{other}'")),
        }
    }
    Ok(out)
}

/// Passes per sample. The warm-up runs batches of passes, doubling, each batch cut so that it
/// ends near the end of the warm-up at the pace measured so far: the warm-up lasts its setting
/// plus at most one pass. A sample then runs as many passes as fill its least duration at the
/// warm-up's pace.
fn calibrate(kernel: &mut dyn kernel::Kernel, warmup: Duration, sample: Duration) -> u64 {
    let mut scratch = vec![Duration::ZERO; kernel.metrics().len()];
    let start = Instant::now();
    let (mut done, mut batch) = (0u64, 1u64);
    loop {
        kernel.run(batch, &mut scratch);
        done += batch;
        let elapsed = start.elapsed();
        if elapsed >= warmup {
            break;
        }
        let per_pass = elapsed.as_secs_f64() / done as f64;
        let room = warmup.saturating_sub(elapsed).as_secs_f64();
        // Truncated on purpose: the whole passes that fit; `as` saturates.
        let fits = if per_pass > 0.0 {
            (room / per_pass) as u64
        } else {
            u64::MAX
        };
        batch = batch.saturating_mul(2).min(fits).max(1);
    }
    let per_pass = start.elapsed().as_secs_f64() / done as f64;
    // Rounded up on purpose (a sample lasts at least its setting), at least one pass.
    (sample.as_secs_f64() / per_pass).ceil().max(1.0) as u64
}

/// Measures one group: every case calibrated, then sampled in shuffled rounds.
fn measure(name: &str, cases: &mut [Case], p: &Value) -> Result<Vec<Value>, String> {
    let samples = whole(&p["samples"], "samples")?;
    let warmup = Duration::from_millis(whole(&p["warmup_ms"], "warmup_ms")? as u64);
    let sample = Duration::from_millis(whole(&p["sample_ms"], "sample_ms")? as u64);
    let order_seed = whole(&p["order_seed"], "order_seed")? as u64;
    let passes: Vec<u64> = cases
        .iter_mut()
        .map(|c| calibrate(&mut *c.kernel, warmup, sample))
        .collect();
    let metrics: Vec<Vec<kernel::Metric>> = cases.iter().map(|c| c.kernel.metrics()).collect();
    let mut taken: Vec<Vec<Vec<f64>>> = metrics
        .iter()
        .map(|m| vec![Vec::with_capacity(samples); m.len()])
        .collect();
    let mut order: Vec<usize> = (0..cases.len()).collect();
    let mut shuffle = Rng::new(order_seed, &format!("order {name}"));
    for _ in 0..samples {
        for k in (1..order.len()).rev() {
            order.swap(k, shuffle.below(k + 1));
        }
        for &k in &order {
            let mut times = vec![Duration::ZERO; metrics[k].len()];
            let kernel = &mut cases[k].kernel;
            kernel.run(1, &mut times);
            times.iter_mut().for_each(|t| *t = Duration::ZERO);
            kernel.run(passes[k], &mut times);
            for ((t, m), out) in times.iter().zip(&metrics[k]).zip(&mut taken[k]) {
                out.push(t.as_nanos() as f64 / (passes[k] as f64 * m.per_pass.max(1) as f64));
            }
        }
    }
    let mut records = Vec::with_capacity(cases.len());
    for (((case, passes), metrics), samples) in cases.iter_mut().zip(passes).zip(metrics).zip(taken)
    {
        let check = case.kernel.check();
        let mut record = case.meta();
        record["passes_per_sample"] = json!(passes);
        record["metrics"] = json!(metrics
            .iter()
            .zip(samples)
            .map(|(m, s)| json!({ "name": m.name, "unit": m.unit, "units_per_pass": m.per_pass, "samples_ns_per_unit": s }))
            .collect::<Vec<_>>());
        record["check_failed"] = match check {
            Ok(()) => Value::Null,
            Err(e) => json!(e),
        };
        record["facts"] = case.kernel.facts();
        records.push(record);
    }
    Ok(records)
}

/// The cells of the coverage with no case, and why.
const ABSENT: &[(&str, &str, &str)] = &[
    (
        "A4",
        "t0",
        "one archetype and no structure: nothing to add or remove",
    ),
    (
        "A5",
        "t0",
        "one archetype and no handles: nothing to create or destroy but a push",
    ),
    ("A6", "t0", "no change detection"),
    (
        "A4",
        "t1b",
        "structural changes take a store exclusive and reach its chunks by `get_mut`, without an atomic operation: the code of T1",
    ),
    (
        "A5",
        "t1b",
        "structural changes take a store exclusive and reach its chunks by `get_mut`, without an atomic operation: the code of T1",
    ),
    (
        "A6",
        "t1b",
        "the same marks as T1; the reader takes the store shared once",
    ),
    (
        "A7",
        "hecs on persistent workers",
        "a `'static` task cannot hold a batch of `iter_batched` (it borrows the query), and two tasks each taking the query for writing on one archetype conflict: in safe Rust, hecs is traversed in parallel in a scope only (measured so)",
    ),
    (
        "all",
        "flecs_ecs",
        "its build compiles the Flecs library in C by its build script (a C compiler of the system, and `bindgen` among its build dependencies): it asks for something outside Cargo; set aside as the demand says",
    ),
];

fn timed(p: &Value) -> Result<(Value, bool), String> {
    let mut records = Vec::new();
    let mut passed = true;
    for (name, build) in groups(p)? {
        eprintln!("prep-ecs-loops: {name}");
        let built = Instant::now();
        let mut cases = build()?;
        let build_seconds = built.elapsed().as_secs_f64();
        let measured = measure(&name, &mut cases, p)?;
        passed &= measured.iter().all(|r| r["check_failed"].is_null());
        for mut r in measured {
            r["group"] = json!(name);
            r["group_build_seconds"] = json!(build_seconds);
            records.push(r);
        }
    }
    Ok((
        json!({
            "mode": "timed",
            "compiled": compiled(),
            "params": p,
            "protocol": data::protocol(),
            "absent": ABSENT.iter().map(|(op, c, why)| json!({ "op": op, "candidate": c, "why": why })).collect::<Vec<_>>(),
            "cases": records,
        }),
        passed,
    ))
}

/// The allocations of a pass of A4 and A5, after a warm-up, in the build that counts them.
fn allocations(p: &Value) -> Result<(Value, bool), String> {
    if !alloc_count::COUNTS {
        return Err("this build does not count allocations (feature count-allocations)".into());
    }
    let warmup = whole(&p["allocation_warmup_passes"], "allocation_warmup_passes")? as u64;
    let passes = whole(&p["allocation_passes"], "allocation_passes")? as u64;
    let mut records = Vec::new();
    let mut passed = true;
    for (name, build) in groups(p)? {
        eprintln!("prep-ecs-loops: allocations of {name}");
        for mut case in build()? {
            let mut times = vec![Duration::ZERO; case.kernel.metrics().len()];
            case.kernel.run(warmup, &mut times);
            let counted = alloc_count::per_pass(passes, || case.kernel.run(passes, &mut times));
            let check = case.kernel.check();
            passed &= check.is_ok();
            let mut r = case.meta();
            r["group"] = json!(name);
            r["warmup_passes"] = json!(warmup);
            r["allocations"] = json!(counted);
            r["check_failed"] = match check {
                Ok(()) => Value::Null,
                Err(e) => json!(e),
            };
            records.push(r);
        }
    }
    Ok((
        json!({ "mode": "allocations", "compiled": compiled(), "params": p, "cases": records }),
        passed,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(parts: &[&str]) -> Value {
        json!({
            "mode": "timed",
            "parts": parts,
            "sizes": [256],
            "samples": 2,
            "sample_ms": 1,
            "warmup_ms": 1,
            "seed": 1,
            "order_seed": 2,
            "chunk": { "target_bytes": 1024, "min_rows": 8, "max_rows": 1024, "spare_per_column": 1 },
            "a4_fraction": 0.1,
            "a5_churn": 64,
            "a6_n": 512,
            "a6_fractions": [0.01, 0.0],
            "b_n": 512,
            "b1_chunks": [{ "label": "x", "target_bytes": 512 }, { "label": "none", "target_bytes": null }],
            "b2_fractions": [0.1],
            "c_sizes": [128],
            "e_threads": 2,
            "e_chunks": [{ "label": "x", "target_bytes": 512 }],
            "e_batches": [1, 2],
            "f_sizes": [1000],
            "f_threads": 2,
            "f_chunks": [{ "label": "x", "target_bytes": 256 }, { "label": "y", "target_bytes": 1024 }],
            "f_exponent": 6.0,
        })
    }

    #[test]
    fn every_part_measures_and_checks() {
        let p = params(&[
            "A1", "A2", "A3", "A4", "A5", "A6", "B1", "B2", "C", "E", "F",
        ]);
        let done = timed(&p);
        assert!(done.is_ok(), "{:?}", done.as_ref().err());
        let Ok((result, passed)) = done else { return };
        let failed: Vec<&Value> = result["cases"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| !c["check_failed"].is_null())
            .collect();
        assert!(passed, "{failed:?}");
        assert!(result["cases"].as_array().is_some_and(|c| c.len() > 80));
    }

    #[test]
    fn a_wrong_parameter_is_refused() {
        let mut p = params(&["A1"]);
        p["samples"] = json!("ten");
        assert!(timed(&p).is_err());
        assert!(timed(&params(&["Z"])).is_err());
    }
}
