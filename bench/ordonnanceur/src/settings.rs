//! The settings of the bench: each one a variable with a default, but the head, which a run must
//! name; read and checked before the lock and the build (README.md, « Réglages »). The settings
//! of each part are in `parts.rs`. The machine side's own settings are `bench-runner`'s.

use bench_runner::pair::{self, PairSettings, Revision, Session};
use bench_runner::{
    ONE_STEP_FACTOR, Stop, bench_folder, clock_step_changes, clock_step_ns, git, given_folder,
    setting_text, text, whole_setting,
};
use serde_json::{Value, json};
use std::path::Path;

use crate::copies::{FRAME, TASKS_CRATE};
use crate::parts::{self, PROGRAM_PART, Part};

/// The revision of the build under test (bench.ordonnanceur.head): no default, a run names it.
pub const HEAD: &str = "T3DD_ORDONNANCEUR_HEAD";
/// The revision of the reference (bench.ordonnanceur.reference).
pub const REFERENCE: &str = "T3DD_ORDONNANCEUR_REFERENCE";
/// The branch the reference is read from (bench.ordonnanceur.mainline).
pub const MAINLINE: &str = "T3DD_ORDONNANCEUR_MAINLINE";
/// The folder of the copies and their builds (bench.ordonnanceur.work).
pub const WORK: &str = "T3DD_ORDONNANCEUR_WORK";
/// The result file of the control « A against A » of the session (bench.ordonnanceur.control):
/// no default; read by a measure whose two builds hold different crates (`bench_runner::pair::Control`).
pub const CONTROL: &str = "T3DD_ORDONNANCEUR_CONTROL";
/// The lots kept in a launch (bench.ordonnanceur.lots).
pub const LOTS: &str = "T3DD_ORDONNANCEUR_LOTS";
/// The lots of warm-up (bench.ordonnanceur.warmup_lots).
const WARMUP_LOTS: &str = "T3DD_ORDONNANCEUR_WARMUP_LOTS";
/// The launches of each build (bench.ordonnanceur.executions).
pub const EXECUTIONS: &str = "T3DD_ORDONNANCEUR_EXECUTIONS";
/// The budget of a call of `pump` (bench.ordonnanceur.pump_budget_ns).
const PUMP_BUDGET_NS: &str = "T3DD_ORDONNANCEUR_PUMP_BUDGET_NS";
/// The frequency of one cycle (bench.ordonnanceur.cycle_mhz).
const CYCLE_MHZ: &str = "T3DD_ORDONNANCEUR_CYCLE_MHZ";
/// Fixed (provenance): the commit that merged the lot tasks-fin-sans-blocage into develop, whose
/// crate the head of `task-end` holds (amendment 34 point 34 (b): the two commits are fixed).
pub const TASK_END_HEAD: &str = "1f911d2d9e00f16cb9bb3d25e9c58de17acf4c0f";
/// Fixed (provenance): its first parent, the develop before the merge, whose crate the reference
/// of `task-end` holds (the same point).
pub const TASK_END_REFERENCE: &str = "11f3678b787a3f274c449886e2e9c315a6e5e34f";
/// The bench's own folder in it.
pub const WORK_FOLDER: &str = "t3dd-ordonnanceur";
/// Setting default (bench.ordonnanceur.mainline): the branch the lots of the engine start from
/// and merge into. The reference is the last commit of it the head took (their merge base).
pub const DEFAULT_MAINLINE: &str = "develop";
/// Setting default (bench.ordonnanceur.lots): the lots kept in a launch, for each path, 500:
/// the 1 % slowest of a launch, which its 99th percentile reads, hold five lots.
pub const DEFAULT_LOTS: u64 = 500;
/// Setting bound (bench.ordonnanceur.lots): 100 lots kept at least in a launch of a measure, a
/// bound of structure: the 99th percentile is read in each launch, and a lot at least must lie
/// past it (point 30 (e)).
pub const LEAST_LOTS: u64 = 100;
/// Setting default (bench.ordonnanceur.warmup_lots): the lots played first and set aside, for
/// each path of each launch, 50: a tenth of the lots kept; the table, the arena and the caches
/// are warm well before.
pub const DEFAULT_WARMUP_LOTS: u64 = 50;
/// Setting bound (bench.ordonnanceur.warmup_lots): one lot at least set aside in a measure.
pub const LEAST_WARMUP_LOTS: u64 = 1;
/// Setting default (bench.ordonnanceur.executions): the launches of each build, 10: the same
/// number for both, in turn; the median of several runs (rule of measure 5).
pub const DEFAULT_EXECUTIONS: u64 = 10;
/// Setting bound (bench.ordonnanceur.executions): four launches at least of each build in a
/// measure, a bound of structure: the 99th percentiles of the launches are compared by their
/// median and their interquartile range, whose quartiles fall between distinct values only from
/// four of them (point 30 (e)).
pub const LEAST_EXECUTIONS: u64 = 4;
/// Setting default (bench.ordonnanceur.pump_budget_ns): the budget of a call of `pump`, 1 s:
/// far longer than a round of `fire`, a drain of the inbox of `bound` or a chain of
/// `retake`; a call never stops on it here, its search finding nothing after its work.
pub const DEFAULT_PUMP_BUDGET_NS: u64 = 1_000_000_000;
/// Setting default (bench.ordonnanceur.cycle_mhz): the highest frequency of the fast cores of the
/// measuring machine of the moment, an M2 Max, 3 696 MHz (README.md for its two sources): one
/// cycle is the gap of one instruction the step of the clock divided by N must stay under; the
/// highest frequency gives the shortest cycle, the strictest check. Another machine is given
/// its own.
pub const DEFAULT_CYCLE_MHZ: u64 = 3696;
/// Fixed (provenance): the chip `DEFAULT_CYCLE_MHZ` was read on, as the system names it
/// (`sysctl -n machdep.cpu.brand_string`): on another, or where it is not read, the default is
/// a trait of another machine, which the result and a warning say.
const DEFAULT_CYCLE_CHIP: &str = "Apple M2 Max";
/// The system's name of the chip, where it gives one.
const CHIP_NAME_KEY: &str = "machdep.cpu.brand_string";

/// Fixed (math): the nanoseconds of a microsecond, to read a cycle from a frequency in MHz.
const NS_PER_US: f64 = 1000.0;

/// The settings, as read.
pub struct Settings {
    /// What the frame uses.
    pub common: PairSettings,
    /// The part played.
    pub part: Part,
}

/// What the resolution `step` of a lot (the step of the clock, or the sweep of `steal` when
/// coarser) is worth on one unit of the path `path`, whose lot holds `units` units, against one
/// cycle at `cycle_mhz` (point 30 (b)): `ONE_STEP_FACTOR` resolutions
/// divided by N, which must stay under the cycle for one instruction of gap to be seen.
pub fn resolution(path: &str, units: u64, step: f64, cycle_mhz: u64) -> Value {
    let per_unit = ONE_STEP_FACTOR * step / units as f64;
    let cycle = NS_PER_US / cycle_mhz as f64;
    json!({
        "path": path,
        "units_per_lot": units,
        "resolution_ns": step,
        "one_step_factor": ONE_STEP_FACTOR,
        "resolution_per_unit_ns": per_unit,
        "cycle_ns": cycle,
        "under_one_cycle": per_unit < cycle,
    })
}

/// Every setting of the bench, its default when unset; a trial lowers the least counts of a
/// measure, and does not refuse a step of the clock too coarse for N (it writes it).
pub fn read(root: &Path, trial: bool) -> Result<Settings, Stop> {
    let (head, reference, mainline) = pair::revisions(&FRAME, root, DEFAULT_MAINLINE)?;
    let work = bench_folder(root, WORK, &given_folder(WORK)?, WORK_FOLDER)?;
    let bench_commit = pair::bench_commit(root)?;

    let all = parts::read()?;
    let part = &all.played;
    // The lots and the launches are bounded by `enough_for_a_tail` alone, with their true bound.
    let lots = whole_setting(LOTS, DEFAULT_LOTS, pair::CHECKED_BY_THE_TAIL)?;
    let warmup_least = if trial { 0 } else { LEAST_WARMUP_LOTS };
    let warmup_lots = whole_setting(WARMUP_LOTS, DEFAULT_WARMUP_LOTS, warmup_least)?;
    let executions = whole_setting(EXECUTIONS, DEFAULT_EXECUTIONS, pair::CHECKED_BY_THE_TAIL)?;
    enough_for_a_tail(lots, executions, trial)?;
    let pump_budget_ns = whole_setting(PUMP_BUDGET_NS, DEFAULT_PUMP_BUDGET_NS, 1)?;
    let cycle_mhz = whole_setting(CYCLE_MHZ, DEFAULT_CYCLE_MHZ, 1)?;
    let cycle = cycle_provenance(
        setting_text(CYCLE_MHZ)?.is_some(),
        cycle_mhz,
        &text("sysctl", &["-n", CHIP_NAME_KEY]),
    );
    if let Some(warning) = cycle["warning"].as_str() {
        eprintln!("ordonnanceur: warning: {warning}");
    }
    let control_named = setting_text(CONTROL)?;

    // The step of the clock the measured program will read, read here once for the check of N:
    // the same clock, the same machine.
    let step = clock_step_ns(clock_step_changes().map_err(Stop::Usage)?)
        .ok_or_else(|| Stop::Failed("the step of the clock was not read".into()))?;
    let resolutions: Vec<Value> = part
        .units
        .iter()
        .map(|(path, units)| {
            resolution(
                path,
                *units,
                step.max(part.read_within_ns as f64),
                cycle_mhz,
            )
        })
        .collect();
    let coarse: Vec<&Value> = resolutions
        .iter()
        .filter(|r| r["under_one_cycle"] != json!(true))
        .collect();
    if !trial && !coarse.is_empty() {
        return Err(Stop::Usage(format!(
            "N is too small for the resolution of a lot (the step of this clock, {step} ns, or the \
             sweep of `steal` when coarser): {ONE_STEP_FACTOR} resolutions divided by N must stay \
             under one cycle at {cycle_mhz} MHz; raise the units of a lot \
             of the part {} (README.md, « Réglages »): {}",
            part.part.name(),
            json!(coarse)
        )));
    }

    let same_crate = head.tree == reference.tree;
    check_task_end(
        root,
        part.part,
        (&head, &reference),
        setting_text(REFERENCE)?.is_some(),
        trial,
    )?;
    let mut differing = part.differing.clone();
    differing.extend(pair::differing(&[
        ("lots", lots, DEFAULT_LOTS),
        ("warmup", warmup_lots, DEFAULT_WARMUP_LOTS),
        ("executions", executions, DEFAULT_EXECUTIONS),
    ]));
    let variant = pair::variant_parts(part.all_paths, &part.paths, &differing, same_crate);
    let mut params = part.params.clone();
    // The part as the result names it, and the part of the measured program that plays it, apart:
    // `task-end` plays the chain of `retake`.
    params["part"] = json!(part.part.name());
    params[PROGRAM_PART] = json!(part.part.timed());
    params["lots"] = json!(lots);
    params["warmup_lots"] = json!(warmup_lots);
    params["pump_budget_ns"] = json!(pump_budget_ns);
    // Every setting of the bench by its variable, as in force: what a control of the session
    // must share with its measure, but the reference and the control's file.
    let mut by_variable = json!({
        HEAD: head.commit,
        REFERENCE: reference.commit,
        MAINLINE: mainline,
        WORK: work.folder.display().to_string(),
        CONTROL: control_named,
        LOTS: lots,
        WARMUP_LOTS: warmup_lots,
        EXECUTIONS: executions,
        PUMP_BUDGET_NS: pump_budget_ns,
        CYCLE_MHZ: cycle_mhz,
    });
    for (variable, value) in &all.by_variable {
        by_variable[variable] = value.clone();
    }
    let control = pair::control::of_the_run(
        &FRAME,
        same_crate,
        control_named.as_deref(),
        &bench_commit,
        &by_variable,
    )?;
    let mut defaults = all.defaults.clone();
    defaults["mainline"] = json!(DEFAULT_MAINLINE);
    defaults["lots"] = json!(DEFAULT_LOTS);
    defaults["warmup_lots"] = json!(DEFAULT_WARMUP_LOTS);
    defaults["executions"] = json!(DEFAULT_EXECUTIONS);
    defaults["pump_budget_ns"] = json!(DEFAULT_PUMP_BUDGET_NS);
    defaults["cycle_mhz"] = json!(DEFAULT_CYCLE_MHZ);
    let written = json!({
        "head": head.written(&FRAME),
        "reference": reference.written(&FRAME),
        "mainline": mainline,
        "same_crate_both_sides": same_crate,
        "control": control.written(),
        "settings_by_variable": by_variable,
        "work_folder": WORK,
        "executions_per_build": executions,
        "part": part.part.name(),
        "params": params,
        "cycle_mhz": cycle_mhz,
        "cycle": cycle,
        "resolution_at_the_start": resolutions,
        "defaults": defaults,
    });
    Ok(Settings {
        common: PairSettings {
            session: Session {
                bench_commit,
                head,
                reference,
                work,
            },
            executions,
            paths: part.paths.clone(),
            params,
            control,
            variant,
            written,
        },
        part: part.part,
    })
}

/// Where the frequency of one cycle comes from: `given` (the variable set) or the default,
/// read on `DEFAULT_CYCLE_CHIP`; `chip_here` the chip of this machine as the system names it,
/// or why it is not read. The default taken on another chip, or on a chip not read, is a trait
/// of another machine taken here: `warning` says it, and to give the variable.
pub fn cycle_provenance(given: bool, cycle_mhz: u64, chip_here: &Result<String, String>) -> Value {
    let warning = match (given, chip_here) {
        (true, _) => None,
        (false, Ok(chip)) if chip == DEFAULT_CYCLE_CHIP => None,
        (false, chip) => Some(format!(
            "{CYCLE_MHZ} unset: the default {cycle_mhz} MHz was read on an {DEFAULT_CYCLE_CHIP}, \
             and this chip is {}: the check of N is made at another machine's cycle; give \
             {CYCLE_MHZ}",
            match chip {
                Ok(chip) => chip.clone(),
                Err(why) => format!("not read ({why})"),
            }
        )),
    };
    json!({
        "cycle_mhz": cycle_mhz,
        "given": given,
        "default_read_on": DEFAULT_CYCLE_CHIP,
        "chip_here": match chip_here {
            Ok(chip) => json!(chip),
            Err(why) => json!({ "not_read": why }),
        },
        "warning": warning,
    })
}

/// What a run checks of its two builds before any build, by its part, whether its two builds hold
/// the same crate, whether the reference was given, and whether it is a trial.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TaskEndCheck {
    /// Not `task-end`: nothing of its own.
    NotThisPart,
    /// A measure or a control of `task-end` whose reference is not given: refused. The default
    /// reference, the merge base of the head and `develop`, is the head itself once it is merged:
    /// a control that would not say it. A trial, which decides nothing, is not refused.
    MissingReference,
    /// The control « A against A » of `task-end`: the head is the merge, its crate that of it.
    Control,
    /// The measure of `task-end`: the head as for the control, the reference's crate that of
    /// the `develop` before the merge.
    Measure,
}

/// The check of a run (amendment 34 point 34 (b)).
fn task_end_check(
    part: Part,
    same_crate: bool,
    reference_given: bool,
    trial: bool,
) -> TaskEndCheck {
    if part != Part::TaskEnd {
        TaskEndCheck::NotThisPart
    } else if !reference_given && !trial {
        TaskEndCheck::MissingReference
    } else if same_crate {
        TaskEndCheck::Control
    } else {
        TaskEndCheck::Measure
    }
}

/// The trees of `crates/t3dd_tasks` a run of `task-end` holds and must hold.
struct TaskEndTrees<'a> {
    /// The head's.
    head: &'a str,
    /// The reference's.
    reference: &'a str,
    /// At the merge of the lot, [`TASK_END_HEAD`].
    merged: &'a str,
    /// At the `develop` before it, [`TASK_END_REFERENCE`].
    before: &'a str,
}

/// Why the builds of a run of `task-end` are refused, all the reasons: the head is not a merge
/// (it has no second parent); its crate is not that of the merge of the lot; for the measure, the
/// reference's crate is not that of the `develop` before it. Empty when they are the ones point
/// 34 (b) fixes; a check other than `Control` or `Measure` asks nothing.
fn task_end_refusals(
    check: TaskEndCheck,
    head_is_a_merge: bool,
    trees: &TaskEndTrees<'_>,
) -> Vec<String> {
    let mut refusals = Vec::new();
    if !matches!(check, TaskEndCheck::Control | TaskEndCheck::Measure) {
        return refusals;
    }
    if !head_is_a_merge {
        refusals.push(format!("{HEAD} has no second parent: it is not a merge"));
    }
    if trees.head != trees.merged {
        refusals.push(format!(
            "the crate of {HEAD} is not that of the merge of tasks-fin-sans-blocage, \
             {TASK_END_HEAD}"
        ));
    }
    if check == TaskEndCheck::Measure && trees.reference != trees.before {
        refusals.push(format!(
            "the crate of {REFERENCE} is not that of the develop before the merge, \
             {TASK_END_REFERENCE}"
        ));
    }
    refusals
}

/// Refuses a run of `task-end` whose builds are not those amendment 34 point 34 (b) fixes,
/// before any build: the reference not given (but in a trial), the head not the merge of the lot,
/// the reference's crate not that of the `develop` before it.
fn check_task_end(
    root: &Path,
    part: Part,
    (head, reference): (&Revision, &Revision),
    reference_given: bool,
    trial: bool,
) -> Result<(), Stop> {
    let check = task_end_check(part, head.tree == reference.tree, reference_given, trial);
    match check {
        TaskEndCheck::NotThisPart => return Ok(()),
        TaskEndCheck::MissingReference => {
            return Err(Stop::Usage(format!(
                "{REFERENCE} must be given for the part `task-end` (amendment 34 point 34 (b)): \
                 {TASK_END_HEAD} for the control « A against A », {TASK_END_REFERENCE} for the \
                 measure; its default, the merge base of the head and develop, is the head once \
                 merged"
            )));
        }
        TaskEndCheck::Control | TaskEndCheck::Measure => {}
    }
    let head_is_a_merge = git(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{}^2", head.commit),
        ],
    )
    .is_ok();
    let tree_at = |commit: &str| {
        git(
            root,
            &["rev-parse", "--verify", &format!("{commit}:{TASKS_CRATE}")],
        )
        .map_err(|e| Stop::Usage(format!("{commit}: its {TASKS_CRATE} is not read: {e}")))
    };
    let (merged, before) = (tree_at(TASK_END_HEAD)?, tree_at(TASK_END_REFERENCE)?);
    // The frame measures one crate, `TASKS_CRATE`: the first tree of a revision is its.
    fn first(revision: &Revision) -> &str {
        revision.tree.first().map_or("", String::as_str)
    }
    let refusals = task_end_refusals(
        check,
        head_is_a_merge,
        &TaskEndTrees {
            head: first(head),
            reference: first(reference),
            merged: &merged,
            before: &before,
        },
    );
    if refusals.is_empty() {
        return Ok(());
    }
    Err(Stop::Usage(format!(
        "the builds of the part `task-end` are not those amendment 34 point 34 (b) fixes: {}",
        refusals.join("; ")
    )))
}

/// Refuses, in a measure, fewer lots kept in a launch than [`LEAST_LOTS`] or fewer launches of
/// each build than [`LEAST_EXECUTIONS`]: under them, the 99th percentile of a launch, or the
/// spread of those percentiles from one launch to the next, is not read (point 30 (e)). A trial,
/// which decides nothing, is refused only under one lot or one launch. The one check of both
/// counts, with its true bound: never a first refusal at a lesser one.
fn enough_for_a_tail(lots: u64, executions: u64, trial: bool) -> Result<(), Stop> {
    pair::enough_for_a_tail(
        &FRAME,
        (lots, executions),
        (LEAST_LOTS, LEAST_EXECUTIONS),
        trial,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1.5 steps over N is compared with one cycle.
    #[test]
    fn the_step_of_the_clock_is_read_against_one_cycle_per_unit() {
        // 24 MHz: 41.67 ns; 1.5 steps over 1 024 fires is 0.061 ns, under 0.271 ns at 3 696 MHz.
        let step = 125.0 / 3.0;
        let one_shot = resolution(parts::ONE_SHOT, 1024, step, DEFAULT_CYCLE_MHZ);
        assert_eq!(one_shot["under_one_cycle"], json!(true));
        // Over 8 fires, 7.8 ns: far over one cycle.
        let few = resolution(parts::ONE_SHOT, 8, step, DEFAULT_CYCLE_MHZ);
        assert_eq!(few["under_one_cycle"], json!(false));
        // A burst read within a sweep of 1 µs over 16 384 takes: 0.092 ns, under a cycle; within
        // 10 µs, 0.92 ns, over it.
        let swept = resolution("burst-urgent", 16_384, 1000.0, DEFAULT_CYCLE_MHZ);
        assert_eq!(swept["under_one_cycle"], json!(true));
        let coarse = resolution("burst-urgent", 16_384, 10_000.0, DEFAULT_CYCLE_MHZ);
        assert_eq!(coarse["under_one_cycle"], json!(false));
    }

    /// The default frequency taken on another chip, or on a chip not read, is said, in the
    /// result and by a warning; given, or on the chip it was read on, it is not.
    #[test]
    fn a_default_cycle_of_another_machine_is_said() {
        let warned = |given, chip: Result<&str, &str>| {
            let chip = chip.map(str::to_owned).map_err(str::to_owned);
            cycle_provenance(given, DEFAULT_CYCLE_MHZ, &chip)["warning"].is_string()
        };
        assert!(!warned(false, Ok("Apple M2 Max")));
        assert!(warned(false, Ok("Apple M4 Pro")));
        assert!(warned(false, Err("sysctl: unknown oid")));
        assert!(!warned(true, Ok("Apple M4 Pro")));
        let written = cycle_provenance(false, DEFAULT_CYCLE_MHZ, &Ok("Apple M4 Pro".to_owned()));
        assert_eq!(written["default_read_on"], json!("Apple M2 Max"));
        assert_eq!(written["chip_here"], json!("Apple M4 Pro"));
    }

    /// The check of a run of `task-end` by its part, its crates, its reference given and a
    /// trial: a measure or a control without a reference given is refused, never played as a
    /// control that would not say it; a trial is not.
    #[test]
    fn the_check_of_the_end_of_a_task_follows_the_run() {
        use TaskEndCheck::{Control, Measure, MissingReference, NotThisPart};
        for (same_crate, given, trial) in [(true, true, false), (false, false, true)] {
            assert_eq!(
                task_end_check(Part::Retake, same_crate, given, trial),
                NotThisPart
            );
        }
        assert_eq!(
            task_end_check(Part::TaskEnd, true, false, false),
            MissingReference
        );
        assert_eq!(
            task_end_check(Part::TaskEnd, false, false, false),
            MissingReference
        );
        assert_eq!(task_end_check(Part::TaskEnd, true, false, true), Control);
        assert_eq!(task_end_check(Part::TaskEnd, true, true, false), Control);
        assert_eq!(task_end_check(Part::TaskEnd, false, true, false), Measure);
    }

    /// The builds of `task-end` are those point 34 (b) fixes, every reason said; the control
    /// does not read the reference.
    #[test]
    fn the_end_of_a_task_is_measured_on_its_fixed_crates() {
        let trees = |head, reference| TaskEndTrees {
            head,
            reference,
            merged: "m",
            before: "b",
        };
        assert!(task_end_refusals(TaskEndCheck::Measure, true, &trees("m", "b")).is_empty());
        assert!(task_end_refusals(TaskEndCheck::Control, true, &trees("m", "m")).is_empty());
        assert!(task_end_refusals(TaskEndCheck::NotThisPart, false, &trees("x", "y")).is_empty());
        assert_eq!(
            task_end_refusals(TaskEndCheck::Measure, false, &trees("x", "y")).len(),
            3
        );
        let one = task_end_refusals(TaskEndCheck::Measure, true, &trees("m", "m"));
        assert!(one.len() == 1 && one[0].contains(REFERENCE), "{one:?}");
        let head = task_end_refusals(TaskEndCheck::Control, true, &trees("b", "b"));
        assert!(
            head.len() == 1 && head[0].contains(TASK_END_HEAD),
            "{head:?}"
        );
    }

    /// Under 100 lots kept in a launch or 4 launches of each build, a measure is refused at the
    /// start: its tail would not be read; a trial is not.
    #[test]
    fn too_few_lots_or_launches_for_a_tail_are_refused() {
        assert!(enough_for_a_tail(100, 4, false).is_ok());
        assert!(matches!(
            enough_for_a_tail(99, 4, false),
            Err(Stop::Usage(_))
        ));
        assert!(matches!(
            enough_for_a_tail(100, 3, false),
            Err(Stop::Usage(_))
        ));
        assert!(enough_for_a_tail(1, 1, true).is_ok());
        // Zero is refused once, by the true bound: of a measure, of a trial.
        let said = |lots, executions, trial| match enough_for_a_tail(lots, executions, trial) {
            Err(Stop::Usage(message)) => message,
            _ => String::new(),
        };
        assert!(said(0, 4, false).contains("at least 100 in a measure, not 0"));
        assert!(said(100, 0, false).contains("at least 4 in a measure, not 0"));
        assert!(said(0, 1, true).contains("at least 1 in a trial, not 0"));
        assert!(said(1, 0, true).contains("at least 1 in a trial, not 0"));
    }
}
