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
//! A series (`series`, `dev.build_time.run_series`) runs one measure alone on a quiet machine,
//! and writes its result with the conditions it ran in. The measure itself is the command
//! `dev.build_time.measure` (`crate::commands`).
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

pub(crate) mod builder;
mod conditions;
#[cfg(test)]
mod fixture;
mod fresh;
mod layout;
mod linker;
mod probe;
mod result;
pub mod series;

/// The name in the identifier of a package Cargo writes in its messages, for the other tools of
/// the crate that read them.
pub(crate) use builder::package_name;

use std::collections::BTreeSet;
use std::env;
use std::ffi::OsStr;
use std::fmt;
use std::io;
use std::io::Write;
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::time::Duration;

use self::builder::{Builder, LimitClock, Unit, Watch};
pub(crate) use self::builder::{COLOR_OPTION, TARGET_DIRECTORY_OPTION, silences_cargo};
use self::conditions::Conditions;
pub use self::fresh::Seed;
use self::layout::Layout;
pub(crate) use self::layout::{IGNORE_FILE, IGNORE_TEXT};
use self::probe::{Modification, Probe};
use self::result::{Compiled, Outcome, ResultDocument, Trial, Trials};
use crate::cargo_configuration::cargo_home;
use crate::document;
use crate::error::{Error, Result};
use crate::process;
use crate::provenance::{self, Provenance};
use crate::words::{PROGRESS_STREAM, action};
use crate::workspace::Workspace;
use serde_json::Value;

/// The command a measure is: it starts each line of its progress.
pub const MEASURE_COMMAND: &str = "dev.build_time.measure";

/// The argument of `dev.build_time.measure` that names the measure.
pub const MODE_ARGUMENT: &str = "mode";
/// The argument that sets the number of timed builds.
pub const TRIALS_ARGUMENT: &str = "trials";
/// The argument that sets the Cargo profile of the measured build.
pub const PROFILE_ARGUMENT: &str = "profile";
/// The argument that keeps the directory of a measure when it ends.
pub const KEEP_BUILD_DIR_ARGUMENT: &str = "keep_build_dir";
/// The argument that sets what prepares each tree of `fresh-tree`.
pub const SEED_ARGUMENT: &str = "seed";
/// The argument that names the crate the incremental measure modifies.
pub const MODIFIED_CRATE_ARGUMENT: &str = "modified_crate";
/// The argument that accepts a modified crate other crates depend on.
pub const ALLOW_DEPENDENTS_ARGUMENT: &str = "allow_dependents";
/// The argument that sets where a measure works.
pub const BUILD_DIR_ARGUMENT: &str = "build_dir";
/// The argument that sets the longest time of a timed build, in seconds.
pub const TRIAL_TIMEOUT_ARGUMENT: &str = "trial_timeout_seconds";
/// The argument that sets the color of the timed builds.
pub const CARGO_COLOR_ARGUMENT: &str = "cargo_color";
/// The argument that carries more arguments for the measured `cargo build`.
pub const CARGO_ARGS_ARGUMENT: &str = "cargo_args";

/// Cargo profile of the measured build, unless the argument `profile` says otherwise. The build-time
/// criterion of the project is defined on the development profile.
pub const DEFAULT_PROFILE: &str = "dev";

/// The crate the incremental measure modifies unless the argument `modified_crate` names one,
/// read from the graph of `workspace` by the measure itself, never written down: a crate a
/// plain `cargo build` builds (a default member) on which no member of the workspace depends,
/// other than for development, so that a one-line change in it compiles it alone (criterion
/// C-1, read literally: stricter than the measure, which only counts the dependents the build
/// compiles), and which can hold the probe function. Of those leaves, the one on top of the
/// graph: the one that depends, directly or not, on the most members, which a change of the
/// graph cannot leave behind as a facade named once could; between equals, the first by name.
/// Refused (2) when the workspace has no such leaf: the argument `modified_crate` then names
/// the crate.
pub fn default_modified_crate(workspace: &Workspace) -> Result<String> {
    let members = workspace.members();
    let dependents = workspace.dependents_of_every_member();
    // For each member, how many members it depends on, directly or not.
    let mut dependencies = vec![0_usize; members.len()];
    for of_one in &dependents {
        for &dependent in of_one {
            dependencies[dependent] += 1;
        }
    }
    members
        .iter()
        .enumerate()
        .filter(|&(index, member)| {
            dependents[index].is_empty()
                && workspace.is_default_member(&member.name)
                && probe::probe_file(member).is_some()
        })
        // Members are sorted by name: the first of the most dependencies wins a tie.
        .min_by_key(|&(index, _)| (std::cmp::Reverse(dependencies[index]), index))
        .map(|(_, member)| member.name.clone())
        .ok_or_else(|| {
            Error::Usage(format!(
                "no crate a plain `cargo build` builds is a leaf of the workspace that can hold \
                 the probe function: every one has a member that depends on it, or no library \
                 nor binary. Name the crate to modify with the argument \
                 {MODIFIED_CRATE_ARGUMENT}, and set {ALLOW_DEPENDENTS_ARGUMENT} to measure the \
                 rebuild of its dependents too"
            ))
        })
}

/// Where a measure works, under the target directory of the workspace, unless
/// the argument `build_dir` says otherwise.
pub const DEFAULT_BUILD_SUBDIRECTORY: &str = "xtask/build-time";

/// What names a timed build: its log is `trial-<number>`, its messages say `trial
/// <number>`.
const TRIAL_STEP: &str = "trial";

/// What the messages of a measure call the untimed build that lists the units it builds.
const PRIMING_BUILD: &str = "priming build";

/// The name of the timed build `index` in the messages of a measure: `trial <index>`.
fn trial_name(index: usize) -> String {
    format!("{TRIAL_STEP} {index}")
}

/// Name of the log of the untimed build that adds the probe function.
const PROBE_STEP: &str = "probe";

/// The extension of a text a measure writes: what a build wrote on its error stream, what a
/// series said.
const LOG_EXTENSION: &str = "log";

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
    /// Every measure.
    #[cfg(test)]
    pub const ALL: [Self; 4] = [
        Self::Cold,
        Self::Incremental,
        Self::NoChange,
        Self::FreshTree,
    ];

    /// The name of the measure: in the result and on disk.
    pub fn name(self) -> &'static str {
        match self {
            Self::Cold => "cold",
            Self::Incremental => "incremental",
            Self::NoChange => "no-change",
            Self::FreshTree => "fresh-tree",
        }
    }

    /// The measure as the argument `mode` of `dev.build_time.measure` names it: a choice,
    /// whose words join by `_`.
    pub fn mode(self) -> &'static str {
        match self {
            Self::Cold => "cold",
            Self::Incremental => "incremental",
            Self::NoChange => "no_change",
            Self::FreshTree => "fresh_tree",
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
    /// Crate modified before each trial of the incremental measure; `None` for the leaf on
    /// top of the graph of the measured workspace ([`default_modified_crate`]), which the
    /// measure reads. The other measures modify no crate.
    pub modified_crate: Option<String>,
    /// Accept a modified crate that other crates depend on.
    pub allow_dependents: bool,
    /// Where the measure works; `None` for the default, under the target directory.
    pub build_directory: Option<PathBuf>,
    /// Keep the directory of the measure when it ends, instead of deleting it.
    pub keep_build_directory: bool,
    /// The color Cargo writes the timed builds in.
    pub cargo_color: CargoColor,
    /// The longest time a timed build may take; `None` for no limit.
    pub trial_timeout: Option<NonZeroU64>,
    /// What prepares each tree of the measure `fresh-tree`, untimed.
    pub seed: Seed,
    /// More arguments for the measured `cargo build`.
    pub cargo_arguments: Vec<String>,
    /// The lines of its log the error of a failed build shows (`dev.build_time.failed_log_lines`).
    pub failed_log_lines: usize,
    /// The size of the pieces in which the end of a log is read
    /// (`dev.build_time.log_read_chunk_bytes`).
    pub log_read_chunk_bytes: NonZeroU64,
    /// How many times the stop of a build past `trial_timeout` tries each reading of the
    /// processes (`dev.build_time.stop_reads`).
    pub stop_reads: NonZeroU32,
    /// The pause between two tries of a reading of the processes by that stop
    /// (`dev.build_time.stop_read_pause_ms`).
    pub stop_read_pause: Duration,
    /// How many rounds that stop makes at most on Windows (`dev.build_time.stop_rounds`).
    pub stop_rounds: NonZeroU32,
    /// The pause between two looks at a timed build answered for as frozen
    /// (`dev.build_time.frozen_poll_ms`), under Unix, where the tool waits so.
    #[cfg(unix)]
    pub frozen_poll: Duration,
}

/// The arguments of `dev.build_time.measure` that ask for the measure `options` describe, every
/// one spelled out: a replay does not depend on the defaults of the day. The build directory
/// is `build_directory`, as seen from the root, whatever `options` say; the crate to modify
/// only for the incremental measure, `modified_crate`, the one the measure planned (that the
/// options name, or the leaf it read) and never the options' own, the seed only for
/// `fresh-tree`, as the measure takes them. A measure refused before it planned its crate
/// (`None`) names none.
/// The home directory `home` is written as a label in every text.
pub fn replay_arguments(
    options: &Options,
    modified_crate: Option<&str>,
    build_directory: &str,
    home: Option<&Path>,
) -> Value {
    let hidden = |text: &str| document::string(provenance::without_home(text, home));
    let mut arguments = vec![
        (MODE_ARGUMENT, document::string(options.measure.mode())),
        (TRIALS_ARGUMENT, document::count(options.trials.get())),
        (PROFILE_ARGUMENT, hidden(&options.profile)),
    ];
    match options.measure {
        Measure::Incremental => {
            if let Some(name) = modified_crate {
                arguments.push((MODIFIED_CRATE_ARGUMENT, hidden(name)));
            }
            arguments.push((
                ALLOW_DEPENDENTS_ARGUMENT,
                Value::Bool(options.allow_dependents),
            ));
        }
        Measure::FreshTree => arguments.push((SEED_ARGUMENT, hidden(&options.seed.written(None)))),
        Measure::Cold | Measure::NoChange => {}
    }
    arguments.extend([
        (
            CARGO_COLOR_ARGUMENT,
            document::string(options.cargo_color.name()),
        ),
        (
            TRIAL_TIMEOUT_ARGUMENT,
            Value::from(options.trial_timeout.map_or(0, NonZeroU64::get)),
        ),
        (BUILD_DIR_ARGUMENT, hidden(build_directory)),
        (
            KEEP_BUILD_DIR_ARGUMENT,
            Value::Bool(options.keep_build_directory),
        ),
        (
            CARGO_ARGS_ARGUMENT,
            Value::Array(
                options
                    .cargo_arguments
                    .iter()
                    .map(|argument| hidden(argument))
                    .collect(),
            ),
        ),
    ]);
    document::object(arguments)
}

/// The command that asks for the measure `options` describe, from the workspace root, every
/// argument spelled out ([`replay_arguments`]).
pub fn replay_command(
    options: &Options,
    modified_crate: Option<&str>,
    build_directory: &str,
    home: Option<&Path>,
) -> String {
    crate::commands::replay_line(
        MEASURE_COMMAND,
        &replay_arguments(options, modified_crate, build_directory, home),
    )
}

/// What a measure says while it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressEvent {
    /// A timed build passed its check (`dev.build_time.trial_done`).
    TrialDone {
        /// Its number, from 1.
        trial: usize,
        /// The number of timed builds of the measure.
        trials: NonZeroUsize,
        /// How long it took.
        duration: Duration,
    },
    /// A series waits for a quiet machine (`dev.bench.waiting`).
    Waiting(bench_runner::WaitLook),
}

/// Where a measure says what it does: a line of text for each step, kept by a series for its
/// log, and an event for each step a caller follows.
pub struct Progress<'a> {
    /// The lines of text.
    pub lines: &'a mut dyn Write,
    /// The events.
    pub events: &'a mut dyn FnMut(ProgressEvent),
}

impl Write for Progress<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.lines.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.lines.flush()
    }
}

/// Runs a measure of the workspace that contains `start`, and returns its result.
///
/// Relative paths of the options are relative to `start`. One line per step of the protocol,
/// and an event per trial, go to `progress`.
///
/// Everything that can refuse the measure from its options is checked before anything is built,
/// and before the provenance is gathered; then the lock of the machine of `around` is held to the
/// end: one measure at a time on a machine, from whatever working tree.
pub fn run_alone(
    options: &Options,
    start: &Path,
    around: &process::Surroundings,
    progress: &mut Progress<'_>,
) -> Result<Value> {
    let planned = check(options, start)?;
    let _machine = layout::hold_machine(&around.machine_lock)?;
    run_planned(planned, options, &around.cargo, progress)
}

/// What a measure will do, read from its options before anything is written: everything that
/// can refuse it from them alone is checked here ([`check`]); [`run_planned`] runs it.
pub struct Planned {
    workspace: Workspace,
    protocol: Protocol,
    layout: Layout,
    /// What is said of the conditions of the build before it starts.
    warnings: Vec<String>,
}

impl Planned {
    /// The crate the incremental measure planned to modify; `None` for the other measures.
    pub fn modified_crate(&self) -> Option<&str> {
        self.protocol
            .modification()
            .map(|modification| modification.crate_name.as_str())
    }

    /// The workspace that holds `start`, what the measure does, where it works, and the seed of
    /// `fresh-tree`; relative paths are relative to `start`.
    fn read(options: &Options, start: &Path) -> Result<Self> {
        let workspace = Workspace::load(start)?;
        let protocol = Protocol::plan(&workspace, options)?;
        let layout = Layout::plan(&workspace, start, options)?;
        let conditions = Conditions::read(
            &workspace.root,
            cargo_home().as_deref(),
            &options.cargo_arguments,
            &|name| env::var(name).ok(),
        )?;
        if let Protocol::FreshTree = protocol {
            let (measure, deleted) = layout.resolved_measure_directories();
            options
                .seed
                .check(conditions.is_wrapped(), &[measure, deleted])?;
        }
        let warnings = conditions.check(options)?;
        Ok(Self {
            workspace,
            protocol,
            layout,
            warnings,
        })
    }
}

/// Refuses, before anything is written or held, a measure its options do not allow: the
/// checks [`run_alone`] makes first, for a caller that runs it later (a series, before it holds the
/// machine). Gives the measure planned, which [`run_planned`] runs: it is read once.
pub fn check(options: &Options, start: &Path) -> Result<Planned> {
    Planned::read(options, start)
}

/// Runs the measure `planned`, which [`check`] read from `options`: the measured builds run by
/// the Cargo `cargo`. Gives its result.
pub fn run_planned(
    planned: Planned,
    options: &Options,
    cargo: &OsStr,
    progress: &mut Progress<'_>,
) -> Result<Value> {
    run_timed_by(&builder::limit_passes, planned, options, cargo, progress)
}

/// [`run_planned`], the limit of a trial told by `limit_clock`.
fn run_timed_by(
    limit_clock: LimitClock<'_>,
    planned: Planned,
    options: &Options,
    cargo: &OsStr,
    progress: &mut Progress<'_>,
) -> Result<Value> {
    let Planned {
        workspace,
        protocol,
        layout,
        warnings,
    } = planned;
    // Read before the measure writes anything: the result describes the tree as found, and a
    // measure whose provenance cannot be read leaves nothing behind.
    let given: Vec<&str> = linker::configurations(&options.cargo_arguments).collect();
    let provenance = Provenance::collect(layout.root(), &given)?;
    layout.prepare()?;
    // Held to the end of the run: another run on the same build directory is refused.
    let _lock = layout.lock()?;
    for warning in warnings.into_iter().chain(provenance.condition_warnings()) {
        announce(progress, format_args!("warning: {warning}"))?;
    }
    layout.claim()?;

    let builder = Builder {
        layout: &layout,
        options,
        cargo,
        limit_clock,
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
    Ok(result)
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

/// Writes one line of progress.
fn announce(progress: &mut dyn Write, line: fmt::Arguments<'_>) -> Result<()> {
    writeln!(progress, "{MEASURE_COMMAND}: {line}")
        .map_err(Error::io(action::WRITE, PROGRESS_STREAM))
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
    progress: &mut Progress<'_>,
) -> Result<Outcome> {
    let layout = builder.layout;
    let copied = layout.snapshot()?;
    announce(
        progress,
        format_args!("copied {copied} files to {}", layout.snapshot.display()),
    )?;
    announce(progress, format_args!("{PRIMING_BUILD} (not timed)"))?;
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
        thermal_state: (thermal_before, thermal_after),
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
    progress: &mut Progress<'_>,
    mut prepare: impl FnMut(usize, &mut Watch<'w>) -> Result<()>,
    check: impl Fn(&str, &Watch<'w>, &BTreeSet<usize>) -> Result<Compiled>,
) -> Result<Trials> {
    let count = builder.options.trials;
    Trials::run(count, |index| {
        prepare(index, &mut *watch)?;
        let built = builder.timed_build(index, &builder.layout.main_tree())?;
        let duration = built.duration;
        let rebuilt = watch.rebuilt_since_last_look(&built.compiled);
        let compiled = check(&trial_name(index), &*watch, &rebuilt)?;
        announce_trial(progress, index, count, duration, built.waited.as_deref())?;
        Ok(Trial {
            duration,
            compiled,
            waited_for_cargo: built.waited.is_some(),
        })
    })
}

/// Says the figure of the trial `index` of `count`, once it passed its check: its event, then
/// its line. A build that waited for another Cargo, as its line `waited` says, is told first:
/// the wait is in the figure.
fn announce_trial(
    progress: &mut Progress<'_>,
    index: usize,
    count: NonZeroUsize,
    duration: Duration,
    waited: Option<&str>,
) -> Result<()> {
    if let Some(wait) = waited {
        announce(
            progress,
            format_args!(
                "warning: {} waited for another Cargo, which its time holds ({wait}): run the \
                 measure again when no other Cargo runs",
                trial_name(index)
            ),
        )?;
    }
    (progress.events)(ProgressEvent::TrialDone {
        trial: index,
        trials: count,
        duration,
    });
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
    progress: &mut Progress<'_>,
) -> Result<Trials> {
    run_trials(
        builder,
        watch,
        progress,
        |_, watch| {
            builder.empty_target()?;
            // A look at the files once the target is emptied, outside the clock: a file
            // that survives it unchanged is not taken for one the trial compiled.
            watch.look_again();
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
    progress: &mut Progress<'_>,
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
    progress: &mut Progress<'_>,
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
            PRIMING_BUILD,
            format!(
                "it did not build `{}`. The measured command is `{}`: make it build that \
                 crate, or name another one with the argument {MODIFIED_CRATE_ARGUMENT}",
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
    let compiled = builder.build(PROBE_STEP)?;
    let rebuilt = watch.rebuilt_since_last_look(&compiled);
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
    #[cfg(unix)]
    use std::sync::mpsc::Receiver;

    use super::fixture::{LEAF_SOURCE, fixture, options};
    use super::layout::TARGET_DIRECTORY;
    use super::*;
    use crate::error::FailureOutput;
    use crate::process;
    use crate::provenance;
    use crate::test_support::{self, TemporaryDirectory};
    use crate::workspace::DEFAULT_BUILD_FOLDER;

    /// Where the measures of the fixture go when no directory is named, from its root.
    const MEASURES: &str =
        t3dd_base::joined_text!(DEFAULT_BUILD_FOLDER, "/", DEFAULT_BUILD_SUBDIRECTORY);

    /// A path of the fixture, spelled the way the platform spells it.
    fn native(path: &str) -> String {
        path.replace('/', MAIN_SEPARATOR_STR)
    }

    /// Runs a measure; the events it said come back beside its result.
    fn measure_saying(
        directory: &TemporaryDirectory,
        options: &Options,
    ) -> (Result<Value>, Vec<ProgressEvent>) {
        measure_timed_by(&builder::limit_passes, directory, options)
    }

    /// [`measure_saying`], the limit of a trial told by `limit_clock`.
    fn measure_timed_by(
        limit_clock: LimitClock<'_>,
        directory: &TemporaryDirectory,
        options: &Options,
    ) -> (Result<Value>, Vec<ProgressEvent>) {
        let mut lines = Vec::new();
        let mut said = Vec::new();
        let mut events = |event| said.push(event);
        // Not alone on the machine: the tests run side by side, each in its workspace.
        let result = check(options, directory.path()).and_then(|planned| {
            run_timed_by(
                limit_clock,
                planned,
                options,
                &process::cargo_program(),
                &mut Progress {
                    lines: &mut lines,
                    events: &mut events,
                },
            )
        });
        // A result never shows the home directory of whoever ran it: hiding it again
        // changes nothing.
        if let Ok(result) = &result {
            let text = document::pretty(result);
            let home = env::home_dir();
            assert_eq!(provenance::without_home(&text, home.as_deref()), text);
        }
        (result, said)
    }

    /// A measure holds the machine: it is refused, with nothing written, while another run does.
    #[test]
    fn a_measure_is_refused_while_the_machine_is_held() -> Result<()> {
        let directory = fixture("machine-held-measure")?;
        let tools = TemporaryDirectory::create("machine-held-measure-tools");
        // No Cargo: a measure that went on would fail otherwise.
        let around =
            crate::test_support::surroundings(&tools, &tools.path().join("no-cargo"), |_| false);
        let _held = layout::hold_machine(&around.machine_lock)?;
        let refused = run_alone(
            &options(Measure::Cold)?,
            directory.path(),
            &around,
            &mut Progress {
                lines: &mut Vec::new(),
                events: &mut |_| {},
            },
        );
        let refused = refused.err().map(|error| error.to_string());
        assert!(
            refused
                .as_deref()
                .is_some_and(|said| said.contains("lock of the machine")),
            "{refused:?}"
        );
        assert!(!directory.path().join(MEASURES).exists());
        Ok(())
    }

    fn measure(directory: &TemporaryDirectory, options: &Options) -> Result<Value> {
        measure_saying(directory, options).0
    }

    fn text<'a>(value: &'a Value, key: &str) -> &'a str {
        value.get(key).and_then(Value::as_str).unwrap_or_default()
    }

    fn workspace_count<'a>(result: &'a Value, key: &str) -> Option<&'a Value> {
        result.get("workspace")?.get(key)
    }

    /// A path of `tree_changes`, as a result writes it.
    fn tree_change(path: &str, fingerprint: Option<&str>) -> Value {
        document::object([
            ("path", document::string(path)),
            ("fingerprint", document::optional_string(fingerprint)),
        ])
    }

    /// The arguments of the command that replays the measure of `result`: the JSON word that
    /// follows `--args`.
    fn replayed(result: &Value) -> Value {
        let words = process::shell_words(text(result, "command"));
        words
            .iter()
            .position(|word| word == t3dd_command::grammar::ARGS_OPTION)
            .and_then(|at| words.get(at + 1))
            .and_then(|args| serde_json::from_str(args).ok())
            .unwrap_or_default()
    }

    fn parameter<'a>(result: &'a Value, key: &str) -> Option<&'a Value> {
        result.get("parameters")?.get(key)
    }

    /// A member of each trial.
    fn of_trials<'a>(result: &'a Value, key: &str) -> Vec<Option<&'a Value>> {
        result
            .get("trials")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .map(|trial| trial.get(key))
            .collect()
    }

    /// The list of texts each trial writes under `key`; `None` for a trial that does not say.
    fn string_lists<'a>(result: &'a Value, key: &str) -> Vec<Option<Vec<&'a str>>> {
        of_trials(result, key)
            .into_iter()
            .map(|list| Some(list?.as_array()?.iter().filter_map(Value::as_str).collect()))
            .collect()
    }

    /// What each trial rebuilt; `None` for a trial that does not say.
    fn rebuilt(result: &Value) -> Vec<Option<Vec<&str>>> {
        string_lists(result, "rebuilt_units")
    }

    /// Microseconds of a number of seconds written to the microsecond.
    fn microseconds(value: Option<&Value>) -> Option<u64> {
        let text = value?.as_number()?.to_string();
        let (seconds, fraction) = text.split_once('.').unwrap_or((&text, "0"));
        // The figures after the point, six of them once the zeros the writer drops are back.
        let fraction = format!("{fraction:0<6}");
        Some(seconds.parse::<u64>().ok()? * 1_000_000 + fraction.parse::<u64>().ok()?)
    }

    fn two_trials(measure: Measure) -> Result<Options> {
        let mut options = options(measure)?;
        options.trials = NonZeroUsize::MIN.saturating_add(1);
        Ok(options)
    }

    /// Makes the build script of `base` run at every build, which compiles `base` again:
    /// work that no measure allows.
    fn rebuild_base_at_every_build(directory: &TemporaryDirectory) -> Result<()> {
        directory.write(
            "crates/base/build.rs",
            "fn main() {\n    println!(\"cargo::rerun-if-changed=never-there\");\n}\n",
        );
        test_support::commit(directory)
    }

    #[test]
    fn cold_measure_compiles_every_unit_at_each_trial() -> Result<()> {
        let directory = fixture("cold")?;
        let mut options = two_trials(Measure::Cold)?;
        options.keep_build_directory = true;
        // The log read below is plain text wherever the test runs: the measure gives the
        // timed builds its color (`never` by default), which wins over the one the
        // environment may ask for.
        let result = measure(&directory, &options)?;

        assert_eq!(text(&result, "format"), "t3dd.build-time.v2");
        assert_eq!(
            parameter(&result, "cargo_color"),
            Some(&document::string("never"))
        );
        assert_eq!(
            parameter(&result, "trial_timeout_seconds"),
            Some(&document::count(0))
        );
        // The linker: none of the fixture's configuration names one, the system's.
        let toolchain = result.get("toolchain");
        assert_eq!(
            toolchain.and_then(|toolchain| toolchain.get("linker_source")),
            Some(&document::string("system"))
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
            [Some(&document::count(3)), Some(&document::count(3))]
        );
        assert_eq!(workspace_count(&result, "units"), Some(&document::count(3)));
        for statistic in ["median", "min", "max"] {
            let seconds = result.get("seconds");
            assert!(
                seconds.and_then(|seconds| seconds.get(statistic)).is_some(),
                "no `{statistic}`"
            );
        }

        // The second trial started from nothing too: it compiled the three crates again.
        let log = directory.read(&format!("{MEASURES}/cold/logs/trial-2.log"))?;
        for name in ["base", "leaf", "app"] {
            assert!(log.contains(&format!("Compiling {name} ")), "{name}: {log}");
        }
        assert!(provenance::tree_changes(directory.path())?.is_empty());
        Ok(())
    }

    #[test]
    fn no_change_measure_rebuilds_nothing_and_says_each_trial() -> Result<()> {
        let directory = fixture("no-change")?;
        let options = two_trials(Measure::NoChange)?;
        let (result, said) = measure_saying(&directory, &options);
        let result = result?;
        // Each trial is said once it passed its check, in its order.
        let trials: Vec<(usize, usize)> = said
            .iter()
            .filter_map(|event| match event {
                ProgressEvent::TrialDone { trial, trials, .. } => Some((*trial, trials.get())),
                ProgressEvent::Waiting(_) => None,
            })
            .collect();
        assert_eq!(trials, [(1, 2), (2, 2)]);

        assert_eq!(rebuilt(&result), [Some(Vec::new()), Some(Vec::new())]);
        // Four members, of which the build covers the three default ones.
        for (count, expected) in [("members_total", 4), ("members_built", 3), ("units", 3)] {
            assert_eq!(
                workspace_count(&result, count),
                Some(&document::count(expected)),
                "{count}"
            );
        }

        // The two commands of the result: the one that replays the measure, and the one that
        // was timed.
        let replay = process::shell_words(text(&result, "command"));
        assert_eq!(
            replay.get(..5).map(<[String]>::to_vec),
            Some(
                ["cargo", "xtask", "call", MEASURE_COMMAND, "--args"]
                    .map(str::to_owned)
                    .to_vec()
            ),
            "{replay:?}"
        );
        assert_eq!(
            replayed(&result),
            serde_json::json!({
                "mode": "no_change",
                "trials": 2,
                "profile": "dev",
                "cargo_color": "never",
                "trial_timeout_seconds": 0,
                "build_dir": native(MEASURES),
                "keep_build_dir": false,
                "cargo_args": [],
            })
        );
        let manifest = native(&format!("{MEASURES}/no-change/workspace/Cargo.toml"));
        let target = native(&format!("{MEASURES}/no-change/{TARGET_DIRECTORY}"));
        assert_eq!(
            text(&result, "measured_command"),
            format!(
                "cargo build --profile dev --manifest-path {} --target-dir {} --config {} --color \
                 never",
                bench_runner::quote(&manifest),
                bench_runner::quote(&target),
                bench_runner::quote(&format!(
                    "build.build-dir={}",
                    builder::toml_basic_string(&target)
                ))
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

        // The directory of the measure is gone, and the tree is as it was.
        let measure_directory = directory.path().join(MEASURES).join("no-change");
        assert!(!measure_directory.exists());
        assert!(provenance::tree_changes(directory.path())?.is_empty());

        // The next measure says which path differs from the commit.
        directory.write("results/kept.json", "{}\n");
        let result = measure(&directory, &options)?;
        assert_eq!(
            result.get("tree_changes"),
            Some(&Value::Array(vec![tree_change("results/", None)]))
        );
        Ok(())
    }

    #[test]
    fn incremental_measure_rebuilds_the_leaf_crate_and_leaves_the_tree_alone() -> Result<()> {
        let directory = fixture("incremental")?;
        let mut options = two_trials(Measure::Incremental)?;
        options.keep_build_directory = true;
        let result = measure(&directory, &options)?;

        assert_eq!(rebuilt(&result), [Some(vec!["leaf"]), Some(vec!["leaf"])]);
        assert_eq!(
            parameter(&result, "modified_crate"),
            Some(&document::string("leaf"))
        );
        assert_eq!(
            parameter(&result, "modified_file"),
            Some(&document::string(native("crates/leaf/src/lib.rs")))
        );
        assert_eq!(
            parameter(&result, "modified_crate_dependents"),
            Some(&Value::Array(Vec::new()))
        );
        assert_eq!(
            replayed(&result),
            serde_json::json!({
                "mode": "incremental",
                "trials": 2,
                "profile": "dev",
                "modified_crate": "leaf",
                "allow_dependents": false,
                "cargo_color": "never",
                "trial_timeout_seconds": 0,
                "build_dir": native(MEASURES),
                "keep_build_dir": true,
                "cargo_args": [],
            })
        );

        // The copy holds the probe function, with the value of the last trial; the
        // working tree was never written.
        let copy = &format!("{MEASURES}/incremental/workspace/crates/leaf/src/lib.rs");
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
        let mut options = options(Measure::Incremental)?;
        options.modified_crate = Some("base".to_owned());
        assert!(matches!(
            measure(&directory, &options),
            Err(Error::NotALeaf { .. })
        ));
        // The refusal comes before anything is created.
        assert!(!directory.path().join(DEFAULT_BUILD_FOLDER).exists());

        options.allow_dependents = true;
        let result = measure(&directory, &options)?;
        assert_eq!(rebuilt(&result), [Some(vec!["app (bin)", "base", "leaf"])]);
        assert_eq!(
            parameter(&result, "allow_dependents"),
            Some(&Value::Bool(true))
        );
        let replay = replayed(&result);
        assert_eq!(
            (&replay["modified_crate"], &replay["allow_dependents"]),
            (&serde_json::json!("base"), &serde_json::json!(true))
        );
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
        );
        directory.write(
            "tool/src/lib.rs",
            "//! Tool.\n\n/// Three.\npub fn three() -> u32 {\n    leaf::two() + 1\n}\n",
        );
        test_support::commit(&directory)?;

        // A plain build does not compile `tool`: `leaf` is still a leaf.
        let result = measure(&directory, &options(Measure::Incremental)?)?;
        assert_eq!(rebuilt(&result), [Some(vec!["leaf"])]);

        // A build of the whole workspace compiles it: it is a dependent, rebuilt.
        let mut options = options(Measure::Incremental)?;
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
            Some(&document::strings(["tool"]))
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
        let home = TemporaryDirectory::create("home-of-ann");
        let home_text = home.path().to_string_lossy().into_owned();
        let workspace = Workspace::load(directory.path())?;
        let mut options = options(Measure::Cold)?;
        options.build_directory = Some(home.path().join("b"));
        let configuration = home.path().join("x.toml").to_string_lossy().into_owned();
        options.cargo_arguments = vec!["--config".to_owned(), configuration];
        let layout = Layout::locate(&workspace, directory.path(), &options)?;
        let cargo = process::cargo_program();
        let builder = Builder {
            layout: &layout,
            options: &options,
            cargo: &cargo,
            limit_clock: &builder::limit_passes,
        };
        let outcome = Outcome {
            thermal_state: (None, None),
            trials: Trials::run(NonZeroUsize::MIN, |_| {
                Ok(Trial {
                    duration: std::time::Duration::ZERO,
                    compiled: Compiled::Every,
                    waited_for_cargo: false,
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
            provenance: &Provenance::collect(layout.root(), &[])?,
            modification: None,
            outcome: &outcome,
            linker: &linker,
            home: Some(home.path()),
        }
        .to_json()?;
        let shown = |value: Option<&Value>| value.map(document::pretty);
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
        // Pasted as it is, the replay command keeps the arguments one word, the labelled
        // directory in it.
        assert_eq!(
            replayed(&result)["build_dir"],
            format!("{}{}b", provenance::HOME_LABEL, std::path::MAIN_SEPARATOR)
        );
        Ok(())
    }

    /// While a measure of one workspace holds its build directory, a measure of another takes
    /// its own: each workspace of a test builds in its own directory, never in a shared one.
    #[test]
    fn two_measures_at_once_keep_to_their_own_build_directories() -> Result<()> {
        let first = fixture("at-once-first")?;
        let second = fixture("at-once-second")?;
        let options = options(Measure::NoChange)?;
        let holding = check(&options, first.path())?;
        holding.layout.prepare()?;
        let _held = holding.layout.lock()?;
        let taking = check(&options, second.path())?;
        assert_eq!(Some(&taking.layout.build), options.build_directory.as_ref());
        taking.layout.prepare()?;
        let _taken = taking.layout.lock()?;
        Ok(())
    }

    /// The tests of the measures do not depend on the environment of the check: run again with
    /// a target directory named by each variable Cargo reads, two measures at once still keep to
    /// their own build directories.
    #[test]
    fn the_measures_of_two_tests_meet_in_no_environment() -> Result<()> {
        use std::process::{Command, Stdio};

        let shared = TemporaryDirectory::create("shared-target");
        let test_program = env::current_exe().map_err(Error::io("locate", "the test program"))?;
        for variable in bench_runner::BUILD_PLACING_VARIABLES {
            // The test harness says a failure on the standard output: both streams are kept.
            let mut command = Command::new(&test_program);
            // Each variable alone: `CARGO_TARGET_DIR`, read first by Cargo, would hide the other.
            for other in bench_runner::BUILD_PLACING_VARIABLES {
                command.env_remove(other);
            }
            let output = command
                .args([
                    "build_time::tests::two_measures_at_once_keep_to_their_own_build_directories",
                    "--exact",
                    "--test-threads",
                    "1",
                ])
                .env(variable, shared.path())
                .stdin(Stdio::null())
                .output()
                .map_err(Error::io("run", &test_program))?;
            let said = String::from_utf8_lossy(&output.stdout);
            // A name that matches no test passes too: the one test must have run.
            assert!(
                output.status.success() && said.contains("test result: ok. 1 passed"),
                "{variable}: {said}{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        Ok(())
    }

    #[test]
    fn a_unit_that_survives_the_emptying_is_not_counted_as_compiled() -> Result<()> {
        let directory = TemporaryDirectory::create("cold-survivor");
        directory.write(&format!("{DEFAULT_BUILD_FOLDER}/compiled.rlib"), "one");
        directory.write("elsewhere/survivor.rlib", "one");
        let units = [
            builder::unit_of_file(
                directory
                    .path()
                    .join(DEFAULT_BUILD_FOLDER)
                    .join("compiled.rlib"),
            ),
            builder::unit_of_file(directory.path().join("elsewhere/survivor.rlib")),
        ];
        let mut watch = Watch::start(&units);
        // The target is emptied: one file goes, the other survives, unchanged.
        let target = directory.path().join(DEFAULT_BUILD_FOLDER);
        layout::remove_if_present(&target)?;
        watch.look_again();
        // The build writes the first file again, and leaves the survivor alone.
        directory.write(
            &format!("{DEFAULT_BUILD_FOLDER}/compiled.rlib"),
            "one, again",
        );
        let compiled = [builder::PACKAGE_OF_A_FILE.to_owned()].into();
        let rebuilt = watch.rebuilt_since_last_look(&compiled);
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
        let mut options = options(Measure::Incremental)?;
        options.modified_crate = Some("tool".to_owned());
        assert!(matches!(
            measure(&directory, &options),
            Err(Error::NotADefaultMember { .. })
        ));
        assert!(!directory.path().join(DEFAULT_BUILD_FOLDER).exists());
        Ok(())
    }

    #[test]
    fn a_build_that_fails_stops_the_measure_and_leaves_the_tree_alone() -> Result<()> {
        let directory = fixture("failure")?;
        let broken = "//! Leaf.\n\n/// Broken.\npub fn broken() -> u32 {\n    not_defined\n}\n";
        directory.write("crates/leaf/src/lib.rs", broken);
        let status = provenance::tree_changes(directory.path())?;

        for kind in Measure::ALL {
            match measure(&directory, &options(kind)?) {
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
            let measure_directory = directory.path().join(MEASURES).join(kind.name());
            assert!(measure_directory.join("logs").is_dir());
            assert!(!measure_directory.join("workspace").exists());
            assert!(!measure_directory.join(TARGET_DIRECTORY).exists());
        }
        assert_eq!(directory.read("crates/leaf/src/lib.rs")?, broken);
        assert_eq!(provenance::tree_changes(directory.path())?, status);

        // Once the crate is repaired, the measure takes its directory over and runs.
        directory.write("crates/leaf/src/lib.rs", LEAF_SOURCE);
        let result = measure(&directory, &options(Measure::NoChange)?)?;
        assert_eq!(rebuilt(&result), [Some(Vec::new())]);
        Ok(())
    }

    #[test]
    fn a_trial_that_does_unexpected_work_stops_the_measure() -> Result<()> {
        let directory = fixture("unexpected")?;
        rebuild_base_at_every_build(&directory)?;
        for kind in [Measure::NoChange, Measure::Incremental] {
            match measure(&directory, &options(kind)?) {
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
        directory.write("crates/leaf/src/lib.rs", &changed);
        let mut options = options(Measure::NoChange)?;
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
        let copy = &format!("{MEASURES}/no-change/workspace/crates/leaf/src/lib.rs");
        assert_eq!(directory.read(copy)?, changed);

        // Changed another way, the same file has another fingerprint.
        let again = format!("{changed}// Again.\n");
        directory.write(changed_path, &again);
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
        let mut options = options(Measure::NoChange)?;
        options.cargo_arguments.clone_from(&only_leaf);
        let result = measure(&directory, &options)?;
        // Only `leaf` and what it depends on are built: `app` is not a unit of the build.
        assert_eq!(workspace_count(&result, "units"), Some(&document::count(2)));
        assert_eq!(
            workspace_count(&result, "members_built"),
            Some(&document::count(2))
        );
        assert!(text(&result, "measured_command").ends_with(" --package leaf"));
        assert_eq!(
            replayed(&result)["cargo_args"],
            serde_json::json!(["--package", "leaf"])
        );

        // An incremental measure whose build leaves the modified crate out is refused.
        options.measure = Measure::Incremental;
        options.modified_crate = Some("app".to_owned());
        assert!(matches!(
            measure(&directory, &options),
            Err(Error::UnexpectedWork { .. })
        ));
        Ok(())
    }

    /// The packages each trial compiled, as a result of `fresh-tree` writes them.
    fn compiled_packages(result: &Value) -> Vec<Option<Vec<&str>>> {
        string_lists(result, "compiled_packages")
    }

    #[test]
    fn fresh_tree_measure_builds_a_new_tree_at_each_trial() -> Result<()> {
        let directory = fixture("fresh-tree")?;
        let options = two_trials(Measure::FreshTree)?;
        let result = measure(&directory, &options)?;
        assert_eq!(text(&result, "measure"), "fresh-tree");
        assert_eq!(parameter(&result, "seed"), Some(&document::string("none")));
        // With no seed, each trial compiles every package of the build.
        assert_eq!(
            compiled_packages(&result),
            [
                Some(vec!["app", "base", "leaf"]),
                Some(vec!["app", "base", "leaf"])
            ]
        );
        assert_eq!(replayed(&result)["seed"], "none");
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
            native(&format!("{MEASURES}/fresh-tree/fresh/<n>/workspace"))
        );
        assert_eq!(
            tree("target"),
            native(&format!(
                "{MEASURES}/fresh-tree/fresh/<n>/{TARGET_DIRECTORY}"
            ))
        );
        // The trees of the trials are gone with the directory of the measure.
        assert!(!directory.path().join(MEASURES).join("fresh-tree").exists());

        // A tree seeded with the build directory of a tree already built.
        let mut cold = options_with_kept(Measure::Cold)?;
        cold.trials = NonZeroUsize::MIN;
        measure(&directory, &cold)?;
        let built = directory
            .path()
            .join(MEASURES)
            .join("cold")
            .join(TARGET_DIRECTORY);
        let mut seeded = two_trials(Measure::FreshTree)?;
        seeded.seed = Seed::Clone(built.clone());
        seeded.keep_build_directory = true;
        let result = measure(&directory, &seeded)?;
        // Under Windows, the temporary folder lies in the home: a result never names it.
        let written = crate::provenance::without_home(
            &format!("clone:{}", built.display()),
            std::env::home_dir().as_deref(),
        );
        assert_eq!(parameter(&result, "seed"), Some(&document::string(written)));
        // Each trial had its own path, kept here.
        for trial in ["1", "2"] {
            let tree = directory
                .path()
                .join(MEASURES)
                .join("fresh-tree/fresh")
                .join(trial);
            assert!(tree.join("workspace/Cargo.toml").is_file(), "{trial}");
            assert!(tree.join(TARGET_DIRECTORY).is_dir(), "{trial}");
        }

        // A build directory that holds the measure's own: the measure would delete it, and
        // copy its trees into themselves. Refused before anything is built.
        let mut holding = two_trials(Measure::FreshTree)?;
        holding.seed = Seed::Clone(directory.path().join(DEFAULT_BUILD_FOLDER));
        assert!(matches!(
            measure(&directory, &holding),
            Err(Error::Usage(message)) if message.contains("directory of the measure")
        ));

        // A wrapper that nothing gives is refused before anything is built.
        let mut wrapped = two_trials(Measure::FreshTree)?;
        wrapped.seed = Seed::Wrapper;
        assert!(matches!(
            measure(&directory, &wrapped),
            Err(Error::Usage(_))
        ));
        Ok(())
    }

    /// The options of a measure of the fixture whose directory stays when it ends.
    fn options_with_kept(kind: Measure) -> Result<Options> {
        let mut options = options(kind)?;
        options.keep_build_directory = true;
        Ok(options)
    }

    /// A trial past its longest time is stopped, gives no figure, and the measure does not
    /// wait for what it started: the build script it left sleeping is gone and never woke.
    ///
    /// No speed of the machine changes it: the clock of the limit is the test's, and passes once
    /// the script has said that it sleeps (`test_support::limit_past_once_there`), however long
    /// the build took to reach it. What is proved is what the script left: its number, written when
    /// it starts sleeping, of a process gone, and no mark of a wake. The end of the process is
    /// waited for by a condition (M. Fowler, « Eradicating Non-Determinism in Tests »,
    /// martinfowler.com/articles/nonDeterminism.html).
    #[cfg(unix)]
    #[test]
    fn a_trial_past_its_longest_time_is_stopped_and_gives_no_figure() -> Result<()> {
        let directory = fixture("timeout")?;
        // The build script of `base` returns at once the first time it runs, for the priming
        // build, then, run again by the cold trial, says its number and sleeps; it marks that it
        // woke, which a stopped script never does.
        let marker = directory.path().join("base-built-once");
        let sleeping = directory.path().join("base-sleeping");
        let part = sleeping.with_extension("part");
        let woke = directory.path().join("base-woke");
        let mut sleeper = test_support::StopsWhenDropped(vec![sleeping.clone(), part.clone()]);
        directory.write(
            "crates/base/build.rs",
            &format!(
                "fn main() {{\n    let marker = std::path::Path::new({marker:?});\n    \
                 if marker.exists() {{\n        \
                 let part = std::path::Path::new({part:?});\n        \
                 let _ = std::fs::write(part, std::process::id().to_string());\n        \
                 let _ = std::fs::rename(part, {sleeping:?});\n        \
                 std::thread::sleep(std::time::Duration::from_secs({}));\n        \
                 let _ = std::fs::write({woke:?}, \"\");\n    }} else {{\n        \
                 let _ = std::fs::write(marker, \"\");\n    }}\n}}\n",
                test_support::LEFT_RUNNING_SECONDS
            ),
        );
        test_support::commit(&directory)?;
        let mut options = options(Measure::Cold)?;
        let limit = 7;
        options.trial_timeout = NonZeroU64::new(limit);
        // The limit passes only when it is the one of the options.
        let clock = |longest: Duration, ended: &Receiver<()>| {
            longest == Duration::from_secs(limit)
                && test_support::limit_past_once_there(&sleeping, ended)
        };
        match measure_timed_by(&clock, &directory, &options).0 {
            Err(Error::TrialTimedOut { build, seconds }) => {
                assert_eq!((build.as_str(), seconds), ("trial 1", limit));
            }
            other => panic!("expected a trial stopped, got {other:?}"),
        }
        // Stopped, with what it started: the build script is gone without having woken; then its
        // number, maybe another's already, is not stopped.
        if let Err(started) = sleeper.waits_gone(test_support::LEFT_RUNNING_END_WAIT) {
            panic!("the build script stopped with its trial ({started}) still runs");
        }
        assert!(
            !woke.exists(),
            "the build script stopped with its trial woke"
        );
        Ok(())
    }

    /// A member of an in-memory workspace under `/w`, built as a library, depending on the
    /// members `dependencies` names, each with its kind.
    fn graph_member(
        name: &str,
        dependencies: &[(&str, crate::workspace::DependencyKind)],
    ) -> crate::workspace::Member {
        crate::workspace::Member {
            name: name.to_owned(),
            manifest: PathBuf::from(format!("/w/{name}/Cargo.toml")),
            declared_layer: None,
            targets: vec![crate::workspace::Target {
                name: name.to_owned(),
                kinds: vec!["lib".to_owned()],
                source: PathBuf::from(format!("/w/{name}/src/lib.rs")),
                required_features: Vec::new(),
            }],
            path_dependencies: dependencies
                .iter()
                .map(|&(to, kind)| crate::workspace::PathDependency {
                    directory: PathBuf::from(format!("/w/{to}")),
                    kind,
                })
                .collect(),
        }
    }

    /// The default crate of the incremental measure is the leaf on top of the graph: of the
    /// default members on which no member depends, other than for development, the one that
    /// depends on the most members, the first by name between equals. A member out of the
    /// default ones is never it; a workspace without such a leaf is refused (2).
    #[test]
    fn the_default_modified_crate_is_the_leaf_on_top_of_the_graph() {
        use crate::workspace::DependencyKind::{Development, Normal};
        let workspace = |members: Vec<crate::workspace::Member>, defaults: &[&str]| {
            Workspace::new(
                PathBuf::from("/w"),
                PathBuf::from("/w/target"),
                members,
                defaults.iter().map(|name| (*name).to_owned()).collect(),
            )
        };
        let engine = || {
            vec![
                graph_member("base", &[]),
                graph_member("mid", &[("base", Normal)]),
                // Two leaves of two members each, and one of one.
                graph_member("zeta", &[("mid", Normal)]),
                graph_member("top", &[("mid", Normal)]),
                graph_member("side", &[("base", Normal)]),
                // A test-only dependency leaves `top` a leaf.
                graph_member("checker", &[("top", Development)]),
                // A leaf of three members that cannot hold the probe: never chosen.
                {
                    let mut macros = graph_member("macros", &[("mid", Normal), ("side", Normal)]);
                    for target in &mut macros.targets {
                        target.kinds = vec!["proc-macro".to_owned()];
                    }
                    macros
                },
            ]
        };
        let defaults = ["base", "mid", "zeta", "top", "side", "checker", "macros"];
        assert_eq!(
            default_modified_crate(&workspace(engine(), &defaults)).ok(),
            Some("top".to_owned())
        );

        // A member out of the default ones that depends on `top` takes it out of the leaves,
        // and is itself never chosen, whatever it depends on.
        let mut members = engine();
        members.push(graph_member("tool", &[("top", Normal)]));
        assert_eq!(
            default_modified_crate(&workspace(members, &defaults)).ok(),
            Some("zeta".to_owned())
        );

        // No default member is a leaf: refused, as an argument to give.
        let refused = default_modified_crate(&workspace(
            vec![
                graph_member("base", &[]),
                graph_member("app", &[("base", Normal)]),
            ],
            &["base"],
        ));
        assert!(
            matches!(&refused, Err(Error::Usage(message)) if message.contains(MODIFIED_CRATE_ARGUMENT)),
            "{refused:?}"
        );
    }

    /// The crate the incremental measure of this repository modifies when none is named is
    /// the leaf it reads from the graph, and a leaf: the measure plans it without
    /// `allow_dependents` (criterion C-1, a one-line change in a crate no other depends on).
    #[test]
    fn the_default_modified_crate_of_this_workspace_is_a_leaf() -> Result<()> {
        let workspace = Workspace::load(bench_runner::test_support::repository_root())?;
        let mut options = options(Measure::Incremental)?;
        options.modified_crate = None;
        let modification = Modification::plan(&workspace, &options)?;
        assert_eq!(modification.crate_name, default_modified_crate(&workspace)?);
        assert!(
            workspace.dependents_of(modification.member).is_empty(),
            "{}",
            modification.crate_name
        );
        assert!(workspace.is_default_member(&modification.crate_name));
        Ok(())
    }
}
