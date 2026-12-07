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
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use bench_runner::timing::Protocol;

/// The name of this program, as its messages on the standard error say it.
const PROGRAM: &str = "prep-scene-formats-work";

/// The arguments of a part, by name.
struct Args(HashMap<String, String>);

impl Args {
    fn parse(words: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut map = HashMap::new();
        let mut words = words.peekable();
        while let Some(word) = words.next() {
            let name = word.strip_prefix("--").ok_or(format!(
                "unexpected argument '{word}'; see the head of src/main.rs"
            ))?;
            let value = words.next().ok_or(format!("--{name} needs a value"))?;
            if map.insert(name.to_owned(), value).is_some() {
                return Err(format!("--{name} given twice"));
            }
        }
        Ok(Args(map))
    }

    fn text(&self, name: &str) -> Result<&str, String> {
        self.0
            .get(name)
            .map(String::as_str)
            .ok_or(format!("--{name} is required"))
    }

    fn number<T: std::str::FromStr>(&self, name: &str) -> Result<T, String> {
        let text = self.text(name)?;
        text.trim()
            .parse()
            .map_err(|_| format!("--{name}: cannot read '{text}'"))
    }

    fn positive(&self, name: &str) -> Result<usize, String> {
        match self.number(name)? {
            0 => Err(format!("--{name} must be at least 1")),
            n => Ok(n),
        }
    }

    fn list(&self, name: &str) -> Result<Vec<usize>, String> {
        let text = self.text(name)?;
        let list: Vec<usize> = text
            .split(',')
            .map(|s| s.trim().parse())
            .collect::<Result<_, _>>()
            .map_err(|_| format!("--{name}: cannot read '{text}'"))?;
        if list.is_empty() || list.contains(&0) {
            return Err(format!("--{name}: whole numbers of at least 1"));
        }
        Ok(list)
    }

    fn words(&self, name: &str) -> Result<Vec<String>, String> {
        let text = self.text(name)?;
        Ok(if text == "-" {
            Vec::new()
        } else {
            text.split(',').map(|s| s.trim().to_owned()).collect()
        })
    }

    fn path(&self, name: &str) -> Result<PathBuf, String> {
        Ok(PathBuf::from(self.text(name)?))
    }

    fn protocol(&self) -> Result<Protocol, String> {
        Ok(Protocol {
            samples: self.positive("samples")?,
            sample: Duration::from_millis(self.positive("sample-ms")? as u64),
            warmup: Duration::from_millis(self.positive("warmup-ms")? as u64),
            order_seed: self.number("order-seed")?,
        })
    }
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

fn write_output(path: &Path, value: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(path, text + "\n").map_err(|e| format!("{}: {e}", path.display()))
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
        write_output(&read::expected_file(dir, n), &expected.to_json())?;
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
        "generate" => generate(&a.path("dir")?, &a.list("sizes")?, a.number("seed")?)?,
        "read" => read::read(
            &a.path("dir")?,
            &a.list("sizes")?,
            &a.words("cases")?,
            &a.words("skip")?,
            a.positive("chunk")?,
            a.protocol()?,
        )?,
        "peak" => {
            let value = read::peak(
                &a.path("dir")?,
                a.positive("objects")?,
                a.text("case")?,
                a.positive("chunk")?,
            )?;
            // On the output, not in a file: nothing written after the reading adds to its peak.
            println!("{}", json!({ "compiled": compiled(), "result": value }));
            return Ok(None);
        }
        "parallel" => parallel::parallel(
            &a.path("dir")?,
            a.positive("objects")?,
            &a.list("chunks")?,
            &a.list("threads")?,
            a.protocol()?,
        )?,
        "floats" => floats::floats(
            a.positive("timing-values")?,
            a.positive("exact-values")?,
            a.number("seed")?,
            a.protocol()?,
        )?,
        "write" => {
            let scene = data::generate(a.positive("objects")?, a.number("seed")?);
            floats::whole_file(&scene, a.protocol()?)?
        }
        "merge" => merge::merge(&merge::Params {
            trials: a.positive("trials")?,
            base_objects: a.positive("base-objects")?,
            added: a.positive("added")?,
            changed: a.positive("changed")?,
            seed: a.number("seed")?,
            scratch: a.path("scratch")?,
            git: a.text("git")?.to_owned(),
            threads: a.positive("threads")?,
        })?,
        "durable" => durable::durable(
            &a.path("dir")?,
            &a.list("counts")?,
            &a.list("sizes")?,
            a.number("warmup-rounds")?,
            a.positive("samples")?,
            a.number("order-seed")?,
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
    let mut words = std::env::args().skip(1);
    let part = words.next().unwrap_or_default();
    let outcome = Args::parse(words).and_then(|a| {
        let value = run(&part, &a)?;
        if let Some(value) = value {
            write_output(&a.path("output")?, &value)?;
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
