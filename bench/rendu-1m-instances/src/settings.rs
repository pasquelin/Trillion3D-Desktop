//! The settings of the bench: each one a variable with a default, read and checked before the lock
//! and the build (README.md, « Réglages »). The machine side's own settings are `bench-runner`'s.

use std::path::{Path, PathBuf};

use crate::fields;
use bench_runner::{Lookup, Stop, bounded_whole_setting, mode_setting, whole_setting};
use serde_json::{Value, json};

/// The public key of development of the machine, which the layer reads when it is compiled: it takes
/// the packages of this machine alone.
pub const TRUST_KEY: &str = "T3DD_GPU_SHADER_TRUST_KEY";
/// Fixed (format): the packages of shaders of a shipped build, under the root of the repository.
const PACKAGES: &str = "target/t3dd-shaders/dev";

/// Setting default (bench.rendu_1m_instances.objects): the instances of the largest scene, 10^6, the
/// number of the criterion C-S1.
pub const DEFAULT_OBJECTS: u64 = 1_000_000;
/// Setting default (bench.rendu_1m_instances.objects): 10^4 in a trial.
pub const TRIAL_OBJECTS: u64 = 10_000;
/// Setting bound (bench.rendu_1m_instances.objects): the smallest scene is a thousandth of it, one
/// instance at least.
pub const LEAST_OBJECTS: u64 = 1_000;
/// Setting default (bench.rendu_1m_instances.meshes): the meshes the instances share, 10^4.
pub const DEFAULT_MESHES: u64 = 10_000;
/// Setting bound (bench.rendu_1m_instances.meshes): 10^5, past which the time to make them is that of
/// the bench.
pub const MOST_MESHES: u64 = 100_000;
/// Setting default (bench.rendu_1m_instances.views): the views of the case of several views, 8.
pub const DEFAULT_VIEWS: u64 = 8;
/// Setting bound (bench.rendu_1m_instances.views): 64 views of one output.
pub const MOST_VIEWS: u64 = 64;
/// Setting default (bench.rendu_1m_instances.width): the width of the image, 2560 pixels.
pub const DEFAULT_WIDTH: u64 = 2560;
/// Setting default (bench.rendu_1m_instances.height): its height, 1440 pixels.
pub const DEFAULT_HEIGHT: u64 = 1440;
/// Setting bound (bench.rendu_1m_instances.width): half the largest side of a texture of the cards of
/// today, of the height too.
pub const MOST_SIDE: u64 = 8192;
/// Setting default (bench.rendu_1m_instances.warmup_ms): what is drawn and not counted, 5 s: the
/// clock of the card rises, every tape is kept.
pub const DEFAULT_WARMUP_MS: u64 = 5_000;
/// Setting default (bench.rendu_1m_instances.warmup_ms): half a second in a trial.
pub const TRIAL_WARMUP_MS: u64 = 500;
/// Setting default (bench.rendu_1m_instances.measure_ms): how long the images are counted, 20 s.
pub const DEFAULT_MEASURE_MS: u64 = 20_000;
/// Setting default (bench.rendu_1m_instances.measure_ms): 2 s in a trial.
pub const TRIAL_MEASURE_MS: u64 = 2_000;
/// Setting bound (bench.rendu_1m_instances.measure_ms): two minutes, the room of the log of images.
pub const MOST_MEASURE_MS: u64 = 120_000;
/// Setting default (bench.rendu_1m_instances.wait_limit_ms): the most the whole scene is waited for,
/// ten minutes.
pub const DEFAULT_WAIT_LIMIT_MS: u64 = 600_000;
/// Setting default (bench.rendu_1m_instances.lost_images): `render_graph.trial.lost_images` of each
/// project. While the scene arrives, the upload ring may stay full for several images in a row, and
/// the graph would give the new passes up; the measure begins once an image held the whole scene.
pub const DEFAULT_LOST_IMAGES: u64 = 60;
/// Setting bound (bench.rendu_1m_instances.lost_images): the most the setting of the engine takes.
pub const MOST_LOST_IMAGES: u64 = 60;
/// Setting default (bench.rendu_1m_instances.runs): the launches of each case, 3.
pub const DEFAULT_RUNS: u64 = 3;
/// Setting default (bench.rendu_1m_instances.runs): one in a trial.
pub const TRIAL_RUNS: u64 = 1;
/// Setting default (bench.rendu_1m_instances.seed): the day the bench was written.
pub const DEFAULT_SEED: u64 = 20_261_224;
/// Setting default (bench.rendu_1m_instances.fps_least): the images a second the largest scene holds
/// at least, 60.
pub const DEFAULT_FPS_LEAST: u64 = 60;
/// Setting default (bench.rendu_1m_instances.fps_target): the images a second it aims at, 120.
pub const DEFAULT_FPS_TARGET: u64 = 120;
/// Setting default (bench.rendu_1m_instances.cpu_most_us): the processor time of an image, its
/// views apart, 50 microseconds.
pub const DEFAULT_CPU_MOST_US: u64 = 50;
/// Setting default (bench.rendu_1m_instances.cpu_most_us_per_view): what each view adds, 5
/// microseconds.
pub const DEFAULT_CPU_MOST_US_PER_VIEW: u64 = 5;

/// The settings the command alone reads: the launches of a case, the seed of their order, the
/// thresholds.
pub const RUNS: &str = "runs";
/// The images a new graph loses in a row before it is given up.
pub const LOST_IMAGES: &str = "lost_images";
/// The seed of the order of the launches.
pub const SEED: &str = "seed";
/// The images a second the largest scene holds at least.
pub const FPS_LEAST: &str = "fps_least";
/// The images a second it aims at.
pub const FPS_TARGET: &str = "fps_target";
/// The most processor time of an image, its views apart, in microseconds.
pub const CPU_MOST_US: &str = "cpu_most_us";
/// What each view adds to it.
pub const CPU_MOST_US_PER_VIEW: &str = "cpu_most_us_per_view";

/// The folder of the packages of shaders under `root`.
pub fn packages(root: &Path) -> PathBuf {
    root.join(PACKAGES)
}

/// Reads and checks every setting: refused without the key the layer must trust, read by `lookup`,
/// and without the packages of shaders of a shipped build under `root`.
pub fn read(lookup: Lookup<'_>, root: &Path, trial: bool) -> Result<Value, Stop> {
    if lookup(TRUST_KEY)?.is_none_or(|key| key.is_empty()) {
        return Err(Stop::Usage(format!(
            "{TRUST_KEY} is not set: the card would refuse every package; README.md gives the line \
             that sets it"
        )));
    }
    let packages = packages(root);
    if !packages.is_dir() {
        return Err(Stop::Usage(format!(
            "{} holds no package of shaders; README.md gives the line that writes them",
            packages.display()
        )));
    }
    let side = |name, default| bounded_whole_setting(name, default, 1, MOST_SIDE);
    let measure_ms = mode_setting(
        "T3DD_RENDU_1M_MEASURE_MS",
        trial,
        DEFAULT_MEASURE_MS,
        TRIAL_MEASURE_MS,
        1,
    )?;
    Ok(json!({
        fields::OBJECTS: mode_setting(
            "T3DD_RENDU_1M_OBJECTS", trial, DEFAULT_OBJECTS, TRIAL_OBJECTS, LEAST_OBJECTS,
        )?,
        fields::MESHES: bounded_whole_setting("T3DD_RENDU_1M_MESHES", DEFAULT_MESHES, 1, MOST_MESHES)?,
        fields::VIEWS: bounded_whole_setting("T3DD_RENDU_1M_VIEWS", DEFAULT_VIEWS, 1, MOST_VIEWS)?,
        fields::WIDTH: side("T3DD_RENDU_1M_WIDTH", DEFAULT_WIDTH)?,
        fields::HEIGHT: side("T3DD_RENDU_1M_HEIGHT", DEFAULT_HEIGHT)?,
        fields::WARMUP_MS: mode_setting(
            "T3DD_RENDU_1M_WARMUP_MS", trial, DEFAULT_WARMUP_MS, TRIAL_WARMUP_MS, 0,
        )?,
        fields::MEASURE_MS: bench_runner::at_most(
            "T3DD_RENDU_1M_MEASURE_MS", measure_ms, MOST_MEASURE_MS,
        )?,
        fields::WAIT_LIMIT_MS: whole_setting(
            "T3DD_RENDU_1M_WAIT_LIMIT_MS", DEFAULT_WAIT_LIMIT_MS, 1,
        )?,
        LOST_IMAGES: bounded_whole_setting(
            "T3DD_RENDU_1M_LOST_IMAGES", DEFAULT_LOST_IMAGES, 1, MOST_LOST_IMAGES,
        )?,
        RUNS: mode_setting("T3DD_RENDU_1M_RUNS", trial, DEFAULT_RUNS, TRIAL_RUNS, 1)?,
        SEED: whole_setting("T3DD_RENDU_1M_SEED", DEFAULT_SEED, 0)?,
        FPS_LEAST: whole_setting("T3DD_RENDU_1M_FPS_LEAST", DEFAULT_FPS_LEAST, 1)?,
        FPS_TARGET: whole_setting("T3DD_RENDU_1M_FPS_TARGET", DEFAULT_FPS_TARGET, 1)?,
        CPU_MOST_US: whole_setting("T3DD_RENDU_1M_CPU_MOST_US", DEFAULT_CPU_MOST_US, 1)?,
        CPU_MOST_US_PER_VIEW: whole_setting(
            "T3DD_RENDU_1M_CPU_MOST_US_PER_VIEW", DEFAULT_CPU_MOST_US_PER_VIEW, 0,
        )?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without the key or the packages, nothing is built. Fault: a build of minutes whose every
    /// pipeline is then refused.
    #[test]
    fn a_run_without_the_key_or_the_shaders_is_refused_at_once() {
        for given in [None, Some(String::new())] {
            let refused = read(&|_| Ok(given.clone()), Path::new("."), true);
            assert!(matches!(refused, Err(Stop::Usage(why)) if why.contains(TRUST_KEY)));
        }
        let nowhere = read(
            &|_| Ok(Some("key".to_owned())),
            Path::new("no-such-root"),
            true,
        );
        assert!(matches!(nowhere, Err(Stop::Usage(why)) if why.contains(PACKAGES)));
    }
}
