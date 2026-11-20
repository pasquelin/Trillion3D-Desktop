//! Measures how long the workspace takes to build.
//!
//! Four measures, each one command:
//!
//! - **cold**: a build that starts from an empty build directory;
//! - **incremental**: a build after one line changed in a leaf crate;
//! - **no-change**: a build when nothing changed;
//! - **fresh-tree**: the first build of a working tree just made, at a path of its own, after
//!   an untimed preparation its seed chooses: nothing, a build directory cloned from a tree
//!   already built, or a compiler wrapper whose cache a first build filled.
//!
//! A series (`series`) runs one measure alone on a quiet machine, and writes its result with
//! the conditions it ran in.
//!
//! Each runs a number of timed trials and reports their median, their extremes and every
//! trial, with what makes the measure replayable: the machine, the command and the commit.
//!
//! # What keeps the measure honest
//!
//! - **The working tree is never written.** A measure copies the workspace, as git sees
//!   it, into its own directory, and builds and modifies that copy. Whether a measure
//!   ends, fails or is interrupted, the working tree is as it was.
//! - **Each measure has its own build directory**, emptied when the measure starts:
//!   nothing built by another measure, by another run or by the developer is reused. The
//!   directory Cargo keeps its intermediate files in is pinned to the same place, so that
//!   a build directory configured elsewhere cannot make a cold build warm.
//! - **The timed command is the build a developer types**, pointed at the copy. It runs
//!   from the workspace root, so Cargo reads the configuration it reads for a build typed
//!   there. It is not asked for machine-readable messages, which cost time: what a trial
//!   rebuilt is read afterwards, from the files the build rewrote.
//! - **The clock runs around the command and nothing else**: copying, emptying
//!   directories, modifying the leaf crate and inspecting what was rebuilt all happen
//!   outside of it.
//! - **No build is hidden.** Every measure starts with one untimed build, announced,
//!   that lists the units Cargo compiles: the incremental and no-change measures need a
//!   workspace already built, and it puts the first cold trial in the conditions of the
//!   next ones. The incremental measure also builds once, untimed, the change that adds
//!   its probe function, so that every timed trial measures the same change: one line of
//!   one function body.
//! - **A trial measures what its measure says, or nothing is published.** A cold trial
//!   must compile every unit; a no-change trial, none; an incremental trial, the modified
//!   crate and, when allowed, what depends on it, and nothing else. What a trial compiled
//!   is told from the files Cargo reported for each unit, not from how Cargo arranges its
//!   build directory. A trial that did other work stops the measure, naming the units.

mod builder;
#[cfg(test)]
mod fixture;
mod fresh;
mod layout;
mod linker;
mod probe;
mod result;
pub mod series;

use std::collections::BTreeSet;
use std::env;
use std::ffi::OsStr;
use std::fmt;
use std::io::Write;
use std::num::{NonZeroU64, NonZeroUsize};
use std::path::{Path, PathBuf};

use self::builder::{Builder, Unit, Watch};
pub(crate) use self::builder::{COLOR_OPTION, silences_cargo};
pub use self::fresh::Seed;
pub(crate) use self::layout::{IGNORE_FILE, IGNORE_TEXT};
use self::layout::{Layout, Output};
use self::probe::{Modification, Probe};
use self::result::{Compiled, Outcome, ResultDocument, Trial, Trials};
use crate::cli::{BUILD_TIME_COMMAND, MODIFIED_CRATE_OPTION};
use crate::error::{Error, Result};
use crate::json::Value;
use crate::process;
use crate::provenance::{self, Provenance};
use crate::workspace::Workspace;

/// Number of timed builds of a measure, unless `--trials` says otherwise. The build-time
/// criterion of the project is defined on the median of five trials.
pub const DEFAULT_TRIALS: NonZeroUsize = match NonZeroUsize::new(5) {
    Some(trials) => trials,
    None => panic!("the default number of trials must be at least 1"),
};

/// Cargo profile of the measured build, unless `--profile` says otherwise. The build-time
/// criterion of the project is defined on the development profile.
pub const DEFAULT_PROFILE: &str = "dev";

/// Crate modified by the incremental measure, unless `--modified-crate` says otherwise:
/// the facade that sits on top of the runtime crates. The measure refuses to run if other
/// crates have come to depend on it.
pub const DEFAULT_MODIFIED_CRATE: &str = "t3dd_engine";

/// Where a measure works, under the target directory of the workspace, unless
/// `--build-dir` says otherwise.
pub const DEFAULT_BUILD_SUBDIRECTORY: &str = "xtask/build-time";

/// The color Cargo writes the timed builds in, unless `--cargo-color` says otherwise:
/// `never`, what a build without a terminal sees. The color of the environment (the CI sets
/// `CARGO_TERM_COLOR=always`) then never changes what is timed.
pub const DEFAULT_CARGO_COLOR: CargoColor = CargoColor::Never;

/// The longest time a timed build may take, in seconds, unless `--trial-timeout-seconds`
/// says otherwise: 0, none. A build stopped gives no figure, and the CI has the limits of its
/// own jobs.
pub const DEFAULT_TRIAL_TIMEOUT_SECONDS: u64 = 0;

/// What names a timed build: its log is `trial-<number>`, its messages say `trial
/// <number>`.
const TRIAL_STEP: &str = "trial";

/// Name of the log of the untimed build that adds the probe function.
const PROBE_STEP: &str = "probe";

/// One of the four measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    /// A build that starts from an empty build directory.
    Cold,
    /// A build after one line changed in a leaf crate.
    Incremental,
    /// A build when nothing changed.
    NoChange,
    /// The first build of a working tree just made, at a path of its own.
    FreshTree,
}

impl Measure {
    /// Every measure, in the order the help lists them.
    pub const ALL: [Self; 4] = [
        Self::Cold,
        Self::Incremental,
        Self::NoChange,
        Self::FreshTree,
    ];

    /// The name of the measure: on the command line, in the result and on disk.
    pub fn name(self) -> &'static str {
        match self {
            Self::Cold => "cold",
            Self::Incremental => "incremental",
            Self::NoChange => "no-change",
            Self::FreshTree => "fresh-tree",
        }
    }
}

/// The color Cargo writes a timed build in (`--color`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CargoColor {
    /// Never: what a build without a terminal sees.
    Never,
    /// Always.
    Always,
    /// As the terminal and the environment say.
    Auto,
}

impl CargoColor {
    /// Every color, in the order the help lists them.
    pub const ALL: [Self; 3] = [Self::Never, Self::Always, Self::Auto];

    /// The name of the color, as Cargo takes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Always => "always",
            Self::Auto => "auto",
        }
    }
}

/// What a measure is asked to do.
#[derive(Debug, PartialEq, Eq)]
pub struct Options {
    /// Which measure.
    pub measure: Measure,
    /// Number of timed builds.
    pub trials: NonZeroUsize,
    /// Cargo profile of the measured build.
    pub profile: String,
    /// Crate modified before each trial of the incremental measure.
    pub modified_crate: String,
    /// Accept a modified crate that other crates depend on.
    pub allow_dependents: bool,
    /// Where the measure works; `None` for the default, under the target directory.
    pub build_directory: Option<PathBuf>,
    /// Keep the directory of the measure when it ends, instead of deleting it.
    pub keep_build_directory: bool,
    /// Where the result is written; `None` to write it on `answer`.
    pub output: Option<PathBuf>,
    /// The color Cargo writes the timed builds in.
    pub cargo_color: CargoColor,
    /// The longest time a timed build may take; `None` for no limit.
    pub trial_timeout: Option<NonZeroU64>,
    /// What prepares each tree of the measure `fresh-tree`, untimed.
    pub seed: Seed,
    /// More arguments for the measured `cargo build`.
    pub cargo_arguments: Vec<String>,
}

/// Runs a measure of the workspace that contains `start`, and returns its result.
///
/// Relative paths of the options are relative to `start`. The result is written to the
/// output file, or to `answer` when there is none, or when the file cannot be written:
/// a measure is never lost after its last trial. One line per step of the protocol is
/// written to `progress`.
///
/// Everything that can refuse the measure is checked before anything is built, and
/// before the provenance is gathered.
pub fn run(
    options: &Options,
    start: &Path,
    answer: &mut dyn Write,
    progress: &mut dyn Write,
) -> Result<Value> {
    run_with(options, start, &process::cargo_program(), answer, progress)
}

/// What a measure will do, read from its options before anything is written: everything that
/// can refuse it from them alone is checked here ([`check`]); [`run_planned`] runs it.
pub struct Planned {
    workspace: Workspace,
    protocol: Protocol,
    layout: Layout,
    output: Option<Output>,
}

impl Planned {
    /// The workspace that holds `start`, what the measure does, where it works, the seed of
    /// `fresh-tree`, and where its result goes; relative paths are relative to `start`.
    fn read(options: &Options, start: &Path) -> Result<Self> {
        let workspace = Workspace::load(start)?;
        let protocol = Protocol::plan(&workspace, options)?;
        let layout = Layout::plan(&workspace, start, options)?;
        if let Protocol::FreshTree = protocol {
            options.seed.check(
                &options.cargo_arguments,
                &|name| env::var_os(name).is_some(),
                &layout.resolved_measure_directories(),
            )?;
        }
        let output = options
            .output
            .as_deref()
            .map(|path| layout.locate_output(start, path))
            .transpose()?;
        Ok(Self {
            workspace,
            protocol,
            layout,
            output,
        })
    }
}

/// Refuses, before anything is written or held, a measure its options do not allow: the
/// checks [`run`] makes first, for a caller that runs it later (a series, before it holds the
/// machine). Gives the measure planned, which [`run_planned`] runs: it is read once.
pub fn check(options: &Options, start: &Path) -> Result<Planned> {
    Planned::read(options, start)
}

/// [`run`], the measured builds run by the Cargo `cargo`.
pub fn run_with(
    options: &Options,
    start: &Path,
    cargo: &OsStr,
    answer: &mut dyn Write,
    progress: &mut dyn Write,
) -> Result<Value> {
    run_planned(
        Planned::read(options, start)?,
        options,
        cargo,
        answer,
        progress,
    )
}

/// Runs the measure `planned`, which [`check`] read from `options`: the measured builds run by
/// the Cargo `cargo`. The result goes where [`run`] says.
pub fn run_planned(
    planned: Planned,
    options: &Options,
    cargo: &OsStr,
    answer: &mut dyn Write,
    progress: &mut dyn Write,
) -> Result<Value> {
    let Planned {
        workspace,
        protocol,
        layout,
        output,
    } = planned;
    layout.prepare()?;
    // Held to the end of the run: another run on the same build directory is refused.
    let _lock = layout.lock()?;
    // Read before the measure writes anything: the result describes the tree as found.
    let provenance = Provenance::collect(layout.root())?;
    for warning in provenance.condition_warnings() {
        announce(progress, format_args!("warning: {warning}"))?;
    }
    if let Some(output) = &output {
        output.prepare()?;
    }
    layout.claim()?;

    let builder = Builder {
        layout: &layout,
        options,
        cargo,
    };
    let home = env::home_dir();
    let measured = measure(&builder, &workspace, &protocol, progress).and_then(|outcome| {
        let linker = linker::effective(
            outcome.named_linker.clone(),
            options,
            provenance.host(),
            provenance.system_linker(),
            &|name| env::var(name).ok(),
        );
        ResultDocument {
            builder: &builder,
            workspace: &workspace,
            provenance: &provenance,
            modification: protocol.modification(),
            outcome: &outcome,
            linker: &linker,
            home: home.as_deref(),
        }
        .to_json()
    });
    let result = match measured {
        Ok(result) => result,
        Err(error) => {
            abandon(&layout, options, progress);
            return Err(error);
        }
    };
    let published = publish(&result, output.as_ref(), answer, progress);
    if !options.keep_build_directory
        && let Err(error) = layout.release()
    {
        // The result is safe: a directory that cannot be deleted is said, and does not
        // make the measure fail.
        announce(
            progress,
            format_args!(
                "warning: cannot delete `{}`: {error}",
                layout.measure.display()
            ),
        )?;
    }
    published.map(|()| result)
}

/// Cleans up after a measure that failed: what it built and copied is deleted, its logs
/// stay, and the progress says where. Nothing here may hide the failure itself, so what
/// goes wrong here is only said.
fn abandon(layout: &Layout, options: &Options, progress: &mut dyn Write) {
    if !options.keep_build_directory
        && let Err(error) = layout.discard_builds()
    {
        let _ = announce(progress, format_args!("warning: {error}"));
    }
    let _ = announce(
        progress,
        format_args!(
            "the measure stopped; its logs are in `{}`",
            layout.logs.display()
        ),
    );
}

/// Writes the result to its file, or to `answer`. When the file cannot be written, the
/// result goes to `answer` all the same, and the error is returned.
fn publish(
    result: &Value,
    output: Option<&Output>,
    answer: &mut dyn Write,
    progress: &mut dyn Write,
) -> Result<()> {
    let text = result.to_pretty_string();
    let print = |answer: &mut dyn Write| {
        answer
            .write_all(text.as_bytes())
            .map_err(Error::io("write", "standard output"))
    };
    let Some(output) = output else {
        return print(answer);
    };
    match output.write(&text) {
        Ok(()) => announce(
            progress,
            format_args!("result written to {}", output.shown.display()),
        ),
        Err(error) => {
            // The error of the file is the one to report; the result is printed if it
            // can be.
            let _ = print(answer);
            Err(error)
        }
    }
}

/// Writes one line of progress.
fn announce(progress: &mut dyn Write, line: fmt::Arguments<'_>) -> Result<()> {
    writeln!(progress, "{BUILD_TIME_COMMAND}: {line}")
        .map_err(Error::io("write", "the progress stream"))
}

/// The error for a build that did work its measure does not allow.
fn unexpected(build: &str, detail: String) -> Error {
    Error::UnexpectedWork {
        build: build.to_owned(),
        detail,
    }
}

/// What a measure does, decided before anything is created. The incremental measure
/// carries the change it makes, which only it has.
#[derive(Debug)]
enum Protocol {
    /// Each trial empties the target directory, then times a build.
    Cold,
    /// Each trial times a build.
    NoChange,
    /// Each trial changes a crate, then times a build.
    Incremental(Modification),
    /// Each trial makes a working tree at a path of its own, prepares it as its seed says,
    /// then times its first build.
    FreshTree,
}

impl Protocol {
    fn plan(workspace: &Workspace, options: &Options) -> Result<Self> {
        Ok(match options.measure {
            Measure::Cold => Self::Cold,
            Measure::NoChange => Self::NoChange,
            Measure::Incremental => Self::Incremental(Modification::plan(workspace, options)?),
            // Its seed is checked once its directories are known (`Planned::read`).
            Measure::FreshTree => Self::FreshTree,
        })
    }

    fn modification(&self) -> Option<&Modification> {
        match self {
            Self::Incremental(modification) => Some(modification),
            Self::Cold | Self::NoChange | Self::FreshTree => None,
        }
    }
}

/// Copies the workspace, builds it once untimed to list its units, then runs the trials
/// of the measure.
fn measure(
    builder: &Builder<'_>,
    workspace: &Workspace,
    protocol: &Protocol,
    progress: &mut dyn Write,
) -> Result<Outcome> {
    let layout = builder.layout;
    let copied = layout.snapshot()?;
    announce(
        progress,
        format_args!("copied {copied} files to {}", layout.snapshot.display()),
    )?;
    announce(progress, format_args!("priming build (not timed)"))?;
    // Of the log, which holds every command of the compiler, only the linker is kept.
    let (units, named_linker) = builder
        .priming_build()
        .map(|(units, log)| (units, linker::named_linker(&log)))?;
    let owners = builder::members_of_units(&units, &layout.path(&layout.snapshot), workspace)?;
    let built: BTreeSet<usize> = owners.iter().flatten().copied().collect();
    // The thermal state, read outside the clock, before the trials and after them.
    let thermal_before = provenance::thermal_state();
    // The files of the units are watched only by the measures that tell from them what a
    // trial rebuilt: `fresh-tree` reads its logs, and its trees are elsewhere.
    let (trials, dependents_built) = match protocol {
        Protocol::Cold => (
            cold(builder, units.len(), &mut Watch::start(&units), progress)?,
            Vec::new(),
        ),
        Protocol::NoChange => (
            no_change(builder, &mut Watch::start(&units), progress)?,
            Vec::new(),
        ),
        Protocol::FreshTree => (fresh::trials(builder, &units, progress)?, Vec::new()),
        Protocol::Incremental(modification) => {
            // A dependent the build does not cover is never rebuilt: it is not published.
            let dependents_built = modification
                .dependents
                .iter()
                .copied()
                .filter(|dependent| built.contains(dependent))
                .collect();
            let mut watch = Watch::start(&units);
            let trials = incremental(builder, modification, &units, &owners, &mut watch, progress)?;
            (trials, dependents_built)
        }
    };
    let thermal_after = provenance::thermal_state();
    Ok(Outcome {
        trials,
        thermal_state: [thermal_before, thermal_after],
        units: units.len(),
        members_built: built.len(),
        dependents_built,
        named_linker,
    })
}

/// Runs the timed trials of a measure. Before each trial, `prepare` sets the copy up,
/// untimed; after it, `check` refuses a trial that compiled what its measure does not
/// allow, and says what the result records of what it compiled. Only a trial that passes
/// its check is announced with its figure.
fn run_trials<'w>(
    builder: &Builder<'_>,
    watch: &mut Watch<'w>,
    progress: &mut dyn Write,
    mut prepare: impl FnMut(usize, &mut Watch<'w>) -> Result<()>,
    check: impl Fn(&str, &Watch<'w>, &BTreeSet<usize>) -> Result<Compiled>,
) -> Result<Trials> {
    let count = builder.options.trials;
    Trials::run(count, |index| {
        prepare(index, &mut *watch)?;
        let duration = builder.timed_build(index, &builder.layout.main_tree())?;
        let rebuilt = watch.rebuilt_since_last_look();
        let compiled = check(&format!("{TRIAL_STEP} {index}"), &*watch, &rebuilt)?;
        announce_trial(progress, index, count, duration)?;
        Ok(Trial { duration, compiled })
    })
}

/// Says the figure of the trial `index` of `count`, once it passed its check.
fn announce_trial(
    progress: &mut dyn Write,
    index: usize,
    count: NonZeroUsize,
    duration: std::time::Duration,
) -> Result<()> {
    let (seconds, milliseconds) = (duration.as_secs(), duration.subsec_millis());
    announce(
        progress,
        format_args!("{TRIAL_STEP} {index}/{count}: {seconds}.{milliseconds:03} s"),
    )
}

/// The cold measure: each trial empties the target directory, then times a build that
/// must compile every unit the priming build listed.
///
/// The priming build also puts the first trial in the conditions of the next ones: the
/// dependencies are downloaded, and the system has read the sources once.
fn cold(
    builder: &Builder<'_>,
    units: usize,
    watch: &mut Watch<'_>,
    progress: &mut dyn Write,
) -> Result<Trials> {
    run_trials(
        builder,
        watch,
        progress,
        |_, watch| {
            builder.empty_target()?;
            // A look at the files once the target is emptied, outside the clock: a file
            // that survives it unchanged is not taken for one the trial compiled.
            watch.rebuilt_since_last_look();
            Ok(())
        },
        |build, watch, rebuilt| check_cold(build, units, rebuilt, |missing| watch.labels(missing)),
    )
}

/// Checks a cold trial that compiled the units `rebuilt` of a build of `units` units:
/// it must have compiled every one. `labels` names the units it did not compile.
fn check_cold(
    build: &str,
    units: usize,
    rebuilt: &BTreeSet<usize>,
    labels: impl Fn(&BTreeSet<usize>) -> Vec<String>,
) -> Result<Compiled> {
    let missing: BTreeSet<usize> = (0..units).filter(|unit| !rebuilt.contains(unit)).collect();
    if missing.is_empty() {
        return Ok(Compiled::Every);
    }
    Err(unexpected(
        build,
        format!(
            "a cold build compiles every unit, and it compiled {} of {units}: {} were not \
             compiled",
            units - missing.len(),
            labels(&missing).join(", ")
        ),
    ))
}

/// The no-change measure: each trial times a build, which must compile nothing.
fn no_change(
    builder: &Builder<'_>,
    watch: &mut Watch<'_>,
    progress: &mut dyn Write,
) -> Result<Trials> {
    run_trials(
        builder,
        watch,
        progress,
        |_, _| Ok(()),
        |build, watch, rebuilt| {
            if rebuilt.is_empty() {
                return Ok(Compiled::Named(Vec::new()));
            }
            Err(unexpected(
                build,
                format!(
                    "nothing changed, yet it compiled {}",
                    watch.labels(rebuilt).join(", ")
                ),
            ))
        },
    )
}

/// The incremental measure: one untimed build that adds the probe function, then each
/// trial changes the body of the probe and times a build.
///
/// Every build that follows a change must compile the modified crate, and nothing but it
/// and, when allowed, the members that depend on it: a build that does otherwise times
/// something else, and the measure stops.
fn incremental(
    builder: &Builder<'_>,
    modification: &Modification,
    units: &[Unit],
    owners: &[Option<usize>],
    watch: &mut Watch<'_>,
    progress: &mut dyn Write,
) -> Result<Trials> {
    // `owners` has one entry per unit, in the same order.
    let modified: BTreeSet<usize> = owners
        .iter()
        .zip(units)
        .enumerate()
        .filter(|(_, (owner, unit))| **owner == Some(modification.member) && !unit.build_script)
        .map(|(index, _)| index)
        .collect();
    let allowed: BTreeSet<usize> = owners
        .iter()
        .enumerate()
        .filter(|(_, owner)| {
            owner.is_some_and(|member| {
                member == modification.member
                    || modification.dependents.binary_search(&member).is_ok()
            })
        })
        .map(|(index, _)| index)
        .collect();
    if modified.is_empty() {
        return Err(unexpected(
            "priming build",
            format!(
                "it did not build `{}`. The measured command is `{}`: make it build that \
                 crate, or name another one with {MODIFIED_CRATE_OPTION}",
                modification.crate_name,
                builder.command_line(None)?
            ),
        ));
    }
    let check = |build: &str, watch: &Watch<'_>, rebuilt: &BTreeSet<usize>| {
        if rebuilt.is_disjoint(&modified) {
            return Err(unexpected(
                build,
                format!(
                    "`{}` was modified and the build did not compile it",
                    modification.crate_name
                ),
            ));
        }
        if !rebuilt.is_subset(&allowed) {
            let others: BTreeSet<usize> = rebuilt.difference(&allowed).copied().collect();
            return Err(unexpected(
                build,
                format!(
                    "`{}` was modified, and the build also compiled {}, which do not depend \
                     on it",
                    modification.crate_name,
                    watch.labels(&others).join(", ")
                ),
            ));
        }
        Ok(())
    };

    let probe = Probe::open(builder.layout, modification)?;
    announce(
        progress,
        format_args!("build that adds the probe function (not timed)"),
    )?;
    probe.set(0)?;
    builder.build(PROBE_STEP)?;
    let rebuilt = watch.rebuilt_since_last_look();
    check("build that adds the probe function", watch, &rebuilt)?;

    run_trials(
        builder,
        watch,
        progress,
        |index, _| probe.set(index),
        |build, watch, rebuilt| {
            check(build, watch, rebuilt)?;
            Ok(Compiled::Named(watch.labels(rebuilt)))
        },
    )
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::path::MAIN_SEPARATOR_STR;

    use super::fixture::{LEAF_SOURCE, described, fixture, options};
    use super::*;
    use crate::error::FailureOutput;
    use crate::json;
    use crate::process;
    use crate::provenance;
    use crate::test_support::{self, TemporaryDirectory};

    /// A path of the fixture, spelled the way the platform spells it.
    fn native(path: &str) -> String {
        path.replace('/', MAIN_SEPARATOR_STR)
    }

    /// Runs a measure; what it prints as its answer comes back beside its result.
    fn measure_printing(
        directory: &TemporaryDirectory,
        options: &Options,
    ) -> (Result<Value>, String) {
        let (mut answer, mut progress) = (Vec::new(), Vec::new());
        let result = run(options, directory.path(), &mut answer, &mut progress);
        // A result never shows the home directory of whoever ran it: hiding it again
        // changes nothing.
        if let Ok(result) = &result {
            let text = result.to_pretty_string();
            let home = env::home_dir();
            assert_eq!(provenance::without_home(&text, home.as_deref()), text);
        }
        (result, String::from_utf8_lossy(&answer).into_owned())
    }

    fn measure(directory: &TemporaryDirectory, options: &Options) -> Result<Value> {
        measure_printing(directory, options).0
    }

    fn text<'a>(value: &'a Value, key: &str) -> &'a str {
        value.get(key).and_then(Value::as_str).unwrap_or_default()
    }

    fn workspace_count<'a>(result: &'a Value, key: &str) -> Option<&'a Value> {
        result.get("workspace")?.get(key)
    }

    /// A path of `tree_changes`, as a result writes it.
    fn tree_change(path: &str, fingerprint: Option<&str>) -> Value {
        Value::object([
            ("path", Value::string(path)),
            ("fingerprint", Value::optional_string(fingerprint)),
        ])
    }

    fn parameter<'a>(result: &'a Value, key: &str) -> Option<&'a Value> {
        result.get("parameters")?.get(key)
    }

    /// A member of each trial.
    fn of_trials<'a>(result: &'a Value, key: &str) -> Vec<Option<&'a Value>> {
        result
            .get("trials")
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .map(|trial| trial.get(key))
            .collect()
    }

    /// What each trial rebuilt; `None` for a trial that does not say.
    fn rebuilt(result: &Value) -> Vec<Option<Vec<&str>>> {
        of_trials(result, "rebuilt_units")
            .into_iter()
            .map(|units| {
                Some(
                    units?
                        .as_array()?
                        .iter()
                        .filter_map(Value::as_str)
                        .collect(),
                )
            })
            .collect()
    }

    /// Microseconds of a number of seconds written with six decimals.
    fn microseconds(value: Option<&Value>) -> Option<u64> {
        let Some(Value::Number(text)) = value else {
            return None;
        };
        let (seconds, fraction) = text.split_once('.')?;
        Some(seconds.parse::<u64>().ok()? * 1_000_000 + fraction.parse::<u64>().ok()?)
    }

    fn two_trials(measure: Measure) -> Options {
        let mut options = options(measure);
        options.trials = NonZeroUsize::MIN.saturating_add(1);
        options
    }

    /// Makes the build script of `base` run at every build, which compiles `base` again:
    /// work that no measure allows.
    fn rebuild_base_at_every_build(directory: &TemporaryDirectory) -> Result<()> {
        directory.write(
            "crates/base/build.rs",
            "fn main() {\n    println!(\"cargo::rerun-if-changed=never-there\");\n}\n",
        )?;
        test_support::commit(directory)
    }

    #[test]
    fn cold_measure_compiles_every_unit_at_each_trial() -> Result<()> {
        let directory = fixture("cold")?;
        let mut options = two_trials(Measure::Cold);
        options.keep_build_directory = true;
        // The log read below is plain text wherever the test runs: the measure gives the
        // timed builds its color (`never` by default), which wins over the one the
        // environment may ask for.
        let result = measure(&directory, &options)?;

        assert_eq!(text(&result, "format"), "t3dd.build-time.v2");
        assert_eq!(
            parameter(&result, "cargo_color"),
            Some(&Value::string("never"))
        );
        assert_eq!(
            parameter(&result, "trial_timeout_seconds"),
            Some(&Value::count(0))
        );
        // The linker: none of the fixture's configuration names one, the system's.
        let toolchain = result.get("toolchain");
        assert_eq!(
            toolchain.and_then(|toolchain| toolchain.get("linker_source")),
            Some(&Value::string("system"))
        );
        assert_eq!(
            toolchain.and_then(|toolchain| toolchain.get("linker_program")),
            Some(&Value::Null)
        );
        assert_eq!(text(&result, "measure"), "cold");
        assert_eq!(
            text(&result, "commit"),
            test_support::git(&directory, &["rev-parse", "HEAD"])?.trim()
        );
        assert_eq!(result.get("tree_changes"), Some(&Value::Array(Vec::new())));
        // The settings that hold are written for a machine to read.
        assert_eq!(
            parameter(&result, "keep_build_directory"),
            Some(&Value::Bool(true))
        );
        // The thermal state is read before and after the trials: lines as printed, or
        // `null` where it is not read.
        let thermal = result.get("thermal_state");
        for moment in ["before_trials", "after_trials"] {
            let read = thermal.and_then(|thermal| thermal.get(moment));
            assert!(
                matches!(read, Some(Value::Null | Value::Array(_))),
                "{moment}: {read:?}"
            );
            if cfg!(not(target_os = "macos")) {
                assert_eq!(read, Some(&Value::Null), "{moment}");
            }
        }
        // A cold trial compiles everything: it says how many units, not which.
        assert_eq!(rebuilt(&result), [None, None]);
        assert_eq!(
            of_trials(&result, "compiled_units"),
            [Some(&Value::count(3)), Some(&Value::count(3))]
        );
        assert_eq!(workspace_count(&result, "units"), Some(&Value::count(3)));
        for statistic in ["median", "min", "max"] {
            let seconds = result.get("seconds");
            assert!(
                seconds.and_then(|seconds| seconds.get(statistic)).is_some(),
                "no `{statistic}`"
            );
        }

        // The second trial started from nothing too: it compiled the three crates again.
        let log = directory.read("target/xtask/build-time/cold/logs/trial-2.log")?;
        for name in ["base", "leaf", "app"] {
            assert!(log.contains(&format!("Compiling {name} ")), "{name}: {log}");
        }
        assert!(provenance::tree_changes(directory.path())?.is_empty());
        Ok(())
    }

    #[test]
    fn no_change_measure_rebuilds_nothing_and_writes_its_result() -> Result<()> {
        let directory = fixture("no-change")?;
        let mut options = two_trials(Measure::NoChange);
        options.output = Some(PathBuf::from("results/no-change.json"));
        let (result, printed) = measure_printing(&directory, &options);
        let result = result?;
        // A result written to a file is not printed too.
        assert_eq!(printed, "");

        assert_eq!(rebuilt(&result), [Some(Vec::new()), Some(Vec::new())]);
        // Four members, of which the build covers the three default ones.
        for (count, expected) in [("members_total", 4), ("members_built", 3), ("units", 3)] {
            assert_eq!(
                workspace_count(&result, count),
                Some(&Value::count(expected)),
                "{count}"
            );
        }

        // The two commands of the result: the one that replays the measure, without the
        // output file, and the one that was timed.
        assert_eq!(
            text(&result, "command"),
            format!(
                "cargo xtask build-time no-change --trials=2 --profile=dev --cargo-color=never \
                 --trial-timeout-seconds=0 {}",
                bench_runner::quote(&format!(
                    "--build-dir={}",
                    native("target/xtask/build-time")
                )),
            )
        );
        let manifest = native("target/xtask/build-time/no-change/workspace/Cargo.toml");
        let target = native("target/xtask/build-time/no-change/target");
        assert_eq!(
            text(&result, "measured_command"),
            format!(
                "cargo build --profile dev --manifest-path {} --target-dir {} --config {} --color \
                 never",
                bench_runner::quote(&manifest),
                bench_runner::quote(&target),
                bench_runner::quote(&format!("build.build-dir={}", json::quote(&target)))
            )
        );

        // The median written is the median of the trials written: the mean of the two.
        // Each figure is written to the microsecond, rounded down, so the mean of the two
        // written trials may lie one microsecond below the written median.
        let trials: Vec<u64> = of_trials(&result, "seconds")
            .into_iter()
            .filter_map(microseconds)
            .collect();
        let [first, second] = trials[..] else {
            panic!("expected two trials, got {trials:?}");
        };
        let median = result
            .get("seconds")
            .and_then(|seconds| seconds.get("median"));
        let mean = (first + second) / 2;
        assert!(
            microseconds(median).is_some_and(|median| median == mean || median == mean + 1),
            "median {median:?}, trials {trials:?}"
        );

        // The result is in the file, and the directory of the measure is gone.
        assert_eq!(
            directory.read("results/no-change.json")?,
            result.to_pretty_string()
        );
        let measure_directory = directory.path().join("target/xtask/build-time/no-change");
        assert!(!measure_directory.exists());
        assert_eq!(provenance::tree_changes(directory.path())?, ["results/"]);

        // The next measure says which path differs from the commit.
        options.output = None;
        let (result, printed) = measure_printing(&directory, &options);
        let result = result?;
        assert_eq!(
            result.get("tree_changes"),
            Some(&Value::Array(vec![tree_change("results/", None)]))
        );
        assert_eq!(printed, result.to_pretty_string());
        Ok(())
    }

    #[test]
    fn incremental_measure_rebuilds_the_leaf_crate_and_leaves_the_tree_alone() -> Result<()> {
        let directory = fixture("incremental")?;
        let mut options = two_trials(Measure::Incremental);
        options.keep_build_directory = true;
        let result = measure(&directory, &options)?;

        assert_eq!(rebuilt(&result), [Some(vec!["leaf"]), Some(vec!["leaf"])]);
        assert_eq!(
            parameter(&result, "modified_crate"),
            Some(&Value::string("leaf"))
        );
        assert_eq!(
            parameter(&result, "modified_file"),
            Some(&Value::string(native("crates/leaf/src/lib.rs")))
        );
        assert_eq!(
            parameter(&result, "modified_crate_dependents"),
            Some(&Value::Array(Vec::new()))
        );
        assert_eq!(
            text(&result, "command"),
            format!(
                "cargo xtask build-time incremental --trials=2 --profile=dev \
                 --modified-crate=leaf --cargo-color=never --trial-timeout-seconds=0 {} \
                 --keep-build-dir",
                bench_runner::quote(&format!(
                    "--build-dir={}",
                    native("target/xtask/build-time")
                ))
            )
        );

        // The copy holds the probe function, with the value of the last trial; the
        // working tree was never written.
        let copy = "target/xtask/build-time/incremental/workspace/crates/leaf/src/lib.rs";
        let copy = directory.read(copy)?;
        assert!(copy.starts_with(LEAF_SOURCE), "{copy}");
        assert!(copy.ends_with("() -> usize {\n    2\n}\n"), "{copy}");
        assert_eq!(directory.read("crates/leaf/src/lib.rs")?, LEAF_SOURCE);
        assert!(provenance::tree_changes(directory.path())?.is_empty());
        Ok(())
    }

    #[test]
    fn incremental_measure_of_a_crate_with_dependents_rebuilds_them_too() -> Result<()> {
        let directory = fixture("incremental-dependents")?;
        let mut options = options(Measure::Incremental);
        options.modified_crate = "base".to_owned();
        assert!(matches!(
            measure(&directory, &options),
            Err(Error::NotALeaf { .. })
        ));
        // The refusal comes before anything is created.
        assert!(!directory.path().join("target").exists());

        options.allow_dependents = true;
        let result = measure(&directory, &options)?;
        assert_eq!(rebuilt(&result), [Some(vec!["app (bin)", "base", "leaf"])]);
        assert_eq!(
            parameter(&result, "allow_dependents"),
            Some(&Value::Bool(true))
        );
        assert!(text(&result, "command").contains("--modified-crate=base --allow-dependents"));
        Ok(())
    }

    #[test]
    fn counts_as_dependents_only_the_members_the_build_compiles() -> Result<()> {
        let directory = fixture("dependents-built")?;
        // `tool`, which a plain build leaves out, depends on `leaf`, and uses it: since
        // Cargo 1.100, a dependency left unused is a warning, refused where warnings are.
        directory.write(
            "tool/Cargo.toml",
            &test_support::package_manifest(
                "tool",
                "[dependencies]\nleaf = { path = \"../crates/leaf\" }\n",
            ),
        )?;
        directory.write(
            "tool/src/lib.rs",
            "//! Tool.\n\n/// Three.\npub fn three() -> u32 {\n    leaf::two() + 1\n}\n",
        )?;
        test_support::commit(&directory)?;

        // A plain build does not compile `tool`: `leaf` is still a leaf.
        let result = measure(&directory, &options(Measure::Incremental))?;
        assert_eq!(rebuilt(&result), [Some(vec!["leaf"])]);

        // A build of the whole workspace compiles it: it is a dependent, rebuilt.
        let mut options = options(Measure::Incremental);
        options.cargo_arguments = vec!["--workspace".to_owned()];
        assert!(matches!(
            measure(&directory, &options),
            Err(Error::NotALeaf { .. })
        ));
        options.allow_dependents = true;
        let result = measure(&directory, &options)?;
        assert_eq!(rebuilt(&result), [Some(vec!["leaf", "tool"])]);
        assert_eq!(
            parameter(&result, "modified_crate_dependents"),
            Some(&Value::strings(["tool"]))
        );

        // A build that leaves `tool` out does not publish it as a dependent.
        options.cargo_arguments = vec!["--package".to_owned(), "leaf".to_owned()];
        let result = measure(&directory, &options)?;
        assert_eq!(
            parameter(&result, "modified_crate_dependents"),
            Some(&Value::Array(Vec::new()))
        );
        Ok(())
    }

    #[test]
    fn a_result_hides_the_home_directory_in_every_path() -> Result<()> {
        let directory = fixture("home")?;
        let home = TemporaryDirectory::create("home-of-ann")?;
        let home_text = home.path().to_string_lossy().into_owned();
        let workspace = Workspace::load(directory.path())?;
        let mut options = options(Measure::Cold);
        options.build_directory = Some(home.path().join("b"));
        let configuration = home.path().join("x.toml").to_string_lossy().into_owned();
        options.cargo_arguments = vec!["--config".to_owned(), configuration];
        let layout = Layout::locate(&workspace, directory.path(), &options)?;
        let cargo = process::cargo_program();
        let builder = Builder {
            layout: &layout,
            options: &options,
            cargo: &cargo,
        };
        let outcome = Outcome {
            thermal_state: [None, None],
            trials: Trials::run(NonZeroUsize::MIN, |_| {
                Ok(Trial {
                    duration: std::time::Duration::ZERO,
                    compiled: Compiled::Every,
                })
            })?,
            units: 1,
            members_built: 1,
            dependents_built: Vec::new(),
            named_linker: None,
        };
        // A linker of the home directory, which names it in its version too.
        let linker_program = home.path().join("bin/ld").to_string_lossy().into_owned();
        let linker = provenance::Linker {
            version: Some(format!("{linker_program} 1.0")),
            program: Some(linker_program),
            source: "RUSTFLAGS".to_owned(),
        };
        let result = ResultDocument {
            builder: &builder,
            workspace: &workspace,
            provenance: &Provenance::collect(layout.root())?,
            modification: None,
            outcome: &outcome,
            linker: &linker,
            home: Some(home.path()),
        }
        .to_json()?;
        let shown = |value: Option<&Value>| value.map(Value::to_pretty_string);
        for part in [
            shown(result.get("parameters")),
            shown(result.get("command")),
            shown(result.get("measured_command")),
            shown(result.get("toolchain")),
        ] {
            let part = part.unwrap_or_default();
            assert!(!part.is_empty());
            assert!(!part.contains(&home_text), "{part}");
        }
        // Pasted as it is, the replay command keeps the labelled directory one word.
        let words = process::shell_words(text(&result, "command"));
        assert!(
            words.contains(&format!(
                "--build-dir={}{}b",
                provenance::HOME_LABEL,
                std::path::MAIN_SEPARATOR
            )),
            "{words:?}"
        );
        Ok(())
    }

    #[test]
    fn a_unit_that_survives_the_emptying_is_not_counted_as_compiled() -> Result<()> {
        let directory = TemporaryDirectory::create("cold-survivor")?;
        directory.write("target/compiled.rlib", "one")?;
        directory.write("elsewhere/survivor.rlib", "one")?;
        let units = [
            builder::unit_of_file(directory.path().join("target/compiled.rlib")),
            builder::unit_of_file(directory.path().join("elsewhere/survivor.rlib")),
        ];
        let mut watch = Watch::start(&units);
        // The target is emptied: one file goes, the other survives, unchanged.
        let target = directory.path().join("target");
        layout::remove_if_present(&target)?;
        watch.rebuilt_since_last_look();
        // The build writes the first file again, and leaves the survivor alone.
        directory.write("target/compiled.rlib", "one, again")?;
        let rebuilt = watch.rebuilt_since_last_look();
        assert_eq!(rebuilt, [0].into());
        assert!(matches!(
            check_cold("trial 1", units.len(), &rebuilt, |missing| watch
                .labels(missing)),
            Err(Error::UnexpectedWork { .. })
        ));
        Ok(())
    }

    #[test]
    fn a_cold_trial_must_compile_every_unit() -> Result<()> {
        let labels = |units: &BTreeSet<usize>| units.iter().map(usize::to_string).collect();
        let every: BTreeSet<usize> = (0..3).collect();
        assert!(matches!(
            check_cold("trial 1", 3, &every, labels),
            Ok(Compiled::Every)
        ));
        let some: BTreeSet<usize> = [0, 2].into();
        match check_cold("trial 2", 3, &some, labels) {
            Err(Error::UnexpectedWork { build, detail }) => {
                assert_eq!(build, "trial 2");
                assert!(detail.contains("compiled 2 of 3: 1 were not"), "{detail}");
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
        assert!(check_cold("trial 3", 3, &BTreeSet::new(), labels).is_err());
        Ok(())
    }

    #[test]
    fn refuses_a_crate_the_measured_build_leaves_out_before_building() -> Result<()> {
        let directory = fixture("not-default")?;
        let mut options = options(Measure::Incremental);
        options.modified_crate = "tool".to_owned();
        assert!(matches!(
            measure(&directory, &options),
            Err(Error::NotADefaultMember { .. })
        ));
        assert!(!directory.path().join("target").exists());
        Ok(())
    }

    #[test]
    fn refuses_an_output_it_could_not_keep_before_building() -> Result<()> {
        let directory = fixture("output-refused")?;
        directory.write("results/kept.txt", "")?;
        let measure_directory = directory.path().join("target/xtask/build-time/cold");
        for output in ["results", "target/xtask/build-time/cold.json"] {
            let mut options = options(Measure::Cold);
            options.output = Some(PathBuf::from(output));
            assert!(
                matches!(measure(&directory, &options), Err(Error::Usage(_))),
                "{output}"
            );
            assert!(!measure_directory.exists(), "{output}: a measure started");
        }
        Ok(())
    }

    #[test]
    fn a_build_that_fails_stops_the_measure_and_leaves_the_tree_alone() -> Result<()> {
        let directory = fixture("failure")?;
        let broken = "//! Leaf.\n\n/// Broken.\npub fn broken() -> u32 {\n    not_defined\n}\n";
        directory.write("crates/leaf/src/lib.rs", broken)?;
        let status = provenance::tree_changes(directory.path())?;

        for kind in Measure::ALL {
            match measure(&directory, &options(kind)) {
                Err(Error::CommandFailed {
                    code,
                    output: FailureOutput::Log { path, last_lines },
                    ..
                }) => {
                    assert_ne!(code, Some(0));
                    assert!(last_lines.contains("not_defined"), "{last_lines}");
                    // The whole log stays there to be read.
                    assert!(path.is_file(), "{}", path.display());
                }
                other => panic!("expected a failed build, got {other:?}"),
            }
            // The copy and what was built are gone; the logs and the marker stay.
            let measure_directory = directory
                .path()
                .join("target/xtask/build-time")
                .join(kind.name());
            assert!(measure_directory.join("logs").is_dir());
            assert!(!measure_directory.join("workspace").exists());
            assert!(!measure_directory.join("target").exists());
        }
        assert_eq!(directory.read("crates/leaf/src/lib.rs")?, broken);
        assert_eq!(provenance::tree_changes(directory.path())?, status);

        // Once the crate is repaired, the measure takes its directory over and runs.
        directory.write("crates/leaf/src/lib.rs", LEAF_SOURCE)?;
        let result = measure(&directory, &options(Measure::NoChange))?;
        assert_eq!(rebuilt(&result), [Some(Vec::new())]);
        Ok(())
    }

    #[test]
    fn a_trial_that_does_unexpected_work_stops_the_measure() -> Result<()> {
        let directory = fixture("unexpected")?;
        rebuild_base_at_every_build(&directory)?;
        for kind in [Measure::NoChange, Measure::Incremental] {
            match measure(&directory, &options(kind)) {
                Err(Error::UnexpectedWork { detail, .. }) => {
                    assert!(detail.contains("base"), "{}: {detail}", kind.name());
                }
                other => panic!("{}: expected unexpected work, got {other:?}", kind.name()),
            }
        }
        Ok(())
    }

    #[test]
    fn a_measure_says_which_paths_differ_from_the_commit() -> Result<()> {
        let directory = fixture("dirty")?;
        let changed = format!("{LEAF_SOURCE}// Not committed.\n");
        directory.write("crates/leaf/src/lib.rs", &changed)?;
        let mut options = options(Measure::NoChange);
        options.keep_build_directory = true;
        let result = measure(&directory, &options)?;
        let changed_path = "crates/leaf/src/lib.rs";
        let fingerprint = provenance::fingerprint(changed.as_bytes());
        assert_eq!(
            result.get("tree_changes"),
            Some(&Value::Array(vec![tree_change(
                changed_path,
                Some(&fingerprint)
            )]))
        );
        // What is measured is the tree as it is, not the commit.
        let copy = "target/xtask/build-time/no-change/workspace/crates/leaf/src/lib.rs";
        assert_eq!(directory.read(copy)?, changed);

        // Changed another way, the same file has another fingerprint.
        let again = format!("{changed}// Again.\n");
        directory.write(changed_path, &again)?;
        let other = measure(&directory, &options)?;
        let fingerprint = provenance::fingerprint(again.as_bytes());
        assert_eq!(
            other.get("tree_changes"),
            Some(&Value::Array(vec![tree_change(
                changed_path,
                Some(&fingerprint)
            )]))
        );

        test_support::commit(&directory)?;
        let result = measure(&directory, &options)?;
        assert_eq!(result.get("tree_changes"), Some(&Value::Array(Vec::new())));
        Ok(())
    }

    #[test]
    fn more_arguments_reach_the_measured_build() -> Result<()> {
        let directory = fixture("arguments")?;
        let only_leaf = vec!["--package".to_owned(), "leaf".to_owned()];
        let mut options = options(Measure::NoChange);
        options.cargo_arguments.clone_from(&only_leaf);
        let result = measure(&directory, &options)?;
        // Only `leaf` and what it depends on are built: `app` is not a unit of the build.
        assert_eq!(workspace_count(&result, "units"), Some(&Value::count(2)));
        assert_eq!(
            workspace_count(&result, "members_built"),
            Some(&Value::count(2))
        );
        assert!(text(&result, "measured_command").ends_with(" --package leaf"));
        assert!(text(&result, "command").ends_with(" -- --package leaf"));

        // An incremental measure whose build leaves the modified crate out is refused.
        options.measure = Measure::Incremental;
        options.modified_crate = "app".to_owned();
        assert!(matches!(
            measure(&directory, &options),
            Err(Error::UnexpectedWork { .. })
        ));
        Ok(())
    }

    #[test]
    fn a_result_that_cannot_be_written_is_printed() -> Result<()> {
        let directory = TemporaryDirectory::create("publish")?;
        let result = Value::object([("measure", Value::string("cold"))]);
        let workspace = described(&directory)?;
        let layout = Layout::locate(&workspace, directory.path(), &options(Measure::Cold))?;
        let output = layout.locate_output(directory.path(), Path::new("gone/result.json"))?;
        // The directory of the file was never prepared: the write fails.
        let (mut answer, mut progress) = (Vec::new(), Vec::new());
        assert!(matches!(
            publish(&result, Some(&output), &mut answer, &mut progress),
            Err(Error::Io { .. })
        ));
        assert_eq!(String::from_utf8_lossy(&answer), result.to_pretty_string());
        assert!(!directory.path().join("gone").exists());
        Ok(())
    }

    /// The packages each trial compiled, as a result of `fresh-tree` writes them.
    fn compiled_packages(result: &Value) -> Vec<Option<Vec<&str>>> {
        of_trials(result, "compiled_packages")
            .into_iter()
            .map(|packages| {
                Some(
                    packages?
                        .as_array()?
                        .iter()
                        .filter_map(Value::as_str)
                        .collect(),
                )
            })
            .collect()
    }

    #[test]
    fn fresh_tree_measure_builds_a_new_tree_at_each_trial() -> Result<()> {
        let directory = fixture("fresh-tree")?;
        let options = two_trials(Measure::FreshTree);
        let result = measure(&directory, &options)?;
        assert_eq!(text(&result, "measure"), "fresh-tree");
        assert_eq!(parameter(&result, "seed"), Some(&Value::string("none")));
        // With no seed, each trial compiles every package of the build.
        assert_eq!(
            compiled_packages(&result),
            [
                Some(vec!["app", "base", "leaf"]),
                Some(vec!["app", "base", "leaf"])
            ]
        );
        assert!(text(&result, "command").contains("--seed=none"));
        // The command timed names the tree of the first trial; the result says where the
        // others are.
        let measured = text(&result, "measured_command");
        assert!(
            measured.contains(&native("fresh-tree/fresh/1/workspace/Cargo.toml")),
            "{measured}"
        );
        let trees = result.get("measured_command_tree");
        let tree = |key: &str| trees.map(|trees| text(trees, key)).unwrap_or_default();
        assert_eq!(
            tree("workspace"),
            native("target/xtask/build-time/fresh-tree/fresh/<n>/workspace")
        );
        assert_eq!(
            tree("target"),
            native("target/xtask/build-time/fresh-tree/fresh/<n>/target")
        );
        // The trees of the trials are gone with the directory of the measure.
        assert!(
            !directory
                .path()
                .join("target/xtask/build-time/fresh-tree")
                .exists()
        );

        // A tree seeded with the build directory of a tree already built.
        let mut cold = options_with_kept(Measure::Cold);
        cold.trials = NonZeroUsize::MIN;
        measure(&directory, &cold)?;
        let built = directory.path().join("target/xtask/build-time/cold/target");
        let mut seeded = two_trials(Measure::FreshTree);
        seeded.seed = Seed::Clone(built.clone());
        seeded.keep_build_directory = true;
        let result = measure(&directory, &seeded)?;
        let written = format!("clone:{}", built.display());
        assert_eq!(parameter(&result, "seed"), Some(&Value::string(written)));
        // Each trial had its own path, kept here.
        for trial in ["1", "2"] {
            let tree = directory
                .path()
                .join("target/xtask/build-time/fresh-tree/fresh")
                .join(trial);
            assert!(tree.join("workspace/Cargo.toml").is_file(), "{trial}");
            assert!(tree.join("target").is_dir(), "{trial}");
        }

        // A build directory that holds the measure's own: the measure would delete it, and
        // copy its trees into themselves. Refused before anything is built.
        let mut holding = two_trials(Measure::FreshTree);
        holding.seed = Seed::Clone(directory.path().join("target"));
        assert!(matches!(
            measure(&directory, &holding),
            Err(Error::Usage(message)) if message.contains("directory of the measure")
        ));

        // A wrapper that nothing gives is refused before anything is built.
        let mut wrapped = two_trials(Measure::FreshTree);
        wrapped.seed = Seed::Wrapper;
        assert!(matches!(
            measure(&directory, &wrapped),
            Err(Error::Usage(_))
        ));
        Ok(())
    }

    /// The options of a measure of the fixture whose directory stays when it ends.
    fn options_with_kept(kind: Measure) -> Options {
        let mut options = options(kind);
        options.keep_build_directory = true;
        options
    }

    #[cfg(unix)]
    #[test]
    fn a_trial_past_its_longest_time_is_stopped_and_gives_no_figure() -> Result<()> {
        let directory = fixture("timeout")?;
        // The build script of `base` returns at once the first time it runs, for the priming
        // build, then sleeps far past the limit: the cold trial runs it again.
        let marker = directory.path().join("base-built-once");
        directory.write(
            "crates/base/build.rs",
            &format!(
                "fn main() {{\n    let marker = std::path::Path::new({marker:?});\n    \
                 if marker.exists() {{\n        \
                 std::thread::sleep(std::time::Duration::from_secs(120));\n    }} else {{\n        \
                 let _ = std::fs::write(marker, \"\");\n    }}\n}}\n"
            ),
        )?;
        test_support::commit(&directory)?;
        let mut options = options(Measure::Cold);
        options.trial_timeout = NonZeroU64::new(1);
        let started = std::time::Instant::now();
        match measure(&directory, &options) {
            Err(Error::TrialTimedOut { build, seconds }) => {
                assert_eq!((build.as_str(), seconds), ("trial 1", 1));
            }
            other => panic!("expected a trial stopped, got {other:?}"),
        }
        // Stopped, with what it started: the measure did not wait for the build script.
        assert!(
            started.elapsed() < std::time::Duration::from_secs(60),
            "{:?}",
            started.elapsed()
        );
        Ok(())
    }
}
