//! The command of the preparatory bench `prep-commandes-recherche`: for 50 intentions written in
//! everyday words, does the right command come among the first three results of a lexical
//! search (BM25, and a table of synonyms when one is given), on the catalogue of P1 drawn from
//! the designs and on a synthetic catalogue of 2 000 commands? (README.md of the bench; demand:
//! bench 5 of `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`.)
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --locked --manifest-path bench/prep-commandes-recherche/Cargo.toml --target-dir target/bench/prep-commandes-recherche -- [--trial] [--output <file>]
//! ```
//!
//! The machine side is `bench-runner`'s. This command, before anything is built, reads the
//! intentions, the summaries and the designs and ranks every intention in every catalogue by the
//! reference loop (`ranking/`); then builds the measured program (`timed/`) in release at the CPU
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
//! | `T3DD_PREP_RECHERCHE_DESIGNS` | the seven designs of P1 | the folders of the parts of the designs whose command tables make the real catalogue: in each, the one part whose name ends with `-surface-de-commande.md` |
//! | `T3DD_PREP_RECHERCHE_SYNTHETIC_COMMANDS` | 2000 | commands of the synthetic catalogue, the real ones included |
//! | `T3DD_PREP_RECHERCHE_SEED` | 20261119 | seed of the synthetic catalogue |
//! | `T3DD_PREP_RECHERCHE_BM25_K1` | 1.2 | parameter `k1` of BM25 |
//! | `T3DD_PREP_RECHERCHE_BM25_B` | 0.75 | parameter `b` of BM25, 0 to 1 |
//! | `T3DD_PREP_RECHERCHE_DEPTH` | 10 | results read per search; past it, a command is absent |
//! | `T3DD_PREP_RECHERCHE_RULE_RANK` | 3 | the rule: the right command within this many first results |
//! | `T3DD_PREP_RECHERCHE_RULE_PERCENT` | 95 | the rule: in at least this share of the intentions, in percent |
//! | `T3DD_PREP_RECHERCHE_REPORTED_RANKS` | `1,3,5` | ranks whose shares are published |
//! | `T3DD_PREP_RECHERCHE_RUNS` | 3; 1 in a trial | launches of the measured program |
//! | `T3DD_PREP_RECHERCHE_PASSES` | 600; 1 in a trial | timed passes over all the intentions, per series, over all the launches |
//! | `T3DD_PREP_RECHERCHE_WARMUP_PASSES` | 20 | passes before each series of each launch, not timed |
//! | `T3DD_PREP_COMMANDES_CPU` | the machine's | CPU level of the release build (`bench/prep-commandes-common/`) |
//!
//! A measure with the defaults writes `bench/resultats/P1/prep-commandes-recherche.json`; any
//! other set of intentions, of summaries or of designs, a table of synonyms, or a setting off its
//! default among those that change what is ranked or timed adds its part to that name
//! ([`variant_parts`]), so that a variant never takes the published name.

mod catalogue;
// The names both sides write, one file for both.
#[path = "../timed/src/fields.rs"]
mod fields;

use bench_runner::{
    Bench, Context, Stop, VariantOutput, bounded_real_setting, noise_gap,
    noise_rule_text_with_the_clock, setting_text, whole_setting,
};
use catalogue::{Command, Intention};
use prep_commandes_common::{
    self as common, Build, EmptyList, Level, list_setting, numbers_setting,
};
use prep_commandes_recherche_ranking::{
    Bm25, Document, Fingerprint, Index, Searcher, Synonyms, fingerprint_of,
};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const TIMED: Build = prep_commandes_common::timed_build!("timed", "");

const INTENTIONS_SETTING: &str = "T3DD_PREP_RECHERCHE_INTENTIONS";
const DEFAULT_INTENTIONS: &str = bench_runner::timed_folder!("data/intentions.tsv");
const SUMMARIES_SETTING: &str = "T3DD_PREP_RECHERCHE_SUMMARIES";
const DEFAULT_SUMMARIES: &str = bench_runner::timed_folder!("data/summaries.tsv");
/// The name of the setting of the table of synonyms, as a literal: [`SYNONYMS_SETTING`] and
/// [`NO_TABLE`], made at compile time (`concat!`), both take it.
macro_rules! synonyms_setting {
    () => {
        "T3DD_PREP_RECHERCHE_SYNONYMS"
    };
}
const SYNONYMS_SETTING: &str = synonyms_setting!();
const DESIGNS_SETTING: &str = "T3DD_PREP_RECHERCHE_DESIGNS";
/// The seven designs of P1 (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/001-chantier-coeur.md`), whose command tables are the real
/// catalogue the demand names: the folder of each design's parts, in which the part of its §9
/// holds its one command table ([`COMMAND_SURFACE_SUFFIX`]).
const DEFAULT_DESIGNS: &str = "docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage,\
     docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/014-,\
     docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants,\
     docs/specs/P1-coeur-du-moteur/002-boucle-d-image,\
     docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches,\
     docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/171-,\
     docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde";
/// Fixed (format): how the name of the part of a design that holds its command table ends, the
/// part of its §9, « Surface de commande »: one part of each folder named, and one only.
const COMMAND_SURFACE_SUFFIX: &str = "-surface-de-commande.md";
/// The size of the synthetic catalogue the demand and the design name (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` §3.12.2).
const DEFAULT_SYNTHETIC: u64 = 2000;
const DEFAULT_SEED: u64 = 20_261_119;
/// The usual values of BM25 (Robertson and Zaragoza, « The Probabilistic Relevance Framework:
/// BM25 and Beyond », 2009; the defaults of Lucene), as the demand asks.
const DEFAULT_K1: f64 = 1.2;
const DEFAULT_B: f64 = 0.75;
/// The demand: a command past the tenth result is absent.
const DEFAULT_DEPTH: u64 = 10;
/// The rule of the design (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` §3.12.2, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §12): the right command among the first
/// three results in at least 95 % of the intentions. A criterion of success fixed by the design,
/// not a threshold between two options (DEC-130): kept as two named settings.
const DEFAULT_RULE_RANK: u64 = 3;
const DEFAULT_RULE_PERCENT: u64 = 95;
/// The demand publishes the first, the first three and the first five, for information.
const DEFAULT_REPORTED: &str = "1,3,5";
const DEFAULT_RUNS: u64 = 3;
const DEFAULT_PASSES: u64 = 600;
/// A trial proves that the bench runs: one launch, one timed pass, unless set otherwise.
const TRIAL_RUNS: u64 = 1;
const TRIAL_PASSES: u64 = 1;
const DEFAULT_WARMUP: u64 = 20;
/// The bound of `command.search.synonyms` in the design (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.4): at most 4 096
/// couples.
const SYNONYMS_MOST: usize = 4096;

/// The fingerprint of the first set of intentions as frozen (commit of `data/intentions.tsv`):
/// the result says whether a run read it.
const FROZEN_FIRST_SET: &str = "d2e1a40b4aa4c045";

/// The reserve on the summaries, written with them in the result and recalled by the reading
/// before the gate.
const SUMMARIES_RESERVE: &str = "these English summaries stand in for the real ones of the \
     registry, which do not exist before its code; they were written by the author of the \
     intentions, knowing them, and may take up their words; ranking them is a departure from the \
     demand, which ranks the names and the texts as the designs write them (the table \
     real/as_written)";

/// Why the parts that need a table of synonyms are blocked when none is given.
const NO_TABLE: &str = concat!(
    "blocked: no table of synonyms is given (",
    synonyms_setting!(),
    "). The \
     design wants it written by someone who wrote neither the intentions nor the ranking, after \
     the intentions are frozen (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/017-commandes-plan-de-tests-et-de-mesures.md, answers to the questions of the bench); none is \
     written yet. Given one, these parts run with no other change"
);

/// The result file: the published name with the defaults, a variant's otherwise.
static OUTPUT: VariantOutput = VariantOutput::new(bench_runner::result_file!("P1"));

/// The series the measured program times, the catalogue it searches being the synthetic one with
/// the summaries: without and with the synonyms.
const PLAIN_SERIES: &str = "synthetic/summarised/plain";
const SYNONYMS_SERIES: &str = "synthetic/summarised/synonyms";

/// The three catalogues a table of ranks searches: the start of its tables' names, the catalogue,
/// and what describes a real command there (its name and the cells of its rows as written, in
/// French with the arguments and subjects in English; or its English summary alone, as the
/// registry will hold it).
const CATALOGUES: [(&str, &str, &str); 3] = [
    ("real/as_written", "real", "as written"),
    ("real/summarised", "real", "summarised"),
    ("synthetic/summarised", "synthetic", "summarised"),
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
    /// The CPU level given by `T3DD_PREP_COMMANDES_CPU`, as `Level::read` reads it; `None` for
    /// the machine's.
    cpu: Option<String>,
    trial: bool,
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
    /// The tables of ranks, computed with the settings, before the build.
    tables: Map<String, Value>,
    level: Option<Level>,
    builds: Vec<Value>,
    toolchain: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepCommandesRecherche::default())
}

/// A file setting: its text without the spaces around it, `None` when it is unset or empty.
fn file_setting(name: &str) -> Result<Option<String>, Stop> {
    Ok(setting_text(name)?
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty()))
}

/// The defaults of the launches and the timed passes: those of a measure, or of a trial.
fn runs_and_passes(trial: bool) -> (u64, u64) {
    if trial {
        (TRIAL_RUNS, TRIAL_PASSES)
    } else {
        (DEFAULT_RUNS, DEFAULT_PASSES)
    }
}

// The variables of the settings named more than once: each written here once.
/// The variable of the setting `depth`.
const DEPTH_VAR: &str = "T3DD_PREP_RECHERCHE_DEPTH";
/// The variable of the setting `passes`.
const PASSES_VAR: &str = "T3DD_PREP_RECHERCHE_PASSES";
/// The variable of the setting `reported_ranks`.
const REPORTED_RANKS_VAR: &str = "T3DD_PREP_RECHERCHE_REPORTED_RANKS";
/// The variable of the setting `rule_percent`.
const RULE_PERCENT_VAR: &str = "T3DD_PREP_RECHERCHE_RULE_PERCENT";
/// The variable of the setting `rule_rank`.
const RULE_RANK_VAR: &str = "T3DD_PREP_RECHERCHE_RULE_RANK";
/// The variable of the setting `runs`.
const RUNS_VAR: &str = "T3DD_PREP_RECHERCHE_RUNS";
/// The variable of the setting `synthetic_commands`.
const SYNTHETIC_COMMANDS_VAR: &str = "T3DD_PREP_RECHERCHE_SYNTHETIC_COMMANDS";

fn read_params(trial: bool) -> Result<Params, Stop> {
    let depth = whole_setting(DEPTH_VAR, DEFAULT_DEPTH, 1)?;
    let rule_rank = whole_setting(RULE_RANK_VAR, DEFAULT_RULE_RANK, 1)?;
    if rule_rank > depth {
        return Err(Stop::Usage(format!(
            "{RULE_RANK_VAR} ({rule_rank}) must not pass {DEPTH_VAR} ({depth})"
        )));
    }
    let rule_percent = whole_setting(RULE_PERCENT_VAR, DEFAULT_RULE_PERCENT, 1)?;
    if rule_percent > 100 {
        return Err(Stop::Usage(format!(
            "{RULE_PERCENT_VAR} must be at most 100, not {rule_percent}"
        )));
    }
    let reported = numbers_setting(REPORTED_RANKS_VAR, DEFAULT_REPORTED, 1, EmptyList::Allowed)?;
    if let Some(past) = reported.iter().find(|&&k| k > depth) {
        return Err(Stop::Usage(format!(
            "{REPORTED_RANKS_VAR}: {past} passes {DEPTH_VAR} ({depth})"
        )));
    }
    let (default_runs, default_passes) = runs_and_passes(trial);
    let runs = whole_setting(RUNS_VAR, default_runs, 1)?;
    let passes = whole_setting(PASSES_VAR, default_passes, 1)?;
    if passes < runs {
        return Err(Stop::Usage(format!(
            "{PASSES_VAR} ({passes}) must be at least {RUNS_VAR} ({runs}): each launch times one pass at least"
        )));
    }
    Ok(Params {
        intentions: file_setting(INTENTIONS_SETTING)?
            .unwrap_or_else(|| DEFAULT_INTENTIONS.to_owned()),
        summaries: file_setting(SUMMARIES_SETTING)?.unwrap_or_else(|| DEFAULT_SUMMARIES.to_owned()),
        synonyms: file_setting(SYNONYMS_SETTING)?,
        designs: list_setting(DESIGNS_SETTING, DEFAULT_DESIGNS, &[], EmptyList::Refused)?,
        synthetic: whole_setting(SYNTHETIC_COMMANDS_VAR, DEFAULT_SYNTHETIC, 1)?,
        seed: whole_setting("T3DD_PREP_RECHERCHE_SEED", DEFAULT_SEED, 0)?,
        bm25: Bm25 {
            k1: bounded_real_setting("T3DD_PREP_RECHERCHE_BM25_K1", DEFAULT_K1, 0.0, f64::MAX)?,
            b: bounded_real_setting("T3DD_PREP_RECHERCHE_BM25_B", DEFAULT_B, 0.0, 1.0)?,
        },
        depth,
        rule_rank,
        rule_percent,
        reported,
        runs,
        passes,
        warmup: whole_setting("T3DD_PREP_RECHERCHE_WARMUP_PASSES", DEFAULT_WARMUP, 0)?,
        cpu: setting_text(common::CPU_SETTING)?.filter(|c| !c.is_empty()),
        trial,
    })
}

/// The parts a variant adds to the published name: a set of intentions other than the frozen
/// first one (`intentions-<fingerprint>`), other summaries or designs (`summaries-<fingerprint>`,
/// `designs-<fingerprint of their list>`), a table of synonyms (`synonyms-<fingerprint>`), and each
/// setting off its default that changes what is ranked or timed (`synthetic-`, `seed-`, `depth-`,
/// `runs-`, `passes-`, `warmup-`, `k1-`, `b-`, with its value, and `rule-<rank>-<percent>`), and
/// a CPU level given by `T3DD_PREP_COMMANDES_CPU` (`cpu-<level>`). The defaults of a trial are its
/// own (one launch, one pass).
fn variant_parts(p: &Params, read: &Value) -> Vec<String> {
    let fingerprint = |what: &str| {
        read[what]["fingerprint"]
            .as_str()
            .unwrap_or("none")
            .to_owned()
    };
    let mut parts = Vec::new();
    if read["intentions"]["frozen_first_set"].as_bool() != Some(true) {
        parts.push(format!("intentions-{}", fingerprint("intentions")));
    }
    if p.summaries != DEFAULT_SUMMARIES {
        parts.push(format!("summaries-{}", fingerprint("summaries")));
    }
    let designs = p.designs.join(bench_runner::LIST_SEPARATOR);
    if designs != DEFAULT_DESIGNS {
        parts.push(format!("designs-{}", fingerprint_of(designs.as_bytes())));
    }
    if p.synonyms.is_some() {
        parts.push(format!("synonyms-{}", fingerprint(fields::SYNONYMS)));
    }
    let (default_runs, default_passes) = runs_and_passes(p.trial);
    for (name, value, default) in [
        ("synthetic", p.synthetic, DEFAULT_SYNTHETIC),
        ("seed", p.seed, DEFAULT_SEED),
        (fields::DEPTH, p.depth, DEFAULT_DEPTH),
        ("runs", p.runs, default_runs),
        (fields::PASSES, p.passes, default_passes),
        (fields::WARMUP, p.warmup, DEFAULT_WARMUP),
    ] {
        if value != default {
            parts.push(format!("{name}-{value}"));
        }
    }
    for (name, value, default) in [
        (fields::K1, p.bm25.k1, DEFAULT_K1),
        (fields::B, p.bm25.b, DEFAULT_B),
    ] {
        if value.to_bits() != default.to_bits() {
            parts.push(format!("{name}-{value}"));
        }
    }
    if (p.rule_rank, p.rule_percent) != (DEFAULT_RULE_RANK, DEFAULT_RULE_PERCENT) {
        parts.push(format!("rule-{}-{}", p.rule_rank, p.rule_percent));
    }
    if let Some(cpu) = &p.cpu {
        parts.push(format!("cpu-{cpu}"));
    }
    parts
}

/// The text of a file named from the root of the repository (or absolute), refused with its
/// setting when it cannot be read.
fn read_file(root: &Path, setting: &str, file: &str) -> Result<String, Stop> {
    std::fs::read_to_string(root.join(file)).map_err(|e| refused(setting, file, &e.to_string()))
}

/// The part of a design that holds its command table.
#[derive(Debug, PartialEq)]
struct SurfacePart {
    /// The path to read, given as its folder was (from the root or absolute).
    path: PathBuf,
    /// The path as the result and the messages write it: the folder as given, `/`, the name of
    /// the part; the same form on every system.
    written: String,
}

/// The part `part` of the folder `folder` as the result and the messages write it, the same on
/// every system: the folder without its last separators, each `\` a `/`, then `/` and the part.
fn written_path(folder: &str, part: &str) -> String {
    let folder = folder.trim_end_matches(['/', '\\']).replace('\\', "/");
    format!("{folder}/{part}")
}

/// The part that holds the command table of the design whose parts are in `folder` (from the
/// root or absolute): the one file of the folder whose name ends with [`COMMAND_SURFACE_SUFFIX`];
/// refused when the folder cannot be read, or holds none or several; refused too when it names a
/// file, the form the setting had before. A folder that holds the tables of several designs is
/// followed by the start of the name of the file meant (`<folder>/014-`).
fn command_surface_part(root: &Path, folder: &str) -> Result<SurfacePart, Stop> {
    let given = root.join(folder);
    // Neither a folder nor a file: a folder, then the start of a name.
    let (folder, start) = match folder.rsplit_once(['/', '\\']) {
        Some((above, start)) if !given.exists() && root.join(above).is_dir() => (above, start),
        _ => (folder, ""),
    };
    let read = |e: std::io::Error| refused(DESIGNS_SETTING, folder, &e.to_string());
    let found = root.join(folder);
    // A file is looked for only when the folder cannot be read: no extra look on the way.
    let entries = std::fs::read_dir(&found).map_err(|e| {
        if found.is_file() {
            refused(
                DESIGNS_SETTING,
                folder,
                "a file; the setting names the folder of the parts of a design \
                 (docs/specs/P1-coeur-du-moteur/NNN-<x>/), in which the bench reads the part of its command table",
            )
        } else {
            read(e)
        }
    })?;
    let mut parts = Vec::new();
    for entry in entries {
        let entry = entry.map_err(read)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        // Only the files of the folder, never a hidden one (an editor's lock, `.#…`).
        if entry.file_type().map_err(read)?.is_file()
            && !name.starts_with('.')
            && name.starts_with(start)
            && name.ends_with(COMMAND_SURFACE_SUFFIX)
        {
            parts.push(name);
        }
    }
    match parts.as_slice() {
        [part] => Ok(SurfacePart {
            path: Path::new(folder).join(part),
            written: written_path(folder, part),
        }),
        _ => Err(refused(
            DESIGNS_SETTING,
            folder,
            &format!(
                "{} parts end with « {COMMAND_SURFACE_SUFFIX} » ({}); one, and one only, holds \
                 the command table of a design",
                parts.len(),
                parts.join(", ")
            ),
        )),
    }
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
        return Err(refused(INTENTIONS_SETTING, &p.intentions, "no intention"));
    }
    let mut real: Vec<Command> = Vec::new();
    let mut designs = Vec::new();
    let mut ends = Vec::new();
    for folder in &p.designs {
        let part = command_surface_part(root, folder)?;
        let design = part.written;
        let text = std::fs::read_to_string(root.join(&part.path))
            .map_err(|e| refused(DESIGNS_SETTING, &design, &e.to_string()))?;
        let given = catalogue::add_design(&mut real, &design, &text).map_err(Stop::Usage)?;
        ends.push(format!(
            "{design}: «{}»",
            catalogue::row_cited(&given.last_row)
        ));
        designs.push(json!({
            "file": design,
            "fingerprint": fingerprint_of(text.as_bytes()),
            "commands_named": given.names.len(),
            "last_row_read": given.last_row,
        }));
    }
    for intention in &intentions {
        if let Some(unknown) = intention
            .expected
            .iter()
            .find(|name| !real.iter().any(|c| &c.name == *name))
        {
            let why = format!(
                "line {}: {unknown} is in no command table of the designs",
                intention.line
            );
            return Err(refused(INTENTIONS_SETTING, &p.intentions, &why));
        }
    }
    let summaries_text = read_file(root, SUMMARIES_SETTING, &p.summaries)?;
    let summaries = catalogue::read_summaries(&summaries_text)
        .map_err(|e| refused(SUMMARIES_SETTING, &p.summaries, &e))?;
    let mismatch = catalogue::summary_mismatch(&real, &summaries, &ends);
    if !mismatch.is_empty() {
        return Err(refused(SUMMARIES_SETTING, &p.summaries, &mismatch));
    }
    let as_written = catalogue::as_written(&real);
    let summarised = catalogue::summarised(&real, &summaries);
    let size = usize::try_from(p.synthetic).unwrap_or(usize::MAX);
    let synthetic = catalogue::synthetic(&summarised, size, p.seed)
        .map_err(|e| Stop::Usage(format!("{SYNTHETIC_COMMANDS_VAR}: {e}")))?;
    let (synonyms, synonyms_written) = match &p.synonyms {
        None => (None, json!({ "file": null, "state": NO_TABLE })),
        Some(file) => {
            let text = read_file(root, SYNONYMS_SETTING, file)?;
            let table = Synonyms::parse(&text).map_err(|e| refused(SYNONYMS_SETTING, file, &e))?;
            if table.is_empty() {
                return Err(refused(SYNONYMS_SETTING, file, "the table has no couple"));
            }
            if table.len() > SYNONYMS_MOST {
                let why = format!(
                    "{} couples, past the {SYNONYMS_MOST} of the design",
                    table.len()
                );
                return Err(refused(SYNONYMS_SETTING, file, &why));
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
            "stand_in": SUMMARIES_RESERVE,
        },
        fields::SYNONYMS: synonyms_written,
        "designs": designs,
        "real_catalogue": {
            "commands": real.len(),
            "fingerprint_as_written": catalogue::catalogue_fingerprint(&as_written),
            "fingerprint_summarised": catalogue::catalogue_fingerprint(&summarised),
            "mean_words_as_written": catalogue::mean_words(&as_written),
            "mean_words_summarised": catalogue::mean_words(&summarised),
            "first_named_in": real
                .iter()
                .map(|c| (c.name.clone(), json!(c.design)))
                .collect::<Map<_, _>>(),
        },
        "synthetic_catalogue": {
            "commands": synthetic.len(),
            "seed": p.seed,
            "fingerprint": catalogue::catalogue_fingerprint(&synthetic),
            "grammar": { "domains": domains, "objects": objects, "verbs": verbs },
            "mean_words": catalogue::mean_words(&synthetic),
            "mean_words_drawn": catalogue::mean_words(&synthetic[summarised.len()..]),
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

/// The six tables of ranks: each catalogue indexed once, searched without and with the synonyms
/// (the second blocked without a table); each with its rows, its rule and the fingerprint of its
/// results.
fn rank_tables(inputs: &Inputs, p: &Params) -> Result<Map<String, Value>, Stop> {
    let depth = usize::try_from(p.depth).unwrap_or(usize::MAX);
    let documents = [&inputs.as_written, &inputs.summarised, &inputs.synthetic];
    let table = inputs.synonyms.as_ref().map(|(table, _)| table);
    let mut tables = Map::new();
    for ((prefix, catalogue, text), documents) in CATALOGUES.iter().zip(documents) {
        let index = Index::build(documents, p.bm25).map_err(Stop::Failed)?;
        for (suffix, synonyms) in [("plain", None), (fields::SYNONYMS, table)] {
            let id = format!("{prefix}/{suffix}");
            if suffix == fields::SYNONYMS && synonyms.is_none() {
                tables.insert(id, json!({ "state": NO_TABLE }));
                continue;
            }
            let mut searcher = Searcher::new(&index, synonyms, depth);
            let (rows, fingerprint) =
                ranks(&mut searcher, &inputs.intentions).map_err(Stop::Failed)?;
            tables.insert(
                id,
                json!({
                    fields::CATALOGUE: catalogue,
                    fields::DOCUMENTS: documents.len(),
                    "text": text,
                    fields::SYNONYMS: synonyms.is_some(),
                    fields::RESULTS_FINGERPRINT: fingerprint,
                    "rule": rule_of(&rows, p),
                    "rows": rows_written(&rows, &inputs.intentions, depth),
                }),
            );
        }
    }
    Ok(tables)
}

impl PrepCommandesRecherche {
    fn ready(&self) -> Result<(&Params, &Inputs), Stop> {
        Ok((
            bench_runner::read_before(&self.params, bench_runner::THE_SETTINGS)?,
            bench_runner::read_before(&self.inputs, "the inputs")?,
        ))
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
    /// Its place if the wrong commands of its score all came before it.
    worst: Option<usize>,
    /// That right command.
    found: Option<String>,
    /// The names of the first results, to the depth.
    top: Vec<String>,
}

/// The rows of a table: each intention searched by `searcher` (its synonyms expanding the query
/// when it has them), and the fingerprint of all the results, as the measured program computes
/// it.
fn ranks(searcher: &mut Searcher, intentions: &[Intention]) -> Result<(Vec<Row>, String), String> {
    let index = searcher.index();
    let mut fingerprint = Fingerprint::default();
    let mut rows = Vec::with_capacity(intentions.len());
    for intention in intentions {
        let hits = searcher.search(&intention.query);
        fingerprint.hits(index, hits);
        let top = hits.iter().map(|h| index.name(h.doc).to_owned()).collect();
        let mut row = Row {
            top,
            ..Row::default()
        };
        let right = intention
            .expected
            .iter()
            .map(|name| {
                index
                    .doc(name)
                    .ok_or_else(|| format!("{name} is not in the catalogue searched"))
            })
            .collect::<Result<Vec<u32>, String>>()?;
        for (name, &doc) in intention.expected.iter().zip(&right) {
            let Some(place) = searcher.placement(doc, &right) else {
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
                fields::QUERY: intention.query,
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
        "state": "blocked: the registry of commands and command.search do not exist yet; they are written by the lots commandes-L1 to commandes-L9 of docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/, after its gate (DEC-142: the part is written and blocked, not left out)",
        "unblocked_by": "commandes-L9",
        "what_it_reads": "the same intentions, their fingerprint checked; each searched by the engine's command.search {query, limit: the depth} on a host of P1, over the real registry (its catalogue read by command.get_catalog, its fingerprint written) and over a test registry that declares, beside the real commands, the synthetic ones of the same seed; the ranks read as here, the same rule on each catalogue",
        "counts_for_the_rule": true,
    })
}

/// The cost of the synonyms in a search of the synthetic catalogue, by the noise rule (the
/// medians of the two series, the step of the clock given): for information.
fn synonyms_cost(series: &[Value], step: Option<f64>) -> Value {
    let metric = |id: &str| common::metric(series, id, fields::SEARCH_NS);
    let (plain, expanded) = (metric(PLAIN_SERIES), metric(SYNONYMS_SERIES));
    let read = bench_runner::written_p50_iqr;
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

/// The timed series as the result writes them: the series without the synonyms, then the one
/// with them, or why it is blocked.
fn timing_series(timed: &[Value]) -> Vec<Value> {
    [PLAIN_SERIES, SYNONYMS_SERIES]
        .iter()
        .map(|id| {
            timed.iter().find(|s| s[fields::ID] == *id).map_or_else(
                || json!({ fields::ID: id, "state": NO_TABLE }),
                timing_written,
            )
        })
        .collect()
}

/// The statistics of a timed series as the result writes them.
fn timing_written(series: &Value) -> Value {
    let m = &series["metrics"][fields::SEARCH_NS];
    json!({
        fields::ID: series[fields::ID],
        fields::DOCUMENTS: series["info"][fields::DOCUMENTS],
        "searches": m["count"],
        fields::SEARCH_NS: { "p50": m["p50"], "q1": m["q1"], "q3": m["q3"], "iqr": m["iqr"],
                       "p99": m["p99"], "p999": m["p999"], "max": m["max"], "mean": m["mean"] },
    })
}

impl Bench for PrepCommandesRecherche {
    bench_runner::bench_identity! {
        variant_output: OUTPUT,
        programs: &[TIMED.program],
    }

    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop> {
        let p = read_params(trial)?;
        let (inputs, read) = read_inputs(root, &p)?;
        OUTPUT.name(&variant_parts(&p, &read));
        self.tables = rank_tables(&inputs, &p)?;
        let level = Level::read(root)?;
        let written = json!({
            "inputs": read,
            fields::BM25: { fields::K1: p.bm25.k1, fields::B: p.bm25.b },
            fields::DEPTH: p.depth,
            "rule_rank": p.rule_rank,
            "rule_percent": p.rule_percent,
            "reported_ranks": p.reported,
            "runs": p.runs,
            fields::PASSES: p.passes,
            "warmup_passes": p.warmup,
            "build_environment": bench_runner::rust_build_environment_or_stop()?,
            "cpu_level": level.written(),
        });
        self.params = Some(p);
        self.inputs = Some(inputs);
        self.level = Some(level);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let level = bench_runner::read_before(&self.level, bench_runner::THE_CPU_LEVEL)?;
        self.toolchain = level.cpu.toolchain()?;
        self.builds = vec![TIMED.run(context, level)?];
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let (p, inputs) = self.ready()?;
        let tables = &self.tables;
        let mut series = vec![json!({ fields::ID: PLAIN_SERIES, fields::SYNONYMS: false })];
        if inputs.synonyms.is_some() {
            series.push(json!({ fields::ID: SYNONYMS_SERIES, fields::SYNONYMS: true }));
        }
        let workload = json!({
            fields::BM25: { fields::K1: p.bm25.k1, fields::B: p.bm25.b },
            fields::DEPTH: p.depth,
            fields::QUERIES: inputs.intentions.iter().map(|i| &i.query).collect::<Vec<_>>(),
            fields::CATALOGUE: inputs.synthetic.iter().map(|d| [&d.name, &d.text]).collect::<Vec<_>>(),
            fields::SYNONYMS: inputs.synonyms.as_ref().map(|(_, text)| text),
            fields::SERIES: series,
        });
        let workload_file = context.raw.join("workload.json");
        std::fs::write(&workload_file, workload.to_string())
            .map_err(bench_runner::failed_on(&workload_file))?;
        let timed = common::run_and_merge(
            context,
            "timed",
            &TIMED.program_path(&context.root),
            p.runs,
            &|run, output| {
                let share = bench_runner::share_of_run(p.passes, p.runs, run);
                [
                    fields::RUN,
                    "--workload",
                    &workload_file.display().to_string(),
                    bench_runner::OUTPUT_OPTION,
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
            .filter_map(|s| s[fields::ID].as_str())
            .collect();
        let asked_ids: Vec<&str> = series
            .iter()
            .filter_map(|s| s[fields::ID].as_str())
            .collect();
        if timed_ids.len() != asked_ids.len() || asked_ids.iter().any(|id| !timed_ids.contains(id))
        {
            return Err(Stop::Failed(format!(
                "the measured program timed the series {timed_ids:?}, not those asked, {asked_ids:?}"
            )));
        }
        for s in &timed_series {
            let id = s[fields::ID].as_str().unwrap_or_default();
            let ranked = tables
                .get(id)
                .map_or(&Value::Null, |t| &t[fields::RESULTS_FINGERPRINT]);
            if s.get("info_by_run").is_some() || &s["info"][fields::RESULTS_FINGERPRINT] != ranked {
                return Err(Stop::Failed(format!(
                    "the measured program's search {id} does not give the results ranked here ({} against {ranked}): the search timed is not the search ranked",
                    s["info"][fields::RESULTS_FINGERPRINT]
                )));
            }
        }
        let step = timed.describe["clock_resolution_ns"].as_f64();
        let reserve = format!(
            "read with the reserve of bench_settings.inputs.summaries.stand_in: {SUMMARIES_RESERVE}"
        );
        let mut alone = on_both(tables, "real/summarised/plain", PLAIN_SERIES);
        let mut expanded = on_both(tables, "real/summarised/synonyms", SYNONYMS_SERIES);
        alone["reserve"] = json!(reserve);
        expanded["reserve"] = json!(reserve);
        let pre_gate = json!({
            "question": "before the code: can BM25, and a table of synonyms, hold the rule of the design on the catalogue drawn from the designs and on the synthetic one?",
            "reserve": reserve,
            "bm25_alone": alone,
            "bm25_with_synonyms": expanded,
            "as_written_real_only": {
                "plain": rule_in(tables, "real/as_written/plain"),
                fields::SYNONYMS: rule_in(tables, "real/as_written/synonyms"),
            },
        });
        Ok(json!({
            "toolchain": self.toolchain,
            "builds": self.builds,
            fields::DESCRIBE: timed.describe,
            "ranking": {
                "formula": "BM25: sum over the distinct words t of the query of idf(t) * tf * (k1 + 1) / (tf + k1 * (1 - b + b * len / avglen)), idf(t) = ln(1 + (N - n + 0.5) / (n + 0.5)); words: runs of letters and digits, lowercased, no stemming, none left out; a command's words: its name's and its text's; order: the higher score, then the name; synonyms: the words of a couple's right side join the query when those of its left side follow one another in it",
                fields::K1: p.bm25.k1,
                fields::B: p.bm25.b,
                fields::DEPTH: p.depth,
            },
            "rule": format!(
                "the right command among the first {} results in at least {} % of the intentions ({} of {}), on each of the two catalogues, the real one and the synthetic one; otherwise the ranking is amended, never the search mode (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/017-commandes-plan-de-tests-et-de-mesures.md §12)",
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
                fields::SERIES: timing_series(&timed_series),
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
    use bench_runner::test_support::repository_root as root;

    fn params() -> Params {
        Params {
            intentions: DEFAULT_INTENTIONS.into(),
            summaries: DEFAULT_SUMMARIES.into(),
            synonyms: None,
            designs: bench_runner::list_items(DEFAULT_DESIGNS)
                .map(str::to_owned)
                .collect(),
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
            runs: DEFAULT_RUNS,
            passes: DEFAULT_PASSES,
            warmup: DEFAULT_WARMUP,
            cpu: None,
            trial: false,
        }
    }

    /// A folder of design gives its one part of command surface, an editor's lock and a folder
    /// of that name not counted; none, or two, are refused, and so is a file named instead of
    /// the folder.
    #[test]
    fn a_design_gives_its_one_part_of_command_surface() {
        let root = bench_runner::test_support::TestFolder::with(
            "prep-recherche-parts",
            &[
                ("design/01-index.md", "index"),
                ("design/.#09-01-9-surface-de-commande.md", "lock"),
                ("design/09-00-surface-de-commande.md/inside.md", "folder"),
            ],
        );
        const PART: &str = "09-01-9-surface-de-commande.md";
        let part = |folder: &str| command_surface_part(&root, folder).ok();
        assert_eq!(part("design"), None);
        assert!(std::fs::write(root.join("design").join(PART), "table").is_ok());
        assert_eq!(
            part("design"),
            Some(SurfacePart {
                path: Path::new("design").join(PART),
                written: format!("design/{PART}"),
            })
        );
        // A folder given absolute: the part read under it, written after it with `/`.
        let absolute = root.join("design").display().to_string();
        assert_eq!(
            part(&absolute),
            Some(SurfacePart {
                path: Path::new(&absolute).join(PART),
                written: format!("{absolute}/{PART}"),
            })
        );
        // A file named, the form the setting had before: refused, saying what it names now.
        let file = format!("design/{PART}");
        let refusal = match command_surface_part(&root, &file) {
            Err(Stop::Usage(message)) => message,
            other => format!("{other:?}"),
        };
        assert!(
            refusal.contains("a file; the setting names the folder"),
            "{refusal}"
        );
        assert!(std::fs::write(root.join("design/09-02-surface-de-commande.md"), "x").is_ok());
        assert_eq!(part("design"), None);
        // Several tables in one folder: the start of a name tells the one meant.
        assert_eq!(
            part("design/09-01").map(|found| found.written),
            Some(format!("design/{PART}"))
        );
        assert_eq!(part("design/09-"), None);
        assert_eq!(part("design/10-"), None);
        assert_eq!(part("absent/09-01"), None);
        // The written form is the same whatever the separators of the folder given.
        assert_eq!(
            written_path("docs\\specs\\x\\/", PART),
            format!("docs/specs/x/{PART}")
        );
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
        // Every table is ranked: the three plain ones, the three with synonyms blocked.
        let tables = rank_tables(&inputs, &params());
        let Ok(tables) = tables else {
            panic!("the tables are not ranked");
        };
        assert_eq!(tables.len(), 6);
        assert!(tables[PLAIN_SERIES]["rows"].is_array());
        assert_eq!(tables[SYNONYMS_SERIES]["state"], NO_TABLE);
        // The defaults keep the published name.
        assert!(variant_parts(&params(), &written).is_empty());
    }

    #[test]
    fn a_variant_names_what_differs_from_the_defaults() {
        let read = json!({
            "intentions": { "fingerprint": "aa", "frozen_first_set": false },
            "summaries": { "fingerprint": "bb" },
            "synonyms": { "fingerprint": "cc" },
        });
        let mut p = params();
        p.synonyms = Some("t.tsv".into());
        p.bm25.k1 = 1.5;
        p.seed = 7;
        p.rule_rank = 5;
        p.warmup = 0;
        p.cpu = Some("apple-m1".into());
        assert_eq!(
            variant_parts(&p, &read),
            [
                "intentions-aa",
                "synonyms-cc",
                "seed-7",
                "warmup-0",
                "k1-1.5",
                "rule-5-95",
                "cpu-apple-m1"
            ]
        );
        // A trial's own defaults are no variant; a measure's are, in a trial.
        let mut trial = params();
        trial.trial = true;
        trial.runs = TRIAL_RUNS;
        trial.passes = TRIAL_PASSES;
        let frozen = json!({ "intentions": { "frozen_first_set": true } });
        assert!(variant_parts(&trial, &frozen).is_empty());
        trial.passes = DEFAULT_PASSES;
        assert_eq!(variant_parts(&trial, &frozen), ["passes-600"]);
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
            line: 1,
            query: "close the door".into(),
            expected: vec!["a.open".into(), "b.close".into()],
        }];
        let Ok(index) = Index::build(&docs, params().bm25) else {
            panic!("the index is not built");
        };
        let mut searcher = Searcher::new(&index, None, 10);
        let read = ranks(&mut searcher, &intentions);
        assert!(read.is_ok());
        let (rows, _) = read.unwrap_or_default();
        assert_eq!(rows[0].rank, Some(1));
        assert_eq!(rows[0].found.as_deref(), Some("b.close"));
        assert_eq!(rows[0].top, ["b.close", "a.open"]);
        let missing = [Intention {
            line: 1,
            query: "x".into(),
            expected: vec!["c.none".into()],
        }];
        assert!(ranks(&mut searcher, &missing).is_err());
        // Two right commands tied: neither is held against the other, so the worst rank is 1.
        let tied = [
            Document {
                name: "a.open".into(),
                text: "door".into(),
            },
            Document {
                name: "b.open".into(),
                text: "door".into(),
            },
        ];
        let both = [Intention {
            line: 1,
            query: "door".into(),
            expected: vec!["a.open".into(), "b.open".into()],
        }];
        let Ok(index) = Index::build(&tied, params().bm25) else {
            panic!("the index is not built");
        };
        let mut searcher = Searcher::new(&index, None, 10);
        let (rows, _) = ranks(&mut searcher, &both).unwrap_or_default();
        assert_eq!((rows[0].rank, rows[0].worst), (Some(1), Some(1)));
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
        let synthetic = CATALOGUES
            .iter()
            .find(|(_, catalogue, _)| *catalogue == "synthetic");
        let prefix = synthetic.map_or("", |(prefix, _, _)| *prefix);
        assert_eq!(format!("{prefix}/plain"), PLAIN_SERIES);
        assert_eq!(format!("{prefix}/synonyms"), SYNONYMS_SERIES);
        // Without a table, the timed series with the synonyms is written, blocked.
        let written = timing_series(&[json!({ "id": PLAIN_SERIES, "metrics": {} })]);
        assert_eq!(written[0]["id"], PLAIN_SERIES);
        assert_eq!(written[1]["state"], NO_TABLE);
    }
}
