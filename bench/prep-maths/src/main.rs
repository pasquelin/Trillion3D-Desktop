//! The command of the preparatory bench `prep-maths`: the maths libraries that may sit under
//! `t3dd_math`, compared loop by loop on the measuring machine (README.md of the bench).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --locked --manifest-path bench/prep-maths/Cargo.toml --target-dir target/bench/prep-maths -- [--trial] [--output <file>]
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

// The widest group of a loop, one file for the command and the loops.
#[path = "../kernels/src/group.rs"]
mod group;
// The names both sides write, one file for both.
#[path = "../kernels/src/fields.rs"]
mod fields;

use bench_runner::{
    Bench, CheckedBuild, Context, CpuLevel, PINNED_RELEASE, Replays, Stop, TimedProgram, git,
    known_names_in, machine_cpu, names_given_in, noise_gap, noise_rule_text, noise_threshold,
    recorded_versions, setting_text, sorted_wholes_setting, whole_setting,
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

const VARIANTS: [Variant; 3] = [
    // Every case, at the level of the measuring machine.
    Variant {
        name: bench_runner::preparatory_cpu_level!(),
        cpu: bench_runner::PREPARATORY_CPU_LEVEL,
        features: "",
        timed: fields::ALL,
    },
    // glam without its SIMD paths (Q-M5).
    Variant {
        name: concat!(bench_runner::preparatory_cpu_level!(), "-glam-scalar"),
        cpu: bench_runner::PREPARATORY_CPU_LEVEL,
        features: "glam-scalar",
        timed: fields::GLAM,
    },
    // The floor of the engine, single precision only (Q-M6).
    Variant {
        name: "apple-m1",
        cpu: "apple-m1",
        features: "",
        timed: fields::F32,
    },
];

/// The repository of Trillion3D beside the main working tree of this one.
const SIBLING: &str = "Trillion3D-Motor";
/// The maths package in that repository.
const PACKAGE: &str = "packages/math/rust";
/// The loops: their folder, their build folder and their program.
const KERNELS_BUILD: TimedProgram<'static> = bench_runner::timed_program!("kernels", &[]);
/// The folder of the loops, relative to the root.
const KERNELS: &str = KERNELS_BUILD.folder;

const DEFAULT_SIZES: &str = "16,1024,65536,1048576";
const DEFAULT_SAMPLES: u64 = 21;
const DEFAULT_RUNS: u64 = 3;
const DEFAULT_SAMPLE_MS: u64 = 20;
const LEAST_SAMPLE_MS: u64 = 1;
const DEFAULT_WARMUP_MS: u64 = 300;
const LEAST_WARMUP_MS: u64 = 1;
const DEFAULT_SEED: u64 = 20_261_117;

/// The loop of the rotation of a series of vectors, which `wide` measures alone and compares to
/// the method of trillion3d-math (DEC-123). A test checks it is one of `fields::LOOP_NAMES`.
const ROTATION_LOOP: &str = fields::M4_ROTATE;
/// The result file of a measure of every loop.
const FULL_OUTPUT: &str = bench_runner::result_file!("P1");
/// The result file of a measure of some loops only, by the loops measured: so that it never
/// takes the place of the full result. The rotation of a series of vectors by `wide` (DEC-123)
/// is measured alone.
const PARTIAL_OUTPUTS: [(&[&str], &str); 1] = [(
    &[ROTATION_LOOP],
    bench_runner::result_file!("P1", "-rotation"),
)];
/// The result file of a measure of any other part of the loops, or of every loop in some of the
/// variants only.
const OTHER_PARTIAL_OUTPUT: &str = bench_runner::result_file!("P1", "-partial");

/// The program the bench runs and measures, as `ps` names it.
const KERNELS_PROGRAM: &str = KERNELS_BUILD.program;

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
#[derive(Debug, PartialEq, Eq, Default)]
struct PackageState {
    /// The commit of its repository.
    commit: String,
    /// The tree of the package in that commit (`<commit>:packages/math/rust`).
    tree: String,
    /// Its tracked and untracked files with changes, ignored files left out.
    changes: Vec<String>,
}

#[derive(Default)]
struct PrepMaths {
    params: Option<Params>,
    package: PackageState,
    versions: Value,
    toolchain: Value,
    /// Each variant built, by name, and its build as a line that runs again from the root: built
    /// for the host and at the level read in the build.
    replays: Replays,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepMaths::default())
}

impl PrepMaths {
    fn params(&self) -> Result<&Params, Stop> {
        bench_runner::read_before(&self.params, bench_runner::THE_SETTINGS)
    }

    fn package_state(motor: &Path) -> Result<PackageState, Stop> {
        let commit = git(motor, &["rev-parse", "HEAD"]).map_err(Stop::Failed)?;
        // Of the commit just read, not of `HEAD`, which another session may have moved since.
        let tree =
            git(motor, &["rev-parse", &format!("{commit}:{PACKAGE}")]).map_err(Stop::Failed)?;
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
            commit,
            tree,
            changes: status.lines().map(str::to_owned).collect(),
        })
    }

    /// The package read again: a failure when it differs from the one read before the build,
    /// whose message gives both states (it lands in the result set aside, `failed.json`).
    fn unchanged(&self, when: &str) -> Result<(), Stop> {
        let again = Self::package_state(&self.params()?.motor)?;
        // Another commit that leaves the package as it was changes nothing measured.
        if (&again.tree, &again.changes) != (&self.package.tree, &self.package.changes) {
            return Err(Stop::Failed(format!(
                "the maths package of Trillion3D changed {when}; it is read only. Before the \
                 build: tree {}, changes {:?}. Read again: tree {}, changes {:?}",
                self.package.tree, self.package.changes, again.tree, again.changes
            )));
        }
        Ok(())
    }
}

// The variables of the settings named more than once: each written here once.
/// The variable of the setting `runs`.
const RUNS_VAR: &str = "T3DD_PREP_MATHS_RUNS";
/// The variable of the setting `samples`.
const SAMPLES_VAR: &str = "T3DD_PREP_MATHS_SAMPLES";
/// The variable of the setting `sizes`.
const SIZES_VAR: &str = "T3DD_PREP_MATHS_SIZES";
/// The variable of the setting `t3dd_trillion3d_motor`.
const TRILLION3D_MOTOR_VAR: &str = "T3DD_TRILLION3D_MOTOR";

/// The repository of Trillion3D: the one `T3DD_TRILLION3D_MOTOR` names, or the sibling of the
/// main working tree; canonical, so that the link resolves the same from every folder.
fn locate(root: &Path) -> Result<(PathBuf, &'static str), Stop> {
    let (given, located_by) = match setting_text(TRILLION3D_MOTOR_VAR)? {
        Some(path) => (PathBuf::from(path), TRILLION3D_MOTOR_VAR),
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
    let motor = checked_package(&given)
        .map_err(|why| missing_package(&why, located_by == TRILLION3D_MOTOR_VAR))?;
    Ok((motor, located_by))
}

/// The repository `given`, canonical, its maths package checked to be the one measured; or why
/// not.
fn checked_package(given: &Path) -> Result<PathBuf, String> {
    let motor = given.canonicalize().map_err(|e| {
        format!(
            "cannot find the repository of Trillion3D at {} ({e})",
            given.display()
        )
    })?;
    let manifest = std::fs::read_to_string(motor.join(PACKAGE).join("Cargo.toml"))
        .map_err(|e| format!("cannot read the maths package of Trillion3D ({e})"))?;
    if !manifest.contains("name = \"trillion3d-math\"") {
        return Err("the package found is not trillion3d-math".into());
    }
    Ok(motor)
}

/// The stop of a run whose package is not there: a setting to correct when the variable names its
/// place (`set`), else a failure, something the bench needs missing on the machine.
fn missing_package(why: &str, set: bool) -> Stop {
    if set {
        Stop::Usage(format!("{TRILLION3D_MOTOR_VAR}: {why}"))
    } else {
        Stop::Failed(format!(
            "a repository this bench needs is missing: {why}; put it there, or name its place by {TRILLION3D_MOTOR_VAR}"
        ))
    }
}

fn read_params(root: &Path, trial: bool) -> Result<Params, Stop> {
    let sizes = sorted_wholes_setting(SIZES_VAR, DEFAULT_SIZES, 2 * group::WIDEST_GROUP)?;
    if sizes.iter().any(|n| n % group::WIDEST_GROUP != 0) {
        return Err(Stop::Usage(format!("{SIZES_VAR}: {}", group::sizes_rule())));
    }
    let least_samples = bench_runner::least_samples(trial);
    let samples = whole_setting(SAMPLES_VAR, DEFAULT_SAMPLES, least_samples)?;
    let runs = whole_setting(RUNS_VAR, DEFAULT_RUNS, 1)?;
    if runs > samples {
        return Err(Stop::Usage(format!(
            "{RUNS_VAR} ({runs}) must not exceed {SAMPLES_VAR} ({samples})"
        )));
    }
    let known: Vec<&str> = VARIANTS.iter().map(|v| v.name).collect();
    let variants: Vec<&'static Variant> =
        names_given_in(&setting_text, "T3DD_PREP_MATHS_VARIANTS", &known, &known)?
            .iter()
            .filter_map(|name| VARIANTS.iter().find(|v| v.name == *name))
            .collect();
    let loops = chosen_loops(&setting_text)?;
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
        recorded: bench_runner::rust_build_environment_or_stop()?,
    })
}

/// The loops named by `T3DD_PREP_MATHS_LOOPS`, read from `lookup`, separated by commas, in the
/// order of the demand (`bench_runner::known_names_in`); `None` when it is unset or names them
/// all. An unknown name is refused, a name given twice kept once.
fn chosen_loops(lookup: bench_runner::Lookup) -> Result<Option<Vec<&'static str>>, Stop> {
    let chosen = known_names_in(lookup, "T3DD_PREP_MATHS_LOOPS", &fields::LOOP_NAMES)?;
    Ok((chosen.len() < fields::LOOP_NAMES.len()).then_some(chosen))
}

/// The result file of a measure of `loops` (`None`: every loop), in every variant or in some only
/// (`every_variant`): the whole name is the one of every loop in every variant.
fn output_of(loops: Option<&[&str]>, every_variant: bool) -> &'static str {
    match loops {
        None if every_variant => FULL_OUTPUT,
        None => OTHER_PARTIAL_OUTPUT,
        Some(part) => PARTIAL_OUTPUTS
            .iter()
            .find(|(names, _)| *names == part)
            .map_or(OTHER_PARTIAL_OUTPUT, |(_, file)| file),
    }
}

/// The arguments of the build of `variant` at `cpu`, its level read on this machine, for the
/// host read, run in the folder of the loops.
fn build_args(variant: &Variant, cpu: &CpuLevel) -> Vec<String> {
    KERNELS_BUILD.variant_build_args(cpu, variant.name, &PINNED_RELEASE, variant.features)
}

fn program(root: &Path, variant: &Variant) -> PathBuf {
    KERNELS_BUILD.variant_path(root, variant.name)
}

/// Whether the build of `variant` is the one asked for, from what it says it was compiled for
/// (`--describe`), or why not: at `cpu`, the level of the variant, its extensions on exactly as
/// the compiler sets them there, no debug assertions (`CpuLevel::check_release_with`,
/// DEC-148); its options as asked.
fn built_as_asked(cpu: &CpuLevel, variant: &Variant, compiled: &Value) -> Result<(), String> {
    cpu.check_release_with(
        compiled,
        &json!({ fields::GLAM_SCALAR_MATH: !variant.features.is_empty() }),
    )
}

impl Bench for PrepMaths {
    bench_runner::bench_identity! {
        programs: &[KERNELS_PROGRAM],
    }

    /// Read after the settings: the loops and the variants measured choose the file.
    fn default_output(&self) -> &'static str {
        self.params.as_ref().map_or(FULL_OUTPUT, |p| {
            output_of(p.loops.as_deref(), p.variants.len() == VARIANTS.len())
        })
    }

    fn full_output(&self) -> &'static str {
        FULL_OUTPUT
    }

    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop> {
        let p = read_params(root, trial)?;
        let written = json!({
            fields::SIZES: p.sizes,
            fields::SAMPLES: p.samples,
            "runs": p.runs,
            fields::SAMPLE_MS: p.sample_ms,
            fields::WARMUP_MS: p.warmup_ms,
            fields::SEED: p.seed,
            "variants": p.variants.iter().map(|v| v.name).collect::<Vec<_>>(),
            fields::LOOPS: p.loops.as_deref().unwrap_or(&fields::LOOP_NAMES),
            "trillion3d_located_by": p.located_by,
            "build_environment": p.recorded,
        });
        self.params = Some(p);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let root = &context.root;
        let motor = self.params()?.motor.clone();
        self.package = Self::package_state(&motor)?;
        if !self.package.changes.is_empty() && !context.trial {
            return Err(Stop::Refused(format!(
                "the maths package of Trillion3D has changes; a measure reads a commit:\n{}",
                self.package.changes.join("\n")
            )));
        }
        let kernels = root.join(KERNELS);
        let link = kernels.join(fields::TRILLION3D_MATH);
        match std::fs::symlink_metadata(&link) {
            Ok(meta) if meta.file_type().is_symlink() => {
                std::fs::remove_file(&link).map_err(bench_runner::failed_on(&link))?
            }
            Ok(_) => {
                return Err(Stop::Failed(format!(
                    "{} exists and is not a link",
                    link.display()
                )));
            }
            Err(_) => {}
        }
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(motor.join(PACKAGE), &link);
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_dir(motor.join(PACKAGE), &link);
        linked.map_err(bench_runner::failed_on(&link))?;

        let wanted = [
            fields::GLAM,
            fields::WIDE,
            fields::ULTRAVIOLET,
            fields::TRILLION3D_MATH,
            "libm",
            "serde_json",
        ];
        self.versions = json!(recorded_versions(&kernels, &wanted)?);
        // The machine, read by the compiler once (its `rustc -vV` is the toolchain's); each
        // level the variants name read on it once, never assumed, before any build: a level the
        // machine cannot run is refused before a build is spent.
        let machine = machine_cpu(&kernels).map_err(Stop::Failed)?;
        self.toolchain = machine.toolchain()?;
        let variants = &self.params()?.variants;
        // Each level once, in the order the variants first name it; each variant its rank.
        let mut levels: Vec<CpuLevel> = Vec::new();
        let mut ranks: Vec<usize> = Vec::with_capacity(variants.len());
        for variant in variants {
            let rank = match levels.iter().position(|level| level.level == variant.cpu) {
                Some(rank) => rank,
                None => {
                    levels.push(machine.named(variant.cpu)?);
                    levels.len() - 1
                }
            };
            ranks.push(rank);
        }
        let mut replays = Replays::default();
        for (&variant, &rank) in variants.iter().zip(&ranks) {
            let cpu = &levels[rank];
            bench_runner::say!("building {}", variant.name);
            let built = CheckedBuild {
                folder: &kernels,
                from_root: Some(KERNELS),
                args: &build_args(variant, cpu),
                log: &context.raw.join(format!("build-{}.log", variant.name)),
                what: &cpu.build_named(&format!(
                    "the build of {} (options '{}')",
                    variant.name, variant.features
                )),
                program: &program(root, variant),
                describe: &[bench_runner::DESCRIBE_OPTION],
            }
            .run(&|compiled| built_as_asked(cpu, variant, compiled))?;
            replays.keep(variant.name, built.replay);
        }
        self.replays = replays;
        self.unchanged("during the build")
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        let sizes = bench_runner::joined(&p.sizes, bench_runner::LIST_SEPARATOR);
        let loops = p
            .loops
            .as_ref()
            .map(|names| names.join(bench_runner::LIST_SEPARATOR));
        let mut outputs: Vec<(&'static Variant, PathBuf)> = Vec::new();
        let mut runs_log = Vec::new();
        for run in 0..p.runs {
            let samples = bench_runner::share_of_run(p.samples, p.runs, run);
            for k in bench_runner::variant_order(p.variants.len(), run as usize) {
                let variant = p.variants[k];
                let output = context.raw.join(format!("{}-run{run}.json", variant.name));
                let mut command = Command::new(program(&context.root, variant));
                command
                    .args([
                        fields::VARIANT_OPTION,
                        variant.name,
                        fields::TIMED_OPTION,
                        variant.timed,
                        fields::SIZES_OPTION,
                        &sizes,
                    ])
                    .args([fields::SAMPLES_OPTION, &samples.to_string()])
                    .args([fields::SAMPLE_MS_OPTION, &p.sample_ms.to_string()])
                    .args([fields::WARMUP_MS_OPTION, &p.warmup_ms.to_string()])
                    .args([fields::SEED_OPTION, &p.seed.to_string()])
                    .args([
                        fields::ORDER_SEED_OPTION,
                        &p.seed.wrapping_add(run).to_string(),
                    ])
                    .arg(bench_runner::OUTPUT_OPTION)
                    .arg(&output);
                if run == 0 {
                    command.arg(fields::EXACTNESS_OPTION);
                }
                if let Some(names) = &loops {
                    command.args([fields::LOOPS_OPTION, names]);
                }
                let status = command
                    .status()
                    .map_err(bench_runner::not_run(KERNELS_PROGRAM))?;
                if !status.success() {
                    return Err(Stop::Failed(format!(
                        "the loops of {} failed ({status}); their output: {}",
                        variant.name,
                        output.display()
                    )));
                }
                runs_log.push(json!({
                    "run": run,
                    fields::VARIANT: variant.name,
                    fields::SAMPLES: samples,
                    "conditions_after": context.machine.conditions(),
                }));
                outputs.push((variant, output));
            }
        }
        self.unchanged("during the run")?;

        let mut merged: Vec<(&'static Variant, Value)> = Vec::new();
        for (variant, output) in outputs {
            let mut result = bench_runner::read_json(&output).map_err(Stop::Failed)?;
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
            for (key, kept) in [
                (fields::COVERAGE, &mut coverage),
                (fields::PROTOCOL, &mut protocol),
            ] {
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
                Ok(json!({
                    "name": v.name,
                    "cpu": v.cpu,
                    "features": v.features,
                    fields::TIMED: v.timed,
                    "build": self.replays.line(v.name)?,
                    "result": result,
                }))
            })
            .collect::<Result<_, Stop>>()?;
        Ok(json!({
            "trillion3d": {
                "repository": SIBLING,
                "package": PACKAGE,
                "located_by": p.located_by,
                "commit": self.package.commit,
                "package_tree": self.package.tree,
                // Read again after the build and after the run: a difference stops the launch
                // (`unchanged`), its message giving both states. A result written here is one
                // where the package stayed as read.
                "package_changes": self.package.changes,
            },
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            // Between two medians, no step of the clock given (`comparisons`).
            "noise_rule": noise_rule_text(),
            fields::COVERAGE: coverage,
            fields::PROTOCOL: protocol,
            "runs": runs_log,
            "comparisons": comparisons,
            "variants": variants,
        }))
    }
}

/// Adds the samples of `next`, a later run of the same variant, to `base` (already in the merged
/// form, see [`first_run`]): case by case, size by size. A missing part is a failure, not a skip.
fn merge_run(base: &mut Value, next: &Value) -> Result<(), String> {
    for (case, other) in bench_runner::paired_cases(base, next, fields::VARIANT)? {
        // A run that fails a check exits in error and stops the bench before any merge: the
        // `check_failed` of the first run stands for all of them.
        if other[fields::CHECK_FAILED]
            .as_array()
            .is_none_or(|f| !f.is_empty())
        {
            return Err(format!(
                "{}: a run failed its result check",
                case[fields::ID]
            ));
        }
        let Some(timings) = case[fields::TIMINGS].as_array_mut() else {
            return Err(format!("{}: a run has no timings", case[fields::ID]));
        };
        for timing in timings {
            let Some(more) = other[fields::TIMINGS]
                .as_array()
                .into_iter()
                .flatten()
                .find(|t| t[fields::N] == timing[fields::N])
            else {
                return Err(format!(
                    "{}: a run lacks n = {}",
                    other[fields::ID],
                    timing[fields::N]
                ));
            };
            bench_runner::merge_samples(timing, more, fields::SAMPLES_NS_PER_ELEMENT)
                .map_err(|why| format!("{}: {why}", other[fields::ID]))?;
        }
    }
    Ok(())
}

/// A timing of the first run of a variant put in the merged form: the passes per sample and the
/// number of samples as lists, one entry per run.
fn first_run(timing: &mut Value) {
    let passes = timing[fields::PASSES_PER_SAMPLE].take();
    let count = timing[fields::SAMPLES_NS_PER_ELEMENT]
        .as_array()
        .map_or(0, Vec::len);
    timing[fields::PASSES_PER_SAMPLE] = json!([passes]);
    timing["samples_per_run"] = json!([count]);
}

/// Every timing of every case of a run.
fn timings_mut(result: &mut Value) -> impl Iterator<Item = &mut Value> {
    result[fields::CASES]
        .as_array_mut()
        .into_iter()
        .flatten()
        .flat_map(|case| case[fields::TIMINGS].as_array_mut().into_iter().flatten())
}

/// The statistics of every timing of `result`, over all its samples.
fn summarise(result: &mut Value) {
    for timing in timings_mut(result) {
        let mut samples: Vec<f64> =
            bench_runner::written_numbers(&timing[fields::SAMPLES_NS_PER_ELEMENT]);
        samples.sort_by(f64::total_cmp);
        if samples.is_empty() {
            continue;
        }
        let (q1, median, q3) = bench_runner::quartiles(&samples);
        timing["ns_per_element"] = json!({ "median": median, "q1": q1, "q3": q3, "iqr": q3 - q1 });
    }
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
        format!("{}:{}", self.variant, self.field(fields::ID))
    }
}

/// The comparisons the demand's questions read, always between cases of the same loop and the
/// same precision: medians, ratio, and whether the gap is past the noise. `a` is the first
/// named; `ratio_b_over_a` above 1 means `a` is faster.
fn compare(runs: &[(&Variant, Value)]) -> Vec<Value> {
    let timed: Vec<Timed> = runs
        .iter()
        .flat_map(|(v, r)| {
            r[fields::CASES]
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
        .filter(|t| t.case[fields::TIMINGS].as_array().is_some_and(|a| !a.is_empty()))
        .collect();
    let mut out = Vec::new();
    for a in &timed {
        for b in &timed {
            let alike = a.field(fields::OP) == b.field(fields::OP)
                && a.field(fields::PRECISION) == b.field(fields::PRECISION);
            let same_id = a.field(fields::ID) == b.field(fields::ID);
            let question = match (
                (a.variant, b.variant),
                (a.field(fields::CANDIDATE), b.field(fields::CANDIDATE)),
            ) {
                (("apple-m2", "apple-m2"), (fields::GLAM, fields::TRILLION3D_MATH)) if alike => {
                    "Q-M1"
                }
                (("apple-m2", "apple-m2"), (fields::WIDE, fields::GLAM)) if alike => "Q-M3",
                (("apple-m2", "apple-m2"), (fields::ULTRAVIOLET, fields::WIDE)) if alike => "Q-M4",
                // The rotation of a series by `wide` against the method of trillion3d-math, the
                // fastest of the forms admitted (DEC-123); against glam, it is Q-M3.
                (("apple-m2", "apple-m2"), (fields::WIDE, fields::TRILLION3D_MATH))
                    if alike && a.field(fields::OP) == ROTATION_LOOP =>
                {
                    "DEC-123"
                }
                (("apple-m2", "apple-m2-glam-scalar"), (fields::GLAM, fields::GLAM)) if same_id => {
                    "Q-M5"
                }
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
    case[fields::TIMINGS]
        .as_array()?
        .iter()
        .find(|x| x[fields::N] == *n)
        .map(|x| &x["ns_per_element"])
}

fn pairs(question: &str, a: &Timed, b: &Timed) -> Vec<Value> {
    let mut out = Vec::new();
    for at in a.case[fields::TIMINGS].as_array().into_iter().flatten() {
        let Some(sb) = at_size(b.case, &at[fields::N]) else {
            continue;
        };
        let sa = &at["ns_per_element"];
        let (Some((ma, ia)), Some((mb, ib))) = (
            bench_runner::written_median_iqr(sa),
            bench_runner::written_median_iqr(sb),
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
            fields::N: at[fields::N],
            "median_a": ma,
            "median_b": mb,
            "ratio_b_over_a": mb / ma,
            "noise_threshold": noise_threshold(ia, ib),
            "verdict": verdict,
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use bench_runner::test_support::{self, pinned_profile_mismatch};

    #[test]
    fn the_tree_read_is_the_one_of_the_commit_read() {
        let folder = test_support::TestFolder::new("prep-maths-package");
        let at: &Path = &folder;
        let package = at.join(PACKAGE);
        assert!(std::fs::create_dir_all(&package).is_ok());
        let commit = |text: &str| {
            assert!(std::fs::write(package.join("Cargo.toml"), text).is_ok());
            for args in [
                &["init", "--quiet"][..],
                &["add", "."],
                &[
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                    "commit",
                    "--quiet",
                    "-m",
                    "one",
                ],
            ] {
                let ran = test_support::isolated_git(at).args(args).status();
                assert!(ran.is_ok_and(|status| status.success()), "{args:?}");
            }
        };
        commit("name = \"trillion3d-math\"");
        let read = PrepMaths::package_state(at).unwrap_or_default();
        let tree = git(at, &["rev-parse", &format!("{}:{PACKAGE}", read.commit)]);
        assert_eq!(tree.as_ref(), Ok(&read.tree));
        assert_eq!(git(at, &["rev-parse", "HEAD"]), Ok(read.commit));
        assert!(checked_package(at).is_ok());
    }

    #[test]
    fn a_missing_repository_is_a_failure_and_a_wrong_setting_a_usage_error() {
        let why = checked_package(Path::new("/no/such/folder")).err();
        assert!(
            why.as_ref()
                .is_some_and(|w| w.contains("cannot find the repository"))
        );
        let why = why.unwrap_or_default();
        let missing = missing_package(&why, false);
        assert_eq!(missing.code(), bench_runner::EXIT_FAILED);
        assert!(missing.message().contains("is missing"));
        assert_eq!(missing_package(&why, true).code(), bench_runner::EXIT_USAGE);
    }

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
        assert!(fields::LOOP_NAMES.contains(&ROTATION_LOOP));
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
        let loops = |list: &str| chosen_loops(&|_: &str| Ok(Some(list.to_owned())));
        let chosen = |list| loops(list).ok().flatten();
        assert_eq!(chosen("M4-rotate"), Some(vec!["M4-rotate"]));
        assert_eq!(chosen("M8, M1,M8"), Some(vec!["M1", "M8"]));
        assert!(loops(&fields::LOOP_NAMES.join(",")).is_ok_and(|l| l.is_none()));
        assert!(chosen_loops(&|_: &str| Ok(None)).is_ok_and(|l| l.is_none()));
        assert!(loops("M4").is_err());
        assert!(loops("").is_err());
        assert_eq!(output_of(None, true), FULL_OUTPUT);
        // Some variants only are no more the whole than some loops only.
        assert_eq!(output_of(None, false), OTHER_PARTIAL_OUTPUT);
        assert_eq!(
            output_of(Some(&["M4-rotate"]), false),
            "bench/resultats/P1/prep-maths-rotation.json"
        );
        assert_eq!(output_of(Some(&["M1", "M8"]), true), OTHER_PARTIAL_OUTPUT);
        let files: Vec<&str> = PARTIAL_OUTPUTS.iter().map(|(_, f)| *f).collect();
        assert!(!files.contains(&FULL_OUTPUT) && !files.contains(&OTHER_PARTIAL_OUTPUT));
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
        let at_m2 = test_support::M2_FEATURES;
        let compiled = |m2: bool, scalar: bool, debug: bool| {
            let on: &[&str] = if m2 { &at_m2 } else { &["neon"] };
            let mut described = test_support::described("aarch64", &at_m2, on, debug);
            described["glam_scalar_math"] = json!(scalar);
            described
        };
        // Each variant at its own level, as the compiler would give it.
        let built_as_asked = |variant: &Variant, compiled: &Value| {
            let on: &[&str] = if variant.cpu == "apple-m2" {
                &at_m2
            } else {
                &["neon"]
            };
            let cpu = test_support::aarch64_level(variant.cpu, on);
            built_as_asked(&cpu, variant, compiled).is_ok()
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

    #[test]
    fn the_pinned_profile_is_the_one_of_the_loops() {
        let manifest = include_str!("../kernels/Cargo.toml");
        assert_eq!(
            pinned_profile_mismatch(manifest, "release", &PINNED_RELEASE),
            None
        );
        let m2 = test_support::aarch64_level("apple-m2", &["neon"]);
        let args = build_args(&VARIANTS[0], &m2);
        assert_eq!(
            args.iter().filter(|a| *a == "--config").count(),
            1 + PINNED_RELEASE.len()
        );
    }

    fn variant(name: &str) -> &'static Variant {
        VARIANTS
            .iter()
            .find(|v| v.name == name)
            .unwrap_or(&VARIANTS[0])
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
    fn the_noise_rule_reads_the_common_threshold() {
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
    fn a_level_is_given_by_config_and_replays() {
        // Built for the host read, never for a host written here.
        // A level of that host: whether the host takes it is `CpuLevel::named`'s, refused there and
        // tested in `bench/shared/src/cpu.rs`.
        let v3 = test_support::x86_64_level("x86-64-v3", &[]);
        let line = bench_runner::replay_in(KERNELS, build_args(&VARIANTS[2], &v3));
        assert!(line.contains(
            "--config 'target.\"x86_64-unknown-linux-gnu\".rustflags=[\"-C\",\"target-cpu=x86-64-v3\"]'"
        ));
        assert!(line.starts_with("(cd bench/prep-maths/kernels && cargo build"));
        assert!(!line.contains('<'));
    }
}
