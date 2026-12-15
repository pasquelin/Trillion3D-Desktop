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
mod class;
mod components;
mod data;
mod expected;
mod fields;
mod kernel;
mod part_a;
mod part_a7;
mod part_b;
mod part_c;
mod part_e;
mod part_f;
mod pool;
mod segmented;
mod t1;
mod t1b;
mod worlds;

use bench_runner::{ParamsReader, timing};
use data::{Population, Rng};
use kernel::Case;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use t1::ChunkRule;
use worlds::Shape;

fn main() -> ExitCode {
    bench_runner::checked_program_exit(
        env!("CARGO_PKG_NAME"),
        "a load failed its check; see `check_failed` in the output",
        launch(),
    )
}

/// What this build was compiled for: proof of the variant asked for.
fn compiled() -> Value {
    let mut compiled = bench_runner::build_description();
    compiled[fields::BEVY_MULTI_THREADED] = json!(cfg!(feature = "bevy-multi-threaded"));
    compiled[fields::COUNT_ALLOCATIONS] = json!(alloc_count::COUNTS);
    compiled
}

fn launch() -> Result<bool, String> {
    let line =
        bench_runner::TimedLaunch::read(&[bench_runner::PARAMS, bench_runner::OUTPUT_OPTION])?;
    if line.describes() {
        println!("{}", compiled());
        return Ok(true);
    }
    let output = PathBuf::from(line.text(bench_runner::OUTPUT_OPTION)?);
    let (values, source) = line.params_file(bench_runner::PARAMS)?;
    let p = ParamsReader::from_source(&values, &source);
    let (result, passed) = match p.text(fields::MODE)? {
        fields::TIMED => timed(&p)?,
        fields::ALLOCATIONS => allocations(&p)?,
        fields::MEMORY => {
            let memory = p.section(fields::MEMORY)?;
            let memory = part_a::memory(
                memory.text(fields::CANDIDATE)?,
                memory.count(fields::N)?,
                p.whole(fields::SEED)?,
                chunk_rule(&p)?,
            )?;
            (
                json!({ fields::MODE: fields::MEMORY, fields::COMPILED: compiled(), fields::MEMORY: memory }),
                true,
            )
        }
        other => return Err(bench_runner::unknown(fields::MODE, other)),
    };
    bench_runner::write_json(&output, &result)?;
    Ok(passed)
}

/// The chunk rule of the parameters (`chunk`), its target size in bytes (`target_bytes`, `null`
/// for no chunks).
fn chunk_rule(p: &ParamsReader) -> Result<ChunkRule, String> {
    let chunk = p.section(fields::CHUNK)?;
    Ok(ChunkRule {
        target_bytes: chunk.count_or_null(fields::TARGET_BYTES)?,
        min_rows: chunk.count(fields::MIN_ROWS)?,
        max_rows: chunk.count(fields::MAX_ROWS)?,
        spare_per_column: chunk.count(fields::SPARE_PER_COLUMN)?,
        segment_blocks: chunk.count(fields::SEGMENT_BLOCKS)?,
    })
}

/// The chunk sizes of a list `[{label, target_bytes}]`.
fn chunk_sizes(p: &ParamsReader, key: &str) -> Result<Vec<part_b::ChunkSize>, String> {
    let base = chunk_rule(p)?;
    p.sections(key)?
        .iter()
        .map(|c| {
            Ok(part_b::ChunkSize {
                label: c.text(fields::LABEL)?.to_owned(),
                rule: ChunkRule {
                    target_bytes: c.count_or_null(fields::TARGET_BYTES)?,
                    ..base
                },
            })
        })
        .collect()
}

/// A group to measure: its name and how to build its cases.
type Group = (String, Box<dyn FnOnce() -> Result<Vec<Case>, String>>);

/// The groups of the parts asked, in the order of the parts.
fn groups(p: &ParamsReader) -> Result<Vec<Group>, String> {
    let seed = p.whole(fields::SEED)?;
    let default_rule = chunk_rule(p)?;
    let sizes = p.counts(fields::SIZES)?;
    let parts = p.texts(fields::PARTS)?;
    let mut out: Vec<Group> = Vec::new();
    for part in &parts {
        match part.as_str() {
            fields::A1 | fields::A2 => {
                let (op, shape): (&'static str, Shape) = if part == fields::A1 {
                    (fields::A1, Shape::Moving)
                } else {
                    (fields::A2, Shape::Tagged)
                };
                for &n in &sizes {
                    out.push((
                        format!("{op} n={n}"),
                        Box::new(move || {
                            part_a::integration_cases(
                                fields::A,
                                op,
                                &Population::draw(n, seed, op),
                                shape,
                                default_rule,
                                &part_a::Forms {
                                    t0: true,
                                    t1: &[
                                        part_a::T1Form::RawSlices,
                                        part_a::T1Form::TrackedSlices,
                                        part_a::T1Form::Rows,
                                        part_a::T1Form::RawSlicesSegmented,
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
            fields::A3 => {
                for &n in &sizes {
                    out.push((
                        format!("A3 n={n}"),
                        Box::new(move || {
                            part_a::read_cases(
                                fields::A,
                                &Population::draw(n, seed, fields::A3),
                                seed,
                                default_rule,
                                "",
                                true,
                            )
                        }),
                    ));
                }
            }
            fields::A4 => {
                let fraction = p.number(fields::A4_FRACTION)?;
                for &n in &sizes {
                    out.push((
                        format!("A4 n={n}"),
                        Box::new(move || {
                            part_a::change_cases(
                                fields::A,
                                &Population::draw(n, seed, fields::A4),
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
            fields::A5 => {
                let churn = p.count(fields::A5_CHURN)?;
                for &n in &sizes {
                    out.push((
                        format!("A5 n={n}"),
                        Box::new(move || {
                            part_a::lifecycle_cases(
                                &Population::draw(n, seed, fields::A5),
                                churn,
                                seed,
                                default_rule,
                            )
                        }),
                    ));
                }
            }
            fields::A6 => {
                let n = p.count(fields::A6_N)?;
                for fraction in p.numbers(fields::A6_FRACTIONS)? {
                    out.push((
                        format!("A6 n={n} written={fraction}"),
                        Box::new(move || {
                            part_a::change_detection_cases(
                                &Population::draw(n, seed, fields::A6),
                                fraction,
                                seed,
                                default_rule,
                            )
                        }),
                    ));
                }
            }
            fields::A7 => {
                let threads = p.count(fields::THREADS)?;
                let bevy_classes = part_a7::size_bevy_pool(threads)?;
                for n in p.counts(fields::A7_SIZES)? {
                    let bevy_classes = std::sync::Arc::clone(&bevy_classes);
                    out.push((
                        format!("A7 n={n} threads={threads}"),
                        Box::new(move || {
                            part_a7::cases(
                                &Population::draw(n, seed, fields::A1),
                                threads,
                                default_rule,
                                &bevy_classes,
                            )
                        }),
                    ));
                }
            }
            fields::B1 => {
                let n = p.count(fields::B_N)?;
                let fraction = p.number(fields::A4_FRACTION)?;
                let b1_sizes = chunk_sizes(p, fields::B1_CHUNKS)?;
                for op in [fields::A1, fields::A2, fields::A3, fields::A4] {
                    let sizes = b1_sizes.clone();
                    out.push((
                        format!("B1 {op} n={n}"),
                        Box::new(move || part_b::chunk_size_cases(op, n, seed, &sizes, fraction)),
                    ));
                }
            }
            fields::B2 => {
                let n = p.count(fields::B_N)?;
                for fraction in p.numbers(fields::B2_FRACTIONS)? {
                    out.push((
                        format!("B2 n={n} changed={fraction}"),
                        Box::new(move || part_b::marking_cases(n, fraction, seed, default_rule)),
                    ));
                }
            }
            fields::C => {
                let c_sizes = p.counts(fields::C_SIZES)?;
                let point = p.numbers(fields::C2_POINT)?;
                let near = part_c::Near {
                    point: <[f64; 3]>::try_from(point.as_slice())
                        .map_err(|_| "c2_point: three coordinates are required")?,
                    radius: p.number(fields::C2_RADIUS)?,
                };
                for op in [fields::C1, fields::C2, fields::C3] {
                    for &n in &c_sizes {
                        out.push((
                            format!("{op} n={n}"),
                            Box::new(move || part_c::cases(op, n, seed, near)),
                        ));
                    }
                }
            }
            fields::E => {
                let n = p.count(fields::B_N)?;
                let threads = p.count(fields::E_THREADS)?;
                let batches = p.counts(fields::E_BATCHES)?;
                for size in chunk_sizes(p, fields::E_CHUNKS)? {
                    let batches = batches.clone();
                    out.push((
                        format!("E n={n} threads={threads} chunk={}", size.label),
                        Box::new(move || {
                            part_e::cases(n, seed, threads, size.rule, &size.label, &batches)
                        }),
                    ));
                }
            }
            fields::F => {
                // One thread, then the threads asked (once when they are one).
                let mut threads = vec![1, p.count(fields::F_THREADS)?];
                threads.dedup();
                let exponent = p.number(fields::F_EXPONENT)?;
                // A bare column of `f32`, not an archetype: the target size in rows of 4 bytes,
                // the bounds of an archetype's rows left out (the label says the bytes used).
                let rows: Vec<(usize, String)> = chunk_sizes(p, fields::F_CHUNKS)?
                    .into_iter()
                    .map(|s| {
                        let bytes = s.rule.target_bytes.ok_or("f_chunks: a size is required")?;
                        // A power of two: the command refuses a page that is not one.
                        Ok(((bytes / size_of::<f32>()).max(1), s.label))
                    })
                    .collect::<Result<_, String>>()?;
                for n in p.counts(fields::F_SIZES)? {
                    let (rows, threads) = (rows.clone(), threads.clone());
                    out.push((
                        format!("F n={n}"),
                        Box::new(move || {
                            let mut cases = Vec::new();
                            for (r, label) in &rows {
                                cases
                                    .extend(part_f::cases(n, seed, exponent, *r, label, &threads)?);
                            }
                            Ok(cases)
                        }),
                    ));
                }
            }
            other => return Err(bench_runner::unknown(fields::PART, other)),
        }
    }
    Ok(out)
}

/// Passes per sample. The warm-up (`timing::warm_up_runs`, the cold pass apart then one warm
/// batch at least) runs a first, cold pass, then batches of 1, 2, 4… passes, each batch cut so
/// that it ends near the end of the warm-up at the pace measured so far on the wall clock: the
/// warm-up lasts the longer of its setting and the cold pass, plus one warm pass at most. A
/// sample then runs as many passes as make its timed part (what the case says the clock read,
/// [`Kernel::timed`]: the sum of its metrics, or in B2 `writer+reader` alone, which contains the
/// two others) last its least duration, at the timed pace of the passes after the cold one; the
/// wall pace stands in when nothing was timed.
///
/// [`Kernel::timed`]: kernel::Kernel::timed
fn calibrate(kernel: &mut dyn kernel::Kernel, warmup: Duration, sample: Duration) -> u64 {
    let mut timed = vec![Duration::ZERO; kernel.metrics().len()];
    let mut cold = true;
    let mut run = |batch: u64| {
        kernel.run(batch, &mut timed);
        // What the cold pass timed is left out of the timed pace.
        if cold {
            timed.fill(Duration::ZERO);
            cold = false;
        }
    };
    let warmed = timing::warm_up_runs(&mut run, warmup, timing::ColdPass::ApartThenWarm);
    let timed_pace = kernel.timed(&timed).as_secs_f64() / warmed.paced as f64;
    let pace = if timed_pace > 0.0 {
        timed_pace
    } else {
        warmed.pace
    };
    // A sample's timed part lasts at least its setting.
    timing::passes_per_sample(sample, pace)
}

/// Measures one group: every case calibrated, then sampled in shuffled rounds. The threads a
/// case makes at each pass read their class back in one untimed pass before its warm-up only:
/// the calibration, which sets the passes of a sample, does not pay the read.
fn measure(name: &str, cases: &mut [Case], p: &ParamsReader) -> Result<Vec<Value>, String> {
    let samples = p.count(fields::SAMPLES)?;
    let warmup = p.millis(fields::WARMUP_MS)?;
    let sample = p.millis(fields::SAMPLE_MS)?;
    let order_seed = p.whole(fields::ORDER_SEED)?;
    let passes: Vec<u64> = cases
        .iter_mut()
        .map(|c| {
            let reading = |on| c.classes.iter().for_each(|t| t.reading(on));
            let mut times = vec![Duration::ZERO; c.kernel.metrics().len()];
            reading(true);
            c.kernel.run(1, &mut times);
            reading(false);
            calibrate(&mut *c.kernel, warmup, sample)
        })
        .collect();
    let metrics: Vec<Vec<kernel::Metric>> = cases.iter().map(|c| c.kernel.metrics()).collect();
    let mut taken: Vec<Vec<Vec<f64>>> = metrics
        .iter()
        .map(|m| vec![Vec::with_capacity(samples); m.len()])
        .collect();
    let mut order: Vec<usize> = (0..cases.len()).collect();
    let mut shuffle = Rng::new(order_seed, &format!("order {name}"));
    for _ in 0..samples {
        shuffle.shuffle(&mut order);
        for &k in &order {
            let mut times = vec![Duration::ZERO; metrics[k].len()];
            let kernel = &mut cases[k].kernel;
            kernel.run(1, &mut times);
            times.fill(Duration::ZERO);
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
        record[fields::PASSES_PER_SAMPLE] = json!(passes);
        record[fields::METRICS] = json!(metrics
            .iter()
            .zip(samples)
            .map(|(m, s)| json!({ fields::NAME: m.name, "unit": m.unit, fields::UNITS_PER_PASS: m.per_pass, fields::SAMPLES_NS_PER_UNIT: s }))
            .collect::<Vec<_>>());
        record[fields::CHECK_FAILED] = json!(check.err());
        record[fields::FACTS] = case.kernel.facts();
        if let Some(classes) = &case.classes {
            record[fields::THREAD_CLASSES] = classes.summary();
        }
        records.push(record);
    }
    Ok(records)
}

/// Why T1b has no case of its own in A4 and A5: its structural changes are those of T1.
const T1B_LIKE_T1: &str = "structural changes take a store exclusive and reach its chunks by `get_mut`, without an atomic operation: the code of T1";

/// The cells of the coverage with no case, and why.
const ABSENT: &[(&str, &str, &str)] = &[
    (
        fields::A4,
        fields::T0,
        "one archetype and no structure: nothing to add or remove",
    ),
    (
        fields::A5,
        fields::T0,
        "one archetype and no handles: nothing to create or destroy but a push",
    ),
    (fields::A6, fields::T0, "no change detection"),
    (fields::A4, fields::T1B, T1B_LIKE_T1),
    (fields::A5, fields::T1B, T1B_LIKE_T1),
    (
        fields::A6,
        fields::T1B,
        "the same marks as T1; the reader takes the store shared once",
    ),
    (
        fields::A7,
        "hecs, on our workers (`loops/src/pool.rs`)",
        "a `'static` task cannot hold a batch of `iter_batched` (it borrows the query); the form of the switch on persistent workers is measured on a pool of its own (`iter-batched-pool`, a `bevy_tasks::TaskPool` apart), and by the queries on `&World` in A1 to A3",
    ),
    (
        "A1, A2, A7, B1",
        "t1b, the chunks arranged by segments",
        "a segment is one `Vec`, a chunk a range of it whose length is known at run time: a borrow checked at run time per chunk would need a cell over a part of one allocation (`AtomicRefCell` holds a whole value: over a `Vec`, one borrow per segment, not per chunk); safe Rust gives it only with a form per chunk size (a segment `Box<[AtomicRefCell<[T; R]>]>`, `R` the rows of a chunk as a constant), nine possible sizes by default, from 64 to 16 384 rows; not made: T1-B keeps one allocation per chunk, and Q-ECS10 reads it against T1 in the same arrangement",
    ),
    (
        fields::B1,
        "t1, slices-raw-segmented at no-chunks",
        "a column without chunks is one Vec already: nothing to arrange by segments",
    ),
    (
        "all",
        "flecs_ecs",
        "its build compiles the Flecs library in C by its build script (a C compiler of the system, and `bindgen` among its build dependencies): it asks for something outside Cargo; set aside as the demand says",
    ),
];

fn timed(p: &ParamsReader) -> Result<(Value, bool), String> {
    // In A7, the calling thread poses the class before any thread is made.
    let parallel = p.texts(fields::PARTS)?.iter().any(|x| x == fields::A7);
    let calling_thread = class::calling_thread(parallel);
    let mut records = Vec::new();
    let mut passed = true;
    for (name, build) in groups(p)? {
        bench_runner::say!("{name}");
        let built = Instant::now();
        let mut cases = build()?;
        let build_seconds = built.elapsed().as_secs_f64();
        let measured = measure(&name, &mut cases, p)?;
        passed &= measured.iter().all(|r| r[fields::CHECK_FAILED].is_null());
        for mut r in measured {
            r["group"] = json!(name);
            r["group_build_seconds"] = json!(build_seconds);
            records.push(r);
        }
    }
    Ok((
        json!({
            fields::MODE: fields::TIMED,
            fields::COMPILED: compiled(),
            "params": p.value(),
            fields::PROTOCOL: data::protocol(),
            fields::CALLING_THREAD_CLASS: calling_thread,
            fields::ABSENT: ABSENT.iter().map(|(op, c, why)| json!({ fields::OP: op, fields::CANDIDATE: c, "why": why })).collect::<Vec<_>>(),
            fields::CASES: records,
        }),
        passed,
    ))
}

/// The allocations of a pass of A4 and A5, after a warm-up, in the build that counts them.
fn allocations(p: &ParamsReader) -> Result<(Value, bool), String> {
    if !alloc_count::COUNTS {
        return Err("this build does not count allocations (feature count-allocations)".into());
    }
    let warmup = p.whole(fields::ALLOCATION_WARMUP_PASSES)?;
    let passes = p.whole(fields::ALLOCATION_PASSES)?;
    let mut records = Vec::new();
    let mut passed = true;
    for (name, build) in groups(p)? {
        bench_runner::say!("allocations of {name}");
        for mut case in build()? {
            let mut times = vec![Duration::ZERO; case.kernel.metrics().len()];
            case.kernel.run(warmup, &mut times);
            let counted = alloc_count::per_pass(passes, || case.kernel.run(passes, &mut times));
            let check = case.kernel.check();
            passed &= check.is_ok();
            let mut r = case.meta();
            r["group"] = json!(name);
            r["warmup_passes"] = json!(warmup);
            // A form that must allocate nothing in steady state: whether it held, allocations
            // and reallocations alike (published; the measure goes on either way).
            let expected = &case.config[expected::ALLOCATIONS_EXPECTED];
            if let (Some(expected), Some(c)) = (expected.as_f64(), &counted) {
                let per = |key: &str| c[key].as_f64();
                r[fields::ALLOCATIONS_AS_EXPECTED] = json!(
                    per(fields::ALLOCATIONS_PER_PASS) == Some(expected)
                        && per(fields::REALLOCATIONS_PER_PASS) == Some(expected)
                );
            }
            r[fields::ALLOCATIONS] = json!(counted);
            r[fields::CHECK_FAILED] = json!(check.err());
            records.push(r);
        }
    }
    Ok((
        json!({ fields::MODE: fields::ALLOCATIONS, fields::COMPILED: compiled(), "params": p.value(), fields::CASES: records }),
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
            "chunk": { "target_bytes": 1024, "min_rows": 8, "max_rows": 1024, "spare_per_column": 1, "segment_blocks": 4 },
            "a4_fraction": 0.1,
            "a5_churn": 64,
            "a6_n": 512,
            "a6_fractions": [0.01, 0.0],
            "b_n": 512,
            "b1_chunks": [{ "label": "x", "target_bytes": 512 }, { "label": "none", "target_bytes": null }],
            "b2_fractions": [0.1],
            "c_sizes": [128],
            "c2_point": [100.0, -200.0, 300.0],
            "c2_radius": 800.0,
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
        let done = timed(&ParamsReader::new(&p));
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
        assert!(timed(&ParamsReader::new(&p)).is_err());
        assert!(timed(&ParamsReader::new(&params(&["Z"]))).is_err());
    }
}
