//! The command of the preparatory bench `prep-maths`: the maths libraries that may sit under
//! `t3dd_math`, compared loop by loop on the measuring machine (README.md of the bench).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --manifest-path bench/prep-maths/Cargo.toml --target-dir target/bench/prep-maths -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command does what is the bench's own:
//!
//! - it reads and checks every setting before anything is built;
//! - it finds the maths library of Trillion3D, read only, links `kernels/trillion3d-math`
//!   (ignored by git) to its package, records the commit of its repository, refuses a measure
//!   when the package has changes, and checks after the build and after the run that the
//!   package is unchanged (its tree in the commit, its tracked and untracked files); every git
//!   command it runs there takes no lock;
//! - it builds the timed loops (`kernels/`) once per variant, each in a build folder of its
//!   own, the CPU level given by `--config` as `.cargo/config.toml` says, and the release
//!   profile of `kernels/Cargo.toml` restated by `--config` (a Cargo configuration file could
//!   change it otherwise; `--config` comes before them); it refuses an environment that would
//!   change a build behind that (`RUSTFLAGS`, a profile variable…), and checks that each build
//!   has the level and the options asked for, without debug assertions;
//! - it runs each build several times, the variants in turn (A, B, C, then B, C, A…), with the
//!   conditions of the machine read between two runs, and computes the statistics over the
//!   samples of every run of a variant; then the comparisons the demand's questions read.
//!
//! Settings, besides those of `bench-runner`:
//!
//! | Variable | Default | Meaning |
//! |----------|---------|---------|
//! | `T3DD_PREP_MATHS_SIZES` | `16,1024,65536,1048576` | element counts, each a multiple of 8 and at least 16 |
//! | `T3DD_PREP_MATHS_SAMPLES` | 21 | samples per case and size over all the runs of a variant; at least 10 for a measure |
//! | `T3DD_PREP_MATHS_RUNS` | 3 | runs of each variant, alternated; at most the samples |
//! | `T3DD_PREP_MATHS_SAMPLE_MS` | 20 | least duration of a sample, in ms; at least 1 |
//! | `T3DD_PREP_MATHS_WARMUP_MS` | 300 | warm-up of each case and size in each run, in ms; at least 1 |
//! | `T3DD_PREP_MATHS_SEED` | 20261117 | seed of the inputs and of the order of the samples |
//! | `T3DD_PREP_MATHS_VARIANTS` | all three | the variants to build and run, by name, separated by commas |
//! | `T3DD_PREP_MATHS_LOOPS` | all twelve | the loops to measure, by name, separated by commas; a part of them writes its own result file by default ([`PARTIAL_OUTPUTS`]) |
//! | `T3DD_TRILLION3D_MOTOR` | `Trillion3D-Motor` beside the main working tree | the repository of Trillion3D |

use bench_runner::{
    Bench, Context, NOISE_IQRS, Stop, command_line, git, noise_gap, output_of, setting_text,
    text_in, whole_setting,
};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// One build of the loops.
struct Variant {
    name: &'static str,
    cpu: &'static str,
    features: &'static str,
    /// Which cases this build times: `all`, `glam` or `f32` (the others are computed for their
    /// exactness only).
    timed: &'static str,
}

impl Variant {
    /// The extensions of the processor this build must have been compiled for: those of the
    /// M2 (`bf16`, `i8mm`) at `apple-m2`, not at `apple-m1`.
    fn expects_m2_features(&self) -> bool {
        self.cpu == "apple-m2"
    }
}

const VARIANTS: [Variant; 3] = [
    // Every case, at the level of the measuring machine.
    Variant {
        name: "apple-m2",
        cpu: "apple-m2",
        features: "",
        timed: "all",
    },
    // glam without its SIMD paths (Q-M5).
    Variant {
        name: "apple-m2-glam-scalar",
        cpu: "apple-m2",
        features: "glam-scalar",
        timed: "glam",
    },
    // The floor of the engine, single precision only (Q-M6).
    Variant {
        name: "apple-m1",
        cpu: "apple-m1",
        features: "",
        timed: "f32",
    },
];

/// The repository of Trillion3D beside the main working tree of this one.
const SIBLING: &str = "Trillion3D-Motor";
/// The maths package in that repository.
const PACKAGE: &str = "packages/math/rust";
/// The folder of the loops, relative to the root, and the build folders relative to it.
const KERNELS: &str = "bench/prep-maths/kernels";
const KERNELS_TO_ROOT: &str = "../../..";
const BUILD_FOLDER: &str = "target/bench/prep-maths-kernels";

const DEFAULT_SIZES: &str = "16,1024,65536,1048576";
const DEFAULT_SAMPLES: u64 = 21;
/// The least number of samples of a measure (the demand: median and interquartile range of at
/// least ten samples).
const LEAST_SAMPLES: u64 = 10;
/// The least number of samples of a trial, which proves that the bench runs and measures
/// nothing.
const LEAST_TRIAL_SAMPLES: u64 = 1;
const DEFAULT_RUNS: u64 = 3;
const DEFAULT_SAMPLE_MS: u64 = 20;
const LEAST_SAMPLE_MS: u64 = 1;
const DEFAULT_WARMUP_MS: u64 = 300;
const LEAST_WARMUP_MS: u64 = 1;
const DEFAULT_SEED: u64 = 20_261_117;

/// The loops of `kernels/src/cases.rs` (`LOOPS`), by name, in the order of the demand: a test
/// (`the_loop_names_are_those_of_the_loops`) reads that file and fails when the two differ.
const LOOP_NAMES: [&str; 12] = [
    "M1",
    "M2",
    "M3",
    "M4-rotate",
    "M4-slerp",
    "M5",
    "M6",
    "M7",
    "M8",
    "M9",
    "M10",
    "M11",
];
/// The loop of the rotation of a series of vectors, which `wide` measures alone and compares to
/// the method of trillion3d-math (DEC-123). A test checks it is one of `LOOP_NAMES`.
const ROTATION_LOOP: &str = "M4-rotate";
/// The result file of a measure of every loop.
const FULL_OUTPUT: &str = "bench/resultats/P1/prep-maths.json";
/// The result file of a measure of some loops only, by the loops measured: so that it never
/// takes the place of the full result. The rotation of a series of vectors by `wide` (DEC-123)
/// is measured alone.
const PARTIAL_OUTPUTS: [(&[&str], &str); 1] = [(
    &[ROTATION_LOOP],
    "bench/resultats/P1/prep-maths-rotation.json",
)];
/// The result file of a measure of any other part of the loops.
const OTHER_PARTIAL_OUTPUT: &str = "bench/resultats/P1/prep-maths-partial.json";
/// The widest group of a structure-of-arrays loop (`WIDEST_GROUP` of `kernels/src/main.rs`):
/// every size is a multiple of it, and holds at least two groups.
const WIDEST_GROUP: u64 = 8;

/// The release profile of `kernels/Cargo.toml`, given again by `--config`: a configuration file
/// of Cargo (`~/.cargo/config.toml`, a `.cargo/config.toml` above the repository) would change
/// it otherwise, while `--config` comes before every file. Not reachable this way: a profile
/// for one named package in such a file, which comes before the profile itself.
const PINNED_PROFILE: [&str; 7] = [
    "profile.release.opt-level=3",
    "profile.release.lto=\"fat\"",
    "profile.release.codegen-units=1",
    "profile.release.panic=\"abort\"",
    "profile.release.debug-assertions=false",
    "profile.release.overflow-checks=false",
    "profile.release.incremental=false",
];

/// The programs the bench runs and measures, as `ps` names them.
const MEASURED_PROGRAMS: &[&str] = &["prep-maths-kernels"];

// The three lists below come from `xtask/src/provenance.rs`, which records the same variables
// for the builds of the engine: a test (`the_variable_lists_follow_xtask`) reads that file and
// fails when the lists here and the ones in that file no longer match.

/// Variables that change a build behind the `--config` and the profile the bench gives: a
/// measure refuses them, rather than build something else than it says.
const BUILD_CHANGING_VARIABLES: [&str; 7] = [
    "RUSTFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "RUSTC",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTC_BOOTSTRAP",
    "CARGO_INCREMENTAL",
];
const BUILD_CHANGING_PREFIXES: [&str; 4] = [
    "CARGO_BUILD_",
    "CARGO_PROFILE_",
    "CARGO_TARGET_",
    "CARGO_UNSTABLE_",
];
/// Variables recorded with a build, when set (the rest of the list of `xtask/src/provenance.rs`
/// that applies to a Rust-only build).
const RECORDED_VARIABLES: [&str; 6] = [
    "CARGO_HOME",
    "DEVELOPER_DIR",
    "MACOSX_DEPLOYMENT_TARGET",
    "SDKROOT",
    "RUSTUP_TOOLCHAIN",
    "CI",
];

/// The settings of the bench, as read.
struct Params {
    sizes: Vec<u64>,
    samples: u64,
    runs: u64,
    sample_ms: u64,
    warmup_ms: u64,
    seed: u64,
    variants: Vec<&'static Variant>,
    /// The loops measured, in the order of the demand: `None` for all of them.
    loops: Option<Vec<&'static str>>,
    motor: PathBuf,
    located_by: &'static str,
    recorded: Map<String, Value>,
}

/// The package of Trillion3D, as read.
#[derive(PartialEq, Eq, Default)]
struct PackageState {
    /// The tree of the package in the commit (`HEAD:packages/math/rust`).
    tree: String,
    /// Its tracked and untracked files with changes, ignored files left out.
    changes: Vec<String>,
}

#[derive(Default)]
struct PrepMaths {
    params: Option<Params>,
    commit: String,
    package: PackageState,
    versions: Value,
    toolchain: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepMaths::default())
}

impl PrepMaths {
    fn params(&self) -> Result<&Params, Stop> {
        self.params
            .as_ref()
            .ok_or_else(|| Stop::Failed("the settings were not read".into()))
    }

    fn package_state(motor: &Path) -> Result<PackageState, Stop> {
        let tree = git(motor, &["rev-parse", &format!("HEAD:{PACKAGE}")]).map_err(Stop::Failed)?;
        let status = git(
            motor,
            &[
                "status",
                "--porcelain",
                "--untracked-files=all",
                "--",
                PACKAGE,
            ],
        )
        .map_err(Stop::Failed)?;
        Ok(PackageState {
            tree,
            changes: status.lines().map(str::to_owned).collect(),
        })
    }

    /// The package read again: a failure when it differs from the one read before the build,
    /// whose message gives both states (it lands in the result set aside, `failed.json`).
    fn unchanged(&self, when: &str) -> Result<(), Stop> {
        let again = Self::package_state(&self.params()?.motor)?;
        if again != self.package {
            return Err(Stop::Failed(format!(
                "the maths package of Trillion3D changed {when}; it is read only. Before the \
                 build: tree {}, changes {:?}. Read again: tree {}, changes {:?}",
                self.package.tree, self.package.changes, again.tree, again.changes
            )));
        }
        Ok(())
    }
}

/// The repository of Trillion3D: the one `T3DD_TRILLION3D_MOTOR` names, or the sibling of the
/// main working tree; canonical, so that the link resolves the same from every folder.
fn locate(root: &Path) -> Result<(PathBuf, &'static str), Stop> {
    let (given, located_by) = match setting_text("T3DD_TRILLION3D_MOTOR")? {
        Some(path) => (PathBuf::from(path), "T3DD_TRILLION3D_MOTOR"),
        None => {
            let common = git(
                root,
                &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            )
            .map_err(Stop::Failed)?;
            let main_tree = Path::new(&common).parent().unwrap_or(root).to_path_buf();
            let beside = main_tree.parent().unwrap_or(&main_tree).join(SIBLING);
            (beside, "beside the main working tree")
        }
    };
    let motor = given.canonicalize().map_err(|e| {
        Stop::Usage(format!(
            "cannot find the repository of Trillion3D at {} ({e}); set T3DD_TRILLION3D_MOTOR",
            given.display()
        ))
    })?;
    let manifest = std::fs::read_to_string(motor.join(PACKAGE).join("Cargo.toml"))
        .map_err(|e| Stop::Usage(format!("cannot read the maths package of Trillion3D ({e})")))?;
    if !manifest.contains("name = \"trillion3d-math\"") {
        return Err(Stop::Usage(
            "the package found is not trillion3d-math".into(),
        ));
    }
    Ok((motor, located_by))
}

/// The environment of the builds: refused when it would change a build, recorded otherwise.
fn build_environment() -> Result<Map<String, Value>, Stop> {
    let variables = std::env::vars_os().filter_map(|(name, value)| {
        Some((
            name.into_string().ok()?,
            value.to_string_lossy().into_owned(),
        ))
    });
    sort_environment(variables).map_err(|changing| {
        Stop::Usage(format!(
            "these variables would change the builds behind the bench's level and profile; unset \
             them: {}",
            changing.join(", ")
        ))
    })
}

/// The variables to record, or the names of those that would change a build, sorted.
fn sort_environment(
    variables: impl IntoIterator<Item = (String, String)>,
) -> Result<Map<String, Value>, Vec<String>> {
    let mut changing = Vec::new();
    let mut recorded = Map::new();
    for (name, value) in variables {
        if BUILD_CHANGING_VARIABLES.contains(&name.as_str())
            || BUILD_CHANGING_PREFIXES.iter().any(|p| name.starts_with(p))
        {
            changing.push(name);
        } else if RECORDED_VARIABLES.contains(&name.as_str()) {
            recorded.insert(name, json!(value));
        }
    }
    if changing.is_empty() {
        Ok(recorded)
    } else {
        changing.sort();
        Err(changing)
    }
}

fn read_params(root: &Path, trial: bool) -> Result<Params, Stop> {
    let sizes_text = setting_text("T3DD_PREP_MATHS_SIZES")?.unwrap_or_else(|| DEFAULT_SIZES.into());
    let mut sizes: Vec<u64> = sizes_text
        .split(',')
        .map(|s| s.trim().parse())
        .collect::<Result<_, _>>()
        .map_err(|_| Stop::Usage(format!("T3DD_PREP_MATHS_SIZES: cannot read '{sizes_text}'")))?;
    sizes.sort_unstable();
    sizes.dedup();
    if sizes.is_empty()
        || sizes
            .iter()
            .any(|n| *n < 2 * WIDEST_GROUP || n % WIDEST_GROUP != 0)
    {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_MATHS_SIZES: every size must be a multiple of {WIDEST_GROUP}, at least {}",
            2 * WIDEST_GROUP
        )));
    }
    let least_samples = if trial {
        LEAST_TRIAL_SAMPLES
    } else {
        LEAST_SAMPLES
    };
    let samples = whole_setting("T3DD_PREP_MATHS_SAMPLES", DEFAULT_SAMPLES, least_samples)?;
    let runs = whole_setting("T3DD_PREP_MATHS_RUNS", DEFAULT_RUNS, 1)?;
    if runs > samples {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_MATHS_RUNS ({runs}) must not exceed T3DD_PREP_MATHS_SAMPLES ({samples})"
        )));
    }
    let chosen = setting_text("T3DD_PREP_MATHS_VARIANTS")?;
    let variants: Vec<&'static Variant> = match &chosen {
        None => VARIANTS.iter().collect(),
        Some(list) => {
            let mut picked = Vec::new();
            for name in list.split(',').map(str::trim) {
                let variant = VARIANTS.iter().find(|v| v.name == name).ok_or_else(|| {
                    Stop::Usage(format!(
                        "T3DD_PREP_MATHS_VARIANTS: unknown variant '{name}'; known: {}",
                        VARIANTS.map(|v| v.name).join(", ")
                    ))
                })?;
                if !picked.iter().any(|p: &&Variant| p.name == variant.name) {
                    picked.push(variant);
                }
            }
            picked
        }
    };
    let loops = match setting_text("T3DD_PREP_MATHS_LOOPS")? {
        None => None,
        Some(list) => chosen_loops(&list)?,
    };
    let (motor, located_by) = locate(root)?;
    Ok(Params {
        sizes,
        samples,
        runs,
        sample_ms: whole_setting(
            "T3DD_PREP_MATHS_SAMPLE_MS",
            DEFAULT_SAMPLE_MS,
            LEAST_SAMPLE_MS,
        )?,
        warmup_ms: whole_setting(
            "T3DD_PREP_MATHS_WARMUP_MS",
            DEFAULT_WARMUP_MS,
            LEAST_WARMUP_MS,
        )?,
        seed: whole_setting("T3DD_PREP_MATHS_SEED", DEFAULT_SEED, 0)?,
        variants,
        loops,
        motor,
        located_by,
        recorded: build_environment()?,
    })
}

/// The loops named in `list`, separated by commas, in the order of the demand; `None` when they
/// are all named. An unknown name is refused, a name given twice kept once.
fn chosen_loops(list: &str) -> Result<Option<Vec<&'static str>>, Stop> {
    let names: Vec<&str> = list.split(',').map(str::trim).collect();
    if let Some(unknown) = names.iter().find(|n| !LOOP_NAMES.contains(n)) {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_MATHS_LOOPS: unknown loop '{unknown}'; known: {}",
            LOOP_NAMES.join(", ")
        )));
    }
    let chosen: Vec<&'static str> = LOOP_NAMES
        .into_iter()
        .filter(|name| names.contains(name))
        .collect();
    Ok((chosen.len() < LOOP_NAMES.len()).then_some(chosen))
}

/// The result file of a measure of `loops` (`None`: every loop).
fn output_of_loops(loops: Option<&[&str]>) -> &'static str {
    match loops {
        None => FULL_OUTPUT,
        Some(part) => PARTIAL_OUTPUTS
            .iter()
            .find(|(names, _)| *names == part)
            .map_or(OTHER_PARTIAL_OUTPUT, |(_, file)| file),
    }
}

/// The arguments of the build of `variant`, run in the folder of the loops.
fn build_args(variant: &Variant) -> Vec<String> {
    let mut args = vec![
        "build".to_owned(),
        "--release".to_owned(),
        "--locked".to_owned(),
        "--target-dir".to_owned(),
        format!("{KERNELS_TO_ROOT}/{BUILD_FOLDER}/{}", variant.name),
        "--config".to_owned(),
        format!(
            "target.aarch64-apple-darwin.rustflags=[\"-C\",\"target-cpu={}\"]",
            variant.cpu
        ),
    ];
    for setting in PINNED_PROFILE {
        args.extend(["--config".to_owned(), setting.to_owned()]);
    }
    if !variant.features.is_empty() {
        args.extend(["--features".to_owned(), variant.features.to_owned()]);
    }
    args
}

/// The build of `variant`, as a line that runs again from the root of the repository.
fn replay_build(variant: &Variant) -> String {
    let mut words = vec!["cargo".to_owned()];
    words.extend(build_args(variant));
    format!("(cd {KERNELS} && {})", command_line(&words))
}

fn program(root: &Path, variant: &Variant) -> PathBuf {
    root.join(BUILD_FOLDER)
        .join(variant.name)
        .join("release/prep-maths-kernels")
}

/// Whether the build of `variant` is the one asked for, from what it says it was compiled for
/// (`--describe`): the extensions of its level, its options, no debug assertions.
fn built_as_asked(variant: &Variant, compiled: &Value) -> bool {
    let features = &compiled["target_features"];
    let m2 = variant.expects_m2_features();
    features["bf16"] == json!(m2)
        && features["i8mm"] == json!(m2)
        && compiled["glam_scalar_math"] == json!(!variant.features.is_empty())
        && compiled["debug_assertions"] == json!(false)
}

/// The order of the variants in run `run`: A, B, C, then B, C, A… so that no variant always
/// follows the same one.
fn variant_order(count: usize, run: usize) -> impl Iterator<Item = usize> {
    (0..count).map(move |k| (k + run) % count)
}

/// The samples of a run of `total` split over `runs`: the first runs take one more when it
/// does not divide.
fn samples_of_run(total: u64, runs: u64, run: u64) -> u64 {
    total / runs + u64::from(run < total % runs)
}

impl Bench for PrepMaths {
    fn name(&self) -> &'static str {
        "prep-maths"
    }

    /// Read after the settings: the loops measured choose the file.
    fn default_output(&self) -> &'static str {
        output_of_loops(self.params.as_ref().and_then(|p| p.loops.as_deref()))
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/prep-maths/Cargo.toml --target-dir target/bench/prep-maths --"
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        MEASURED_PROGRAMS
    }

    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop> {
        let p = read_params(root, trial)?;
        let written = json!({
            "sizes": p.sizes,
            "samples": p.samples,
            "runs": p.runs,
            "sample_ms": p.sample_ms,
            "warmup_ms": p.warmup_ms,
            "seed": p.seed,
            "variants": p.variants.iter().map(|v| v.name).collect::<Vec<_>>(),
            "loops": p.loops.as_deref().unwrap_or(&LOOP_NAMES),
            "trillion3d_located_by": p.located_by,
            "build_environment": p.recorded,
        });
        self.params = Some(p);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let root = &context.root;
        let motor = self.params()?.motor.clone();
        self.commit = git(&motor, &["rev-parse", "HEAD"]).map_err(Stop::Failed)?;
        self.package = Self::package_state(&motor)?;
        if !self.package.changes.is_empty() && !context.trial {
            return Err(Stop::Refused(format!(
                "the maths package of Trillion3D has changes; a measure reads a commit:\n{}",
                self.package.changes.join("\n")
            )));
        }
        let kernels = root.join(KERNELS);
        let link = kernels.join("trillion3d-math");
        match std::fs::symlink_metadata(&link) {
            Ok(meta) if meta.file_type().is_symlink() => std::fs::remove_file(&link)
                .map_err(|e| Stop::Failed(format!("{}: {e}", link.display())))?,
            Ok(_) => {
                return Err(Stop::Failed(format!(
                    "{} exists and is not a link",
                    link.display()
                )));
            }
            Err(_) => {}
        }
        std::os::unix::fs::symlink(motor.join(PACKAGE), &link)
            .map_err(|e| Stop::Failed(format!("{}: {e}", link.display())))?;

        let metadata = text_in(
            &kernels,
            "cargo",
            &["metadata", "--format-version", "1", "--locked"],
        )
        .map_err(Stop::Failed)?;
        let metadata: Value =
            serde_json::from_str(&metadata).map_err(|e| Stop::Failed(e.to_string()))?;
        let wanted = [
            "glam",
            "wide",
            "ultraviolet",
            "trillion3d-math",
            "libm",
            "serde_json",
        ];
        let mut versions: Vec<Value> = metadata["packages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["name"].as_str().is_some_and(|n| wanted.contains(&n)))
            .map(|p| json!({ "name": p["name"], "version": p["version"], "license": p["license"] }))
            .collect();
        versions.sort_by_key(|v| v.to_string());
        self.versions = json!(versions);
        self.toolchain = json!({
            "rustc": text_in(&kernels, "rustc", &["-vV"]).map_err(Stop::Failed)?,
            "cargo": text_in(&kernels, "cargo", &["-V"]).map_err(Stop::Failed)?,
        });

        for &variant in &self.params()?.variants {
            eprintln!("prep-maths: building {}", variant.name);
            let output = Command::new("cargo")
                .args(build_args(variant))
                .current_dir(&kernels)
                .output()
                .map_err(|e| Stop::Failed(format!("cargo: {e}")))?;
            let log = context.raw.join(format!("build-{}.log", variant.name));
            let mut text = output.stdout;
            text.extend(output.stderr);
            std::fs::write(&log, &text)
                .map_err(|e| Stop::Failed(format!("{}: {e}", log.display())))?;
            if !output.status.success() {
                return Err(Stop::Failed(format!(
                    "the build of {} failed; its log: {}",
                    variant.name,
                    log.display()
                )));
            }
            let described = output_of(
                "prep-maths-kernels",
                Command::new(program(root, variant)).arg("--describe"),
            )
            .map_err(Stop::Failed)?;
            let compiled: Value =
                serde_json::from_str(&described).map_err(|e| Stop::Failed(e.to_string()))?;
            if !built_as_asked(variant, &compiled) {
                return Err(Stop::Failed(format!(
                    "the build of {} is not the one asked for (level {}, options '{}', no debug \
                     assertions): it was compiled for {compiled}",
                    variant.name, variant.cpu, variant.features
                )));
            }
        }
        self.unchanged("during the build")
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        let sizes = p
            .sizes
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let loops = p.loops.as_ref().map(|names| names.join(","));
        let mut outputs: Vec<(&'static Variant, PathBuf)> = Vec::new();
        let mut runs_log = Vec::new();
        for run in 0..p.runs {
            let samples = samples_of_run(p.samples, p.runs, run);
            for k in variant_order(p.variants.len(), run as usize) {
                let variant = p.variants[k];
                let output = context.raw.join(format!("{}-run{run}.json", variant.name));
                let mut command = Command::new(program(&context.root, variant));
                command
                    .args([
                        "--variant",
                        variant.name,
                        "--timed",
                        variant.timed,
                        "--sizes",
                        &sizes,
                    ])
                    .args(["--samples", &samples.to_string()])
                    .args(["--sample-ms", &p.sample_ms.to_string()])
                    .args(["--warmup-ms", &p.warmup_ms.to_string()])
                    .args(["--seed", &p.seed.to_string()])
                    .args(["--order-seed", &p.seed.wrapping_add(run).to_string()])
                    .arg("--output")
                    .arg(&output);
                if run == 0 {
                    command.arg("--exactness");
                }
                if let Some(names) = &loops {
                    command.args(["--loops", names]);
                }
                let status = command
                    .status()
                    .map_err(|e| Stop::Failed(format!("prep-maths-kernels: {e}")))?;
                if !status.success() {
                    return Err(Stop::Failed(format!(
                        "the loops of {} failed ({status}); their output: {}",
                        variant.name,
                        output.display()
                    )));
                }
                runs_log.push(json!({
                    "run": run,
                    "variant": variant.name,
                    "samples": samples,
                    "conditions_after": context.machine.conditions(),
                }));
                outputs.push((variant, output));
            }
        }
        self.unchanged("during the run")?;

        let mut merged: Vec<(&'static Variant, Value)> = Vec::new();
        for (variant, output) in outputs {
            let read = std::fs::read_to_string(&output)
                .map_err(|e| Stop::Failed(format!("{}: {e}", output.display())))?;
            let mut result: Value =
                serde_json::from_str(&read).map_err(|e| Stop::Failed(e.to_string()))?;
            match merged.iter_mut().find(|(v, _)| v.name == variant.name) {
                Some((_, base)) => merge_run(base, &result).map_err(Stop::Failed)?,
                None => {
                    timings_mut(&mut result).for_each(first_run);
                    merged.push((variant, result));
                }
            }
        }
        // The coverage table and the protocol of the inputs are the same in every variant:
        // kept once, from the first.
        let (mut coverage, mut protocol) = (Value::Null, Value::Null);
        for (_, result) in &mut merged {
            summarise(result);
            for (key, kept) in [("coverage", &mut coverage), ("protocol", &mut protocol)] {
                let removed = result.as_object_mut().and_then(|f| f.remove(key));
                if kept.is_null()
                    && let Some(value) = removed
                {
                    *kept = value;
                }
            }
        }
        let comparisons = compare(&merged);
        let variants: Vec<Value> = merged
            .into_iter()
            .map(|(v, result)| {
                json!({
                    "name": v.name,
                    "cpu": v.cpu,
                    "features": v.features,
                    "timed": v.timed,
                    "build": replay_build(v),
                    "result": result,
                })
            })
            .collect();
        Ok(json!({
            "trillion3d": {
                "repository": SIBLING,
                "package": PACKAGE,
                "located_by": p.located_by,
                "commit": self.commit,
                "package_tree": self.package.tree,
                // Read again after the build and after the run: a difference stops the launch
                // (`unchanged`), its message giving both states. A result written here is one
                // where the package stayed as read.
                "package_changes": self.package.changes,
            },
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "noise_rule": format!("the rule of bench_runner (noise_gap, between two medians, no clock step given): a gap is read only past {NOISE_IQRS} times the larger interquartile range of the two; otherwise: in the noise"),
            "coverage": coverage,
            "protocol": protocol,
            "runs": runs_log,
            "comparisons": comparisons,
            "variants": variants,
        }))
    }
}

/// Adds the samples of `next`, a later run of the same variant, to `base` (already in the merged
/// form, see [`first_run`]): case by case, size by size. A missing part is a failure, not a skip.
fn merge_run(base: &mut Value, next: &Value) -> Result<(), String> {
    let (Some(cases), Some(others)) = (base["cases"].as_array_mut(), next["cases"].as_array())
    else {
        return Err("a run has no cases".into());
    };
    if cases.len() != others.len() {
        return Err("two runs of a variant have different cases".into());
    }
    for (case, other) in cases.iter_mut().zip(others) {
        if case["id"] != other["id"] {
            return Err(format!(
                "two runs differ: {} and {}",
                case["id"], other["id"]
            ));
        }
        // A run that fails a check exits in error and stops the bench before any merge: the
        // `check_failed` of the first run stands for all of them.
        if other["check_failed"]
            .as_array()
            .is_none_or(|f| !f.is_empty())
        {
            return Err(format!("{}: a run failed its result check", case["id"]));
        }
        let Some(timings) = case["timings"].as_array_mut() else {
            return Err(format!("{}: a run has no timings", case["id"]));
        };
        for timing in timings {
            let Some(more) = other["timings"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|t| t["n"] == timing["n"])
            else {
                return Err(format!("{}: a run lacks n = {}", other["id"], timing["n"]));
            };
            let samples = more["samples_ns_per_element"]
                .as_array()
                .ok_or_else(|| format!("{}: a timing has no samples", other["id"]))?;
            append(timing, "samples_ns_per_element", samples.iter().cloned())?;
            append(
                timing,
                "passes_per_sample",
                [more["passes_per_sample"].clone()],
            )?;
            append(timing, "samples_per_run", [json!(samples.len())])?;
        }
    }
    Ok(())
}

/// Appends `values` to the list `key` of a merged `timing`.
fn append(
    timing: &mut Value,
    key: &str,
    values: impl IntoIterator<Item = Value>,
) -> Result<(), String> {
    timing[key]
        .as_array_mut()
        .ok_or_else(|| format!("a merged timing has no list {key}"))?
        .extend(values);
    Ok(())
}

/// A timing of the first run of a variant put in the merged form: the passes per sample and the
/// number of samples as lists, one entry per run.
fn first_run(timing: &mut Value) {
    let passes = timing["passes_per_sample"].take();
    let count = timing["samples_ns_per_element"]
        .as_array()
        .map_or(0, Vec::len);
    timing["passes_per_sample"] = json!([passes]);
    timing["samples_per_run"] = json!([count]);
}

/// Every timing of every case of a run.
fn timings_mut(result: &mut Value) -> impl Iterator<Item = &mut Value> {
    result["cases"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .flat_map(|case| case["timings"].as_array_mut().into_iter().flatten())
}

/// The statistics of every timing of `result`, over all its samples.
fn summarise(result: &mut Value) {
    for timing in timings_mut(result) {
        let mut samples: Vec<f64> = timing["samples_ns_per_element"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_f64)
            .collect();
        samples.sort_by(f64::total_cmp);
        if samples.is_empty() {
            continue;
        }
        let (q1, median, q3) = (
            quantile(&samples, 0.25),
            quantile(&samples, 0.5),
            quantile(&samples, 0.75),
        );
        timing["ns_per_element"] = json!({ "median": median, "q1": q1, "q3": q3, "iqr": q3 - q1 });
    }
}

/// The `q` quantile of sorted values, interpolated between the two nearest ranks.
fn quantile(sorted: &[f64], q: f64) -> f64 {
    let at = q * (sorted.len().saturating_sub(1)) as f64;
    // Whole numbers already, between 0 and the last rank (`q` is in [0, 1]): the conversions
    // drop nothing.
    let (low, high) = (at.floor() as usize, at.ceil() as usize);
    sorted[low] + (sorted[high] - sorted[low]) * (at - at.floor())
}

/// One timed case of one variant.
struct Timed<'a> {
    variant: &'static str,
    case: &'a Value,
}

impl Timed<'_> {
    fn field(&self, key: &str) -> &str {
        self.case[key].as_str().unwrap_or("")
    }

    fn label(&self) -> String {
        format!("{}:{}", self.variant, self.field("id"))
    }
}

/// The comparisons the demand's questions read, always between cases of the same loop and the
/// same precision: medians, ratio, and whether the gap is past the noise. `a` is the first
/// named; `ratio_b_over_a` above 1 means `a` is faster.
fn compare(runs: &[(&Variant, Value)]) -> Vec<Value> {
    let timed: Vec<Timed> = runs
        .iter()
        .flat_map(|(v, r)| {
            r["cases"]
                .as_array()
                .into_iter()
                .flatten()
                .map(move |case| Timed {
                    variant: v.name,
                    case,
                })
        })
        // Only what the build timed: the loops write timings only for those; the others (the
        // cases in double precision of `apple-m1`, those of the other libraries in
        // `apple-m2-glam-scalar`) come with an empty list, there for their exactness.
        .filter(|t| t.case["timings"].as_array().is_some_and(|a| !a.is_empty()))
        .collect();
    let mut out = Vec::new();
    for a in &timed {
        for b in &timed {
            let alike =
                a.field("op") == b.field("op") && a.field("precision") == b.field("precision");
            let same_id = a.field("id") == b.field("id");
            let question = match (
                (a.variant, b.variant),
                (a.field("candidate"), b.field("candidate")),
            ) {
                (("apple-m2", "apple-m2"), ("glam", "trillion3d-math")) if alike => "Q-M1",
                (("apple-m2", "apple-m2"), ("wide", "glam")) if alike => "Q-M3",
                (("apple-m2", "apple-m2"), ("ultraviolet", "wide")) if alike => "Q-M4",
                // The rotation of a series by `wide` against the method of trillion3d-math, the
                // fastest of the forms admitted (DEC-123); against glam, it is Q-M3.
                (("apple-m2", "apple-m2"), ("wide", "trillion3d-math"))
                    if alike && a.field("op") == ROTATION_LOOP =>
                {
                    "DEC-123"
                }
                (("apple-m2", "apple-m2-glam-scalar"), ("glam", "glam")) if same_id => "Q-M5",
                (("apple-m2", "apple-m1"), _) if same_id => "Q-M6",
                _ => continue,
            };
            out.extend(pairs(question, a, b));
        }
    }
    out
}

/// The statistics of `case` at size `n`.
fn at_size<'a>(case: &'a Value, n: &Value) -> Option<&'a Value> {
    case["timings"]
        .as_array()?
        .iter()
        .find(|x| x["n"] == *n)
        .map(|x| &x["ns_per_element"])
}

fn pairs(question: &str, a: &Timed, b: &Timed) -> Vec<Value> {
    let mut out = Vec::new();
    for at in a.case["timings"].as_array().into_iter().flatten() {
        let Some(sb) = at_size(b.case, &at["n"]) else {
            continue;
        };
        let sa = &at["ns_per_element"];
        let (Some(ma), Some(mb), Some(ia), Some(ib)) = (
            sa["median"].as_f64(),
            sb["median"].as_f64(),
            sa["iqr"].as_f64(),
            sb["iqr"].as_f64(),
        ) else {
            continue;
        };
        // The shared rule between two medians; no clock step given: each sample times a
        // duration far above a step of the clock, then is divided by the count of elements,
        // so it does not fall in whole steps.
        let verdict = noise_gap((ma, ia), (mb, ib), None).words("a faster", "b faster");
        out.push(json!({
            "question": question,
            "a": a.label(),
            "b": b.label(),
            "n": at["n"],
            "median_a": ma,
            "median_b": mb,
            "ratio_b_over_a": mb / ma,
            "noise_threshold": NOISE_IQRS * ia.max(ib),
            "verdict": verdict,
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(id: &str, op: &str, precision: &str, candidate: &str, median: f64, iqr: f64) -> Value {
        json!({
            "id": id, "op": op, "precision": precision, "candidate": candidate,
            "timed_in_this_build": true,
            "timings": [{ "n": 1024, "ns_per_element": { "median": median, "iqr": iqr } }],
        })
    }

    /// A case as the loops write one they did not time: computed for its exactness, with an
    /// empty list of timings.
    fn untimed(mut case: Value) -> Value {
        case["timed_in_this_build"] = json!(false);
        case["timings"] = json!([]);
        case
    }

    /// The pairs of `question` in `found`, as (a, b).
    fn named<'a>(found: &'a [Value], question: &str) -> Vec<(&'a str, &'a str)> {
        found
            .iter()
            .filter(|c| c["question"] == question)
            .map(|c| (c["a"].as_str().unwrap_or(""), c["b"].as_str().unwrap_or("")))
            .collect()
    }

    #[test]
    fn q_m3_and_q_m4_name_the_newer_library_first() {
        let m2 = json!({ "cases": [
            case("M2/f32/glam/g", "M2", "f32", "glam", 1.0, 0.0),
            case("M2/f32/wide/w", "M2", "f32", "wide", 1.0, 0.0),
            case("M2/f32/ultraviolet/u", "M2", "f32", "ultraviolet", 1.0, 0.0),
        ]});
        let found = compare(&[(variant("apple-m2"), m2)]);
        assert_eq!(
            named(&found, "Q-M3"),
            vec![("apple-m2:M2/f32/wide/w", "apple-m2:M2/f32/glam/g")]
        );
        assert_eq!(
            named(&found, "Q-M4"),
            vec![("apple-m2:M2/f32/ultraviolet/u", "apple-m2:M2/f32/wide/w")]
        );
    }

    #[test]
    fn dec_123_compares_the_wide_rotation_to_the_method_of_trillion3d() {
        let cases = |op: &str| {
            json!({ "cases": [
                case(&format!("{op}/f32/glam/g"), op, "f32", "glam", 1.0, 0.0),
                case(&format!("{op}/f32/trillion3d-math/t"), op, "f32", "trillion3d-math", 1.0, 0.0),
                case(&format!("{op}/f32/wide/w"), op, "f32", "wide", 1.0, 0.0),
                case(&format!("{op}/f64/trillion3d-math/t"), op, "f64", "trillion3d-math", 1.0, 0.0),
            ]})
        };
        assert!(LOOP_NAMES.contains(&ROTATION_LOOP));
        let found = compare(&[(variant("apple-m2"), cases(ROTATION_LOOP))]);
        assert_eq!(
            named(&found, "DEC-123"),
            vec![(
                "apple-m2:M4-rotate/f32/wide/w",
                "apple-m2:M4-rotate/f32/trillion3d-math/t"
            )]
        );
        assert_eq!(
            named(&found, "Q-M3"),
            vec![(
                "apple-m2:M4-rotate/f32/wide/w",
                "apple-m2:M4-rotate/f32/glam/g"
            )]
        );
        let other = compare(&[(variant("apple-m2"), cases("M8"))]);
        assert!(named(&other, "DEC-123").is_empty());
    }

    #[test]
    fn loops_are_chosen_and_choose_the_result_file() {
        let chosen = |list| chosen_loops(list).ok().flatten();
        assert_eq!(chosen("M4-rotate"), Some(vec!["M4-rotate"]));
        assert_eq!(chosen("M8, M1,M8"), Some(vec!["M1", "M8"]));
        assert!(chosen_loops(&LOOP_NAMES.join(",")).is_ok_and(|l| l.is_none()));
        assert!(chosen_loops("M4").is_err());
        assert!(chosen_loops("").is_err());
        assert_eq!(output_of_loops(None), FULL_OUTPUT);
        assert_eq!(
            output_of_loops(Some(&["M4-rotate"])),
            "bench/resultats/P1/prep-maths-rotation.json"
        );
        assert_eq!(output_of_loops(Some(&["M1", "M8"])), OTHER_PARTIAL_OUTPUT);
        let files: Vec<&str> = PARTIAL_OUTPUTS.iter().map(|(_, f)| *f).collect();
        assert!(!files.contains(&FULL_OUTPUT) && !files.contains(&OTHER_PARTIAL_OUTPUT));
    }

    /// The names of the loops, read against the `name` of each entry of `LOOPS` in
    /// `kernels/src/cases.rs`, in order.
    #[test]
    fn the_loop_names_are_those_of_the_loops() {
        let source = include_str!("../kernels/src/cases.rs");
        let table = source
            .split("pub const LOOPS")
            .nth(1)
            .and_then(|rest| rest.split("\n];").next())
            .unwrap_or("");
        let names: Vec<&str> = table
            .lines()
            .filter_map(|l| l.trim().strip_prefix("name: \""))
            .filter_map(|l| l.strip_suffix("\","))
            .collect();
        assert_eq!(names, LOOP_NAMES.to_vec());
    }

    #[test]
    fn q_m6_reads_only_what_apple_m1_timed() {
        let cases = |m1: bool| {
            let double = case("M1/f64/glam/b", "M1", "f64", "glam", 2.0, 0.0);
            json!({ "cases": [
                case("M1/f32/glam/a", "M1", "f32", "glam", 1.0, 0.0),
                if m1 { untimed(double) } else { double },
            ]})
        };
        let found = compare(&[
            (variant("apple-m2"), cases(false)),
            (variant("apple-m1"), cases(true)),
        ]);
        assert_eq!(
            named(&found, "Q-M6"),
            vec![("apple-m2:M1/f32/glam/a", "apple-m1:M1/f32/glam/a")]
        );
    }

    #[test]
    fn a_build_is_checked_against_what_was_asked() {
        let compiled = |m2: bool, scalar: bool, debug: bool| {
            json!({
                "target_features": { "neon": true, "bf16": m2, "i8mm": m2 },
                "glam_scalar_math": scalar,
                "debug_assertions": debug,
            })
        };
        let (m2, scalar, m1) = (&VARIANTS[0], &VARIANTS[1], &VARIANTS[2]);
        assert!(built_as_asked(m2, &compiled(true, false, false)));
        assert!(built_as_asked(scalar, &compiled(true, true, false)));
        assert!(built_as_asked(m1, &compiled(false, false, false)));
        assert!(!built_as_asked(m2, &compiled(false, false, false)));
        assert!(!built_as_asked(m1, &compiled(true, false, false)));
        assert!(!built_as_asked(m2, &compiled(true, true, false)));
        assert!(!built_as_asked(scalar, &compiled(true, false, false)));
        assert!(!built_as_asked(m2, &compiled(true, false, true)));
        assert!(!built_as_asked(m2, &json!({})));
    }

    #[test]
    fn the_environment_is_refused_or_recorded() {
        let vars = |list: &[(&str, &str)]| -> Vec<(String, String)> {
            list.iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect()
        };
        let recorded = sort_environment(vars(&[
            ("SDKROOT", "/sdk"),
            ("PATH", "/bin"),
            ("CARGO_HOME", "/c"),
        ]));
        assert_eq!(
            recorded,
            Ok(json!({ "CARGO_HOME": "/c", "SDKROOT": "/sdk" })
                .as_object()
                .cloned()
                .unwrap_or_default())
        );
        assert_eq!(
            sort_environment(vars(&[
                ("RUSTFLAGS", ""),
                ("CARGO_PROFILE_RELEASE_LTO", "off"),
                ("SDKROOT", "/sdk"),
                ("CARGO_BUILD_RUSTFLAGS", "x"),
            ])),
            Err(vec![
                "CARGO_BUILD_RUSTFLAGS".to_owned(),
                "CARGO_PROFILE_RELEASE_LTO".to_owned(),
                "RUSTFLAGS".to_owned(),
            ])
        );
    }

    #[test]
    fn the_variants_take_turns() {
        let order = |run| variant_order(3, run).collect::<Vec<_>>();
        assert_eq!(order(0), vec![0, 1, 2]);
        assert_eq!(order(1), vec![1, 2, 0]);
        assert_eq!(order(2), vec![2, 0, 1]);
        assert_eq!(order(3), vec![0, 1, 2]);
        assert_eq!(variant_order(1, 5).collect::<Vec<_>>(), vec![0]);
    }

    #[test]
    fn merging_refuses_runs_that_differ() {
        let run = |id: &str, n: u64| {
            json!({ "cases": [{ "id": id, "check_failed": [], "timings": [
                { "n": n, "passes_per_sample": 1, "samples_ns_per_element": [1.0] }
            ]}]})
        };
        let mut base = run("k", 16);
        timings_mut(&mut base).for_each(first_run);
        assert!(merge_run(&mut base.clone(), &json!({})).is_err());
        assert!(merge_run(&mut base.clone(), &json!({ "cases": [] })).is_err());
        assert!(merge_run(&mut base.clone(), &run("other", 16)).is_err());
        assert!(merge_run(&mut base.clone(), &run("k", 32)).is_err());
        let no_samples = json!({ "cases": [{ "id": "k", "check_failed": [], "timings": [
            { "n": 16, "passes_per_sample": 1 }
        ]}]});
        assert!(merge_run(&mut base.clone(), &no_samples).is_err());
        let no_check = json!({ "cases": [{ "id": "k", "timings": [] }] });
        assert!(merge_run(&mut base.clone(), &no_check).is_err());
        // A base not put in the merged form has no lists to extend.
        assert!(merge_run(&mut run("k", 16), &run("k", 16)).is_err());
        assert!(merge_run(&mut base, &run("k", 16)).is_ok());
    }

    /// What `xtask/src/provenance.rs` records and this bench neither refuses nor records: the
    /// C tools of a build script and their flags, the jobs shared with another build tool, and
    /// Cargo's own log. The loops have no C to build and run no build tool beside Cargo.
    const LEFT_OUT_OF_XTASK: [&str; 8] = [
        "AR",
        "CC",
        "CFLAGS",
        "CXX",
        "CXXFLAGS",
        "MAKEFLAGS",
        "CARGO_MAKEFLAGS",
        "CARGO_LOG",
    ];

    /// The lists of variables, read against those of `xtask/src/provenance.rs` from the root of
    /// the repository: the same prefixes; every variable of the bench in its list; every
    /// variable of its list in the bench or in [`LEFT_OUT_OF_XTASK`], so that a variable added
    /// there is decided here too.
    #[test]
    fn the_variable_lists_follow_xtask() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../xtask/src/provenance.rs");
        let source = std::fs::read_to_string(&path);
        assert!(source.is_ok(), "{}", path.display());
        let source = source.unwrap_or_default();
        let prefixes = bench_runner::listed_in_source(&source, "RECORDED_VARIABLE_PREFIXES");
        assert_eq!(
            prefixes,
            Some(BUILD_CHANGING_PREFIXES.map(str::to_owned).to_vec())
        );
        let theirs = bench_runner::listed_in_source(&source, "RECORDED_VARIABLES");
        assert!(theirs.as_ref().is_some_and(|l| l.len() > 10), "{theirs:?}");
        let theirs = theirs.unwrap_or_default();
        let ours: Vec<&str> = BUILD_CHANGING_VARIABLES
            .iter()
            .chain(&RECORDED_VARIABLES)
            .copied()
            .collect();
        for name in &ours {
            assert!(theirs.iter().any(|t| t == name), "{name} is not in xtask");
        }
        for name in &theirs {
            assert!(
                ours.contains(&name.as_str()) || LEFT_OUT_OF_XTASK.contains(&name.as_str()),
                "{name}: refuse it, record it, or leave it out with a reason"
            );
        }
    }

    #[test]
    fn the_pinned_profile_is_the_one_of_the_loops() {
        let manifest = include_str!("../kernels/Cargo.toml");
        let release = manifest
            .split("[profile.release]")
            .nth(1)
            .and_then(|rest| rest.split("\n[").next())
            .unwrap_or("");
        // Every key the manifest writes is pinned with the same value, but `strip`: it removes
        // the symbols of the program after it is built, and changes no instruction measured.
        let written: Vec<(&str, &str)> = release
            .lines()
            .map(|l| l.split('#').next().unwrap_or("").trim())
            .filter(|l| !l.is_empty())
            .filter_map(|l| l.split_once(" = "))
            .collect();
        assert!(written.len() >= 4, "{written:?}");
        for (key, value) in written {
            if key == "strip" {
                continue;
            }
            let pinned = PINNED_PROFILE
                .iter()
                .find_map(|s| s.strip_prefix(&format!("profile.release.{key}=")));
            assert_eq!(pinned, Some(value), "{key}");
        }
        let args = build_args(&VARIANTS[0]);
        assert_eq!(
            args.iter().filter(|a| *a == "--config").count(),
            1 + PINNED_PROFILE.len()
        );
    }

    fn variant(name: &str) -> &'static Variant {
        VARIANTS
            .iter()
            .find(|v| v.name == name)
            .unwrap_or(&VARIANTS[0])
    }

    #[test]
    fn quantiles_of_one_an_even_count_and_twenty_one() {
        assert_eq!(quantile(&[5.0], 0.5), 5.0);
        assert_eq!(quantile(&[5.0], 0.25), 5.0);
        let even = [1.0, 2.0, 3.0, 4.0];
        assert_eq!(quantile(&even, 0.5), 2.5);
        assert_eq!(quantile(&even, 0.25), 1.75);
        assert_eq!(quantile(&even, 0.75), 3.25);
        let twenty_one: Vec<f64> = (0..21).map(f64::from).collect();
        assert_eq!(quantile(&twenty_one, 0.5), 10.0);
        assert_eq!(quantile(&twenty_one, 0.25), 5.0);
        assert_eq!(quantile(&twenty_one, 0.75), 15.0);
    }

    #[test]
    fn q_m1_compares_the_same_precision_only() {
        let m2 = json!({ "cases": [
            case("M1/f32/glam/a", "M1", "f32", "glam", 1.0, 0.0),
            case("M1/f64/glam/b", "M1", "f64", "glam", 2.0, 0.0),
            case("M1/f64/trillion3d-math/c", "M1", "f64", "trillion3d-math", 3.0, 0.0),
            case("M1/f32/trillion3d-math/d", "M1", "f32", "trillion3d-math", 4.0, 0.0),
        ]});
        let found = compare(&[(variant("apple-m2"), m2)]);
        assert_eq!(
            named(&found, "Q-M1"),
            vec![
                (
                    "apple-m2:M1/f32/glam/a",
                    "apple-m2:M1/f32/trillion3d-math/d"
                ),
                (
                    "apple-m2:M1/f64/glam/b",
                    "apple-m2:M1/f64/trillion3d-math/c"
                ),
            ]
        );
    }

    #[test]
    fn variants_are_compared_case_by_case() {
        let one =
            |median| json!({ "cases": [case("M1/f32/glam/a", "M1", "f32", "glam", median, 0.1)] });
        let found = compare(&[
            (variant("apple-m2"), one(1.0)),
            (variant("apple-m2-glam-scalar"), one(2.0)),
            (variant("apple-m1"), one(1.05)),
        ]);
        let questions: Vec<&str> = found
            .iter()
            .filter_map(|c| c["question"].as_str())
            .collect();
        assert_eq!(questions, vec!["Q-M5", "Q-M6"]);
        assert_eq!(found[0]["verdict"], "a faster");
        assert_eq!(found[1]["verdict"], "in the noise");
    }

    #[test]
    fn the_noise_rule_is_twice_the_larger_interquartile_range() {
        let a = case("x", "M1", "f32", "glam", 10.0, 1.0);
        let b = case("y", "M1", "f32", "trillion3d-math", 12.0, 0.5);
        let c = case("z", "M1", "f32", "trillion3d-math", 12.5, 0.5);
        let (ta, tb, tc) = (
            Timed {
                variant: "apple-m2",
                case: &a,
            },
            Timed {
                variant: "apple-m2",
                case: &b,
            },
            Timed {
                variant: "apple-m2",
                case: &c,
            },
        );
        assert_eq!(pairs("Q-M1", &ta, &tb)[0]["verdict"], "in the noise");
        assert_eq!(pairs("Q-M1", &ta, &tc)[0]["verdict"], "a faster");
        assert_eq!(pairs("Q-M1", &tc, &ta)[0]["verdict"], "b faster");
    }

    #[test]
    fn runs_merge_their_samples() {
        let run = |samples: Value, failed: Value| {
            json!({ "cases": [{ "id": "k", "check_failed": failed, "timings": [
                { "n": 16, "passes_per_sample": 7, "samples_ns_per_element": samples }
            ]}]})
        };
        let mut base = run(json!([3.0, 1.0]), json!([]));
        timings_mut(&mut base).for_each(first_run);
        assert!(merge_run(&mut base, &run(json!([2.0]), json!([]))).is_ok());
        summarise(&mut base);
        let timing = &base["cases"][0]["timings"][0];
        assert_eq!(timing["samples_ns_per_element"], json!([3.0, 1.0, 2.0]));
        assert_eq!(timing["passes_per_sample"], json!([7, 7]));
        assert_eq!(timing["samples_per_run"], json!([2, 1]));
        assert_eq!(timing["ns_per_element"]["median"], json!(2.0));
        assert!(merge_run(&mut base, &run(json!([2.0]), json!([16]))).is_err());
        assert!(
            merge_run(
                &mut base,
                &json!({ "cases": [{ "id": "k", "check_failed": [] }] })
            )
            .is_err()
        );
    }

    #[test]
    fn the_way_back_to_the_root_matches_the_folder_of_the_loops() {
        assert_eq!(
            KERNELS_TO_ROOT.split('/').count(),
            Path::new(KERNELS).components().count()
        );
        assert!(KERNELS_TO_ROOT.split('/').all(|part| part == ".."));
    }

    #[test]
    fn samples_are_split_over_the_runs() {
        assert_eq!((0..3).map(|r| samples_of_run(21, 3, r)).sum::<u64>(), 21);
        assert_eq!(
            (0..4).map(|r| samples_of_run(21, 4, r)).collect::<Vec<_>>(),
            vec![6, 5, 5, 5]
        );
    }

    #[test]
    fn a_level_is_given_by_config_and_replays() {
        let line = replay_build(&VARIANTS[2]);
        assert!(line.contains(
            "--config 'target.aarch64-apple-darwin.rustflags=[\"-C\",\"target-cpu=apple-m1\"]'"
        ));
        assert!(line.starts_with("(cd bench/prep-maths/kernels && cargo build"));
        assert!(!line.contains('<'));
    }
}
