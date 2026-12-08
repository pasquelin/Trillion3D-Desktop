//! The settings of the bench: each one a variable with a default, but the head, which a run must
//! name; read and checked before the lock and the build (README.md, « Réglages »). The machine
//! side's own settings are `bench-runner`'s.

use bench_runner::pair::{self, Control, Session};
use bench_runner::{Stop, bench_folder, given_folder, known_names_in, setting_text, whole_setting};
use serde_json::{Value, json};
use std::path::Path;

use crate::copies::FRAME;

/// The revision of the build under test (bench.gpu_plan.head): no default, a run names it.
pub const HEAD: &str = "T3DD_GPU_PLAN_HEAD";
/// The revision of the reference (bench.gpu_plan.reference).
pub const REFERENCE: &str = "T3DD_GPU_PLAN_REFERENCE";
/// The branch the reference is read from (bench.gpu_plan.mainline).
pub const MAINLINE: &str = "T3DD_GPU_PLAN_MAINLINE";
/// The folder of the copies and their builds (bench.gpu_plan.work).
pub const WORK: &str = "T3DD_GPU_PLAN_WORK";
/// The result file of the control « A against A » of the session (bench.gpu_plan.control): no
/// default; read by a measure whose two builds hold different crates
/// (`bench_runner::pair::Control`).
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
pub const LOTS: &str = "T3DD_GPU_PLAN_LOTS";
/// The lots of warm-up (bench.gpu_plan.warmup_lots).
const WARMUP_LOTS: &str = "T3DD_GPU_PLAN_WARMUP_LOTS";
/// The launches of each build (bench.gpu_plan.executions).
pub const EXECUTIONS: &str = "T3DD_GPU_PLAN_EXECUTIONS";
/// The most the wait for the value of an image lasts (bench.gpu_plan.wait_limit_ms).
const WAIT_LIMIT_MS: &str = "T3DD_GPU_PLAN_WAIT_LIMIT_MS";
/// The bench's own folder in the work folder.
pub const WORK_FOLDER: &str = "t3dd-gpu-plan";
/// The shapes of an image, in the order a launch plays them: the names of the measured program
/// (`timed/src/image.rs`, `Shape::name`).
pub const SHAPE_NAMES: &[&str] = &["plain", "kept"];
/// The stages of a shape whose time is read: each shape gives one path per stage,
/// `<shape>-<stage>`.
pub const STAGES: &[&str] = &["plan", "parts", "submit"];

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

/// The settings, as read.
pub struct Settings {
    /// The bench's commit, the head, the reference and the work folder.
    pub session: Session,
    /// The launches of each build.
    pub executions: u64,
    /// The paths played, in the order the measured program plays them.
    pub paths: Vec<String>,
    /// The control of the session: this run, or the one a measure read.
    pub control: Control,
    /// What each launch of the measured program is given (`--params`), but the changes of the
    /// clock, which the machine side reads.
    pub params: Value,
    /// The result file's name beyond the published one (`bench_runner::pair::variant_parts`).
    pub variant: Vec<String>,
    written: Value,
}

/// The paths of `shapes`: one per shape and per stage, in the order of the measured program.
pub fn paths_of(shapes: &[String]) -> Vec<String> {
    shapes
        .iter()
        .flat_map(|shape| STAGES.iter().map(move |stage| format!("{shape}-{stage}")))
        .collect()
}

/// Fixed (structure): the thread of the measured program, attached to its scheduler beside the
/// parts, busy while they run.
const PROGRAM_THREADS: u64 = 1;

/// Refuses parts that do not divide the bands, or more busy threads — the parts and the thread
/// of the measured program — than the units the system lets this process run on, `units`: the
/// plan shares equal bands in as many blocks as parts only when they divide them, and a thread
/// that waits for a core measures the system (DEC-148: the units read, never assumed). The
/// measured program checks the units again on the topology it reads at each launch.
fn parts_fit(bands: u64, parts: u64, units: u64) -> Result<(), Stop> {
    if !bands.is_multiple_of(parts) {
        return Err(Stop::Usage(format!(
            "{PARTS} ({parts}) must divide {BANDS} ({bands}): the plan shares equal bands in as \
             many blocks as parts only then, which each image of the bench checks"
        )));
    }
    let busy = parts.saturating_add(PROGRAM_THREADS);
    if busy > units {
        return Err(Stop::Usage(format!(
            "{PARTS} ({parts}): {busy} busy threads (the parts and the thread of the measured \
             program) on a machine that lets this process run on {units} units; lower it"
        )));
    }
    Ok(())
}

/// The units the system lets this process run on, when it says them: otherwise the check at the
/// start is passed over, the measured program checking the units again on the topology it reads
/// at each launch.
fn units() -> Option<u64> {
    std::thread::available_parallelism()
        .ok()
        .map(|n| u64::try_from(n.get()).unwrap_or(u64::MAX))
}

/// Every setting of the bench, its default when unset; a trial lowers the least counts of a
/// measure.
pub fn read(root: &Path, trial: bool) -> Result<Settings, Stop> {
    let (head, reference, mainline) = pair::revisions(&FRAME, root, DEFAULT_MAINLINE)?;
    let work = bench_folder(root, WORK, &given_folder(WORK)?, WORK_FOLDER)?;
    let bench_commit = pair::bench_commit(root)?;

    // In the order of the measured program, each once.
    let given = known_names_in(&setting_text, SHAPES, SHAPE_NAMES)?;
    let shapes: Vec<String> = SHAPE_NAMES
        .iter()
        .filter(|name| given.iter().any(|g| g == *name))
        .map(|name| (*name).to_owned())
        .collect();
    let bands = whole_setting(BANDS, DEFAULT_BANDS, LEAST_BANDS)?;
    let parts = whole_setting(PARTS, DEFAULT_PARTS, LEAST_PARTS)?;
    parts_fit(bands, parts, units().unwrap_or(u64::MAX))?;
    let images = whole_setting(IMAGES, DEFAULT_IMAGES, LEAST_IMAGES)?;
    // The lots and the launches are bounded by `enough_for_a_tail` alone, with their true bound.
    let lots = whole_setting(LOTS, DEFAULT_LOTS, pair::CHECKED_BY_THE_TAIL)?;
    let warmup_least = if trial { 0 } else { LEAST_WARMUP_LOTS };
    let warmup_lots = whole_setting(WARMUP_LOTS, DEFAULT_WARMUP_LOTS, warmup_least)?;
    let executions = whole_setting(EXECUTIONS, DEFAULT_EXECUTIONS, pair::CHECKED_BY_THE_TAIL)?;
    enough_for_a_tail(lots, executions, trial)?;
    let wait_limit_ms = whole_setting(WAIT_LIMIT_MS, DEFAULT_WAIT_LIMIT_MS, LEAST_WAIT_LIMIT_MS)?;
    let control_named = setting_text(CONTROL)?;

    let same_crate = head.tree == reference.tree;
    let variant = pair::variant_parts(
        shapes.len() == SHAPE_NAMES.len(),
        &shapes,
        &pair::differing(&[
            ("bands", bands, DEFAULT_BANDS),
            ("parts", parts, DEFAULT_PARTS),
            ("images", images, DEFAULT_IMAGES),
            ("lots", lots, DEFAULT_LOTS),
            ("warmup", warmup_lots, DEFAULT_WARMUP_LOTS),
            ("executions", executions, DEFAULT_EXECUTIONS),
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
    let control = pair::control::of_the_run(
        &FRAME,
        same_crate,
        control_named.as_deref(),
        &bench_commit,
        &by_variable,
    )?;
    let written = json!({
        "head": head.written(&FRAME),
        "reference": reference.written(&FRAME),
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
        session: Session {
            bench_commit,
            head,
            reference,
            work,
        },
        executions,
        paths: paths_of(&shapes),
        params,
        control,
        variant,
        written,
    })
}

/// Refuses, in a measure, fewer lots kept in a launch than [`LEAST_LOTS`] or fewer launches of
/// each build than [`LEAST_EXECUTIONS`]: under them, the 99th percentile of a launch, or the
/// spread of those percentiles from one launch to the next, is not read. A trial, which decides
/// nothing, is refused only under one lot or one launch. The one check of both counts, with its
/// true bound.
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

    /// Parts that do not divide the bands, or more busy threads than units, are refused.
    #[test]
    fn parts_that_do_not_fit_are_refused() {
        assert!(parts_fit(64, 8, 12).is_ok());
        assert!(matches!(parts_fit(64, 7, 12), Err(Stop::Usage(_))));
        assert!(matches!(parts_fit(64, 8, 8), Err(Stop::Usage(_))));
        assert!(parts_fit(64, 8, 9).is_ok());
    }

    /// Each shape gives a path per stage, in the order of the measured program.
    #[test]
    fn each_shape_gives_a_path_per_stage() {
        let shapes = vec!["plain".to_owned(), "kept".to_owned()];
        assert_eq!(
            paths_of(&shapes),
            vec![
                "plain-plan",
                "plain-parts",
                "plain-submit",
                "kept-plan",
                "kept-parts",
                "kept-submit"
            ]
        );
    }
}
