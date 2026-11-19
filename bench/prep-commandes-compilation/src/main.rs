//! The command of the preparatory bench `prep-commandes-compilation`: what the dependencies of
//! `commandes.md` cost to build, and what the forms of the host's entry point weigh in an
//! executable (README.md of the bench; demand: bench 4 of
//! `docs/plan/P1-bancs-preparatoires/commandes.md`).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --manifest-path bench/prep-commandes-compilation/Cargo.toml --target-dir target/bench/prep-commandes-compilation -- [--trial] [--output <file>]
//! ```
//!
//! The machine side is `bench-runner`'s. Each trial, each leaf of `leaves/` (in an order
//! drawn from a seed written in the result, drawn again at each trial) is copied with the echo
//! server it may use and the toolchain file of the repository into one folder outside the
//! repository (the same path for every copy, its path also remapped out of what is compiled),
//! then built there: in `dev`, cold (an empty build folder), after a one-line edit, with no
//! change; the host-side leaves and the witness also in `release`, cold, and their executable
//! weighed. Every build is offline, locked, and runs alone: a trial whose build waits for the
//! lock of Cargo's package cache is made again once, in a fresh copy; a second wait stops the
//! bench. The first trials, warm-up trials made the same way, are a precaution against what
//! may be cold in the machine at the first trial: they are thrown out of every statistic, and
//! published apart; rule (c) alone reads them, to refuse an executable's size that moves.
//!
//! Settings, besides those of `bench-runner`:
//!
//! | Variable | Default | Meaning |
//! |----------|---------|---------|
//! | `T3DD_PREP_COMPILATION_LEAVES` | all of them | the leaves, by name without `leaf-` |
//! | `T3DD_PREP_COMPILATION_TRIALS` | 5 | measured trials of each build, after the warm-up |
//! | `T3DD_PREP_COMPILATION_WARMUP_TRIALS` | 1 | warm-up trials of each build, made first and thrown out of every statistic (rule (c) alone reads them, to refuse a size that moves), published apart; at least one |
//! | `T3DD_PREP_COMPILATION_RELEASE_LEAVES` | those of `h-a,h-b,h-c,witness` measured | leaves also built in release and weighed, among these four and the leaves measured; empty (`""`): none |
//! | `T3DD_PREP_COMPILATION_RULE_MIN_TRIALS` | 3 | trials of each leaf rule (a) needs; fewer: `not measured`, and a warning at the start when `T3DD_PREP_COMPILATION_TRIALS` is under it |
//! | `T3DD_PREP_COMPILATION_SEED` | 20261117 | seed of the order of the leaves |
//! | `T3DD_PREP_COMMANDES_TMPDIR` | `$TMPDIR` | folder of the copies and their build folders, outside the repository |
//! | `T3DD_PREP_COMMANDES_CPU` | the machine's | CPU level of the release builds; unset or empty: the host's, as `rustc --print target-cpus` names it |

use bench_runner::{Bench, Context, Gap, Stop, text_in, whole_setting};
use prep_commandes_common::{
    self as common, EmptyList, Level, PINNED_RELEASE, Scratch, list_setting,
};
use serde_json::{Map, Value, json};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Instant;

/// The leaves, by name without `leaf-`: A, B (empty and with the fifty types), C, the
/// host-side executables, the witness, and D.
const LEAVES: [&str; 17] = [
    "a-empty",
    "a-types",
    "b-empty",
    "b-types",
    "c",
    "h-a",
    "h-b",
    "h-c",
    "witness",
    "d-nix",
    "d-mio",
    "d-tokio",
    "d-serde-json",
    "d-rmcp",
    "d-hyper",
    "d-clap",
    "d-schemars",
];

/// The folders a copy takes, relative to the root: the leaves, and the echo server the
/// host-side leaves use; their relative places are kept.
const LEAVES_FOLDER: &str = "bench/prep-commandes-compilation/leaves";
const ECHO_FOLDER: &str = "bench/prep-commandes-common/echo";

/// The Cargo configuration of the repository, relative to the root: the floor of each target, the
/// CPU level of a `dev` build of the engine (a copy outside the repository does not read it).
const CARGO_CONFIG: &str = ".cargo/config.toml";

/// The target and the CPU levels of the builds, read once with the settings.
struct Levels {
    /// The host read by `bench_runner::machine_cpu` (`CpuLevel::host`).
    target: String,
    /// The release builds': the machine's, or `T3DD_PREP_COMMANDES_CPU`.
    release_cpu: String,
    /// The flag `target-feature=<gap>` of the features by which `native` differs from
    /// [`release_cpu`](Self::release_cpu) (`CpuLevel::feature_gap`), given to the release builds
    /// after the level, written once: none for a level given by `T3DD_PREP_COMMANDES_CPU`, and
    /// most often for the machine's.
    release_gap: Option<String>,
    /// The `dev` builds': the floor of the host's target in [`CARGO_CONFIG`], none when it has
    /// none (the target's default).
    dev_cpu: Option<String>,
    /// The release level as the result writes it (`Level::written`).
    written: Value,
}

impl Levels {
    /// The `--config` value of a build, release or not, with `more` flags of `rustc`: a release
    /// build at the level and its gap, as `CpuLevel::rustflags_config` gives them, then `more`.
    fn config(&self, release: bool, more: &[&str]) -> String {
        if !release {
            return common::target_flags_config(&self.target, self.dev_cpu.as_deref(), more);
        }
        let flags: Vec<&str> = self
            .release_gap
            .iter()
            .flat_map(|gap| ["-C", gap.as_str()])
            .chain(more.iter().copied())
            .collect();
        common::target_flags_config(&self.target, Some(&self.release_cpu), &flags)
    }
}

/// The floor of `target` in [`CARGO_CONFIG`] (`config`, its text): the `target-cpu` of its
/// `[target.<target>]` table, comments left out; `None` when it has none.
fn floor_cpu<'a>(config: &'a str, target: &str) -> Option<&'a str> {
    let table = format!("[target.{target}]");
    config
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .skip_while(|l| *l != table)
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .find_map(|l| Some(l.split_once("target-cpu=")?.1.split_once('"')?.0))
}

/// The host-side leaves, by the form of the entry point they build: the leaves that use the
/// echo server.
const HOST_FORMS: [(&str, &str); 3] = [("A", "h-a"), ("B", "h-b"), ("C", "h-c")];

/// The leaves that may be built in release and weighed: the host-side executables and the
/// witness.
const WEIGHED_LEAVES: [&str; 4] = ["h-a", "h-b", "h-c", "witness"];

/// The `dev` profile of the engine (root Cargo.toml), given again by `--config`, as the
/// release profile is.
const PINNED_DEV: [&str; 5] = [
    "profile.dev.opt-level=1",
    "profile.dev.debug=\"line-tables-only\"",
    "profile.dev.incremental=true",
    "profile.dev.package.\"*\".opt-level=3",
    "profile.dev.package.\"*\".debug=false",
];

/// The echo server of the host-side leaves is a crate of the engine's kind, outside the
/// workspace of the leaves: in `dev`, it takes the profile of a crate of the engine, not that of
/// a dependency (`profile.dev.package."*"`).
const ECHO_DEV: [&str; 2] = [
    "profile.dev.package.prep-commandes-echo.opt-level=1",
    "profile.dev.package.prep-commandes-echo.debug=\"line-tables-only\"",
];

/// The folder of the copy, in the folder of the run's temporary files: one path for every
/// trial and every leaf, removed after each.
const COPY_FOLDER: &str = "copy";
/// What the path of the copy becomes in what is compiled (`--remap-path-prefix`): the size
/// of an executable does not depend on where it was built.
const COPY_REMAPPED: &str = "/copy";
/// The toolchain file of the repository, copied into each copy so that its builds take the
/// toolchain the result names.
const TOOLCHAIN_FILE: &str = "rust-toolchain.toml";
/// What Cargo writes when it waits for the lock of its package cache (another Cargo runs).
const LOCK_WAIT: &str = "Blocking waiting for file lock";

/// The symbols are removed as the release profile of the repository does.
const RELEASE_STRIP: &str = "profile.release.strip=\"symbols\"";

/// The release profile a build gives by `--config`: the engine's, and its stripping.
fn release_profile() -> Vec<&'static str> {
    PINNED_RELEASE
        .iter()
        .copied()
        .chain([RELEASE_STRIP])
        .collect()
}

/// The source of a leaf, in its folder: a library's or an executable's.
const LEAF_SOURCES: [&str; 2] = ["src/lib.rs", "src/main.rs"];

/// The edited line of a leaf, and what it becomes.
const EDITED_LINE: &str = "REVISION: u32 = 0;";

/// The setting of the leaves built in release and weighed.
const RELEASE_LEAVES_SETTING: &str = "T3DD_PREP_COMPILATION_RELEASE_LEAVES";
/// The default of the trials rule (a) needs: under it, the interquartile range of the noise
/// rule rests on too few builds (none with one).
const DEFAULT_RULE_MIN_TRIALS: u64 = 3;
/// The setting of the warm-up trials, and its default: one trial, thrown out, as a precaution
/// against what may be cold in the machine at the first trial (the page cache of the sources
/// and of the registry, the first `rustc`).
const WARMUP_TRIALS_SETTING: &str = "T3DD_PREP_COMPILATION_WARMUP_TRIALS";
const DEFAULT_WARMUP_TRIALS: u64 = 1;

struct Params {
    leaves: Vec<String>,
    trials: u64,
    warmup_trials: u64,
    rule_min_trials: u64,
    release_leaves: Vec<String>,
    seed: u64,
    temporary: PathBuf,
    recorded: Map<String, Value>,
    levels: Levels,
}

#[derive(Default)]
struct PrepCommandesCompilation {
    params: Option<Params>,
    toolchain: Value,
    versions: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepCommandesCompilation::default())
}

fn read_params(root: &Path) -> Result<Params, Stop> {
    let leaves = list_setting(
        "T3DD_PREP_COMPILATION_LEAVES",
        &LEAVES.join(","),
        &LEAVES,
        EmptyList::Refused,
    )?;
    // By default, the weighed leaves that are measured (none, when none is); a list given by
    // hand names only leaves measured.
    let release_leaves = list_setting(
        RELEASE_LEAVES_SETTING,
        &default_release_leaves(&leaves),
        &WEIGHED_LEAVES,
        EmptyList::Allowed,
    )?;
    if let Some(leaf) = release_leaves.iter().find(|l| !leaves.contains(l)) {
        return Err(Stop::Usage(format!(
            "{RELEASE_LEAVES_SETTING}: '{leaf}' is not among the leaves measured \
             (T3DD_PREP_COMPILATION_LEAVES)"
        )));
    }
    let trials = whole_setting("T3DD_PREP_COMPILATION_TRIALS", 5, 1)?;
    // At least one: the precaution against a first trial that may find the machine cold.
    let warmup_trials = whole_setting(WARMUP_TRIALS_SETTING, DEFAULT_WARMUP_TRIALS, 1)?;
    // At least two: one trial has no spread.
    let rule_min_trials = whole_setting(
        "T3DD_PREP_COMPILATION_RULE_MIN_TRIALS",
        DEFAULT_RULE_MIN_TRIALS,
        2,
    )?;
    if let Some(warning) = trials_warning(trials, rule_min_trials) {
        eprintln!("prep-commandes-compilation: {warning}");
    }
    Ok(Params {
        leaves,
        trials,
        warmup_trials,
        rule_min_trials,
        release_leaves,
        seed: whole_setting("T3DD_PREP_COMPILATION_SEED", 20_261_117, 0)?,
        temporary: common::temporary_folder(root)?,
        recorded: common::build_environment()?,
        levels: read_levels(root)?,
    })
}

/// The flag `target-feature=<gap>` of a gap of features (`CpuLevel::feature_gap`), as
/// `CpuLevel::rustflags_config` writes it; none when the gap is empty.
fn gap_flag(gap: &[String]) -> Option<String> {
    (!gap.is_empty()).then(|| format!("target-feature={}", gap.join(",")))
}

/// The levels of the builds: the release level read on the machine, the `dev` floor read in
/// [`CARGO_CONFIG`] for the host's target.
fn read_levels(root: &Path) -> Result<Levels, Stop> {
    let release = Level::read(root)?;
    let path = root.join(CARGO_CONFIG);
    let config = std::fs::read_to_string(&path)
        .map_err(|e| Stop::Failed(format!("{}: {e}", path.display())))?;
    Ok(Levels {
        dev_cpu: floor_cpu(&config, &release.cpu.host).map(str::to_owned),
        written: release.written(),
        release_gap: gap_flag(&release.cpu.feature_gap()),
        target: release.cpu.host,
        release_cpu: release.cpu.level,
    })
}

/// The warning when the trials are fewer than rule (a) needs: every build is made, and rule (a)
/// can only say `not measured`.
fn trials_warning(trials: u64, rule_min_trials: u64) -> Option<String> {
    (trials < rule_min_trials).then(|| {
        format!(
            "T3DD_PREP_COMPILATION_TRIALS = {trials} is under \
             T3DD_PREP_COMPILATION_RULE_MIN_TRIALS = {rule_min_trials}: every build is made, \
             and rule (a) can only say `not measured`"
        )
    })
}

/// The default of the leaves built in release: the weighed leaves among `leaves`, in their
/// order, separated by commas; empty when none is measured.
fn default_release_leaves(leaves: &[String]) -> String {
    WEIGHED_LEAVES
        .iter()
        .copied()
        .filter(|w| leaves.iter().any(|l| l == w))
        .collect::<Vec<_>>()
        .join(",")
}

impl PrepCommandesCompilation {
    fn params(&self) -> Result<&Params, Stop> {
        self.params
            .as_ref()
            .ok_or_else(|| Stop::Failed("the settings were not read".into()))
    }
}

/// The folder of the source of a leaf, in a copy.
fn leaf_folder(copy: &Path, leaf: &str) -> PathBuf {
    copy.join(LEAVES_FOLDER).join(format!("leaf-{leaf}"))
}

/// The arguments of a build of `leaf` in the copy at `copy`, at `levels`.
fn build_args(
    copy: &Path,
    target: &Path,
    leaf: &str,
    release: bool,
    levels: &Levels,
) -> Vec<String> {
    let manifest = copy.join(LEAVES_FOLDER).join("Cargo.toml");
    let remap = format!("--remap-path-prefix={}={COPY_REMAPPED}", copy.display());
    let mut args: Vec<String> = vec![
        "build".into(),
        "--offline".into(),
        "--locked".into(),
        "--manifest-path".into(),
        manifest.display().to_string(),
        "--package".into(),
        format!("leaf-{leaf}"),
        "--target-dir".into(),
        target.display().to_string(),
        "--config".into(),
        levels.config(release, &[&remap]),
    ];
    let mut profile: Vec<&str> = if release {
        args.push("--release".into());
        release_profile()
    } else {
        PINNED_DEV.to_vec()
    };
    if !release && HOST_FORMS.iter().any(|(_, host)| *host == leaf) {
        profile.extend(ECHO_DEV);
    }
    for setting in profile {
        args.extend(["--config".into(), setting.into()]);
    }
    args
}

/// Why a trial gave no measure.
enum Refused {
    /// A build waited for the lock of Cargo's package cache (another Cargo ran): its time holds
    /// the wait. Its log.
    LockWait(PathBuf),
    /// Anything else: the bench stops.
    Stop(Stop),
}

impl From<Stop> for Refused {
    fn from(stop: Stop) -> Self {
        Self::Stop(stop)
    }
}

/// One build: its wall time, and the packages Cargo says it compiled.
#[derive(Clone, Copy)]
struct Built {
    seconds: f64,
    compiled: u64,
}

/// Runs one build of `cargo`, timed; refused when it waited for the lock of Cargo's package
/// cache (that wait is in its time).
fn timed_build(folder: &Path, args: &[String], log: &Path) -> Result<Built, Refused> {
    let start = Instant::now();
    let output = Command::new("cargo")
        .args(args)
        .current_dir(folder)
        .env("CARGO_TERM_COLOR", "never")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Stop::Failed(format!("cargo: {e}")))?;
    let seconds = start.elapsed().as_secs_f64();
    let errors = String::from_utf8_lossy(&output.stderr);
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .and_then(|mut file| write!(file, "$ cargo {}\n{errors}", args.join(" ")))
        .map_err(|e| Stop::Failed(format!("{}: {e}", log.display())))?;
    if !output.status.success() {
        return Err(Stop::Failed(format!("a build failed; its log: {}", log.display())).into());
    }
    if errors.contains(LOCK_WAIT) {
        return Err(Refused::LockWait(log.to_path_buf()));
    }
    let compiled = errors
        .lines()
        .filter(|l| l.trim_start().starts_with("Compiling "))
        .count() as u64;
    Ok(Built { seconds, compiled })
}

/// Copies the files of `from` that a build reads (manifests, lock files, sources) into `to`.
fn copy_tree(from: &Path, to: &Path) -> Result<(), Stop> {
    let fail = |e: std::io::Error, p: &Path| Stop::Failed(format!("{}: {e}", p.display()));
    std::fs::create_dir_all(to).map_err(|e| fail(e, to))?;
    for entry in std::fs::read_dir(from).map_err(|e| fail(e, from))? {
        let entry = entry.map_err(|e| fail(e, from))?;
        let name = entry.file_name();
        let path = entry.path();
        if path.is_dir() {
            if name != "target" {
                copy_tree(&path, &to.join(&name))?;
            }
        } else {
            std::fs::copy(&path, to.join(&name)).map_err(|e| fail(e, &path))?;
        }
    }
    Ok(())
}

/// What one trial of one leaf measured.
struct Trial {
    cold: Built,
    incremental: Built,
    no_change: Built,
    release: Option<(Built, u64)>,
}

/// One trial of one leaf, in a fresh copy (what a trial refused left of it is removed first).
fn trial(
    context: &Context,
    scratch: &Path,
    leaf: &str,
    which: &Which,
    release: bool,
    levels: &Levels,
) -> Result<Trial, Refused> {
    let copy = scratch.join(COPY_FOLDER);
    if copy.exists() {
        std::fs::remove_dir_all(&copy)
            .map_err(|e| Stop::Failed(format!("{}: {e}", copy.display())))?;
    }
    copy_tree(&context.root.join(LEAVES_FOLDER), &copy.join(LEAVES_FOLDER))?;
    copy_tree(&context.root.join(ECHO_FOLDER), &copy.join(ECHO_FOLDER))?;
    let toolchain = context.root.join(TOOLCHAIN_FILE);
    std::fs::copy(&toolchain, copy.join(TOOLCHAIN_FILE))
        .map_err(|e| Stop::Failed(format!("{}: {e}", toolchain.display())))?;
    let log = context.raw.join(which.log_of(leaf));
    let args = build_args(&copy, &copy.join("target-dev"), leaf, false, levels);
    let cold = timed_build(&copy, &args, &log)?;
    if cold.compiled == 0 {
        return Err(Stop::Failed(format!(
            "leaf-{leaf}: the cold build compiled nothing; its log: {}",
            log.display()
        ))
        .into());
    }
    let source = LEAF_SOURCES
        .iter()
        .map(|s| leaf_folder(&copy, leaf).join(s))
        .find(|p| p.exists())
        .ok_or_else(|| Stop::Failed(format!("leaf-{leaf}: no source")))?;
    let text = std::fs::read_to_string(&source)
        .map_err(|e| Stop::Failed(format!("{}: {e}", source.display())))?;
    if !text.contains(EDITED_LINE) {
        return Err(Stop::Failed(format!("leaf-{leaf}: no line `{EDITED_LINE}` to edit")).into());
    }
    let edited = text.replacen(
        EDITED_LINE,
        &format!("REVISION: u32 = {};", which.number + 1),
        1,
    );
    std::fs::write(&source, edited)
        .map_err(|e| Stop::Failed(format!("{}: {e}", source.display())))?;
    let incremental = timed_build(&copy, &args, &log)?;
    let no_change = timed_build(&copy, &args, &log)?;
    if incremental.compiled == 0 || no_change.compiled != 0 {
        return Err(Stop::Failed(format!(
            "leaf-{leaf}: the edit compiled {} packages, the build with no change {}; its log: {}",
            incremental.compiled,
            no_change.compiled,
            log.display()
        ))
        .into());
    }
    let release = if release {
        let target = copy.join("target-release");
        let args = build_args(&copy, &target, leaf, true, levels);
        let built = timed_build(&copy, &args, &log)?;
        let program = target.join("release").join(format!("leaf-{leaf}"));
        let size = std::fs::metadata(&program)
            .map_err(|e| Stop::Failed(format!("{}: {e}", program.display())))?
            .len();
        Some((built, size))
    } else {
        None
    };
    std::fs::remove_dir_all(&copy).map_err(|e| Stop::Failed(format!("{}: {e}", copy.display())))?;
    Ok(Trial {
        cold,
        incremental,
        no_change,
        release,
    })
}

/// One trial of one leaf; made again once, in a fresh copy, when a build waited for the lock of
/// Cargo's package cache, and the bench stopped at a second wait. Whether it was made again.
fn trial_once_again(
    context: &Context,
    scratch: &Path,
    leaf: &str,
    which: &Which,
    release: bool,
    levels: &Levels,
) -> Result<(Trial, bool), Stop> {
    let mut again = false;
    loop {
        match trial(context, scratch, leaf, which, release, levels) {
            Ok(one) => return Ok((one, again)),
            Err(Refused::Stop(stop)) => return Err(stop),
            Err(Refused::LockWait(log)) if !again => {
                eprintln!(
                    "leaf-{leaf}, {which}: a build waited for the lock of Cargo's package cache \
                     (another Cargo ran), its time holds the wait: this trial of the leaf is \
                     made again, once, in a fresh copy; its log: {}",
                    log.display()
                );
                again = true;
            }
            Err(Refused::LockWait(log)) => {
                return Err(Stop::Failed(format!(
                    "leaf-{leaf}, {which}: a build waited again for the lock of Cargo's package \
                     cache: another Cargo keeps running, the bench stops; its log: {}",
                    log.display()
                )));
            }
        }
    }
}

/// Which trial is made: its label and its rank among the trials of that label (the warm-up
/// trials, or the measured ones), as the messages and the logs say it; and its number among all
/// the trials, warm-up included, from which its order and its edit are drawn.
struct Which {
    label: &'static str,
    /// What its logs carry before its rank: `w` for a warm-up trial, `t` for a measured one.
    log_tag: &'static str,
    rank: u64,
    of: u64,
    number: u64,
}

impl Which {
    /// The name of the log of this trial of `leaf`, in the raw folder: `build-<leaf>-w<rank>.log`
    /// for a warm-up trial, `build-<leaf>-t<rank>.log` for a measured one.
    fn log_of(&self, leaf: &str) -> String {
        format!("build-{leaf}-{}{}.log", self.log_tag, self.rank)
    }
}

impl std::fmt::Display for Which {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {} of {}", self.label, self.rank + 1, self.of)
    }
}

/// A cold build compiles as many packages at every trial as at the first: the packages of its
/// cold builds, in dev then in release when it has one.
fn same_packages_cold(
    leaf: &str,
    first: (u64, Option<u64>),
    this: (u64, Option<u64>),
) -> Result<(), Stop> {
    if this != first {
        return Err(Stop::Failed(format!(
            "leaf-{leaf}: a cold build compiled {} packages ({:?} in release), the first {} ({:?})",
            this.0, this.1, first.0, first.1
        )));
    }
    Ok(())
}

/// SplitMix64: a small generator, the same sequence from the same seed.
fn next_draw(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The positions `0..count` in an order drawn from `seed` (Fisher and Yates): no leaf always
/// follows the same one.
fn drawn_order(count: usize, seed: u64) -> Vec<usize> {
    let mut order: Vec<usize> = (0..count).collect();
    let mut state = seed;
    for last in (1..count).rev() {
        let pick = (next_draw(&mut state) % (last as u64 + 1)) as usize;
        order.swap(last, pick);
    }
    order
}

/// The statistics of some seconds.
fn stats(values: &[f64]) -> Value {
    let mut sorted = values.to_vec();
    common::summary(&mut sorted)
}

impl Bench for PrepCommandesCompilation {
    fn name(&self) -> &'static str {
        "prep-commandes-compilation"
    }

    fn default_output(&self) -> &'static str {
        "bench/resultats/P1/prep-commandes-compilation.json"
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/prep-commandes-compilation/Cargo.toml --target-dir target/bench/prep-commandes-compilation --"
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        &[]
    }

    fn settings(&mut self, root: &Path, _trial: bool) -> Result<Value, Stop> {
        let p = read_params(root)?;
        let written = json!({
            "leaves": p.leaves,
            "trials": p.trials,
            "warmup_trials": p.warmup_trials,
            "rule_min_trials": p.rule_min_trials,
            "release_leaves": p.release_leaves,
            "seed": p.seed,
            "dev_cpu": p.levels.dev_cpu,
            "release_cpu": p.levels.release_cpu,
            "release_cpu_level": p.levels.written,
            "dev_profile": PINNED_DEV,
            "echo_dev_profile": ECHO_DEV,
            "release_profile": release_profile(),
            "copy_remapped_to": COPY_REMAPPED,
            "temporary_folder": p.temporary.display().to_string(),
            "build_environment": p.recorded,
        });
        self.params = Some(p);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let manifest = format!("{LEAVES_FOLDER}/Cargo.toml");
        // Every package downloaded and unpacked now: the builds run offline.
        text_in(
            &context.root,
            "cargo",
            &["fetch", "--locked", "--manifest-path", &manifest],
        )
        .map_err(Stop::Failed)?;
        self.toolchain = common::toolchain(&context.root)?;
        self.versions = common::resolved_versions(
            &context.root,
            &manifest,
            "",
            &[
                "serde",
                "serde_json",
                "schemars",
                "tokio",
                "rmcp",
                "hyper",
                "hyper-util",
                "clap",
                "mio",
                "nix",
            ],
        )?;
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        let scratch = Scratch::create(&p.temporary, "compilation")?;
        let made = run_trials(
            &p.leaves,
            p.warmup_trials,
            p.trials,
            p.seed,
            |leaf, which| {
                let release = p.release_leaves.iter().any(|l| l == leaf);
                trial_once_again(context, scratch.path(), leaf, which, release, &p.levels)
            },
            || context.machine.conditions(),
        )?;
        drop(scratch);
        Ok(json!({
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "noise_rule": common::NOISE_RULE,
            "seed": p.seed,
            "warmup_trials": made.warmup_log,
            "trials": made.log,
            "rules": {
                "a_schemars": schemars_rule(&made.measured, p.rule_min_trials),
                "c_host_forms": host_forms(&made.measured, &made.warm),
            },
            "leaves": made.measured.iter().map(|(leaf, trials)| leaf_json(leaf, trials, warm_of(&made.warm, leaf))).collect::<Vec<_>>(),
            "warmup_leaves": made.warm.iter().map(|(leaf, trials)| warmup_json(leaf, trials)).collect::<Vec<_>>(),
        }))
    }
}

/// The trials made: the warm-up trials, thrown out of every statistic (rule (c) alone reads
/// them, to refuse a size that moves) and published apart, then the measured trials; each with
/// its log.
struct Made {
    warm: Vec<(String, Vec<Trial>)>,
    measured: Vec<(String, Vec<Trial>)>,
    warmup_log: Vec<Value>,
    log: Vec<Value>,
}

/// Makes `warmup` trials of every leaf, then `trials` more, each trial in an order drawn from
/// `seed` and its number: the warm-up trials come first, as a precaution against what may be
/// cold in the machine then (the page cache of the sources and of the registry, the first
/// `rustc`). `one` makes one trial of a leaf (and says whether it was made again after a lock
/// wait); `conditions` reads the machine after each trial. A cold build compiles as many
/// packages at every trial, warm-up included, as at the first.
fn run_trials(
    leaves: &[String],
    warmup: u64,
    trials: u64,
    seed: u64,
    mut one: impl FnMut(&str, &Which) -> Result<(Trial, bool), Stop>,
    conditions: impl Fn() -> Value,
) -> Result<Made, Stop> {
    let empty = || -> Vec<(String, Vec<Trial>)> {
        leaves.iter().map(|l| (l.clone(), Vec::new())).collect()
    };
    let mut made = Made {
        warm: empty(),
        measured: empty(),
        warmup_log: Vec::new(),
        log: Vec::new(),
    };
    let mut first: Vec<Option<(u64, Option<u64>)>> = vec![None; leaves.len()];
    for number in 0..warmup + trials {
        // A warm-up trial goes to the warm-up's leaves and log, ranked among the warm-up trials;
        // a measured one to the measured leaves and log, ranked among the measured trials.
        let (which, into, log) = if number < warmup {
            let which = Which {
                label: "warm-up trial",
                log_tag: "w",
                rank: number,
                of: warmup,
                number,
            };
            (which, &mut made.warm, &mut made.warmup_log)
        } else {
            let which = Which {
                label: "trial",
                log_tag: "t",
                rank: number - warmup,
                of: trials,
                number,
            };
            (which, &mut made.measured, &mut made.log)
        };
        let started = Instant::now();
        let order = drawn_order(leaves.len(), seed.wrapping_add(number));
        let mut made_again = Vec::new();
        for &at in &order {
            let leaf = &leaves[at];
            eprintln!("{which}: leaf-{leaf}");
            let (trial, again) = one(leaf, &which)?;
            if again {
                made_again.push(format!("leaf-{leaf}"));
            }
            let packages = (trial.cold.compiled, trial.release.map(|r| r.0.compiled));
            match first[at] {
                Some(seen) => same_packages_cold(leaf, seen, packages)?,
                None => first[at] = Some(packages),
            }
            into[at].1.push(trial);
        }
        // Read before the entry is written: naming the logs is not the trial's time.
        let took = started.elapsed().as_secs_f64();
        log.push(json!({
            "trial": which.rank,
            // The real name of each leaf's log, in the order of `order`.
            "logs": order.iter().map(|&at| which.log_of(&leaves[at])).collect::<Vec<_>>(),
            "order": order.iter().map(|&at| format!("leaf-{}", leaves[at])).collect::<Vec<_>>(),
            "made_again_after_a_lock_wait": made_again,
            "seconds": took,
            "conditions_after": conditions(),
        }));
    }
    Ok(made)
}

/// The trials of `leaf`, when measured.
fn trials_of<'a>(measured: &'a [(String, Vec<Trial>)], leaf: &str) -> Option<&'a [Trial]> {
    measured
        .iter()
        .find(|(l, _)| l == leaf)
        .map(|(_, t)| t.as_slice())
        .filter(|t| !t.is_empty())
}

/// The seconds of one build over the trials.
fn seconds(trials: &[Trial], pick: fn(&Trial) -> Option<f64>) -> Vec<f64> {
    trials.iter().filter_map(pick).collect()
}

fn cold(t: &Trial) -> Option<f64> {
    Some(t.cold.seconds)
}

fn incremental(t: &Trial) -> Option<f64> {
    Some(t.incremental.seconds)
}

fn no_change(t: &Trial) -> Option<f64> {
    Some(t.no_change.seconds)
}

fn release_cold(t: &Trial) -> Option<f64> {
    t.release.map(|r| r.0.seconds)
}

/// The sizes of the release executable over the trials.
fn sizes(trials: &[Trial]) -> Vec<u64> {
    trials
        .iter()
        .filter_map(|t| t.release.map(|r| r.1))
        .collect()
}

/// The size of the release executable, when every trial weighed it the same, the warm-up
/// trials `warm` among them (as the packages compiled are compared over them); `None`
/// otherwise, or with no measured trial.
fn one_size(trials: &[Trial], warm: &[Trial]) -> Option<u64> {
    // A guard only: the lists of measured trials are never empty, since `trials_of` gives none
    // empty (`host_forms`) and every leaf has at least one measured trial
    // (T3DD_PREP_COMPILATION_TRIALS ≥ 1; `leaf_json`, which reads `Made::measured`); a size read
    // from the warm-up alone is never the size of the measured trials.
    if trials.is_empty() {
        return None;
    }
    let mut weighed = warm.iter().chain(trials).map(|t| t.release.map(|r| r.1));
    let first = weighed.next().flatten()?;
    weighed.all(|s| s == Some(first)).then_some(first)
}

/// The warm-up trials of `leaf`; none when it has none.
fn warm_of<'a>(warm: &'a [(String, Vec<Trial>)], leaf: &str) -> &'a [Trial] {
    trials_of(warm, leaf).unwrap_or(&[])
}

/// A leaf's trials: each build's seconds and packages, and their statistics; the executable's
/// size at each measured trial and at each warm-up trial, and whether it was the same at every
/// one, the warm-up included.
fn leaf_json(leaf: &str, trials: &[Trial], warm: &[Trial]) -> Value {
    let (c, i, n, r) = (
        seconds(trials, cold),
        seconds(trials, incremental),
        seconds(trials, no_change),
        seconds(trials, release_cold),
    );
    json!({
        "leaf": leaf,
        "dev": {
            "cold_seconds": c,
            "incremental_seconds": i,
            "no_change_seconds": n,
            "cold": stats(&c),
            "incremental": stats(&i),
            "no_change": stats(&n),
            "packages_compiled_cold": trials.iter().map(|t| t.cold.compiled).collect::<Vec<_>>(),
            "packages_compiled_incremental": trials.iter().map(|t| t.incremental.compiled).collect::<Vec<_>>(),
        },
        "release": if r.is_empty() { Value::Null } else { json!({
            "cold_seconds": r,
            "cold": stats(&r),
            "packages_compiled_cold": trials.iter().filter_map(|t| t.release.map(|r| r.0.compiled)).collect::<Vec<_>>(),
            "executable_bytes": sizes(trials),
            "warmup_executable_bytes": sizes(warm),
            "executable_bytes_same_every_trial": one_size(trials, warm).is_some(),
        })},
    })
}

/// A leaf's warm-up trials, published apart: the seconds of each build and the executable's
/// size, without a statistic: no rule draws a figure from them (rule (c) uses their sizes only
/// to check that the size does not move).
fn warmup_json(leaf: &str, trials: &[Trial]) -> Value {
    let r = seconds(trials, release_cold);
    json!({
        "leaf": leaf,
        "dev": {
            "cold_seconds": seconds(trials, cold),
            "incremental_seconds": seconds(trials, incremental),
            "no_change_seconds": seconds(trials, no_change),
        },
        "release": if r.is_empty() { Value::Null } else { json!({
            "cold_seconds": r,
            "executable_bytes": sizes(trials),
        })},
    })
}

/// What one criterion of rule (a) gives: the noise rule (DEC-103) between the medians of A and
/// B, without a threshold (DEC-130).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Reading {
    /// B costs more than A beyond the noise, whatever the gap.
    Justified,
    /// In the noise.
    InTheNoise,
    /// B costs less than A beyond the noise: `schemars` adds nothing.
    NotDearer,
    /// A measure missing, or too few trials.
    NotMeasured,
}

impl Reading {
    /// The reading of the noise rule between A and B, A first (`common::noise_gap_of`); `None`:
    /// not measured.
    fn of(gap: Option<Gap>) -> Self {
        match gap {
            // A's median under B's beyond the noise: B − A is no noise.
            Some(Gap::FirstLower) => Self::Justified,
            Some(Gap::SecondLower) => Self::NotDearer,
            // Read without the step of the clock, the rule never says « below the clock »; were
            // it to, it would tell no more than the noise.
            Some(Gap::InTheNoise | Gap::BelowTheClock) => Self::InTheNoise,
            None => Self::NotMeasured,
        }
    }

    /// Its name in the result.
    fn as_str(self) -> &'static str {
        match self {
            Self::Justified => "justified",
            Self::InTheNoise => "in the noise",
            Self::NotDearer => "b not dearer",
            Self::NotMeasured => "not measured",
        }
    }
}

/// (a) B − A, at the crate of fifty types, read by DEC-130: beyond the noise (DEC-103, on the
/// medians), cold or incremental, whatever the gap, the gap of the stack (no `schemars` in the
/// core) is justified by the build too; in the noise, `in the noise`; a measure missing, or
/// fewer than `min_trials` trials of a leaf, `null`. The gaps are published beside, without a
/// threshold; the empty leaves published.
fn schemars_rule(measured: &[(String, Vec<Trial>)], min_trials: u64) -> Value {
    let pair = |a: &str, b: &str| {
        let (ta, tb) = (trials_of(measured, a), trials_of(measured, b));
        let enough = ta
            .zip(tb)
            .is_some_and(|(x, y)| x.len().min(y.len()) as u64 >= min_trials);
        let build = |pick: fn(&Trial) -> Option<f64>| {
            let (sa, sb) = (
                ta.map(|t| stats(&seconds(t, pick))),
                tb.map(|t| stats(&seconds(t, pick))),
            );
            let gap = match (&sa, &sb) {
                (Some(x), Some(y)) if enough => common::noise_gap_of(x, y),
                _ => None,
            };
            let medians = sa
                .as_ref()
                .and_then(|x| x["p50"].as_f64())
                .zip(sb.as_ref().and_then(|y| y["p50"].as_f64()));
            (medians, gap)
        };
        let (cold_medians, cold_gap) = build(cold);
        let (incr_medians, incr_gap) = build(incremental);
        let (cold_verdict, incr_verdict) = (
            common::verdict_words(cold_gap),
            common::verdict_words(incr_gap),
        );
        let readings = [Reading::of(cold_gap), Reading::of(incr_gap)];
        (
            json!({
                "a": format!("leaf-{a}"),
                "b": format!("leaf-{b}"),
                "cold_b_minus_a_seconds": cold_medians.map(|(a, b)| b - a),
                "cold_verdict": cold_verdict,
                "cold_reading": readings[0].as_str(),
                "incremental_b_over_a_share": incr_medians.map(|(a, b)| (b - a) / a),
                "incremental_verdict": incr_verdict,
                "incremental_reading": readings[1].as_str(),
            }),
            readings,
        )
    };
    let (types, readings) = pair("a-types", "b-types");
    let justified = if readings.contains(&Reading::Justified) {
        json!(true)
    } else if readings.contains(&Reading::NotMeasured) {
        Value::Null
    } else if readings.contains(&Reading::InTheNoise) {
        json!("in the noise")
    } else {
        json!(false)
    };
    json!({
        "rule": "DEC-130, no threshold: if B − A is beyond the noise (DEC-103: the gap of the medians past twice the larger interquartile range), cold or on the incremental build of the crate of fifty types, whatever the gap, the gap of the stack (no schemars in the core) is justified by the build too (true); in the noise: by the unity of the reflection alone, and measured again (in the noise); B not dearer beyond the noise on both: by the unity of the reflection alone (false); null when a measure is missing or a leaf has fewer trials than min_trials (medians of the trials; the gaps published beside, without a threshold; the empty leaves published)",
        "min_trials": min_trials,
        "fifty_types": types,
        "empty": pair("a-empty", "b-empty").0,
        "justified_by_the_build_too": justified,
    })
}

/// (c) The host-side forms: executable size (read only when every trial weighed it the same,
/// the warm-up included; the sizes of the measured trials and of the warm-up beside it),
/// its gap to the witness, release and dev cold builds, side by side; the lightest first by
/// size, then by cold build, as the common rule reads them.
fn host_forms(measured: &[(String, Vec<Trial>)], warm: &[(String, Vec<Trial>)]) -> Value {
    let witness =
        trials_of(measured, "witness").and_then(|t| one_size(t, warm_of(warm, "witness")));
    let median = |trials: &[Trial], pick: fn(&Trial) -> Option<f64>| {
        stats(&seconds(trials, pick))["p50"].as_f64()
    };
    let mut forms: Vec<Value> = HOST_FORMS
        .iter()
        .filter_map(|(form, leaf)| {
            let trials = trials_of(measured, leaf)?;
            let leaf_warm = warm_of(warm, leaf);
            let size = one_size(trials, leaf_warm);
            Some(json!({
                "form": form,
                "leaf": format!("leaf-{leaf}"),
                "executable_bytes": size,
                "executable_bytes_by_trial": sizes(trials),
                "warmup_executable_bytes_by_trial": sizes(leaf_warm),
                "over_witness_bytes": size.zip(witness).map(|(s, w)| s as i64 - w as i64),
                "release_cold_seconds_p50": median(trials, release_cold),
                "dev_cold_seconds_p50": median(trials, cold),
                "dev_incremental_seconds_p50": median(trials, incremental),
            }))
        })
        .collect();
    forms.sort_by(|a, b| {
        let key = |v: &Value| {
            (
                v["executable_bytes"].as_u64().unwrap_or(u64::MAX),
                v["release_cold_seconds_p50"].as_f64().unwrap_or(f64::MAX),
            )
        };
        let (ka, kb) = (key(a), key(b));
        ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
    });
    json!({
        "rule": "published; the common rule reads them to part two forms that both hold the latency budgets: the lighter in executable size, then in cold build; a size that differs from one trial to another, the warm-up included, is null (the sizes of the measured trials and of the warm-up are published beside it)",
        "witness_executable_bytes": witness,
        "lightest_first": forms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_leaves_are_the_members_of_the_workspace() {
        let manifest = include_str!("../leaves/Cargo.toml");
        for leaf in LEAVES {
            assert!(manifest.contains(&format!("\"leaf-{leaf}\"")), "{leaf}");
        }
        assert_eq!(manifest.matches("\"leaf-").count(), LEAVES.len());
        assert!(WEIGHED_LEAVES.iter().all(|l| LEAVES.contains(l)));
        assert!(HOST_FORMS.iter().all(|(_, l)| WEIGHED_LEAVES.contains(l)));
    }

    #[test]
    fn too_few_trials_for_rule_a_warn() {
        assert!(trials_warning(5, DEFAULT_RULE_MIN_TRIALS).is_none());
        assert!(trials_warning(3, 3).is_none());
        assert!(trials_warning(2, 3).is_some_and(|w| w.contains("TRIALS = 2")));
    }

    #[test]
    fn every_leaf_has_the_line_to_edit() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("leaves");
        for leaf in LEAVES {
            let folder = root.join(format!("leaf-{leaf}"));
            let text = LEAF_SOURCES
                .iter()
                .filter_map(|f| std::fs::read_to_string(folder.join(f)).ok())
                .next()
                .unwrap_or_default();
            assert_eq!(text.matches(EDITED_LINE).count(), 1, "{leaf}");
        }
    }

    /// The profiles given by `--config` are those of the root manifest, and the dev level is
    /// the floor of `.cargo/config.toml`.
    #[test]
    fn the_profiles_and_the_dev_level_are_the_engine_s() {
        let manifest = include_str!("../../../Cargo.toml");
        let table = |name: &str| -> Vec<(String, String)> {
            manifest
                .split(&format!("[{name}]\n"))
                .nth(1)
                .and_then(|rest| rest.split("\n[").next())
                .unwrap_or("")
                .lines()
                .map(|l| l.split('#').next().unwrap_or("").trim())
                .filter_map(|l| l.split_once(" = "))
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect()
        };
        for (name, prefix) in [
            ("profile.dev", "profile.dev."),
            ("profile.dev.package.\"*\"", "profile.dev.package.\"*\"."),
        ] {
            let written = table(name);
            assert!(!written.is_empty(), "{name}");
            for (key, value) in written {
                let pinned = PINNED_DEV
                    .iter()
                    .find_map(|s| s.strip_prefix(&format!("{prefix}{key}=")));
                assert_eq!(pinned, Some(value.as_str()), "{name}.{key}");
            }
        }
        // The echo server takes the level and the debug information of an engine's crate.
        for (key, value) in table("profile.dev") {
            if key == "incremental" {
                continue;
            }
            let echo = format!("profile.dev.package.prep-commandes-echo.{key}={value}");
            assert!(ECHO_DEV.contains(&echo.as_str()), "{echo}");
        }
        // The floor of each target is read in the repository's configuration: one for the
        // aarch64 target of macOS, none for a target it does not name.
        let config = include_str!("../../../.cargo/config.toml");
        assert_eq!(floor_cpu(config, "aarch64-apple-darwin"), Some("apple-m1"));
        assert_eq!(floor_cpu(config, "x86_64-unknown-linux-gnu"), None);
        let commented = "# [target.t]\n# rustflags = [\"-C\", \"target-cpu=x\"]\n[target.u]\n\
                         rustflags = [\"-C\", \"target-cpu=y\"]\n[target.t]\nrunner = \"r\"\n";
        assert_eq!(floor_cpu(commented, "t"), None);
        assert_eq!(floor_cpu(commented, "u"), Some("y"));
        let leaves = include_str!("../leaves/Cargo.toml");
        assert!(leaves.contains("[profile.dev.package.\"*\"]\nopt-level = 3\ndebug = false"));
    }

    /// The levels of the machine of measure, as `read_levels` gives them there.
    fn levels(dev_cpu: Option<&str>) -> Levels {
        Levels {
            target: "aarch64-apple-darwin".into(),
            release_cpu: "apple-m2".into(),
            release_gap: None,
            dev_cpu: dev_cpu.map(str::to_owned),
            written: Value::Null,
        }
    }

    /// A release build takes the gap by which `native` differs from its name, between the level
    /// and the remapping; a `dev` build never does.
    #[test]
    fn a_release_build_takes_the_gap_of_native() {
        let mut at = levels(Some("apple-m1"));
        assert_eq!(gap_flag(&[]), None);
        at.release_gap = gap_flag(&["-i8mm".into(), "+sha3".into()]);
        let release = at.config(true, &["--remap-path-prefix=/c=/copy"]);
        assert!(release.contains(
            "[\"-C\",\"target-cpu=apple-m2\",\"-C\",\"target-feature=-i8mm,+sha3\",\"--remap-path-prefix=/c=/copy\"]"
        ));
        let dev = at.config(false, &["--remap-path-prefix=/c=/copy"]);
        assert!(!dev.contains("target-feature") && dev.contains("target-cpu=apple-m1"));
        assert!(!levels(None).config(true, &[]).contains("target-feature"));
    }

    #[test]
    fn a_build_names_its_leaf_level_and_profile() {
        let at = levels(Some("apple-m1"));
        let args = build_args(Path::new("/c"), Path::new("/c/t"), "h-a", true, &at);
        let line = args.join(" ");
        assert!(
            line.contains("--manifest-path /c/bench/prep-commandes-compilation/leaves/Cargo.toml")
        );
        assert!(line.contains("--package leaf-h-a"));
        assert!(
            line.contains(
                "target.\"aarch64-apple-darwin\".rustflags=[\"-C\",\"target-cpu=apple-m2\""
            )
        );
        assert!(line.contains("--remap-path-prefix=/c=/copy"));
        assert!(line.contains("--release"));
        assert!(line.contains(RELEASE_STRIP));
        assert!(!line.contains("prep-commandes-echo"));
        let dev = build_args(Path::new("/c"), Path::new("/c/t"), "a-types", false, &at).join(" ");
        assert!(dev.contains("target-cpu=apple-m1") && !dev.contains("--release"));
        assert!(dev.contains("--offline --locked"));
        assert!(!dev.contains("prep-commandes-echo"));
        let host = build_args(Path::new("/c"), Path::new("/c/t"), "h-b", false, &at).join(" ");
        assert!(host.contains(ECHO_DEV[0]) && host.contains(ECHO_DEV[1]));
        // A target without a floor: the dev build takes the target's default level.
        let bare = levels(None);
        let dev = build_args(Path::new("/c"), Path::new("/c/t"), "a-types", false, &bare).join(" ");
        assert!(!dev.contains("target-cpu") && dev.contains("--remap-path-prefix=/c=/copy"));
    }

    fn built(seconds: f64) -> Built {
        Built {
            seconds,
            compiled: 1,
        }
    }

    /// Trials whose cold builds (dev and release) and incremental builds last the seconds
    /// given, and weigh `size`.
    fn trials(cold: &[f64], incremental: &[f64], size: Option<u64>) -> Vec<Trial> {
        cold.iter()
            .zip(incremental)
            .map(|(c, i)| Trial {
                cold: built(*c),
                incremental: built(*i),
                no_change: built(0.1),
                release: size.map(|s| (built(*c), s)),
            })
            .collect()
    }

    #[test]
    fn the_schemars_rule_reads_the_fifty_types_beyond_the_noise() {
        let rule = |b_cold: &[f64], b_incr: &[f64]| {
            let measured = vec![
                (
                    "a-types".to_owned(),
                    trials(&[10.0, 10.0, 10.0], &[1.0, 1.0, 1.0], None),
                ),
                ("b-types".to_owned(), trials(b_cold, b_incr, None)),
            ];
            schemars_rule(&measured, DEFAULT_RULE_MIN_TRIALS)["justified_by_the_build_too"].clone()
        };
        // Whatever the gap, beyond the noise (DEC-130): 0.1 s cold, 1 % incremental.
        assert_eq!(rule(&[10.1, 10.1, 10.1], &[1.0, 1.0, 1.0]), json!(true));
        assert_eq!(rule(&[10.0, 10.0, 10.0], &[1.01, 1.01, 1.01]), json!(true));
        assert_eq!(rule(&[11.0, 11.0, 11.0], &[1.0, 1.0, 1.0]), json!(true));
        // The same medians: in the noise; B cheaper beyond the noise on both: false.
        assert_eq!(
            rule(&[10.0, 10.0, 10.0], &[1.0, 1.0, 1.0]),
            json!("in the noise")
        );
        assert_eq!(rule(&[9.0, 9.0, 9.0], &[0.9, 0.9, 0.9]), json!(false));
        // 1.1 s more at the median, but an interquartile range of 0.9 s: in the noise.
        assert_eq!(
            rule(&[10.2, 11.1, 12.0], &[1.0, 1.0, 1.0]),
            json!("in the noise")
        );
        assert_eq!(
            schemars_rule(&[], DEFAULT_RULE_MIN_TRIALS)["justified_by_the_build_too"],
            Value::Null
        );
        // One trial each: no spread, no verdict, whatever the gap.
        let one = vec![
            ("a-types".to_owned(), trials(&[10.0], &[1.0], None)),
            ("b-types".to_owned(), trials(&[20.0], &[2.0], None)),
        ];
        let rule = schemars_rule(&one, 2);
        assert_eq!(rule["justified_by_the_build_too"], Value::Null);
        assert_eq!(rule["fifty_types"]["cold_reading"], "not measured");
        assert_eq!(rule["fifty_types"]["cold_verdict"], "not measured");
        assert_eq!(rule["fifty_types"]["cold_b_minus_a_seconds"], 10.0);
        let three = vec![
            ("a-types".to_owned(), trials(&[10.0; 3], &[1.0; 3], None)),
            ("b-types".to_owned(), trials(&[20.0; 3], &[1.0; 3], None)),
        ];
        let rule = schemars_rule(&three, 3);
        assert_eq!(rule["fifty_types"]["cold_reading"], "justified");
        assert_eq!(rule["fifty_types"]["incremental_reading"], "in the noise");
        let cheaper = vec![
            ("a-types".to_owned(), trials(&[10.0; 3], &[1.0; 3], None)),
            ("b-types".to_owned(), trials(&[10.0; 3], &[0.5; 3], None)),
        ];
        let rule = schemars_rule(&cheaper, 3);
        assert_eq!(rule["fifty_types"]["incremental_reading"], "b not dearer");
        assert_eq!(rule["justified_by_the_build_too"], json!("in the noise"));
    }

    /// By default, the leaves weighed are those of the four that are measured, none when none
    /// is.
    #[test]
    fn the_release_leaves_default_to_those_measured() {
        let names = |list: &[&str]| list.iter().map(|l| (*l).to_owned()).collect::<Vec<_>>();
        assert_eq!(default_release_leaves(&names(&["a-types", "b-types"])), "");
        assert_eq!(
            default_release_leaves(&names(&["witness", "c", "h-a"])),
            "h-a,witness"
        );
        assert_eq!(
            default_release_leaves(&names(&LEAVES)),
            WEIGHED_LEAVES.join(",")
        );
    }

    #[test]
    fn the_forms_are_ranked_by_size_then_build_and_a_size_that_moves_is_not_read() {
        let leaf = |name: &str, size: u64, cold: f64| {
            (
                name.to_owned(),
                trials(&[cold, cold], &[1.0, 1.0], Some(size)),
            )
        };
        let mut measured = vec![
            leaf("witness", 100, 1.0),
            leaf("h-a", 300, 5.0),
            leaf("h-b", 200, 9.0),
            leaf("h-c", 200, 8.0),
        ];
        let ranked = host_forms(&measured, &[]);
        let order: Vec<&str> = ranked["lightest_first"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| f["form"].as_str())
            .collect();
        assert_eq!(order, vec!["C", "B", "A"]);
        assert_eq!(ranked["lightest_first"][2]["over_witness_bytes"], 200);
        // The size of C, first by size, moves: it is not read, and C goes last.
        if let Some((_, t)) = measured.get_mut(3) {
            t[1].release = Some((built(1.0), 201));
        }
        let moved = host_forms(&measured, &[]);
        let order: Vec<&str> = moved["lightest_first"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| f["form"].as_str())
            .collect();
        assert_eq!(order, vec!["B", "A", "C"]);
        let c = &moved["lightest_first"][2];
        assert_eq!(c["executable_bytes"], Value::Null);
        assert_eq!(c["over_witness_bytes"], Value::Null);
        assert_eq!(c["executable_bytes_by_trial"], json!([200, 201]));
    }

    /// The warm-up trial, cold, is made first and thrown out: the medians are those of the
    /// measured trials alone, and the warm-up is published apart. A cold build that compiles
    /// other packages than the warm-up's stops the bench.
    #[test]
    fn the_warm_up_trial_is_thrown_out_and_published_apart() {
        let leaves = vec!["a-types".to_owned(), "witness".to_owned()];
        let made = run_trials(
            &leaves,
            1,
            3,
            7,
            |_, which| {
                let cold = if which.number == 0 { 100.0 } else { 10.0 };
                let one = trials(&[cold], &[1.0], Some(5));
                Ok((
                    one.into_iter().next().ok_or(Stop::Failed("none".into()))?,
                    false,
                ))
            },
            || json!({}),
        );
        assert!(made.is_ok());
        let Ok(made) = made else { return };
        assert_eq!(made.warmup_log.len(), 1);
        assert_eq!(made.log.len(), 3);
        assert_eq!(made.log[0]["trial"], 0);
        // Each leaf of an entry has the real name of its log, in the order of `order`.
        let warm = made.warmup_log.iter().map(|e| (e, "w0".to_owned()));
        let measured = made
            .log
            .iter()
            .enumerate()
            .map(|(k, e)| (e, format!("t{k}")));
        for (entry, tag) in warm.chain(measured) {
            let named: Vec<String> = entry["order"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|l| l.as_str()?.strip_prefix("leaf-"))
                .map(|l| format!("build-{l}-{tag}.log"))
                .collect();
            assert_eq!(named.len(), 2);
            assert_eq!(entry["logs"], json!(named));
        }
        for (leaf, trials) in &made.measured {
            assert_eq!(trials.len(), 3, "{leaf}");
            let json = leaf_json(leaf, trials, warm_of(&made.warm, leaf));
            assert_eq!(json["dev"]["cold"]["p50"], 10.0);
            assert_eq!(json["dev"]["cold"]["max"], 10.0);
            assert_eq!(json["release"]["executable_bytes_same_every_trial"], true);
        }
        let warm = warmup_json(&made.warm[0].0, &made.warm[0].1);
        assert_eq!(warm["dev"]["cold_seconds"], json!([100.0]));
        assert!(warm["dev"].get("cold").is_none(), "no statistic");
        let moved = run_trials(
            &leaves,
            1,
            1,
            7,
            |_, which| {
                let mut one = trials(&[1.0], &[1.0], None);
                if let Some(t) = one.first_mut() {
                    t.cold.compiled = which.number + 1;
                }
                Ok((
                    one.into_iter().next().ok_or(Stop::Failed("none".into()))?,
                    false,
                ))
            },
            || json!({}),
        );
        assert!(moved.is_err());
    }

    /// A trial is named by its label and its rank among its kind (what the messages of a lock
    /// wait say), never by its number among all the trials.
    #[test]
    fn a_trial_is_named_among_its_kind() {
        let leaves = vec!["witness".to_owned()];
        let mut names = Vec::new();
        let made = run_trials(
            &leaves,
            1,
            2,
            7,
            |_, which| {
                names.push((which.to_string(), which.number));
                let one = trials(&[1.0], &[1.0], None);
                Ok((
                    one.into_iter().next().ok_or(Stop::Failed("none".into()))?,
                    false,
                ))
            },
            || json!({}),
        );
        assert!(made.is_ok());
        assert_eq!(
            names,
            [
                ("warm-up trial 1 of 1".to_owned(), 0),
                ("trial 1 of 2".to_owned(), 1),
                ("trial 2 of 2".to_owned(), 2)
            ]
        );
    }

    /// The size of the executable is read only when the warm-up weighed it as the measured
    /// trials did, as the packages compiled are compared over the warm-up too.
    #[test]
    fn a_size_that_moves_at_the_warm_up_is_not_read() {
        let measured = vec![
            (
                "witness".to_owned(),
                trials(&[1.0, 1.0], &[1.0, 1.0], Some(100)),
            ),
            (
                "h-a".to_owned(),
                trials(&[1.0, 1.0], &[1.0, 1.0], Some(300)),
            ),
        ];
        let same = vec![
            ("witness".to_owned(), trials(&[1.0], &[1.0], Some(100))),
            ("h-a".to_owned(), trials(&[1.0], &[1.0], Some(300))),
        ];
        let moved = vec![
            ("witness".to_owned(), trials(&[1.0], &[1.0], Some(100))),
            ("h-a".to_owned(), trials(&[1.0], &[1.0], Some(301))),
        ];
        let read = |warm: &[(String, Vec<Trial>)]| {
            host_forms(&measured, warm)["lightest_first"][0].clone()
        };
        assert_eq!(read(&same)["executable_bytes"], 300);
        assert_eq!(read(&same)["over_witness_bytes"], 200);
        assert_eq!(read(&moved)["executable_bytes"], Value::Null);
        // The sizes that made it null are published beside it, the warm-up's apart.
        assert_eq!(read(&moved)["executable_bytes_by_trial"], json!([300, 300]));
        assert_eq!(
            read(&moved)["warmup_executable_bytes_by_trial"],
            json!([301])
        );
        assert!(
            host_forms(&measured, &moved)["rule"]
                .as_str()
                .is_some_and(|r| r.contains("the warm-up included"))
        );
        let h_a = &measured[1].1;
        let moved_leaf = leaf_json("h-a", h_a, warm_of(&moved, "h-a"));
        assert_eq!(
            moved_leaf["release"]["warmup_executable_bytes"],
            json!([301])
        );
        assert_eq!(
            moved_leaf["release"]["executable_bytes_same_every_trial"],
            false
        );
        assert_eq!(
            leaf_json("h-a", h_a, warm_of(&same, "h-a"))["release"]["executable_bytes_same_every_trial"],
            true
        );
    }

    /// Each entry of the trials names its logs, ranked as the entry is: the warm-up's apart.
    #[test]
    fn each_trial_entry_names_its_logs() {
        let leaves = vec!["witness".to_owned()];
        let mut logs = Vec::new();
        let made = run_trials(
            &leaves,
            1,
            2,
            7,
            |leaf, which| {
                logs.push(which.log_of(leaf));
                let one = trials(&[1.0], &[1.0], None);
                Ok((
                    one.into_iter().next().ok_or(Stop::Failed("none".into()))?,
                    false,
                ))
            },
            || json!({}),
        );
        assert!(made.is_ok());
        let Ok(made) = made else { return };
        assert_eq!(
            logs,
            [
                "build-witness-w0.log",
                "build-witness-t0.log",
                "build-witness-t1.log"
            ]
        );
        assert_eq!(made.warmup_log[0]["trial"], 0);
        assert_eq!(made.warmup_log[0]["logs"], json!(["build-witness-w0.log"]));
        assert_eq!(made.warmup_log[0]["order"], json!(["leaf-witness"]));
        assert_eq!(made.log[1]["trial"], 1);
        assert_eq!(made.log[1]["logs"], json!(["build-witness-t1.log"]));
    }

    #[test]
    fn the_order_is_drawn_from_the_seed() {
        let a = drawn_order(17, 5);
        let mut sorted = a.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..17).collect::<Vec<_>>());
        assert_eq!(a, drawn_order(17, 5));
        assert_ne!(a, drawn_order(17, 6));
    }
}
