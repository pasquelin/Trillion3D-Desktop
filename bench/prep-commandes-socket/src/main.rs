//! The command of the preparatory bench `prep-commandes-socket`: the local socket of the host
//! (Unix domain or TCP on the local loop), its three forms (A, B, C), and the hop the relay of
//! the `t3dd` tool adds (README.md of the bench; demand: bench 2 of
//! `docs/plan/P1-bancs-preparatoires/commandes.md`).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --manifest-path bench/prep-commandes-socket/Cargo.toml --target-dir target/bench/prep-commandes-socket -- [--trial] [--output <file>]
//! ```
//!
//! The machine side is `bench-runner`'s; this command builds the measured program (`timed/`),
//! runs it several times (the groups of series in turn from one run to the next), merges the
//! runs, and reads the demand's rules on the merged statistics.
//!
//! Settings, besides those of `bench-runner` (each an environment variable, its default
//! here):
//!
//! | Variable | Default | Meaning |
//! |----------|---------|---------|
//! | `T3DD_PREP_SOCKET_FORMS` | `a,b,c` | forms of the host's entry point |
//! | `T3DD_PREP_SOCKET_TRANSPORTS` | `unix,tcp` | sockets: Unix domain, TCP on `127.0.0.1` |
//! | `T3DD_PREP_SOCKET_SIZES` | `256,4096,65536,4194304` | message sizes, in bytes |
//! | `T3DD_PREP_SOCKET_ROUND_TRIPS` | 10000 | timed round trips per client and series, over all the runs |
//! | `T3DD_PREP_SOCKET_WARMUP` | 200 | round trips per client before each series of each run, not timed |
//! | `T3DD_PREP_SOCKET_CLIENTS` | `1,4` | clients at once |
//! | `T3DD_PREP_SOCKET_HOPS` | `1,2` | 1: client to host; 2: through the relay |
//! | `T3DD_PREP_SOCKET_SATURATED_SIZES` | `256,4096` | sizes of the « saturated cores » variant (one client, one hop); empty (`""`): no such variant |
//! | `T3DD_PREP_SOCKET_SATURATED_ROUND_TRIPS` | 10000 | its round trips per series |
//! | `T3DD_PREP_SOCKET_LOAD_THREADS` | `auto` | load threads of that variant; `auto`: the logical cores |
//! | `T3DD_PREP_SOCKET_SERVER_CLASS` | `economy` | class of the server's threads (`link.thread_class`) |
//! | `T3DD_PREP_SOCKET_RELAY_CLASS` | `unset` | class of the relay's thread |
//! | `T3DD_PREP_SOCKET_MAX_CONNECTIONS` | 4 | `link.max_connections` of the server |
//! | `T3DD_PREP_SOCKET_MAX_FRAME_BYTES` | 67108864 | largest message the server takes |
//! | `T3DD_PREP_SOCKET_READ_BUFFER_BYTES` | 65536 | first buffer of a connection of form B |
//! | `T3DD_PREP_SOCKET_CHECKED_ROUND_TRIPS` | 200 | round trips per client after each series of each run, untimed, each answer compared byte for byte (the warm-up's answers are compared too); at least 1 |
//! | `T3DD_PREP_SOCKET_CONNECT_TRIES` | 1000 | tries to connect, while a closed connection is still counted |
//! | `T3DD_PREP_SOCKET_CONNECT_PAUSE_MS` | 2 | pause between two tries to connect, in ms |
//! | `T3DD_PREP_SOCKET_RUNS` | 3 | runs of the measured program |
//! | `T3DD_PREP_SOCKET_SEED` | 20261117 | seed of the messages |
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
use std::sync::OnceLock;

const TIMED: Build = Build {
    name: "timed",
    manifest: "bench/prep-commandes-socket/timed/Cargo.toml",
    folder: "target/bench/prep-commandes-socket-timed",
    features: "",
    program: "prep-commandes-socket-timed",
};

const MEASURED_PROGRAMS: &[&str] = &[TIMED.program];

/// The demand's budget of an `immediate` round trip, 256 bytes (`commandes.md` §6).
const BUDGET_P50_NS: f64 = 100_000.0;
const BUDGET_P99_NS: f64 = 500_000.0;
/// (b), as the demand writes it: TCP is taken only if faster by this share or more at the 99th
/// percentile. DEC-130 removes such thresholds: its reading is published beside
/// ([`unix_or_tcp_beyond_noise`]), and the architect decides.
const TCP_GAIN_SHARE: f64 = 0.20;
/// (c): the relay is kept if its hop costs at most this at the 99th percentile.
const RELAY_HOP_256_NS: f64 = 200_000.0;
const RELAY_HOP_64K_NS: f64 = 2_000_000.0;
/// The longest name of a socket in the folder of the run: `h` or `r`, a process number (at most
/// 10 digits), a form, `.sock`.
const SOCKET_NAME_BYTES: usize = 1 + 10 + 1 + 5;
/// The name of the bench in the folder of the run (`common::Scratch`).
const SCRATCH_NAME: &str = "socket";
/// The two sizes rules (b) and (c) read.
const SMALL: u64 = 256;
const MEDIUM: u64 = 65_536;
/// The clients rule (a) reads: one, then four (`link.max_connections`).
const BUDGET_CLIENTS: [u64; 2] = [1, 4];
/// The forms the rules (a), (b), (c) read, whatever `T3DD_PREP_SOCKET_FORMS` says: a form not
/// measured is said so.
const FORMS: [&str; 3] = ["a", "b", "c"];
/// The transport the verdicts (a) and (c) read.
const VERDICT_TRANSPORT: &str = "unix";
/// The demand on the transport read (bench 2, « Transport lu par les verdicts »), in the result.
const TRANSPORT_READ: &str = "the verdicts (a) and (c) read the socket of the Unix domain, the \
                              host's under macOS and Linux in the design; the TCP series are \
                              published beside, without a verdict (they inform on Windows, not \
                              measured here); the verdict (b) compares the two transports";

/// The result file of a measure of every form: the published one.
const PUBLISHED_OUTPUT: &str = "bench/resultats/P1/prep-commandes-socket.json";
const OUTPUT_EXTENSION: &str = ".json";
/// The result file of a measure, named from the forms once the settings are read
/// ([`output_of`]): `bench-runner` asks for it after them.
static OUTPUT: OnceLock<String> = OnceLock::new();

/// The result file of a measure: the published name when every form runs; otherwise the forms
/// run, in the order of [`FORMS`] (`-a` for form A alone), so that a measure again never takes
/// the name of the published one.
fn output_of(forms: &[String]) -> String {
    if FORMS.iter().all(|f| forms.iter().any(|g| g == f)) {
        return PUBLISHED_OUTPUT.to_owned();
    }
    let mut name = PUBLISHED_OUTPUT
        .strip_suffix(OUTPUT_EXTENSION)
        .unwrap_or(PUBLISHED_OUTPUT)
        .to_owned();
    name.push('-');
    name.extend(
        FORMS
            .iter()
            .filter(|f| forms.iter().any(|g| g == *f))
            .copied(),
    );
    name.push_str(OUTPUT_EXTENSION);
    name
}

/// The settings of the bench, as read.
struct Params {
    forms: Vec<String>,
    transports: Vec<String>,
    sizes: Vec<u64>,
    round_trips: u64,
    warmup: u64,
    clients: Vec<u64>,
    hops: Vec<u64>,
    saturated_sizes: Vec<u64>,
    saturated_round_trips: u64,
    load_threads: Option<u64>,
    server_class: String,
    relay_class: String,
    max_connections: u64,
    max_frame_bytes: u64,
    read_buffer_bytes: u64,
    checked_round_trips: u64,
    connect_tries: u64,
    connect_pause_ms: u64,
    runs: u64,
    seed: u64,
    rate_hz: u64,
    temporary: PathBuf,
    recorded: Map<String, Value>,
}

#[derive(Default)]
struct PrepCommandesSocket {
    params: Option<Params>,
    build: Value,
    toolchain: Value,
    versions: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepCommandesSocket::default())
}

/// A setting the bench no longer reads, and the one that took its place: one answer in N
/// compared after its clock, now the round trips compared outside the timed ones.
const REMOVED_CHECK_SETTING: &str = "T3DD_PREP_SOCKET_CHECK_EVERY";
const CHECKED_SETTING: &str = "T3DD_PREP_SOCKET_CHECKED_ROUND_TRIPS";

/// Refuses the removed setting when it is set, even empty: a variable left in a shell would
/// otherwise be ignored without a word, while the result records the environment.
fn refuse_removed_setting(set: bool) -> Result<(), Stop> {
    if set {
        return Err(Stop::Usage(format!(
            "{REMOVED_CHECK_SETTING} is no longer read: the timed answers are never compared; \
             the answers are compared outside them, by {CHECKED_SETTING}; unset it"
        )));
    }
    Ok(())
}

fn read_params(root: &Path, trial: bool) -> Result<Params, Stop> {
    refuse_removed_setting(std::env::var_os(REMOVED_CHECK_SETTING).is_some())?;
    let least = if trial { 1 } else { 100 };
    let load_threads = match setting_text("T3DD_PREP_SOCKET_LOAD_THREADS")?.as_deref() {
        None | Some("auto") => None,
        Some(text) => Some(
            text.parse::<u64>()
                .ok()
                .filter(|n| *n >= 1)
                .ok_or_else(|| {
                    Stop::Usage(format!(
                        "T3DD_PREP_SOCKET_LOAD_THREADS: 'auto' or a whole number, not '{text}'"
                    ))
                })?,
        ),
    };
    let max_connections = whole_setting("T3DD_PREP_SOCKET_MAX_CONNECTIONS", 4, 1)?;
    let clients = numbers_setting("T3DD_PREP_SOCKET_CLIENTS", "1,4", 1, EmptyList::Refused)?;
    if clients.iter().any(|c| *c > max_connections) {
        return Err(Stop::Usage(
            "T3DD_PREP_SOCKET_CLIENTS: more clients than T3DD_PREP_SOCKET_MAX_CONNECTIONS".into(),
        ));
    }
    let hops = numbers_setting("T3DD_PREP_SOCKET_HOPS", "1,2", 1, EmptyList::Refused)?;
    if hops.iter().any(|h| *h > 2) {
        return Err(Stop::Usage("T3DD_PREP_SOCKET_HOPS: 1, 2 or both".into()));
    }
    let max_frame_bytes =
        whole_setting("T3DD_PREP_SOCKET_MAX_FRAME_BYTES", 64 << 20, 32)?.min(u64::from(u32::MAX));
    let sizes = numbers_setting(
        "T3DD_PREP_SOCKET_SIZES",
        "256,4096,65536,4194304",
        1,
        EmptyList::Refused,
    )?;
    // Empty: no « saturated cores » variant.
    let saturated_sizes = numbers_setting(
        "T3DD_PREP_SOCKET_SATURATED_SIZES",
        "256,4096",
        1,
        EmptyList::Allowed,
    )?;
    if sizes
        .iter()
        .chain(&saturated_sizes)
        .any(|s| *s > max_frame_bytes)
    {
        return Err(Stop::Usage(
            "a size is larger than T3DD_PREP_SOCKET_MAX_FRAME_BYTES".into(),
        ));
    }
    let runs = whole_setting("T3DD_PREP_SOCKET_RUNS", 3, 1)?;
    let round_trips = whole_setting("T3DD_PREP_SOCKET_ROUND_TRIPS", 10_000, least)?;
    let saturated_round_trips =
        whole_setting("T3DD_PREP_SOCKET_SATURATED_ROUND_TRIPS", 10_000, least)?;
    if runs > round_trips.min(saturated_round_trips) {
        return Err(Stop::Usage(
            "T3DD_PREP_SOCKET_RUNS must not exceed the round trips".into(),
        ));
    }
    let temporary = common::temporary_folder(root)?;
    common::socket_room(&temporary, SCRATCH_NAME, SOCKET_NAME_BYTES)?;
    Ok(Params {
        forms: list_setting(
            "T3DD_PREP_SOCKET_FORMS",
            "a,b,c",
            &FORMS,
            EmptyList::Refused,
        )?,
        transports: list_setting(
            "T3DD_PREP_SOCKET_TRANSPORTS",
            "unix,tcp",
            &["unix", "tcp"],
            EmptyList::Refused,
        )?,
        sizes,
        round_trips,
        warmup: whole_setting("T3DD_PREP_SOCKET_WARMUP", 200, 0)?,
        clients,
        hops,
        saturated_sizes,
        saturated_round_trips,
        load_threads,
        server_class: choice_setting("T3DD_PREP_SOCKET_SERVER_CLASS", "economy", &common::CLASSES)?,
        relay_class: choice_setting("T3DD_PREP_SOCKET_RELAY_CLASS", "unset", &common::CLASSES)?,
        max_connections,
        max_frame_bytes,
        read_buffer_bytes: whole_setting("T3DD_PREP_SOCKET_READ_BUFFER_BYTES", 64 << 10, 4)?,
        checked_round_trips: whole_setting(CHECKED_SETTING, 200, 1)?,
        connect_tries: whole_setting("T3DD_PREP_SOCKET_CONNECT_TRIES", 1000, 1)?,
        connect_pause_ms: whole_setting("T3DD_PREP_SOCKET_CONNECT_PAUSE_MS", 2, 0)?,
        runs,
        seed: whole_setting("T3DD_PREP_SOCKET_SEED", 20_261_117, 0)?,
        rate_hz: whole_setting(common::SIM_RATE_SETTING, common::DEFAULT_SIM_RATE_HZ, 1)?,
        temporary,
        recorded: common::build_environment()?,
    })
}

impl PrepCommandesSocket {
    fn params(&self) -> Result<&Params, Stop> {
        self.params
            .as_ref()
            .ok_or_else(|| Stop::Failed("the settings were not read".into()))
    }
}

impl Bench for PrepCommandesSocket {
    fn name(&self) -> &'static str {
        "prep-commandes-socket"
    }

    fn default_output(&self) -> &'static str {
        OUTPUT.get().map_or(PUBLISHED_OUTPUT, String::as_str)
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/prep-commandes-socket/Cargo.toml --target-dir target/bench/prep-commandes-socket --"
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        MEASURED_PROGRAMS
    }

    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop> {
        let p = read_params(root, trial)?;
        OUTPUT.get_or_init(|| output_of(&p.forms));
        let written = json!({
            "forms": p.forms,
            "transports": p.transports,
            "sizes": p.sizes,
            "round_trips": p.round_trips,
            "warmup": p.warmup,
            "clients": p.clients,
            "hops": p.hops,
            "saturated_sizes": p.saturated_sizes,
            "saturated_round_trips": p.saturated_round_trips,
            "load_threads": p.load_threads.map_or(json!("auto"), |n| json!(n)),
            "server_class": p.server_class,
            "relay_class": p.relay_class,
            "max_connections": p.max_connections,
            "max_frame_bytes": p.max_frame_bytes,
            "read_buffer_bytes": p.read_buffer_bytes,
            "checked_round_trips": p.checked_round_trips,
            "connect_tries": p.connect_tries,
            "connect_pause_ms": p.connect_pause_ms,
            "runs": p.runs,
            "seed": p.seed,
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
            &["tokio", "mio", "nix", "gdt-cpus", "serde_json"],
        )?;
        self.build = TIMED.run(context)?;
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        let scratch = Scratch::create(&p.temporary, SCRATCH_NAME)?;
        let program = TIMED.program_path(&context.root);
        let load_threads = p
            .load_threads
            .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get() as u64));
        let args_of = |run: u64, output: &Path| -> Vec<String> {
            let mut args = vec!["run".to_owned()];
            let mut pair = |name: &str, value: String| {
                args.push(format!("--{name}"));
                args.push(value);
            };
            pair("output", output.display().to_string());
            pair("scratch", scratch.path().display().to_string());
            pair("forms", p.forms.join(","));
            pair("transports", p.transports.join(","));
            pair("sizes", joined(&p.sizes));
            pair(
                "round-trips",
                common::share_of_run(p.round_trips, p.runs, run).to_string(),
            );
            pair("warmup", p.warmup.to_string());
            pair("clients", joined(&p.clients));
            pair("hops", joined(&p.hops));
            pair(
                "saturated-sizes",
                if p.saturated_sizes.is_empty() {
                    "-".into()
                } else {
                    joined(&p.saturated_sizes)
                },
            );
            pair(
                "saturated-round-trips",
                common::share_of_run(p.saturated_round_trips, p.runs, run).to_string(),
            );
            pair("load-threads", load_threads.to_string());
            pair("server-class", p.server_class.clone());
            pair("relay-class", p.relay_class.clone());
            pair("max-connections", p.max_connections.to_string());
            pair("max-frame-bytes", p.max_frame_bytes.to_string());
            pair("read-buffer-bytes", p.read_buffer_bytes.to_string());
            pair("checked-round-trips", p.checked_round_trips.to_string());
            pair("seed", p.seed.to_string());
            pair("run", run.to_string());
            pair("runs", p.runs.to_string());
            pair("connect-tries", p.connect_tries.to_string());
            pair("connect-pause-ms", p.connect_pause_ms.to_string());
            args
        };
        let runs = common::run_and_merge(context, "timed", &program, p.runs, &args_of)?;
        drop(scratch);
        let series = runs.summarised();
        answers_checked(&series).map_err(Stop::Failed)?;
        let step = common::step_ns(p.rate_hz);
        Ok(json!({
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "build": self.build,
            "describe": runs.describe,
            "load_threads": load_threads,
            "noise_rule": common::NOISE_RULE,
            "runs": runs.log,
            "rules": {
                "a_forms": forms_rule(&series, p, step),
                "b_unix_or_tcp": unix_or_tcp(&series),
                "c_relay": relay_rule(&series, p),
                "form_comparisons": form_comparisons(&series, p),
            },
            "series": series.into_iter().map(with_host_per_round_trip).collect::<Vec<_>>(),
            "raw_samples": context.raw.join("timed-merged.json").display().to_string(),
        }))
    }
}

/// Every series compared answers with their message (its warm-up and the round trips checked
/// after the timed ones; the timed ones are never compared), and none differed: otherwise an
/// error, and no result.
fn answers_checked(series: &[Value]) -> Result<(), String> {
    let mut differing = 0;
    for s in series {
        let counters = &s["counters"];
        if counters["answers_compared"].as_u64().is_none_or(|n| n == 0) {
            return Err(format!("{}: no answer was compared", s["id"]));
        }
        differing += counters["answers_differing"]
            .as_u64()
            .ok_or_else(|| format!("{}: no count of the answers that differed", s["id"]))?;
    }
    if differing > 0 {
        return Err(format!("{differing} answers differed from their message"));
    }
    Ok(())
}

/// What the host's resources cover, in every series: at two hops, the relay is not among them.
const HOST_ONLY: &str = "the host's process alone: at two hops, the relay's process is not counted (its cost is the latency the hop adds, rule c)";

/// A series with the host's context switches and CPU time per round trip, when they were read.
fn with_host_per_round_trip(mut series: Value) -> Value {
    let counters = &series["counters"];
    if let Some(trips) = counters["round_trips"].as_u64().filter(|t| *t > 0) {
        let per = |name: &str| counters[name].as_u64().map(|v| v as f64 / trips as f64);
        let per_round_trip = json!({
            "covers": HOST_ONLY,
            "voluntary_switches": per("host_voluntary_switches"),
            "involuntary_switches": per("host_involuntary_switches"),
            "cpu_ns": per("host_user_ns").zip(per("host_system_ns")).map(|(u, s)| u + s),
            // Counted by form B only (`null` in A and C): the wakes of its wait for events.
            "poll_wakes": per("host_poll_wakes"),
        });
        series["host_per_round_trip"] = per_round_trip;
    }
    series
}

fn id(load: &str, form: &str, transport: &str, hops: u64, clients: u64, size: u64) -> String {
    format!("{load}/{form}/{transport}/{hops}hop/{clients}c/{size}")
}

fn p50_p99(series: &[Value], id: &str) -> Option<(f64, f64)> {
    let m = metric(series, id, "round_trip_ns");
    Some((m["p50"].as_f64()?, m["p99"].as_f64()?))
}

/// The verdict of a rule over the series it reads, each `Some(held)` when measured: false as
/// soon as one measured does not hold, otherwise `not measured` as soon as one is missing,
/// otherwise true.
fn verdict(checks: &[Option<bool>]) -> Value {
    if checks.contains(&Some(false)) {
        json!(false)
    } else if checks.contains(&None) {
        json!("not measured")
    } else {
        json!(true)
    }
}

/// What reads a series: a verdict, or nobody (published beside, without a verdict).
#[derive(Clone, Copy)]
enum Reader {
    Verdict,
    Nobody,
}

/// The 50th and 99th percentiles of series `key`; missing, `"verdict": "not measured"` for a
/// series a verdict reads, `"measured": false` for one published without a verdict.
fn published(series: &[Value], key: &str, reader: Reader) -> Value {
    match (p50_p99(series, key), reader) {
        (Some((p50, p99)), _) => json!({ "series": key, "p50_ns": p50, "p99_ns": p99 }),
        (None, Reader::Verdict) => json!({ "series": key, "verdict": "not measured" }),
        (None, Reader::Nobody) => json!({ "series": key, "measured": false }),
    }
}

/// [`published`], with the maximum when measured: a series of the « saturated cores » variant.
fn published_with_max(series: &[Value], key: &str, reader: Reader) -> Value {
    let mut entry = published(series, key, reader);
    if entry.get("p99_ns").is_some() {
        entry["max_ns"] = metric(series, key, "round_trip_ns")["max"].clone();
    }
    entry
}

/// (a) For each form, on the Unix domain: does it hold the budget for 256 bytes, one client then
/// four, one hop; and under saturated cores, a 99th percentile under one step? The series the
/// verdict reads are those of the demand, whatever the settings: one missing is `not
/// measured`. The other series of 256 bytes at one hop (TCP, other numbers of clients) are
/// published without a verdict.
fn forms_rule(series: &[Value], p: &Params, step: f64) -> Value {
    let mut out = Vec::new();
    for form in FORMS {
        let mut budget = Vec::new();
        let mut held = Vec::new();
        for clients in BUDGET_CLIENTS {
            let key = id("idle", form, VERDICT_TRANSPORT, 1, clients, SMALL);
            let mut entry = published(series, &key, Reader::Verdict);
            let holds = p50_p99(series, &key)
                .map(|(p50, p99)| p50 <= BUDGET_P50_NS && p99 <= BUDGET_P99_NS);
            if let Some(holds) = holds {
                entry["holds"] = json!(holds);
            }
            held.push(holds);
            budget.push(entry);
        }
        let mut others = Vec::new();
        for transport in &p.transports {
            for &clients in &p.clients {
                if transport == VERDICT_TRANSPORT && BUDGET_CLIENTS.contains(&clients) {
                    continue;
                }
                others.push(published(
                    series,
                    &id("idle", form, transport, 1, clients, SMALL),
                    Reader::Nobody,
                ));
            }
        }
        let mut saturated = published_with_max(
            series,
            &id("saturated", form, VERDICT_TRANSPORT, 1, 1, SMALL),
            Reader::Verdict,
        );
        let under = saturated["p99_ns"].as_f64().map(|p99| p99 < step);
        if let Some(under) = under {
            saturated["under_one_step"] = json!(under);
        }
        let saturated_others: Vec<Value> = p
            .transports
            .iter()
            .filter(|t| *t != VERDICT_TRANSPORT)
            .map(|transport| {
                published_with_max(
                    series,
                    &id("saturated", form, transport, 1, 1, SMALL),
                    Reader::Nobody,
                )
            })
            .collect();
        out.push(json!({
            "form": form,
            "budget_256_bytes_on_unix": budget,
            "holds_the_budget_on_unix": verdict(&held),
            "published_256_bytes": others,
            "saturated_256_bytes_on_unix": saturated,
            "step_ns": step,
            "kept_under_saturated_cores_on_unix": verdict(&[under]),
            "saturated_256_bytes_published": saturated_others,
        }));
    }
    json!({
        "rule": "a form holds if, for 256 bytes, one client then 4, one hop, its round trip is at most 100 µs at the 50th percentile and 500 µs at the 99th; under saturated cores, a form whose 99th percentile at 256 bytes is not under one step (1 / frame.sim.rate_hz) is set aside",
        "transport_read": TRANSPORT_READ,
        "forms": out,
    })
}

/// (b) For each form: the Unix domain, unless TCP is faster by 20 % or more at the 99th
/// percentile for both 256 bytes and 64 KiB (one client, one hop). One size read where TCP is
/// not that much faster gives the Unix domain; otherwise one size missing (on either transport)
/// gives `not measured`, never a choice.
fn unix_or_tcp(series: &[Value]) -> Value {
    let mut out = Vec::new();
    for form in FORMS {
        let mut sizes = Vec::new();
        let (mut unix_somewhere, mut missing) = (false, false);
        for size in [SMALL, MEDIUM] {
            let unix = p50_p99(series, &id("idle", form, "unix", 1, 1, size));
            let tcp = p50_p99(series, &id("idle", form, "tcp", 1, 1, size));
            match unix.zip(tcp) {
                Some(((_, unix), (_, tcp))) => {
                    let gain = (unix - tcp) / unix;
                    unix_somewhere |= gain < TCP_GAIN_SHARE;
                    sizes.push(
                        json!({ "bytes": size, "unix_p99_ns": unix, "tcp_p99_ns": tcp,
                                       "tcp_faster_share": gain }),
                    );
                }
                None => {
                    missing = true;
                    sizes.push(json!({ "bytes": size, "verdict": "not measured" }));
                }
            }
        }
        let choice = if unix_somewhere {
            "unix"
        } else if missing {
            "not measured"
        } else {
            "tcp"
        };
        out.push(json!({
            "form": form,
            "sizes": sizes,
            "choice": choice,
            "dec_130": unix_or_tcp_beyond_noise(series, form),
        }));
    }
    json!({
        "rule": "Unix domain, unless TCP is faster by 20 % or more at the 99th percentile for 256 bytes and for 64 KiB (one client, one hop); a size not measured on either transport gives `not measured`, unless the other already gives the Unix domain",
        "dec_130_rule": DEC_130_RULE,
        "decided_by": "the architect of commandes.md: the demand's rule (b) as written, or its reading by DEC-130 published beside it (dec_130)",
        "forms": out,
    })
}

/// The reading of rule (b) by DEC-130, published beside the demand's rule, which it does not
/// replace: the architect decides between them.
const DEC_130_RULE: &str = "DEC-130: no threshold between two measured options; TCP is taken if it is faster than the Unix domain beyond the noise (DEC-103, the noise rule of this bench: medians apart by more than twice the larger interquartile range; this reading is on the medians, the 99th percentiles that the demand's rule guards are published beside it, and the architect decides on both), one client, one hop, at 256 bytes and at 64 KiB: faster at one size and not slower at the other gives tcp; faster at one size and slower at the other gives mixed (each option wins a size: combine before choosing); otherwise the Unix domain stays (a gap in the noise keeps it, and is measured again); a size not measured on either transport gives `not measured`";

/// Rule (b) read by DEC-130 for `form`: at 256 bytes and 64 KiB, TCP against the Unix domain by
/// the noise rule of the bench, without a threshold; the choice by [`DEC_130_RULE`].
fn unix_or_tcp_beyond_noise(series: &[Value], form: &str) -> Value {
    let mut sizes = Vec::new();
    let (mut tcp_faster, mut unix_faster, mut missing) = (false, false, false);
    for size in [SMALL, MEDIUM] {
        let tcp = metric(
            series,
            &id("idle", form, "tcp", 1, 1, size),
            "round_trip_ns",
        );
        let unix = metric(
            series,
            &id("idle", form, "unix", 1, 1, size),
            "round_trip_ns",
        );
        let verdict = match common::noise_verdict(tcp, unix) {
            "a faster" => "tcp faster",
            "b faster" => "unix faster",
            other => other,
        };
        tcp_faster |= verdict == "tcp faster";
        unix_faster |= verdict == "unix faster";
        missing |= verdict == "not measured";
        // The verdict reads the medians; the 99th percentiles, which the demand's rule (b)
        // guards, are published beside for the architect.
        sizes.push(json!({ "bytes": size,
            "tcp_p50_ns": tcp["p50"], "unix_p50_ns": unix["p50"],
            "tcp_iqr_ns": tcp["iqr"], "unix_iqr_ns": unix["iqr"],
            "tcp_p99_ns": tcp["p99"], "unix_p99_ns": unix["p99"],
            "verdict": verdict }));
    }
    let choice = if missing {
        "not measured"
    } else if tcp_faster && unix_faster {
        "mixed"
    } else if tcp_faster {
        "tcp"
    } else {
        "unix"
    };
    json!({ "sizes": sizes, "choice": choice })
}

/// The hop the relay adds for `form` on `transport` at `size`, one client: the 50th and 99th
/// percentiles of two hops less those of one.
fn added_hop(series: &[Value], form: &str, transport: &str, size: u64) -> Option<(f64, f64)> {
    let (p50_1, p99_1) = p50_p99(series, &id("idle", form, transport, 1, 1, size))?;
    let (p50_2, p99_2) = p50_p99(series, &id("idle", form, transport, 2, 1, size))?;
    Some((p50_2 - p50_1, p99_2 - p99_1))
}

/// (c) For each form, on the Unix domain: the hop the relay adds (99th percentile of two hops
/// less that of one), one client; kept if at most 200 µs at 256 bytes and 2 ms at 64 KiB. The
/// sizes the verdict reads are those of the demand, whatever the settings: one missing is `not
/// measured`. The other sizes, and TCP, are published without a verdict.
fn relay_rule(series: &[Value], p: &Params) -> Value {
    let mut out = Vec::new();
    for form in FORMS {
        let mut on_unix = Vec::new();
        let mut kept = Vec::new();
        for (size, limit) in [(SMALL, RELAY_HOP_256_NS), (MEDIUM, RELAY_HOP_64K_NS)] {
            let hop = added_hop(series, form, VERDICT_TRANSPORT, size);
            kept.push(hop.map(|(_, p99)| p99 <= limit));
            on_unix.push(match hop {
                Some((p50, p99)) => json!({ "bytes": size, "added_p50_ns": p50,
                    "added_p99_ns": p99, "limit_p99_ns": limit, "within_limit": p99 <= limit }),
                None => json!({ "bytes": size, "limit_p99_ns": limit, "verdict": "not measured" }),
            });
        }
        let mut others = Vec::new();
        for transport in &p.transports {
            for &size in &p.sizes {
                if transport == VERDICT_TRANSPORT && (size == SMALL || size == MEDIUM) {
                    continue;
                }
                others.push(match added_hop(series, form, transport, size) {
                    Some((p50, p99)) => json!({ "transport": transport, "bytes": size,
                        "added_p50_ns": p50, "added_p99_ns": p99 }),
                    None => json!({ "transport": transport, "bytes": size,
                        "measured": false }),
                });
            }
        }
        out.push(json!({
            "form": form,
            "on_unix": on_unix,
            "relay_kept_on_unix": verdict(&kept),
            "published": others,
        }));
    }
    json!({
        "rule": "the relay is kept if the hop it adds (99th percentile of two hops less that of one, one client) costs at most 200 µs for 256 bytes and 2 ms for 64 KiB; otherwise the design is amended",
        "transport_read": TRANSPORT_READ,
        "forms": out,
    })
}

/// The forms side by side, by the rule of noise: for the common rule, which keeps the lighter
/// of two forms in the noise.
fn form_comparisons(series: &[Value], p: &Params) -> Value {
    let mut out = Vec::new();
    for (k, a) in p.forms.iter().enumerate() {
        for b in &p.forms[k + 1..] {
            for transport in &p.transports {
                for &clients in &p.clients {
                    for &size in &p.sizes {
                        let ia = id("idle", a, transport, 1, clients, size);
                        let ib = id("idle", b, transport, 1, clients, size);
                        let (ma, mb) = (
                            metric(series, &ia, "round_trip_ns"),
                            metric(series, &ib, "round_trip_ns"),
                        );
                        out.push(json!({
                            "a": ia, "b": ib,
                            "p50_a": ma["p50"], "p50_b": mb["p50"],
                            "p99_a": ma["p99"], "p99_b": mb["p99"],
                            "verdict": common::noise_verdict(ma, mb),
                        }));
                    }
                }
            }
        }
    }
    json!(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series(id: &str, p50: f64, p99: f64, iqr: f64) -> Value {
        json!({ "id": id, "metrics": { "round_trip_ns": { "p50": p50, "p99": p99, "iqr": iqr } } })
    }

    fn params() -> Params {
        Params {
            forms: vec!["a".into()],
            transports: vec!["unix".into(), "tcp".into()],
            sizes: vec![SMALL, MEDIUM],
            round_trips: 1,
            warmup: 0,
            clients: vec![1],
            hops: vec![1, 2],
            saturated_sizes: vec![SMALL],
            saturated_round_trips: 1,
            load_threads: None,
            server_class: "economy".into(),
            relay_class: "unset".into(),
            max_connections: 4,
            max_frame_bytes: 1 << 20,
            read_buffer_bytes: 16,
            checked_round_trips: 1,
            connect_tries: 1,
            connect_pause_ms: 2,
            runs: 1,
            seed: 0,
            rate_hz: 120,
            temporary: PathBuf::from("/tmp"),
            recorded: Map::new(),
        }
    }

    #[test]
    fn tcp_needs_a_fifth_less_at_both_sizes() {
        let list = vec![
            series("idle/a/unix/1hop/1c/256", 1.0, 100.0, 1.0),
            series("idle/a/tcp/1hop/1c/256", 1.0, 79.0, 1.0),
            series("idle/a/unix/1hop/1c/65536", 1.0, 100.0, 1.0),
            series("idle/a/tcp/1hop/1c/65536", 1.0, 81.0, 1.0),
        ];
        assert_eq!(unix_or_tcp(&list)["forms"][0]["choice"], "unix");
        let mut faster = list.clone();
        faster[3] = series("idle/a/tcp/1hop/1c/65536", 1.0, 80.0, 1.0);
        assert_eq!(unix_or_tcp(&faster)["forms"][0]["choice"], "tcp");
        assert_eq!(
            unix_or_tcp(&faster[..3])["forms"][0]["choice"],
            "not measured"
        );
        assert_eq!(unix_or_tcp(&[])["forms"][0]["choice"], "not measured");
        assert_eq!(
            unix_or_tcp(&list[..2])["forms"][0]["choice"],
            "not measured"
        );
        let slower = vec![
            series("idle/a/unix/1hop/1c/256", 1.0, 100.0, 1.0),
            series("idle/a/tcp/1hop/1c/256", 1.0, 90.0, 1.0),
        ];
        assert_eq!(unix_or_tcp(&slower)["forms"][0]["choice"], "unix");
    }

    /// Beside the demand's rule (b), its reading by DEC-130: TCP taken as soon as it is faster
    /// beyond the noise, whatever the share, without being slower at the other size; each faster
    /// at one size gives mixed; in the noise keeps the Unix domain.
    #[test]
    fn rule_b_is_published_beside_its_reading_by_dec_130() {
        // Unix: median 100, 99th percentile 200, interquartile range 1; TCP: median x, 99th
        // percentile 2x, interquartile range 0.5. The noise rule reads the larger range: the
        // medians are apart beyond the noise past 2 ns.
        let at = |unix: (f64, f64), tcp_256: (f64, f64), tcp_64k: (f64, f64)| {
            let list = vec![
                series("idle/a/unix/1hop/1c/256", unix.0, unix.1, 1.0),
                series("idle/a/tcp/1hop/1c/256", tcp_256.0, tcp_256.1, 0.5),
                series("idle/a/unix/1hop/1c/65536", unix.0, unix.1, 1.0),
                series("idle/a/tcp/1hop/1c/65536", tcp_64k.0, tcp_64k.1, 0.5),
            ];
            unix_or_tcp(&list)["forms"][0].clone()
        };
        let rule = |x: f64, y: f64| at((100.0, 200.0), (x, 2.0 * x), (y, 2.0 * y));
        // 3 % faster at both sizes, at the median and at the 99th percentile: the demand keeps
        // the Unix domain because 3 % is under its 20 %, DEC-130 takes TCP.
        let small_gain = rule(97.0, 97.0);
        assert_eq!(small_gain["choice"], "unix");
        assert_eq!(small_gain["sizes"][0]["tcp_p99_ns"], 194.0);
        assert!(
            small_gain["sizes"][0]["tcp_faster_share"]
                .as_f64()
                .is_some_and(|share| (share - 0.03).abs() < 1e-9 && share < TCP_GAIN_SHARE)
        );
        assert_eq!(small_gain["dec_130"]["choice"], "tcp");
        // Each key published beside the verdict is the right one.
        for size in 0..2 {
            let published = &small_gain["dec_130"]["sizes"][size];
            assert_eq!(published["verdict"], "tcp faster");
            assert_eq!(published["tcp_p50_ns"], 97.0);
            assert_eq!(published["tcp_p99_ns"], 194.0);
            assert_eq!(published["tcp_iqr_ns"], 0.5);
            assert_eq!(published["unix_p50_ns"], 100.0);
            assert_eq!(published["unix_p99_ns"], 200.0);
            assert_eq!(published["unix_iqr_ns"], 1.0);
        }
        // At 20 % faster, at both sizes, the demand takes TCP too.
        assert_eq!(rule(80.0, 80.0)["choice"], "tcp");
        // The DEC-130 verdict reads the medians: equal medians, a 99th percentile of TCP 40 %
        // lower, the demand takes TCP and DEC-130 says in the noise, keeping the Unix domain.
        let tail_only = at((100.0, 200.0), (100.0, 120.0), (100.0, 120.0));
        assert_eq!(tail_only["choice"], "tcp");
        assert_eq!(tail_only["dec_130"]["sizes"][0]["verdict"], "in the noise");
        assert_eq!(tail_only["dec_130"]["sizes"][1]["verdict"], "in the noise");
        assert_eq!(tail_only["dec_130"]["choice"], "unix");
        // Within the larger interquartile range (2 ns), in the noise; past it, a verdict.
        assert_eq!(rule(97.0, 99.0)["dec_130"]["choice"], "tcp");
        assert_eq!(rule(97.0, 103.0)["dec_130"]["choice"], "mixed");
        assert_eq!(rule(99.0, 101.0)["dec_130"]["choice"], "unix");
        assert_eq!(rule(105.0, 105.0)["dec_130"]["choice"], "unix");
        let missing = unix_or_tcp(&[]);
        assert_eq!(missing["forms"][0]["dec_130"]["choice"], "not measured");
        assert!(
            missing["dec_130_rule"]
                .as_str()
                .is_some_and(|r| r.contains("DEC-103"))
        );
        assert!(
            missing["decided_by"]
                .as_str()
                .is_some_and(|r| r.contains("architect"))
        );
    }

    #[test]
    fn the_relay_is_read_on_the_added_99th_percentile_on_unix() {
        let p = params();
        let list = vec![
            series("idle/a/unix/1hop/1c/256", 1.0, 10_000.0, 1.0),
            series("idle/a/unix/2hop/1c/256", 1.0, 210_000.0, 1.0),
            series("idle/a/unix/1hop/1c/65536", 1.0, 0.0, 1.0),
            series("idle/a/unix/2hop/1c/65536", 1.0, 2_000_000.0, 1.0),
        ];
        let rule = relay_rule(&list, &p);
        let form = &rule["forms"][0];
        assert_eq!(form["relay_kept_on_unix"], true);
        // TCP was not measured: published as such, and no verdict on it.
        assert_eq!(form["published"][0]["transport"], "tcp");
        assert_eq!(form["published"][0]["measured"], false);
        assert!(form["published"][0].get("verdict").is_none());
        assert!(form["published"][0].get("within_limit").is_none());
        let mut slow = list.clone();
        slow[1] = series("idle/a/unix/2hop/1c/256", 1.0, 210_001.0, 1.0);
        assert_eq!(
            relay_rule(&slow, &p)["forms"][0]["relay_kept_on_unix"],
            false
        );
        // 64 KiB not measured (sizes set to 4096): never read as kept.
        let mut other = params();
        other.sizes = vec![4096];
        let rule = relay_rule(&list[..2], &other);
        assert_eq!(rule["forms"][0]["relay_kept_on_unix"], "not measured");
    }

    #[test]
    fn a_form_holds_on_the_unix_domain_and_under_one_step() {
        let mut p = params();
        p.clients = vec![1, 4];
        let list = vec![
            series("idle/a/unix/1hop/1c/256", 100_000.0, 500_000.0, 1.0),
            series("idle/a/unix/1hop/4c/256", 90_000.0, 400_000.0, 1.0),
            series("idle/a/tcp/1hop/1c/256", 200_000.0, 900_000.0, 1.0),
            series("saturated/a/unix/1hop/1c/256", 1.0, 8_000_000.0, 1.0),
            // TCP over one step: published, not read by the rule.
            series("saturated/a/tcp/1hop/1c/256", 1.0, 9_000_000.0, 1.0),
        ];
        let rule = forms_rule(&list, &p, common::step_ns(120));
        let form = &rule["forms"][0];
        assert_eq!(form["holds_the_budget_on_unix"], true);
        assert_eq!(form["budget_256_bytes_on_unix"][1]["holds"], true);
        // TCP is published without a verdict.
        assert_eq!(
            form["published_256_bytes"][0]["series"],
            "idle/a/tcp/1hop/1c/256"
        );
        assert!(form["published_256_bytes"][0].get("holds").is_none());
        // Missing and published without a verdict: said not measured, with no verdict.
        let mut more = params();
        more.clients = vec![1, 2];
        let rule = forms_rule(&list, &more, common::step_ns(120));
        let unix_two = &rule["forms"][0]["published_256_bytes"][0];
        assert_eq!(unix_two["series"], "idle/a/unix/1hop/2c/256");
        assert_eq!(unix_two["measured"], false);
        assert!(unix_two.get("verdict").is_none());
        assert_eq!(form["kept_under_saturated_cores_on_unix"], true);
        assert!(
            form["saturated_256_bytes_published"][0]
                .get("under_one_step")
                .is_none()
        );
    }

    /// The series the demand asks for are read whatever the settings: one missing gives `not
    /// measured`, never « holds ».
    #[test]
    fn a_series_of_the_demand_missing_is_not_measured() {
        let p = params();
        let unix_one = series("idle/a/unix/1hop/1c/256", 1.0, 1.0, 1.0);
        let rule = forms_rule(std::slice::from_ref(&unix_one), &p, common::step_ns(120));
        let form = &rule["forms"][0];
        assert_eq!(form["holds_the_budget_on_unix"], "not measured");
        assert_eq!(
            form["budget_256_bytes_on_unix"][1]["verdict"],
            "not measured"
        );
        assert_eq!(form["kept_under_saturated_cores_on_unix"], "not measured");
        let over = series("idle/a/unix/1hop/1c/256", 1.0, 600_000.0, 1.0);
        let rule = forms_rule(&[over], &p, common::step_ns(120));
        assert_eq!(rule["forms"][0]["holds_the_budget_on_unix"], false);
    }

    /// The resources per round trip are the host's, named so, and say that at two hops the
    /// relay is not among them.
    #[test]
    fn the_resources_per_round_trip_are_the_host_s() {
        let two_hops = json!({ "id": "idle/a/unix/2hop/1c/256", "counters": {
            "round_trips": 10, "host_user_ns": 30, "host_system_ns": 10,
            "host_voluntary_switches": 20, "host_involuntary_switches": 0 } });
        let read = with_host_per_round_trip(two_hops);
        let per = &read["host_per_round_trip"];
        assert_eq!(per["cpu_ns"], 4.0);
        assert_eq!(per["voluntary_switches"], 2.0);
        assert_eq!(per["poll_wakes"], Value::Null);
        assert_eq!(per["covers"], HOST_ONLY);
        assert!(read.get("server_per_round_trip").is_none());
    }

    #[test]
    fn a_choice_of_forms_never_takes_the_published_name() {
        let named =
            |list: &[&str]| output_of(&list.iter().map(|f| (*f).to_owned()).collect::<Vec<_>>());
        assert_eq!(named(&["c", "a", "b"]), PUBLISHED_OUTPUT);
        assert_eq!(
            named(&["a"]),
            "bench/resultats/P1/prep-commandes-socket-a.json"
        );
        assert_eq!(
            named(&["c", "a"]),
            "bench/resultats/P1/prep-commandes-socket-ac.json"
        );
    }

    /// The removed setting, when set, stops the bench with a usage error that names the
    /// setting in its place; unset, nothing is said.
    #[test]
    fn the_removed_check_setting_is_refused() {
        assert!(refuse_removed_setting(false).is_ok());
        match refuse_removed_setting(true) {
            Err(Stop::Usage(message)) => {
                assert!(message.contains(REMOVED_CHECK_SETTING), "{message}");
                assert!(message.contains(CHECKED_SETTING), "{message}");
            }
            _ => panic!("not refused as a usage error"),
        }
    }

    /// A series that compared no answer, or whose answers differed, gives no result.
    #[test]
    fn every_series_compares_answers_and_none_differs() {
        let with = |compared: u64, differing: u64| {
            json!({ "id": "idle/a/unix/1hop/1c/256", "counters": {
                "answers_compared": compared, "answers_differing": differing } })
        };
        assert!(answers_checked(&[with(14, 0)]).is_ok());
        assert!(answers_checked(&[with(14, 0), with(0, 0)]).is_err());
        assert!(answers_checked(&[with(14, 1)]).is_err());
        assert!(answers_checked(&[json!({ "id": "x", "counters": {} })]).is_err());
    }

    /// The rules read A, B and C whatever forms are set: a form left out is not measured.
    #[test]
    fn a_form_left_out_is_not_measured() {
        let mut p = params();
        p.forms = vec!["b".into(), "c".into()];
        let step = common::step_ns(120);
        let rules = [
            forms_rule(&[], &p, step),
            unix_or_tcp(&[]),
            relay_rule(&[], &p),
        ];
        for rule in &rules {
            let forms: Vec<_> = rule["forms"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|f| f["form"].clone())
                .collect();
            assert_eq!(forms, [json!("a"), json!("b"), json!("c")]);
        }
        assert_eq!(
            rules[0]["forms"][0]["holds_the_budget_on_unix"],
            "not measured"
        );
        assert_eq!(rules[1]["forms"][0]["choice"], "not measured");
        assert_eq!(rules[2]["forms"][0]["relay_kept_on_unix"], "not measured");
    }
}
