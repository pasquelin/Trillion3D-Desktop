//! The command of the preparatory bench `prep-commandes-recherche`: for 50 intentions written in
//! everyday words, does the right command come among the first three results of a lexical
//! search (BM25, and a table of synonyms when one is given), on the catalogue of P1 drawn from
//! the designs and on a synthetic catalogue of 2 000 commands? (README.md of the bench; demand:
//! bench 5 of `docs/plan/P1-bancs-preparatoires/commandes.md`.)
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --manifest-path bench/prep-commandes-recherche/Cargo.toml --target-dir target/bench/prep-commandes-recherche -- [--trial] [--output <file>]
//! ```
//!
//! The machine side is `bench-runner`'s. This command reads the intentions, the summaries and
//! the designs before anything is built; ranks every intention in every catalogue by the
//! reference loop (`ranking/`); builds the measured program (`timed/`) in release at the CPU
//! level of the machine, which times the same searches in the synthetic catalogue and gives the
//! fingerprint of its results, checked against the ranks; and reads the rule. Two parts are
//! written and blocked (DEC-142): those that need a table of synonyms when none is given, and
//! the verdict on the engine's own `command.search`, which does not exist before `commandes-L9`.
//!
//! Settings, besides those of `bench-runner`:
//!
//! | Variable | Default | Meaning |
//! |----------|---------|---------|
//! | `T3DD_PREP_RECHERCHE_INTENTIONS` | `bench/prep-commandes-recherche/data/intentions.tsv` | the intentions, from the root or absolute |
//! | `T3DD_PREP_RECHERCHE_SUMMARIES` | `bench/prep-commandes-recherche/data/summaries.tsv` | the English summaries of the real catalogue |
//! | `T3DD_PREP_RECHERCHE_SYNONYMS` | unset | the table of synonyms; unset or empty, the parts that need it are blocked |
//! | `T3DD_PREP_RECHERCHE_DESIGNS` | the seven designs of P1 | the designs whose command tables make the real catalogue |
//! | `T3DD_PREP_RECHERCHE_SYNTHETIC_COMMANDS` | 2000 | commands of the synthetic catalogue, the real ones included |
//! | `T3DD_PREP_RECHERCHE_SEED` | 20261119 | seed of the synthetic catalogue |
//! | `T3DD_PREP_RECHERCHE_BM25_K1` | 1.2 | parameter `k1` of BM25 |
//! | `T3DD_PREP_RECHERCHE_BM25_B` | 0.75 | parameter `b` of BM25, 0 to 1 |
//! | `T3DD_PREP_RECHERCHE_DEPTH` | 10 | results read per search; past it, a command is absent |
//! | `T3DD_PREP_RECHERCHE_RULE_RANK` | 3 | the rule: the right command within this many first results |
//! | `T3DD_PREP_RECHERCHE_RULE_PERCENT` | 95 | the rule: in at least this share of the intentions, in percent |
//! | `T3DD_PREP_RECHERCHE_REPORTED_RANKS` | `1,3,5` | ranks whose shares are published |
//! | `T3DD_PREP_RECHERCHE_RUNS` | 3 | launches of the measured program |
//! | `T3DD_PREP_RECHERCHE_PASSES` | 600 | timed passes over all the intentions, per series, over all the launches |
//! | `T3DD_PREP_RECHERCHE_WARMUP_PASSES` | 20 | passes before each series of each launch, not timed |
//! | `T3DD_PREP_COMMANDES_CPU` | the machine's | CPU level of the release build (`bench/prep-commandes-common/`) |

mod catalogue;

use bench_runner::{
    Bench, Context, Stop, noise_gap, noise_rule_text_with_the_clock, setting_text, whole_setting,
};
use catalogue::{Command, Intention};
use prep_commandes_common::{
    self as common, Build, EmptyList, Level, list_setting, numbers_setting,
};
use prep_commandes_recherche_ranking::{
    Bm25, Document, Fingerprint, Index, Searcher, Synonyms, fingerprint_of,
};
use serde_json::{Map, Value, json};
use std::path::Path;
use std::process::ExitCode;

const TIMED: Build = Build {
    name: "timed",
    manifest: "bench/prep-commandes-recherche/timed/Cargo.toml",
    folder: "target/bench/prep-commandes-recherche-timed",
    features: "",
    program: "prep-commandes-recherche-timed",
};

const MEASURED_PROGRAMS: &[&str] = &["prep-commandes-recherche-timed"];

const INTENTIONS_SETTING: &str = "T3DD_PREP_RECHERCHE_INTENTIONS";
const DEFAULT_INTENTIONS: &str = "bench/prep-commandes-recherche/data/intentions.tsv";
const SUMMARIES_SETTING: &str = "T3DD_PREP_RECHERCHE_SUMMARIES";
const DEFAULT_SUMMARIES: &str = "bench/prep-commandes-recherche/data/summaries.tsv";
const SYNONYMS_SETTING: &str = "T3DD_PREP_RECHERCHE_SYNONYMS";
const DESIGNS_SETTING: &str = "T3DD_PREP_RECHERCHE_DESIGNS";
/// The seven designs of P1 (`docs/plan/P1-coeur.md`), whose command tables are the real
/// catalogue the demand names.
const DEFAULT_DESIGNS: &str = "docs/design/commandes.md,docs/design/core.md,docs/design/ecs.md,\
     docs/design/frame.md,docs/design/ordonnanceur.md,docs/design/reglages.md,docs/design/scene.md";
/// The size of the synthetic catalogue the demand and the design name (`commandes.md` §3.12.2).
const DEFAULT_SYNTHETIC: u64 = 2000;
const DEFAULT_SEED: u64 = 20_261_119;
/// The usual values of BM25 (Robertson and Zaragoza, « The Probabilistic Relevance Framework:
/// BM25 and Beyond », 2009; the defaults of Lucene), as the demand asks.
const DEFAULT_K1: f64 = 1.2;
const DEFAULT_B: f64 = 0.75;
/// The demand: a command past the tenth result is absent.
const DEFAULT_DEPTH: u64 = 10;
/// The rule of the design (`commandes.md` §3.12.2, §12): the right command among the first
/// three results in at least 95 % of the intentions. A criterion of success fixed by the design,
/// not a threshold between two options (DEC-130): kept as two named settings.
const DEFAULT_RULE_RANK: u64 = 3;
const DEFAULT_RULE_PERCENT: u64 = 95;
/// The demand publishes the first, the first three and the first five, for information.
const DEFAULT_REPORTED: &str = "1,3,5";
const DEFAULT_RUNS: u64 = 3;
const DEFAULT_PASSES: u64 = 600;
const DEFAULT_WARMUP: u64 = 20;
/// The bound of `command.search.synonyms` in the design (`commandes.md` §9.4): at most 4 096
/// couples.
const SYNONYMS_MOST: usize = 4096;

/// The fingerprint of the first set of intentions as frozen (commit of `data/intentions.tsv`):
/// the result says whether a run read it.
const FROZEN_FIRST_SET: &str = "d2e1a40b4aa4c045";

/// Why the parts that need a table of synonyms are blocked when none is given.
const NO_TABLE: &str = "blocked: no table of synonyms is given (T3DD_PREP_RECHERCHE_SYNONYMS). The \
     design wants it written by someone who wrote neither the intentions nor the ranking, after \
     the intentions are frozen (commandes.md, answers to the questions of the bench); none is \
     written yet. Given one, these parts run with no other change";

/// The series the measured program times, the catalogue it searches being the synthetic one with
/// the summaries: without and with the synonyms.
const PLAIN_SERIES: &str = "synthetic/summarised/plain";
const SYNONYMS_SERIES: &str = "synthetic/summarised/synonyms";

/// Which catalogue a table of ranks searches.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Catalogue {
    /// The commands of the designs.
    Real,
    /// The real ones and the synthetic ones, to the size asked.
    Synthetic,
}

/// What describes a real command in a table of ranks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Text {
    /// Its name and the cells of its rows, as the designs write them (in French, the arguments
    /// and the subjects in English).
    AsWritten,
    /// Its name, its English summary, and the cells of its rows.
    Summarised,
}

/// One table of ranks.
struct Table {
    id: &'static str,
    catalogue: Catalogue,
    text: Text,
    synonyms: bool,
}

const TABLES: [Table; 6] = [
    Table {
        id: "real/as_written/plain",
        catalogue: Catalogue::Real,
        text: Text::AsWritten,
        synonyms: false,
    },
    Table {
        id: "real/summarised/plain",
        catalogue: Catalogue::Real,
        text: Text::Summarised,
        synonyms: false,
    },
    Table {
        id: PLAIN_SERIES,
        catalogue: Catalogue::Synthetic,
        text: Text::Summarised,
        synonyms: false,
    },
    Table {
        id: "real/as_written/synonyms",
        catalogue: Catalogue::Real,
        text: Text::AsWritten,
        synonyms: true,
    },
    Table {
        id: "real/summarised/synonyms",
        catalogue: Catalogue::Real,
        text: Text::Summarised,
        synonyms: true,
    },
    Table {
        id: SYNONYMS_SERIES,
        catalogue: Catalogue::Synthetic,
        text: Text::Summarised,
        synonyms: true,
    },
];

struct Params {
    intentions: String,
    summaries: String,
    synonyms: Option<String>,
    designs: Vec<String>,
    synthetic: u64,
    seed: u64,
    bm25: Bm25,
    depth: u64,
    rule_rank: u64,
    rule_percent: u64,
    reported: Vec<u64>,
    runs: u64,
    passes: u64,
    warmup: u64,
}

/// What the bench searches, read once with the settings.
struct Inputs {
    intentions: Vec<Intention>,
    as_written: Vec<Document>,
    summarised: Vec<Document>,
    synthetic: Vec<Document>,
    synonyms: Option<(Synonyms, String)>,
}

#[derive(Default)]
struct PrepCommandesRecherche {
    params: Option<Params>,
    inputs: Option<Inputs>,
    level: Option<Level>,
    builds: Vec<Value>,
    toolchain: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepCommandesRecherche::default())
}

/// A real setting, finite, between `lowest` and `highest`.
fn real_setting(name: &str, default: f64, lowest: f64, highest: f64) -> Result<f64, Stop> {
    let value = match setting_text(name)? {
        None => default,
        Some(text) => text
            .trim()
            .parse::<f64>()
            .map_err(|_| Stop::Usage(format!("{name} must be a number, not '{text}'")))?,
    };
    if !(lowest..=highest).contains(&value) {
        return Err(Stop::Usage(format!(
            "{name} must be between {lowest} and {highest}, not {value}"
        )));
    }
    Ok(value)
}

/// A file setting: its text, or `default`; `None` when it has no default and is unset or empty.
fn file_setting(name: &str, default: Option<&str>) -> Result<Option<String>, Stop> {
    Ok(setting_text(name)?
        .filter(|t| !t.trim().is_empty())
        .or_else(|| default.map(str::to_owned)))
}

fn read_params() -> Result<Params, Stop> {
    let depth = whole_setting("T3DD_PREP_RECHERCHE_DEPTH", DEFAULT_DEPTH, 1)?;
    let rule_rank = whole_setting("T3DD_PREP_RECHERCHE_RULE_RANK", DEFAULT_RULE_RANK, 1)?;
    if rule_rank > depth {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_RECHERCHE_RULE_RANK ({rule_rank}) must not pass T3DD_PREP_RECHERCHE_DEPTH ({depth})"
        )));
    }
    let rule_percent = whole_setting("T3DD_PREP_RECHERCHE_RULE_PERCENT", DEFAULT_RULE_PERCENT, 1)?;
    if rule_percent > 100 {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_RECHERCHE_RULE_PERCENT must be at most 100, not {rule_percent}"
        )));
    }
    let reported = numbers_setting(
        "T3DD_PREP_RECHERCHE_REPORTED_RANKS",
        DEFAULT_REPORTED,
        1,
        EmptyList::Allowed,
    )?;
    if let Some(past) = reported.iter().find(|&&k| k > depth) {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_RECHERCHE_REPORTED_RANKS: {past} passes T3DD_PREP_RECHERCHE_DEPTH ({depth})"
        )));
    }
    let runs = whole_setting("T3DD_PREP_RECHERCHE_RUNS", DEFAULT_RUNS, 1)?;
    let passes = whole_setting("T3DD_PREP_RECHERCHE_PASSES", DEFAULT_PASSES, 1)?;
    if passes < runs {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_RECHERCHE_PASSES ({passes}) must be at least T3DD_PREP_RECHERCHE_RUNS ({runs}): each launch times one pass at least"
        )));
    }
    Ok(Params {
        intentions: file_setting(INTENTIONS_SETTING, Some(DEFAULT_INTENTIONS))?.unwrap_or_default(),
        summaries: file_setting(SUMMARIES_SETTING, Some(DEFAULT_SUMMARIES))?.unwrap_or_default(),
        synonyms: file_setting(SYNONYMS_SETTING, None)?,
        designs: list_setting(DESIGNS_SETTING, DEFAULT_DESIGNS, &[], EmptyList::Refused)?,
        synthetic: whole_setting(
            "T3DD_PREP_RECHERCHE_SYNTHETIC_COMMANDS",
            DEFAULT_SYNTHETIC,
            1,
        )?,
        seed: whole_setting("T3DD_PREP_RECHERCHE_SEED", DEFAULT_SEED, 0)?,
        bm25: Bm25 {
            k1: real_setting("T3DD_PREP_RECHERCHE_BM25_K1", DEFAULT_K1, 0.0, f64::MAX)?,
            b: real_setting("T3DD_PREP_RECHERCHE_BM25_B", DEFAULT_B, 0.0, 1.0)?,
        },
        depth,
        rule_rank,
        rule_percent,
        reported,
        runs,
        passes,
        warmup: whole_setting("T3DD_PREP_RECHERCHE_WARMUP_PASSES", DEFAULT_WARMUP, 0)?,
    })
}

/// The text of a file named from the root of the repository (or absolute), refused with its
/// setting when it cannot be read.
fn read_file(root: &Path, setting: &str, file: &str) -> Result<String, Stop> {
    std::fs::read_to_string(root.join(file))
        .map_err(|e| Stop::Usage(format!("{setting}: {file}: {e}")))
}

/// A file of a setting refused for `why`.
fn refused(setting: &str, file: &str, why: &str) -> Stop {
    Stop::Usage(format!("{setting}: {file}: {why}"))
}

/// Reads what the bench searches, and what the result writes of it: intentions, summaries,
/// synonyms, designs, catalogues. Every right command must be a command of the real catalogue,
/// and every command of it must have its summary.
fn read_inputs(root: &Path, p: &Params) -> Result<(Inputs, Value), Stop> {
    let intentions_text = read_file(root, INTENTIONS_SETTING, &p.intentions)?;
    let intentions = catalogue::read_intentions(&intentions_text)
        .map_err(|e| refused(INTENTIONS_SETTING, &p.intentions, &e))?;
    if intentions.is_empty() {
        return Err(Stop::Usage(format!(
            "{INTENTIONS_SETTING}: {} holds no intention",
            p.intentions
        )));
    }
    let mut real: Vec<Command> = Vec::new();
    let mut designs = Vec::new();
    for design in &p.designs {
        let text = read_file(root, DESIGNS_SETTING, design)?;
        let given = catalogue::add_design(&mut real, design, &text).map_err(Stop::Usage)?;
        designs.push(json!({
            "file": design,
            "fingerprint": fingerprint_of(text.as_bytes()),
            "commands_named": given.len(),
        }));
    }
    for (number, intention) in (1..).zip(&intentions) {
        if let Some(unknown) = intention
            .expected
            .iter()
            .find(|name| !real.iter().any(|c| &c.name == *name))
        {
            return Err(Stop::Usage(format!(
                "{INTENTIONS_SETTING}: intention {number} names {unknown}, which no command table of the designs has"
            )));
        }
    }
    let summaries_text = read_file(root, SUMMARIES_SETTING, &p.summaries)?;
    let summaries = catalogue::read_summaries(&summaries_text)
        .map_err(|e| refused(SUMMARIES_SETTING, &p.summaries, &e))?;
    let mismatch = catalogue::summary_mismatch(&real, &summaries);
    if !mismatch.is_empty() {
        return Err(Stop::Usage(format!(
            "{SUMMARIES_SETTING}: {}: {mismatch}",
            p.summaries
        )));
    }
    let as_written = catalogue::as_written(&real);
    let summarised = catalogue::summarised(&real, &summaries);
    let size = usize::try_from(p.synthetic).unwrap_or(usize::MAX);
    let synthetic = catalogue::synthetic(&summarised, size, p.seed)
        .map_err(|e| Stop::Usage(format!("T3DD_PREP_RECHERCHE_SYNTHETIC_COMMANDS: {e}")))?;
    let (synonyms, synonyms_written) = match &p.synonyms {
        None => (None, json!({ "file": null, "state": NO_TABLE })),
        Some(file) => {
            let text = read_file(root, SYNONYMS_SETTING, file)?;
            let table = Synonyms::parse(&text).map_err(|e| refused(SYNONYMS_SETTING, file, &e))?;
            if table.len() > SYNONYMS_MOST {
                return Err(Stop::Usage(format!(
                    "{SYNONYMS_SETTING}: {file} has {} couples, past the {SYNONYMS_MOST} of the design",
                    table.len()
                )));
            }
            let written = json!({
                "file": file,
                "fingerprint": fingerprint_of(text.as_bytes()),
                "couples": table.len(),
            });
            (Some((table, text)), written)
        }
    };
    let intentions_fingerprint = fingerprint_of(intentions_text.as_bytes());
    let (domains, objects, verbs) = catalogue::grammar_sizes();
    let written = json!({
        "intentions": {
            "file": p.intentions,
            "fingerprint": intentions_fingerprint,
            "count": intentions.len(),
            "frozen_first_set": intentions_fingerprint == FROZEN_FIRST_SET,
        },
        "summaries": {
            "file": p.summaries,
            "fingerprint": fingerprint_of(summaries_text.as_bytes()),
            "count": summaries.len(),
            "most_characters": catalogue::SUMMARY_MOST_CHARS,
        },
        "synonyms": synonyms_written,
        "designs": designs,
        "real_catalogue": {
            "commands": real.len(),
            "fingerprint_as_written": catalogue::catalogue_fingerprint(&as_written),
            "fingerprint_summarised": catalogue::catalogue_fingerprint(&summarised),
        },
        "synthetic_catalogue": {
            "commands": synthetic.len(),
            "seed": p.seed,
            "fingerprint": catalogue::catalogue_fingerprint(&synthetic),
            "grammar": { "domains": domains, "objects": objects, "verbs": verbs },
        },
    });
    Ok((
        Inputs {
            intentions,
            as_written,
            summarised,
            synthetic,
            synonyms,
        },
        written,
    ))
}

impl PrepCommandesRecherche {
    fn ready(&self) -> Result<(&Params, &Inputs), Stop> {
        match (&self.params, &self.inputs) {
            (Some(p), Some(i)) => Ok((p, i)),
            _ => Err(Stop::Failed("the settings were not read".into())),
        }
    }
}

/// Where an intention stands in one table of ranks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Row {
    /// The place of the best placed right command in the order of the results, at any depth;
    /// `None` when no right command shares a word with the query.
    rank: Option<usize>,
    /// Its place if the commands of its score all came after it.
    best: Option<usize>,
    /// Its place if they all came before it.
    worst: Option<usize>,
    /// That right command.
    found: Option<String>,
    /// The names of the first results, to the depth.
    top: Vec<String>,
}

/// The rows of a table: each intention searched in `documents` (the synonyms expanding the query
/// when given), and the fingerprint of all the results, as the measured program computes it.
fn ranks(
    documents: &[Document],
    synonyms: Option<&Synonyms>,
    intentions: &[Intention],
    p: &Params,
) -> Result<(Vec<Row>, String), String> {
    let index = Index::build(documents, p.bm25)?;
    let depth = usize::try_from(p.depth).unwrap_or(usize::MAX);
    let mut searcher = Searcher::new(&index, synonyms, depth);
    let mut fingerprint = Fingerprint::default();
    let mut rows = Vec::with_capacity(intentions.len());
    for intention in intentions {
        let hits = searcher.search(&intention.query);
        fingerprint.hits(&index, hits);
        let top = hits.iter().map(|h| index.name(h.doc).to_owned()).collect();
        let mut row = Row {
            top,
            ..Row::default()
        };
        for name in &intention.expected {
            let Some(doc) = index.doc(name) else {
                return Err(format!("{name} is not in the catalogue searched"));
            };
            let Some(place) = searcher.placement(doc) else {
                continue;
            };
            if row.rank.is_none_or(|r| place.named < r) {
                row.rank = Some(place.named);
                row.found = Some(name.clone());
            }
            row.best = Some(row.best.map_or(place.best, |b| b.min(place.best)));
            row.worst = Some(row.worst.map_or(place.worst, |w| w.min(place.worst)));
        }
        rows.push(row);
    }
    Ok((rows, fingerprint.hex()))
}

/// The rows as the result writes them: each intention, its right commands, its rank and the
/// right command found there (`null` past the depth: absent), its best and worst ranks over the
/// ties, and the first results.
fn rows_written(rows: &[Row], intentions: &[Intention], depth: usize) -> Value {
    let within_depth = |r: Option<usize>| r.filter(|&r| r <= depth);
    json!(
        (1..)
            .zip(rows.iter().zip(intentions))
            .map(|(number, (row, intention))| json!({
                "intention": number,
                "query": intention.query,
                "expected": intention.expected,
                "rank": within_depth(row.rank),
                "best_rank": within_depth(row.best),
                "worst_rank": within_depth(row.worst),
                "found": within_depth(row.rank).and(row.found.as_ref()),
                "top": row.top,
            }))
            .collect::<Vec<_>>()
    )
}

/// The least number of intentions the rule needs among `count`: `percent` of them, rounded up
/// (95 % of 50 is 47.5: 48).
fn required(count: usize, percent: u64) -> usize {
    let percent = usize::try_from(percent).unwrap_or(usize::MAX);
    (count.saturating_mul(percent)).div_ceil(100)
}

/// The rule on one table: the right command within the first `rule_rank` results in at least
/// `rule_percent` of the intentions; read on the order of the results (equal scores by name),
/// and again with every tie held against the right command; with the shares of the reported
/// ranks, and the intentions that miss.
fn rule_of(rows: &[Row], p: &Params) -> Value {
    let within = |k: u64, place: fn(&Row) -> Option<usize>| {
        let k = usize::try_from(k).unwrap_or(usize::MAX);
        rows.iter()
            .filter(|r| place(r).is_some_and(|r| r <= k))
            .count()
    };
    let named = |r: &Row| r.rank;
    let worst = |r: &Row| r.worst;
    let need = required(rows.len(), p.rule_percent);
    let held = within(p.rule_rank, named);
    let held_against = within(p.rule_rank, worst);
    let rank = usize::try_from(p.rule_rank).unwrap_or(usize::MAX);
    let missed: Vec<usize> = (1..)
        .zip(rows)
        .filter(|(_, r)| r.rank.is_none_or(|r| r > rank))
        .map(|(n, _)| n)
        .collect();
    let shares: Vec<Value> = p
        .reported
        .iter()
        .map(|&k| {
            let count = within(k, named);
            json!({ "within": k, "count": count,
                    "percent": 100.0 * count as f64 / rows.len().max(1) as f64 })
        })
        .collect();
    json!({
        "intentions": rows.len(),
        "required": need,
        "within_rule_rank": held,
        "held": held >= need,
        "within_rule_rank_ties_against": held_against,
        "held_ties_against": held_against >= need,
        "missed": missed,
        "shares": shares,
    })
}

/// The rule of table `id`, or why it is blocked.
fn rule_in(tables: &Map<String, Value>, id: &str) -> Value {
    tables
        .get(id)
        .and_then(|t| t.get("rule"))
        .cloned()
        .unwrap_or_else(|| json!(NO_TABLE))
}

/// The reading of a rule over two tables, the real catalogue and the synthetic one: held when it
/// holds on each.
fn on_both(tables: &Map<String, Value>, real: &str, synthetic: &str) -> Value {
    let (r, s) = (rule_in(tables, real), rule_in(tables, synthetic));
    let held = match (r["held"].as_bool(), s["held"].as_bool()) {
        (Some(a), Some(b)) => json!(a && b),
        _ => json!(NO_TABLE),
    };
    json!({ "real": r, "synthetic": s, "held": held })
}

/// The verdict that counts, on the engine's own search: written, blocked (DEC-142).
fn engine_search_part() -> Value {
    json!({
        "state": "blocked: the registry of commands and command.search do not exist yet; they are written by the lots commandes-L1 to commandes-L9 of docs/design/commandes.md, after its gate (DEC-142: the part is written and blocked, not left out)",
        "unblocked_by": "commandes-L9",
        "what_it_reads": "the same intentions, their fingerprint checked; each searched by the engine's command.search {query, limit: the depth} on a host of P1, over the real registry (its catalogue read by command.get_catalog, its fingerprint written) and over a test registry that declares, beside the real commands, the synthetic ones of the same seed; the ranks read as here, the same rule on each catalogue",
        "counts_for_the_rule": true,
    })
}

/// The cost of the synonyms in a search of the synthetic catalogue, by the noise rule (the
/// medians of the two series, the step of the clock given): for information.
fn synonyms_cost(series: &[Value], step: Option<f64>) -> Value {
    let metric = |id: &str| common::metric(series, id, "search_ns");
    let (plain, expanded) = (metric(PLAIN_SERIES), metric(SYNONYMS_SERIES));
    let read = |m: &Value| Some((m["p50"].as_f64()?, m["iqr"].as_f64()?));
    let verdict = match (read(plain), read(expanded)) {
        (Some(a), Some(b)) => json!(
            noise_gap(a, b, step).words("without the synonyms faster", "with the synonyms faster")
        ),
        _ => json!(NO_TABLE),
    };
    json!({
        "rule": format!("{}; for information: no choice rests on it", noise_rule_text_with_the_clock()),
        "clock_step_ns": step,
        "verdict": verdict,
    })
}

/// The statistics of a timed series as the result writes them.
fn timing_written(series: &Value) -> Value {
    let m = &series["metrics"]["search_ns"];
    json!({
        "id": series["id"],
        "documents": series["info"]["documents"],
        "searches": m["count"],
        "search_ns": { "p50": m["p50"], "q1": m["q1"], "q3": m["q3"], "iqr": m["iqr"],
                       "p99": m["p99"], "p999": m["p999"], "max": m["max"], "mean": m["mean"] },
    })
}

impl Bench for PrepCommandesRecherche {
    fn name(&self) -> &'static str {
        "prep-commandes-recherche"
    }

    fn default_output(&self) -> &'static str {
        "bench/resultats/P1/prep-commandes-recherche.json"
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/prep-commandes-recherche/Cargo.toml --target-dir target/bench/prep-commandes-recherche --"
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        MEASURED_PROGRAMS
    }

    fn settings(&mut self, root: &Path, _trial: bool) -> Result<Value, Stop> {
        let p = read_params()?;
        let (inputs, read) = read_inputs(root, &p)?;
        let level = Level::read(root)?;
        let written = json!({
            "inputs": read,
            "bm25": { "k1": p.bm25.k1, "b": p.bm25.b },
            "depth": p.depth,
            "rule_rank": p.rule_rank,
            "rule_percent": p.rule_percent,
            "reported_ranks": p.reported,
            "runs": p.runs,
            "passes": p.passes,
            "warmup_passes": p.warmup,
            "build_environment": common::build_environment()?,
            "cpu_level": level.written(),
        });
        self.params = Some(p);
        self.inputs = Some(inputs);
        self.level = Some(level);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        self.toolchain = common::toolchain(&context.root)?;
        let level = self
            .level
            .as_ref()
            .ok_or_else(|| Stop::Failed("the settings were not read".into()))?;
        self.builds = vec![TIMED.run(context, level)?];
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let (p, inputs) = self.ready()?;
        let depth = usize::try_from(p.depth).unwrap_or(usize::MAX);
        let mut tables = Map::new();
        let mut fingerprints = Map::new();
        for table in &TABLES {
            let synonyms = match (table.synonyms, &inputs.synonyms) {
                (false, _) => None,
                (true, Some((given, _))) => Some(given),
                (true, None) => {
                    tables.insert(table.id.into(), json!({ "state": NO_TABLE }));
                    continue;
                }
            };
            let documents = match (table.catalogue, table.text) {
                (Catalogue::Synthetic, _) => &inputs.synthetic,
                (Catalogue::Real, Text::Summarised) => &inputs.summarised,
                (Catalogue::Real, Text::AsWritten) => &inputs.as_written,
            };
            let (rows, fingerprint) =
                ranks(documents, synonyms, &inputs.intentions, p).map_err(Stop::Failed)?;
            fingerprints.insert(table.id.into(), json!(fingerprint));
            tables.insert(
                table.id.into(),
                json!({
                    "catalogue": format!("{:?}", table.catalogue).to_lowercase(),
                    "documents": documents.len(),
                    "text": if table.text == Text::AsWritten { "as written" } else { "summarised" },
                    "synonyms": table.synonyms,
                    "results_fingerprint": fingerprint,
                    "rule": rule_of(&rows, p),
                    "rows": rows_written(&rows, &inputs.intentions, depth),
                }),
            );
        }
        let mut series = vec![json!({ "id": PLAIN_SERIES, "synonyms": false })];
        if inputs.synonyms.is_some() {
            series.push(json!({ "id": SYNONYMS_SERIES, "synonyms": true }));
        }
        let workload = json!({
            "bm25": { "k1": p.bm25.k1, "b": p.bm25.b },
            "depth": p.depth,
            "queries": inputs.intentions.iter().map(|i| &i.query).collect::<Vec<_>>(),
            "catalogue": inputs.synthetic.iter().map(|d| [&d.name, &d.text]).collect::<Vec<_>>(),
            "synonyms": inputs.synonyms.as_ref().map(|(_, text)| text),
            "series": series,
        });
        let workload_file = context.raw.join("workload.json");
        std::fs::write(&workload_file, workload.to_string())
            .map_err(|e| Stop::Failed(format!("{}: {e}", workload_file.display())))?;
        let timed = common::run_and_merge(
            context,
            "timed",
            &TIMED.program_path(&context.root),
            p.runs,
            &|run, output| {
                let share = common::share_of_run(p.passes, p.runs, run);
                [
                    "run",
                    "--workload",
                    &workload_file.display().to_string(),
                    "--output",
                    &output.display().to_string(),
                    "--passes",
                    &share.to_string(),
                    "--warmup",
                    &p.warmup.to_string(),
                    "--run",
                    &run.to_string(),
                ]
                .map(str::to_owned)
                .to_vec()
            },
        )?;
        let timed_series = timed.summarised();
        let timed_ids: Vec<&str> = timed_series
            .iter()
            .filter_map(|s| s["id"].as_str())
            .collect();
        let asked_ids: Vec<&str> = series.iter().filter_map(|s| s["id"].as_str()).collect();
        if timed_ids.len() != asked_ids.len() || asked_ids.iter().any(|id| !timed_ids.contains(id))
        {
            return Err(Stop::Failed(format!(
                "the measured program timed the series {timed_ids:?}, not those asked, {asked_ids:?}"
            )));
        }
        for s in &timed_series {
            let id = s["id"].as_str().unwrap_or_default();
            let ranked = fingerprints.get(id).unwrap_or(&Value::Null);
            if s.get("info_by_run").is_some() || &s["info"]["results_fingerprint"] != ranked {
                return Err(Stop::Failed(format!(
                    "the measured program's search {id} does not give the results ranked here ({} against {ranked}): the search timed is not the search ranked",
                    s["info"]["results_fingerprint"]
                )));
            }
        }
        let step = timed.describe["clock_resolution_ns"].as_f64();
        let pre_gate = json!({
            "question": "before the code: can BM25, and a table of synonyms, hold the rule of the design on the catalogue drawn from the designs and on the synthetic one?",
            "bm25_alone": on_both(&tables, "real/summarised/plain", PLAIN_SERIES),
            "bm25_with_synonyms": on_both(&tables, "real/summarised/synonyms", SYNONYMS_SERIES),
            "as_written_real_only": {
                "plain": rule_in(&tables, "real/as_written/plain"),
                "synonyms": rule_in(&tables, "real/as_written/synonyms"),
            },
        });
        Ok(json!({
            "toolchain": self.toolchain,
            "builds": self.builds,
            "describe": timed.describe,
            "ranking": {
                "formula": "BM25: sum over the distinct words t of the query of idf(t) * tf * (k1 + 1) / (tf + k1 * (1 - b + b * len / avglen)), idf(t) = ln(1 + (N - n + 0.5) / (n + 0.5)); words: runs of letters and digits, lowercased, no stemming, none left out; a command's words: its name's and its text's; order: the higher score, then the name; synonyms: the words of a couple's right side join the query when those of its left side follow one another in it",
                "k1": p.bm25.k1,
                "b": p.bm25.b,
                "depth": p.depth,
            },
            "rule": format!(
                "the right command among the first {} results in at least {} % of the intentions ({} of {}), on each of the two catalogues, the real one and the synthetic one; otherwise the ranking is amended, never the search mode (commandes.md §3.12.2, §12)",
                p.rule_rank,
                p.rule_percent,
                required(inputs.intentions.len(), p.rule_percent),
                inputs.intentions.len()
            ),
            "pre_gate": pre_gate,
            "verdict_on_command_search": engine_search_part(),
            "tables": tables,
            "timing": {
                "note": "for information: the time of one search of an intention, the query's words read, expanded, scored and the first results ordered",
                "series": timed_series.iter().map(timing_written).collect::<Vec<_>>(),
                "synonyms_cost": synonyms_cost(&timed_series, step),
            },
            "runs": timed.log,
            "raw_samples": context.raw.join("timed-merged.json").display().to_string(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> Params {
        Params {
            intentions: DEFAULT_INTENTIONS.into(),
            summaries: DEFAULT_SUMMARIES.into(),
            synonyms: None,
            designs: DEFAULT_DESIGNS.split(',').map(str::to_owned).collect(),
            synthetic: DEFAULT_SYNTHETIC,
            seed: DEFAULT_SEED,
            bm25: Bm25 {
                k1: DEFAULT_K1,
                b: DEFAULT_B,
            },
            depth: DEFAULT_DEPTH,
            rule_rank: DEFAULT_RULE_RANK,
            rule_percent: DEFAULT_RULE_PERCENT,
            reported: vec![1, 3, 5],
            runs: 1,
            passes: 1,
            warmup: 0,
        }
    }

    fn root() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
    }

    #[test]
    fn the_rule_needs_48_of_50() {
        assert_eq!(required(50, 95), 48);
        assert_eq!(required(40, 95), 38);
        assert_eq!(required(50, 100), 50);
        assert_eq!(required(0, 95), 0);
    }

    #[test]
    fn the_first_set_is_frozen() {
        let text = std::fs::read_to_string(root().join(DEFAULT_INTENTIONS));
        assert!(text.is_ok());
        let text = text.unwrap_or_default();
        assert_eq!(fingerprint_of(text.as_bytes()), FROZEN_FIRST_SET);
        assert_eq!(catalogue::read_intentions(&text).map(|i| i.len()), Ok(50));
    }

    /// The inputs of the repository read as a run reads them: the designs give a catalogue, every
    /// right command is in it, every command has its summary, the synthetic one holds it.
    #[test]
    fn the_inputs_of_the_repository_are_read() {
        let read = read_inputs(root(), &params());
        let Ok((inputs, written)) = read else {
            let message = read.err().map(|e| match e {
                Stop::Usage(m) | Stop::Refused(m) | Stop::Load(m) | Stop::Failed(m) => m,
            });
            panic!("{message:?}");
        };
        assert_eq!(inputs.intentions.len(), 50);
        assert_eq!(inputs.synthetic.len(), 2000);
        assert_eq!(inputs.as_written.len(), inputs.summarised.len());
        assert!(written["intentions"]["frozen_first_set"].as_bool() == Some(true));
        assert!(inputs.synonyms.is_none());
        // The grammar's domains are none of the real catalogue's.
        let domain = |d: &Document| d.name.split('.').next().map(str::to_owned);
        let real: Vec<_> = inputs.summarised.iter().filter_map(domain).collect();
        let drawn = &inputs.synthetic[inputs.summarised.len()..];
        assert!(drawn.iter().filter_map(domain).all(|d| !real.contains(&d)));
    }

    fn row(rank: Option<usize>, worst: Option<usize>) -> Row {
        Row {
            rank,
            best: rank,
            worst,
            ..Row::default()
        }
    }

    #[test]
    fn the_rule_counts_the_ranks_and_the_ties() {
        let p = params();
        let mut rows = vec![row(Some(1), Some(1)); 47];
        rows.push(row(Some(3), Some(4)));
        rows.push(row(None, None));
        rows.push(row(Some(7), Some(7)));
        let rule = rule_of(&rows, &p);
        assert_eq!(rule["required"], 48);
        assert_eq!(rule["within_rule_rank"], 48);
        assert_eq!(rule["held"], true);
        assert_eq!(rule["within_rule_rank_ties_against"], 47);
        assert_eq!(rule["held_ties_against"], false);
        assert_eq!(rule["missed"], json!([49, 50]));
        assert_eq!(rule["shares"][0]["count"], 47);
        assert_eq!(rule["shares"][2]["count"], 48);
    }

    #[test]
    fn ranks_read_the_best_placed_right_command() {
        let docs = [
            Document {
                name: "a.open".into(),
                text: "open a door".into(),
            },
            Document {
                name: "b.close".into(),
                text: "close a door".into(),
            },
        ];
        let intentions = [Intention {
            query: "close the door".into(),
            expected: vec!["a.open".into(), "b.close".into()],
        }];
        let read = ranks(&docs, None, &intentions, &params());
        assert!(read.is_ok());
        let (rows, _) = read.unwrap_or_default();
        assert_eq!(rows[0].rank, Some(1));
        assert_eq!(rows[0].found.as_deref(), Some("b.close"));
        assert_eq!(rows[0].top, ["b.close", "a.open"]);
        let missing = [Intention {
            query: "x".into(),
            expected: vec!["c.none".into()],
        }];
        assert!(ranks(&docs, None, &missing, &params()).is_err());
    }

    #[test]
    fn a_missing_table_blocks_its_reading() {
        let mut tables = Map::new();
        tables.insert("r".into(), json!({ "rule": { "held": true } }));
        assert_eq!(on_both(&tables, "r", "s")["held"], NO_TABLE);
        tables.insert("s".into(), json!({ "rule": { "held": false } }));
        assert_eq!(on_both(&tables, "r", "s")["held"], false);
        assert_eq!(synonyms_cost(&[], Some(41.0))["verdict"], NO_TABLE);
    }

    #[test]
    fn the_cost_of_the_synonyms_is_read_by_the_noise_rule() {
        let series = |id: &str, p50: f64| json!({ "id": id, "metrics": { "search_ns": { "p50": p50, "iqr": 100.0 } } });
        let both = [
            series(PLAIN_SERIES, 5000.0),
            series(SYNONYMS_SERIES, 6000.0),
        ];
        assert_eq!(
            synonyms_cost(&both, Some(41.0))["verdict"],
            "without the synonyms faster"
        );
        let close = [
            series(PLAIN_SERIES, 5000.0),
            series(SYNONYMS_SERIES, 5100.0),
        ];
        assert_eq!(synonyms_cost(&close, Some(41.0))["verdict"], "in the noise");
    }

    #[test]
    fn the_series_are_those_of_the_measured_program_tables() {
        assert!(TABLES.iter().any(|t| t.id == PLAIN_SERIES && !t.synonyms));
        assert!(TABLES.iter().any(|t| t.id == SYNONYMS_SERIES && t.synonyms));
    }
}
