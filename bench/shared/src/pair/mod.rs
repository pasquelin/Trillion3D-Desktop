//! The frame of a bench that measures crates of the engine on a head against its reference,
//! written once (README.md, « Le cadre à deux bâtis »): the two copies of the repository where
//! those crates alone change (one, or several whose interfaces move together), their builds, the launches in turn; the reading of the launches and
//! the noise rule at p50 and p99 ([`reading`]); the control « A against A » and the conditions
//! under which it serves a measure ([`control`]); the issues 1 to 3 ([`decide()`]); the settings
//! every such bench reads the same way ([`settings`]). Served by `bench/ordonnanceur` (the crate
//! `t3dd_tasks`), `bench/gpu-plan` (the crate `t3dd_gpu`) and `bench/gpu-encodage-copies` (the
//! crates `t3dd_gpu`, `t3dd_gpu_metal` and `t3dd_metal_bridge`); each keeps its paths, its settings,
//! its measured program and its words of decision.
//!
//! The copies: one source of the measured program, built twice. Each build is made in a temporary
//! copy of the repository at the bench's commit, outside the repository, where the crates measured
//! are put back as they are at the head in one and at the reference in the other: every other crate,
//! the measured program and its lock file, the manifest of the workspace, the Cargo
//! configuration and the toolchain are the bench's, the same in both. The same profile, the same
//! CPU level, the same command. Nothing is written in the repository; the copies and their builds
//! go with the run folder (DEC-131).

pub mod command;
pub mod control;
pub mod decide;
pub mod reading;
pub mod settings;
// The aids the tests of the benches of two builds share, behind the two barriers of the test aids.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_support;

use crate::{
    Context, CpuLevel, Resolved, RunFolder, Stop, git, git_command, json_of, machine_cpu, output_of,
};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use settings::still_the_bench_commit;

pub use command::{PairCommand, PairSettings, Rules};
pub use control::{Control, Measure};
pub use decide::{NOT_SLOWER, SLOWER, UNDECIDED, Words, decide};
pub use reading::{
    Launch, Reading, SUMMARY, Side, Sides, Summary, TickRule, blocked_on, gap_at, read_path,
};
pub use settings::{
    CHECKED_BY_THE_TAIL, PROGRAM_THREADS, Revision, Session, bench_commit, differing,
    enough_for_a_tail, parts_fit, revisions, units, variant_parts,
};

/// The build folder, at the root of a copy.
const BUILD_FOLDER: &str = "target";
/// The name of a run folder in the bench's own folder: this, then the number of the process.
const RUN_PREFIX: &str = "run-";
/// Where the CPU level of the builds is read, written in the result with it.
const CPU_READ_IN: &str =
    "the folder of the measured program in the copy of the reference (its toolchain)";
/// The order of the launches, as a result writes it.
const LAUNCH_ORDER: &str = "the two builds in turn, the reference first, the order of each pair reversed from one pair to the next";

/// What a bench of two builds is: its names, the crates it measures, its measured program, the
/// variables of the settings the frame reads, and its build.
#[derive(Debug)]
pub struct Frame {
    /// The name of the bench, as the envelope of its results writes it (`bench`), and as its
    /// messages start.
    pub bench: &'static str,
    /// The crates measured, relative to the root of the repository, one at least: put back
    /// together from the commit of each build, so that a change whose interfaces span several
    /// crates builds on both sides.
    pub crates: &'static [&'static str],
    /// The measured program, relative to the root.
    pub timed: &'static str,
    /// The measured program, as `ps` names it.
    pub program: &'static str,
    /// The profile the measured program is built with, and its folder in the build folder.
    pub profile: &'static str,
    /// The settings of that profile, given again by `--config` (`profile.<profile>.<key>=<value>`)
    /// so that no Cargo configuration file changes them.
    pub pinned: &'static [&'static str],
    /// The panic strategy a build must be described with (`--describe`, `panic`), when the bench
    /// asks one: `unwind` for a profile whose cleanup pads the measure looks at.
    pub panic: Option<&'static str>,
    /// The file that marks a run folder of this bench: only such a folder is removed as left
    /// over.
    pub run_marker: &'static str,
    /// The variable of the head.
    pub head: &'static str,
    /// The variable of the reference.
    pub reference: &'static str,
    /// The variable of the branch the reference is read from.
    pub mainline: &'static str,
    /// The variable of the result file of the control of the session.
    pub control: &'static str,
    /// The variable of the lots kept in a launch.
    pub lots: &'static str,
    /// The variable of the launches of each build.
    pub executions: &'static str,
    /// What the words of a decision cite after them (the point of the design that writes the
    /// rule, ` (point 30 (e))`), or nothing.
    pub cite: &'static str,
    /// What makes a value read finer when a decision is below the clock (« N raised »): what
    /// lowers the step of a value against the gap it reads.
    pub raise: &'static str,
    /// What narrows the spread of the values when a control fails (« N raised »).
    pub steady: &'static str,
}

impl Frame {
    /// The names of the crates measured (`t3dd_tasks`), the last part of each folder, in their
    /// order.
    pub(crate) fn crate_names(&self) -> impl Iterator<Item = &'static str> {
        self.crates
            .iter()
            .map(|dir| dir.rsplit('/').next().unwrap_or(dir))
    }

    /// The crates measured as the words of a result say them: `crate t3dd_tasks`, or `crates
    /// t3dd_gpu, t3dd_gpu_metal` when several.
    pub(crate) fn crates_said(&self) -> String {
        let names: Vec<&str> = self.crate_names().collect();
        let kind = if names.len() > 1 { "crates" } else { "crate" };
        format!("{kind} {}", names.join(", "))
    }

    /// Why the crates of the frame cannot be put back as one set, if they cannot: none, a folder
    /// named twice, a folder inside another, two folders of the same name (their trees would be
    /// written under one key), or a folder that is not relative to the root of the repository
    /// (absolute, ended by `/`, with an empty part, `.` or `..`).
    pub(crate) fn crates_refused(&self) -> Option<String> {
        if self.crates.is_empty() {
            return Some("no crate".to_owned());
        }
        let name = |dir: &'static str| dir.rsplit('/').next().unwrap_or(dir);
        let nested = |outer: &str, inner: &str| {
            inner
                .strip_prefix(outer)
                .is_some_and(|rest| rest.starts_with('/'))
        };
        for (rank, dir) in self.crates.iter().enumerate() {
            let bad_part = dir
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..");
            if dir.is_empty() || bad_part {
                return Some(format!(
                    "the folder '{dir}' is not a folder of the repository: empty, absolute, ended \
                     by '/', or with an empty part, '.' or '..'"
                ));
            }
            for other in self.crates.iter().skip(rank + 1) {
                if dir == other {
                    return Some(format!("'{dir}' named twice"));
                }
                if nested(dir, other) || nested(other, dir) {
                    return Some(format!("'{dir}' and '{other}' are one inside the other"));
                }
                if name(dir) == name(other) {
                    return Some(format!("'{dir}' and '{other}' end with the same name"));
                }
            }
        }
        None
    }

    /// The crates of the frame, refused by [`Frame::crates_refused`]: a fault of the bench.
    pub(crate) fn check_crates(&self) -> Result<(), Stop> {
        match self.crates_refused() {
            None => Ok(()),
            Some(why) => Err(Stop::Failed(format!(
                "{}: the crates of the frame cannot be put back: {why}",
                self.bench
            ))),
        }
    }

    /// The folders of the crates measured, as a message says them.
    pub(crate) fn crate_dirs(&self) -> String {
        self.crates.join(", ")
    }

    /// The build at the level of `cpu`, as a line that runs again from the root of a copy.
    pub fn replay_build(&self, cpu: &CpuLevel) -> String {
        crate::replay_in(self.timed, self.build_args(cpu))
    }

    /// The arguments of the build at the level of `cpu`, run in the measured program's folder of
    /// a copy: its profile, pinned, with the lock, into the build folder of the copy.
    pub(crate) fn build_args(&self, cpu: &CpuLevel) -> Vec<String> {
        let mut args = vec![
            "build".to_owned(),
            "--profile".to_owned(),
            self.profile.to_owned(),
            "--locked".to_owned(),
            "--target-dir".to_owned(),
            self.target_dir(),
            "--config".to_owned(),
            cpu.rustflags_config(),
        ];
        args.extend(crate::config_args(self.pinned));
        args
    }

    /// Whether a build is the one asked for, or why not: the check every bench shares
    /// (`CpuLevel::check_release_described`: the level, no debug assertions), then the panic
    /// strategy the bench asks, if it asks one.
    pub(crate) fn built_as_asked(&self, compiled: &Value, cpu: &CpuLevel) -> Result<(), String> {
        let options = self
            .panic
            .map_or_else(|| json!({}), |panic| json!({ "panic": panic }));
        cpu.check_release_with(compiled, &options)
    }

    /// The build folder of a copy, relative to the measured program's folder.
    pub(crate) fn target_dir(&self) -> String {
        crate::back_to_root(self.timed, BUILD_FOLDER)
    }
}

/// One of the two builds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Build {
    /// The crate as the reference has it.
    Reference,
    /// The crate as the head has it.
    Head,
}

impl Build {
    /// Both builds, in the order they are made and launched first.
    pub const BOTH: &[Build] = &[Build::Reference, Build::Head];

    /// Its name, in the result and as the folder of its copy.
    pub fn name(self) -> &'static str {
        match self {
            Build::Reference => "reference",
            Build::Head => "head",
        }
    }
}

/// A copy of the repository for one build.
struct WorkCopy {
    /// Its build.
    build: Build,
    /// Its root.
    root: PathBuf,
}

/// Unpacks the tree of `commit` — the `paths` of it, or all of it — into `into`, through
/// `git archive` read by `tar`: nothing is written in the repository, not even its index.
fn extract(repository: &Path, commit: &str, paths: &[&str], into: &Path) -> Result<(), Stop> {
    let mut archive = git_command(repository)
        .args(["archive", "--format=tar", commit, "--"])
        .args(paths)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Stop::Failed(format!("git archive {commit}: {e}")))?;
    let stream = archive
        .stdout
        .take()
        .ok_or_else(|| Stop::Failed(format!("git archive {commit}: no output")))?;
    let unpacked = Command::new("tar")
        .args(["-x", "-f", "-", "-C"])
        .arg(into)
        .stdin(stream)
        .output();
    let archived = archive
        .wait_with_output()
        .map_err(|e| Stop::Failed(format!("git archive {commit}: {e}")))?;
    let unpacked = unpacked.map_err(|e| Stop::Failed(format!("tar: {e}")))?;
    // Both said when either failed: a `tar` that stops (a full disk) ends `git archive` on a
    // broken pipe, and a `git archive` that fails leaves `tar` an archive cut short.
    if !archived.status.success() || !unpacked.status.success() {
        return Err(Stop::Failed(format!(
            "git archive {commit}: {}: {}; tar, into {}: {}: {}",
            archived.status,
            String::from_utf8_lossy(&archived.stderr).trim(),
            into.display(),
            unpacked.status,
            String::from_utf8_lossy(&unpacked.stderr).trim()
        )));
    }
    Ok(())
}

/// The crates of `dirs` that the tree of a commit holds, as `git ls-tree --name-only` lists them
/// (`listing`), in the order of `dirs`: a crate added after that commit is not among them.
fn crates_held<'a>(dirs: &[&'a str], listing: &str) -> Vec<&'a str> {
    dirs.iter()
        .copied()
        .filter(|dir| listing.lines().any(|line| line.trim() == *dir))
        .collect()
}

/// The copy of `build` in `into`, made new: the tree of `bench_commit`, then the crates of `frame`
/// put back as they are at `crate_commit`, their files of the bench's commit removed first (a file
/// a crate does not have at `crate_commit` is not left). A crate `crate_commit` does not hold yet
/// (one added since, which its crates never call) keeps the bench's.
fn make_copy(
    frame: &Frame,
    repository: &Path,
    bench_commit: &str,
    build: Build,
    crate_commit: &str,
    into: PathBuf,
) -> Result<WorkCopy, Stop> {
    let failed = |what: &Path, e: std::io::Error| Stop::Failed(format!("{}: {e}", what.display()));
    fs::create_dir(&into).map_err(|e| failed(&into, e))?;
    extract(repository, bench_commit, &[], &into)?;
    let mut listing = vec!["ls-tree", "--name-only", crate_commit, "--"];
    listing.extend_from_slice(frame.crates);
    let listed = git(repository, &listing)
        .map_err(|e| Stop::Failed(format!("the crates of {crate_commit}: {e}")))?;
    let held = crates_held(frame.crates, &listed);
    if held.is_empty() {
        return Err(Stop::Failed(format!(
            "{crate_commit} holds none of {}",
            frame.crate_dirs()
        )));
    }
    for dir in &held {
        let measured = into.join(dir);
        fs::remove_dir_all(&measured).map_err(|e| failed(&measured, e))?;
    }
    extract(repository, crate_commit, &held, &into)?;
    for dir in frame.crates {
        if !into.join(dir).join("Cargo.toml").is_file() {
            return Err(Stop::Failed(format!(
                "the copy of the {} has no {dir} of {crate_commit}",
                build.name()
            )));
        }
    }
    Ok(WorkCopy { build, root: into })
}

impl WorkCopy {
    /// The measured program of this copy, once built.
    fn program(&self, frame: &Frame) -> PathBuf {
        self.root
            .join(BUILD_FOLDER)
            .join(frame.profile)
            .join(format!("{}{}", frame.program, std::env::consts::EXE_SUFFIX))
    }

    /// The folder of the measured program in this copy.
    fn timed(&self, frame: &Frame) -> PathBuf {
        self.root.join(frame.timed)
    }

    /// Builds the measured program of this copy at the level of `cpu`.
    fn build(&self, frame: &Frame, cpu: &CpuLevel) -> Result<(), Stop> {
        output_of(
            "cargo",
            Command::new("cargo")
                .args(frame.build_args(cpu))
                .current_dir(self.timed(frame)),
        )
        .map(drop)
        .map_err(|e| {
            Stop::Failed(format!(
                "the build of the {} failed: {e}",
                self.build.name()
            ))
        })
    }
}

/// The two builds of a run: their run folder, their copies, what they were built with and for.
pub struct Pair {
    frame: &'static Frame,
    /// The run folder, which holds the two copies and their builds: removed when dropped.
    run_folder: Option<RunFolder>,
    removed_left_runs: Vec<String>,
    copies: Vec<WorkCopy>,
    toolchain: Value,
    cpu: Option<CpuLevel>,
    compiled: Map<String, Value>,
}

impl Pair {
    /// The pair of `frame`, nothing made yet.
    pub fn new(frame: &'static Frame) -> Pair {
        Pair {
            frame,
            run_folder: None,
            removed_left_runs: Vec::new(),
            copies: Vec::new(),
            toolchain: Value::Null,
            cpu: None,
            compiled: Map::new(),
        }
    }

    fn copy_of(&self, build: Build) -> Result<&WorkCopy, Stop> {
        self.copies
            .iter()
            .find(|c| c.build == build)
            .ok_or_else(|| Stop::Failed(format!("no copy of the {}", build.name())))
    }

    /// The CPU level of the machine, read by [`Pair::build`].
    pub(crate) fn cpu(&self) -> Result<&CpuLevel, Stop> {
        crate::read_before(&self.cpu, "the CPU level")
    }

    /// The environment of the builds, as a result writes it, read once before the lock: refused
    /// when a variable would change the build behind its level and profile (a variable of Cargo
    /// or of the compiler, or one of the C tools the build scripts of the engine's dependencies
    /// run).
    pub fn build_environment() -> Result<Map<String, Value>, Stop> {
        crate::build_environment_or_stop(
            changes_the_build,
            crate::situates_a_build,
            "the build behind the bench's level and profile",
        )
    }

    /// Makes the two copies of the `session` in a run folder of its work folder and builds the
    /// measured program in each, for the host and at the CPU level of the machine, both read on
    /// it; checks what each was compiled for. The bench's commit is read again first, under the
    /// machine's lock: a commit in the measured tree since the settings stops the bench.
    pub fn build(&mut self, root: &Path, session: &Session) -> Result<(), Stop> {
        let frame = self.frame;
        let commits = (
            session.bench_commit.as_str(),
            session.head.commit.as_str(),
            session.reference.commit.as_str(),
        );
        let work: &Resolved = &session.work;
        still_the_bench_commit(commits.0, &bench_commit(root)?)?;
        // The run folder in the bench's own folder: marked, removed at the end whatever happens;
        // the run folders an interrupted run left, removed first.
        let (folder, removed) =
            RunFolder::make_marked(work, RUN_PREFIX, frame.run_marker, frame.bench)?;
        let run = folder.path().to_path_buf();
        self.removed_left_runs = removed;
        self.run_folder = Some(folder);
        for &build in Build::BOTH {
            let commit = match build {
                Build::Reference => commits.2,
                Build::Head => commits.1,
            };
            eprintln!(
                "{}: the copy of the {}, {} at {} and {} at {commit}",
                frame.bench,
                build.name(),
                frame.program,
                commits.0,
                frame.crate_dirs()
            );
            let copy = make_copy(
                frame,
                root,
                commits.0,
                build,
                commit,
                run.join(build.name()),
            )?;
            self.copies.push(copy);
        }
        let first = self.copy_of(Build::Reference)?.timed(frame);
        let cpu = machine_cpu(&first).map_err(Stop::Failed)?;
        self.toolchain = cpu.toolchain()?;
        for copy in &self.copies {
            eprintln!(
                "{}: building the {} for {} at the CPU level of the machine, {}",
                frame.bench,
                copy.build.name(),
                cpu.host,
                cpu.level
            );
            copy.build(frame, &cpu)?;
            let compiled = crate::checked_build::described_build(
                &copy.program(frame),
                &["--describe"],
                &cpu.build_named(&format!("the build of the {}", copy.build.name())),
                &|compiled| frame.built_as_asked(compiled, &cpu),
            )?;
            self.compiled.insert(copy.build.name().to_owned(), compiled);
        }
        self.cpu = Some(cpu);
        Ok(())
    }

    /// One launch of the build `build` given `params`: its output, also written to the raw folder.
    fn launch(
        &self,
        context: &Context,
        rank: u64,
        build: Build,
        params: &Value,
    ) -> Result<Value, Stop> {
        let frame = self.frame;
        eprintln!("{}: launch {rank}, the {}", frame.bench, build.name());
        let copy = self.copy_of(build)?;
        let printed = output_of(
            frame.program,
            Command::new(copy.program(frame)).args(["--params", &params.to_string()]),
        )
        .map_err(Stop::Failed)?;
        let raw = context
            .raw
            .join(format!("launch-{rank}-{}.json", build.name()));
        fs::create_dir_all(&context.raw)
            .and_then(|()| fs::write(&raw, &printed))
            .map_err(|e| Stop::Failed(format!("{}: {e}", raw.display())))?;
        json_of(&format!("launch {rank}"), &printed)
    }

    /// `executions` launches of each build given `params`, in turn, the reference first, the
    /// order of each pair reversed from one pair to the next (a slow drift of the machine favours
    /// neither build); the conditions of the machine read around each launch, which is judged at
    /// rest by the limits of the run.
    pub(crate) fn launches(
        &self,
        context: &Context,
        executions: u64,
        params: &Value,
    ) -> Result<Vec<Launch>, Stop> {
        let mut launches = Vec::new();
        let mut order = Build::BOTH.to_vec();
        let mut before = context.machine.conditions();
        let mut rank = 0;
        for _ in 0..executions {
            for &build in &order {
                let output = self.launch(context, rank, build, params)?;
                let after = context.machine.conditions();
                let not_at_rest = context.not_at_rest_around("the launch", &before, &after);
                launches.push(Launch {
                    rank,
                    build,
                    output,
                    not_at_rest,
                });
                before = after;
                rank += 1;
            }
            order.reverse();
        }
        Ok(launches)
    }

    /// Writes into `result`, in this order, what a result says of the copies and the builds:
    /// `copies`, `toolchain`, `cpu_level`, `build` (the line that builds again), `profile`,
    /// `compiled`, `launch_order`.
    fn write(&self, result: &mut Map<String, Value>) -> Result<(), Stop> {
        let frame = self.frame;
        let cpu = self.cpu()?;
        let fields = [
            (
                "copies",
                json!({
                    "made_from": format!(
                        "git archive of the bench's commit, then {} put back from the commit of each build",
                        frame.crate_dirs()
                    ),
                    "removed_left_runs": self.removed_left_runs,
                }),
            ),
            ("toolchain", self.toolchain.clone()),
            ("cpu_level", cpu.written(CPU_READ_IN)),
            ("build", json!(frame.replay_build(cpu))),
            ("profile", json!(frame.profile)),
            ("compiled", Value::Object(self.compiled.clone())),
            ("launch_order", json!(LAUNCH_ORDER)),
        ];
        insert(result, fields);
        Ok(())
    }

    /// The measure of a run: `run.executions` launches of each build in turn
    /// (`Pair::launches`), given `run.params` and the changes of the clock the machine side
    /// reads; each path of `run.paths` read by `run.rule`; the decision of the frame said in
    /// `run.words`; and the result, its fields in this order: `decision`, the bench's
    /// `after_decision`, `paths`, its `after_paths`, `noise_rule`, `clock_step_ns`,
    /// `bench_commit`, the fields of the copies and the builds (`Pair::write`), its
    /// `after_builds`, `launches` (each launch's `run.launch_fields`), its `last`. What the bench
    /// adds, `own` gives it from the launches and the CPU level of the machine.
    pub fn run(
        &self,
        context: &Context,
        run: &Run,
        own: &dyn Fn(&[Launch], &CpuLevel) -> Fields,
    ) -> Result<Value, Stop> {
        let mut params = run.params.clone();
        params["clock_step_changes"] = json!(context.settings.clock_step_changes());
        let launches = self.launches(context, run.executions, &params)?;
        let read: Vec<Value> = run
            .paths
            .iter()
            .map(|path| reading::read_path(&launches, path, run.rule))
            .collect();
        let decision = decide::decide(self.frame, &read, &launches, run.control, run.words);
        let fields = own(&launches, self.cpu()?);
        let written: Vec<Value> = launches
            .iter()
            .map(|l| l.written(run.paths, run.launch_fields))
            .collect();
        let mut result = Map::new();
        insert(&mut result, [("decision", decision)]);
        insert(&mut result, fields.after_decision);
        insert(&mut result, [("paths", json!(read))]);
        insert(&mut result, fields.after_paths);
        insert(
            &mut result,
            [
                ("noise_rule", json!(run.noise_rule)),
                ("clock_step_ns", json!(largest_step(&launches))),
                ("bench_commit", json!(run.bench_commit)),
            ],
        );
        self.write(&mut result)?;
        insert(&mut result, fields.after_builds);
        insert(&mut result, [("launches", json!(written))]);
        insert(&mut result, fields.last);
        Ok(Value::Object(result))
    }
}

/// What a run of a pair is given ([`Pair::run`]).
pub struct Run<'a> {
    /// The launches of each build.
    pub executions: u64,
    /// What each launch of the measured program is given (`--params`), but the changes of the
    /// clock, which the machine side reads.
    pub params: &'a Value,
    /// The paths read, in the order the result writes them.
    pub paths: &'a [String],
    /// How the step of a path is read.
    pub rule: TickRule,
    /// The control of the session.
    pub control: &'a Control,
    /// The words of the bench's issues.
    pub words: &'a Words,
    /// What each launch writes of each path ([`Launch::written`]).
    pub launch_fields: &'a [&'a str],
    /// The bench's commit.
    pub bench_commit: &'a str,
    /// The noise rule as the result writes it.
    pub noise_rule: String,
}

/// What a bench adds to the result of a run, at the places [`Pair::run`] names.
#[derive(Default)]
pub struct Fields {
    /// After `decision`.
    pub after_decision: Vec<(&'static str, Value)>,
    /// After `paths`.
    pub after_paths: Vec<(&'static str, Value)>,
    /// After the fields of the copies and the builds.
    pub after_builds: Vec<(&'static str, Value)>,
    /// Last.
    pub last: Vec<(&'static str, Value)>,
}

/// Inserts `fields` into `result`, in their order.
fn insert(
    result: &mut Map<String, Value>,
    fields: impl IntoIterator<Item = (&'static str, Value)>,
) {
    for (key, value) in fields {
        result.insert(key.to_owned(), value);
    }
}

/// Whether the variable `name` would change what a bench builds: a variable of Cargo or of the
/// compiler, or one of the C tools that the build scripts of the engine's dependencies run.
fn changes_the_build(name: &str) -> bool {
    crate::changes_a_build(name) || crate::C_BUILD_VARIABLES.contains(&name)
}

/// The largest step of the clock the launches wrote (`result.clock_step_ns`).
fn largest_step(launches: &[Launch]) -> Option<f64> {
    launches
        .iter()
        .filter_map(|l| l.output["result"]["clock_step_ns"].as_f64())
        .reduce(f64::max)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    use crate::test_support::{self, aarch64_level};

    /// Fixed (test): a frame of a bench of the crate `t3dd_tasks`.
    pub(crate) const FRAME: Frame = Frame {
        bench: "test",
        crates: &["crates/t3dd_tasks"],
        timed: "bench/test/timed",
        program: "test-timed",
        profile: "release",
        pinned: &["profile.release.opt-level=3"],
        panic: Some("unwind"),
        run_marker: ".test-run",
        head: "T3DD_TEST_HEAD",
        reference: "T3DD_TEST_REFERENCE",
        mainline: "T3DD_TEST_MAINLINE",
        control: "T3DD_TEST_CONTROL",
        lots: "T3DD_TEST_LOTS",
        executions: "T3DD_TEST_EXECUTIONS",
        cite: "",
        raise: "N raised",
        steady: "N raised",
    };

    #[test]
    fn a_frame_names_its_crate_and_its_program() {
        assert_eq!(FRAME.crates_said(), "crate t3dd_tasks");
        let several = Frame {
            crates: &["crates/t3dd_gpu", "crates/t3dd_gpu_metal"],
            ..FRAME
        };
        assert_eq!(several.crates_said(), "crates t3dd_gpu, t3dd_gpu_metal");
        assert_eq!(
            several.crate_dirs(),
            "crates/t3dd_gpu, crates/t3dd_gpu_metal"
        );
        assert_eq!(FRAME.target_dir(), "../../../target");
        let copy = WorkCopy {
            build: Build::Head,
            root: PathBuf::from("/copy"),
        };
        assert_eq!(
            copy.program(&FRAME),
            PathBuf::from(format!(
                "/copy/target/release/test-timed{}",
                std::env::consts::EXE_SUFFIX
            ))
        );
        assert_eq!(copy.timed(&FRAME), PathBuf::from("/copy/bench/test/timed"));
    }

    /// The build line carries the profile, the lock, the build folder of the copy, the level for
    /// the host read and the pinned settings.
    #[test]
    fn the_build_line_carries_the_profile_and_the_level_for_the_host_read() {
        let m2 = aarch64_level("apple-m2", &["neon"]);
        let line = FRAME.replay_build(&m2);
        assert!(
            line.starts_with(
                "(cd bench/test/timed && cargo build --profile release --locked --target-dir \
                 ../../../target"
            ),
            "{line}"
        );
        assert!(line.contains(
            "'target.\"aarch64-apple-darwin\".rustflags=[\"-C\",\"target-cpu=apple-m2\"]'"
        ));
        assert!(
            line.ends_with("--config profile.release.opt-level=3)"),
            "{line}"
        );
    }

    /// A build is checked by the common check, then by the panic strategy the bench asks.
    #[test]
    fn a_build_not_as_asked_is_refused() {
        let m2 = aarch64_level("apple-m2", &["bf16", "i8mm", "neon"]);
        let names = ["neon", "bf16", "i8mm", "sse2", "avx2"];
        let on = ["neon", "bf16", "i8mm"];
        let described = |on: &[&str], debug, panic: &str| {
            let mut described = test_support::described("aarch64", &names, on, debug);
            described["panic"] = json!(panic);
            described
        };
        assert!(
            FRAME
                .built_as_asked(&described(&on, false, "unwind"), &m2)
                .is_ok()
        );
        assert!(
            FRAME
                .built_as_asked(&described(&["neon"], false, "unwind"), &m2)
                .is_err()
        );
        assert_eq!(
            FRAME.built_as_asked(&described(&on, true, "unwind"), &m2),
            Err("built with debug assertions".to_owned())
        );
        assert!(
            FRAME
                .built_as_asked(&described(&on, false, "abort"), &m2)
                .is_err()
        );
        let any_panic = Frame {
            panic: None,
            ..FRAME
        };
        assert!(
            any_panic
                .built_as_asked(&described(&on, false, "abort"), &m2)
                .is_ok()
        );
    }

    /// A list of crates that cannot be put back as one set is refused: empty, a folder twice,
    /// one inside another, two of the same name, a final '/'.
    #[test]
    fn crates_that_cannot_be_put_back_together_are_refused() {
        let with = |crates: &'static [&'static str]| Frame { crates, ..FRAME };
        assert_eq!(FRAME.crates_refused(), None);
        assert_eq!(
            with(&["crates/t3dd_gpu", "crates/t3dd_gpu_metal"]).crates_refused(),
            None
        );
        for refused in [
            &[][..],
            &["crates/a", "crates/a"][..],
            &["crates/a", "crates/a/b"][..],
            &["crates/a/b", "crates/a"][..],
            &["crates/a", "tools/a"][..],
            &["crates/a/"][..],
            &["/crates/a"][..],
            &["crates//a"][..],
            &["./crates/a"][..],
            &["crates/../a"][..],
        ] {
            let frame = with(refused);
            assert!(frame.crates_refused().is_some(), "{refused:?}");
            assert!(matches!(frame.check_crates(), Err(Stop::Failed(_))));
        }
    }

    #[test]
    fn the_builds_are_made_reference_first() {
        assert_eq!(Build::BOTH, &[Build::Reference, Build::Head]);
        assert_eq!(Build::Head.name(), "head");
    }

    /// A crate added after the reference is not put back from it: the copy keeps the bench's;
    /// the others are taken from the reference, in the order of the frame.
    #[test]
    fn a_crate_the_reference_lacks_keeps_the_benchs() {
        let dirs = [
            "crates/t3dd_gpu_words",
            "crates/t3dd_gpu",
            "crates/t3dd_metal_bridge",
        ];
        let older = "crates/t3dd_metal_bridge\ncrates/t3dd_gpu\n";
        assert_eq!(
            crates_held(&dirs, older),
            ["crates/t3dd_gpu", "crates/t3dd_metal_bridge"]
        );
        let newer = "crates/t3dd_gpu\ncrates/t3dd_gpu_words\ncrates/t3dd_metal_bridge\n";
        assert_eq!(crates_held(&dirs, newer), dirs);
        assert!(crates_held(&dirs, "").is_empty());
    }
}
