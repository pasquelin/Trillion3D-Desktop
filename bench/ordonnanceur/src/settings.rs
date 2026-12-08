//! The settings of the bench: each one a variable with a default, but the head, which a run must
//! name; read and checked before the lock and the build (README.md, « Réglages »). The settings
//! of each part are in `parts.rs`. The machine side's own settings are `bench-runner`'s.

use bench_runner::pair::{self, CONTROL_PART, Control, Revision};
use bench_runner::{
    ONE_STEP_FACTOR, Resolved, Stop, bench_folder, clock_step_changes, clock_step_ns, given_folder,
    setting_text, text, whole_setting,
};
use serde_json::{Value, json};
use std::path::Path;

use crate::copies::FRAME;
use crate::parts::{self, Part};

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
    /// The bench's commit: the tree of both copies, and the commit a control must have run at.
    pub bench_commit: String,
    pub head: Revision,
    pub reference: Revision,
    /// The bench's own folder in the work folder, resolved and outside the repository.
    pub work: Resolved,
    /// The launches of each build.
    pub executions: u64,
    /// The part played.
    pub part: Part,
    /// The paths played, in the order the measured program plays them.
    pub paths: Vec<String>,
    /// The control of the session: this run, or the one a measure read.
    pub control: Control,
    /// What each launch of the measured program is given (`--params`), but the changes of the
    /// clock, which the machine side reads.
    pub params: Value,
    /// The result file's name beyond the published one (`variant_parts`).
    pub variant: Vec<String>,
    written: Value,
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

/// What the result file of a run adds to the published name of its part: the paths played, when
/// not all; then each setting of the part that changes the figures and differs from its default;
/// then [`CONTROL_PART`] for a control (`same_crate`), so that neither another measure nor the
/// control of a session takes the published name.
pub fn variant_parts(
    all_paths: bool,
    paths: &[String],
    differing: &[String],
    same_crate: bool,
) -> Vec<String> {
    let mut out = Vec::new();
    if !all_paths {
        out.push(paths.join("+"));
    }
    out.extend(differing.iter().cloned());
    if same_crate {
        out.push(CONTROL_PART.to_owned());
    }
    out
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
    let lots = whole_setting(LOTS, DEFAULT_LOTS, 0)?;
    let warmup_least = if trial { 0 } else { LEAST_WARMUP_LOTS };
    let warmup_lots = whole_setting(WARMUP_LOTS, DEFAULT_WARMUP_LOTS, warmup_least)?;
    let executions = whole_setting(EXECUTIONS, DEFAULT_EXECUTIONS, 0)?;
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
    let variant = variant_parts(part.all_paths, &part.paths, &part.differing, same_crate);
    let mut params = part.params.clone();
    params["part"] = json!(part.part.name());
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
        bench_commit,
        head,
        reference,
        work,
        executions,
        part: part.part,
        paths: part.paths.clone(),
        params,
        control,
        variant,
        written,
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

impl Settings {
    /// The settings as the result writes them.
    pub fn written(&self) -> Value {
        self.written.clone()
    }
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

    #[test]
    fn a_variant_never_takes_the_published_name() {
        let all: Vec<String> = parts::FIRE.iter().map(|p| (*p).to_owned()).collect();
        assert!(variant_parts(true, &all, &[], false).is_empty());
        assert_eq!(
            variant_parts(
                false,
                &["one-shot".to_owned()],
                &["timers".to_owned()],
                false
            ),
            vec!["one-shot".to_owned(), "timers".to_owned()]
        );
        assert_eq!(
            variant_parts(true, &all, &[], true),
            vec!["control".to_owned()]
        );
    }
}
