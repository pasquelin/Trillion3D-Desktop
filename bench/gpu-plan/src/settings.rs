//! The settings of the bench: each one a variable with a default, but the head, which a run must
//! name; read and checked before the lock and the build (README.md, « Réglages »). The machine
//! side's own settings are `bench-runner`'s.

use bench_runner::{
    MachineSettings, Resolved, Stop, bench_folder, git, given_folder, known_names_in,
    machine_facts, setting_text, utc_now, whole_setting,
};
use serde_json::{Value, json};
use std::path::Path;

use crate::copies::GPU_CRATE;
use crate::rules::{Control, Measure};

/// The revision of the build under test (bench.gpu_plan.head): no default, a run names it.
pub const HEAD: &str = "T3DD_GPU_PLAN_HEAD";
/// The revision of the reference (bench.gpu_plan.reference).
pub const REFERENCE: &str = "T3DD_GPU_PLAN_REFERENCE";
/// The branch the reference is read from (bench.gpu_plan.mainline).
pub const MAINLINE: &str = "T3DD_GPU_PLAN_MAINLINE";
/// The folder of the copies and their builds (bench.gpu_plan.work).
pub const WORK: &str = "T3DD_GPU_PLAN_WORK";
/// The result file of the control « A against A » of the session (bench.gpu_plan.control): no
/// default; read by a measure whose two builds hold different crates (`rules::Control`).
pub const CONTROL: &str = "T3DD_GPU_PLAN_CONTROL";
/// The shapes of an image played (bench.gpu_plan.shapes).
const SHAPES: &str = "T3DD_GPU_PLAN_SHAPES";
/// The bands of an image (bench.gpu_plan.bands).
const BANDS: &str = "T3DD_GPU_PLAN_BANDS";
/// The parts an image is encoded in (bench.gpu_plan.parts).
const PARTS: &str = "T3DD_GPU_PLAN_PARTS";
/// R, the images of a lot (bench.gpu_plan.images).
const IMAGES: &str = "T3DD_GPU_PLAN_IMAGES";
/// The lots kept in a launch (bench.gpu_plan.lots).
const LOTS: &str = "T3DD_GPU_PLAN_LOTS";
/// The lots of warm-up (bench.gpu_plan.warmup_lots).
const WARMUP_LOTS: &str = "T3DD_GPU_PLAN_WARMUP_LOTS";
/// The launches of each build (bench.gpu_plan.executions).
const EXECUTIONS: &str = "T3DD_GPU_PLAN_EXECUTIONS";
/// The most the wait for the value of an image lasts (bench.gpu_plan.wait_limit_ms).
const WAIT_LIMIT_MS: &str = "T3DD_GPU_PLAN_WAIT_LIMIT_MS";
/// The bench's own folder in the work folder.
pub const WORK_FOLDER: &str = "t3dd-gpu-plan";
/// The part of the name of the result file of a control « A against A » (the two builds hold the
/// same crate): never the published name, which its measure takes.
const CONTROL_PART: &str = "control";

/// The shapes of an image, in the order a launch plays them: the names of the measured program
/// (`timed/src/image.rs`, `Shape::name`).
pub const SHAPE_NAMES: &[&str] = &["plain", "kept"];
/// The stages of a shape whose time is read: each shape gives one path per stage,
/// `<shape>-<stage>`.
pub const STAGES: &[&str] = &["plan", "parts"];

/// Setting default (bench.gpu_plan.mainline): the branch the lots of the engine start from and
/// merge into. The reference is the last commit of it the head took (their merge base).
pub const DEFAULT_MAINLINE: &str = "develop";
/// Setting default (bench.gpu_plan.bands): the bands of an image, 64: the image the design names
/// for this bench (docs/design/gpu.md, amendment 34, line 7 (c)).
pub const DEFAULT_BANDS: u64 = 64;
/// Setting bound (bench.gpu_plan.bands): one band at least.
pub const LEAST_BANDS: u64 = 1;
/// Setting default (bench.gpu_plan.parts): the parts an image is encoded in, 8: those the design
/// names (amendment 34, line 7 (c)); a default of the bench, no trait of a machine (DEC-148). The
/// measured program reads the units of the machine at each launch and refuses more busy threads
/// than it has; a run sets its own count.
pub const DEFAULT_PARTS: u64 = 8;
/// Setting bound (bench.gpu_plan.parts): one part at least.
pub const LEAST_PARTS: u64 = 1;
/// Setting default (bench.gpu_plan.images): R, the images of a lot, 16: the value of a lot is the
/// mean of 16 plans, so that the spread of one plan to the next is divided down before the lots
/// are compared, and a lot of the two shapes stays a few milliseconds.
pub const DEFAULT_IMAGES: u64 = 16;
/// Setting bound (bench.gpu_plan.images): one image at least in a lot.
pub const LEAST_IMAGES: u64 = 1;
/// Setting default (bench.gpu_plan.lots): the lots kept in a launch, for each path, 500: the 1 %
/// slowest of a launch, which its 99th percentile reads, hold five lots.
pub const DEFAULT_LOTS: u64 = 500;
/// Setting bound (bench.gpu_plan.lots): 100 lots kept at least in a launch of a measure, a bound
/// of structure: the 99th percentile is read in each launch, and a lot at least must lie past it.
pub const LEAST_LOTS: u64 = 100;
/// Setting default (bench.gpu_plan.warmup_lots): the lots played first and set aside, for each
/// shape of each launch, 50: a tenth of the lots kept; the cases, the reserves and the caches are
/// warm well before.
pub const DEFAULT_WARMUP_LOTS: u64 = 50;
/// Setting bound (bench.gpu_plan.warmup_lots): one lot at least set aside in a measure.
pub const LEAST_WARMUP_LOTS: u64 = 1;
/// Setting default (bench.gpu_plan.executions): the launches of each build, 10: the same number
/// for both, in turn; the median of several runs (rule of measure 5).
pub const DEFAULT_EXECUTIONS: u64 = 10;
/// Setting bound (bench.gpu_plan.executions): four launches at least of each build in a measure,
/// a bound of structure: the 99th percentiles of the launches are compared by their median and
/// their interquartile range, whose quartiles fall between distinct values only from four of
/// them.
pub const LEAST_EXECUTIONS: u64 = 4;
/// Setting default (bench.gpu_plan.wait_limit_ms): the most the wait for the value of an image
/// lasts, 10 s: far past what the reference backend takes for a few fills; past it, the launch
/// stops, never hangs.
pub const DEFAULT_WAIT_LIMIT_MS: u64 = 10_000;
/// Setting bound (bench.gpu_plan.wait_limit_ms): one millisecond at least.
pub const LEAST_WAIT_LIMIT_MS: u64 = 1;

/// A revision named, and the commit it is.
#[derive(Clone, Debug)]
pub struct Revision {
    /// As given, or as the default rule found it.
    pub named: String,
    /// The commit.
    pub commit: String,
    /// The tree of `crates/t3dd_gpu` at that commit.
    pub gpu_tree: String,
}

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

/// The reading of a revision for the setting `name`: the commit, and the tree of the crate
/// measured there; refused when either is not in this repository.
fn revision(root: &Path, name: &str, named: &str) -> Result<Revision, Stop> {
    let commit = git(
        root,
        &["rev-parse", "--verify", &format!("{named}^{{commit}}")],
    )
    .map_err(|e| Stop::Usage(format!("{name}: '{named}' is not a commit here: {e}")))?;
    let gpu_tree = git(
        root,
        &["rev-parse", "--verify", &format!("{commit}:{GPU_CRATE}")],
    )
    .map_err(|e| Stop::Usage(format!("{name}: '{named}' has no {GPU_CRATE}: {e}")))?;
    Ok(Revision {
        named: named.to_owned(),
        commit,
        gpu_tree,
    })
}

/// What the result file of a run adds to its published name: the shapes played, when not all;
/// then each setting that changes the figures and differs from its default, as `<name><value>`;
/// then [`CONTROL_PART`] for a control (`same_crate`), so that neither another measure nor the
/// control of a session takes the published name.
pub fn variant_parts(shapes: &[String], differing: &[String], same_crate: bool) -> Vec<String> {
    let mut out = Vec::new();
    if shapes.len() != SHAPE_NAMES.len() {
        out.push(shapes.join("+"));
    }
    out.extend(differing.iter().cloned());
    if same_crate {
        out.push(CONTROL_PART.to_owned());
    }
    out
}

/// The paths of `shapes`: one per shape and per stage, in the order of the measured program.
pub fn paths_of(shapes: &[String]) -> Vec<String> {
    shapes
        .iter()
        .flat_map(|shape| STAGES.iter().map(move |stage| format!("{shape}-{stage}")))
        .collect()
}

/// The settings that change the figures and differ from their defaults, as the name of a result
/// writes them.
fn differing(values: &[(&str, u64, u64)]) -> Vec<String> {
    values
        .iter()
        .filter(|(_, value, default)| value != default)
        .map(|(name, value, _)| format!("{name}{value}"))
        .collect()
}

/// Every setting of the bench, its default when unset; a trial lowers the least counts of a
/// measure.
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
    let bench_commit = bench_commit(root)?;

    // In the order of the measured program, each once.
    let given = known_names_in(&setting_text, SHAPES, SHAPE_NAMES)?;
    let shapes: Vec<String> = SHAPE_NAMES
        .iter()
        .filter(|name| given.iter().any(|g| g == *name))
        .map(|name| (*name).to_owned())
        .collect();
    let bands = whole_setting(BANDS, DEFAULT_BANDS, LEAST_BANDS)?;
    let parts = whole_setting(PARTS, DEFAULT_PARTS, LEAST_PARTS)?;
    let images = whole_setting(IMAGES, DEFAULT_IMAGES, LEAST_IMAGES)?;
    // The lots and the launches are bounded by `enough_for_a_tail` alone, with their true bound.
    let lots = whole_setting(LOTS, DEFAULT_LOTS, 0)?;
    let warmup_least = if trial { 0 } else { LEAST_WARMUP_LOTS };
    let warmup_lots = whole_setting(WARMUP_LOTS, DEFAULT_WARMUP_LOTS, warmup_least)?;
    let executions = whole_setting(EXECUTIONS, DEFAULT_EXECUTIONS, 0)?;
    enough_for_a_tail(lots, executions, trial)?;
    let wait_limit_ms = whole_setting(WAIT_LIMIT_MS, DEFAULT_WAIT_LIMIT_MS, LEAST_WAIT_LIMIT_MS)?;
    let control_named = setting_text(CONTROL)?;

    let same_crate = head.gpu_tree == reference.gpu_tree;
    let variant = variant_parts(
        &shapes,
        &differing(&[
            ("bands", bands, DEFAULT_BANDS),
            ("parts", parts, DEFAULT_PARTS),
            ("images", images, DEFAULT_IMAGES),
        ]),
        same_crate,
    );
    let params = json!({
        "shapes": shapes,
        "bands": bands,
        "parts": parts,
        "images": images,
        "lots": lots,
        "warmup_lots": warmup_lots,
        "wait_limit_ms": wait_limit_ms,
    });
    let written_revision = |r: &Revision| {
        json!({
            "named": r.named,
            "commit": r.commit,
            "t3dd_gpu_tree": r.gpu_tree,
        })
    };
    // Every setting of the bench by its variable, as in force: what a control of the session
    // must share with its measure, but the reference and the control's file.
    let by_variable = json!({
        HEAD: head.commit,
        REFERENCE: reference.commit,
        MAINLINE: mainline,
        WORK: work.folder.display().to_string(),
        CONTROL: control_named,
        SHAPES: shapes.join(","),
        BANDS: bands,
        PARTS: parts,
        IMAGES: images,
        LOTS: lots,
        WARMUP_LOTS: warmup_lots,
        EXECUTIONS: executions,
        WAIT_LIMIT_MS: wait_limit_ms,
    });
    let control = if same_crate {
        Control::ThisRun
    } else {
        read_control(control_named.as_deref(), &bench_commit, &by_variable)?
    };
    if let Some(because) = control.missing_because() {
        eprintln!(
            "gpu-plan: warning: no passed control « A against A » ({because}); this measure will \
             decide nothing (issue 3)"
        );
    }
    let written = json!({
        "head": written_revision(&head),
        "reference": written_revision(&reference),
        "mainline": mainline,
        "same_crate_both_sides": same_crate,
        "control": control.written(),
        "settings_by_variable": by_variable,
        "work_folder": WORK,
        "executions_per_build": executions,
        "params": params,
        "defaults": {
            "mainline": DEFAULT_MAINLINE,
            "shapes": SHAPE_NAMES,
            "bands": DEFAULT_BANDS,
            "parts": DEFAULT_PARTS,
            "images": DEFAULT_IMAGES,
            "lots": DEFAULT_LOTS,
            "warmup_lots": DEFAULT_WARMUP_LOTS,
            "executions": DEFAULT_EXECUTIONS,
            "wait_limit_ms": DEFAULT_WAIT_LIMIT_MS,
        },
    });
    Ok(Settings {
        bench_commit,
        head,
        reference,
        work,
        executions,
        paths: paths_of(&shapes),
        params,
        control,
        variant,
        written,
    })
}

/// The commit of the repository at `root` now: the bench's commit.
pub fn bench_commit(root: &Path) -> Result<String, Stop> {
    git(root, &["rev-parse", "--verify", "HEAD^{commit}"])
        .map_err(|e| Stop::Failed(format!("the bench's commit: {e}")))
}

/// Stops the bench when its commit read again after the machine's lock, `now`, is not the one
/// read with the settings, `at_start`: the copies are made of `at_start`, the result's envelope
/// writes the commit of the lock, and a control is judged on it; the two must be one.
pub fn still_the_bench_commit(at_start: &str, now: &str) -> Result<(), Stop> {
    if at_start == now {
        return Ok(());
    }
    Err(Stop::Failed(format!(
        "the bench's commit changed between its settings ({at_start}) and the machine's lock \
         ({now}): no commit in the measured tree during a session; run it again"
    )))
}

/// Refuses, in a measure, fewer lots kept in a launch than [`LEAST_LOTS`] or fewer launches of
/// each build than [`LEAST_EXECUTIONS`]: under them, the 99th percentile of a launch, or the
/// spread of those percentiles from one launch to the next, is not read. A trial, which decides
/// nothing, is refused only under one lot or one launch. The one check of both counts, with its
/// true bound.
fn enough_for_a_tail(lots: u64, executions: u64, trial: bool) -> Result<(), Stop> {
    let (least_lots, least_executions, what) = if trial {
        (1, 1, "a trial")
    } else {
        (LEAST_LOTS, LEAST_EXECUTIONS, "a measure")
    };
    if lots < least_lots {
        return Err(Stop::Usage(format!(
            "{LOTS} must be at least {least_lots} in {what}, not {lots}: the 99th percentile of \
             a launch of a measure needs a lot past it"
        )));
    }
    if executions < least_executions {
        return Err(Stop::Usage(format!(
            "{EXECUTIONS} must be at least {least_executions} in {what}, not {executions}: the \
             quartiles of the 99th percentiles of the launches of a measure need four of them"
        )));
    }
    Ok(())
}

/// The control of a measure: the result file `named` (relative to the current folder, as
/// `--output`), read and judged against the measure: the commit of the bench `bench_commit`, its
/// settings `by_variable`, those of the machine side in force, the machine it runs on and the day
/// of today (UTC). Missing, unread, or not serving: the measure decides nothing.
fn read_control(
    named: Option<&str>,
    bench_commit: &str,
    by_variable: &Value,
) -> Result<Control, Stop> {
    let Some(named) = named else {
        return Ok(Control::unset());
    };
    let file = std::env::current_dir()
        .map_err(|e| Stop::Usage(e.to_string()))?
        .join(named);
    let read = std::fs::read_to_string(&file)
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str::<Value>(&text).map_err(|e| e.to_string()))
        .map_err(|e| format!("{}: {e}", file.display()));
    let envelope = match read {
        Ok(envelope) => envelope,
        Err(why) => {
            return Ok(Control::Missing {
                file: Some(named.to_owned()),
                why: vec![format!("it could not be read: {why}")],
            });
        }
    };
    let measure = Measure {
        commit: bench_commit,
        settings: by_variable,
        machine: &MachineSettings::from_environment()?.to_json(),
        machine_facts: &machine_facts(),
        now: &utc_now()?,
    };
    Ok(Control::judged(named, &envelope, &measure))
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

    /// A commit in the measured tree between the settings and the lock stops the bench.
    #[test]
    fn a_bench_commit_that_moved_before_the_lock_stops_the_bench() {
        assert!(still_the_bench_commit("a", "a").is_ok());
        assert!(matches!(
            still_the_bench_commit("a", "b"),
            Err(Stop::Failed(_))
        ));
    }

    /// Under 100 lots kept in a launch or 4 launches of each build, a measure is refused at the
    /// start; a trial is not.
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
        assert!(matches!(enough_for_a_tail(0, 1, true), Err(Stop::Usage(_))));
    }

    #[test]
    fn a_variant_never_takes_the_published_name() {
        let all: Vec<String> = SHAPE_NAMES.iter().map(|s| (*s).to_owned()).collect();
        assert!(variant_parts(&all, &[], false).is_empty());
        assert_eq!(
            variant_parts(&["kept".to_owned()], &["parts4".to_owned()], false),
            vec!["kept".to_owned(), "parts4".to_owned()]
        );
        assert_eq!(variant_parts(&all, &[], true), vec!["control".to_owned()]);
        assert_eq!(
            differing(&[("parts", 4, DEFAULT_PARTS), ("bands", 64, DEFAULT_BANDS)]),
            vec!["parts4".to_owned()]
        );
    }

    /// Each shape gives a path per stage, in the order of the measured program.
    #[test]
    fn each_shape_gives_a_path_per_stage() {
        let shapes = vec!["plain".to_owned(), "kept".to_owned()];
        assert_eq!(
            paths_of(&shapes),
            vec!["plain-plan", "plain-parts", "kept-plan", "kept-parts"]
        );
    }
}
