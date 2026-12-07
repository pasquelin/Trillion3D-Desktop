//! The measured program of `prep-commandes-recherche`. Its modes:
//!
//! - `describe`: what the build is (level, debug assertions, allocations counted), as JSON;
//! - `run --workload <file> --output <file> --passes <n> --warmup <n> --run <k>`: for each series
//!   of the workload (the catalogue searched without or with the synonyms), first one pass over
//!   all the queries, not timed, whose results give the series its fingerprint, which the command
//!   compares with its own ranks (it also grows the searcher's buffers to the largest query, so
//!   that no timed search grows them, whatever the warm-up); then `warmup` passes, not timed;
//!   then `passes` passes, each search timed alone. The series go in the order of the workload on
//!   an even run, in the other order on an odd one, so that a drift of the machine falls on both.
//!
//! The workload, written by the bench's command: `bm25` (`k1`, `b`), `depth`, `queries`,
//! `catalogue` (pairs of a name and a text), `synonyms` (the text of the table, or `null`),
//! `series` (`id`, `synonyms`).

use bench_runner::whole_nanos;
use prep_commandes_probe::{Args, Series, describe};
use prep_commandes_recherche_ranking::{Bm25, Document, Fingerprint, Index, Searcher, Synonyms};
use serde_json::{Value, json};
use std::hint::black_box;
use std::process::ExitCode;
use std::time::Instant;

fn main() -> ExitCode {
    match run_mode() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("prep-commandes-recherche-timed: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run_mode() -> Result<(), String> {
    let args = Args::parse(std::env::args().skip(1))?;
    match args.mode() {
        "describe" => {
            println!("{}", describe());
            Ok(())
        }
        "run" => run(&args),
        other => Err(format!("unknown mode '{other}'")),
    }
}

/// One series of the workload.
struct Plan {
    id: String,
    synonyms: bool,
}

/// What the workload asks, read.
struct Workload {
    bm25: Bm25,
    depth: usize,
    queries: Vec<String>,
    catalogue: Vec<Document>,
    synonyms: Option<Synonyms>,
    series: Vec<Plan>,
}

fn text_of(value: &Value, what: &str) -> Result<String, String> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("the workload's {what} is not a text"))
}

fn list_of<'a>(value: &'a Value, what: &str) -> Result<&'a [Value], String> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("the workload's {what} is not a list"))
}

fn read_workload(text: &str) -> Result<Workload, String> {
    let w: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let number = |v: &Value, what: &str| {
        v.as_f64()
            .ok_or_else(|| format!("the workload's {what} is not a number"))
    };
    let queries = list_of(&w["queries"], "queries")?
        .iter()
        .map(|q| text_of(q, "query"))
        .collect::<Result<_, _>>()?;
    let catalogue = list_of(&w["catalogue"], "catalogue")?
        .iter()
        .map(|pair| {
            Ok(Document {
                name: text_of(&pair[0], "command's name")?,
                text: text_of(&pair[1], "command's text")?,
            })
        })
        .collect::<Result<_, String>>()?;
    let synonyms = match &w["synonyms"] {
        Value::Null => None,
        table => Some(Synonyms::parse(&text_of(table, "synonyms")?)?),
    };
    let series = list_of(&w["series"], "series")?
        .iter()
        .map(|s| {
            Ok(Plan {
                id: text_of(&s["id"], "series id")?,
                synonyms: s["synonyms"]
                    .as_bool()
                    .ok_or("a series does not say whether it expands")?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    if series.iter().any(|s| s.synonyms) && synonyms.is_none() {
        return Err("a series expands by synonyms, and the workload has none".to_owned());
    }
    Ok(Workload {
        bm25: Bm25 {
            k1: number(&w["bm25"]["k1"], "k1")?,
            b: number(&w["bm25"]["b"], "b")?,
        },
        depth: w["depth"]
            .as_u64()
            .and_then(|d| usize::try_from(d).ok())
            .ok_or("the workload's depth is not a whole number")?,
        queries,
        catalogue,
        synonyms,
        series,
    })
}

fn run(args: &Args) -> Result<(), String> {
    let workload_file = args.text("workload")?;
    let text =
        std::fs::read_to_string(workload_file).map_err(|e| format!("{workload_file}: {e}"))?;
    let workload = read_workload(&text)?;
    let passes: u64 = args.number("passes")?;
    let warmup: u64 = args.number("warmup")?;
    let run: u64 = args.number("run")?;
    let index = Index::build(&workload.catalogue, workload.bm25)?;
    let mut order: Vec<&Plan> = workload.series.iter().collect();
    if run % 2 == 1 {
        order.reverse();
    }
    let mut series: Vec<Value> = order
        .into_iter()
        .map(|plan| time_series(&workload, &index, plan, (passes, warmup)))
        .collect();
    series.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    bench_runner::write_json(
        std::path::Path::new(args.text("output")?),
        &json!({ "describe": describe(), "series": series }),
    )
}

/// One series: the fingerprint of the results (a pass that also grows the buffers), the warm-up,
/// then the timed passes.
fn time_series(
    workload: &Workload,
    index: &Index,
    plan: &Plan,
    (passes, warmup): (u64, u64),
) -> Value {
    let synonyms = workload.synonyms.as_ref().filter(|_| plan.synonyms);
    let mut searcher = Searcher::new(index, synonyms, workload.depth);
    let mut fingerprint = Fingerprint::default();
    for query in &workload.queries {
        let hits = searcher.search(query);
        fingerprint.hits(index, hits);
    }
    for _ in 0..warmup {
        for query in &workload.queries {
            black_box(searcher.search(black_box(query)));
        }
    }
    let searches = usize::try_from(passes)
        .unwrap_or(0)
        .saturating_mul(workload.queries.len());
    let mut samples = Vec::with_capacity(searches);
    for _ in 0..passes {
        for query in &workload.queries {
            let started = Instant::now();
            black_box(searcher.search(black_box(query)));
            samples.push(whole_nanos(started.elapsed()));
        }
    }
    Series::new(plan.id.clone())
        .info("documents", json!(index.len()))
        .info("queries", json!(workload.queries.len()))
        .info("synonyms", json!(plan.synonyms))
        .info("results_fingerprint", json!(fingerprint.hex()))
        .samples("search_ns", &samples)
        .to_json()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_workload_is_read_and_timed() {
        let text = json!({
            "bm25": { "k1": 1.2, "b": 0.75 },
            "depth": 3,
            "queries": ["open the door", "close it"],
            "catalogue": [["a.open", "open a door"], ["b.close", "close a door"]],
            "synonyms": "shut\tclose\n",
            "series": [{ "id": "p", "synonyms": false }, { "id": "s", "synonyms": true }],
        })
        .to_string();
        let workload = read_workload(&text);
        assert!(workload.is_ok());
        let Ok(workload) = workload else { return };
        assert_eq!(workload.catalogue.len(), 2);
        let index = Index::build(&workload.catalogue, workload.bm25);
        assert!(index.is_ok());
        let Ok(index) = index else { return };
        let series = time_series(&workload, &index, &workload.series[1], (2, 1));
        assert_eq!(
            series["samples"]["search_ns"].as_array().map(Vec::len),
            Some(4)
        );
        assert_eq!(series["info"]["documents"], 2);
        assert!(series["info"]["results_fingerprint"].is_string());
        let lacking = text.replace("\"shut\\tclose\\n\"", "null");
        assert!(read_workload(&lacking).is_err());
    }
}
