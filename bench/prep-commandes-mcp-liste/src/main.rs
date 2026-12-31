//! The command of the preparatory bench `prep-commandes-mcp-liste`: what `rmcp` costs to list a
//! catalogue of tools and to call one, against the plan B that serves the same answers already
//! serialized, and a witness that serializes them at each request (README.md of the bench;
//! demand: bench 3 of
//! `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --locked --manifest-path bench/prep-commandes-mcp-liste/Cargo.toml --target-dir target/bench/prep-commandes-mcp-liste -- [--trial] [--output <file>]
//! ```
//!
//! The machine side is `bench-runner`'s. This command builds the measured program twice (timed;
//! with the counting allocator), runs the timed build several times and the counting build
//! once, merges, and reads the demand's rule (its version with the « Réponses à l'auteur des
//! bancs »).
//!
//! Settings, besides those of `bench-runner`:
//!
//! | Variable | Default | Meaning |
//! |----------|---------|---------|
//! | `T3DD_PREP_MCP_LISTE_SERVERS` | `rmcp,bytes,serialize` | `rmcp`, the plan B, the witness serialized at each request; `rmcp` and at least one other |
//! | `T3DD_PREP_MCP_LISTE_TRANSPORTS` | `stdio,http` | standard input and output; HTTP in streams |
//! | `T3DD_PREP_MCP_LISTE_TOOLS` | `50,500,2000` | tools of the synthetic catalogues |
//! | `T3DD_PREP_MCP_LISTE_KINDS` | `page,cursor,full,call` | requests (README.md) |
//! | `T3DD_PREP_MCP_LISTE_REQUESTS` | 1000 | timed samples per series, over all the runs |
//! | `T3DD_PREP_MCP_LISTE_WARMUP` | 50 | samples before each series of each run, not timed |
//! | `T3DD_PREP_MCP_LISTE_PAGE_SIZE` | 100 | tools per page of `page` and `cursor` (`mcp.list_page_size`) |
//! | `T3DD_PREP_MCP_LISTE_TTL_MS` | 3600000 | `ttlMs` of a list (the design: long) |
//! | `T3DD_PREP_MCP_LISTE_ARGUMENTS_BYTES` | 200 | arguments of `tools/call`, serialized |
//! | `T3DD_PREP_MCP_LISTE_RUNS` | 3 | runs of the timed build |
//! | `T3DD_PREP_MCP_LISTE_ALLOC_REQUESTS` | 200 | samples per series of the counting build |
//! | `T3DD_PREP_MCP_LISTE_SEED` | 20261117 | seed of the catalogue |
//! | `T3DD_PREP_COMMANDES_TMPDIR` | `$TMPDIR` | folder of the servers' records, outside the repository |
//! | `T3DD_PREP_COMMANDES_CPU` | the machine's | CPU level of the release builds; unset or empty: the host's, as `rustc --print target-cpus` names it |

// The ids of the series, one file for both.
#[path = "../timed/src/series_ids.rs"]
mod series_ids;
#[path = "../timed/src/servers.rs"]
mod servers;
// The names both sides write, one file for both.
#[path = "../timed/src/fields.rs"]
mod fields;

use bench_runner::{Bench, Context, Gap, Stop, VariantOutput, chosen_part, whole_setting};
use prep_commandes_common::{
    self as common, Build, EmptyList, Level, Scratch, list_setting, metric, numbers_setting,
};
use serde_json::{Map, Value, json};
use series_ids::series_id;
use servers::SERVERS;
use std::path::Path;
use std::process::ExitCode;

const TIMED: Build = prep_commandes_common::timed_build!("timed", "");

const COUNTING: Build = prep_commandes_common::timed_build!("counting", common::COUNT_ALLOCATIONS);

/// The demand's rule: `rmcp` serving one page of 2 000 tools past this at the 99th percentile,
/// on one transport, takes plan B if plan B does better there beyond the noise.
const PAGE_P99_NS: f64 = 2_000_000.0;
/// The demand's rule: the same for the whole walk through the pages by the cursor.
const WALK_P99_NS: f64 = 20_000_000.0;
/// The catalogue the rule reads.
const RULE_TOOLS: u64 = 2000;
/// The tools of one page the rule reads (`mcp.list_page_size` of the design): a series served
/// otherwise answers a question the demand does not ask, and its case is not measured.
const RULE_PAGE_SIZE: u64 = 100;
/// The requests of the walk the rule reads: the catalogue's tools and the echo tool, by pages of
/// [`RULE_PAGE_SIZE`] (21 pages).
const RULE_WALK_PAGES: u64 = (RULE_TOOLS + 1).div_ceil(RULE_PAGE_SIZE);
/// The transports the rule reads: each of the two, whatever the settings.
const RULE_TRANSPORTS: [&str; 2] = [fields::STDIO, fields::HTTP];
/// The transports and the kinds of requests of the bench, the defaults of their settings.
const TRANSPORTS: [&str; 2] = [fields::STDIO, fields::HTTP];
const KINDS: [&str; 4] = [fields::PAGE, fields::CURSOR, fields::FULL, fields::CALL];

/// The result file: the published one when the whole bench is measured, otherwise named after what
/// is measured ([`variant_parts`]).
static OUTPUT: VariantOutput = VariantOutput::new(bench_runner::result_file!("P1"));

/// What the result file of a measure adds to the published name: the servers, the transports and
/// the kinds of requests measured, each when some of them are left out.
fn variant_parts(servers: &[String], transports: &[String], kinds: &[String]) -> Vec<String> {
    [
        (&SERVERS[..], servers),
        (&TRANSPORTS, transports),
        (&KINDS, kinds),
    ]
    .into_iter()
    .filter_map(|(all, chosen)| chosen_part(all, &|name| chosen.iter().any(|c| c == name)))
    .collect()
}
/// The result of `prep-commandes-socket`, for the cost of `tools/call` beside it.
const SOCKET_RESULT: &str = "bench/resultats/P1/prep-commandes-socket.json";

struct Params {
    servers: Vec<String>,
    transports: Vec<String>,
    tools: Vec<u64>,
    kinds: Vec<String>,
    requests: u64,
    warmup: u64,
    page_size: u64,
    ttl_ms: u64,
    arguments_bytes: u64,
    runs: u64,
    alloc_requests: u64,
    seed: u64,
    ground: common::Ground,
}

#[derive(Default)]
struct PrepCommandesMcpListe {
    params: Option<Params>,
    level: Option<Level>,
    builds: Vec<Value>,
    toolchain: Value,
    versions: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepCommandesMcpListe::default())
}

// The variables of the settings named more than once: each written here once.
/// The variable of the setting `kinds`.
const KINDS_VAR: &str = "T3DD_PREP_MCP_LISTE_KINDS";
/// The variable of the setting `requests`.
const REQUESTS_VAR: &str = "T3DD_PREP_MCP_LISTE_REQUESTS";
/// The variable of the setting `runs`.
const RUNS_VAR: &str = "T3DD_PREP_MCP_LISTE_RUNS";
/// The variable of the setting `servers`.
const SERVERS_VAR: &str = "T3DD_PREP_MCP_LISTE_SERVERS";

fn read_params(root: &Path, trial: bool) -> Result<Params, Stop> {
    let least = bench_runner::least_in(trial, bench_runner::LEAST_P99_SAMPLES);
    let runs = whole_setting(RUNS_VAR, 3, 1)?;
    let requests = whole_setting(REQUESTS_VAR, 1000, least)?;
    if runs > requests {
        return Err(Stop::Usage(format!(
            "{RUNS_VAR} must not exceed {REQUESTS_VAR}"
        )));
    }
    let servers = list_setting(
        SERVERS_VAR,
        &SERVERS.join(bench_runner::LIST_SEPARATOR),
        &SERVERS,
        EmptyList::Refused,
    )?;
    if !servers.iter().any(|s| s == fields::RMCP) || servers.len() < 2 {
        return Err(Stop::Usage(format!(
            "{SERVERS_VAR}: rmcp and at least one witness"
        )));
    }
    if let Some(warning) = order_warning(runs, servers.len()) {
        bench_runner::say!("{warning}");
    }
    Ok(Params {
        servers,
        transports: list_setting(
            "T3DD_PREP_MCP_LISTE_TRANSPORTS",
            &TRANSPORTS.join(bench_runner::LIST_SEPARATOR),
            &TRANSPORTS,
            EmptyList::Refused,
        )?,
        tools: numbers_setting(
            "T3DD_PREP_MCP_LISTE_TOOLS",
            "50,500,2000",
            1,
            EmptyList::Refused,
        )?,
        kinds: list_setting(
            KINDS_VAR,
            &KINDS.join(bench_runner::LIST_SEPARATOR),
            &KINDS,
            EmptyList::Refused,
        )?,
        requests,
        warmup: whole_setting("T3DD_PREP_MCP_LISTE_WARMUP", 50, 0)?,
        page_size: whole_setting("T3DD_PREP_MCP_LISTE_PAGE_SIZE", 100, 1)?,
        ttl_ms: whole_setting("T3DD_PREP_MCP_LISTE_TTL_MS", 3_600_000, 0)?,
        arguments_bytes: whole_setting("T3DD_PREP_MCP_LISTE_ARGUMENTS_BYTES", 200, 0)?,
        runs,
        alloc_requests: whole_setting("T3DD_PREP_MCP_LISTE_ALLOC_REQUESTS", 200, 1)?,
        seed: whole_setting("T3DD_PREP_MCP_LISTE_SEED", 20_261_117, 0)?,
        ground: common::Ground::read(root)?,
    })
}

/// The warning when the servers do not each open the order of a group as many times: the
/// measured program turns the order by one server from a run to the next, so only a number of
/// runs that is a multiple of the number of servers gives each server the same share.
fn order_warning(runs: u64, servers: usize) -> Option<String> {
    let servers = servers as u64;
    (servers > 0 && !runs.is_multiple_of(servers)).then(|| {
        format!(
            "{RUNS_VAR} = {runs} is not a multiple of the {servers} servers: they \
             do not all open the order of a group as many times (the first {} of \
             {SERVERS_VAR} open it once more)",
            runs % servers
        )
    })
}

impl PrepCommandesMcpListe {
    fn params(&self) -> Result<&Params, Stop> {
        bench_runner::read_before(&self.params, bench_runner::THE_SETTINGS)
    }
}

fn words(p: &Params, scratch: &Path, requests: u64, run: u64, output: &Path) -> Vec<String> {
    let mut words = vec![fields::RUN.to_owned()];
    for (name, value) in [
        (fields::OUTPUT, output.display().to_string()),
        (fields::SCRATCH, scratch.display().to_string()),
        (
            fields::SERVERS,
            p.servers.join(bench_runner::LIST_SEPARATOR),
        ),
        (
            fields::TRANSPORTS,
            p.transports.join(bench_runner::LIST_SEPARATOR),
        ),
        (
            fields::TOOLS,
            bench_runner::joined(&p.tools, bench_runner::LIST_SEPARATOR),
        ),
        (fields::KINDS, p.kinds.join(bench_runner::LIST_SEPARATOR)),
        (fields::REQUESTS, requests.to_string()),
        (fields::WARMUP, p.warmup.to_string()),
        (fields::PAGE_SIZE_OPTION, p.page_size.to_string()),
        (fields::SEED, p.seed.to_string()),
        (fields::TTL_MS, p.ttl_ms.to_string()),
        (fields::ARGUMENTS_BYTES, p.arguments_bytes.to_string()),
        (fields::RUN, run.to_string()),
    ] {
        words.push(format!("--{name}"));
        words.push(value);
    }
    words
}

impl Bench for PrepCommandesMcpListe {
    bench_runner::bench_identity! {
        variant_output: OUTPUT,
        programs: &[TIMED.program],
    }

    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop> {
        let p = read_params(root, trial)?;
        let level = Level::read(root)?;
        OUTPUT.name(&variant_parts(&p.servers, &p.transports, &p.kinds));
        let mut written = json!({
            fields::SERVERS: p.servers,
            fields::TRANSPORTS: p.transports,
            fields::TOOLS: p.tools,
            fields::KINDS: p.kinds,
            fields::REQUESTS: p.requests,
            fields::WARMUP: p.warmup,
            fields::PAGE_SIZE: p.page_size,
            "ttl_ms": p.ttl_ms,
            "arguments_bytes": p.arguments_bytes,
            "runs": p.runs,
            "alloc_requests": p.alloc_requests,
            fields::SEED: p.seed,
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
            COUNTING.manifest,
            COUNTING.features,
            &[
                fields::RMCP,
                "tokio",
                "hyper",
                "hyper-util",
                "serde",
                "serde_json",
                fields::HTTP,
                "http-body",
                "http-body-util",
                fields::BYTES,
                "tower-service",
                "stats_alloc",
            ],
        )?;
        self.builds = vec![TIMED.run(context, level)?, COUNTING.run(context, level)?];
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        let scratch = Scratch::create(&p.ground.temporary, "mcp-liste")?;
        let timed = common::run_and_merge(
            context,
            "timed",
            &TIMED.program_path(&context.root),
            p.runs,
            &|run, output| {
                let share = bench_runner::share_of_run(p.requests, p.runs, run);
                words(p, scratch.path(), share, run, output)
            },
        )?;
        let counted = common::run_and_merge(
            context,
            "counting",
            &COUNTING.program_path(&context.root),
            1,
            &|run, output| words(p, scratch.path(), p.alloc_requests, run, output),
        )?;
        drop(scratch);
        let series = timed.summarised();
        let counted_series = counted.summarised();
        let list = list_rule(&series);
        let plan_b = list["takes_plan_b"].clone();
        let socket = bench_runner::read_json(&context.root.join(SOCKET_RESULT)).ok();
        Ok(json!({
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "builds": self.builds,
            fields::DESCRIBE: timed.describe,
            "noise_rule": common::noise_rule(),
            "runs": timed.log,
            "counting_runs": counted.log,
            "rules": {
                "list_time": list,
                "allocation_growth": allocations_published(&counted_series, p),
                "plan_b_pre_serialized_pages": plan_b,
                fields::CALL: call_costs(&series, &counted_series, p, socket.as_ref()),
            },
            fields::SERIES: series,
            "counting_series": counted_series,
            "raw_samples": context.raw.join("timed-merged.json").display().to_string(),
        }))
    }
}

/// The median, the 99th percentile and the largest value of a metric.
fn spread(metric: &Value) -> Value {
    json!({ "p50": metric["p50"], "p99": metric["p99"], "max": metric["max"] })
}

/// Whether a series of `kind`, by its `info`, is served as the rule asks: pages of
/// [`RULE_PAGE_SIZE`] tools and, for the walk, [`RULE_WALK_PAGES`] requests per sample.
fn as_the_rule_asks(info: &Value, kind: &str) -> bool {
    let requests = if kind == fields::CURSOR {
        RULE_WALK_PAGES
    } else {
        1
    };
    info[fields::PAGE_SIZE].as_u64() == Some(RULE_PAGE_SIZE)
        && info[fields::REQUESTS_PER_SAMPLE].as_u64() == Some(requests)
}

/// A verdict of `rmcp` against the plan B by the noise rule (`common::noise_gap_of`, on the
/// medians, `rmcp` first) in the words the result writes, naming the faster.
fn rmcp_against_plan_b_words(gap: Option<Gap>) -> &'static str {
    common::named_verdict(gap, "rmcp faster", "plan B faster")
}

/// `tools/list` in a catalogue of 2 000 tools, pages of 100 tools, on each transport: `rmcp`'s
/// server time at the 99th percentile, one page against 2 ms, the walk by the cursor (21 pages)
/// against 20 ms; past it, plan B if its pages do better than `rmcp` beyond the noise (DEC-103,
/// on the medians) in that same case; under it, `rmcp` keeps the case whatever plan B does
/// (plan B not read). A case is `not measured` when the series of `rmcp` lacks, when it is
/// served otherwise than the rule asks (pages of another size, another number of pages to the
/// walk) or, past the limit, when the series of plan B lacks or is served otherwise; plan B is
/// taken by one case, otherwise the rule is `not measured` if one case is, `false` else. The one
/// answer of 2 000 tools (`full`) is published without a threshold, with the witnesses.
fn list_rule(series: &[Value]) -> Value {
    let mut cases = Vec::new();
    let mut decided: Vec<Option<bool>> = Vec::new();
    for transport in RULE_TRANSPORTS {
        for (kind, limit) in [(fields::PAGE, PAGE_P99_NS), (fields::CURSOR, WALK_P99_NS)] {
            let server = |mode: &str| {
                metric(
                    series,
                    &series_id(transport, mode, RULE_TOOLS, kind),
                    fields::SERVER_NS,
                )
            };
            let rmcp_id = series_id(transport, fields::RMCP, RULE_TOOLS, kind);
            let info = &common::series_of(series, &rmcp_id)["info"];
            let plan_b_id = series_id(transport, fields::BYTES, RULE_TOOLS, kind);
            let (rmcp, plan_b) = (
                metric(series, &rmcp_id, fields::SERVER_NS),
                server(fields::BYTES),
            );
            let over = rmcp["p99"]
                .as_f64()
                .filter(|_| as_the_rule_asks(info, kind))
                .map(|v| v > limit);
            let gap = if as_the_rule_asks(&common::series_of(series, &plan_b_id)["info"], kind) {
                common::noise_gap_of(rmcp, plan_b)
            } else {
                None
            };
            // `rmcp` first: `SecondLower` is plan B faster.
            let plan_b_better = gap.map(|g| g == Gap::SecondLower);
            let takes = match over {
                Some(true) => plan_b_better,
                other => other,
            };
            decided.push(takes);
            cases.push(json!({
                fields::TRANSPORT: transport,
                fields::KIND: kind,
                fields::SERIES: &rmcp_id,
                fields::PAGE_SIZE: info[fields::PAGE_SIZE],
                fields::REQUESTS_PER_SAMPLE: info[fields::REQUESTS_PER_SAMPLE],
                "limit_ns": limit,
                "rmcp_server_ns": spread(rmcp),
                "rmcp_round_trip_ns": spread(metric(series, &rmcp_id, fields::ROUND_TRIP_NS)),
                "bytes_server_ns": spread(plan_b),
                "serialize_server_ns": spread(server(fields::SERIALIZE)),
                "rmcp_over_the_limit_at_p99": over,
                "rmcp_against_plan_b": rmcp_against_plan_b_words(gap),
                "takes_plan_b": takes.map_or(json!(bench_runner::NOT_MEASURED), |t| json!(t)),
            }));
        }
    }
    let takes = if decided.contains(&Some(true)) {
        json!(true)
    } else if decided.contains(&None) {
        json!(bench_runner::NOT_MEASURED)
    } else {
        json!(false)
    };
    let full: Vec<Value> = RULE_TRANSPORTS
        .iter()
        .map(|transport| {
            let server = |mode: &str| spread(metric(series, &series_id(transport, mode, RULE_TOOLS, fields::FULL), fields::SERVER_NS));
            json!({ fields::TRANSPORT: transport, "rmcp_server_ns": server(fields::RMCP),
                    "bytes_server_ns": server(fields::BYTES), "serialize_server_ns": server(fields::SERIALIZE) })
        })
        .collect();
    json!({
        "rule": "pre-serialized pages (plan B) if, in a catalogue of 2 000 tools, rmcp serves one page of 100 tools in more than 2 ms at the 99th percentile, or the whole walk by the cursor in more than 20 ms at the 99th percentile, on one of the transports (server time), and if plan B does better than rmcp beyond the noise in that same case; under the limit, rmcp keeps the case without plan B being read; a case is not measured when rmcp's series lacks or is not served by pages of 100 tools (21 pages to the walk), or, past the limit, when plan B's series lacks or is served otherwise; the one answer of 2 000 tools is published without a threshold",
        "cases": cases,
        "full_published": full,
        "takes_plan_b": takes,
    })
}

/// The allocations of each server, per request (the counting build's server side): number and
/// bytes, by transport, kind and catalogue; published without a threshold.
fn allocations_published(counted: &[Value], p: &Params) -> Value {
    let mut out = Vec::new();
    for transport in &p.transports {
        for kind in &p.kinds {
            for &tools in &p.tools {
                let by_server: Map<String, Value> = p
                    .servers
                    .iter()
                    .map(|mode| {
                        let series = series_id(transport, mode, tools, kind);
                        let count = metric(counted, &series, fields::SERVER_ALLOCATIONS);
                        let grown = metric(counted, &series, fields::SERVER_REALLOCATIONS);
                        let bytes = metric(counted, &series, fields::SERVER_BYTES_ALLOCATED);
                        (mode.clone(), json!({ "allocations_mean": count["mean"], "allocations_p50": count["p50"],
                                               "reallocations_mean": grown["mean"], "reallocations_p50": grown["p50"],
                                               "bytes_mean": bytes["mean"], "bytes_p50": bytes["p50"] }))
                    })
                    .collect();
                out.push(json!({ fields::TRANSPORT: transport, fields::KIND: kind, fields::TOOLS: tools, "per_request": by_server }));
            }
        }
    }
    json!({
        "rule": "published without a threshold (the demand): allocations, reallocations (every reallocation of a block, growing or shrinking it, which the counting allocator never counts as an allocation) and bytes allocated (those of the allocations, and what a reallocation grows a block by) per request on the server's side, for rmcp and for the witnesses (a walk by the cursor: the sum over its pages)",
        fields::SERIES: out,
    })
}

/// `tools/call` of the echo tool: round trip, server time and allocations of `rmcp`, the round
/// trip of each witness, by transport; beside it, when `prep-commandes-socket` has a result, the
/// round trip of 256 bytes over its socket (form C, `tokio` as here; TCP for HTTP, Unix for
/// standard I/O as the closest), without a threshold.
fn call_costs(series: &[Value], counted: &[Value], p: &Params, socket: Option<&Value>) -> Value {
    const RULE: &str = "published without a threshold: it enters the latency budget of the design";
    if !p.kinds.iter().any(|k| k == fields::CALL) {
        return json!({
            "rule": RULE,
            fields::SERIES: format!("not measured: {KINDS_VAR} has no call"),
        });
    }
    let socket_series_list = socket.map(|s| {
        s[fields::RESULT][fields::SERIES]
            .as_array()
            .map_or(&[][..], Vec::as_slice)
    });
    let mut out = Vec::new();
    for transport in &p.transports {
        for &n in &p.tools {
            let id = |mode: &str| series_id(transport, mode, n, fields::CALL);
            let (rt, server) = (
                metric(series, &id(fields::RMCP), fields::ROUND_TRIP_NS),
                metric(series, &id(fields::RMCP), fields::SERVER_NS),
            );
            let witnesses: Map<String, Value> = p
                .servers
                .iter()
                .filter(|m| *m != fields::RMCP)
                .map(|m| {
                    let w = metric(series, &id(m), fields::ROUND_TRIP_NS);
                    (m.clone(), json!({ "p50": w["p50"], "p99": w["p99"] }))
                })
                .collect();
            let allocations = metric(counted, &id(fields::RMCP), fields::SERVER_ALLOCATIONS);
            let reallocations = metric(counted, &id(fields::RMCP), fields::SERVER_REALLOCATIONS);
            let socket_series = if transport == fields::HTTP {
                "idle/c/tcp/1hop/1c/256"
            } else {
                "idle/c/unix/1hop/1c/256"
            };
            let beside = socket_series_list.map_or_else(
                || json!("not measured: prep-commandes-socket has no result in bench/resultats/P1/"),
                |list| {
                    let m = metric(list, socket_series, fields::ROUND_TRIP_NS);
                    json!({ fields::SERIES: socket_series, "p50": m["p50"], "p99": m["p99"],
                            "over_it_p50": rt["p50"].as_f64().zip(m["p50"].as_f64()).map(|(a, b)| a - b),
                            "over_it_p99": rt["p99"].as_f64().zip(m["p99"].as_f64()).map(|(a, b)| a - b) })
                },
            );
            out.push(json!({
                fields::TRANSPORT: transport,
                fields::TOOLS: n,
                fields::ROUND_TRIP_NS: { "p50": rt["p50"], "p99": rt["p99"] },
                fields::SERVER_NS: { "p50": server["p50"], "p99": server["p99"] },
                "server_allocations_mean": allocations["mean"],
                "server_reallocations_mean": reallocations["mean"],
                "witnesses_round_trip_ns": witnesses,
                "socket_bench": beside,
            }));
        }
    }
    json!({
        "rule": RULE,
        fields::SERIES: out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_of_servers_transports_or_kinds_never_takes_the_published_name() {
        let owned = |list: &[&str]| list.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        let (servers, transports, kinds) = (owned(&SERVERS), owned(&TRANSPORTS), owned(&KINDS));
        assert!(variant_parts(&servers, &transports, &kinds).is_empty());
        for (parts, named) in [
            (
                variant_parts(&servers[..2], &transports, &kinds),
                servers[..2].join("-"),
            ),
            (
                variant_parts(&servers, &owned(&["http"]), &kinds),
                "http".to_owned(),
            ),
            (
                variant_parts(&servers, &transports, &owned(&["call", "page"])),
                "page-call".to_owned(),
            ),
        ] {
            assert_eq!(parts, [named]);
        }
        OUTPUT.name(&["http".to_owned()]);
        let bench = PrepCommandesMcpListe::default();
        assert_eq!(
            bench.default_output(),
            "bench/resultats/P1/prep-commandes-mcp-liste-http.json"
        );
        assert_eq!(
            bench.full_output(),
            "bench/resultats/P1/prep-commandes-mcp-liste.json"
        );
    }

    fn params(kinds: &[&str]) -> Params {
        Params {
            servers: SERVERS.map(str::to_owned).to_vec(),
            transports: vec!["http".into()],
            tools: vec![50, 500, 2000],
            kinds: kinds.iter().map(|k| (*k).to_owned()).collect(),
            requests: 1,
            warmup: 0,
            page_size: 100,
            ttl_ms: 0,
            arguments_bytes: 0,
            runs: 1,
            alloc_requests: 1,
            seed: 0,
            ground: common::Ground::for_tests(),
        }
    }

    /// A series served as the rule asks.
    fn server(id: &str, p50: f64, iqr: f64, p99: f64) -> Value {
        let requests = if id.ends_with("/cursor") { 21 } else { 1 };
        json!({ "id": id, "info": { "page_size": 100, "requests_per_sample": requests },
                "metrics": { "server_ns": { "p50": p50, "iqr": iqr, "p99": p99 } } })
    }

    /// Every case of the rule, `rmcp` at `rmcp_p99` for one page, under its limits otherwise,
    /// the plan B at a median of `plan_b`.
    fn cases(rmcp_p99: f64, plan_b: f64) -> Vec<Value> {
        let mut all = Vec::new();
        for transport in RULE_TRANSPORTS {
            for kind in ["page", "cursor"] {
                let p99 = if kind == "page" && transport == "http" {
                    rmcp_p99
                } else {
                    1.0
                };
                all.push(server(
                    &series_id(transport, "rmcp", RULE_TOOLS, kind),
                    1_000_000.0,
                    10_000.0,
                    p99,
                ));
                all.push(server(
                    &series_id(transport, "bytes", RULE_TOOLS, kind),
                    plan_b,
                    10_000.0,
                    1.0,
                ));
            }
        }
        all
    }

    #[test]
    fn the_walk_of_the_rule_has_21_pages() {
        assert_eq!(RULE_WALK_PAGES, 21);
    }

    #[test]
    fn a_case_served_otherwise_than_the_rule_asks_is_not_measured() {
        let case = |rule: &Value, transport: &str, kind: &str| {
            rule["cases"]
                .as_array()
                .and_then(|c| {
                    c.iter()
                        .find(|c| c["transport"] == transport && c["kind"] == kind)
                })
                .map(|c| c["takes_plan_b"].clone())
        };
        // Pages of 50 tools, rmcp past the limit and plan B faster: no verdict.
        let mut halves = cases(3_000_000.0, 1.0);
        for s in &mut halves {
            s["info"]["page_size"] = json!(50);
        }
        let rule = list_rule(&halves);
        assert_eq!(rule["takes_plan_b"], bench_runner::NOT_MEASURED);
        assert_eq!(
            case(&rule, "http", "page"),
            Some(json!(bench_runner::NOT_MEASURED))
        );
        // A walk of 20 requests: the walk not measured, the page still read.
        let mut short = cases(3_000_000.0, 1.0);
        for s in short
            .iter_mut()
            .filter(|s| s["id"] == series_id("stdio", "rmcp", RULE_TOOLS, "cursor"))
        {
            s["info"]["requests_per_sample"] = json!(20);
        }
        let rule = list_rule(&short);
        assert_eq!(
            case(&rule, "stdio", "cursor"),
            Some(json!(bench_runner::NOT_MEASURED))
        );
        assert_eq!(case(&rule, "http", "page"), Some(json!(true)));
        assert_eq!(rule["takes_plan_b"], true);
        // Past the limit, plan B served otherwise: not measured.
        let mut other_plan_b = cases(3_000_000.0, 1.0);
        for s in other_plan_b
            .iter_mut()
            .filter(|s| s["id"] == series_id("http", "bytes", RULE_TOOLS, "page"))
        {
            s["info"]["page_size"] = json!(50);
        }
        let rule = list_rule(&other_plan_b);
        assert_eq!(
            case(&rule, "http", "page"),
            Some(json!(bench_runner::NOT_MEASURED))
        );
    }

    #[test]
    fn rmcp_and_plan_b_are_named_in_their_comparison() {
        let s = |p50: f64| json!({ "p50": p50, "iqr": 1.0 });
        let said = |a: &Value, b: &Value| rmcp_against_plan_b_words(common::noise_gap_of(a, b));
        // `rmcp` first, as `list_rule` reads it: `SecondLower` is plan B faster.
        assert_eq!(
            common::noise_gap_of(&s(20.0), &s(10.0)),
            Some(Gap::SecondLower)
        );
        assert_eq!(said(&s(10.0), &s(20.0)), "rmcp faster");
        assert_eq!(said(&s(20.0), &s(10.0)), "plan B faster");
        assert_eq!(said(&s(10.0), &s(11.0)), "in the noise");
        assert_eq!(said(&s(10.0), &Value::Null), bench_runner::NOT_MEASURED);
        let rule = list_rule(&cases(3_000_000.0, 1.0));
        assert_eq!(rule["cases"][2]["rmcp_against_plan_b"], "plan B faster");
    }

    #[test]
    fn the_order_warns_when_the_runs_do_not_share_it_evenly() {
        assert!(order_warning(3, 3).is_none());
        assert!(order_warning(6, 3).is_none());
        assert!(order_warning(2, 3).is_some_and(|w| w.contains("the first 2 of")));
        assert!(order_warning(4, 2).is_none());
        assert!(order_warning(3, 2).is_some());
    }

    #[test]
    fn plan_b_past_the_limit_only_if_it_does_better_beyond_the_noise() {
        assert_eq!(list_rule(&cases(2_000_000.0, 1.0))["takes_plan_b"], false);
        assert_eq!(list_rule(&cases(2_000_001.0, 1.0))["takes_plan_b"], true);
        // Past the limit, but plan B in the noise of rmcp: rmcp serves.
        assert_eq!(
            list_rule(&cases(2_000_001.0, 990_000.0))["takes_plan_b"],
            false
        );
        assert_eq!(list_rule(&[])["takes_plan_b"], bench_runner::NOT_MEASURED);
        // One case missing, the others under their limits: not measured.
        let mut lacking = cases(1.0, 1.0);
        lacking.retain(|s| s["id"] != series_id("stdio", "rmcp", RULE_TOOLS, "cursor"));
        assert_eq!(
            list_rule(&lacking)["takes_plan_b"],
            bench_runner::NOT_MEASURED
        );
        // Past the limit without plan B to compare: not measured.
        let mut alone = cases(3_000_000.0, 1.0);
        alone.retain(|s| s["id"] != series_id("http", "bytes", RULE_TOOLS, "page"));
        assert_eq!(
            list_rule(&alone)["takes_plan_b"],
            bench_runner::NOT_MEASURED
        );
    }

    #[test]
    fn the_call_is_not_measured_without_its_kind() {
        let p = params(&["page"]);
        assert!(call_costs(&[], &[], &p, None)["series"].is_string());
        let p = params(&["call"]);
        assert!(call_costs(&[], &[], &p, None)["series"].is_array());
    }

    #[test]
    fn the_allocations_are_published_for_every_server() {
        let p = params(&["page"]);
        let counted = vec![json!({ "id": "http/serialize/50/page",
            "metrics": { "server_allocations": { "mean": 3.0 },
                         "server_reallocations": { "mean": 2.0 } } })];
        let published = allocations_published(&counted, &p);
        let serialize = &published["series"][0]["per_request"]["serialize"];
        assert_eq!(serialize["allocations_mean"], 3.0);
        // The reallocations are published beside the allocations.
        assert_eq!(serialize["reallocations_mean"], 2.0);
        assert_eq!(published["series"].as_array().map(Vec::len), Some(3));
    }
}
