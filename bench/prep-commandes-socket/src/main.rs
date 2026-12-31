//! The command of the preparatory bench `prep-commandes-socket`: the local socket of the host
//! (Unix domain or TCP on the local loop), its three forms (A, B, C), and the hop the relay of
//! the `t3dd` tool adds (README.md of the bench; demand: bench 2 of
//! `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --locked --manifest-path bench/prep-commandes-socket/Cargo.toml --target-dir target/bench/prep-commandes-socket -- [--trial] [--output <file>]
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
//! | `T3DD_PREP_COMMANDES_CPU` | the machine's | CPU level of the release builds; unset or empty: the host's, as `rustc --print target-cpus` names it |
//! | `T3DD_PREP_COMMANDES_SIM_RATE_HZ` | 120 | `frame.sim.rate_hz` (DEC-116): one step is the saturated threshold |

// The counters of the host's resources, one file for both.
#[path = "../timed/src/resources.rs"]
mod resources;
// The names both sides write, one file for both.
#[path = "../timed/src/fields.rs"]
mod fields;

use bench_runner::{
    Bench, Context, Gap, Stop, VariantOutput, chosen_part, noise_rule_text, whole_setting,
};
use prep_commandes_common::{
    self as common, Build, EmptyList, Level, Scratch, choice_setting, list_setting, metric,
    numbers_setting,
};
use serde_json::{Value, json};
use std::path::Path;
use std::process::ExitCode;

const TIMED: Build = prep_commandes_common::timed_build!("timed", "");

/// The demand's budget of an `immediate` round trip, 256 bytes (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §6).
const BUDGET_P50_NS: f64 = 100_000.0;
const BUDGET_P99_NS: f64 = 500_000.0;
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
const VERDICT_TRANSPORT: &str = fields::UNIX;
/// The demand on the transport read (bench 2, « Transport lu par les verdicts »), in the result.
const TRANSPORT_READ: &str = "the verdicts (a) and (c) read the socket of the Unix domain, the \
                              host's under macOS and Linux in the design; the TCP series are \
                              published beside, without a verdict (they inform on Windows, not \
                              measured here); the verdict (b) compares the two transports";

/// The result file: `bench/resultats/P1/prep-commandes-socket.json` when every form runs;
/// otherwise named after the forms run ([`variant_parts`]).
static OUTPUT: VariantOutput = VariantOutput::new(bench_runner::result_file!("P1"));

/// What the result file of a measure adds to the published name: nothing when every form runs;
/// otherwise the forms run, in the order of [`FORMS`] (`a` for form A alone), then the transports
/// when one is left out, so that a measure again never takes the name of the published one.
fn variant_parts(forms: &[String], transports: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    if !FORMS.iter().all(|f| forms.iter().any(|g| g == f)) {
        out.push(
            FORMS
                .iter()
                .filter(|f| forms.iter().any(|g| g == *f))
                .copied()
                .collect(),
        );
    }
    out.extend(chosen_part(&TRANSPORTS, &|name| {
        transports.iter().any(|t| t == name)
    }));
    out
}

/// The transports of the bench, the default of their setting.
const TRANSPORTS: [&str; 2] = [fields::UNIX, fields::TCP];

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
    ground: common::Ground,
}

#[derive(Default)]
struct PrepCommandesSocket {
    params: Option<Params>,
    level: Option<Level>,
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

// The variables of the settings named more than once: each written here once.
/// The variable of the setting `clients`.
const CLIENTS_VAR: &str = "T3DD_PREP_SOCKET_CLIENTS";
/// The variable of the setting `hops`.
const HOPS_VAR: &str = "T3DD_PREP_SOCKET_HOPS";
/// The variable of the setting `max_connections`.
const MAX_CONNECTIONS_VAR: &str = "T3DD_PREP_SOCKET_MAX_CONNECTIONS";
/// The variable of the setting `max_frame_bytes`.
const MAX_FRAME_BYTES_VAR: &str = "T3DD_PREP_SOCKET_MAX_FRAME_BYTES";
/// The variable of the setting `runs`.
const RUNS_VAR: &str = "T3DD_PREP_SOCKET_RUNS";

fn read_params(root: &Path, trial: bool) -> Result<Params, Stop> {
    refuse_removed_setting(std::env::var_os(REMOVED_CHECK_SETTING).is_some())?;
    let least = bench_runner::least_in(trial, bench_runner::LEAST_P99_SAMPLES);
    let load_threads = bench_runner::derived_or_whole("T3DD_PREP_SOCKET_LOAD_THREADS")?;
    let max_connections = whole_setting(MAX_CONNECTIONS_VAR, 4, 1)?;
    let clients = numbers_setting(CLIENTS_VAR, "1,4", 1, EmptyList::Refused)?;
    if clients.iter().any(|c| *c > max_connections) {
        return Err(Stop::Usage(format!(
            "{CLIENTS_VAR}: more clients than {MAX_CONNECTIONS_VAR}"
        )));
    }
    let hops = numbers_setting(HOPS_VAR, "1,2", 1, EmptyList::Refused)?;
    if hops.iter().any(|h| *h > 2) {
        return Err(Stop::Usage(format!("{HOPS_VAR}: 1, 2 or both")));
    }
    let max_frame_bytes =
        whole_setting(MAX_FRAME_BYTES_VAR, 64 << 20, 32)?.min(u64::from(u32::MAX));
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
        return Err(Stop::Usage(format!(
            "a size is larger than {MAX_FRAME_BYTES_VAR}"
        )));
    }
    let runs = whole_setting(RUNS_VAR, 3, 1)?;
    let round_trips = whole_setting("T3DD_PREP_SOCKET_ROUND_TRIPS", 10_000, least)?;
    let saturated_round_trips =
        whole_setting("T3DD_PREP_SOCKET_SATURATED_ROUND_TRIPS", 10_000, least)?;
    if runs > round_trips.min(saturated_round_trips) {
        return Err(Stop::Usage(format!(
            "{RUNS_VAR} must not exceed the round trips"
        )));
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
            &TRANSPORTS.join(bench_runner::LIST_SEPARATOR),
            &TRANSPORTS,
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
        ground: common::Ground::with_environment(temporary)?,
    })
}

impl PrepCommandesSocket {
    fn params(&self) -> Result<&Params, Stop> {
        bench_runner::read_before(&self.params, bench_runner::THE_SETTINGS)
    }
}

impl Bench for PrepCommandesSocket {
    bench_runner::bench_identity! {
        variant_output: OUTPUT,
        programs: &[TIMED.program],
    }

    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop> {
        let p = read_params(root, trial)?;
        let level = Level::read(root)?;
        OUTPUT.name(&variant_parts(&p.forms, &p.transports));
        let mut written = json!({
            fields::FORMS: p.forms,
            fields::TRANSPORTS: p.transports,
            fields::SIZES: p.sizes,
            fields::ROUND_TRIPS: p.round_trips,
            fields::WARMUP: p.warmup,
            fields::CLIENTS: p.clients,
            fields::HOPS: p.hops,
            "saturated_sizes": p.saturated_sizes,
            "saturated_round_trips": p.saturated_round_trips,
            fields::LOAD_THREADS: p.load_threads.map_or(json!(bench_runner::DERIVED), |n| json!(n)),
            "server_class": p.server_class,
            "relay_class": p.relay_class,
            "max_connections": p.max_connections,
            "max_frame_bytes": p.max_frame_bytes,
            "read_buffer_bytes": p.read_buffer_bytes,
            "checked_round_trips": p.checked_round_trips,
            "connect_tries": p.connect_tries,
            "connect_pause_ms": p.connect_pause_ms,
            fields::RUNS: p.runs,
            fields::SEED: p.seed,
            "sim_rate_hz": p.rate_hz,
        });
        p.ground.write_into(&mut written);
        written["cpu_level"] = level.written();
        self.params = Some(p);
        self.level = Some(level);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let level = bench_runner::read_before(&self.level, bench_runner::THE_CPU_LEVEL)?;
        self.toolchain = level.cpu.toolchain()?;
        self.versions = common::resolved_versions(
            &context.root,
            TIMED.manifest,
            TIMED.features,
            &["tokio", "mio", "nix", "gdt-cpus", "serde_json"],
        )?;
        self.build = TIMED.run(context, level)?;
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        let scratch = Scratch::create(&p.ground.temporary, SCRATCH_NAME)?;
        let program = TIMED.program_path(&context.root);
        let load_threads = p
            .load_threads
            .unwrap_or_else(bench_runner::pair::units_or_one);
        let args_of = |run: u64, output: &Path| -> Vec<String> {
            let mut args = vec![fields::RUN.to_owned()];
            let mut pair = |name: &str, value: String| {
                args.push(format!("--{name}"));
                args.push(value);
            };
            pair(fields::OUTPUT, output.display().to_string());
            pair(fields::SCRATCH, scratch.path().display().to_string());
            pair(fields::FORMS, p.forms.join(bench_runner::LIST_SEPARATOR));
            pair(
                fields::TRANSPORTS,
                p.transports.join(bench_runner::LIST_SEPARATOR),
            );
            pair(
                fields::SIZES,
                bench_runner::joined(&p.sizes, bench_runner::LIST_SEPARATOR),
            );
            pair(
                fields::ROUND_TRIPS_OPTION,
                bench_runner::share_of_run(p.round_trips, p.runs, run).to_string(),
            );
            pair(fields::WARMUP, p.warmup.to_string());
            pair(
                fields::CLIENTS,
                bench_runner::joined(&p.clients, bench_runner::LIST_SEPARATOR),
            );
            pair(
                fields::HOPS,
                bench_runner::joined(&p.hops, bench_runner::LIST_SEPARATOR),
            );
            pair(
                fields::SATURATED_SIZES,
                if p.saturated_sizes.is_empty() {
                    bench_runner::arguments::EMPTY_LIST.into()
                } else {
                    bench_runner::joined(&p.saturated_sizes, bench_runner::LIST_SEPARATOR)
                },
            );
            pair(
                fields::SATURATED_ROUND_TRIPS,
                bench_runner::share_of_run(p.saturated_round_trips, p.runs, run).to_string(),
            );
            pair(fields::LOAD_THREADS_OPTION, load_threads.to_string());
            pair(fields::SERVER_CLASS, p.server_class.clone());
            pair(fields::RELAY_CLASS, p.relay_class.clone());
            pair(fields::MAX_CONNECTIONS, p.max_connections.to_string());
            pair(fields::MAX_FRAME_BYTES, p.max_frame_bytes.to_string());
            pair(fields::READ_BUFFER_BYTES, p.read_buffer_bytes.to_string());
            pair(
                fields::CHECKED_ROUND_TRIPS,
                p.checked_round_trips.to_string(),
            );
            pair(fields::SEED, p.seed.to_string());
            pair(fields::RUN, run.to_string());
            pair(fields::RUNS, p.runs.to_string());
            pair(fields::CONNECT_TRIES, p.connect_tries.to_string());
            pair(fields::CONNECT_PAUSE_MS, p.connect_pause_ms.to_string());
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
            fields::DESCRIBE: runs.describe,
            fields::LOAD_THREADS: load_threads,
            "noise_rule": common::noise_rule(),
            fields::RUNS: runs.log,
            "rules": {
                "a_forms": forms_rule(&series, p, step),
                "b_unix_or_tcp": unix_or_tcp(&series),
                "c_relay": relay_rule(&series, p),
                "form_comparisons": form_comparisons(&series, p),
            },
            fields::SERIES: series.into_iter().map(with_host_per_round_trip).collect::<Vec<_>>(),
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
        if counters[fields::ANSWERS_COMPARED]
            .as_u64()
            .is_none_or(|n| n == 0)
        {
            return Err(format!("{}: no answer was compared", s["id"]));
        }
        differing += counters[fields::ANSWERS_DIFFERING]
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
    if let Some(trips) = counters[fields::ROUND_TRIPS].as_u64().filter(|t| *t > 0) {
        let per = |name: &str| counters[name].as_u64().map(|v| v as f64 / trips as f64);
        let per_round_trip = json!({
            "covers": HOST_ONLY,
            "voluntary_switches": per(resources::VOLUNTARY_SWITCHES),
            "involuntary_switches": per(resources::INVOLUNTARY_SWITCHES),
            "cpu_ns": per(resources::USER_NS)
                .zip(per(resources::SYSTEM_NS))
                .map(|(u, s)| u + s),
            // Counted by form B only (`null` in A and C): the wakes of its wait for events.
            "poll_wakes": per(resources::POLL_WAKES),
        });
        series["host_per_round_trip"] = per_round_trip;
    }
    series
}

fn id(load: &str, form: &str, transport: &str, hops: u64, clients: u64, size: u64) -> String {
    format!("{load}/{form}/{transport}/{hops}hop/{clients}c/{size}")
}

fn p50_p99(series: &[Value], id: &str) -> Option<(f64, f64)> {
    let m = metric(series, id, fields::ROUND_TRIP_NS);
    Some((m["p50"].as_f64()?, m["p99"].as_f64()?))
}

/// The verdict of a rule over the series it reads, each `Some(held)` when measured: false as
/// soon as one measured does not hold, otherwise `not measured` as soon as one is missing,
/// otherwise true.
fn verdict(checks: &[Option<bool>]) -> Value {
    bench_runner::all_of(checks)
        .map_or_else(|| json!(bench_runner::NOT_MEASURED), |held| json!(held))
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
        (Some((p50, p99)), _) => json!({ fields::SERIES: key, "p50_ns": p50, "p99_ns": p99 }),
        (None, Reader::Verdict) => {
            json!({ fields::SERIES: key, "verdict": bench_runner::NOT_MEASURED })
        }
        (None, Reader::Nobody) => json!({ fields::SERIES: key, "measured": false }),
    }
}

/// [`published`], with the maximum when measured: a series of the « saturated cores » variant.
fn published_with_max(series: &[Value], key: &str, reader: Reader) -> Value {
    let mut entry = published(series, key, reader);
    if entry.get("p99_ns").is_some() {
        entry["max_ns"] = metric(series, key, fields::ROUND_TRIP_NS)["max"].clone();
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
            let key = id(fields::IDLE, form, VERDICT_TRANSPORT, 1, clients, SMALL);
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
                    &id(fields::IDLE, form, transport, 1, clients, SMALL),
                    Reader::Nobody,
                ));
            }
        }
        let mut saturated = published_with_max(
            series,
            &id(fields::SATURATED, form, VERDICT_TRANSPORT, 1, 1, SMALL),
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
                    &id(fields::SATURATED, form, transport, 1, 1, SMALL),
                    Reader::Nobody,
                )
            })
            .collect();
        out.push(json!({
            fields::FORM: form,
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
        fields::FORMS: out,
    })
}

/// (b) For each form, by DEC-130 on the medians: the Unix domain, unless TCP is faster beyond the
/// noise (one client, one hop) at 256 bytes or 64 KiB; faster at one size and slower at the
/// other, `mixed`; one size missing on either transport, `not measured`. The 99th percentiles
/// are published beside, without a verdict: the demand gives (b) no absolute budget.
fn unix_or_tcp(series: &[Value]) -> Value {
    let forms: Vec<Value> = FORMS
        .iter()
        .map(|form| unix_or_tcp_beyond_noise(series, form))
        .collect();
    json!({
        "rule": unix_or_tcp_rule(),
        "p99": "published beside each verdict, without a verdict: a 99th percentile has no interquartile range, the noise rule does not read it, and the demand gives rule (b) no absolute budget (« Conditions », point 3)",
        "design": "the design (006-commandes-securite.md §3.9.1) keeps the Unix domain for security alone, the peer check (a peer of another user refused before any exchange, which TCP does not allow), whatever this verdict; it is the architect's, not the rule's",
        fields::FORMS: forms,
    })
}

/// Rule (b) of the demand, read by DEC-130 (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` of the demands, bench 2, and its
/// « Conditions », point 3).
fn unix_or_tcp_rule() -> String {
    format!(
        "DEC-130: no threshold between two measured options; read on the medians: TCP is taken if it is faster than the Unix domain beyond the noise ({}), one client, one hop, at 256 bytes and at 64 KiB: faster at one size and not slower at the other gives tcp; faster at one size and slower at the other gives mixed (each option wins a size: combine before choosing); otherwise the Unix domain stays (a gap in the noise keeps it, and is measured again); a size not measured on either transport gives `not measured`",
        noise_rule_text()
    )
}

/// Rule (b) for `form`: at 256 bytes and 64 KiB, TCP against the Unix domain by the common noise
/// rule (`common::noise_gap_of`), on the medians, without a threshold; the choice by
/// [`unix_or_tcp_rule`].
fn unix_or_tcp_beyond_noise(series: &[Value], form: &str) -> Value {
    let mut sizes = Vec::new();
    let (mut tcp_faster, mut unix_faster, mut missing) = (false, false, false);
    for size in [SMALL, MEDIUM] {
        let tcp = metric(
            series,
            &id(fields::IDLE, form, fields::TCP, 1, 1, size),
            fields::ROUND_TRIP_NS,
        );
        let unix = metric(
            series,
            &id(fields::IDLE, form, fields::UNIX, 1, 1, size),
            fields::ROUND_TRIP_NS,
        );
        // TCP first: `FirstLower` is TCP faster.
        let gap = common::noise_gap_of(tcp, unix);
        tcp_faster |= gap == Some(Gap::FirstLower);
        unix_faster |= gap == Some(Gap::SecondLower);
        missing |= gap.is_none();
        let verdict = common::named_verdict(gap, "tcp faster", "unix faster");
        // The verdict reads the medians; the 99th percentiles are published beside it.
        sizes.push(json!({ fields::BYTES: size,
            "tcp_p50_ns": tcp["p50"], "unix_p50_ns": unix["p50"],
            "tcp_iqr_ns": tcp["iqr"], "unix_iqr_ns": unix["iqr"],
            "tcp_p99_ns": tcp["p99"], "unix_p99_ns": unix["p99"],
            "verdict": verdict }));
    }
    let choice = if missing {
        bench_runner::NOT_MEASURED
    } else if tcp_faster && unix_faster {
        "mixed"
    } else if tcp_faster {
        fields::TCP
    } else {
        fields::UNIX
    };
    json!({ fields::FORM: form, fields::SIZES: sizes, "choice": choice })
}

/// The hop the relay adds for `form` on `transport` at `size`, one client: the 50th and 99th
/// percentiles of two hops less those of one.
fn added_hop(series: &[Value], form: &str, transport: &str, size: u64) -> Option<(f64, f64)> {
    let (p50_1, p99_1) = p50_p99(series, &id(fields::IDLE, form, transport, 1, 1, size))?;
    let (p50_2, p99_2) = p50_p99(series, &id(fields::IDLE, form, transport, 2, 1, size))?;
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
                Some((p50, p99)) => json!({ fields::BYTES: size, "added_p50_ns": p50,
                    "added_p99_ns": p99, "limit_p99_ns": limit, "within_limit": p99 <= limit }),
                None => json!({ fields::BYTES: size, "limit_p99_ns": limit, "verdict": bench_runner::NOT_MEASURED }),
            });
        }
        let mut others = Vec::new();
        for transport in &p.transports {
            for &size in &p.sizes {
                if transport == VERDICT_TRANSPORT && (size == SMALL || size == MEDIUM) {
                    continue;
                }
                others.push(match added_hop(series, form, transport, size) {
                    Some((p50, p99)) => json!({ fields::TRANSPORT: transport, fields::BYTES: size,
                        "added_p50_ns": p50, "added_p99_ns": p99 }),
                    None => json!({ fields::TRANSPORT: transport, fields::BYTES: size,
                        "measured": false }),
                });
            }
        }
        out.push(json!({
            fields::FORM: form,
            "on_unix": on_unix,
            "relay_kept_on_unix": verdict(&kept),
            "published": others,
        }));
    }
    json!({
        "rule": "the relay is kept if the hop it adds (99th percentile of two hops less that of one, one client) costs at most 200 µs for 256 bytes and 2 ms for 64 KiB; otherwise the design is amended",
        "transport_read": TRANSPORT_READ,
        fields::FORMS: out,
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
                        let ia = id(fields::IDLE, a, transport, 1, clients, size);
                        let ib = id(fields::IDLE, b, transport, 1, clients, size);
                        let (ma, mb) = (
                            metric(series, &ia, fields::ROUND_TRIP_NS),
                            metric(series, &ib, fields::ROUND_TRIP_NS),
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
            ground: common::Ground::for_tests(),
        }
    }

    /// Rule (b) read by DEC-130: TCP taken as soon as it is faster beyond the noise on the
    /// medians, whatever the gain, without being slower at the other size; each faster at one
    /// size gives mixed; in the noise keeps the Unix domain; the 99th percentiles published
    /// beside, without a verdict.
    #[test]
    fn rule_b_reads_the_medians_by_dec_130() {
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
        // 3 % faster at both sizes: no share asked, TCP is taken.
        let small_gain = rule(97.0, 97.0);
        assert_eq!(small_gain["form"], "a");
        assert_eq!(small_gain["choice"], "tcp");
        // Each key published beside the verdict is the right one.
        for size in 0..2 {
            let published = &small_gain["sizes"][size];
            assert_eq!(published["verdict"], "tcp faster");
            assert_eq!(published["tcp_p50_ns"], 97.0);
            assert_eq!(published["tcp_p99_ns"], 194.0);
            assert_eq!(published["tcp_iqr_ns"], 0.5);
            assert_eq!(published["unix_p50_ns"], 100.0);
            assert_eq!(published["unix_p99_ns"], 200.0);
            assert_eq!(published["unix_iqr_ns"], 1.0);
            assert!(published.get("tcp_faster_share").is_none());
        }
        // The verdict reads the medians: equal medians, a 99th percentile of TCP 40 % lower: in
        // the noise, the Unix domain stays.
        let tail_only = at((100.0, 200.0), (100.0, 120.0), (100.0, 120.0));
        assert_eq!(tail_only["sizes"][0]["verdict"], "in the noise");
        assert_eq!(tail_only["sizes"][1]["verdict"], "in the noise");
        assert_eq!(tail_only["choice"], "unix");
        // A 99th percentile of TCP higher, its median lower beyond the noise: TCP.
        let tail_worse = at((100.0, 200.0), (90.0, 400.0), (90.0, 400.0));
        assert_eq!(tail_worse["choice"], "tcp");
        // Within the larger interquartile range (2 ns), in the noise; past it, a verdict.
        assert_eq!(rule(97.0, 99.0)["choice"], "tcp");
        assert_eq!(rule(97.0, 103.0)["choice"], "mixed");
        assert_eq!(rule(99.0, 101.0)["choice"], "unix");
        assert_eq!(rule(105.0, 105.0)["choice"], "unix");
        // A size missing on either transport: not measured, never a choice.
        let list = vec![
            series("idle/a/unix/1hop/1c/256", 100.0, 200.0, 1.0),
            series("idle/a/tcp/1hop/1c/256", 105.0, 210.0, 1.0),
            series("idle/a/unix/1hop/1c/65536", 100.0, 200.0, 1.0),
        ];
        assert_eq!(
            unix_or_tcp(&list)["forms"][0]["choice"],
            bench_runner::NOT_MEASURED
        );
        let missing = unix_or_tcp(&[]);
        assert_eq!(missing["forms"][0]["choice"], bench_runner::NOT_MEASURED);
        assert!(
            missing["rule"]
                .as_str()
                .is_some_and(|r| r.contains("DEC-130") && r.contains("medians"))
        );
        assert!(
            missing["p99"]
                .as_str()
                .is_some_and(|r| r.contains("without a verdict"))
        );
        assert!(
            missing["design"]
                .as_str()
                .is_some_and(|r| r.contains("peer check"))
        );
        assert!(missing.get("dec_130_rule").is_none());
        assert!(missing["forms"][0].get("dec_130").is_none());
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
        assert_eq!(
            rule["forms"][0]["relay_kept_on_unix"],
            bench_runner::NOT_MEASURED
        );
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
        assert_eq!(form["holds_the_budget_on_unix"], bench_runner::NOT_MEASURED);
        assert_eq!(
            form["budget_256_bytes_on_unix"][1]["verdict"],
            bench_runner::NOT_MEASURED
        );
        assert_eq!(
            form["kept_under_saturated_cores_on_unix"],
            bench_runner::NOT_MEASURED
        );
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
        let owned = |list: &[&str]| list.iter().map(|f| (*f).to_owned()).collect::<Vec<_>>();
        let parts = |list: &[&str]| variant_parts(&owned(list), &owned(&TRANSPORTS));
        assert!(parts(&["c", "a", "b"]).is_empty());
        assert_eq!(parts(&["a"]), ["a"]);
        assert_eq!(parts(&["c", "a"]), ["ac"]);
        assert_eq!(variant_parts(&owned(&FORMS), &owned(&["tcp"])), ["tcp"]);
        assert_eq!(
            bench_runner::variant_name(OUTPUT.get(), &parts(&["a"])),
            "bench/resultats/P1/prep-commandes-socket-a.json"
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
            bench_runner::NOT_MEASURED
        );
        assert_eq!(rules[1]["forms"][0]["choice"], bench_runner::NOT_MEASURED);
        assert_eq!(
            rules[2]["forms"][0]["relay_kept_on_unix"],
            bench_runner::NOT_MEASURED
        );
    }
}
