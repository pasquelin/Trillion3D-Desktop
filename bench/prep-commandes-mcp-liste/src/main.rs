//! The command of the preparatory bench `prep-commandes-mcp-liste`: what `rmcp` costs to list a
//! catalogue of tools and to call one, against a witness that serves the same answers already
//! serialized (README.md of the bench; demand: bench 3 of
//! `docs/plan/P1-bancs-preparatoires/commandes.md`).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --manifest-path bench/prep-commandes-mcp-liste/Cargo.toml --target-dir target/bench/prep-commandes-mcp-liste -- [--trial] [--output <file>]
//! ```
//!
//! The machine side is `bench-runner`'s. This command builds the measured program twice (timed;
//! with the counting allocator), runs the timed build several times and the counting build
//! once, merges, and reads the demand's rule.
//!
//! Settings, besides those of `bench-runner`:
//!
//! | Variable | Default | Meaning |
//! |----------|---------|---------|
//! | `T3DD_PREP_MCP_LISTE_TRANSPORTS` | `stdio,http` | standard input and output; HTTP in streams |
//! | `T3DD_PREP_MCP_LISTE_TOOLS` | `50,500,2000` | tools of the synthetic catalogues |
//! | `T3DD_PREP_MCP_LISTE_KINDS` | `page,cursor,full,call` | requests (README.md) |
//! | `T3DD_PREP_MCP_LISTE_REQUESTS` | 1000 | timed samples per series, over all the runs |
//! | `T3DD_PREP_MCP_LISTE_WARMUP` | 50 | samples before each series of each run, not timed |
//! | `T3DD_PREP_MCP_LISTE_PAGE_SIZE` | 100 | tools per page of `page` and `cursor` |
//! | `T3DD_PREP_MCP_LISTE_TTL_MS` | 3600000 | `ttlMs` of a list (the design: long) |
//! | `T3DD_PREP_MCP_LISTE_ARGUMENTS_BYTES` | 200 | arguments of `tools/call`, serialized |
//! | `T3DD_PREP_MCP_LISTE_RUNS` | 3 | runs of the timed build |
//! | `T3DD_PREP_MCP_LISTE_ALLOC_REQUESTS` | 200 | samples per series of the counting build |
//! | `T3DD_PREP_MCP_LISTE_SEED` | 20261117 | seed of the catalogue |
//! | `T3DD_PREP_COMMANDES_TMPDIR` | `$TMPDIR` | folder of the servers' records, outside the repository |

use bench_runner::{Bench, Context, Stop, whole_setting};
use prep_commandes_common::{
    self as common, Build, EmptyList, Scratch, joined, list_setting, metric, numbers_setting,
};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const TIMED: Build = Build {
    name: "timed",
    manifest: "bench/prep-commandes-mcp-liste/timed/Cargo.toml",
    folder: "target/bench/prep-commandes-mcp-liste-timed",
    features: "",
    program: "prep-commandes-mcp-liste-timed",
};

const COUNTING: Build = Build {
    name: "counting",
    manifest: "bench/prep-commandes-mcp-liste/timed/Cargo.toml",
    folder: "target/bench/prep-commandes-mcp-liste-counting",
    features: "count-allocations",
    program: "prep-commandes-mcp-liste-timed",
};

const MEASURED_PROGRAMS: &[&str] = &["prep-commandes-mcp-liste-timed"];

/// The demand's rule: `tools/list` of 2 000 tools past this at the 99th percentile takes plan B.
const LIST_P99_NS: f64 = 2_000_000.0;
/// The catalogue the rule reads.
const RULE_TOOLS: u64 = 2000;
/// The demand's rule: allocations growing more than this many times faster than the witness's.
const GROWTH_RATIO: f64 = 2.0;
/// The result of `prep-commandes-socket`, for the cost of `tools/call` beside it.
const SOCKET_RESULT: &str = "bench/resultats/P1/prep-commandes-socket.json";

struct Params {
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
    temporary: PathBuf,
    recorded: Map<String, Value>,
}

#[derive(Default)]
struct PrepCommandesMcpListe {
    params: Option<Params>,
    builds: Vec<Value>,
    toolchain: Value,
    versions: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepCommandesMcpListe::default())
}

fn read_params(root: &Path, trial: bool) -> Result<Params, Stop> {
    let least = if trial { 1 } else { 100 };
    let runs = whole_setting("T3DD_PREP_MCP_LISTE_RUNS", 3, 1)?;
    let requests = whole_setting("T3DD_PREP_MCP_LISTE_REQUESTS", 1000, least)?;
    if runs > requests {
        return Err(Stop::Usage(
            "T3DD_PREP_MCP_LISTE_RUNS must not exceed T3DD_PREP_MCP_LISTE_REQUESTS".into(),
        ));
    }
    Ok(Params {
        transports: list_setting(
            "T3DD_PREP_MCP_LISTE_TRANSPORTS",
            "stdio,http",
            &["stdio", "http"],
            EmptyList::Refused,
        )?,
        tools: numbers_setting(
            "T3DD_PREP_MCP_LISTE_TOOLS",
            "50,500,2000",
            1,
            EmptyList::Refused,
        )?,
        kinds: list_setting(
            "T3DD_PREP_MCP_LISTE_KINDS",
            "page,cursor,full,call",
            &["page", "cursor", "full", "call"],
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
        temporary: common::temporary_folder(root)?,
        recorded: common::build_environment()?,
    })
}

impl PrepCommandesMcpListe {
    fn params(&self) -> Result<&Params, Stop> {
        self.params
            .as_ref()
            .ok_or_else(|| Stop::Failed("the settings were not read".into()))
    }
}

fn words(p: &Params, scratch: &Path, requests: u64, run: u64, output: &Path) -> Vec<String> {
    let mut words = vec!["run".to_owned()];
    for (name, value) in [
        ("output", output.display().to_string()),
        ("scratch", scratch.display().to_string()),
        ("transports", p.transports.join(",")),
        ("tools", joined(&p.tools)),
        ("kinds", p.kinds.join(",")),
        ("requests", requests.to_string()),
        ("warmup", p.warmup.to_string()),
        ("page-size", p.page_size.to_string()),
        ("seed", p.seed.to_string()),
        ("ttl-ms", p.ttl_ms.to_string()),
        ("arguments-bytes", p.arguments_bytes.to_string()),
        ("run", run.to_string()),
    ] {
        words.push(format!("--{name}"));
        words.push(value);
    }
    words
}

impl Bench for PrepCommandesMcpListe {
    fn name(&self) -> &'static str {
        "prep-commandes-mcp-liste"
    }

    fn default_output(&self) -> &'static str {
        "bench/resultats/P1/prep-commandes-mcp-liste.json"
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/prep-commandes-mcp-liste/Cargo.toml --target-dir target/bench/prep-commandes-mcp-liste --"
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
            "transports": p.transports,
            "tools": p.tools,
            "kinds": p.kinds,
            "requests": p.requests,
            "warmup": p.warmup,
            "page_size": p.page_size,
            "ttl_ms": p.ttl_ms,
            "arguments_bytes": p.arguments_bytes,
            "runs": p.runs,
            "alloc_requests": p.alloc_requests,
            "seed": p.seed,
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
                "rmcp",
                "tokio",
                "hyper",
                "hyper-util",
                "serde",
                "serde_json",
                "http",
                "http-body",
                "http-body-util",
                "bytes",
                "tower-service",
                "stats_alloc",
            ],
        )?;
        self.builds = vec![TIMED.run(context)?, COUNTING.run(context)?];
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        let scratch = Scratch::create(&p.temporary, "mcp-liste")?;
        let timed = common::run_and_merge(
            context,
            "timed",
            &TIMED.program_path(&context.root),
            p.runs,
            &|run, output| {
                let share = common::share_of_run(p.requests, p.runs, run);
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
        let list = list_rule(&series, p);
        let growth = growth_rule(&counted_series, p);
        let plan_b = list["takes_plan_b"] == json!(true) || growth["takes_plan_b"] == json!(true);
        let socket = std::fs::read_to_string(context.root.join(SOCKET_RESULT))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok());
        Ok(json!({
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "builds": self.builds,
            "describe": timed.describe,
            "noise_rule": common::NOISE_RULE,
            "runs": timed.log,
            "counting_runs": counted.log,
            "rules": {
                "list_time": list,
                "allocation_growth": growth,
                "plan_b_pre_serialized_pages": plan_b,
                "call": call_costs(&series, &counted_series, p, socket.as_ref()),
            },
            "series": series,
            "counting_series": counted_series,
            "raw_samples": context.raw.join("timed-merged.json").display().to_string(),
        }))
    }
}

/// `tools/list` of 2 000 tools, by `rmcp`: its server time at the 99th percentile, against 2 ms,
/// for the whole catalogue in one answer (`full`, read by the rule) and through its pages
/// (`cursor`, published).
fn list_rule(series: &[Value], p: &Params) -> Value {
    let mut out = Vec::new();
    let mut over = false;
    for transport in &p.transports {
        for kind in ["full", "cursor", "page"] {
            if !p.kinds.iter().any(|k| k == kind) {
                continue;
            }
            let id = format!("{transport}/rmcp/{RULE_TOOLS}/{kind}");
            let server = metric(series, &id, "server_ns");
            let round_trip = metric(series, &id, "round_trip_ns");
            let witness = metric(
                series,
                &format!("{transport}/bytes/{RULE_TOOLS}/{kind}"),
                "server_ns",
            );
            let p99 = server["p99"].as_f64();
            let read = kind == "full";
            if read {
                over |= p99.is_none_or(|v| v > LIST_P99_NS);
            }
            out.push(json!({
                "series": id,
                "read_by_the_rule": read,
                "server_ns": { "p50": server["p50"], "p99": server["p99"], "max": server["max"] },
                "round_trip_ns": { "p50": round_trip["p50"], "p99": round_trip["p99"], "max": round_trip["max"] },
                "witness_server_ns": { "p50": witness["p50"], "p99": witness["p99"] },
                "over_2_ms_at_p99": p99.map(|v| v > LIST_P99_NS),
            }));
        }
    }
    json!({
        "rule": "pre-serialized pages (plan B) if tools/list of 2 000 tools takes more than 2 ms at the 99th percentile; read here on the server's time of the whole catalogue in one answer (`full`), on every transport; the walk through the pages (`cursor`) and one page are published",
        "series": out,
        "takes_plan_b": over,
    })
}

/// The slope of `y` over `x`, by least squares.
fn slope(points: &[(f64, f64)]) -> Option<f64> {
    let n = points.len() as f64;
    if points.len() < 2 {
        return None;
    }
    let (mx, my) = (
        points.iter().map(|p| p.0).sum::<f64>() / n,
        points.iter().map(|p| p.1).sum::<f64>() / n,
    );
    let sxx: f64 = points.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let sxy: f64 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    (sxx > 0.0).then(|| sxy / sxx)
}

/// How the allocations of `tools/list` grow with the number of tools, `rmcp` against the
/// witness: the slope of the mean allocations per request over the catalogues, by least
/// squares; plan B if `rmcp`'s is more than twice the witness's.
fn growth_rule(counted: &[Value], p: &Params) -> Value {
    let mut out = Vec::new();
    let mut faster = false;
    for transport in &p.transports {
        for kind in ["full", "cursor"] {
            if !p.kinds.iter().any(|k| k == kind) {
                continue;
            }
            let points = |mode: &str| -> Vec<(f64, f64)> {
                p.tools
                    .iter()
                    .filter_map(|&n| {
                        let m = metric(
                            counted,
                            &format!("{transport}/{mode}/{n}/{kind}"),
                            "server_allocations",
                        );
                        m["mean"].as_f64().map(|a| (n as f64, a))
                    })
                    .collect()
            };
            let (ours, witness) = (points("rmcp"), points("bytes"));
            let (s_rmcp, s_witness) = (slope(&ours), slope(&witness));
            let ratio = s_rmcp.zip(s_witness).map(|(a, b)| a / b);
            let grows_faster = match (s_rmcp, s_witness) {
                (Some(a), Some(b)) if b > 0.0 => a > GROWTH_RATIO * b,
                (Some(a), Some(_)) => a > 0.0,
                _ => true,
            };
            if kind == "full" {
                faster |= grows_faster;
            }
            out.push(json!({
                "transport": transport,
                "kind": kind,
                "read_by_the_rule": kind == "full",
                "rmcp_allocations_per_request": ours.iter().map(|(n, a)| json!({ "tools": n, "mean": a })).collect::<Vec<_>>(),
                "witness_allocations_per_request": witness.iter().map(|(n, a)| json!({ "tools": n, "mean": a })).collect::<Vec<_>>(),
                "rmcp_slope_per_tool": s_rmcp,
                "witness_slope_per_tool": s_witness,
                "ratio": ratio.filter(|r| r.is_finite()),
                "grows_more_than_twice_as_fast": grows_faster,
            }));
        }
    }
    json!({
        "rule": "pre-serialized pages (plan B) if the allocations of tools/list grow with the number of tools more than twice as fast as the witness's; slopes by least squares of the mean allocations per request (server, counting build) over the catalogues; a witness slope of zero or less makes any growth of rmcp's read as faster; read on the whole catalogue in one answer (`full`), the walk through the pages published",
        "series": out,
        "takes_plan_b": faster,
    })
}

/// `tools/call` of the echo tool: round trip, server time and allocations, `rmcp` and witness,
/// by transport; beside it, when `prep-commandes-socket` has a result, the round trip of 256
/// bytes over its socket (form C, `tokio` as here; TCP for HTTP, Unix for standard I/O as the
/// closest), without a threshold.
fn call_costs(series: &[Value], counted: &[Value], p: &Params, socket: Option<&Value>) -> Value {
    let socket_series_list = socket.map(|s| {
        s["result"]["series"]
            .as_array()
            .map_or(&[][..], Vec::as_slice)
    });
    let mut out = Vec::new();
    for transport in &p.transports {
        for &n in &p.tools {
            let id = |mode: &str| format!("{transport}/{mode}/{n}/call");
            let (rt, server, witness) = (
                metric(series, &id("rmcp"), "round_trip_ns"),
                metric(series, &id("rmcp"), "server_ns"),
                metric(series, &id("bytes"), "round_trip_ns"),
            );
            let allocations = metric(counted, &id("rmcp"), "server_allocations");
            let socket_series = if transport == "http" {
                "idle/c/tcp/1hop/1c/256"
            } else {
                "idle/c/unix/1hop/1c/256"
            };
            let beside = socket_series_list.map_or_else(
                || json!("not measured: prep-commandes-socket has no result in bench/resultats/P1/"),
                |list| {
                    let m = metric(list, socket_series, "round_trip_ns");
                    json!({ "series": socket_series, "p50": m["p50"], "p99": m["p99"],
                            "over_it_p50": rt["p50"].as_f64().zip(m["p50"].as_f64()).map(|(a, b)| a - b),
                            "over_it_p99": rt["p99"].as_f64().zip(m["p99"].as_f64()).map(|(a, b)| a - b) })
                },
            );
            out.push(json!({
                "transport": transport,
                "tools": n,
                "round_trip_ns": { "p50": rt["p50"], "p99": rt["p99"] },
                "server_ns": { "p50": server["p50"], "p99": server["p99"] },
                "server_allocations_mean": allocations["mean"],
                "witness_round_trip_ns": { "p50": witness["p50"], "p99": witness["p99"] },
                "socket_bench": beside,
            }));
        }
    }
    json!({
        "rule": "published without a threshold: it enters the latency budget of the design",
        "series": out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> Params {
        Params {
            transports: vec!["http".into()],
            tools: vec![50, 500, 2000],
            kinds: vec!["full".into()],
            requests: 1,
            warmup: 0,
            page_size: 100,
            ttl_ms: 0,
            arguments_bytes: 0,
            runs: 1,
            alloc_requests: 1,
            seed: 0,
            temporary: PathBuf::from("/tmp"),
            recorded: Map::new(),
        }
    }

    fn counted(mode: &str, n: u64, mean: f64) -> Value {
        json!({ "id": format!("http/{mode}/{n}/full"),
                "metrics": { "server_allocations": { "mean": mean } } })
    }

    #[test]
    fn slopes_are_least_squares() {
        assert_eq!(slope(&[(0.0, 1.0), (10.0, 21.0)]), Some(2.0));
        assert_eq!(slope(&[(1.0, 1.0)]), None);
    }

    #[test]
    fn growth_past_twice_the_witness_takes_plan_b() {
        let p = params();
        let list = |rmcp: f64| {
            vec![
                counted("rmcp", 50, 50.0 * rmcp),
                counted("rmcp", 500, 500.0 * rmcp),
                counted("rmcp", 2000, 2000.0 * rmcp),
                counted("bytes", 50, 50.0),
                counted("bytes", 500, 500.0),
                counted("bytes", 2000, 2000.0),
            ]
        };
        assert_eq!(growth_rule(&list(2.0), &p)["takes_plan_b"], false);
        assert_eq!(growth_rule(&list(2.1), &p)["takes_plan_b"], true);
        // A flat witness: any growth of rmcp is faster.
        let flat = vec![
            counted("rmcp", 50, 10.0),
            counted("rmcp", 2000, 11.0),
            counted("bytes", 50, 5.0),
            counted("bytes", 2000, 5.0),
        ];
        assert_eq!(growth_rule(&flat, &p)["takes_plan_b"], true);
    }

    #[test]
    fn a_list_over_2_ms_takes_plan_b() {
        let p = params();
        let s = |p99: f64| {
            vec![json!({ "id": "http/rmcp/2000/full",
                         "metrics": { "server_ns": { "p50": 1.0, "p99": p99 } } })]
        };
        assert_eq!(list_rule(&s(2_000_000.0), &p)["takes_plan_b"], false);
        assert_eq!(list_rule(&s(2_000_001.0), &p)["takes_plan_b"], true);
        assert_eq!(list_rule(&[], &p)["takes_plan_b"], true);
    }
}
