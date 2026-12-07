//! The measured program of the preparatory bench `prep-scene-formats`, for one build (with or
//! without the `simd` option of toml_parser) and one part. The bench's command
//! (`bench/prep-scene-formats/`) owns the settings and their defaults, builds this program,
//! runs its parts and computes the statistics; launched alone, it is not a measure.
//!
//! ```text
//! prep-scene-formats-work describe
//! prep-scene-formats-work generate --dir <d> --sizes <n,…> --seed <s> --output <file>
//! prep-scene-formats-work read --dir <d> --sizes <n,…> --cases <id,…> --skip <id@n,…|-> --chunk <bytes>
//!                         --samples <k> --sample-ms <ms> --warmup-ms <ms> --order-seed <s> --output <file>
//! prep-scene-formats-work peak --dir <d> --objects <n> --case <id|baseline/<form>> --chunk <bytes>
//! prep-scene-formats-work parallel --dir <d> --objects <n> --chunks <bytes,…> --threads <n,…>
//!                         --samples <k> --sample-ms <ms> --warmup-ms <ms> --order-seed <s> --output <file>
//! prep-scene-formats-work floats --timing-values <n> --exact-values <n> --seed <s>
//!                         --samples <k> --sample-ms <ms> --warmup-ms <ms> --order-seed <s> --output <file>
//! prep-scene-formats-work write --objects <n> --seed <s>
//!                         --samples <k> --sample-ms <ms> --warmup-ms <ms> --order-seed <s> --output <file>
//! prep-scene-formats-work merge --trials <n> --base-objects <n> --added <n> --changed <n> --seed <s>
//!                         --scratch <d> --git <program> --threads <n> --output <file>
//! prep-scene-formats-work durable --dir <d> --counts <n,…> --sizes <bytes,…> --warmup-rounds <n>
//!                         --samples <k> --order-seed <s> --output <file>
//! ```
//!
//! Every file this program writes goes under the folders given (`--dir`, `--scratch`) or to
//! `--output`; the bench's command makes them in a temporary folder and removes them.

mod checksum;
mod data;
mod durable;
mod events;
mod floats;
mod merge;
mod parallel;
mod read;
mod serde_forms;
mod trees;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use bench_runner::arguments::Args;
use bench_runner::timing::Protocol;

/// The name of this program, as its messages on the standard error say it.
const PROGRAM: &str = "prep-scene-formats-work";

/// The value of `--name`, a whole number of at least 1.
fn positive(a: &Args, name: &str) -> Result<usize, String> {
    match a.value(name)? {
        0 => Err(format!("--{name} must be at least 1")),
        n => Ok(n),
    }
}

/// The value of `--name`, whole numbers of at least 1 separated by commas, at least one.
fn positives(a: &Args, name: &str) -> Result<Vec<usize>, String> {
    let list: Vec<usize> = a.values(name)?;
    if list.is_empty() || list.contains(&0) {
        return Err(format!("--{name}: whole numbers of at least 1"));
    }
    Ok(list)
}

/// The value of `--name`, a path.
fn path(a: &Args, name: &str) -> Result<PathBuf, String> {
    Ok(PathBuf::from(a.text(name)?))
}

/// The protocol of a timed part: its samples, their length, the warm-up and the order.
fn protocol(a: &Args) -> Result<Protocol, String> {
    Ok(Protocol {
        samples: positive(a, "samples")?,
        sample: Duration::from_millis(positive(a, "sample-ms")? as u64),
        warmup: Duration::from_millis(positive(a, "warmup-ms")? as u64),
        order_seed: a.value("order-seed")?,
    })
}

/// What this build was compiled for: proof of the build asked for.
fn compiled() -> Value {
    json!({
        "simd": cfg!(feature = "simd"),
        "debug_assertions": cfg!(debug_assertions),
        "target_features": {
            "neon": cfg!(target_feature = "neon"),
            "bf16": cfg!(target_feature = "bf16"),
            "i8mm": cfg!(target_feature = "i8mm"),
        },
    })
}

/// The scene files at each size, the expected checksums, and what each form weighs (Q-SC7).
fn generate(dir: &Path, sizes: &[usize], seed: u64) -> Result<Value, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut out = Vec::new();
    for &n in sizes {
        eprintln!("prep-scene-formats-work: generating {n} objects");
        let scene = data::generate(n, seed);
        let expected = scene.checksum();
        let mut bytes = serde_json::Map::new();
        let order = scene.by_id();
        let mut text = String::new();
        for form in read::FORMS {
            text.clear();
            match form {
                "toml" => {
                    data::write_toml(&scene, &order, None, &mut floats::StdDebug, &mut text);
                }
                "jsonl" => data::write_jsonl(&scene, &order, &mut text),
                "ron" => data::write_ron(&scene, &order, &mut text),
                _ => data::write_kdl(&scene, &order, &mut text),
            }
            let path = read::file(dir, n, form);
            std::fs::write(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
            bytes.insert(form.to_owned(), json!(text.len()));
        }
        bench_runner::write_json(&read::expected_file(dir, n), &expected.to_json())?;
        out.push(json!({ "objects": n, "bytes": bytes, "expected_checksum": expected.to_json() }));
    }
    Ok(json!({ "seed": seed, "floats_written_by": "std-debug ({:?})", "sizes": out }))
}

fn run(part: &str, a: &Args) -> Result<Option<Value>, String> {
    let value = match part {
        "describe" => {
            println!("{}", compiled());
            return Ok(None);
        }
        "generate" => generate(&path(a, "dir")?, &positives(a, "sizes")?, a.value("seed")?)?,
        "read" => read::read(
            &path(a, "dir")?,
            &positives(a, "sizes")?,
            &a.list("cases")?,
            &a.list("skip")?,
            positive(a, "chunk")?,
            protocol(a)?,
        )?,
        "peak" => {
            let value = read::peak(
                &path(a, "dir")?,
                positive(a, "objects")?,
                a.text("case")?,
                positive(a, "chunk")?,
            )?;
            // On the output, not in a file: nothing written after the reading adds to its peak.
            println!("{}", json!({ "compiled": compiled(), "result": value }));
            return Ok(None);
        }
        "parallel" => parallel::parallel(
            &path(a, "dir")?,
            positive(a, "objects")?,
            &positives(a, "chunks")?,
            &positives(a, "threads")?,
            protocol(a)?,
        )?,
        "floats" => floats::floats(
            positive(a, "timing-values")?,
            positive(a, "exact-values")?,
            a.value("seed")?,
            protocol(a)?,
        )?,
        "write" => {
            let scene = data::generate(positive(a, "objects")?, a.value("seed")?);
            floats::whole_file(&scene, protocol(a)?)?
        }
        "merge" => merge::merge(&merge::Params {
            trials: positive(a, "trials")?,
            base_objects: positive(a, "base-objects")?,
            added: positive(a, "added")?,
            changed: positive(a, "changed")?,
            seed: a.value("seed")?,
            scratch: path(a, "scratch")?,
            git: a.text("git")?.to_owned(),
            threads: positive(a, "threads")?,
        })?,
        "durable" => durable::durable(
            &path(a, "dir")?,
            &positives(a, "counts")?,
            &positives(a, "sizes")?,
            a.value("warmup-rounds")?,
            positive(a, "samples")?,
            a.value("order-seed")?,
        )?,
        _ => {
            return Err(format!(
                "unknown part '{part}'; see the head of src/main.rs"
            ));
        }
    };
    Ok(Some(
        json!({ "part": part, "compiled": compiled(), "result": value }),
    ))
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let part = words.first().cloned().unwrap_or_default();
    let outcome = Args::parse(words).and_then(|a| {
        let value = run(a.mode(), &a)?;
        if let Some(value) = value {
            bench_runner::write_json(&path(&a, "output")?, &value)?;
        }
        Ok(())
    });
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("prep-scene-formats-work {part}: {message}");
            ExitCode::FAILURE
        }
    }
}
