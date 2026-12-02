//! The settings of the bench: each one a variable with a default, but the head, which a run must
//! name; read and checked before the lock and the build (README.md, « Réglages »). The machine
//! side's own settings are `bench-runner`'s.

use bench_runner::{
    ONE_STEP_FACTOR, Resolved, Stop, bench_folder, clock_step_changes, clock_step_ns, git,
    given_folder, setting_text, whole_setting,
};
use serde_json::{Value, json};
use std::path::Path;

/// The paths of the part « fire », in the order a launch plays them: the names of the measured
/// program (`timed/src/fire.rs`, `Path::name`).
pub const PATHS: &[&str] = &["periodic-given", "one-shot", "periodic-derived"];
/// The path whose lot is one round: a timer of one due fires once.
pub const ONE_SHOT: &str = "one-shot";

/// The revision of the build under test (bench.ordonnanceur.head): no default, a run names it.
pub const HEAD: &str = "T3DD_ORDONNANCEUR_HEAD";
/// The revision of the reference (bench.ordonnanceur.reference).
pub const REFERENCE: &str = "T3DD_ORDONNANCEUR_REFERENCE";
/// The branch the reference is read from (bench.ordonnanceur.mainline).
pub const MAINLINE: &str = "T3DD_ORDONNANCEUR_MAINLINE";
/// The folder of the copies and their builds (bench.ordonnanceur.work).
pub const WORK: &str = "T3DD_ORDONNANCEUR_WORK";
/// The bench's own folder in it.
pub const WORK_FOLDER: &str = "t3dd-ordonnanceur";

/// Setting default (bench.ordonnanceur.mainline): the branch the lots of the engine start from
/// and merge into. The reference is the last commit of it the head took (their merge base).
pub const DEFAULT_MAINLINE: &str = "develop";

/// Setting default (bench.ordonnanceur.fire.timers): K, the timers due at each round, 1 024: the
/// bound of `task.max_timers`, the most a round can hold. It divides by the most what a call of
/// `pump` costs around its round, and makes N largest on the path of one due, where N = K.
pub const DEFAULT_TIMERS: u64 = 1024;
/// Setting bound (bench.ordonnanceur.fire.timers): the bound of `task.max_timers`, the cases of
/// the table being K.
pub const MOST_TIMERS: u64 = 1024;
/// Setting default (bench.ordonnanceur.fire.rounds): R, the rounds of a lot of a periodic path,
/// 16: a lot of 16 × 1 024 fires lasts about half a millisecond, long enough for N to put the
/// step of the clock far under a cycle, short enough that few lots are cut by the system.
pub const DEFAULT_ROUNDS: u64 = 16;
/// Setting default (bench.ordonnanceur.fire.period_ns): the period of a periodic timer, 1 ns: the
/// least step that makes every timer due at the next round as soon as the clock moved by one
/// step since the round before (point 30 (a)).
pub const DEFAULT_PERIOD_NS: u64 = 1;
/// Setting default (bench.ordonnanceur.fire.tolerance_ns): the tolerance of the path that gives
/// one, 0 ns: the table sets the keeper's deadline at the due plus the tolerance; a tolerance
/// longer than a round would leave calls of `pump` without a round (point 30 (a)).
pub const DEFAULT_TOLERANCE_NS: u64 = 0;
/// Setting default (bench.ordonnanceur.lots): the lots kept in a launch, for each path, 500:
/// over the launches of a build, enough values that the 1 % slowest hold tens of lots.
pub const DEFAULT_LOTS: u64 = 500;
/// Setting bound (bench.ordonnanceur.lots): 50 lots kept at least in a measure, so that the
/// launches of a build give at least a hundred values and their 99th percentile is read between
/// two of them.
pub const LEAST_LOTS: u64 = 50;
/// Setting default (bench.ordonnanceur.warmup_lots): the lots played first and set aside, for
/// each path of each launch, 50: a tenth of the lots kept; the table, the arena and the caches
/// are warm well before.
pub const DEFAULT_WARMUP_LOTS: u64 = 50;
/// Setting bound (bench.ordonnanceur.warmup_lots): one lot at least set aside in a measure.
pub const LEAST_WARMUP_LOTS: u64 = 1;
/// Setting default (bench.ordonnanceur.executions): the launches of each build, 10: the same
/// number for both, in turn; the median of several runs (rule of measure 5).
pub const DEFAULT_EXECUTIONS: u64 = 10;
/// Setting bound (bench.ordonnanceur.executions): two launches at least of each build in a
/// measure: one launch is not a dispersion.
pub const LEAST_EXECUTIONS: u64 = 2;
/// Setting default (bench.ordonnanceur.pump_budget_ns): the budget of a call of `pump`, 1 s:
/// far longer than a round; a call never stops on it here, its search finding nothing after
/// the round.
pub const DEFAULT_PUMP_BUDGET_NS: u64 = 1_000_000_000;
/// Setting default (bench.ordonnanceur.cycle_mhz): the highest frequency of the fast cores of the
/// measuring machine of the moment, an M2 Max, 3 696 MHz (README.md for its two sources): one
/// cycle is the gap of one instruction the step of the clock divided by N must stay under; the
/// highest frequency gives the shortest cycle, the strictest check. Another machine is given
/// its own.
pub const DEFAULT_CYCLE_MHZ: u64 = 3696;

/// Fixed (math): the nanoseconds of a microsecond, to read a cycle from a frequency in MHz.
const NS_PER_US: f64 = 1000.0;

/// A revision named, and the commit it is.
#[derive(Clone, Debug)]
pub struct Revision {
    /// As given, or as the default rule found it.
    pub named: String,
    /// The commit.
    pub commit: String,
    /// The tree of `crates/t3dd_tasks` at that commit.
    pub tasks_tree: String,
}

/// The settings, as read.
pub struct Settings {
    pub head: Revision,
    pub reference: Revision,
    /// The bench's own folder in the work folder, resolved and outside the repository.
    pub work: Resolved,
    /// The launches of each build.
    pub executions: u64,
    /// The paths played, in the order of `PATHS`.
    pub paths: Vec<String>,
    /// What each launch of the measured program is given (`--params`), but the changes of the
    /// clock, which the machine side reads.
    pub fire: Value,
    /// The result file's name beyond the published one (`variant_parts`).
    pub variant: Vec<String>,
    written: Value,
}

/// The reading of a revision for the setting `name`: the commit, and the tree of the crate
/// measured there; refused when either is not in this repository.
fn revision(root: &Path, name: &str, named: &str) -> Result<Revision, Stop> {
    let commit = git(
        root,
        &["rev-parse", "--verify", &format!("{named}^{{commit}}")],
    )
    .map_err(|e| Stop::Usage(format!("{name}: '{named}' is not a commit here: {e}")))?;
    let tasks_tree = git(
        root,
        &[
            "rev-parse",
            "--verify",
            &format!("{commit}:{}", crate::copies::TASKS_CRATE),
        ],
    )
    .map_err(|e| {
        Stop::Usage(format!(
            "{name}: '{named}' has no {}: {e}",
            crate::copies::TASKS_CRATE
        ))
    })?;
    Ok(Revision {
        named: named.to_owned(),
        commit,
        tasks_tree,
    })
}

/// The names of `PATHS` a list setting gives, none twice, in the order of `PATHS`; all when
/// unset.
fn paths(text: Option<String>) -> Result<Vec<String>, Stop> {
    let Some(text) = text else {
        return Ok(PATHS.iter().map(|p| (*p).to_owned()).collect());
    };
    let mut named = Vec::new();
    for item in text.split(',').map(str::trim) {
        if !PATHS.contains(&item) {
            return Err(Stop::Usage(format!(
                "T3DD_ORDONNANCEUR_FIRE_PATHS: unknown '{item}'; known: {}",
                PATHS.join(", ")
            )));
        }
        if !named.iter().any(|n| n == item) {
            named.push(item.to_owned());
        }
    }
    named.sort_by_key(|n| PATHS.iter().position(|p| p == n));
    Ok(named)
}

/// N: the fires of a lot of `path`, at `timers` timers and `rounds` rounds.
pub fn fires_per_lot(path: &str, timers: u64, rounds: u64) -> u64 {
    if path == ONE_SHOT {
        timers
    } else {
        timers.saturating_mul(rounds)
    }
}

/// What the step `step` of the clock is worth on one fire of `path`, against one cycle at
/// `cycle_mhz` (point 30 (b)): `ONE_STEP_FACTOR` steps divided by N, which must stay under the
/// cycle for one instruction of gap to be seen.
pub fn resolution(path: &str, timers: u64, rounds: u64, step: f64, cycle_mhz: u64) -> Value {
    let fires = fires_per_lot(path, timers, rounds);
    let per_fire = ONE_STEP_FACTOR * step / fires as f64;
    let cycle = NS_PER_US / cycle_mhz as f64;
    json!({
        "path": path,
        "fires_per_lot": fires,
        "clock_step_ns": step,
        "one_step_factor": ONE_STEP_FACTOR,
        "clock_resolution_per_fire_ns": per_fire,
        "cycle_ns": cycle,
        "under_one_cycle": per_fire < cycle,
    })
}

/// What the result file of a measure adds to the published name: the paths played, when not all;
/// then each setting that changes the figures and differs from its default, so that another
/// measure never takes the published name.
pub fn variant_parts(paths: &[String], differing: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    if paths.len() != PATHS.len() {
        out.push(paths.join("+"));
    }
    out.extend(differing.iter().map(|d| (*d).to_owned()));
    out
}

/// Every setting of the bench, its default when unset; a trial lowers the least counts of a
/// measure, and does not refuse a step of the clock too coarse for N (it writes it).
pub fn read(root: &Path, trial: bool) -> Result<Settings, Stop> {
    let head_named = setting_text(HEAD)?.ok_or_else(|| {
        Stop::Usage(format!(
            "{HEAD} must name the revision of the build under test (a branch or a commit)"
        ))
    })?;
    let head = revision(root, HEAD, &head_named)?;
    let mainline = setting_text(MAINLINE)?.unwrap_or_else(|| DEFAULT_MAINLINE.to_owned());
    let reference = match setting_text(REFERENCE)? {
        Some(named) => revision(root, REFERENCE, &named)?,
        None => {
            let base = git(root, &["merge-base", &head.commit, &mainline]).map_err(|e| {
                Stop::Usage(format!(
                    "{REFERENCE} unset, and no merge base of {head_named} and {MAINLINE} \
                     '{mainline}': {e}"
                ))
            })?;
            let mut found = revision(root, REFERENCE, &base)?;
            found.named = format!("the merge base of {head_named} and {mainline}");
            found
        }
    };
    let work = bench_folder(root, WORK, &given_folder(WORK)?, WORK_FOLDER)?;

    let least = |measure: u64, trial_least: u64| if trial { trial_least } else { measure };
    let paths = paths(setting_text("T3DD_ORDONNANCEUR_FIRE_PATHS")?)?;
    let timers = whole_setting("T3DD_ORDONNANCEUR_FIRE_TIMERS", DEFAULT_TIMERS, 1)?;
    if timers > MOST_TIMERS {
        return Err(Stop::Usage(format!(
            "T3DD_ORDONNANCEUR_FIRE_TIMERS must be at most {MOST_TIMERS} (task.max_timers), \
             not {timers}"
        )));
    }
    let rounds = whole_setting("T3DD_ORDONNANCEUR_FIRE_ROUNDS", DEFAULT_ROUNDS, 1)?;
    let period_ns = whole_setting("T3DD_ORDONNANCEUR_FIRE_PERIOD_NS", DEFAULT_PERIOD_NS, 1)?;
    let tolerance_ns = whole_setting(
        "T3DD_ORDONNANCEUR_FIRE_TOLERANCE_NS",
        DEFAULT_TOLERANCE_NS,
        0,
    )?;
    let lots = whole_setting("T3DD_ORDONNANCEUR_LOTS", DEFAULT_LOTS, least(LEAST_LOTS, 1))?;
    let warmup_lots = whole_setting(
        "T3DD_ORDONNANCEUR_WARMUP_LOTS",
        DEFAULT_WARMUP_LOTS,
        least(LEAST_WARMUP_LOTS, 0),
    )?;
    let executions = whole_setting(
        "T3DD_ORDONNANCEUR_EXECUTIONS",
        DEFAULT_EXECUTIONS,
        least(LEAST_EXECUTIONS, 1),
    )?;
    let pump_budget_ns = whole_setting(
        "T3DD_ORDONNANCEUR_PUMP_BUDGET_NS",
        DEFAULT_PUMP_BUDGET_NS,
        1,
    )?;
    let cycle_mhz = whole_setting("T3DD_ORDONNANCEUR_CYCLE_MHZ", DEFAULT_CYCLE_MHZ, 1)?;

    // The step of the clock the measured program will read, read here once for the check of N:
    // the same clock, the same machine.
    let step = clock_step_ns(clock_step_changes().map_err(Stop::Usage)?)
        .ok_or_else(|| Stop::Failed("the step of the clock was not read".into()))?;
    let resolutions: Vec<Value> = paths
        .iter()
        .map(|path| resolution(path, timers, rounds, step, cycle_mhz))
        .collect();
    let coarse: Vec<&Value> = resolutions
        .iter()
        .filter(|r| r["under_one_cycle"] != json!(true))
        .collect();
    if !trial && !coarse.is_empty() {
        return Err(Stop::Usage(format!(
            "N is too small for the step of this clock ({step} ns): {ONE_STEP_FACTOR} steps \
             divided by N must stay under one cycle at {cycle_mhz} MHz; raise \
             T3DD_ORDONNANCEUR_FIRE_TIMERS (and T3DD_ORDONNANCEUR_FIRE_ROUNDS for a periodic \
             path): {}",
            json!(coarse)
        )));
    }

    let mut differing = Vec::new();
    for (value, default, short) in [
        (timers, DEFAULT_TIMERS, "timers"),
        (rounds, DEFAULT_ROUNDS, "rounds"),
        (period_ns, DEFAULT_PERIOD_NS, "period"),
        (tolerance_ns, DEFAULT_TOLERANCE_NS, "tolerance"),
    ] {
        if value != default {
            differing.push(short);
        }
    }
    let variant = variant_parts(&paths, &differing);
    let fire = json!({
        "paths": paths,
        "timers": timers,
        "rounds": rounds,
        "period_ns": period_ns,
        "tolerance_ns": tolerance_ns,
        "lots": lots,
        "warmup_lots": warmup_lots,
        "pump_budget_ns": pump_budget_ns,
    });
    let written_revision = |r: &Revision| {
        json!({
            "named": r.named,
            "commit": r.commit,
            "t3dd_tasks_tree": r.tasks_tree,
        })
    };
    let written = json!({
        "head": written_revision(&head),
        "reference": written_revision(&reference),
        "mainline": mainline,
        "same_crate_both_sides": head.tasks_tree == reference.tasks_tree,
        "work_folder": WORK,
        "executions_per_build": executions,
        "fire": fire,
        "cycle_mhz": cycle_mhz,
        "resolution_at_the_start": resolutions,
        "defaults": {
            "mainline": DEFAULT_MAINLINE,
            "timers": DEFAULT_TIMERS,
            "rounds": DEFAULT_ROUNDS,
            "period_ns": DEFAULT_PERIOD_NS,
            "tolerance_ns": DEFAULT_TOLERANCE_NS,
            "lots": DEFAULT_LOTS,
            "warmup_lots": DEFAULT_WARMUP_LOTS,
            "executions": DEFAULT_EXECUTIONS,
            "pump_budget_ns": DEFAULT_PUMP_BUDGET_NS,
            "cycle_mhz": DEFAULT_CYCLE_MHZ,
        },
    });
    Ok(Settings {
        head,
        reference,
        work,
        executions,
        paths,
        fire,
        variant,
        written,
    })
}

impl Settings {
    /// The settings as the result writes them.
    pub fn written(&self) -> Value {
        self.written.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names of the paths are those of the measured program.
    #[test]
    fn the_paths_are_those_of_the_measured_program() {
        let program = include_str!("../timed/src/fire.rs");
        for path in PATHS {
            assert!(program.contains(&format!("=> \"{path}\"")), "{path}");
        }
        assert!(PATHS.contains(&ONE_SHOT));
    }

    #[test]
    fn the_paths_are_read_in_their_order_none_twice() {
        let all: Vec<String> = PATHS.iter().map(|p| (*p).to_owned()).collect();
        assert_eq!(paths(None).ok(), Some(all));
        assert_eq!(
            paths(Some("periodic-derived, one-shot,one-shot".into())).ok(),
            Some(vec!["one-shot".to_owned(), "periodic-derived".to_owned()])
        );
        assert!(matches!(
            paths(Some("periodic".into())),
            Err(Stop::Usage(_))
        ));
    }

    /// N is K on the path of one due, R × K on a periodic path; the step divided by N is
    /// compared with one cycle.
    #[test]
    fn the_step_of_the_clock_is_read_against_one_cycle_per_fire() {
        assert_eq!(fires_per_lot(ONE_SHOT, 1024, 16), 1024);
        assert_eq!(fires_per_lot("periodic-given", 1024, 16), 16_384);
        // 24 MHz: 41.67 ns; 1.5 steps over 1 024 fires is 0.061 ns, under 0.271 ns at 3 696 MHz.
        let step = 125.0 / 3.0;
        let one_shot = resolution(ONE_SHOT, 1024, 16, step, DEFAULT_CYCLE_MHZ);
        assert_eq!(one_shot["under_one_cycle"], json!(true));
        // Over 8 fires, 7.8 ns: far over one cycle.
        let few = resolution(ONE_SHOT, 8, 16, step, DEFAULT_CYCLE_MHZ);
        assert_eq!(few["under_one_cycle"], json!(false));
    }

    #[test]
    fn a_variant_never_takes_the_published_name() {
        let all: Vec<String> = PATHS.iter().map(|p| (*p).to_owned()).collect();
        assert!(variant_parts(&all, &[]).is_empty());
        assert_eq!(
            variant_parts(&["one-shot".to_owned()], &["timers"]),
            vec!["one-shot".to_owned(), "timers".to_owned()]
        );
    }
}
