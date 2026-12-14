//! The settings of the bench: each one a variable with a default, but the head, which a run must
//! name; read and checked before the lock and the build (README.md, « Réglages »). The machine
//! side's own settings are `bench-runner`'s.

use bench_runner::pair::{self, Counts, PairSettings, Session};
use bench_runner::{Stop, known_names_in, setting_text, whole_setting};
use serde_json::json;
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
pub const WARMUP_LOTS: &str = "T3DD_GPU_PLAN_WARMUP_LOTS";
/// The launches of each build (bench.gpu_plan.executions).
pub const EXECUTIONS: &str = "T3DD_GPU_PLAN_EXECUTIONS";
/// The most the wait for the value of an image lasts (bench.gpu_plan.wait_limit_ms).
const WAIT_LIMIT_MS: &str = "T3DD_GPU_PLAN_WAIT_LIMIT_MS";
/// The shapes of an image, in the order a launch plays them: the names of the measured program
/// (`timed/src/image.rs`, `Shape::name`).
pub const SHAPE_NAMES: &[&str] = &["plain", "kept"];
/// The stages of a shape whose time is read: each shape gives one path per stage,
/// `<shape>-<stage>`.
pub const STAGES: &[&str] = &["plan", "parts", "submit"];

/// Setting default (bench.gpu_plan.bands): the bands of an image, 64: the image the design names
/// for this bench (docs/design/gpu.md, amendment 34, line 7 (c)).
pub const DEFAULT_BANDS: u64 = 64;
/// Setting default (bench.gpu_plan.parts): the parts an image is encoded in, 8: those the design
/// names (amendment 34, line 7 (c)); a default of the bench, no trait of a machine (DEC-148). The
/// measured program reads the units of the machine at each launch and refuses more busy threads
/// than it has; a run sets its own count.
pub const DEFAULT_PARTS: u64 = 8;
/// Setting default (bench.gpu_plan.images): R, the images of a lot, 16: the value of a lot is the
/// mean of 16 plans, so that the spread of one plan to the next is divided down before the lots
/// are compared, and a lot of the two shapes stays a few milliseconds.
pub const DEFAULT_IMAGES: u64 = 16;
/// Setting default (bench.gpu_plan.lots): the lots kept in a launch, for each path, 500: the 1 %
/// slowest of a launch, which its 99th percentile reads, hold five lots.
pub const DEFAULT_LOTS: u64 = 500;
/// Setting default (bench.gpu_plan.warmup_lots): the lots played first and set aside, for each
/// shape of each launch, 50: a tenth of the lots kept; the cases, the reserves and the caches are
/// warm well before.
pub const DEFAULT_WARMUP_LOTS: u64 = 50;
/// Setting default (bench.gpu_plan.wait_limit_ms): the most the wait for the value of an image
/// lasts, 10 s: far past what the reference backend takes for a few fills; past it, the launch
/// stops, never hangs.
pub const DEFAULT_WAIT_LIMIT_MS: u64 = 10_000;

/// The paths of `shapes`: one per shape and per stage, in the order of the measured program.
fn paths_of(shapes: &[String]) -> Vec<String> {
    shapes
        .iter()
        .flat_map(|shape| STAGES.iter().map(move |stage| format!("{shape}-{stage}")))
        .collect()
}

/// Refuses parts that do not divide the bands, or more busy threads than units
/// (`bench_runner::pair::parts_fit`).
fn parts_fit(bands: u64, parts: u64, units: u64) -> Result<(), Stop> {
    pair::parts_fit((BANDS, bands), (PARTS, parts), units)
}

/// Every setting of the bench, its default when unset; a trial lowers the least counts of a
/// measure.
pub fn read(root: &Path, trial: bool) -> Result<PairSettings, Stop> {
    let session = Session::open(&FRAME, root)?;

    // In the order of the measured program, each once.
    let given = known_names_in(&setting_text, SHAPES, SHAPE_NAMES)?;
    let shapes: Vec<String> = SHAPE_NAMES
        .iter()
        .filter(|name| given.iter().any(|g| g == *name))
        .map(|name| (*name).to_owned())
        .collect();
    let bands = whole_setting(BANDS, DEFAULT_BANDS, pair::LEAST_BANDS)?;
    let parts = whole_setting(PARTS, DEFAULT_PARTS, pair::LEAST_PARTS)?;
    parts_fit(bands, parts, pair::units().unwrap_or(u64::MAX))?;
    let images = whole_setting(IMAGES, DEFAULT_IMAGES, pair::LEAST_IMAGES)?;
    let counts = Counts::read(&FRAME, (DEFAULT_LOTS, DEFAULT_WARMUP_LOTS), trial)?;
    let wait_limit_ms = whole_setting(
        WAIT_LIMIT_MS,
        DEFAULT_WAIT_LIMIT_MS,
        pair::LEAST_WAIT_LIMIT_MS,
    )?;
    let control_named = setting_text(CONTROL)?;

    let same_crate = session.same_crate();
    let variant = pair::variant_parts(
        shapes.len() == SHAPE_NAMES.len(),
        &shapes,
        &pair::differing(&[
            ("bands", bands, DEFAULT_BANDS),
            ("parts", parts, DEFAULT_PARTS),
            ("images", images, DEFAULT_IMAGES),
            ("lots", counts.lots, DEFAULT_LOTS),
            ("warmup", counts.warmup_lots, DEFAULT_WARMUP_LOTS),
            ("executions", counts.executions, pair::DEFAULT_EXECUTIONS),
        ]),
        same_crate,
    );
    let params = json!({
        "shapes": shapes,
        "bands": bands,
        "parts": parts,
        "images": images,
        "lots": counts.lots,
        "warmup_lots": counts.warmup_lots,
        "wait_limit_ms": wait_limit_ms,
    });
    // Every setting of the bench by its variable, as in force: what a control of the session
    // must share with its measure, but the reference and the control's file.
    let mut by_variable = session.by_variable(&FRAME, control_named.as_deref());
    by_variable[SHAPES] = json!(shapes.join(","));
    by_variable[BANDS] = json!(bands);
    by_variable[PARTS] = json!(parts);
    by_variable[IMAGES] = json!(images);
    by_variable[LOTS] = json!(counts.lots);
    by_variable[WARMUP_LOTS] = json!(counts.warmup_lots);
    by_variable[EXECUTIONS] = json!(counts.executions);
    by_variable[WAIT_LIMIT_MS] = json!(wait_limit_ms);
    let control = session.control(&FRAME, control_named.as_deref(), &by_variable)?;
    let mut written = session.written(&FRAME, &control, &by_variable, counts.executions);
    written["params"] = params.clone();
    written["defaults"] = json!({
        "mainline": pair::DEFAULT_MAINLINE,
        "shapes": SHAPE_NAMES,
        "bands": DEFAULT_BANDS,
        "parts": DEFAULT_PARTS,
        "images": DEFAULT_IMAGES,
        "lots": DEFAULT_LOTS,
        "warmup_lots": DEFAULT_WARMUP_LOTS,
        "executions": pair::DEFAULT_EXECUTIONS,
        "wait_limit_ms": DEFAULT_WAIT_LIMIT_MS,
    });
    Ok(PairSettings {
        session,
        executions: counts.executions,
        paths: paths_of(&shapes),
        params,
        control,
        variant,
        written,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
