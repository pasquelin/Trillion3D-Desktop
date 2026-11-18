//! The command of the preparatory bench `prep-commandes-reveil`: how the frame thread wakes the
//! thread of the host's entry point, for each form (README.md of the bench; demand: bench 1 of
//! `docs/plan/P1-bancs-preparatoires/commandes.md`).
//!
//! From the root of the repository, **from a terminal in the foreground** (README.md, « Pièges
//! connus »):
//!
//! ```text
//! cargo run --manifest-path bench/prep-commandes-reveil/Cargo.toml --target-dir target/bench/prep-commandes-reveil -- [--trial] [--output <file>]
//! ```
//!
//! The machine side is `bench-runner`'s. This command builds the measured program twice (timed;
//! with the counting allocator), runs the timed build several times (candidates and loads in
//! turn); runs again, receiver in the control class, the idle series of a candidate whose
//! latency does not hold; runs the counting build once, then each form at rest; merges, and
//! reads the demand's rules.
//!
//! Settings, besides those of `bench-runner`:
//!
//! | Variable | Default | Meaning |
//! |----------|---------|---------|
//! | `T3DD_PREP_REVEIL_CANDIDATES` | `A1,B1,C1,C2,C3,T` | candidates of the demand |
//! | `T3DD_PREP_REVEIL_RATES` | `60,120,1000` | wakes per second |
//! | `T3DD_PREP_REVEIL_WAKES` | 10000 | timed wakes per candidate, rate and load, over all the runs |
//! | `T3DD_PREP_REVEIL_WARMUP` | 100 | wakes before each series of each run, not timed |
//! | `T3DD_PREP_REVEIL_LOADS` | `idle,saturated` | idle cores; every logical core under a load thread |
//! | `T3DD_PREP_REVEIL_LOAD_THREADS` | `auto` | load threads; `auto`: the logical cores |
//! | `T3DD_PREP_REVEIL_WAKER_CLASS` | `critical` | class of the waker (the frame thread, `ordonnanceur.md`) |
//! | `T3DD_PREP_REVEIL_ENDPOINT_CLASS` | `economy` | class of the entry point's threads (`link.thread_class`) |
//! | `T3DD_PREP_REVEIL_CONTROL_CLASS` | `standard` | class of the receiver in the control series; `none`: no control series |
//! | `T3DD_PREP_REVEIL_CONTENTION_THREADS` | 8 | wakers at once, in the contention series |
//! | `T3DD_PREP_REVEIL_CONTENTION_CALLS` | 100000 | calls of each of them, over all the runs |
//! | `T3DD_PREP_REVEIL_CONTENTION_BLOCK` | 32 | calls timed together in the contention series |
//! | `T3DD_PREP_REVEIL_POLL_INTERVAL_US` | 1000 | the interval of T, in µs |
//! | `T3DD_PREP_REVEIL_CHANNEL_CAPACITY` | 1024 | the bound of C3's channel |
//! | `T3DD_PREP_REVEIL_ACK_TIMEOUT_MS` | 1000 | longest wait of the waker for the receiver to see a wake |
//! | `T3DD_PREP_REVEIL_RUNS` | 3 | runs of the timed build |
//! | `T3DD_PREP_REVEIL_ALLOC_WAKES` | 10000 | wakes per candidate of the counting build |
//! | `T3DD_PREP_REVEIL_ALLOC_RATE` | 1000 | their rate |
//! | `T3DD_PREP_REVEIL_ALLOC_CONTENTION_CALLS` | 10000 | calls per waker of its contention series |
//! | `T3DD_PREP_REVEIL_REST_FORMS` | `a,b,c,t` | forms at rest |
//! | `T3DD_PREP_REVEIL_REST_CONNECTIONS` | `0,2` | clients connected to a form at rest |
//! | `T3DD_PREP_REVEIL_REST_SECONDS` | 60 | duration of a rest |
//! | `T3DD_PREP_REVEIL_REST_SETTLE_SECONDS` | 5 | pause before it |
//! | `T3DD_PREP_REVEIL_REST_RUNS` | 3 | rests of each form, one process each |
//! | `T3DD_PREP_REVEIL_MAX_CONNECTIONS` | 4 | `link.max_connections` of a form at rest |
//! | `T3DD_PREP_COMMANDES_TMPDIR` | `$TMPDIR` | folder of the sockets, outside the repository |
//! | `T3DD_PREP_COMMANDES_SIM_RATE_HZ` | 120 | `frame.sim.rate_hz` (DEC-116): one step is the saturated threshold |

use bench_runner::{Bench, Context, Stop, setting_text, whole_setting};
use prep_commandes_common::{
    self as common, Build, EmptyList, Scratch, choice_setting, joined, list_setting,
    numbers_setting, series_of,
};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const TIMED: Build = Build {
    name: "timed",
    manifest: "bench/prep-commandes-reveil/timed/Cargo.toml",
    folder: "target/bench/prep-commandes-reveil-timed",
    features: "",
    program: "prep-commandes-reveil-timed",
};

const COUNTING: Build = Build {
    name: "counting",
    manifest: "bench/prep-commandes-reveil/timed/Cargo.toml",
    folder: "target/bench/prep-commandes-reveil-counting",
    features: "count-allocations",
    program: "prep-commandes-reveil-timed",
};

const MEASURED_PROGRAMS: &[&str] = &["prep-commandes-reveil-timed"];

const CANDIDATES: [&str; 6] = ["A1", "B1", "C1", "C2", "C3", "T"];

/// The demand's rule of a wake (`commandes.md` §5): its cost on the frame's side.
const WAKER_P99_NS: f64 = 5_000.0;
/// The demand's rule of a wake: its latency.
const LATENCY_P99_NS: f64 = 100_000.0;
/// T is never kept if its cost at rest passes this share of one core.
const POLL_REST_SHARE: f64 = 0.001;
/// The longest name of a socket of a form at rest: `i`, a process number, `.sock`.
const SOCKET_NAME_BYTES: usize = 1 + 10 + 5;
/// The name of this bench in the folder of its temporary files: one place, for the room of its
/// sockets and for the folder itself.
const SCRATCH_NAME: &str = "reveil";
/// The control class that turns the control series off.
const NO_CONTROL: &str = "none";

/// Whether a candidate takes a lock on the waker's side, as read in the source of the pinned
/// versions (README.md, « Verrou : lecture du source »), and where.
fn lock_read_in_source(candidate: &str) -> (bool, &'static str) {
    match candidate {
        "A1" => (
            false,
            "std 1.99.1 (58cf8f9c35), library/std/src/sys/sync/thread_parking/darwin.rs, as read by the architect of commandes.md (§3.1.1): an atomic swap, then dispatch_semaphore_signal only if the thread sleeps; no lock. Read in 1.99.1 and not read again in 1.100.0, the toolchain of this bench (DEC-118): the source of the standard library is not installed on its machine",
        ),
        "B1" => (
            false,
            "mio 1.2.5, src/waker.rs:93 then src/sys/unix/selector/kqueue.rs:253-264: one kevent (EVFILT_USER, NOTE_TRIGGER); no lock in mio",
        ),
        "C1" => (
            false,
            "the standard library's write on a non-blocking socket of a pair: one system call, no lock in user space; the readiness reaches tokio through its kqueue",
        ),
        "C2" => (
            true,
            "tokio 1.54.1, src/sync/notify.rs:696: notify_one takes the mutex of the waiters when a task waits; then the task is scheduled from outside the runtime, src/runtime/scheduler/current_thread/mod.rs:736 -> src/runtime/scheduler/inject.rs:57, the mutex of the inject queue",
        ),
        "C3" => (
            true,
            "tokio 1.54.1, src/sync/mpsc/bounded.rs:925 (try_acquire, atomic), src/sync/mpsc/chan.rs:553 (push into a list of blocks, src/sync/mpsc/block.rs:358 allocates a block when one is full), then the receiving task scheduled from outside the runtime: the mutex of the inject queue (src/runtime/scheduler/inject.rs:57)",
        ),
        _ => (false, "no wake: the waker writes a counter"),
    }
}

/// The median, the 99th and 99.9th percentiles and the largest value of a metric: the rules read
/// the 99th, the others are published without a threshold.
fn spread(metric: &Value) -> Value {
    json!({ "p50": metric["p50"], "p99": metric["p99"], "p999": metric["p999"], "max": metric["max"] })
}

/// The mean cost of one call in blocks of `calls` calls: the median block and the mean block,
/// each divided by `calls`. The percentiles of the tail are those of the blocks: a call held up
/// in a block shows there whole, where a division would spread it over the block.
fn mean_per_call(blocks: &Value, calls: f64) -> Value {
    let per = |key: &str| blocks[key].as_f64().map(|v| v / calls.max(1.0));
    json!({ "median_block": per("p50"), "mean_block": per("mean") })
}

struct Params {
    candidates: Vec<String>,
    rates: Vec<u64>,
    wakes: u64,
    warmup: u64,
    loads: Vec<String>,
    load_threads: Option<u64>,
    waker_class: String,
    endpoint_class: String,
    contention_threads: u64,
    contention_calls: u64,
    contention_block: u64,
    control_class: Option<String>,
    poll_interval_us: u64,
    channel_capacity: u64,
    ack_timeout_ms: u64,
    runs: u64,
    alloc_wakes: u64,
    alloc_rate: u64,
    alloc_contention_calls: u64,
    rest_forms: Vec<String>,
    rest_connections: Vec<u64>,
    rest_seconds: u64,
    rest_settle_seconds: u64,
    rest_runs: u64,
    max_connections: u64,
    rate_hz: u64,
    temporary: PathBuf,
    recorded: Map<String, Value>,
}

impl Params {
    /// Whether the series under `load` (`idle`, `saturated`) are measured.
    fn measures(&self, load: &str) -> bool {
        self.loads.iter().any(|l| l == load)
    }
}

#[derive(Default)]
struct PrepCommandesReveil {
    params: Option<Params>,
    builds: Vec<Value>,
    toolchain: Value,
    versions: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepCommandesReveil::default())
}

fn read_params(root: &Path, trial: bool) -> Result<Params, Stop> {
    let least = if trial { 1 } else { 100 };
    let load_threads = match setting_text("T3DD_PREP_REVEIL_LOAD_THREADS")?.as_deref() {
        None | Some("auto") => None,
        Some(text) => Some(
            text.parse::<u64>()
                .ok()
                .filter(|n| *n >= 1)
                .ok_or_else(|| {
                    Stop::Usage(format!(
                        "T3DD_PREP_REVEIL_LOAD_THREADS: 'auto' or a whole number, not '{text}'"
                    ))
                })?,
        ),
    };
    let runs = whole_setting("T3DD_PREP_REVEIL_RUNS", 3, 1)?;
    let wakes = whole_setting("T3DD_PREP_REVEIL_WAKES", 10_000, least)?;
    let contention_calls = whole_setting("T3DD_PREP_REVEIL_CONTENTION_CALLS", 100_000, least)?;
    if runs > wakes.min(contention_calls) {
        return Err(Stop::Usage(
            "T3DD_PREP_REVEIL_RUNS must not exceed the wakes and the calls".into(),
        ));
    }
    let max_connections = whole_setting("T3DD_PREP_REVEIL_MAX_CONNECTIONS", 4, 1)?;
    let rest_connections = numbers_setting(
        "T3DD_PREP_REVEIL_REST_CONNECTIONS",
        "0,2",
        0,
        EmptyList::Refused,
    )?;
    if rest_connections.iter().any(|c| *c > max_connections) {
        return Err(Stop::Usage(
            "T3DD_PREP_REVEIL_REST_CONNECTIONS: more than T3DD_PREP_REVEIL_MAX_CONNECTIONS".into(),
        ));
    }
    let temporary = common::temporary_folder(root)?;
    common::socket_room(&temporary, SCRATCH_NAME, SOCKET_NAME_BYTES)?;
    let mut control_classes = common::CLASSES.to_vec();
    control_classes.push(NO_CONTROL);
    let control_class = choice_setting(
        "T3DD_PREP_REVEIL_CONTROL_CLASS",
        "standard",
        &control_classes,
    )?;
    Ok(Params {
        candidates: list_setting(
            "T3DD_PREP_REVEIL_CANDIDATES",
            &CANDIDATES.join(","),
            &CANDIDATES,
            EmptyList::Refused,
        )?,
        rates: numbers_setting(
            "T3DD_PREP_REVEIL_RATES",
            "60,120,1000",
            1,
            EmptyList::Refused,
        )?,
        wakes,
        warmup: whole_setting("T3DD_PREP_REVEIL_WARMUP", 100, 1)?,
        loads: list_setting(
            "T3DD_PREP_REVEIL_LOADS",
            "idle,saturated",
            &["idle", "saturated"],
            EmptyList::Refused,
        )?,
        load_threads,
        waker_class: choice_setting("T3DD_PREP_REVEIL_WAKER_CLASS", "critical", &common::CLASSES)?,
        endpoint_class: choice_setting(
            "T3DD_PREP_REVEIL_ENDPOINT_CLASS",
            "economy",
            &common::CLASSES,
        )?,
        contention_threads: whole_setting("T3DD_PREP_REVEIL_CONTENTION_THREADS", 8, 0)?,
        contention_calls,
        contention_block: whole_setting("T3DD_PREP_REVEIL_CONTENTION_BLOCK", 32, 1)?,
        control_class: (control_class != NO_CONTROL).then_some(control_class),
        poll_interval_us: whole_setting("T3DD_PREP_REVEIL_POLL_INTERVAL_US", 1000, 1)?,
        channel_capacity: whole_setting("T3DD_PREP_REVEIL_CHANNEL_CAPACITY", 1024, 1)?,
        ack_timeout_ms: whole_setting("T3DD_PREP_REVEIL_ACK_TIMEOUT_MS", 1000, 1)?,
        runs,
        alloc_wakes: whole_setting("T3DD_PREP_REVEIL_ALLOC_WAKES", 10_000, 1)?,
        alloc_rate: whole_setting("T3DD_PREP_REVEIL_ALLOC_RATE", 1000, 1)?,
        alloc_contention_calls: whole_setting(
            "T3DD_PREP_REVEIL_ALLOC_CONTENTION_CALLS",
            10_000,
            1,
        )?,
        rest_forms: list_setting(
            "T3DD_PREP_REVEIL_REST_FORMS",
            "a,b,c,t",
            &["a", "b", "c", "t"],
            EmptyList::Refused,
        )?,
        rest_connections,
        rest_seconds: whole_setting("T3DD_PREP_REVEIL_REST_SECONDS", 60, 1)?,
        rest_settle_seconds: whole_setting("T3DD_PREP_REVEIL_REST_SETTLE_SECONDS", 5, 0)?,
        rest_runs: whole_setting("T3DD_PREP_REVEIL_REST_RUNS", 3, 1)?,
        max_connections,
        rate_hz: whole_setting(common::SIM_RATE_SETTING, common::DEFAULT_SIM_RATE_HZ, 1)?,
        temporary,
        recorded: common::build_environment()?,
    })
}

impl PrepCommandesReveil {
    fn params(&self) -> Result<&Params, Stop> {
        self.params
            .as_ref()
            .ok_or_else(|| Stop::Failed("the settings were not read".into()))
    }
}

/// The words of a mode of the measured program: the mode, then `--name value` for each pair.
fn mode_words<const N: usize>(mode: &str, pairs: [(&str, String); N]) -> Vec<String> {
    let mut words = Vec::with_capacity(1 + 2 * N);
    words.push(mode.to_owned());
    for (name, value) in pairs {
        words.push(format!("--{name}"));
        words.push(value);
    }
    words
}

/// The arguments of the `run`s of one build of the measured program: what the settings give,
/// and what this build, or this control series, measures.
struct RunArgs<'a> {
    p: &'a Params,
    candidates: &'a [String],
    rates: &'a [u64],
    loads: &'a [String],
    /// The class of the receivers.
    endpoint_class: &'a str,
    /// Timed wakes over all the runs.
    wakes: u64,
    /// Contending wakers; 0: no contention series.
    contention_threads: u64,
    /// Calls of each contending waker over all the runs.
    contention_calls: u64,
    /// The runs the wakes and the calls are split over.
    runs: u64,
    load_threads: u64,
}

impl RunArgs<'_> {
    fn words(&self, run: u64, output: &Path) -> Vec<String> {
        let p = self.p;
        mode_words(
            "run",
            [
                ("output", output.display().to_string()),
                ("candidates", self.candidates.join(",")),
                ("rates", joined(self.rates)),
                (
                    "wakes",
                    common::share_of_run(self.wakes, self.runs, run).to_string(),
                ),
                ("warmup", p.warmup.to_string()),
                ("loads", self.loads.join(",")),
                ("load-threads", self.load_threads.to_string()),
                ("waker-class", p.waker_class.clone()),
                ("endpoint-class", self.endpoint_class.to_owned()),
                ("contention-threads", self.contention_threads.to_string()),
                (
                    "contention-calls",
                    common::share_of_run(self.contention_calls, self.runs, run).to_string(),
                ),
                ("contention-block", p.contention_block.to_string()),
                ("poll-interval-us", p.poll_interval_us.to_string()),
                ("channel-capacity", p.channel_capacity.to_string()),
                ("ack-timeout-ms", p.ack_timeout_ms.to_string()),
                ("run", run.to_string()),
            ],
        )
    }
}

impl Bench for PrepCommandesReveil {
    fn name(&self) -> &'static str {
        "prep-commandes-reveil"
    }

    fn default_output(&self) -> &'static str {
        "bench/resultats/P1/prep-commandes-reveil.json"
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/prep-commandes-reveil/Cargo.toml --target-dir target/bench/prep-commandes-reveil --"
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        MEASURED_PROGRAMS
    }

    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop> {
        let p = read_params(root, trial)?;
        let written = json!({
            "candidates": p.candidates,
            "rates": p.rates,
            "wakes": p.wakes,
            "warmup": p.warmup,
            "loads": p.loads,
            "load_threads": p.load_threads.map_or(json!("auto"), |n| json!(n)),
            "waker_class": p.waker_class,
            "endpoint_class": p.endpoint_class,
            "contention_threads": p.contention_threads,
            "contention_calls": p.contention_calls,
            "contention_block": p.contention_block,
            "control_class": p.control_class.as_deref().unwrap_or(NO_CONTROL),
            "poll_interval_us": p.poll_interval_us,
            "channel_capacity": p.channel_capacity,
            "ack_timeout_ms": p.ack_timeout_ms,
            "runs": p.runs,
            "alloc_wakes": p.alloc_wakes,
            "alloc_rate": p.alloc_rate,
            "alloc_contention_calls": p.alloc_contention_calls,
            "rest_forms": p.rest_forms,
            "rest_connections": p.rest_connections,
            "rest_seconds": p.rest_seconds,
            "rest_settle_seconds": p.rest_settle_seconds,
            "rest_runs": p.rest_runs,
            "max_connections": p.max_connections,
            "sim_rate_hz": p.rate_hz,
            "temporary_folder": p.temporary.display().to_string(),
            "build_environment": p.recorded,
        });
        self.params = Some(p);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        self.toolchain = common::toolchain(&context.root)?;
        self.versions = common::resolved_versions(
            &context.root,
            COUNTING.manifest,
            COUNTING.features,
            &[
                "tokio",
                "mio",
                "nix",
                "gdt-cpus",
                "stats_alloc",
                "serde_json",
            ],
        )?;
        self.builds = vec![TIMED.run(context)?, COUNTING.run(context)?];
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        let load_threads = p
            .load_threads
            .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get() as u64));
        let timed = RunArgs {
            p,
            candidates: &p.candidates,
            rates: &p.rates,
            loads: &p.loads,
            endpoint_class: &p.endpoint_class,
            wakes: p.wakes,
            contention_threads: p.contention_threads,
            contention_calls: p.contention_calls,
            runs: p.runs,
            load_threads,
        };
        let program = TIMED.program_path(&context.root);
        let measured =
            common::run_and_merge(context, "timed", &program, p.runs, &|run, output| {
                timed.words(run, output)
            })?;
        let series = measured.summarised();
        let resolution = measured.describe["clock_resolution_ns"].as_f64();
        let under_one_step = shares_under_one_step(&measured.merged, resolution);
        drop(measured.merged);
        // The control series, right after the timed ones: the same series, the receiver in the
        // control class; published beside, the verdict unchanged.
        let idle_only = ["idle".to_owned()];
        let (mut control, mut control_runs) = (Vec::new(), Vec::new());
        // Without a control class, `control_needed` gives none: the class is never `none` here.
        let class = p.control_class.as_deref().unwrap_or(NO_CONTROL);
        for (candidate, rates) in control_needed(&series, p) {
            let one = [candidate];
            let args = RunArgs {
                p,
                candidates: &one,
                rates: &rates,
                loads: &idle_only,
                endpoint_class: class,
                wakes: p.wakes,
                contention_threads: 0,
                contention_calls: 0,
                runs: p.runs,
                load_threads,
            };
            let label = format!("control-{}", one[0]);
            let runs = common::run_and_merge(context, &label, &program, p.runs, &|run, output| {
                args.words(run, output)
            })?;
            control.extend(runs.summarised().into_iter().map(|mut s| {
                let id = format!("control/{class}/{}", s["id"].as_str().unwrap_or(""));
                s["id"] = json!(id);
                s
            }));
            control_runs.push(runs.log);
        }
        let counting_args = RunArgs {
            p,
            candidates: &p.candidates,
            rates: &[p.alloc_rate],
            loads: &idle_only,
            endpoint_class: &p.endpoint_class,
            wakes: p.alloc_wakes,
            contention_threads: p.contention_threads,
            contention_calls: p.alloc_contention_calls,
            runs: 1,
            load_threads,
        };
        let counted = common::run_and_merge(
            context,
            "counting",
            &COUNTING.program_path(&context.root),
            1,
            &|run, output| counting_args.words(run, output),
        )?;
        let scratch = Scratch::create(&p.temporary, SCRATCH_NAME)?;
        let (mut rest, mut rest_runs) = (Vec::new(), Vec::new());
        for form in &p.rest_forms {
            let connections: &[u64] = if form == "t" {
                &[0]
            } else {
                &p.rest_connections
            };
            for &n in connections {
                let label = format!("rest-{form}-{n}");
                let words = |_: u64, output: &Path| {
                    mode_words(
                        "idle",
                        [
                            ("form", form.clone()),
                            ("connections", n.to_string()),
                            ("seconds", p.rest_seconds.to_string()),
                            ("settle-seconds", p.rest_settle_seconds.to_string()),
                            ("scratch", scratch.path().display().to_string()),
                            ("endpoint-class", p.endpoint_class.clone()),
                            ("poll-interval-us", p.poll_interval_us.to_string()),
                            ("max-connections", p.max_connections.to_string()),
                            ("output", output.display().to_string()),
                        ],
                    )
                };
                let runs = common::run_and_merge(context, &label, &program, p.rest_runs, &words)?;
                rest.extend(runs.merged.iter().map(rest_summary));
                rest_runs.push(runs.log);
            }
        }
        drop(scratch);
        let counted_series = counted.summarised();
        let step = common::step_ns(p.rate_hz);
        let read = Read {
            series: &series,
            counted: &counted_series,
            control: &control,
            under_one_step: &under_one_step,
        };
        let verdicts = candidates_rule(&read, p, step);
        let forms = forms_rule(&verdicts, &rest, p);
        Ok(json!({
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "builds": self.builds,
            "describe": measured.describe,
            "load_threads": load_threads,
            "noise_rule": common::NOISE_RULE,
            "runs": measured.log,
            "control_runs": control_runs,
            "counting_runs": counted.log,
            "rest_runs": rest_runs,
            "rules": {
                "candidates": verdicts,
                "forms": forms,
            },
            "series": series,
            "control_series": control,
            "counting_series": counted_series,
            "rest": rest,
            "raw_samples": context.raw.join("timed-merged.json").display().to_string(),
        }))
    }
}

/// The values of `metric` in a merged series (its samples, one per run for a form at rest).
fn samples_of(merged: &Value, metric: &str) -> Vec<f64> {
    merged["samples"][metric]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_f64)
        .collect()
}

/// A form at rest over its runs: the share of one core each run took, their median, least and
/// largest; the threads of the process in each run, and whether they were the same in every
/// run; the voluntary switches per second, likewise.
fn rest_summary(merged: &Value) -> Value {
    let (cpu, wall) = (samples_of(merged, "cpu_ns"), samples_of(merged, "wall_ns"));
    // Each run's value over its own wall time, in ns.
    let per_wall_ns = |values: &[f64], scale: f64| -> Vec<f64> {
        values
            .iter()
            .zip(&wall)
            .map(|(v, w)| if *w > 0.0 { v / w * scale } else { f64::NAN })
            .collect()
    };
    let mut shares = per_wall_ns(&cpu, 1.0);
    let by_run = shares.clone();
    let mut switches = per_wall_ns(&samples_of(merged, "voluntary_switches"), 1e9);
    let threads: Vec<u64> = samples_of(merged, "threads_of_process")
        .iter()
        .map(|t| *t as u64)
        .collect();
    let share = common::summary(&mut shares);
    let switches = common::summary(&mut switches);
    // Each run's value of `metric` over the whole rest, and their median.
    let by_run_and_median = |metric: &str| {
        let mut values = samples_of(merged, metric);
        let by_run = values.clone();
        json!({ "by_run": by_run, "p50": common::summary(&mut values)["p50"] })
    };
    let mut out = json!({
        "id": merged["id"],
        "info": merged["info"],
        "runs": merged["runs"],
        "share_of_one_core_by_run": by_run,
        "share_of_one_core": { "p50": share["p50"], "min": share["min"], "max": share["max"] },
        "cpu_ns_per_second_p50": share["p50"].as_f64().map(|s| s * 1e9),
        "user_ns": by_run_and_median("user_ns"),
        "system_ns": by_run_and_median("system_ns"),
        "involuntary_switches": by_run_and_median("involuntary_switches"),
        "threads_of_process_by_run": threads,
        "same_threads_every_run": threads.windows(2).all(|w| w[0] == w[1]),
        "voluntary_switches_per_second": { "p50": switches["p50"], "min": switches["min"], "max": switches["max"] },
    });
    if let Some(by_run) = merged.get("info_by_run") {
        out["info_by_run"] = by_run.clone();
    }
    out
}

/// For each contention series, the share of its blocks shorter than one step of the clock
/// (`resolution`, from `describe`): how near the step its figures are.
fn shares_under_one_step(merged: &[Value], resolution: Option<f64>) -> Map<String, Value> {
    merged
        .iter()
        .filter_map(|s| {
            let id = s["id"]
                .as_str()
                .filter(|id| id.starts_with("contention/"))?;
            let mut blocks = samples_of(s, "block_ns");
            blocks.extend(samples_of(s, "refused_block_ns"));
            let share = resolution.filter(|_| !blocks.is_empty()).map(|step| {
                blocks.iter().filter(|b| **b < step).count() as f64 / blocks.len() as f64
            });
            Some((id.to_owned(), json!(share)))
        })
        .collect()
}

/// What the rules read of one paced series: its cost, its latency, and whether every timed
/// wake was seen with a latency (none unseen, as many latencies as wakes).
struct Paced<'a> {
    series: &'a Value,
}

impl Paced<'_> {
    fn metric(&self, name: &str) -> &Value {
        &self.series["metrics"][name]
    }

    fn counter(&self, name: &str) -> Option<u64> {
        self.series["counters"][name].as_u64()
    }

    /// Every timed wake seen within the timeout, each with a latency.
    fn complete(&self) -> bool {
        let wakes = self.counter("wakes");
        self.counter("unseen_wakes") == Some(0)
            && wakes.is_some_and(|w| w > 0)
            && self.metric("latency_ns")["count"].as_u64() == wakes
    }

    /// The latency's 99th percentile at most `limit`, every timed wake seen.
    fn latency_within(&self, limit: f64) -> bool {
        self.complete()
            && self.metric("latency_ns")["p99"]
                .as_f64()
                .is_some_and(|v| v <= limit)
    }

    fn json(&self) -> Value {
        json!({
            "call_ns": spread(self.metric("call_ns")),
            "latency_ns": spread(self.metric("latency_ns")),
            "timed_wakes": self.counter("wakes"),
            "latency_samples": self.metric("latency_ns")["count"],
            "unseen_wakes": self.counter("unseen_wakes"),
            "late_wakes": self.counter("late_wakes"),
            "every_wake_seen": self.complete(),
        })
    }
}

fn paced<'a>(series: &'a [Value], id: &str) -> Paced<'a> {
    Paced {
        series: series_of(series, id),
    }
}

/// The candidates whose latency does not hold on idle cores in the entry point's class, with
/// the rates where it does not: their control series, when there is a control class other
/// than the entry point's and idle cores are measured. T is a witness: none for it.
fn control_needed(series: &[Value], p: &Params) -> Vec<(String, Vec<u64>)> {
    let wanted = p
        .control_class
        .as_ref()
        .is_some_and(|c| *c != p.endpoint_class)
        && p.measures("idle");
    if !wanted {
        return Vec::new();
    }
    p.candidates
        .iter()
        .filter(|c| *c != "T")
        .filter_map(|candidate| {
            let rates: Vec<u64> = p
                .rates
                .iter()
                .copied()
                .filter(|rate| {
                    !paced(series, &format!("idle/{candidate}/{rate}hz"))
                        .latency_within(LATENCY_P99_NS)
                })
                .collect();
            (!rates.is_empty()).then(|| (candidate.clone(), rates))
        })
        .collect()
}

/// What the rules read: the merged series of the timed build, of the counting build, the
/// control series, and the share of each contention series under one step of the clock.
struct Read<'a> {
    series: &'a [Value],
    counted: &'a [Value],
    control: &'a [Value],
    under_one_step: &'a Map<String, Value>,
}

/// The control series of `candidate`, published beside its verdict; or why there is none.
fn control_of(read: &Read, p: &Params, candidate: &str) -> Value {
    let Some(class) = p.control_class.as_deref() else {
        return json!("not run: T3DD_PREP_REVEIL_CONTROL_CLASS is none");
    };
    let rates: Vec<Value> = p
        .rates
        .iter()
        .filter_map(|rate| {
            let id = format!("control/{class}/idle/{candidate}/{rate}hz");
            let s = paced(read.control, &id);
            (!s.series.is_null()).then(|| {
                json!({
                    "rate_hz": rate,
                    "series": id,
                    "reading": s.json(),
                    "latency_p99_at_most_100_us": s.latency_within(LATENCY_P99_NS),
                })
            })
        })
        .collect();
    if rates.is_empty() {
        return json!(if class == p.endpoint_class {
            "not run: the receiver is already in the control class"
        } else if !p.measures("idle") {
            "not run: idle cores are not measured"
        } else {
            "not run: the latency holds on idle cores at every rate"
        });
    }
    json!({ "receiver_class": class, "rates": rates })
}

/// What the contention series of `candidate` gives: the blocks where every call was given apart
/// from those with a refusal, each by its blocks (median, 99th and 99.9th percentiles, largest)
/// and by the mean cost of a call; the share of blocks under one step of the clock.
fn contention_of(read: &Read, p: &Params, candidate: &str) -> Value {
    let id = format!("contention/{candidate}/{}threads", p.contention_threads);
    let s = series_of(read.series, &id);
    if s.is_null() {
        return json!("not measured");
    }
    let calls = s["info"]["calls_per_block"].as_f64().unwrap_or(1.0);
    let (given, refused) = (&s["metrics"]["block_ns"], &s["metrics"]["refused_block_ns"]);
    json!({
        "series": id,
        "calls_per_block": s["info"]["calls_per_block"],
        "block_ns_all_given": spread(given),
        "block_ns_with_a_refusal": spread(refused),
        "mean_per_call_ns_all_given": mean_per_call(given, calls),
        "mean_per_call_ns_with_a_refusal": mean_per_call(refused, calls),
        "blocks_all_given": s["metrics"]["block_ns"]["count"],
        "blocks_with_a_refusal": s["metrics"]["refused_block_ns"]["count"],
        "refused_calls": s["counters"]["refused_wakes"],
        "share_of_blocks_under_one_clock_step": read.under_one_step.get(&id).cloned().unwrap_or(Value::Null),
    })
}

/// For each candidate: its cost on the waker's side (p99 ≤ 5 µs at every rate, idle cores), its
/// allocations (none, reallocations included, counting build), its lock (read in the source;
/// the contention series published beside), its latency (p99 ≤ 100 µs at every rate, idle
/// cores, every timed wake seen); under saturated cores, a 99th percentile past one step, or a
/// wake unseen, sets it aside. A load not measured gives `null` to what reads it: `holds` is then `false` only for
/// a lock, an allocation or T, `null` otherwise. The control series published beside.
fn candidates_rule(read: &Read, p: &Params, step: f64) -> Vec<Value> {
    let idle_measured = p.measures("idle");
    let saturated_measured = p.measures("saturated");
    let mut out = Vec::new();
    for candidate in &p.candidates {
        let mut rates = Vec::new();
        let (mut cost_ok, mut latency_ok, mut saturated_ok) = (true, true, true);
        for &rate in &p.rates {
            let idle = paced(read.series, &format!("idle/{candidate}/{rate}hz"));
            cost_ok &= idle.metric("call_ns")["p99"]
                .as_f64()
                .is_some_and(|v| v <= WAKER_P99_NS);
            latency_ok &= idle.latency_within(LATENCY_P99_NS);
            let saturated = paced(read.series, &format!("saturated/{candidate}/{rate}hz"));
            saturated_ok &= saturated.latency_within(step);
            rates.push(json!({
                "rate_hz": rate,
                "idle": if idle_measured { idle.json() } else { json!("not measured") },
                "saturated": if saturated_measured { saturated.json() } else { json!("not measured") },
            }));
        }
        let allocations: Vec<Value> = read
            .counted
            .iter()
            .filter(|s| s["info"]["candidate"] == candidate.as_str())
            .map(|s| json!({ "series": s["id"], "allocations_all_threads": s["counters"]["allocations_all_threads"],
                             "reallocations_all_threads": s["counters"]["reallocations_all_threads"],
                             "bytes_allocated_all_threads": s["counters"]["bytes_allocated_all_threads"] }))
            .collect();
        let allocates = allocations.is_empty() || allocations.iter().any(allocates_in);
        let (takes_lock, source) = lock_read_in_source(candidate);
        let on_idle = |held: bool| {
            if idle_measured {
                json!(held)
            } else {
                Value::Null
            }
        };
        let set_aside = candidate == "T" || allocates || takes_lock;
        let holds = if set_aside {
            json!(false)
        } else {
            on_idle(cost_ok && latency_ok)
        };
        out.push(json!({
            "candidate": candidate,
            "form": form_of(candidate),
            "rates": rates,
            "waker_p99_at_most_5_us": on_idle(cost_ok),
            "latency_p99_at_most_100_us": on_idle(latency_ok),
            "allocations": allocations,
            "allocates": allocates,
            "lock": { "takes_a_lock": takes_lock, "read": source },
            "contention": contention_of(read, p, candidate),
            "holds": holds,
            "saturated_p99_under_one_step": if saturated_measured { json!(saturated_ok) } else { Value::Null },
            "step_ns": step,
            "control": if candidate == "T" { Value::Null } else { control_of(read, p, candidate) },
        }));
    }
    out
}

/// Whether a counted series allocates: a block grown in place of a new one (a reallocation, as
/// a `Vec` or a `String` that grows) is an allocation too; a count missing is read as one.
fn allocates_in(counted: &Value) -> bool {
    ["allocations_all_threads", "reallocations_all_threads"]
        .iter()
        .any(|key| counted[*key].as_u64().is_none_or(|n| n > 0))
}

fn form_of(candidate: &str) -> &'static str {
    match candidate {
        "A1" => "A",
        "B1" => "B",
        "C1" | "C2" | "C3" => "C",
        _ => "none",
    }
}

/// For each form: whether one of its candidates holds (idle cores, then saturated cores, `not
/// measured` when a load they read is not); and its cost at rest. T: not kept if its cost at rest (the median of its
/// runs) passes 0.1 % of one core.
fn forms_rule(candidates: &[Value], rest: &[Value], p: &Params) -> Value {
    let idle_measured = p.measures("idle");
    let saturated_measured = p.measures("saturated");
    let mut forms = Vec::new();
    for (form, name) in [("A", "a"), ("B", "b"), ("C", "c")] {
        let holds: Vec<&Value> = candidates
            .iter()
            .filter(|c| c["form"] == form && c["holds"] == true)
            .collect();
        let saturated: Vec<&Value> = holds
            .iter()
            .filter(|c| c["saturated_p99_under_one_step"] == true)
            .map(|c| &c["candidate"])
            .collect();
        let holding: Vec<&Value> = holds.iter().map(|c| &c["candidate"]).collect();
        let at_rest: Vec<&Value> = rest.iter().filter(|r| r["info"]["form"] == name).collect();
        let (that_hold, has_one) = if idle_measured {
            (json!(holding), json!(!holding.is_empty()))
        } else {
            (json!("not measured"), json!("not measured"))
        };
        forms.push(json!({
            "form": form,
            "candidates_that_hold": that_hold,
            "has_a_candidate_that_holds": has_one,
            "candidates_that_hold_under_saturated_cores": if idle_measured && saturated_measured { json!(saturated) } else { json!("not measured") },
            "at_rest": at_rest,
        }));
    }
    let poll = rest.iter().find(|r| r["info"]["form"] == "t");
    let share = poll.and_then(|r| r["share_of_one_core"]["p50"].as_f64());
    json!({
        "rule": "a candidate holds if its call costs at most 5 µs at the 99th percentile, without allocation (a reallocation is one) nor lock, and wakes in at most 100 µs at the 99th percentile, every timed wake seen (every rate, idle cores); one that takes a lock is set aside whatever its time; under saturated cores, a 99th percentile of the latency past one step (1 / frame.sim.rate_hz), or a wake unseen, sets it aside; T is never kept if its cost at rest (median of its runs) passes 0.1 % of one core. The 99.9th percentile and the largest value are published without a threshold; the control series too, without changing a verdict",
        "forms": forms,
        "poll_witness": {
            "share_of_one_core_at_rest": share,
            "limit": POLL_REST_SHARE,
            "never_kept": share.is_none_or(|s| s > POLL_REST_SHARE),
            "interval_us": p.poll_interval_us,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_locks_read_are_those_the_demand_expects() {
        assert!(!lock_read_in_source("A1").0);
        assert!(!lock_read_in_source("B1").0);
        assert!(!lock_read_in_source("C1").0);
        assert!(lock_read_in_source("C2").0);
        assert!(lock_read_in_source("C3").0);
    }

    #[test]
    fn the_candidates_are_those_of_the_measured_program() {
        let source = include_str!("../timed/src/wake.rs");
        assert_eq!(
            bench_runner::listed_in_source(source, "CANDIDATES"),
            Some(CANDIDATES.map(str::to_owned).to_vec())
        );
    }

    fn params(loads: &[&str]) -> Params {
        Params {
            candidates: vec!["A1".into(), "C2".into()],
            rates: vec![60],
            wakes: 1,
            warmup: 1,
            loads: loads.iter().map(|l| (*l).to_owned()).collect(),
            load_threads: None,
            waker_class: "unset".into(),
            endpoint_class: "economy".into(),
            contention_threads: 8,
            contention_calls: 1,
            contention_block: 1,
            control_class: Some("standard".into()),
            poll_interval_us: 1000,
            channel_capacity: 1,
            ack_timeout_ms: 1,
            runs: 1,
            alloc_wakes: 1,
            alloc_rate: 1,
            alloc_contention_calls: 1,
            rest_forms: vec![],
            rest_connections: vec![],
            rest_seconds: 1,
            rest_settle_seconds: 0,
            rest_runs: 1,
            max_connections: 4,
            rate_hz: 120,
            temporary: PathBuf::from("/tmp"),
            recorded: Map::new(),
        }
    }

    /// A paced series: `unseen` wakes unseen out of 100, each seen one with a latency.
    fn s(id: &str, call: f64, latency: f64, unseen: u64) -> Value {
        json!({ "id": id,
            "metrics": {
                "call_ns": { "p50": 1.0, "p99": call, "max": call },
                "latency_ns": { "count": 100 - unseen, "p50": 1.0, "p99": latency, "max": latency } },
            "counters": { "wakes": 100, "unseen_wakes": unseen } })
    }

    fn counted() -> Vec<Value> {
        vec![
            json!({ "id": "idle/A1/1000hz", "info": { "candidate": "A1" },
                    "counters": { "allocations_all_threads": 0, "reallocations_all_threads": 0 } }),
            json!({ "id": "idle/C2/1000hz", "info": { "candidate": "C2" },
                    "counters": { "allocations_all_threads": 0, "reallocations_all_threads": 0 } }),
        ]
    }

    fn rule(series: &[Value], control: &[Value], p: &Params) -> Vec<Value> {
        let read = Read {
            series,
            counted: &counted(),
            control,
            under_one_step: &Map::new(),
        };
        candidates_rule(&read, p, common::step_ns(120))
    }

    #[test]
    fn a_candidate_holds_on_its_cost_its_latency_its_allocations_and_its_lock() {
        let p = params(&["idle", "saturated"]);
        let series = vec![
            s("idle/A1/60hz", 5000.0, 100_000.0, 0),
            s("saturated/A1/60hz", 1.0, 9_000_000.0, 0),
            s("idle/C2/60hz", 1.0, 1.0, 0),
            s("saturated/C2/60hz", 1.0, 1.0, 0),
        ];
        let v = rule(&series, &[], &p);
        assert_eq!(v[0]["holds"], true);
        assert_eq!(v[0]["saturated_p99_under_one_step"], false);
        assert_eq!(v[1]["holds"], false, "C2 takes a lock");
        let forms = forms_rule(&v, &[], &p);
        assert_eq!(forms["forms"][0]["candidates_that_hold"], json!(["A1"]));
        assert_eq!(
            forms["forms"][0]["candidates_that_hold_under_saturated_cores"],
            json!([])
        );
        assert_eq!(forms["poll_witness"]["never_kept"], true);
    }

    /// A wake unseen is no latency: the series does not hold, whatever its percentiles.
    #[test]
    fn a_wake_unseen_does_not_hold() {
        let p = params(&["idle", "saturated"]);
        let series = vec![
            s("idle/A1/60hz", 1.0, 1.0, 1),
            s("saturated/A1/60hz", 1.0, 1.0, 1),
            s("idle/C2/60hz", 1.0, 1.0, 0),
        ];
        let v = rule(&series, &[], &p);
        assert_eq!(v[0]["holds"], false);
        assert_eq!(v[0]["saturated_p99_under_one_step"], false);
        assert_eq!(v[0]["rates"][0]["idle"]["unseen_wakes"], 1);
        assert_eq!(
            control_needed(&series, &p),
            vec![("A1".to_owned(), vec![60])]
        );
    }

    /// Saturated cores not measured: no verdict on them, never « held ».
    #[test]
    fn saturated_cores_not_measured_give_no_verdict() {
        let p = params(&["idle"]);
        let v = rule(&[s("idle/A1/60hz", 1.0, 1.0, 0)], &[], &p);
        assert_eq!(v[0]["holds"], true);
        assert_eq!(v[0]["saturated_p99_under_one_step"], Value::Null);
        let forms = forms_rule(&v, &[], &p);
        assert_eq!(
            forms["forms"][0]["candidates_that_hold_under_saturated_cores"],
            "not measured"
        );
    }

    /// The control series is asked for a latency that does not hold, published beside, and
    /// changes no verdict.
    #[test]
    fn the_control_series_is_published_without_changing_the_verdict() {
        let p = params(&["idle"]);
        let series = vec![
            s("idle/A1/60hz", 1.0, 200_000.0, 0),
            s("idle/C2/60hz", 1.0, 1.0, 0),
        ];
        assert_eq!(
            control_needed(&series, &p),
            vec![("A1".to_owned(), vec![60])]
        );
        let control = vec![s("control/standard/idle/A1/60hz", 1.0, 1.0, 0)];
        let v = rule(&series, &control, &p);
        assert_eq!(v[0]["holds"], false);
        assert_eq!(
            v[0]["control"]["rates"][0]["latency_p99_at_most_100_us"],
            true
        );
        assert_eq!(
            v[1]["control"],
            "not run: the latency holds on idle cores at every rate"
        );
        let off = Params {
            control_class: None,
            ..params(&["idle"])
        };
        assert!(control_needed(&series, &off).is_empty());
        let same = Params {
            control_class: Some("economy".into()),
            ..params(&["idle"])
        };
        assert!(control_needed(&series, &same).is_empty());
    }

    #[test]
    fn a_form_at_rest_is_read_run_by_run() {
        let merged = json!({ "id": "rest/t/0conn", "info": { "form": "t" }, "runs": 3,
            "samples": { "cpu_ns": [1.0, 3.0, 100.0], "wall_ns": [1000.0, 1000.0, 1000.0],
                         "voluntary_switches": [1.0, 1.0, 1.0], "threads_of_process": [2.0, 2.0, 3.0],
                         "user_ns": [4.0, 1.0, 9.0] } });
        let r = rest_summary(&merged);
        assert_eq!(r["share_of_one_core"]["p50"], 0.003);
        assert_eq!(r["share_of_one_core"]["max"], 0.1);
        assert_eq!(r["threads_of_process_by_run"], json!([2, 2, 3]));
        assert_eq!(r["same_threads_every_run"], false);
        assert!(r.get("info_by_run").is_none());
        assert_eq!(r["user_ns"]["by_run"], json!([4.0, 1.0, 9.0]));
        assert_eq!(r["user_ns"]["p50"], 4.0);
        let forms = forms_rule(&[], &[r], &params(&["idle"]));
        assert_eq!(forms["poll_witness"]["never_kept"], true);
    }

    /// The tail of the contention is that of the blocks, never divided; the median and the
    /// mean block give the mean cost of a call.
    #[test]
    fn contention_blocks_keep_their_tail() {
        let merged = vec![json!({ "id": "contention/A1/8threads",
            "samples": { "block_ns": [10.0, 100.0], "refused_block_ns": [] } })];
        let shares = shares_under_one_step(&merged, Some(41.0));
        assert_eq!(shares["contention/A1/8threads"], 0.5);
        let per = mean_per_call(&json!({ "p50": 64.0, "mean": 96.0, "p99": 320.0 }), 32.0);
        assert_eq!(per["median_block"], 2.0);
        assert_eq!(per["mean_block"], 3.0);
        assert!(per.get("p99").is_none());
        let p = params(&["idle"]);
        let blocks = json!({ "p50": 64.0, "mean": 96.0, "p99": 320.0, "p999": 400.0,
                             "max": 10_000.0 });
        let series = vec![json!({ "id": "contention/A1/8threads",
            "info": { "calls_per_block": 32 },
            "metrics": { "block_ns": blocks, "refused_block_ns": { "count": 0 } } })];
        let read = Read {
            series: &series,
            counted: &[],
            control: &[],
            under_one_step: &Map::new(),
        };
        let c = contention_of(&read, &p, "A1");
        assert_eq!(c["block_ns_all_given"]["p99"], 320.0);
        assert_eq!(c["block_ns_all_given"]["max"], 10_000.0);
        assert_eq!(c["mean_per_call_ns_all_given"]["median_block"], 2.0);
    }

    /// A block that grows (a reallocation, no new allocation) allocates: the candidate does
    /// not hold, and its reallocations are published; a count missing allocates too.
    #[test]
    fn a_reallocation_is_an_allocation() {
        let p = params(&["idle"]);
        let series = vec![s("idle/A1/60hz", 1.0, 1.0, 0)];
        let grown = vec![
            json!({ "id": "idle/A1/1000hz", "info": { "candidate": "A1" },
            "counters": { "allocations_all_threads": 0, "reallocations_all_threads": 1 } }),
        ];
        let read = Read {
            series: &series,
            counted: &grown,
            control: &[],
            under_one_step: &Map::new(),
        };
        let v = candidates_rule(&read, &p, common::step_ns(120));
        assert_eq!(v[0]["allocates"], true);
        assert_eq!(v[0]["holds"], false);
        assert_eq!(v[0]["allocations"][0]["reallocations_all_threads"], 1);
        assert!(!allocates_in(&json!({
            "allocations_all_threads": 0, "reallocations_all_threads": 0 })));
        assert!(allocates_in(&json!({ "allocations_all_threads": 0 })));
        assert!(allocates_in(&json!({
            "allocations_all_threads": 2, "reallocations_all_threads": 0 })));
    }

    /// Idle cores not measured: no verdict on them, never « does not hold » for want of them.
    #[test]
    fn idle_cores_not_measured_give_no_verdict() {
        let p = params(&["saturated"]);
        let v = rule(&[s("saturated/A1/60hz", 1.0, 1.0, 0)], &[], &p);
        assert_eq!(v[0]["holds"], Value::Null);
        assert_eq!(v[0]["waker_p99_at_most_5_us"], Value::Null);
        assert_eq!(v[0]["latency_p99_at_most_100_us"], Value::Null);
        assert_eq!(v[0]["rates"][0]["idle"], "not measured");
        assert_eq!(v[1]["holds"], false, "C2 takes a lock");
        assert_eq!(v[0]["control"], "not run: idle cores are not measured");
        let forms = forms_rule(&v, &[], &p);
        assert_eq!(forms["forms"][0]["candidates_that_hold"], "not measured");
        assert_eq!(
            forms["forms"][0]["has_a_candidate_that_holds"],
            "not measured"
        );
        assert_eq!(
            forms["forms"][0]["candidates_that_hold_under_saturated_cores"],
            "not measured"
        );
    }
}
