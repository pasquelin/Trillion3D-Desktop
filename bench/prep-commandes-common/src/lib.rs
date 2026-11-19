//! What the commands of the four preparatory benches of `commandes.md` share: the builds of
//! their measured programs (release profile restated, CPU level of the machine, checked), the
//! folder of their temporary files, the run of a measured program, the merge of its runs and
//! the statistics. The machine side is `bench-runner`'s (`bench/shared/`).

use bench_runner::{
    Context, CpuLevel, Gap, Stop, command_line, machine_cpu, output_of, setting_text,
    target_features_in, text_in,
};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The setting of the CPU level at which every measured program is built in release; unset or
/// empty, the level of the machine, read by `bench_runner::machine_cpu` (DEC-105, DEC-148:
/// nothing of a machine is written in a bench).
pub const CPU_SETTING: &str = "T3DD_PREP_COMMANDES_CPU";

/// How a level given by [`CPU_SETTING`] is read, written in a result in place of how the
/// machine's name is.
const GIVEN_LEVEL_READ_WITH: &str =
    "T3DD_PREP_COMMANDES_CPU, checked against rustc --print target-cpus";
/// How the features a build is checked against are read for a level given by [`CPU_SETTING`],
/// written in a result in place of how native's are: the given level's own, with no gap.
const GIVEN_FEATURES_READ_WITH: &str =
    "rustc --print cfg -C target-cpu=<the level given> (no gap: native is not built)";
/// Where the level is read, written in the result with it (`CpuLevel::written`).
const LEVEL_READ_IN: &str = "the root of the repository (its toolchain)";

/// The target features a measured program says it was built with (`describe`): the build is
/// checked against those of the level.
const DESCRIBED_FEATURES: &str = "target_features";

/// The CPU level of the release builds, read once with the settings, before any build. Read on
/// the machine (`bench_runner::machine_cpu`), it is `native`: its name, and the gap of features
/// by which `native` differs from that name, both given by `CpuLevel::rustflags_config`; the
/// build is checked against the features of `native`. Given by [`CPU_SETTING`], it is that
/// level on the same host, with its own features and no gap; the build is checked against them.
/// The level is given by `--config`, after the floor of `.cargo/config.toml` of the repository,
/// and the last one wins.
#[derive(Debug)]
pub struct Level {
    /// The host, the level, its architecture, the features a build is checked against
    /// (`features`), and those of the name alone (`level_features`).
    pub cpu: CpuLevel,
    /// Whether the level was given by [`CPU_SETTING`] rather than read on the machine.
    given: bool,
}

impl Level {
    /// Reads the level with the toolchain of the repository at `root`: the machine's by
    /// `bench_runner::machine_cpu`; a level given by [`CPU_SETTING`] is refused when `rustc`
    /// does not know it, takes the features `rustc --print cfg` gives it
    /// (`bench_runner::target_features_in`), and is refused when one of them is not on this
    /// machine ([`given_cpu`]).
    pub fn read(root: &Path) -> Result<Self, Stop> {
        let machine = machine_cpu(root).map_err(Stop::Failed)?;
        let Some(given) = setting_text(CPU_SETTING)?.filter(|c| !c.is_empty()) else {
            return Ok(Self {
                cpu: machine,
                given: false,
            });
        };
        let rustc = |args: &[&str]| text_in(root, "rustc", args).map_err(Stop::Failed);
        let cpus = rustc(&["--print", "target-cpus"])?;
        if let Some(problem) = given_level_refused(&given, &cpus, &machine.host) {
            return Err(Stop::Usage(problem));
        }
        let flag = format!("target-cpu={given}");
        let features = target_features_in(&rustc(&["--print", "cfg", "-C", &flag])?);
        Ok(Self {
            cpu: given_cpu(machine, given, features).map_err(Stop::Usage)?,
            given: true,
        })
    }

    /// The level as the result writes it: `bench_runner`'s writing (read in the root of the
    /// repository), and, for a level given by [`CPU_SETTING`], how its name and its features
    /// were read.
    pub fn written(&self) -> Value {
        let mut written = self.cpu.written(LEVEL_READ_IN);
        if self.given {
            written["level_read_with"] = json!(GIVEN_LEVEL_READ_WITH);
            written["native_features_read_with"] = json!(GIVEN_FEATURES_READ_WITH);
        }
        written
    }
}

/// The level `given` by [`CPU_SETTING`], with its `features` (`rustc --print cfg -C
/// target-cpu=<given>`, sorted), on the `machine` read: the same host and architecture (a level
/// is a CPU of the host's target, never another architecture), the given level's features both
/// as those a build is checked against and as those of its name, so no gap and no
/// `target-feature`. Refused, with the features missing named, when one of them is not among
/// native's (`machine.features`): the measured program would hold instructions this machine
/// does not run.
fn given_cpu(machine: CpuLevel, given: String, features: Vec<String>) -> Result<CpuLevel, String> {
    let missing: Vec<&str> = features
        .iter()
        .filter(|f| !machine.features.contains(f))
        .map(String::as_str)
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "{CPU_SETTING}: the level '{given}' turns on features this machine ({}) does not have: \
             {}; give a level this machine runs, or unset {CPU_SETTING} for its own",
            machine.level,
            missing.join(", ")
        ));
    }
    Ok(CpuLevel {
        level: given,
        level_features: features.clone(),
        features,
        ..machine
    })
}

/// The name `rustc` gives the level of the machine it runs on: a result that wrote it, and a
/// replay built with it, would say nothing of the level that was built.
const HOST_LEVEL_ALIAS: &str = "native";

/// Why a level `given` by [`CPU_SETTING`] is refused, `cpus` being what `rustc --print
/// target-cpus` prints for `host`: `native`, which names no level (the level read on the
/// machine is already the default); or a level `rustc` does not know.
fn given_level_refused(given: &str, cpus: &str, host: &str) -> Option<String> {
    if given == HOST_LEVEL_ALIAS {
        Some(format!(
            "{CPU_SETTING}: '{HOST_LEVEL_ALIAS}' names no level, and a result or a replay that \
             wrote it would not say which was built; unset {CPU_SETTING} to build at the level \
             read on this machine, or give a level by its name (rustc --print target-cpus)"
        ))
    } else if !known_cpus(cpus).any(|k| k == given) {
        Some(format!(
            "{CPU_SETTING}: '{given}' is not a CPU level rustc knows for {host} (rustc --print \
             target-cpus)"
        ))
    } else {
        None
    }
}

/// The CPU levels `rustc --print target-cpus` lists: the first word of each indented line. It
/// checks a level given by [`CPU_SETTING`]: `rustc` would ignore a level it does not know, and
/// build at the target's default without a word.
fn known_cpus(cpus: &str) -> impl Iterator<Item = &str> {
    cpus.lines()
        .filter(|l| l.starts_with(char::is_whitespace))
        .filter_map(|l| l.split_whitespace().next())
}

/// The release profile of the engine (root Cargo.toml, T-BUILD-1), given again by `--config`:
/// a configuration file of Cargo would change it otherwise, while `--config` comes before every
/// file. `strip` is left to each manifest: it changes no instruction measured.
pub const PINNED_RELEASE: [&str; 7] = [
    "profile.release.opt-level=3",
    "profile.release.lto=\"fat\"",
    "profile.release.codegen-units=1",
    "profile.release.panic=\"abort\"",
    "profile.release.debug-assertions=false",
    "profile.release.overflow-checks=false",
    "profile.release.incremental=false",
];

/// The `--config` value that builds for `target` at the CPU level `cpu` (none: the target's
/// default), with `more` flags of `rustc` after the level. Cargo joins this list after the
/// `rustflags` of `.cargo/config.toml`, whose flags stay (its floor for the target, when it has
/// one): `rustc` reads every `target-cpu` and keeps the last one, `cpu`. The measured programs
/// take `CpuLevel::rustflags_config` (the level and its gap, no other flag); the compilation
/// bench, which adds one (`--remap-path-prefix`) and builds `dev` at the floor, takes this, on
/// the host read.
pub fn target_flags_config(target: &str, cpu: Option<&str>, more: &[&str]) -> String {
    let mut flags = Vec::new();
    if let Some(cpu) = cpu {
        flags.extend(["\"-C\"".to_owned(), format!("\"target-cpu={cpu}\"")]);
    }
    flags.extend(more.iter().map(|f| format!("\"{f}\"")));
    // The host quoted, as `CpuLevel::rustflags_config` writes it: a host with a dot in its name
    // stays one key.
    format!("target.\"{target}\".rustflags=[{}]", flags.join(","))
}

/// The feature of a measured program that counts its allocations (`prep-commandes-probe`).
const COUNT_ALLOCATIONS: &str = "count-allocations";

// The three lists below come from `xtask/src/provenance.rs`, as in `bench/prep-maths`: a test
// (`the_variable_lists_follow_xtask`) reads that file and fails when they part.

/// Variables that change a build behind the `--config` and the profile a bench gives: refused.
const BUILD_CHANGING_VARIABLES: [&str; 7] = [
    "RUSTFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "RUSTC",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTC_BOOTSTRAP",
    "CARGO_INCREMENTAL",
];
/// Prefixes of the variables that change a build: refused.
const BUILD_CHANGING_PREFIXES: [&str; 4] = [
    "CARGO_BUILD_",
    "CARGO_PROFILE_",
    "CARGO_TARGET_",
    "CARGO_UNSTABLE_",
];
/// Variables recorded with a build, when set.
const RECORDED_VARIABLES: [&str; 6] = [
    "CARGO_HOME",
    "DEVELOPER_DIR",
    "MACOSX_DEPLOYMENT_TARGET",
    "SDKROOT",
    "RUSTUP_TOOLCHAIN",
    "CI",
];

/// The environment of the builds: refused when it would change a build, recorded otherwise.
pub fn build_environment() -> Result<Map<String, Value>, Stop> {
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

/// One release build of a measured program.
pub struct Build {
    /// Name of the build, in the result and in its log.
    pub name: &'static str,
    /// Its manifest, relative to the root of the repository.
    pub manifest: &'static str,
    /// Its build folder, relative to the root.
    pub folder: &'static str,
    /// Its features, separated by commas; empty for none.
    pub features: &'static str,
    /// Its program, as `ps` names it.
    pub program: &'static str,
}

impl Build {
    /// The arguments of `cargo` for this build at `level`, run from the root.
    pub fn args(&self, level: &Level) -> Vec<String> {
        let mut args: Vec<String> = [
            "build",
            "--release",
            "--locked",
            "--manifest-path",
            self.manifest,
            "--target-dir",
            self.folder,
            "--config",
        ]
        .map(str::to_owned)
        .into();
        args.push(level.cpu.rustflags_config());
        for setting in PINNED_RELEASE {
            args.extend(["--config".to_owned(), setting.to_owned()]);
        }
        if !self.features.is_empty() {
            args.extend(["--features".to_owned(), self.features.to_owned()]);
        }
        args
    }

    /// The build at `level` as a line that runs again from the root.
    fn replay(&self, level: &Level) -> String {
        let mut words = vec!["cargo".to_owned()];
        words.extend(self.args(level));
        command_line(&words)
    }

    /// The program this build makes.
    pub fn program_path(&self, root: &Path) -> PathBuf {
        root.join(self.folder).join("release").join(self.program)
    }

    /// Whether this build counts the allocations: its features name `count-allocations`.
    fn counts_allocations(&self) -> bool {
        self.features
            .split(',')
            .any(|f| f.trim() == COUNT_ALLOCATIONS)
    }

    /// Builds, its log in the raw folder; then checks, from what the program says of itself
    /// (`describe`), that it has the target features of `level`, no debug assertions, and counts
    /// the allocations when its features say so.
    pub fn run(&self, context: &Context, level: &Level) -> Result<Value, Stop> {
        let counts = self.counts_allocations();
        eprintln!("building {}", self.name);
        let output = Command::new("cargo")
            .args(self.args(level))
            .current_dir(&context.root)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| Stop::Failed(format!("cargo: {e}")))?;
        let log = context.raw.join(format!("build-{}.log", self.name));
        let mut text = output.stdout;
        text.extend(output.stderr);
        std::fs::write(&log, &text).map_err(|e| Stop::Failed(format!("{}: {e}", log.display())))?;
        if !output.status.success() {
            return Err(Stop::Failed(format!(
                "the build {} failed; its log: {}",
                self.name,
                log.display()
            )));
        }
        let described = output_of(
            self.program,
            Command::new(self.program_path(&context.root)).arg("describe"),
        )
        .map_err(Stop::Failed)?;
        let described: Value =
            serde_json::from_str(&described).map_err(|e| Stop::Failed(e.to_string()))?;
        if let Err(why) = built_as_asked(&described, &level.cpu, counts) {
            return Err(Stop::Failed(format!(
                "the build {} is not the one asked for (host {}, level {}): {why}; it says {described}",
                self.name, level.cpu.host, level.cpu.level
            )));
        }
        Ok(json!({ "name": self.name, "build": self.replay(level), "described": described }))
    }
}

/// Whether a program says it was built as asked, or why not: the architecture of the level;
/// each target feature it describes (`neon`, `bf16`, `i8mm`, `sse2`, `sse4.2`, `avx2`, `fma`,
/// `avx512f`) on exactly when it is among the level's features (`CpuLevel::features`: those of
/// `native` for the level read on the machine, those of the level for one given by
/// [`CPU_SETTING`]), and one of them at least on (a
/// list that checks nothing is refused: on another architecture, a level never applied would be
/// published); no debug assertions; the allocations counted as asked.
fn built_as_asked(described: &Value, cpu: &CpuLevel, counts: bool) -> Result<(), String> {
    let arch = described["target_arch"].as_str();
    if arch != Some(cpu.arch.as_str()) {
        return Err(format!(
            "built for the architecture {arch:?}, not {} of the host {}",
            cpu.arch, cpu.host
        ));
    }
    let Some(features) = described[DESCRIBED_FEATURES].as_object() else {
        return Err("the program describes no target features".to_owned());
    };
    let on_at_level = |name: &String| cpu.features.contains(name);
    let differing: Vec<&str> = features
        .iter()
        .filter(|(name, on)| on.as_bool() != Some(on_at_level(name)))
        .map(|(name, _)| name.as_str())
        .collect();
    if !differing.is_empty() {
        return Err(format!(
            "these features are not as the level {} sets them: {}",
            cpu.level,
            differing.join(", ")
        ));
    }
    if !features.keys().any(on_at_level) {
        return Err(format!(
            "none of the features the program describes is on at the level {}: the check would \
             check nothing; describe one of this architecture",
            cpu.level
        ));
    }
    if described["debug_assertions"].as_bool() != Some(false) {
        return Err("built with debug assertions".to_owned());
    }
    if described["counts_allocations"].as_bool() != Some(counts) {
        return Err(format!("allocations counted: not {counts} as asked"));
    }
    Ok(())
}

/// The toolchain, as `rustc -vV` and `cargo -V` say it, run in `folder`.
pub fn toolchain(folder: &Path) -> Result<Value, Stop> {
    Ok(json!({
        "rustc": text_in(folder, "rustc", &["-vV"]).map_err(Stop::Failed)?,
        "cargo": text_in(folder, "cargo", &["-V"]).map_err(Stop::Failed)?,
    }))
}

/// The resolved version and licence of the packages named, in the graph of `manifest` with
/// `features` (separated by commas; empty for the default ones alone).
pub fn resolved_versions(
    root: &Path,
    manifest: &str,
    features: &str,
    names: &[&str],
) -> Result<Value, Stop> {
    let mut args = vec![
        "metadata",
        "--format-version",
        "1",
        "--locked",
        "--manifest-path",
        manifest,
    ];
    if !features.is_empty() {
        args.extend(["--features", features]);
    }
    let metadata = text_in(root, "cargo", &args).map_err(Stop::Failed)?;
    let metadata: Value =
        serde_json::from_str(&metadata).map_err(|e| Stop::Failed(e.to_string()))?;
    let mut versions: Vec<Value> = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["name"].as_str().is_some_and(|n| names.contains(&n)))
        .map(|p| json!({ "name": p["name"], "version": p["version"], "license": p["license"] }))
        .collect();
    versions.sort_by_cached_key(Value::to_string);
    Ok(json!(versions))
}

/// The setting of the folder of the temporary files (sockets, copies of projects, build
/// folders of the compilation bench).
const TEMPORARY_FOLDER_SETTING: &str = "T3DD_PREP_COMMANDES_TMPDIR";

/// The folder `T3DD_PREP_COMMANDES_TMPDIR` names, or `$TMPDIR`, or `/tmp`: absolute, existing,
/// and outside the repository at `root`.
pub fn temporary_folder(root: &Path) -> Result<PathBuf, Stop> {
    // Set but empty, it is left out, as `TMPDIR` is.
    let given = match setting_text(TEMPORARY_FOLDER_SETTING)?.filter(|p| !p.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => std::env::var_os("TMPDIR")
            .filter(|t| !t.is_empty())
            .map_or_else(|| PathBuf::from("/tmp"), PathBuf::from),
    };
    let folder = given.canonicalize().map_err(|e| {
        Stop::Usage(format!(
            "{TEMPORARY_FOLDER_SETTING}: {} ({e})",
            given.display()
        ))
    })?;
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    if folder.starts_with(&root) {
        return Err(Stop::Usage(format!(
            "{TEMPORARY_FOLDER_SETTING}: {} is inside the repository; the temporary files live \
             outside it",
            folder.display()
        )));
    }
    Ok(folder)
}

/// A folder of this run's temporary files, inside the temporary folder, removed with all it
/// holds when dropped.
pub struct Scratch {
    path: PathBuf,
}

impl Scratch {
    /// Creates `t3dd-<bench>-<process>` in `folder`; refused if it exists.
    pub fn create(folder: &Path, bench: &str) -> Result<Self, Stop> {
        let path = folder.join(scratch_name(bench));
        std::fs::create_dir(&path).map_err(|e| Stop::Failed(format!("{}: {e}", path.display())))?;
        Ok(Self { path })
    }

    /// Where it is.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// The name of the folder of this run's temporary files for `bench`: one place, for
/// [`Scratch::create`] and [`socket_room`].
fn scratch_name(bench: &str) -> String {
    format!("t3dd-{bench}-{}", std::process::id())
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// The longest path of a socket of the Unix domain under macOS (`sun_path`, 104 bytes with its
/// final zero, `sys/un.h` of the SDK).
const UNIX_SOCKET_PATH_BYTES: usize = 103;

/// Refuses a temporary folder where a socket named with `longest_name` bytes, in the folder
/// [`Scratch::create`] makes there for `bench`, would not fit.
pub fn socket_room(folder: &Path, bench: &str, longest_name: usize) -> Result<(), Stop> {
    let length = socket_path_bytes(folder, bench, longest_name);
    if length > UNIX_SOCKET_PATH_BYTES {
        return Err(Stop::Usage(format!(
            "the sockets in {} would be {length} bytes long, past {UNIX_SOCKET_PATH_BYTES}; set \
             {TEMPORARY_FOLDER_SETTING} to a shorter folder",
            folder.join(scratch_name(bench)).display()
        )));
    }
    Ok(())
}

/// The bytes of the path of a socket named with `longest_name` bytes in the scratch folder of
/// `bench` inside `folder`.
fn socket_path_bytes(folder: &Path, bench: &str, longest_name: usize) -> usize {
    folder.join(scratch_name(bench)).as_os_str().len() + 1 + longest_name
}

/// Runs a measured program with `args`, its output and errors in `log`; reads the JSON it
/// writes to `output`.
fn run_program(program: &Path, args: &[String], output: &Path, log: &Path) -> Result<Value, Stop> {
    let log_file =
        std::fs::File::create(log).map_err(|e| Stop::Failed(format!("{}: {e}", log.display())))?;
    let errors = log_file
        .try_clone()
        .map_err(|e| Stop::Failed(format!("{}: {e}", log.display())))?;
    let status = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(log_file)
        .stderr(errors)
        .status()
        .map_err(|e| Stop::Failed(format!("{}: {e}", program.display())))?;
    if !status.success() {
        return Err(Stop::Failed(format!(
            "{} failed ({status}); its log: {}",
            program.display(),
            log.display()
        )));
    }
    let text = std::fs::read_to_string(output)
        .map_err(|e| Stop::Failed(format!("{}: {e}", output.display())))?;
    serde_json::from_str(&text).map_err(|e| Stop::Failed(format!("{}: {e}", output.display())))
}

/// What the runs of one build gave: the series merged (their samples kept), what the program
/// said of itself in its first run, and a line per run (its duration, the conditions after).
pub struct Runs {
    /// The merged series.
    pub merged: Vec<Value>,
    /// What the first run said of its build.
    pub describe: Value,
    /// One entry per run.
    pub log: Vec<Value>,
}

impl Runs {
    /// The series with their statistics in place of their samples.
    pub fn summarised(&self) -> Vec<Value> {
        self.merged.iter().map(summarised).collect()
    }
}

/// The arguments of one run of the measured program: `args_of(run, output)`.
pub type ArgsOf<'a> = &'a dyn Fn(u64, &Path) -> Vec<String>;

/// Runs `program` `runs` times, the arguments of each run given by `args_of(run, output)`, its
/// output and log in the raw folder under `label`; reads the conditions of the machine after
/// each run; merges the series, and keeps them whole in the raw folder (`<label>-merged.json`).
pub fn run_and_merge(
    context: &Context,
    label: &str,
    program: &Path,
    runs: u64,
    args_of: ArgsOf,
) -> Result<Runs, Stop> {
    let mut outputs = Vec::new();
    let mut log = Vec::new();
    for run in 0..runs {
        let (output, line) = launch(context, label, program, (run, runs), args_of)?;
        outputs.push(output);
        log.push(line);
    }
    merged(context, label, outputs, log)
}

/// Two settings of `program`, each run `runs` times as [`run_and_merge`] runs one, in turn:
/// run `r` puts the first before the second when `r` is even, after it when `r` is odd (A-B,
/// B-A, A-B…), so that a drift of the machine falls on both. `runs` must be even, above zero: an
/// odd count would put one of them first once more than the other. Each keeps its label,
/// outputs and logs, and is merged apart.
pub fn run_and_merge_paired(
    context: &Context,
    labels: [&str; 2],
    program: &Path,
    runs: u64,
    args_of: [ArgsOf; 2],
) -> Result<[Runs; 2], Stop> {
    if runs == 0 || runs % 2 == 1 {
        return Err(Stop::Failed(format!(
            "{} and {}: {runs} launches; paired runs take an even number, so that each goes first \
             as often as the other",
            labels[0], labels[1]
        )));
    }
    let (mut outputs, mut logs) = ([Vec::new(), Vec::new()], [Vec::new(), Vec::new()]);
    for run in 0..runs {
        let order: [usize; 2] = if run % 2 == 0 { [0, 1] } else { [1, 0] };
        for k in order {
            let (output, line) = launch(context, labels[k], program, (run, runs), args_of[k])?;
            outputs[k].push(output);
            logs[k].push(line);
        }
    }
    let [first_outputs, second_outputs] = outputs;
    let [first_log, second_log] = logs;
    Ok([
        merged(context, labels[0], first_outputs, first_log)?,
        merged(context, labels[1], second_outputs, second_log)?,
    ])
}

/// Run `run` of `runs` of `program` under `label`: its output, and its line of the log (its
/// duration, the conditions of the machine after it).
fn launch(
    context: &Context,
    label: &str,
    program: &Path,
    (run, runs): (u64, u64),
    args_of: ArgsOf,
) -> Result<(Value, Value), Stop> {
    let output = context.raw.join(format!("{label}-run{run}.json"));
    let log_file = context.raw.join(format!("{label}-run{run}.log"));
    eprintln!("{label}: run {} of {runs}", run + 1);
    let started = std::time::Instant::now();
    let read = run_program(program, &args_of(run, &output), &output, &log_file)?;
    Ok((
        read,
        json!({
            "label": label,
            "run": run,
            "seconds": started.elapsed().as_secs_f64(),
            "conditions_after": context.machine.conditions(),
        }),
    ))
}

/// The runs of `label` merged, kept whole in the raw folder (`<label>-merged.json`).
fn merged(
    context: &Context,
    label: &str,
    mut outputs: Vec<Value>,
    log: Vec<Value>,
) -> Result<Runs, Stop> {
    let describe = outputs
        .first_mut()
        .and_then(|o| o.get_mut("describe"))
        .map_or(Value::Null, Value::take);
    let merged = merge_runs(outputs).map_err(Stop::Failed)?;
    let whole = context.raw.join(format!("{label}-merged.json"));
    let text = serde_json::to_string(&merged).map_err(|e| Stop::Failed(e.to_string()))?;
    std::fs::write(&whole, text).map_err(|e| Stop::Failed(format!("{}: {e}", whole.display())))?;
    Ok(Runs {
        merged,
        describe,
        log,
    })
}

/// A value that is absent.
static ABSENT: Value = Value::Null;

/// The series of identifier `id` in `series`, `null` when absent.
pub fn series_of<'a>(series: &'a [Value], id: &str) -> &'a Value {
    series.iter().find(|s| s["id"] == id).unwrap_or(&ABSENT)
}

/// The statistics of `metric` in the series `id` of `series`, `null` when absent.
pub fn metric<'a>(series: &'a [Value], id: &str, metric: &str) -> &'a Value {
    &series_of(series, id)["metrics"][metric]
}

/// The share of run `run` of `total` split over `runs`: the first runs take one more when it
/// does not divide.
pub fn share_of_run(total: u64, runs: u64, run: u64) -> u64 {
    total / runs.max(1) + u64::from(run < total % runs.max(1))
}

/// The series of several runs merged by their identifier: samples put end to end, counters
/// summed, the description of the first run kept, the number of runs counted. When a run
/// describes a series otherwise than the first (its `info`: the classes a run applied, say), the
/// merge says so: `info_by_run` holds the `info` of each run that has the series, in the order
/// of the runs. The runs are taken whole: their samples move into the merge instead of being
/// copied.
fn merge_runs(runs: Vec<Value>) -> Result<Vec<Value>, String> {
    let mut merged: Vec<Value> = Vec::new();
    for mut run in runs {
        let Some(Value::Array(all)) = run.get_mut("series").map(Value::take) else {
            return Err("a run has no series".to_owned());
        };
        for mut series in all {
            let id = series["id"]
                .as_str()
                .ok_or("a series has no identifier")?
                .to_owned();
            match merged.iter_mut().find(|m| m["id"] == id) {
                None => {
                    series["runs"] = json!(1);
                    merged.push(series);
                }
                Some(base) => {
                    let merged_runs = base["runs"].as_u64().unwrap_or(0);
                    base["runs"] = json!(merged_runs + 1);
                    let info = series["info"].take();
                    if base.get("info_by_run").is_none() && info != base["info"] {
                        let first = vec![base["info"].clone(); merged_runs as usize];
                        base["info_by_run"] = Value::Array(first);
                    }
                    // Looked up, not indexed: indexing would insert the key.
                    if let Some(by_run) = base.get_mut("info_by_run").and_then(Value::as_array_mut)
                    {
                        by_run.push(info);
                    }
                    let samples = match series["samples"].take() {
                        Value::Object(samples) => samples,
                        _ => Map::new(),
                    };
                    for (metric, values) in samples {
                        let more = match values {
                            Value::Array(more) => more,
                            _ => Vec::new(),
                        };
                        match base["samples"][&metric].as_array_mut() {
                            Some(list) => list.extend(more),
                            None => return Err(format!("{id}: a run lacks {metric}")),
                        }
                    }
                    for (name, value) in series["counters"].as_object().into_iter().flatten() {
                        let sum = base["counters"][name].as_u64().unwrap_or(0)
                            + value.as_u64().unwrap_or(0);
                        base["counters"][name] = json!(sum);
                    }
                }
            }
        }
    }
    Ok(merged)
}

/// A merged series with its samples replaced by their statistics, metric by metric. The
/// samples are read, never copied: only the other fields are.
pub fn summarised(series: &Value) -> Value {
    let Some(fields) = series.as_object() else {
        return series.clone();
    };
    let mut out: Map<String, Value> = fields
        .iter()
        .filter(|(name, _)| name.as_str() != "samples")
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    let mut metrics = Map::new();
    for (metric, values) in series["samples"].as_object().into_iter().flatten() {
        let mut numbers: Vec<f64> = values
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_f64)
            .collect();
        metrics.insert(metric.clone(), summary(&mut numbers));
    }
    out.insert("metrics".into(), Value::Object(metrics));
    Value::Object(out)
}

/// Count, extremes, mean, quartiles, interquartile range, 99th and 99.9th percentiles; the
/// count alone (0) for no value.
pub fn summary(values: &mut [f64]) -> Value {
    if values.is_empty() {
        return json!({ "count": 0 });
    }
    values.sort_by(f64::total_cmp);
    let (q1, p50, q3) = (
        quantile(values, 0.25),
        quantile(values, 0.5),
        quantile(values, 0.75),
    );
    json!({
        "count": values.len(),
        "min": values[0],
        "p50": p50,
        "q1": q1,
        "q3": q3,
        "iqr": q3 - q1,
        "p99": quantile(values, 0.99),
        "p999": quantile(values, 0.999),
        "max": values[values.len() - 1],
        "mean": values.iter().sum::<f64>() / values.len() as f64,
    })
}

/// The `q` quantile of sorted values, interpolated between the two nearest ranks.
fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let at = q.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    // Whole numbers already, between 0 and the last rank: the conversions drop nothing.
    let (low, high) = (at.floor() as usize, at.ceil() as usize);
    sorted[low] + (sorted[high] - sorted[low]) * (at - at.floor())
}

/// The rule of noise of DEC-103: a gap between two medians is read only past twice the larger
/// interquartile range of the two; with the step of the clock, where a verdict reads it, never
/// when both ranges are zero and the medians under 1.5 steps apart.
pub const NOISE_RULE: &str = "a gap between two medians is read only past twice the larger \
                              interquartile range of the two; otherwise: in the noise; where a \
                              verdict reads the step of the clock (describe.clock_resolution_ns), \
                              never when both ranges are zero and the medians under 1.5 steps \
                              apart: below the clock's resolution";

/// `a faster`, `b faster` or `in the noise`, by [`NOISE_RULE`] (`bench_runner::noise_gap`, the
/// one rule of the benches, without the step of the clock); `not measured` when a median or an
/// interquartile range is missing.
pub fn noise_verdict(a: &Value, b: &Value) -> &'static str {
    verdict_words(noise_gap_of(a, b))
}

/// A verdict of [`noise_gap_of`] in the words of [`noise_verdict`], `a` first: `not measured`
/// for `None`.
pub fn verdict_words(gap: Option<Gap>) -> &'static str {
    named_verdict(gap, "a faster", "b faster")
}

/// A verdict of [`noise_gap_of`] in words, the faster named by the caller (`first_lower`,
/// `second_lower`): `not measured` for `None`.
pub fn named_verdict(
    gap: Option<Gap>,
    first_lower: &'static str,
    second_lower: &'static str,
) -> &'static str {
    gap.map_or("not measured", |g| g.words(first_lower, second_lower))
}

/// The verdict of [`noise_verdict`], typed: the rule between the medians of the summaries `a`
/// and `b` (`a` first), without the step of the clock; `None` when a median or an interquartile
/// range is missing.
pub fn noise_gap_of(a: &Value, b: &Value) -> Option<Gap> {
    let (ma, mb) = (a["p50"].as_f64()?, b["p50"].as_f64()?);
    let (ia, ib) = (a["iqr"].as_f64()?, b["iqr"].as_f64()?);
    Some(bench_runner::noise_gap((ma, ia), (mb, ib), None))
}

/// The setting of the default rate of the simulation (`frame.sim.rate_hz`, DEC-116): the length
/// of one step is the threshold of the « saturated cores » variants.
pub const SIM_RATE_SETTING: &str = "T3DD_PREP_COMMANDES_SIM_RATE_HZ";
/// Its default: 120 steps a second (DEC-116).
pub const DEFAULT_SIM_RATE_HZ: u64 = 120;

/// The length of one step at `rate_hz`, in ns.
pub fn step_ns(rate_hz: u64) -> f64 {
    1e9 / rate_hz.max(1) as f64
}

/// Whether a list setting may be empty (set to `""`): what turns a part of a bench off.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EmptyList {
    /// An empty list is refused.
    Refused,
    /// An empty list is read as no value.
    Allowed,
}

/// The values of a list setting set to `text`, or the error that refuses it, when empty.
fn empty_list<T>(name: &str, text: &str, empty: EmptyList) -> Option<Result<Vec<T>, Stop>> {
    if !text.trim().is_empty() {
        return None;
    }
    Some(match empty {
        EmptyList::Allowed => Ok(Vec::new()),
        EmptyList::Refused => Err(Stop::Usage(format!("{name}: an empty list is refused"))),
    })
}

/// A list setting: values separated by commas, each one of `allowed` (when not empty), none
/// repeated; empty when `empty` allows it.
pub fn list_setting(
    name: &str,
    default: &str,
    allowed: &[&str],
    empty: EmptyList,
) -> Result<Vec<String>, Stop> {
    let text = setting_text(name)?.unwrap_or_else(|| default.to_owned());
    list_from(name, &text, allowed, empty)
}

/// [`list_setting`], read from `text`.
fn list_from(
    name: &str,
    text: &str,
    allowed: &[&str],
    empty: EmptyList,
) -> Result<Vec<String>, Stop> {
    if let Some(values) = empty_list(name, text, empty) {
        return values;
    }
    let mut values: Vec<String> = Vec::new();
    for value in text.split(',').map(str::trim) {
        if value.is_empty() || (!allowed.is_empty() && !allowed.contains(&value)) {
            return Err(Stop::Usage(format!(
                "{name}: '{value}' is not one of {}",
                allowed.join(", ")
            )));
        }
        if !values.iter().any(|v| v == value) {
            values.push(value.to_owned());
        }
    }
    Ok(values)
}

/// A setting of whole numbers separated by commas, each at least `least`, sorted, none
/// repeated; empty when `empty` allows it.
pub fn numbers_setting(
    name: &str,
    default: &str,
    least: u64,
    empty: EmptyList,
) -> Result<Vec<u64>, Stop> {
    let text = setting_text(name)?.unwrap_or_else(|| default.to_owned());
    numbers_from(name, &text, least, empty)
}

/// [`numbers_setting`], read from `text`.
fn numbers_from(name: &str, text: &str, least: u64, empty: EmptyList) -> Result<Vec<u64>, Stop> {
    if let Some(values) = empty_list(name, text, empty) {
        return values;
    }
    let mut values = Vec::new();
    for value in text.split(',').map(str::trim) {
        let number: u64 = value
            .parse()
            .map_err(|_| Stop::Usage(format!("{name}: cannot read '{value}'")))?;
        if number < least {
            return Err(Stop::Usage(format!("{name}: {number} is under {least}")));
        }
        values.push(number);
    }
    values.sort_unstable();
    values.dedup();
    Ok(values)
}

/// A choice among `allowed`.
pub fn choice_setting(name: &str, default: &str, allowed: &[&str]) -> Result<String, Stop> {
    let value = setting_text(name)?.unwrap_or_else(|| default.to_owned());
    if !allowed.contains(&value.as_str()) {
        return Err(Stop::Usage(format!(
            "{name}: '{value}' is not one of {}",
            allowed.join(", ")
        )));
    }
    Ok(value)
}

/// A list of numbers as one argument of a measured program.
pub fn joined(values: &[u64]) -> String {
    values
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// The thread classes of `ordonnanceur.md` a setting may name (`prep-commandes-probe`).
pub const CLASSES: [&str; 6] = ["critical", "prompt", "standard", "economy", "idle", "unset"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantiles_are_interpolated() {
        assert_eq!(quantile(&[5.0], 0.99), 5.0);
        let even = [1.0, 2.0, 3.0, 4.0];
        assert_eq!(quantile(&even, 0.5), 2.5);
        let hundred: Vec<f64> = (0..101).map(f64::from).collect();
        assert_eq!(quantile(&hundred, 0.99), 99.0);
        let mut values = vec![3.0, 1.0, 2.0];
        let s = summary(&mut values);
        assert_eq!(s["p50"], json!(2.0));
        assert_eq!(s["max"], json!(3.0));
        assert_eq!(summary(&mut [])["count"], json!(0));
    }

    #[test]
    fn runs_merge_by_identifier() {
        let run = |samples: Value, count: u64| {
            json!({ "series": [{ "id": "s", "info": { "k": 1 },
                "samples": { "rt_ns": samples }, "counters": { "c": count } }] })
        };
        let merged = merge_runs(vec![run(json!([1, 2]), 3), run(json!([3]), 4)]);
        assert!(merged.is_ok());
        let merged = merged.unwrap_or_default();
        assert_eq!(merged[0]["samples"]["rt_ns"], json!([1, 2, 3]));
        assert_eq!(merged[0]["counters"]["c"], json!(7));
        assert_eq!(merged[0]["runs"], json!(2));
        let s = summarised(&merged[0]);
        assert_eq!(s["metrics"]["rt_ns"]["p50"], json!(2.0));
        assert!(s.get("samples").is_none());
        assert!(merged[0].get("info_by_run").is_none());
        // A run that describes the series otherwise: every run's description kept, in order.
        let classed = |class: &str| {
            json!({ "series": [{ "id": "s", "info": { "class": class },
                "samples": { "rt_ns": [1] }, "counters": {} }] })
        };
        let runs = vec![classed("economy"), classed("economy"), classed("standard")];
        let differing = merge_runs(runs).unwrap_or_default();
        assert_eq!(differing[0]["info"]["class"], "economy");
        assert_eq!(
            differing[0]["info_by_run"],
            json!([{ "class": "economy" }, { "class": "economy" }, { "class": "standard" }])
        );
        let lacking = json!({ "series": [{ "id": "s", "samples": {}, "counters": {} }] });
        let other = json!({ "series": [{ "id": "s", "samples": { "x": [1] }, "counters": {} }] });
        assert!(merge_runs(vec![lacking, other]).is_err());
    }

    #[test]
    fn shares_add_up() {
        assert_eq!((0..3).map(|r| share_of_run(10, 3, r)).sum::<u64>(), 10);
    }

    #[test]
    fn the_noise_rule_is_twice_the_larger_interquartile_range() {
        let s = |p50: f64, iqr: f64| json!({ "p50": p50, "iqr": iqr });
        assert_eq!(noise_verdict(&s(10.0, 1.0), &s(12.0, 0.5)), "in the noise");
        assert_eq!(noise_verdict(&s(10.0, 1.0), &s(12.5, 0.5)), "a faster");
        assert_eq!(noise_verdict(&s(12.5, 1.0), &s(10.0, 0.5)), "b faster");
        assert_eq!(noise_verdict(&json!({}), &s(1.0, 0.0)), "not measured");
    }

    /// The names `list`, owned.
    fn owned(list: &[&str]) -> Vec<String> {
        list.iter().map(|f| (*f).to_owned()).collect()
    }

    /// A level read on a machine: `host`, `level`, `arch`, and the features `on` at it.
    fn level(host: &str, level: &str, arch: &str, on: &[&str]) -> Level {
        let mut features = owned(on);
        features.sort();
        Level {
            cpu: CpuLevel {
                version: String::new(),
                host: host.into(),
                level: level.into(),
                arch: arch.into(),
                level_features: features.clone(),
                features,
                default_features: Vec::new(),
            },
            given: false,
        }
    }

    /// The level of the machine of measure, as `Level::read` gives it there.
    fn m2() -> Level {
        level(
            "aarch64-apple-darwin",
            "apple-m2",
            "aarch64",
            &["bf16", "i8mm", "neon"],
        )
    }

    /// The probe's source.
    const PROBE_SOURCE: &str = "probe/src/lib.rs";

    /// The probe's one list, `TARGET_FEATURES`, read once from its source (the probe is a project
    /// of its own, not a dependency of this one), as found: nothing asserted here, so that a
    /// failure never poisons the lock and hides its cause from the other tests.
    static PROBE_FEATURES: std::sync::LazyLock<Option<Vec<String>>> =
        std::sync::LazyLock::new(|| {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PROBE_SOURCE);
            let source = std::fs::read_to_string(path).unwrap_or_default();
            bench_runner::listed_in_source(&source, "TARGET_FEATURES")
        });

    /// The extensions the probe describes; fails the test that asks, at each call, when the list
    /// is not found or empty.
    fn probe_features() -> &'static [String] {
        let listed = PROBE_FEATURES.as_deref().unwrap_or_default();
        assert!(!listed.is_empty(), "{PROBE_SOURCE}: no TARGET_FEATURES");
        listed
    }

    /// What the probe says of a build: the extensions it describes, those named on.
    fn described(arch: &str, on: &[&str], debug: bool, counts: bool) -> Value {
        let features: Map<String, Value> = probe_features()
            .iter()
            .map(|n| (n.clone(), json!(on.contains(&n.as_str()))))
            .collect();
        json!({ "target_arch": arch, "target_features": features,
                "debug_assertions": debug, "counts_allocations": counts })
    }

    #[test]
    fn a_given_level_is_checked_and_read_from_rustc() {
        let cpus = "Available CPUs for this target:\n    native          - Select the CPU of \
                    the current host (currently apple-m2).\n    a64fx\n    apple-m1\n    \
                    apple-m2\n";
        let known: Vec<&str> = known_cpus(cpus).collect();
        assert_eq!(known, ["native", "a64fx", "apple-m1", "apple-m2"]);
        // A level by its name is taken; `native`, listed by rustc but naming no level, and a
        // level rustc does not know are refused.
        let host = "aarch64-apple-darwin";
        assert_eq!(given_level_refused("apple-m1", cpus, host), None);
        let native = given_level_refused("native", cpus, host);
        assert!(native.is_some_and(|m| m.contains("names no level") && m.contains(CPU_SETTING)));
        let unknown = given_level_refused("apple-m9", cpus, host);
        assert!(unknown.is_some_and(|m| m.contains("'apple-m9'") && m.contains(host)));
        // Read on the machine: bench_runner's writing, read in the root, its own read_with.
        let read = m2().written();
        assert_eq!(read["level"], "apple-m2");
        assert_eq!(read["read_in"], LEVEL_READ_IN);
        assert_ne!(read["level_read_with"], GIVEN_LEVEL_READ_WITH);
    }

    /// A level given by the setting, on a machine whose `native` differs from its name: the
    /// given level's features at both places, no gap, no `target-feature`, written as given;
    /// a level that turns on a feature this machine lacks is refused, the feature named.
    #[test]
    fn a_given_level_takes_its_own_features_and_none_the_machine_lacks() {
        let machine = || {
            let mut native = m2().cpu;
            // native has sha3 that its name lacks, and lacks i8mm that its name has.
            native.features = owned(&["bf16", "neon", "sha3"]);
            assert_eq!(native.feature_gap(), ["-i8mm", "+sha3"]);
            native
        };
        let floor = given_cpu(machine(), "apple-m1".into(), owned(&["neon"]));
        assert!(floor.is_ok(), "{floor:?}");
        let Ok(cpu) = floor else { return };
        assert_eq!(cpu.level, "apple-m1");
        assert_eq!(cpu.features, ["neon"]);
        assert_eq!(cpu.level_features, ["neon"]);
        assert!(cpu.feature_gap().is_empty());
        let config = cpu.rustflags_config();
        assert!(config.contains("target-cpu=apple-m1") && !config.contains("target-feature"));
        assert_eq!(
            (cpu.host.as_str(), cpu.arch.as_str()),
            ("aarch64-apple-darwin", "aarch64")
        );
        let level = Level { cpu, given: true };
        let written = level.written();
        assert_eq!(written["level_read_with"], GIVEN_LEVEL_READ_WITH);
        assert_eq!(
            written["native_features_read_with"],
            GIVEN_FEATURES_READ_WITH
        );
        assert_eq!(written["feature_gap"], json!([]));
        // apple-m2 turns on i8mm, which this machine lacks: refused, i8mm named, and only it.
        let past = given_cpu(
            machine(),
            "apple-m2".into(),
            owned(&["bf16", "i8mm", "neon"]),
        );
        assert!(
            past.is_err_and(|m| m.contains("i8mm")
                && !m.contains("bf16")
                && m.contains(CPU_SETTING))
        );
    }

    /// The level read on the machine builds with the gap by which `native` differs from its
    /// name, and the build is checked against `native`'s features, not the name's.
    #[test]
    fn a_build_is_checked_against_native_not_its_name() {
        let mut native = m2();
        // A machine that hides `i8mm` from its name (a virtual machine, say).
        native.cpu.features = owned(&["bf16", "neon"]);
        assert_eq!(native.cpu.feature_gap(), ["-i8mm"]);
        assert!(
            native
                .cpu
                .rustflags_config()
                .contains("\"-C\",\"target-feature=-i8mm\"")
        );
        let as_native = described("aarch64", &["neon", "bf16"], false, false);
        let as_name = described("aarch64", &["neon", "bf16", "i8mm"], false, false);
        assert!(built_as_asked(&as_native, &native.cpu, false).is_ok());
        assert!(built_as_asked(&as_name, &native.cpu, false).is_err());
    }

    #[test]
    fn a_build_is_checked_against_what_was_asked() {
        let m2_build = ["neon", "bf16", "i8mm"];
        let at = m2().cpu;
        assert!(built_as_asked(&described("aarch64", &m2_build, false, false), &at, false).is_ok());
        assert!(built_as_asked(&described("aarch64", &m2_build, false, true), &at, true).is_ok());
        // An extension of the level missing, debug assertions, allocations not as asked, another
        // architecture: refused.
        assert!(
            built_as_asked(&described("aarch64", &["neon"], false, false), &at, false).is_err()
        );
        assert!(built_as_asked(&described("aarch64", &m2_build, true, false), &at, false).is_err());
        assert!(built_as_asked(&described("aarch64", &m2_build, false, true), &at, false).is_err());
        assert!(built_as_asked(&described("x86_64", &m2_build, false, false), &at, false).is_err());
        // At the floor, `neon` alone: a program built past it is not the one asked either.
        let floor = level("aarch64-apple-darwin", "apple-m1", "aarch64", &["neon"]).cpu;
        assert!(
            built_as_asked(
                &described("aarch64", &["neon"], false, false),
                &floor,
                false
            )
            .is_ok()
        );
        assert!(
            built_as_asked(
                &described("aarch64", &m2_build, false, false),
                &floor,
                false
            )
            .is_err()
        );
        // On x86-64, the level's extensions on: taken; the build at the target's default, which
        // lacks them, refused.
        let x86 = ["sse2", "sse4.2", "avx2", "fma", "avx512f"];
        let znver4 = level("x86_64-unknown-linux-gnu", "znver4", "x86_64", &x86).cpu;
        assert!(built_as_asked(&described("x86_64", &x86, false, false), &znver4, false).is_ok());
        assert!(
            built_as_asked(
                &described("x86_64", &["sse2"], false, false),
                &znver4,
                false
            )
            .is_err()
        );
        // A list that checks nothing: no described feature on at the level, refused even when
        // each is as the level sets it.
        let bare = level(
            "riscv64gc-unknown-linux-gnu",
            "generic-rv64",
            "riscv64",
            &["m"],
        )
        .cpu;
        assert!(built_as_asked(&described("riscv64", &[], false, false), &bare, false).is_err());
        let none = json!({ "target_arch": "aarch64", "target_features": {},
                           "debug_assertions": false, "counts_allocations": false });
        assert!(built_as_asked(&none, &at, false).is_err());
        assert!(built_as_asked(&json!({ "target_arch": "aarch64" }), &at, false).is_err());
    }

    /// On this machine, the level read by `bench/shared/`: a program that describes the features
    /// on at it is the one asked; one that flips one of them is not. Nothing of a machine is
    /// written in the test.
    #[test]
    fn a_build_is_checked_against_the_level_read_here() {
        let read = machine_cpu(Path::new(env!("CARGO_MANIFEST_DIR")));
        assert!(read.is_ok(), "{read:?}");
        let Ok(cpu) = read else { return };
        let names = probe_features();
        let on: Vec<&str> = names
            .iter()
            .map(String::as_str)
            .filter(|n| cpu.features.iter().any(|f| f == n))
            .collect();
        assert!(
            !on.is_empty(),
            "no described feature is on at {}",
            cpu.level
        );
        assert!(built_as_asked(&described(&cpu.arch, &on, false, false), &cpu, false).is_ok());
        for flipped in names.iter().map(String::as_str) {
            let other: Vec<&str> = if on.contains(&flipped) {
                on.iter().copied().filter(|n| *n != flipped).collect()
            } else {
                on.iter().copied().chain([flipped]).collect()
            };
            assert!(
                built_as_asked(&described(&cpu.arch, &other, false, false), &cpu, false).is_err(),
                "{flipped}"
            );
        }
    }

    #[test]
    fn a_build_replays_from_the_root() {
        let build = Build {
            name: "x",
            manifest: "bench/x/Cargo.toml",
            folder: "target/bench/x",
            features: "count-allocations",
            program: "x",
        };
        let level = m2();
        let line = build.replay(&level);
        assert!(
            line.starts_with("cargo build --release --locked --manifest-path bench/x/Cargo.toml")
        );
        assert!(line.contains(
            "target.\"aarch64-apple-darwin\".rustflags=[\"-C\",\"target-cpu=apple-m2\"]"
        ));
        assert_eq!(
            target_flags_config(
                "x86_64-unknown-linux-gnu",
                Some("znver4"),
                &["--remap-path-prefix=/a=/b"]
            ),
            "target.\"x86_64-unknown-linux-gnu\".rustflags=[\"-C\",\"target-cpu=znver4\",\"--remap-path-prefix=/a=/b\"]"
        );
        assert_eq!(
            target_flags_config("aarch64-apple-darwin", None, &["--remap-path-prefix=/a=/b"]),
            "target.\"aarch64-apple-darwin\".rustflags=[\"--remap-path-prefix=/a=/b\"]"
        );
        assert!(line.ends_with("--features count-allocations"));
        assert!(build.counts_allocations());
        let plain = Build {
            features: "",
            ..build
        };
        assert!(!plain.counts_allocations());
        assert_eq!(
            build
                .args(&level)
                .iter()
                .filter(|a| *a == "--config")
                .count(),
            1 + PINNED_RELEASE.len()
        );
    }

    #[test]
    fn the_environment_is_refused_or_recorded() {
        let vars = |list: &[(&str, &str)]| -> Vec<(String, String)> {
            list.iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect()
        };
        assert_eq!(
            sort_environment(vars(&[("SDKROOT", "/sdk"), ("PATH", "/bin")])).map(|m| m.len()),
            Ok(1)
        );
        assert_eq!(
            sort_environment(vars(&[("RUSTFLAGS", ""), ("CARGO_PROFILE_DEV_X", "1")])),
            Err(vec![
                "CARGO_PROFILE_DEV_X".to_owned(),
                "RUSTFLAGS".to_owned()
            ])
        );
    }

    /// What `xtask/src/provenance.rs` records and these benches neither refuse nor record: the C
    /// tools of a build script and their flags, the jobs shared with another build tool, and
    /// Cargo's own log. The builds here have no C to build and run no build tool beside Cargo.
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

    /// The lists of variables, read against those of `xtask/src/provenance.rs`.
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

    /// The classes a setting may name are those the measured side poses.
    #[test]
    fn the_classes_are_those_of_the_probe() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("probe/src/lib.rs");
        let source = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(
            bench_runner::listed_in_source(&source, "CLASSES"),
            Some(CLASSES.map(str::to_owned).to_vec())
        );
    }

    #[test]
    fn the_release_profile_is_the_engine_s() {
        let manifest = include_str!("../../../Cargo.toml");
        let release = manifest
            .split("[profile.release]")
            .nth(1)
            .and_then(|rest| rest.split("\n[").next())
            .unwrap_or("");
        let written: Vec<(&str, &str)> = release
            .lines()
            .map(|l| l.split('#').next().unwrap_or("").trim())
            .filter(|l| !l.is_empty())
            .filter_map(|l| l.split_once(" = "))
            .collect();
        assert!(written.len() >= 4, "{written:?}");
        for &(key, value) in &written {
            if key == "strip" {
                continue;
            }
            let pinned = PINNED_RELEASE
                .iter()
                .find_map(|s| s.strip_prefix(&format!("profile.release.{key}=")));
            assert_eq!(pinned, Some(value), "{key}");
        }
        // The other way: a key pinned here and not written in the root profile is Cargo's
        // default there, so the pin must be that default (a key taken out of the root profile
        // falls back to the default, and the pin would then part from the engine).
        for setting in PINNED_RELEASE {
            let pin = setting
                .strip_prefix("profile.release.")
                .and_then(|s| s.split_once('='));
            assert!(pin.is_some(), "{setting}");
            let Some((key, value)) = pin else { continue };
            if written.iter().any(|(k, _)| *k == key) {
                continue;
            }
            let default = CARGO_RELEASE_DEFAULTS
                .iter()
                .find_map(|(k, v)| (*k == key).then_some(*v));
            assert_eq!(
                default,
                Some(value),
                "{key} is pinned, not in the root profile"
            );
        }
    }

    /// Cargo's defaults of the release profile (the Cargo book, « Profiles », release), written
    /// as the pins are.
    const CARGO_RELEASE_DEFAULTS: [(&str, &str); 7] = [
        ("opt-level", "3"),
        ("lto", "false"),
        ("codegen-units", "16"),
        ("panic", "\"unwind\""),
        ("debug-assertions", "false"),
        ("overflow-checks", "false"),
        ("incremental", "false"),
    ];

    #[test]
    fn a_socket_path_counts_the_folder_of_the_run() {
        let folder = Path::new("/tmp");
        let run_folder = format!("t3dd-socket-{}", std::process::id());
        assert_eq!(
            socket_path_bytes(folder, "socket", 17),
            "/tmp/".len() + run_folder.len() + 1 + 17
        );
        assert!(socket_room(folder, "socket", 17).is_ok());
        assert!(socket_room(folder, "socket", UNIX_SOCKET_PATH_BYTES).is_err());
    }

    #[test]
    fn an_empty_list_is_read_where_it_is_allowed() {
        assert_eq!(
            numbers_from("N", "", 1, EmptyList::Allowed).ok(),
            Some(Vec::new())
        );
        assert!(numbers_from("N", " ", 1, EmptyList::Refused).is_err());
        assert_eq!(
            numbers_from("N", "4, 1,4", 1, EmptyList::Refused).ok(),
            Some(vec![1, 4])
        );
        assert!(numbers_from("N", "1,", 1, EmptyList::Allowed).is_err());
        assert_eq!(
            list_from("L", "", &["a"], EmptyList::Allowed).ok(),
            Some(Vec::new())
        );
        assert!(list_from("L", "", &["a"], EmptyList::Refused).is_err());
        assert!(list_from("L", "a,b", &["a"], EmptyList::Allowed).is_err());
    }
}
