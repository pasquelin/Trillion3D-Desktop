//! The settings of the bench, each an environment variable read once before anything runs; a
//! setting not understood stops the run (exit status 2). The table is in README.md.

use crate::chains::{CHAINS, OPTIMIZATIONS, VERSIONS};
use crate::probes::PROBES;
use bench_runner::{Stop, known_names_in, mode_setting, setting_text, text_setting, whole_setting};
use serde_json::{Value, json};

/// The chains compiled, among those of `chains.rs` (all by default).
const CHAINS_VAR: &str = "T3DD_PREP_SHADERS_METAL_CHAINS";
/// The versions of the Metal language compiled for (all by default).
const VERSIONS_VAR: &str = "T3DD_PREP_SHADERS_METAL_VERSIONS";
/// The levels of optimization compiled at, each the same for every chain (all by default).
const OPTIMIZATIONS_VAR: &str = "T3DD_PREP_SHADERS_METAL_OPTIMIZATIONS";
/// The probes compiled (all by default).
const PROBES_VAR: &str = "T3DD_PREP_SHADERS_METAL_PROBES";
/// The rounds kept, each compiling every case once.
const SAMPLES_VAR: &str = "T3DD_PREP_SHADERS_METAL_SAMPLES";
/// The rounds run first and left out.
const WARMUP_VAR: &str = "T3DD_PREP_SHADERS_METAL_WARMUP_ROUNDS";
/// The seed of the order of the cases in each round.
const SEED_VAR: &str = "T3DD_PREP_SHADERS_METAL_SEED";
/// The program of Slang, looked up on the path when it is a bare name.
pub const SLANGC_VAR: &str = "T3DD_PREP_SHADERS_METAL_SLANGC";
/// The program of SPIRV-Cross, looked up on the path when it is a bare name.
pub const SPIRV_CROSS_VAR: &str = "T3DD_PREP_SHADERS_METAL_SPIRV_CROSS";
/// The program that finds the tools of Metal of Apple.
pub const XCRUN_VAR: &str = "T3DD_PREP_SHADERS_METAL_XCRUN";

/// Setting default (prep_shaders_metal.samples): the rounds kept in a measure, past the least
/// of a measure (ten), so that the interquartile range reads on fifteen values.
pub const DEFAULT_SAMPLES: u64 = 15;
/// Setting default (prep_shaders_metal.samples): the rounds kept in a trial, which proves the
/// bench runs and measures nothing.
pub const DEFAULT_TRIAL_SAMPLES: u64 = 1;
/// Setting default (prep_shaders_metal.warmup_rounds): the rounds left out at the start of a
/// measure, the tools and their files then read once from the disk.
pub const DEFAULT_WARMUP_ROUNDS: u64 = 2;
/// Setting default (prep_shaders_metal.warmup_rounds): none in a trial.
pub const DEFAULT_TRIAL_WARMUP_ROUNDS: u64 = 0;
/// Setting default (prep_shaders_metal.seed): the seed of the order of the cases.
pub const DEFAULT_SEED: u64 = 0x5EED_5A9E;
/// Setting default (prep_shaders_metal.slangc): the program of Slang, on the path.
pub const DEFAULT_SLANGC: &str = "slangc";
/// Setting default (prep_shaders_metal.spirv_cross): the program of SPIRV-Cross, on the path.
pub const DEFAULT_SPIRV_CROSS: &str = "spirv-cross";
/// Setting default (prep_shaders_metal.xcrun): the program that finds the tools of Metal.
pub const DEFAULT_XCRUN: &str = "xcrun";

/// The settings of one run, read once.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The chains, in the order of `CHAINS`.
    pub chains: Vec<&'static str>,
    /// The versions of the Metal language, in the order of `VERSIONS`.
    pub versions: Vec<&'static str>,
    /// The levels of optimization, in the order of `OPTIMIZATIONS`.
    pub optimizations: Vec<&'static str>,
    /// The probes, in the order of `PROBES`.
    pub probes: Vec<&'static str>,
    /// The rounds kept.
    pub samples: u64,
    /// The rounds left out first.
    pub warmup: u64,
    /// The seed of the order.
    pub seed: u64,
    /// The program of Slang.
    pub slangc: String,
    /// The program of SPIRV-Cross.
    pub spirv_cross: String,
    /// The program that finds the tools of Metal.
    pub xcrun: String,
}

/// Reads every setting; `trial` gives the defaults of a trial.
pub fn read(trial: bool) -> Result<Settings, Stop> {
    let chain_names: Vec<&'static str> = CHAINS.iter().map(|c| c.name).collect();
    let version_names: Vec<&'static str> = VERSIONS.iter().map(|v| v.name).collect();
    let optimization_names: Vec<&'static str> = OPTIMIZATIONS.iter().map(|o| o.name).collect();
    let probe_names: Vec<&'static str> = PROBES.iter().map(|p| p.name).collect();
    Ok(Settings {
        chains: known_names_in(&setting_text, CHAINS_VAR, &chain_names)?,
        versions: known_names_in(&setting_text, VERSIONS_VAR, &version_names)?,
        optimizations: known_names_in(&setting_text, OPTIMIZATIONS_VAR, &optimization_names)?,
        probes: known_names_in(&setting_text, PROBES_VAR, &probe_names)?,
        samples: mode_setting(
            SAMPLES_VAR,
            trial,
            DEFAULT_SAMPLES,
            DEFAULT_TRIAL_SAMPLES,
            bench_runner::least_samples(trial),
        )?,
        warmup: mode_setting(
            WARMUP_VAR,
            trial,
            DEFAULT_WARMUP_ROUNDS,
            DEFAULT_TRIAL_WARMUP_ROUNDS,
            0,
        )?,
        seed: whole_setting(SEED_VAR, DEFAULT_SEED, 0)?,
        slangc: text_setting(SLANGC_VAR, DEFAULT_SLANGC)?,
        spirv_cross: text_setting(SPIRV_CROSS_VAR, DEFAULT_SPIRV_CROSS)?,
        xcrun: text_setting(XCRUN_VAR, DEFAULT_XCRUN)?,
    })
}

impl Settings {
    /// The settings as the result writes them.
    pub fn written(&self) -> Value {
        json!({
            "chains": self.chains,
            "versions": self.versions,
            "optimizations": self.optimizations,
            "probes": self.probes,
            "samples": self.samples,
            "warmup_rounds": self.warmup,
            "seed": self.seed,
            "slangc": self.slangc,
            "spirv_cross": self.spirv_cross,
            "xcrun": self.xcrun,
        })
    }

    /// The rounds run in all, the warm-up first.
    pub fn rounds(&self) -> u64 {
        self.warmup + self.samples
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The defaults of a measure keep at least the least of a measure.
    #[test]
    fn a_measure_keeps_at_least_the_least_samples() {
        assert!(DEFAULT_SAMPLES >= bench_runner::least_samples(false));
        assert!(DEFAULT_TRIAL_SAMPLES >= bench_runner::least_samples(true));
    }

    /// A program given by a path under the home directory or the temporary folder reaches the
    /// result with that folder masked: the result writes the settings as they are given.
    #[test]
    fn a_program_given_by_a_personal_path_is_masked_in_the_result() {
        let Some(home) = std::env::home_dir() else {
            return;
        };
        let temp = std::env::temp_dir();
        let given = |folder: &std::path::Path, name: &str| {
            folder.join("tools").join(name).display().to_string()
        };
        let settings = Settings {
            chains: Vec::new(),
            versions: Vec::new(),
            optimizations: Vec::new(),
            probes: Vec::new(),
            samples: DEFAULT_SAMPLES,
            warmup: DEFAULT_WARMUP_ROUNDS,
            seed: DEFAULT_SEED,
            slangc: given(&home, DEFAULT_SLANGC),
            spirv_cross: given(&temp, DEFAULT_SPIRV_CROSS),
            xcrun: given(&home, DEFAULT_XCRUN),
        };
        let folder = bench_runner::test_support::TestFolder::new("prep-shaders-metal-personal");
        let result = folder.join("result.json");
        let written = bench_runner::write_hidden_json(&result, &settings.written());
        assert_eq!(written, Ok(()));
        let text = std::fs::read_to_string(&result).unwrap_or_default();
        let read: Value = serde_json::from_str(&text).unwrap_or_default();
        let masked = |mask: &str, name: &str| {
            std::path::Path::new(mask)
                .join("tools")
                .join(name)
                .display()
                .to_string()
        };
        assert_eq!(read["slangc"], masked("<home>", DEFAULT_SLANGC));
        assert_eq!(read["spirv_cross"], masked("<temp>", DEFAULT_SPIRV_CROSS));
        assert_eq!(read["xcrun"], masked("<home>", DEFAULT_XCRUN));
        assert!(!text.contains(&home.display().to_string()), "{text}");
    }
}
