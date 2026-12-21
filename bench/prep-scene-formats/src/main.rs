//! The command of the preparatory bench `prep-scene-formats`: the forms and readers a large
//! scene file may take, and what a safe save costs, on the measuring machine (README.md of the
//! bench, questions Q-SC1 to Q-SC7 of `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --locked --manifest-path bench/prep-scene-formats/Cargo.toml --target-dir target/bench/prep-scene-formats -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command does what is the bench's own:
//!
//! - it reads and checks every setting before anything is built;
//! - it builds the measured program (`work/`) without and with the `simd` option of
//!   toml_parser, each in a build folder of its own, the CPU level and the release profile
//!   given by `--config`; it refuses an environment that would change a build behind that, and
//!   checks that each build is the one asked for (option, level, no debug assertions, and
//!   whether winnow's `simd` feature is on);
//! - it makes a run folder in its own folder under the scratch folder (outside the repository),
//!   writes the scene files there, runs the parts in turn, the conditions of the machine read
//!   after each and every result written to the raw folder as it comes, and removes the run
//!   folder at the end, whatever the end;
//! - it computes the statistics over the samples, the comparisons with the noise rule, and the
//!   numbers each rule of the demand reads.
//!
//! Settings, besides those of `bench-runner` (a trial has smaller defaults, given second):
//!
//! | Variable | Default (measure / trial) | Meaning |
//! |----------|---------------------------|---------|
//! | `T3DD_PREP_SCENE_FORMATS_PARTS` | all | the parts to run, by name: `read,peak,parallel,floats,write,merge,durable` |
//! | `T3DD_PREP_SCENE_FORMATS_SIZES` | `10000,100000,1000000` / `1000,5000` | object counts of the scene files; the largest is the one of Q-SC2, Q-SC3, Q-SC4 (whole file) and Q-SC7 |
//! | `T3DD_PREP_SCENE_FORMATS_SAMPLES` | 15 / 2 | samples per timed case; at least 10 for a measure |
//! | `T3DD_PREP_SCENE_FORMATS_RUNS` | 3 / 2 | launches of the reading part per build, the builds in turn; at most the samples |
//! | `T3DD_PREP_SCENE_FORMATS_SAMPLE_MS` | 200 / 1 | least duration of a sample, in ms |
//! | `T3DD_PREP_SCENE_FORMATS_WARMUP_MS` | 500 / 1 | warm-up of each case, in ms (at least one pass) |
//! | `T3DD_PREP_SCENE_FORMATS_SEED` | 20261117 | seed of the data and of the order of the samples |
//! | `T3DD_PREP_SCENE_FORMATS_CHUNKS` | `65536,262144,1048576,4194304` / `65536,1048576` | slice sizes of Q-SC2, in bytes |
//! | `T3DD_PREP_SCENE_FORMATS_THREADS` | `1,2,4,6,8` / `1,2` | thread counts of Q-SC2 |
//! | `T3DD_PREP_SCENE_FORMATS_BLOCK_CHUNK` | 1048576 | slice size of the one-thread reading block by block (Q-SC1, Q-SC3), in bytes |
//! | `T3DD_PREP_SCENE_FORMATS_PEAK_RUNS` | 3 / 1 | launches per case of the peak memory measure |
//! | `T3DD_PREP_SCENE_FORMATS_KDL_MEMORY_LIMIT` | 8589934592 | bytes: kdl is not read at a size whose foreseen peak passes this |
//! | `T3DD_PREP_SCENE_FORMATS_KDL_FIRST_FACTOR` | 100 | the peak of kdl foreseen at the smallest size, times its file: no peak is measured below it to foresee from |
//! | `T3DD_PREP_SCENE_FORMATS_FLOAT_TIMING_VALUES` | 1048576 / 10000 | values per pass of the float timing |
//! | `T3DD_PREP_SCENE_FORMATS_FLOAT_EXACT_VALUES` | 10000000 / 100000 | values per type of the exactness check |
//! | `T3DD_PREP_SCENE_FORMATS_MERGE_TRIALS` | 1000 / 5 | trials per layout of Q-SC5 |
//! | `T3DD_PREP_SCENE_FORMATS_MERGE_BASE_OBJECTS` | 10000 / 1000 | objects of the base file of Q-SC5 |
//! | `T3DD_PREP_SCENE_FORMATS_MERGE_ADDED` | 20 | objects each author adds |
//! | `T3DD_PREP_SCENE_FORMATS_MERGE_CHANGED` | 50 | objects whose field each author changes |
//! | `T3DD_PREP_SCENE_FORMATS_MERGE_THREADS` | `auto` | threads of Q-SC5 (not timed); `auto`: the parallelism the system reports |
//! | `T3DD_PREP_SCENE_FORMATS_DURABLE_COUNTS` | `1,16,256` / `1,16` | file counts of Q-SC6 |
//! | `T3DD_PREP_SCENE_FORMATS_DURABLE_BYTES` | `65536,1048576` | file sizes of Q-SC6, in bytes |
//! | `T3DD_PREP_SCENE_FORMATS_DURABLE_SAMPLES` | 11 / 2 | samples per configuration of Q-SC6; at least 10 for a measure |
//! | `T3DD_PREP_SCENE_FORMATS_DURABLE_WARMUP_ROUNDS` | 1 | untimed rounds of Q-SC6 first |
//! | `T3DD_PREP_SCENE_FORMATS_SCRATCH` | the system's temporary folder | the folder under which the bench writes its files, in a folder of its own (`t3dd-prep-scene-formats`); outside the repository |
//! | `T3DD_PREP_SCENE_FORMATS_DURABLE_DIR` | the system's temporary folder | the same for the saves of Q-SC6, which time the disk: keep it on the machine's volume |
//! | `T3DD_PREP_SCENE_FORMATS_TIME` | `/usr/bin/time` | the program that reads a process's peak memory (`-l`) |
//! | `T3DD_PREP_SCENE_FORMATS_GIT` | `git` | the git of Q-SC5 |

#[path = "../work/src/forms.rs"]
mod forms;
mod summary;
// The names both sides write, one file for both.
#[path = "../work/src/fields.rs"]
mod fields;

use bench_runner::{
    Bench, CheckedBuild, Context, CpuLevel, PINNED_RELEASE, Resolved, RunFolder, Stop,
    TimedProgram, VariantOutput, bench_folder, chosen_part, known_names_in, mode_setting,
    named_level, noise_rule_text, recorded_versions, setting_text, sorted_wholes_setting, text_in,
    whole_setting,
};
use forms::FORMS;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

/// What an interrupted run left in a folder of the bench, removed at the start.
const LEFT_AND_REMOVED: &str = "left_by_an_interrupted_run_and_removed";

/// One build of the measured program.
struct Variant {
    name: &'static str,
    features: &'static str,
    simd: bool,
}

const VARIANTS: [Variant; 2] = [
    Variant {
        name: fields::BASE,
        features: "",
        simd: false,
    },
    // toml_parser's vectorised path (Q-SC1, rule 7): only its cases are timed in this build.
    Variant {
        name: fields::SIMD,
        features: fields::SIMD,
        simd: true,
    },
];

/// The folder and the program of `WORK_PROGRAM`, short names for their many uses.
const WORK: &str = WORK_PROGRAM.folder;
const PROGRAM: &str = WORK_PROGRAM.program;
/// The winnow that toml_parser reads with, as `Cargo.lock` of `work/` pins it: its `simd`
/// feature is what the `simd` option turns on.
const PARSER_WINNOW: &str = "winnow@1.0.5";

/// The start of the ids of the toml_parser cases.
pub(crate) const PARSER_CASES: &str = "toml_parser/";

const PARTS: [&str; 7] = [
    fields::READ,
    fields::PEAK,
    fields::PARALLEL,
    fields::FLOATS,
    fields::WRITE,
    fields::MERGE,
    fields::DURABLE,
];

/// The result file: the published one when the whole bench is measured, otherwise named after what
/// is measured ([`variant_parts`]).
static OUTPUT: VariantOutput = VariantOutput::new(bench_runner::result_file!("P1"));

/// What the result file of a measure of `parts` adds to the published name: nothing when every part
/// runs, else the parts run, in the order of [`PARTS`].
fn variant_parts(parts: &[&str]) -> Vec<String> {
    chosen_part(&PARTS, &|part| parts.contains(&part))
        .into_iter()
        .collect()
}

/// The settings of the bench, as read.
struct Params {
    parts: Vec<&'static str>,
    sizes: Vec<u64>,
    samples: u64,
    runs: u64,
    sample_ms: u64,
    warmup_ms: u64,
    seed: u64,
    chunks: Vec<u64>,
    threads: Vec<u64>,
    block_chunk: u64,
    peak_runs: u64,
    kdl_memory_limit: u64,
    kdl_first_factor: u64,
    float_timing_values: u64,
    float_exact_values: u64,
    merge_trials: u64,
    merge_base_objects: u64,
    merge_added: u64,
    merge_changed: u64,
    merge_threads: u64,
    merge_threads_from: String,
    durable_counts: Vec<u64>,
    durable_bytes: Vec<u64>,
    durable_samples: u64,
    durable_warmup_rounds: u64,
    /// The bench's own folders under the folders given: the files, and the saves of Q-SC6.
    scratch: Resolved,
    durable_dir: Resolved,
    time: String,
    git: String,
    recorded: Map<String, Value>,
}

impl Params {
    fn largest(&self) -> u64 {
        self.sizes.iter().copied().max().unwrap_or(0)
    }

    fn runs_part(&self, part: &str) -> bool {
        self.parts.contains(&part)
    }

    fn variants(&self) -> impl Iterator<Item = &'static Variant> {
        let simd = self.runs_part(fields::READ);
        VARIANTS.iter().filter(move |v| !v.simd || simd)
    }
}

#[derive(Default)]
struct PrepSceneFormats {
    params: Option<Params>,
    /// The level of the builds, read by the compiler on this machine at the build.
    cpu: Option<CpuLevel>,
    versions: Value,
    toolchain: Value,
    builds: Vec<Value>,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepSceneFormats::default())
}

// The variables of the settings named more than once: each written here once.
/// The variable of the setting `kdl_first_factor`.
const KDL_FIRST_FACTOR_VAR: &str = "T3DD_PREP_SCENE_FORMATS_KDL_FIRST_FACTOR";
/// The variable of the setting `merge_base_objects`.
const MERGE_BASE_OBJECTS_VAR: &str = "T3DD_PREP_SCENE_FORMATS_MERGE_BASE_OBJECTS";
/// The variable of the setting `merge_changed`.
const MERGE_CHANGED_VAR: &str = "T3DD_PREP_SCENE_FORMATS_MERGE_CHANGED";
/// The variable of the setting `runs`.
const RUNS_VAR: &str = "T3DD_PREP_SCENE_FORMATS_RUNS";
/// The variable of the setting `samples`.
const SAMPLES_VAR: &str = "T3DD_PREP_SCENE_FORMATS_SAMPLES";

fn read_params(root: &Path, trial: bool) -> Result<Params, Stop> {
    let pick =
        |measure: &'static str, in_trial: &'static str| if trial { in_trial } else { measure };
    // Always in the order of PARTS, each once: the peak part sets what the reading skips.
    let parts = known_names_in(&setting_text, "T3DD_PREP_SCENE_FORMATS_PARTS", &PARTS)?;
    let least_samples = bench_runner::least_samples(trial);
    let samples = mode_setting(SAMPLES_VAR, trial, 15, 2, least_samples)?;
    let runs = mode_setting(RUNS_VAR, trial, 3, 2, 1)?;
    if runs > samples {
        return Err(Stop::Usage(format!(
            "{RUNS_VAR} ({runs}) must not exceed {SAMPLES_VAR} ({samples})"
        )));
    }
    let merge_base_objects = mode_setting(MERGE_BASE_OBJECTS_VAR, trial, 10_000, 1000, 1)?;
    let merge_changed = whole_setting(MERGE_CHANGED_VAR, 50, 1)?;
    // The half of the base rounded up, never twice the changed: no whole passes the largest.
    if merge_changed >= merge_base_objects.div_ceil(2) {
        return Err(Stop::Usage(format!(
            "{MERGE_BASE_OBJECTS_VAR} must exceed twice {MERGE_CHANGED_VAR}"
        )));
    }
    let (merge_threads, merge_threads_from) =
        match bench_runner::derived_or_whole("T3DD_PREP_SCENE_FORMATS_MERGE_THREADS")? {
            None => (
                bench_runner::pair::units_or_one(),
                format!(
                    "{}: std::thread::available_parallelism",
                    bench_runner::DERIVED
                ),
            ),
            Some(threads) => (threads, "set".to_owned()),
        };
    Ok(Params {
        parts,
        sizes: sorted_wholes_setting(
            "T3DD_PREP_SCENE_FORMATS_SIZES",
            pick("10000,100000,1000000", "1000,5000"),
            // At least two objects: the parallel reading needs a block after the first.
            2,
        )?,
        samples,
        runs,
        sample_ms: mode_setting("T3DD_PREP_SCENE_FORMATS_SAMPLE_MS", trial, 200, 1, 1)?,
        warmup_ms: mode_setting("T3DD_PREP_SCENE_FORMATS_WARMUP_MS", trial, 500, 1, 1)?,
        seed: whole_setting("T3DD_PREP_SCENE_FORMATS_SEED", 20_261_117, 0)?,
        chunks: sorted_wholes_setting(
            "T3DD_PREP_SCENE_FORMATS_CHUNKS",
            pick("65536,262144,1048576,4194304", "65536,1048576"),
            1,
        )?,
        threads: sorted_wholes_setting(
            "T3DD_PREP_SCENE_FORMATS_THREADS",
            pick("1,2,4,6,8", "1,2"),
            1,
        )?,
        block_chunk: whole_setting("T3DD_PREP_SCENE_FORMATS_BLOCK_CHUNK", 1_048_576, 1)?,
        peak_runs: mode_setting("T3DD_PREP_SCENE_FORMATS_PEAK_RUNS", trial, 3, 1, 1)?,
        kdl_memory_limit: whole_setting("T3DD_PREP_SCENE_FORMATS_KDL_MEMORY_LIMIT", 8 << 30, 1)?,
        kdl_first_factor: whole_setting(KDL_FIRST_FACTOR_VAR, 100, 1)?,
        float_timing_values: mode_setting(
            "T3DD_PREP_SCENE_FORMATS_FLOAT_TIMING_VALUES",
            trial,
            1 << 20,
            10_000,
            1,
        )?,
        float_exact_values: mode_setting(
            "T3DD_PREP_SCENE_FORMATS_FLOAT_EXACT_VALUES",
            trial,
            10_000_000,
            100_000,
            1,
        )?,
        merge_trials: mode_setting("T3DD_PREP_SCENE_FORMATS_MERGE_TRIALS", trial, 1000, 5, 1)?,
        merge_base_objects,
        merge_added: whole_setting("T3DD_PREP_SCENE_FORMATS_MERGE_ADDED", 20, 1)?,
        merge_changed,
        merge_threads,
        merge_threads_from,
        durable_counts: sorted_wholes_setting(
            "T3DD_PREP_SCENE_FORMATS_DURABLE_COUNTS",
            pick("1,16,256", "1,16"),
            1,
        )?,
        durable_bytes: sorted_wholes_setting(
            "T3DD_PREP_SCENE_FORMATS_DURABLE_BYTES",
            "65536,1048576",
            1,
        )?,
        durable_samples: mode_setting(
            "T3DD_PREP_SCENE_FORMATS_DURABLE_SAMPLES",
            trial,
            11,
            2,
            least_samples,
        )?,
        durable_warmup_rounds: whole_setting(
            "T3DD_PREP_SCENE_FORMATS_DURABLE_WARMUP_ROUNDS",
            1,
            0,
        )?,
        scratch: own_folder(root, "T3DD_PREP_SCENE_FORMATS_SCRATCH")?,
        durable_dir: own_folder(root, "T3DD_PREP_SCENE_FORMATS_DURABLE_DIR")?,
        time: setting_text("T3DD_PREP_SCENE_FORMATS_TIME")?
            .unwrap_or_else(|| "/usr/bin/time".into()),
        git: setting_text("T3DD_PREP_SCENE_FORMATS_GIT")?.unwrap_or_else(|| fields::GIT.into()),
        recorded: bench_runner::rust_build_environment_or_stop()?,
    })
}

/// The measured program, each variant built into a folder of its own. Its versions are read with
/// the variants, not by `TimedBuild::build_at_machine_level`.
const WORK_PROGRAM: TimedProgram<'static> = bench_runner::timed_program!("work", &[]);

/// The arguments of the build of `variant` at `cpu`, for the host read, run in the folder of the
/// measured program.
fn build_args(variant: &Variant, cpu: &CpuLevel) -> Vec<String> {
    WORK_PROGRAM.variant_build_args(cpu, variant.name, &PINNED_RELEASE, variant.features)
}

fn program(root: &Path, variant: &Variant) -> PathBuf {
    WORK_PROGRAM.variant_path(root, variant.name)
}

/// Whether the build of `variant` is the one asked for, from what it says it was compiled for,
/// or why not: at the level `cpu`, its extensions on exactly as the compiler sets them there, no
/// debug assertions (`CpuLevel::check_release_with`, DEC-148); its `simd` option as asked.
fn built_as_asked(cpu: &CpuLevel, variant: &Variant, compiled: &Value) -> Result<(), String> {
    cpu.check_release_with(compiled, &json!({ fields::SIMD: variant.simd }))
}

/// Whether `cargo tree` shows winnow's `simd` feature on.
fn winnow_simd_on(tree: &str) -> bool {
    tree.lines()
        .any(|l| l.contains("feature \"simd\"") && l.contains("winnow"))
}

/// The bench's own folder under the folder the setting `name` gives (by default, the system's
/// temporary folder), resolved and compared with the repository (bench/shared,
/// `bench_folder`).
fn own_folder(root: &Path, name: &str) -> Result<Resolved, Stop> {
    bench_folder(root, name, WHO)
}

/// The bench, as its messages name it.
const WHO: &str = env!("CARGO_PKG_NAME");

/// The peak memory a run of `time -l` reports: (`peak memory footprint`, `maximum resident set
/// size`), in bytes.
fn peak_of(report: &str) -> Option<(u64, u64)> {
    let find = |label: &str| {
        report.lines().find_map(|l| {
            l.trim()
                .strip_suffix(label)
                .and_then(|n| n.trim().parse::<u64>().ok())
        })
    };
    Some((
        find("peak memory footprint")?,
        find("maximum resident set size")?,
    ))
}

impl PrepSceneFormats {
    fn params(&self) -> Result<&Params, Stop> {
        bench_runner::read_before(&self.params, bench_runner::THE_SETTINGS)
    }
}

/// What a part needs to run the measured program.
struct Runner<'a> {
    context: &'a Context,
    /// The level the builds were made at.
    cpu: &'a CpuLevel,
    run_folder: PathBuf,
    sample_ms: u64,
    warmup_ms: u64,
}

impl Runner<'_> {
    /// Runs `part` of the build `variant` with `args`; its output in the raw folder under
    /// `name`; returns its result, after checking it comes from the build asked for.
    fn part(
        &self,
        variant: &Variant,
        part: &str,
        args: &[String],
        name: &str,
    ) -> Result<Value, Stop> {
        let output = self.context.raw.join(format!("{name}.json"));
        let status = Command::new(program(&self.context.root, variant))
            .arg(part)
            .args(args)
            .arg(bench_runner::OUTPUT_OPTION)
            .arg(&output)
            .status()
            .map_err(bench_runner::not_run(PROGRAM))?;
        if !status.success() {
            return Err(Stop::Failed(format!(
                "the part {part} of {} failed ({status})",
                variant.name
            )));
        }
        let mut value = bench_runner::read_json(&output).map_err(Stop::Failed)?;
        if let Err(why) = built_as_asked(self.cpu, variant, &value[fields::COMPILED]) {
            return Err(Stop::Failed(format!(
                "the part {part} ran a build other than {}: {why}",
                variant.name
            )));
        }
        Ok(value[fields::RESULT].take())
    }

    fn data(&self) -> PathBuf {
        self.run_folder.join("data")
    }

    /// The arguments a timed part ends with: its samples, the seed of their order, and the
    /// least duration and warm-up of a sample.
    fn timed(&self, samples: u64, order_seed: u64) -> [String; 8] {
        [
            "--samples".into(),
            samples.to_string(),
            "--order-seed".into(),
            order_seed.to_string(),
            "--sample-ms".into(),
            self.sample_ms.to_string(),
            "--warmup-ms".into(),
            self.warmup_ms.to_string(),
        ]
    }
}

impl Bench for PrepSceneFormats {
    bench_runner::bench_identity! {
        variant_output: OUTPUT,
        programs: &[PROGRAM],
    }

    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop> {
        let p = read_params(root, trial)?;
        OUTPUT.name(&variant_parts(&p.parts));
        let written = json!({
            "parts": p.parts,
            fields::SIZES: p.sizes,
            fields::SAMPLES: p.samples,
            "runs": p.runs,
            "sample_ms": p.sample_ms,
            "warmup_ms": p.warmup_ms,
            fields::SEED: p.seed,
            fields::CHUNKS: p.chunks,
            fields::THREADS: p.threads,
            "block_chunk": p.block_chunk,
            "peak_runs": p.peak_runs,
            "kdl_memory_limit": p.kdl_memory_limit,
            "kdl_first_factor": p.kdl_first_factor,
            "float_timing_values": p.float_timing_values,
            "float_exact_values": p.float_exact_values,
            "merge_trials": p.merge_trials,
            "merge_base_objects": p.merge_base_objects,
            "merge_added": p.merge_added,
            "merge_changed": p.merge_changed,
            "merge_threads": p.merge_threads,
            "merge_threads_from": p.merge_threads_from,
            "durable_counts": p.durable_counts,
            "durable_bytes": p.durable_bytes,
            "durable_samples": p.durable_samples,
            "durable_warmup_rounds": p.durable_warmup_rounds,
            fields::SCRATCH: p.scratch.folder.display().to_string(),
            "durable_dir": p.durable_dir.folder.display().to_string(),
            "time": p.time,
            fields::GIT: p.git,
            "cpu": bench_runner::PREPARATORY_CPU_LEVEL,
            "build_environment": p.recorded,
        });
        self.params = Some(p);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let work = context.root.join(WORK);
        let wanted = [
            "toml_parser",
            fields::TOML,
            "serde_json",
            fields::RON,
            fields::KDL,
            fields::ZMIJ,
            fields::RYU,
            "memchr",
            "rustix",
            "winnow",
            "serde",
            "libc",
        ];
        self.versions = json!(recorded_versions(&work, &wanted)?);
        // The level of the builds, read by the compiler on this machine, never assumed; the
        // toolchain, as that read printed it (`rustc -vV`).
        let cpu = named_level(&work, bench_runner::PREPARATORY_CPU_LEVEL)?;
        self.toolchain = cpu.toolchain()?;
        let variants: Vec<&Variant> = self.params()?.variants().collect();
        for variant in variants {
            bench_runner::say!("building {}", variant.name);
            let built = CheckedBuild {
                folder: &work,
                from_root: Some(WORK),
                args: &build_args(variant, &cpu),
                log: &context.raw.join(format!("build-{}.log", variant.name)),
                what: &cpu.build_named(&format!(
                    "the build of {} (simd {})",
                    variant.name, variant.simd
                )),
                program: &program(&context.root, variant),
                describe: &[fields::DESCRIBE],
            }
            .run(&|compiled| built_as_asked(&cpu, variant, compiled))?;
            let mut tree_args = vec![
                fields::TREE,
                "--locked",
                "-e",
                "features",
                "-i",
                PARSER_WINNOW,
            ];
            if !variant.features.is_empty() {
                tree_args.extend(["--features", variant.features]);
            }
            let tree = text_in(&work, bench_runner::CARGO, &tree_args).map_err(Stop::Failed)?;
            let parser_winnow_simd = winnow_simd_on(&tree);
            if parser_winnow_simd != variant.simd {
                return Err(Stop::Failed(format!(
                    "the build of {}: winnow's simd feature is {} ({PARSER_WINNOW}); cargo tree \
                     says:\n{tree}",
                    variant.name,
                    if variant.simd { "off" } else { fields::ON }
                )));
            }
            self.builds.push(json!({
                fields::NAME: variant.name,
                "features": variant.features,
                "cpu": bench_runner::PREPARATORY_CPU_LEVEL,
                "build": built.replay,
                fields::COMPILED: built.compiled,
                "parser_winnow_simd": parser_winnow_simd,
            }));
        }
        self.cpu = Some(cpu);
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let mut progress = Progress::new();
        let measured = self.measure(context, &mut progress);
        measured.map_err(|stop| kept_on_failure(stop, &progress, context))
    }
}

/// What a run has measured so far: the raw results of the parts, and the log of the parts.
struct Progress {
    out: Map<String, Value>,
    log: Vec<Value>,
    /// The start of the part going on.
    clock: Instant,
}

impl Progress {
    fn new() -> Self {
        Progress {
            out: Map::new(),
            log: Vec::new(),
            clock: Instant::now(),
        }
    }

    /// Records the end of a part: its duration and the conditions of the machine after it; the
    /// log written again to the raw folder. A log that cannot be written is said and stops
    /// nothing: the result holds it too (`parts`), and hours of measure are not lost for a copy.
    fn done(&mut self, context: &Context, mut entry: Value) {
        entry["seconds"] = json!(self.clock.elapsed().as_secs_f64());
        entry["conditions_after"] = context.machine.conditions();
        self.log.push(entry);
        self.clock = Instant::now();
        if let Err(e) = write_raw(context, "parts", &json!(self.log)) {
            bench_runner::say!("the log of the parts is not kept, the measure goes on: {e}");
        }
    }

    /// The raw result `key`, kept and written to the raw folder under `name`.
    fn keep(&mut self, context: &Context, key: &str, name: &str, value: Value) -> Result<(), Stop> {
        write_raw(context, name, &value).map_err(Stop::Failed)?;
        self.out.insert(key.into(), value);
        Ok(())
    }
}

/// Writes `value` to `<name>.json` in the raw folder, in place of what was there.
fn write_raw(context: &Context, name: &str, value: &Value) -> Result<(), String> {
    let path = context.raw.join(format!("{name}.json"));
    bench_runner::write_json(&path, value)
}

/// The stop of a run that failed, saying what was measured before it and where that is kept
/// (the result set aside says only what stopped the run). No raw result (the part `generate`,
/// logged, measures nothing), nothing is written and the stop is left as it is.
fn kept_on_failure(stop: Stop, progress: &Progress, context: &Context) -> Stop {
    if progress.out.is_empty() {
        return stop;
    }
    let name = "measured-before-the-failure";
    let kept = json!({ "results": progress.out, "parts": progress.log });
    let listed = |names: Vec<&str>| {
        if names.is_empty() {
            fields::NONE.to_owned()
        } else {
            names.join(", ")
        }
    };
    let fate = match write_raw(context, name, &kept) {
        Ok(()) => format!(
            "measured before the failure (parts done: {}; results: {}), kept in {}",
            listed(
                progress
                    .log
                    .iter()
                    .map(|entry| entry[fields::PART].as_str().unwrap_or("?"))
                    .collect()
            ),
            listed(progress.out.keys().map(String::as_str).collect()),
            context.raw.join(format!("{name}.json")).display()
        ),
        Err(e) => format!("what was measured before the failure could not be kept: {e}"),
    };
    // Before the reason of a refusal, which stays at the end of the message.
    stop.told(&fate)
}

impl PrepSceneFormats {
    /// The parts, in turn; each raw result kept in `progress` and in the raw folder as it comes.
    fn measure(&self, context: &Context, progress: &mut Progress) -> Result<Value, Stop> {
        let p = self.params()?;
        let (scratch_run, left) = RunFolder::make_marked(&p.scratch, WHO)?;
        // Q-SC6's own run folder, unless its folder is the scratch's: compared once that one is
        // made, so that another case or another name of one folder is seen as the same.
        let (durable_run, durable_left) = if p.runs_part(fields::DURABLE)
            && !bench_runner::same_folder(&p.scratch.folder, &p.durable_dir.folder)
        {
            let (folder, left) = RunFolder::make_marked(&p.durable_dir, WHO)?;
            (Some(folder), left)
        } else {
            (None, Vec::new())
        };
        let runner = Runner {
            context,
            cpu: bench_runner::read_before(&self.cpu, bench_runner::THE_CPU_LEVEL)?,
            run_folder: scratch_run.path().to_path_buf(),
            sample_ms: p.sample_ms,
            warmup_ms: p.warmup_ms,
        };
        let filesystem = filesystem_of(&p.scratch.folder);
        let base = &VARIANTS[0];
        progress.clock = Instant::now();

        let needs_files = [fields::READ, fields::PEAK, fields::PARALLEL]
            .iter()
            .any(|part| p.runs_part(part));
        let generated = if needs_files {
            let value = runner.part(
                base,
                fields::GENERATE,
                &[
                    "--dir".into(),
                    runner.data().display().to_string(),
                    "--sizes".into(),
                    bench_runner::joined(&p.sizes, bench_runner::LIST_SEPARATOR),
                    "--seed".into(),
                    p.seed.to_string(),
                ],
                fields::GENERATE,
            )?;
            progress.done(context, json!({ fields::PART: fields::GENERATE }));
            value
        } else {
            Value::Null
        };

        // The peak memory of kdl at each size, smallest first: a size whose peak, foreseen, passes
        // the limit is not read by kdl (the demand). The launch that measures the peak holds kdl
        // alone, and is judged by it; the reading holds the other forms of the size alongside,
        // and is judged by both.
        let mut kdl_skipped: Vec<u64> = Vec::new();
        if p.runs_part(fields::READ) || p.runs_part(fields::PEAK) {
            let mut kdl_by_size = Vec::new();
            let mut last: Option<(u64, u64)> = None;
            for &n in &p.sizes {
                // Byte counts, below 2^53: the conversions drop nothing.
                let bytes =
                    |form: &str| summary::bytes_of(&generated, n, form).unwrap_or(0.0) as u64;
                let alongside: u64 = FORMS
                    .iter()
                    .filter(|f| **f != forms::form_of(forms::KDL_TREE))
                    .map(|f| bytes(f))
                    .sum();
                let (alone, from) = match last {
                    Some((size, peak)) => (
                        peak.saturating_mul(n) / size.max(1),
                        "kdl's peak measured at the size below, times the objects".to_owned(),
                    ),
                    None => (
                        bytes(forms::form_of(forms::KDL_TREE)).saturating_mul(p.kdl_first_factor),
                        format!("the kdl file times {KDL_FIRST_FACTOR_VAR}"),
                    ),
                };
                let foreseen = alone.saturating_add(alongside);
                let KdlForeseen {
                    peak_skipped,
                    reading_skipped,
                } = KdlForeseen::of(alone, alongside, p.kdl_memory_limit);
                let mut entry = json!({
                    fields::OBJECTS: n,
                    "foreseen_peak_footprint": foreseen,
                    "foreseen_kdl_alone": alone,
                    "foreseen_from": from,
                    "other_forms_bytes_held_alongside": alongside,
                    "limit": p.kdl_memory_limit,
                    "skipped": peak_skipped,
                    "reading_skipped": reading_skipped,
                });
                if reading_skipped {
                    kdl_skipped.push(n);
                }
                if !peak_skipped {
                    let measured = peak_runs(&runner, p, n, forms::KDL_TREE)?;
                    if let Some(footprint) = measured["footprint"]["median"].as_f64() {
                        last = Some((n, footprint as u64));
                    }
                    entry["measured"] = measured;
                }
                kdl_by_size.push(entry);
                progress.keep(context, "kdl_by_size", "kdl-by-size", json!(kdl_by_size))?;
            }
            progress.done(context, json!({ fields::PART: "kdl-peak" }));
        }

        if p.runs_part(fields::PEAK) {
            let n = p.largest();
            let mut cases = Vec::new();
            for case in forms::READ_CASES.iter().filter(|c| **c != forms::KDL_TREE) {
                cases.push(json!({ fields::CASE: case, fields::OBJECTS: n, "measured": peak_runs(&runner, p, n, case)? }));
            }
            let mut baselines = Vec::new();
            for form in FORMS {
                let case = format!("baseline/{form}");
                baselines.push(json!({ "form": form, fields::OBJECTS: n, "measured": peak_runs(&runner, p, n, &case)? }));
            }
            progress.keep(
                context,
                "q_sc3_raw",
                fields::PEAK,
                json!({ fields::CASES: cases, "baselines": baselines }),
            )?;
            progress.done(context, json!({ fields::PART: fields::PEAK }));
        }

        if p.runs_part(fields::READ) {
            let variants: Vec<&Variant> = p.variants().collect();
            let skip: Vec<String> = kdl_skipped
                .iter()
                .map(|n| forms::sized_case(forms::KDL_TREE, n))
                .collect();
            // The toml_parser cases, the same list in both builds (rule 7 compares them), the
            // builds in turn; then the other cases, in the base build, in a launch of their own.
            let (parser_cases, other_cases): (Vec<&str>, Vec<&str>) = forms::READ_CASES
                .iter()
                .copied()
                .partition(|c| c.starts_with(PARSER_CASES));
            let mut runs = Vec::new();
            for run in 0..p.runs {
                let samples = bench_runner::share_of_run(p.samples, p.runs, run);
                let launches = bench_runner::variant_order(variants.len(), run as usize)
                    .map(|k| (variants[k], &parser_cases, "toml_parser"))
                    .chain(std::iter::once((base, &other_cases, "others")));
                for (variant, cases, group) in launches {
                    let mut args = vec![
                        "--dir".into(),
                        runner.data().display().to_string(),
                        "--sizes".into(),
                        bench_runner::joined(&p.sizes, bench_runner::LIST_SEPARATOR),
                        "--cases".into(),
                        cases.join(bench_runner::LIST_SEPARATOR),
                        "--skip".into(),
                        if skip.is_empty() {
                            bench_runner::arguments::EMPTY_LIST.into()
                        } else {
                            skip.join(bench_runner::LIST_SEPARATOR)
                        },
                        "--chunk".into(),
                        p.block_chunk.to_string(),
                    ];
                    args.extend(runner.timed(samples, p.seed.wrapping_add(run)));
                    let result = runner.part(
                        variant,
                        fields::READ,
                        &args,
                        &format!("read-{}-{group}-run{run}", variant.name),
                    )?;
                    runs.push(json!({ "build": variant.name, fields::CASES: group, "run": run, fields::SAMPLES: samples, fields::RESULT: result }));
                    progress.out.insert(
                        "q_sc1_raw".into(),
                        json!({ "runs": runs, "kdl_skipped_at": kdl_skipped }),
                    );
                    progress.done(
                        context,
                        json!({ fields::PART: fields::READ, "build": variant.name, fields::CASES: group, "run": run }),
                    );
                }
            }
        }

        if p.runs_part(fields::PARALLEL) {
            let mut args = vec![
                "--dir".into(),
                runner.data().display().to_string(),
                "--objects".into(),
                p.largest().to_string(),
                "--chunks".into(),
                bench_runner::joined(&p.chunks, bench_runner::LIST_SEPARATOR),
                "--threads".into(),
                bench_runner::joined(&p.threads, bench_runner::LIST_SEPARATOR),
            ];
            args.extend(runner.timed(p.samples, p.seed));
            let value = runner.part(base, fields::PARALLEL, &args, fields::PARALLEL)?;
            progress.out.insert("q_sc2_raw".into(), value);
            progress.done(context, json!({ fields::PART: fields::PARALLEL }));
        }

        if p.runs_part(fields::FLOATS) {
            let mut args = vec![
                "--timing-values".into(),
                p.float_timing_values.to_string(),
                "--exact-values".into(),
                p.float_exact_values.to_string(),
                "--seed".into(),
                p.seed.to_string(),
            ];
            args.extend(runner.timed(p.samples, p.seed));
            let value = runner.part(base, fields::FLOATS, &args, fields::FLOATS)?;
            progress.out.insert("q_sc4_floats_raw".into(), value);
            progress.done(context, json!({ fields::PART: fields::FLOATS }));
        }

        if p.runs_part(fields::WRITE) {
            let mut args = vec![
                "--objects".into(),
                p.largest().to_string(),
                "--seed".into(),
                p.seed.to_string(),
            ];
            args.extend(runner.timed(p.samples, p.seed));
            let value = runner.part(base, fields::WRITE, &args, fields::WRITE)?;
            progress.out.insert("q_sc4_write_raw".into(), value);
            progress.done(context, json!({ fields::PART: fields::WRITE }));
        }

        if p.runs_part(fields::MERGE) {
            let args = vec![
                "--trials".into(),
                p.merge_trials.to_string(),
                "--base-objects".into(),
                p.merge_base_objects.to_string(),
                "--added".into(),
                p.merge_added.to_string(),
                "--changed".into(),
                p.merge_changed.to_string(),
                "--seed".into(),
                p.seed.to_string(),
                "--scratch".into(),
                runner.run_folder.join(fields::MERGE).display().to_string(),
                "--git".into(),
                p.git.clone(),
                "--threads".into(),
                p.merge_threads.to_string(),
            ];
            let value = runner.part(base, fields::MERGE, &args, fields::MERGE)?;
            progress.out.insert("q_sc5".into(), value);
            progress.done(context, json!({ fields::PART: fields::MERGE }));
        }

        let durable_filesystem = if p.runs_part(fields::DURABLE) {
            let run_folder = durable_run.as_ref().unwrap_or(&scratch_run);
            let args = vec![
                "--dir".into(),
                run_folder
                    .path()
                    .join(fields::DURABLE)
                    .display()
                    .to_string(),
                "--counts".into(),
                bench_runner::joined(&p.durable_counts, bench_runner::LIST_SEPARATOR),
                "--sizes".into(),
                bench_runner::joined(&p.durable_bytes, bench_runner::LIST_SEPARATOR),
                "--warmup-rounds".into(),
                p.durable_warmup_rounds.to_string(),
                "--samples".into(),
                p.durable_samples.to_string(),
                "--order-seed".into(),
                p.seed.to_string(),
            ];
            let filesystem = filesystem_of(&p.durable_dir.folder);
            let value = runner.part(base, fields::DURABLE, &args, fields::DURABLE)?;
            progress.out.insert("q_sc6_raw".into(), value);
            progress.done(context, json!({ fields::PART: fields::DURABLE }));
            filesystem
        } else {
            Value::Null
        };
        drop(durable_run);
        drop(scratch_run);

        let summary = summary::summarise(&progress.out, &generated, p.largest());
        Ok(json!({
            "builds": self.builds,
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            fields::SCRATCH: {
                fields::FOLDER: p.scratch.folder.display().to_string(),
                "filesystem": filesystem,
                LEFT_AND_REMOVED: left,
                "removed_at_the_end": true,
            },
            fields::DURABLE: {
                fields::FOLDER: p.durable_dir.folder.display().to_string(),
                "filesystem": durable_filesystem,
                LEFT_AND_REMOVED: durable_left,
            },
            // The shared rule between two medians, no step of the clock given: each sample is
            // a time per pass, a pass lasting many steps of the clock.
            "noise_rule": noise_rule_text(),
            "dataset": generated,
            "parts": progress.log,
            "results": summary,
        }))
    }
}

/// What the memory foreseen for kdl at a size leaves out.
#[derive(Debug, PartialEq, Eq)]
struct KdlForeseen {
    /// The launch that measures its peak, which holds kdl alone (Q-SC3).
    peak_skipped: bool,
    /// The reading, which holds the other forms alongside (Q-SC1).
    reading_skipped: bool,
}

impl KdlForeseen {
    /// From the bytes kdl takes `alone`, those held `alongside` by the reading, and the `limit`.
    fn of(alone: u64, alongside: u64, limit: u64) -> KdlForeseen {
        KdlForeseen {
            peak_skipped: alone > limit,
            reading_skipped: alone.saturating_add(alongside) > limit,
        }
    }
}

/// The volume of `folder`: its line of `df -P`, and the line of `mount` for its device.
fn filesystem_of(folder: &Path) -> Value {
    let df = text_in(folder, "df", &["-P", "."]).unwrap_or_else(|e| e);
    // The line of `mount` starts with the device `df` names first on its second line.
    let mount_line_start = df
        .lines()
        .nth(1)
        .and_then(|l| l.split_whitespace().next())
        .map(|device| format!("{device} on "));
    let mount = mount_line_start.and_then(|prefix| {
        let all = text_in(folder, "mount", &[]).ok()?;
        all.lines()
            .find(|l| l.starts_with(&prefix))
            .map(str::to_owned)
    });
    json!({ "df": df, "mount": mount })
}

/// The peak memory of `case` at `n` objects, over `peak_runs` launches under `time -l`, each
/// checked to come from the build asked for; written to the raw folder.
fn peak_runs(runner: &Runner, p: &Params, n: u64, case: &str) -> Result<Value, Stop> {
    let base = &VARIANTS[0];
    let mut footprints = Vec::new();
    let mut resident = Vec::new();
    let mut reading = Value::Null;
    for _ in 0..p.peak_runs {
        let output = Command::new(&p.time)
            .arg("-l")
            .arg(program(&runner.context.root, base))
            .args([fields::PEAK, "--dir"])
            .arg(runner.data())
            .args([
                "--objects",
                &n.to_string(),
                "--case",
                case,
                "--chunk",
                &p.block_chunk.to_string(),
            ])
            .output()
            .map_err(|e| Stop::Failed(format!("{}: {e}", p.time)))?;
        let report = String::from_utf8_lossy(&output.stderr);
        if !output.status.success() {
            return Err(Stop::Failed(format!(
                "the peak of {case} at {n} failed: {report}"
            )));
        }
        let (footprint, rss) = peak_of(&report)
            .ok_or_else(|| Stop::Failed(format!("{}: no peak in its report: {report}", p.time)))?;
        footprints.push(footprint as f64);
        resident.push(rss as f64);
        let mut printed = bench_runner::json_of(
            &format!("the peak of {case} at {n}"),
            &String::from_utf8_lossy(&output.stdout),
        )?;
        if let Err(why) = built_as_asked(runner.cpu, base, &printed[fields::COMPILED]) {
            return Err(Stop::Failed(format!(
                "the peak of {case} at {n} ran a build other than {}: {why}",
                base.name
            )));
        }
        reading = printed[fields::RESULT].take();
    }
    let value = json!({
        "footprint": bench_runner::spread(&footprints),
        "max_resident": bench_runner::spread(&resident),
        "footprint_samples": footprints,
        "max_resident_samples": resident,
        "reading": reading,
    });
    write_raw(
        runner.context,
        &format!("peak-{}-{n}", case.replace('/', "-")),
        &value,
    )
    .map_err(Stop::Failed)?;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_of_parts_never_takes_the_published_name() {
        assert!(variant_parts(&PARTS).is_empty());
        OUTPUT.name(&variant_parts(&[fields::READ, fields::MERGE]));
        let bench = PrepSceneFormats::default();
        assert_eq!(
            bench.default_output(),
            "bench/resultats/P1/prep-scene-formats-read-merge.json"
        );
        // The name of the whole is the one refused to a part.
        assert_eq!(
            bench.full_output(),
            "bench/resultats/P1/prep-scene-formats.json"
        );
    }
    use bench_runner::test_support::{self, pinned_profile_mismatch, toolchain_mismatch};

    #[test]
    fn the_parser_winnow_is_the_locked_one() {
        let lock = include_str!("../work/Cargo.lock");
        let version = PARSER_WINNOW.trim_start_matches("winnow@");
        assert!(lock.contains(&format!("name = \"winnow\"\nversion = \"{version}\"")));
    }

    #[test]
    fn the_pinned_profile_is_the_one_of_the_work() {
        let manifest = include_str!("../work/Cargo.toml");
        assert_eq!(
            pinned_profile_mismatch(manifest, "release", &PINNED_RELEASE),
            None
        );
    }

    #[test]
    fn both_projects_take_the_toolchain_of_the_root_and_refuse_an_unused_dependency() {
        let toolchain = include_str!("../../../rust-toolchain.toml");
        for (name, manifest) in [
            ("Cargo.toml", include_str!("../Cargo.toml")),
            ("work/Cargo.toml", include_str!("../work/Cargo.toml")),
        ] {
            assert_eq!(toolchain_mismatch(name, manifest, toolchain), None);
        }
    }

    #[test]
    fn a_build_is_checked_against_what_was_asked() {
        let at_m2 = test_support::M2_FEATURES;
        let cpu = test_support::aarch64_level(bench_runner::PREPARATORY_CPU_LEVEL, &at_m2);
        let compiled = |simd: bool, m2: bool, debug: bool| {
            let on: &[&str] = if m2 { &at_m2 } else { &["neon"] };
            let mut described = test_support::described("aarch64", &at_m2, on, debug);
            described["simd"] = json!(simd);
            described
        };
        let built_as_asked =
            |variant, compiled: &Value| built_as_asked(&cpu, variant, compiled).is_ok();
        assert!(built_as_asked(&VARIANTS[0], &compiled(false, true, false)));
        assert!(built_as_asked(&VARIANTS[1], &compiled(true, true, false)));
        assert!(!built_as_asked(&VARIANTS[0], &compiled(true, true, false)));
        assert!(!built_as_asked(&VARIANTS[1], &compiled(true, false, false)));
        assert!(!built_as_asked(&VARIANTS[0], &compiled(false, true, true)));
        assert!(!built_as_asked(&VARIANTS[0], &json!({})));
    }

    #[test]
    fn winnow_simd_is_read_from_cargo_tree() {
        let on = "winnow v1.0.5\n└── winnow feature \"simd\"\n    └── toml_parser feature \"simd\"";
        let off = "winnow v1.0.5\n└── winnow feature \"std\"";
        assert!(winnow_simd_on(on));
        assert!(!winnow_simd_on(off));
    }

    #[test]
    fn the_peak_of_kdl_is_judged_alone_and_its_reading_with_the_other_forms() {
        let skipped = |alone, alongside| {
            let foreseen = KdlForeseen::of(alone, alongside, 100);
            (foreseen.peak_skipped, foreseen.reading_skipped)
        };
        assert_eq!(skipped(60, 40), (false, false));
        assert_eq!(skipped(60, 41), (false, true));
        assert_eq!(skipped(101, 0), (true, true));
        assert_eq!(skipped(100, u64::MAX), (false, true));
    }

    #[test]
    fn the_peak_is_read_from_the_report_of_time() {
        let report = "        0.55 real         0.40 user         0.10 sys\n\
                       603668480  maximum resident set size\n\
                               0  average shared memory size\n\
                       602948424  peak memory footprint\n";
        assert_eq!(peak_of(report), Some((602_948_424, 603_668_480)));
        assert_eq!(peak_of("nothing"), None);
    }

    #[test]
    fn a_level_is_given_by_config_and_replays() {
        // Built for the host read, never for a host written here.
        let cpu = test_support::x86_64_level("x86-64-v3", &[]);
        let line = bench_runner::replay_in(WORK, build_args(&VARIANTS[1], &cpu));
        assert!(line.contains(
            "--config 'target.\"x86_64-unknown-linux-gnu\".rustflags=[\"-C\",\"target-cpu=x86-64-v3\"]'"
        ));
        assert!(line.starts_with("(cd bench/prep-scene-formats/work && cargo build"));
        assert!(line.ends_with("--features simd)"));
    }
}
