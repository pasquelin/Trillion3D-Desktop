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
//! turn), the counting build once, then each form at rest; merges, and reads the demand's rules.
//!
//! Settings, besides those of `bench-runner`:
//!
//! | Variable | Default | Meaning |
//! |----------|---------|---------|
//! | `T3DD_PREP_REVEIL_CANDIDATES` | `A1,B1,C1,C2,C3,T` | candidates of the demand |
//! | `T3DD_PREP_REVEIL_RATES` | `60,120,1000` | wakes per second |
//! | `T3DD_PREP_REVEIL_WAKES` | 100000 | timed wakes per candidate, rate and load, over all the runs |
//! | `T3DD_PREP_REVEIL_WARMUP` | 100 | wakes before each series of each run, not timed |
//! | `T3DD_PREP_REVEIL_LOADS` | `idle,saturated` | idle cores; every logical core under a load thread |
//! | `T3DD_PREP_REVEIL_LOAD_THREADS` | `auto` | load threads; `auto`: the logical cores |
//! | `T3DD_PREP_REVEIL_WAKER_CLASS` | `critical` | class of the waker (the frame thread, `ordonnanceur.md`) |
//! | `T3DD_PREP_REVEIL_ENDPOINT_CLASS` | `economy` | class of the entry point's threads (`link.thread_class`) |
//! | `T3DD_PREP_REVEIL_CONTENTION_THREADS` | 8 | wakers at once, in the contention series |
//! | `T3DD_PREP_REVEIL_CONTENTION_CALLS` | 100000 | calls of each of them, over all the runs |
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
    self as common, Build, EmptyList, Scratch, choice_setting, joined, list_setting, metric,
    numbers_setting,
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

/// Whether a candidate takes a lock on the waker's side, as read in the source of the pinned
/// versions (README.md, « Verrou : lecture du source »), and where.
fn lock_read_in_source(candidate: &str) -> (bool, &'static str) {
    match candidate {
        "A1" => (
            false,
            "std 1.99.1 (58cf8f9c35), library/std/src/sys/sync/thread_parking/darwin.rs, as read by the architect of commandes.md (§3.1.1): an atomic swap, then dispatch_semaphore_signal only if the thread sleeps; no lock (the source of the toolchain is not installed on the machine of this bench: not read again)",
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

/// The median, the 99th percentile and the largest value of a metric.
fn spread(metric: &Value) -> Value {
    json!({ "p50": metric["p50"], "p99": metric["p99"], "max": metric["max"] })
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
    let wakes = whole_setting("T3DD_PREP_REVEIL_WAKES", 100_000, least)?;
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
    common::socket_room(&temporary, "reveil", SOCKET_NAME_BYTES)?;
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

/// The arguments of the `run`s of one build of the measured program.
struct RunArgs<'a> {
    p: &'a Params,
    rates: &'a [u64],
    loads: &'a [String],
    /// Timed wakes over all the runs.
    wakes: u64,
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
                ("candidates", p.candidates.join(",")),
                ("rates", joined(self.rates)),
                (
                    "wakes",
                    common::share_of_run(self.wakes, self.runs, run).to_string(),
                ),
                ("warmup", p.warmup.to_string()),
                ("loads", self.loads.join(",")),
                ("load-threads", self.load_threads.to_string()),
                ("waker-class", p.waker_class.clone()),
                ("endpoint-class", p.endpoint_class.clone()),
                ("contention-threads", p.contention_threads.to_string()),
                (
                    "contention-calls",
                    common::share_of_run(self.contention_calls, self.runs, run).to_string(),
                ),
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
            TIMED.manifest,
            TIMED.features,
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
            rates: &p.rates,
            loads: &p.loads,
            wakes: p.wakes,
            contention_calls: p.contention_calls,
            runs: p.runs,
            load_threads,
        };
        let program = TIMED.program_path(&context.root);
        let measured =
            common::run_and_merge(context, "timed", &program, p.runs, &|run, output| {
                timed.words(run, output)
            })?;
        let idle_only = ["idle".to_owned()];
        let counting_args = RunArgs {
            p,
            rates: &[p.alloc_rate],
            loads: &idle_only,
            wakes: p.alloc_wakes,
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
        let scratch = Scratch::create(&p.temporary, "reveil")?;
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
        let series = measured.summarised();
        let counted_series = counted.summarised();
        let step = common::step_ns(p.rate_hz);
        let verdicts = candidates_rule(&series, &counted_series, p, step);
        let forms = forms_rule(&verdicts, &rest, p);
        Ok(json!({
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "builds": self.builds,
            "describe": measured.describe,
            "load_threads": load_threads,
            "noise_rule": common::NOISE_RULE,
            "runs": measured.log,
            "counting_runs": counted.log,
            "rest_runs": rest_runs,
            "rules": {
                "candidates": verdicts,
                "forms": forms,
            },
            "series": series,
            "counting_series": counted_series,
            "rest": rest,
            "raw_samples": context.raw.join("timed-merged.json").display().to_string(),
        }))
    }
}

/// A form at rest over its runs: the share of one core each run took, and their median; the
/// threads of the process (the same in every run, or the list says otherwise).
fn rest_summary(merged: &Value) -> Value {
    let runs = merged["runs"].as_u64().unwrap_or(1).max(1);
    let counters = &merged["counters"];
    let count = |name: &str| counters[name].as_u64().unwrap_or(0) as f64;
    let wall = count("wall_ns");
    let per_wall_ns = |value: f64| if wall > 0.0 { value / wall } else { f64::NAN };
    let share = per_wall_ns(count("cpu_ns"));
    json!({
        "id": merged["id"],
        "info": merged["info"],
        "runs": runs,
        "share_of_one_core": share,
        "cpu_ns_per_second": share * 1e9,
        "threads_of_process_per_run": count("threads_of_process") / runs as f64,
        "voluntary_switches_per_second": per_wall_ns(count("voluntary_switches")) * 1e9,
        "counters": counters,
    })
}

/// For each candidate: its cost on the waker's side (p99 ≤ 5 µs at every rate, idle cores), its
/// allocations (none, counting build), its lock (read in the source; the contention series
/// published beside), its latency (p99 ≤ 100 µs at every rate, idle cores); under saturated
/// cores, a 99th percentile past one step sets it aside.
fn candidates_rule(series: &[Value], counted: &[Value], p: &Params, step: f64) -> Vec<Value> {
    let saturated_measured = p.loads.iter().any(|l| l == "saturated");
    let mut out = Vec::new();
    for candidate in &p.candidates {
        let mut rates = Vec::new();
        let (mut cost_ok, mut latency_ok, mut saturated_ok) = (true, true, true);
        for &rate in &p.rates {
            let idle = format!("idle/{candidate}/{rate}hz");
            let cost = metric(series, &idle, "call_ns");
            let latency = metric(series, &idle, "latency_ns");
            cost_ok &= cost["p99"].as_f64().is_some_and(|v| v <= WAKER_P99_NS);
            latency_ok &= latency["p99"].as_f64().is_some_and(|v| v <= LATENCY_P99_NS);
            let saturated = format!("saturated/{candidate}/{rate}hz");
            let s = metric(series, &saturated, "latency_ns");
            if saturated_measured {
                saturated_ok &= s["p99"].as_f64().is_some_and(|v| v <= step);
            }
            rates.push(json!({
                "rate_hz": rate,
                "call_ns": spread(cost),
                "latency_ns": spread(latency),
                "saturated_latency_ns": spread(s),
            }));
        }
        let allocations: Vec<Value> = counted
            .iter()
            .filter(|s| s["info"]["candidate"] == candidate.as_str())
            .map(|s| json!({ "series": s["id"], "allocations_all_threads": s["counters"]["allocations_all_threads"],
                             "bytes_allocated_all_threads": s["counters"]["bytes_allocated_all_threads"] }))
            .collect();
        let allocates = allocations.is_empty()
            || allocations
                .iter()
                .any(|a| a["allocations_all_threads"].as_u64().is_none_or(|n| n > 0));
        let (takes_lock, read) = lock_read_in_source(candidate);
        let contention = metric(
            series,
            &format!("contention/{candidate}/{}threads", p.contention_threads),
            "call_ns",
        );
        let holds = candidate != "T" && cost_ok && latency_ok && !allocates && !takes_lock;
        out.push(json!({
            "candidate": candidate,
            "form": form_of(candidate),
            "rates": rates,
            "waker_p99_at_most_5_us": cost_ok,
            "latency_p99_at_most_100_us": latency_ok,
            "allocations": allocations,
            "allocates": allocates,
            "lock": { "takes_a_lock": takes_lock, "read": read },
            "contention_call_ns": spread(contention),
            "holds": holds,
            "saturated_p99_under_one_step": saturated_ok,
            "step_ns": step,
        }));
    }
    out
}

fn form_of(candidate: &str) -> &'static str {
    match candidate {
        "A1" => "A",
        "B1" => "B",
        "C1" | "C2" | "C3" => "C",
        _ => "none",
    }
}

/// For each form: whether one of its candidates holds (idle cores, then saturated cores); and
/// its cost at rest. T: not kept if its cost at rest passes 0.1 % of one core.
fn forms_rule(candidates: &[Value], rest: &[Value], p: &Params) -> Value {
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
        forms.push(json!({
            "form": form,
            "candidates_that_hold": holding,
            "has_a_candidate_that_holds": !holding.is_empty(),
            "candidates_that_hold_under_saturated_cores": saturated,
            "at_rest": at_rest,
        }));
    }
    let poll = rest.iter().find(|r| r["info"]["form"] == "t");
    let share = poll.and_then(|r| r["share_of_one_core"].as_f64());
    json!({
        "rule": "a candidate holds if its call costs at most 5 µs at the 99th percentile, without allocation nor lock, and wakes in at most 100 µs at the 99th percentile (every rate, idle cores); one that takes a lock is set aside whatever its time; under saturated cores, a 99th percentile of the latency past one step (1 / frame.sim.rate_hz) sets it aside; T is never kept if its cost at rest passes 0.1 % of one core",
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

    #[test]
    fn a_candidate_holds_on_its_cost_its_latency_its_allocations_and_its_lock() {
        let s = |id: &str, call: f64, latency: f64| {
            json!({ "id": id, "metrics": {
                "call_ns": { "p50": 1.0, "p99": call, "max": call },
                "latency_ns": { "p50": 1.0, "p99": latency, "max": latency } } })
        };
        let p = Params {
            candidates: vec!["A1".into(), "C2".into()],
            rates: vec![60],
            wakes: 1,
            warmup: 1,
            loads: vec!["idle".into(), "saturated".into()],
            load_threads: None,
            waker_class: "unset".into(),
            endpoint_class: "unset".into(),
            contention_threads: 8,
            contention_calls: 1,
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
        };
        let series = vec![
            s("idle/A1/60hz", 5000.0, 100_000.0),
            s("saturated/A1/60hz", 1.0, 9_000_000.0),
            s("idle/C2/60hz", 1.0, 1.0),
            s("saturated/C2/60hz", 1.0, 1.0),
        ];
        let counted = vec![
            json!({ "id": "idle/A1/1000hz", "info": { "candidate": "A1" },
                    "counters": { "allocations_all_threads": 0 } }),
            json!({ "id": "idle/C2/1000hz", "info": { "candidate": "C2" },
                    "counters": { "allocations_all_threads": 0 } }),
        ];
        let v = candidates_rule(&series, &counted, &p, common::step_ns(120));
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
}
