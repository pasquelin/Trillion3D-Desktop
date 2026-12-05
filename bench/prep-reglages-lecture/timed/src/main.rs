//! The timed program of the preparatory bench `prep-reglages-lecture`, for one count of readers.
//! The bench's command (`bench/prep-reglages-lecture/`) owns the settings and their defaults,
//! builds this program, and runs it once per count of readers; launched alone, it is not a
//! measure.
//!
//! ```text
//! prep-reglages-lecture-timed --describe
//! prep-reglages-lecture-timed --params <json> --output <file> --raw <file>
//! ```
//!
//! `--describe` prints what the build was compiled for. `--output` receives the summary of every
//! series, `--raw` every pass.
//!
//! A series is one form of the read (`forms.rs`) under one writer (`harness.rs`). The series run
//! in rounds: each round runs every series for its share of the passes, in an order drawn from
//! the seed, so that a slow drift of the machine falls on every series alike.

mod forms;
mod harness;
mod stats;

use bench_runner::ParamsReader;
use bench_runner::SplitMix64;
use forms::Form;
use harness::{Column, Kept, Ran, Run, Writer, Writing, run_series};
use serde_json::{Value, json};
use stats::summary;
use std::process::ExitCode;
use std::time::Duration;

/// Nanoseconds in a second: the one conversion of seconds to nanoseconds of the timed program.
pub const NS_PER_SECOND: u64 = 1_000_000_000;
/// Nanoseconds in a millisecond.
const NS_PER_MS: u64 = 1_000_000;

/// A duration in whole nanoseconds; a duration past 584 years is held at the largest.
pub fn nanos(d: Duration) -> u64 {
    u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)
}

/// What this build was compiled for.
fn compiled() -> Value {
    json!({
        "debug_assertions": cfg!(debug_assertions),
        "target_arch": std::env::consts::ARCH,
        // A few extensions of each architecture the engine targets: the command checks that
        // each is on exactly when the level read turns it on, and that one at least is on.
        // `rcpc` and `lse` change the instructions of the atomic rivals on aarch64 (the
        // acquiring load, the read-modify-write of a lock).
        "target_features": {
            "neon": cfg!(target_feature = "neon"),
            "bf16": cfg!(target_feature = "bf16"),
            "i8mm": cfg!(target_feature = "i8mm"),
            "rcpc": cfg!(target_feature = "rcpc"),
            "lse": cfg!(target_feature = "lse"),
            "sse2": cfg!(target_feature = "sse2"),
            "sse4.2": cfg!(target_feature = "sse4.2"),
            "avx2": cfg!(target_feature = "avx2"),
            "fma": cfg!(target_feature = "fma"),
            "avx512f": cfg!(target_feature = "avx512f"),
        },
        "available_parallelism": std::thread::available_parallelism().map(usize::from).ok(),
        // What each source is aligned to: the command refuses a cache line wider than this.
        "own_line_bytes": forms::LINE_ALIGNMENT,
    })
}

/// What a launch is asked, read from `--params`.
struct Asked {
    readers: usize,
    forms: Vec<Form>,
    writers: Vec<Writer>,
    column_length: usize,
    warmup: u64,
    warmup_limit_ns: u64,
    passes: u64,
    rounds: u64,
    series_limit_ns: u64,
    rate_hz: u64,
    seed: u64,
    clock_changes: u64,
}

fn size(reader: &ParamsReader, key: &str) -> Result<usize, String> {
    usize::try_from(reader.whole(key)?).map_err(|_| format!("--params: '{key}' is too large"))
}

impl Asked {
    fn read(reader: &ParamsReader) -> Result<Self, String> {
        let forms = reader
            .texts("forms")?
            .iter()
            .map(|f| Form::from_id(f).ok_or(format!("unknown form '{f}'")))
            .collect::<Result<_, _>>()?;
        let writers = reader
            .texts("writers")?
            .iter()
            .map(|w| Writer::from_id(w).ok_or(format!("unknown writer '{w}'")))
            .collect::<Result<_, _>>()?;
        Ok(Asked {
            readers: size(reader, "readers")?.max(1),
            forms,
            writers,
            column_length: size(reader, "column_length")?,
            warmup: reader.whole("warmup_passes")?,
            warmup_limit_ns: reader.whole("warmup_limit_ms")?.saturating_mul(NS_PER_MS),
            passes: reader.whole("passes")?.max(1),
            rounds: reader.whole("rounds")?.max(1),
            series_limit_ns: reader.whole("series_limit_ms")?.saturating_mul(NS_PER_MS),
            rate_hz: reader.whole("rate_hz")?.max(1),
            seed: reader.whole("seed")?,
            clock_changes: reader.whole("clock_changes")?,
        })
    }
}

/// The series of a launch: R0 once, without a writer (it has nothing to write); every other form
/// under each writer asked.
fn series(forms: &[Form], writers: &[Writer]) -> Vec<(Form, Writer)> {
    let mut out = Vec::new();
    for &form in forms {
        if form == Form::Local {
            out.push((form, Writer::None));
        } else {
            out.extend(writers.iter().map(|&w| (form, w)));
        }
    }
    out
}

/// The kept passes of round `round` out of `rounds`: the passes shared out, the first rounds
/// taking one more each while some are left.
fn passes_of_round(passes: u64, rounds: u64, round: u64) -> u64 {
    passes / rounds + u64::from(round < passes % rounds)
}

/// What every run of one series gave, rounds put together.
struct Pooled {
    readers: Vec<Kept>,
    writes: u64,
    write_span_ns: u64,
    writer_allocations: Option<u64>,
    warmed: Vec<u64>,
    cut_short: bool,
}

impl Pooled {
    fn new(readers: usize) -> Self {
        Pooled {
            readers: (0..readers).map(|_| Kept::default()).collect(),
            writes: 0,
            write_span_ns: 0,
            writer_allocations: None,
            warmed: Vec::new(),
            cut_short: false,
        }
    }

    fn add(&mut self, ran: Ran) {
        for (pooled, kept) in self.readers.iter_mut().zip(ran.readers) {
            pooled.ns.extend(kept.ns);
            pooled.allocations.extend(kept.allocations);
        }
        self.writes += ran.writes;
        self.write_span_ns = self.write_span_ns.saturating_add(ran.write_span_ns);
        if let Some(a) = ran.writer_allocations {
            *self.writer_allocations.get_or_insert(0) += a;
        }
        self.warmed.push(ran.warmed);
        self.cut_short |= ran.cut_short;
    }

    /// The summary of the series: the time of a pass and of a read, pooled over the readers;
    /// each reader's median; the allocations; the writes.
    fn summary(&self, form: Form, writer: Writer, column_length: usize) -> Value {
        let mut pooled: Vec<f64> = self
            .readers
            .iter()
            .flat_map(|k| k.ns.iter().map(|&n| n as f64))
            .collect();
        pooled.sort_by(f64::total_cmp);
        let medians: Vec<f64> = self
            .readers
            .iter()
            .map(|k| {
                let mut own: Vec<f64> = k.ns.iter().map(|&n| n as f64).collect();
                own.sort_by(f64::total_cmp);
                bench_runner::quantile(&own, 0.5)
            })
            .collect();
        let counts = self.readers.iter().flat_map(|k| k.allocations.iter());
        let per_second = if self.write_span_ns == 0 {
            0.0
        } else {
            self.writes as f64 * NS_PER_SECOND as f64 / self.write_span_ns as f64
        };
        json!({
            "form": form.id(),
            "writer": writer.id(),
            "written_by": Writing::of(form, writer).words(),
            "warmup_passes_per_run": self.warmed,
            "kept_passes_per_reader": self.readers.iter().map(|k| k.ns.len()).collect::<Vec<_>>(),
            "cut_short": self.cut_short,
            "pass_ns": summary(&pooled, 1.0),
            "read_ns": summary(&pooled, column_length.max(1) as f64),
            "pass_p50_ns_per_reader": medians,
            "allocations": {
                "passes": counts.clone().count(),
                "passes_with_any": counts.clone().filter(|&&c| c > 0).count(),
                "total": counts.clone().sum::<u64>(),
                "most_in_a_pass": counts.max().copied().unwrap_or(0),
                "writer_after_its_first_write": self.writer_allocations,
            },
            "writes": {
                "count": self.writes,
                "span_ns": self.write_span_ns,
                "per_second": per_second,
            },
        })
    }

    fn raw(&self, form: Form, writer: Writer) -> Value {
        json!({
            "form": form.id(),
            "writer": writer.id(),
            "pass_ns_per_reader": self.readers.iter().map(|k| &k.ns).collect::<Vec<_>>(),
            "allocations_per_reader": self.readers.iter().map(|k| &k.allocations).collect::<Vec<_>>(),
        })
    }
}

/// Runs every series of the launch, in rounds; the summary and the raw passes.
fn measure(asked: &Asked) -> Result<(Value, Value), String> {
    let step = bench_runner::clock_step_ns(asked.clock_changes)
        .ok_or("the step of the clock cannot be read: no change asked")?;
    let mut rng = SplitMix64::new(asked.seed);
    let mut columns: Vec<Column> = (0..asked.readers)
        .map(|_| Column {
            // Values in [1, 2]: normal, and normal once scaled (`forms::WRITTEN`). The column
            // written starts at a value too, not zero, so that each of its pages is touched (and
            // made) here, before any pass.
            x: (0..asked.column_length)
                .map(|_| 1.0 + rng.unit() as f32)
                .collect(),
            y: vec![1.0; asked.column_length],
        })
        .collect();
    let list = series(&asked.forms, &asked.writers);
    let mut pooled: Vec<Pooled> = list.iter().map(|_| Pooled::new(asked.readers)).collect();
    let run_limit_ns = asked.series_limit_ns / asked.rounds;
    for round in 0..asked.rounds {
        let passes = passes_of_round(asked.passes, asked.rounds, round);
        if passes == 0 {
            continue;
        }
        for k in rng.order(list.len()) {
            let (form, writer) = list[k];
            eprintln!(
                "prep-reglages-lecture-timed: {} readers, round {}/{}: {} under {}",
                asked.readers,
                round + 1,
                asked.rounds,
                form.id(),
                writer.id()
            );
            let run = Run {
                form,
                writer,
                warmup: asked.warmup,
                warmup_limit_ns: asked.warmup_limit_ns,
                passes,
                limit_ns: run_limit_ns,
                rate_hz: asked.rate_hz,
            };
            pooled[k].add(run_series(&run, &mut columns)?);
        }
    }
    let summaries: Vec<Value> = list
        .iter()
        .zip(&pooled)
        .map(|(&(f, w), p)| p.summary(f, w, asked.column_length))
        .collect();
    let raw: Vec<Value> = list
        .iter()
        .zip(&pooled)
        .map(|(&(f, w), p)| p.raw(f, w))
        .collect();
    Ok((
        json!({
            "readers": asked.readers,
            "clock_step_ns": step,
            "run_limit_ns": run_limit_ns,
            "series": summaries,
        }),
        json!({ "series": raw }),
    ))
}

fn arguments() -> Result<Vec<(String, String)>, String> {
    let mut args = std::env::args().skip(1);
    let mut given = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--describe" => given.push((arg, String::new())),
            "--params" | "--output" | "--raw" => {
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
    Ok(given)
}

fn run() -> Result<(), String> {
    let given = arguments()?;
    let get = |name: &str| {
        given
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
            .ok_or(format!("{name} is required"))
    };
    if given.iter().any(|(k, _)| k == "--describe") {
        println!("{}", compiled());
        return Ok(());
    }
    let params: Value =
        serde_json::from_str(&get("--params")?).map_err(|e| format!("--params: {e}"))?;
    let asked = Asked::read(&ParamsReader(&params))?;
    let (summary, raw) = measure(&asked)?;
    let write = |path: String, value: &Value| {
        std::fs::write(&path, value.to_string()).map_err(|e| format!("{path}: {e}"))
    };
    write(
        get("--output")?,
        &json!({ "compiled": compiled(), "params": params, "result": summary }),
    )?;
    write(get("--raw")?, &raw)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("prep-reglages-lecture-timed: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_control_runs_once_and_every_other_form_under_each_writer() {
        let list = series(&Form::ALL, &Writer::ALL);
        assert_eq!(list.len(), 1 + 5 * 3);
        assert_eq!(list.iter().filter(|(f, _)| *f == Form::Local).count(), 1);
        assert!(list.contains(&(Form::Local, Writer::None)));
        let without_none = series(&[Form::Local, Form::Lock], &[Writer::Rate]);
        assert_eq!(
            without_none,
            [(Form::Local, Writer::None), (Form::Lock, Writer::Rate)]
        );
    }

    #[test]
    fn the_passes_are_shared_out_over_the_rounds() {
        let shares: Vec<u64> = (0..4).map(|r| passes_of_round(10, 4, r)).collect();
        assert_eq!(shares, [3, 3, 2, 2]);
        assert_eq!((0..5).map(|r| passes_of_round(3, 5, r)).sum::<u64>(), 3);
    }

    /// A small launch, end to end: every series summed up, each reader's passes kept.
    #[test]
    fn a_launch_sums_up_every_series() {
        let params = json!({
            "readers": 2, "forms": ["R0", "R1", "R4"], "writers": ["none", "continuous"],
            "column_length": 32, "warmup_passes": 1, "warmup_limit_ms": 1000, "passes": 4, "rounds": 2,
            "series_limit_ms": 60_000, "rate_hz": 120, "seed": 1, "clock_changes": 10,
        });
        let asked = Asked::read(&ParamsReader(&params));
        assert!(asked.is_ok());
        let Ok(asked) = asked else { return };
        let measured = measure(&asked);
        assert!(measured.is_ok(), "{:?}", measured.err());
        let Ok((summary, raw)) = measured else { return };
        let series = summary["series"].as_array().cloned().unwrap_or_default();
        assert_eq!(series.len(), 5);
        for s in &series {
            assert_eq!(s["kept_passes_per_reader"], json!([4, 4]), "{s}");
            assert_eq!(s["allocations"]["passes_with_any"], json!(0), "{s}");
        }
        assert_eq!(raw["series"].as_array().map(Vec::len), Some(5));
    }
}
