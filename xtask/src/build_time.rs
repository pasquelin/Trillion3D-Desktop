//! Measures how long the workspace takes to build.
//!
//! Three measures, each one command:
//!
//! - **cold**: a build that starts from an empty build directory;
//! - **incremental**: a build after one line changed in a leaf crate;
//! - **no-change**: a build when nothing changed.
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
//! - **No build is hidden.** Before its trials, the incremental and no-change measures
//!   need a workspace that is already built: that priming build is part of the protocol
//!   and is announced. The incremental measure also builds once, untimed, the change that
//!   adds its probe function, so that every timed trial measures the same change: one
//!   line of one function body.

mod builder;
#[cfg(test)]
mod fixture;
mod layout;
mod probe;
mod result;

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::io::Write;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::time::Duration;

use self::builder::{Builder, Watch};
use self::layout::Layout;
use self::probe::{Modification, Probe};
use self::result::{Outcome, ResultDocument, Summary, Trial};
use crate::error::{Error, Result};
use crate::json::Value;
use crate::provenance::Provenance;
use crate::workspace::Workspace;

/// Number of timed builds of a measure, unless `--trials` says otherwise. The build-time
/// criterion of the project is defined on the median of five trials.
pub const DEFAULT_TRIALS: usize = 5;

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

/// One of the three measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    /// A build that starts from an empty build directory.
    Cold,
    /// A build after one line changed in a leaf crate.
    Incremental,
    /// A build when nothing changed.
    NoChange,
}

impl Measure {
    /// Every measure, in the order the help lists them.
    pub const ALL: [Self; 3] = [Self::Cold, Self::Incremental, Self::NoChange];

    /// The name of the measure: on the command line, in the result and on disk.
    pub fn name(self) -> &'static str {
        match self {
            Self::Cold => "cold",
            Self::Incremental => "incremental",
            Self::NoChange => "no-change",
        }
    }
}

/// What a measure is asked to do.
#[derive(Debug)]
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
    /// Where the result is written; `None` when the caller prints it.
    pub output: Option<PathBuf>,
    /// More arguments for the measured `cargo build`.
    pub cargo_arguments: Vec<String>,
}

/// Runs a measure of the workspace that contains `start`, and returns its result.
///
/// Relative paths of the options are relative to `start`. One line per step of the
/// protocol is written to `progress`.
pub fn run(options: &Options, start: &Path, progress: &mut dyn Write) -> Result<Value> {
    let workspace = Workspace::load(start)?;
    // The root as Cargo names it: the builds run from there, and what Cargo then reports
    // is written from the same name.
    let root = workspace.root.as_path();
    // Read before anything is created: the result describes the tree as it was found.
    let provenance = Provenance::collect(root)?;
    let protocol = Protocol::plan(&workspace, options)?;
    let output = options
        .output
        .as_deref()
        .map(|path| layout::locate_output(root, start, path))
        .transpose()?;
    let layout = Layout::locate(&workspace, start, options)?;

    layout.claim(root)?;
    let copied = layout.snapshot(root)?;
    announce(
        progress,
        format_args!("copied {copied} files to {}", layout.snapshot.display()),
    )?;

    let builder = Builder {
        root,
        layout: &layout,
        options,
    };
    let outcome = match &protocol {
        Protocol::Cold => cold(&builder, progress)?,
        Protocol::NoChange => no_change(&builder, progress)?,
        Protocol::Incremental(modification) => incremental(&builder, modification, progress)?,
    };

    // The number of trials is never zero, so there is always a trial to summarize.
    let summary = Summary::of(&outcome.trials)
        .ok_or_else(|| Error::Usage("--trials must be at least 1".to_owned()))?;
    let result = ResultDocument {
        options,
        layout: &layout,
        builder: &builder,
        provenance: &provenance,
        modification: protocol.modification(),
        output: output.as_deref(),
        members: workspace.members.len(),
        outcome: &outcome,
        summary: &summary,
    }
    .to_json()?;

    if let Some(output) = &output {
        let file = root.join(output);
        fs::write(&file, result.to_pretty_string()).map_err(Error::io("write", &file))?;
        announce(
            progress,
            format_args!("result written to {}", output.display()),
        )?;
    }
    if !options.keep_build_directory {
        // The measure is done and its result is safe: a directory that cannot be deleted
        // is said, and does not make the measure fail.
        let directory = root.join(&layout.measure);
        if let Err(error) = fs::remove_dir_all(&directory) {
            announce(
                progress,
                format_args!(
                    "warning: cannot delete `{}`: {error}",
                    layout.measure.display()
                ),
            )?;
        }
    }
    Ok(result)
}

/// Writes one line of progress.
fn announce(progress: &mut dyn Write, line: fmt::Arguments<'_>) -> Result<()> {
    writeln!(progress, "build-time: {line}").map_err(Error::io("write", "the progress stream"))
}

fn announce_trial(
    progress: &mut dyn Write,
    index: usize,
    count: NonZeroUsize,
    duration: Duration,
) -> Result<()> {
    let (seconds, milliseconds) = (duration.as_secs(), duration.subsec_millis());
    announce(
        progress,
        format_args!("trial {index}/{count}: {seconds}.{milliseconds:03} s"),
    )
}

/// What a measure does, decided before anything is created.
#[derive(Debug)]
enum Protocol {
    /// Each trial empties the target directory, then times a build.
    Cold,
    /// One priming build, then each trial times a build.
    NoChange,
    /// One priming build, then each trial changes a crate and times a build.
    Incremental(Modification),
}

impl Protocol {
    fn plan(workspace: &Workspace, options: &Options) -> Result<Self> {
        Ok(match options.measure {
            Measure::Cold => Self::Cold,
            Measure::NoChange => Self::NoChange,
            Measure::Incremental => Self::Incremental(Modification::plan(workspace, options)?),
        })
    }

    fn modification(&self) -> Option<&Modification> {
        match self {
            Self::Incremental(modification) => Some(modification),
            Self::Cold | Self::NoChange => None,
        }
    }
}

/// The cold measure: each trial empties the target directory, then times a build.
fn cold(builder: &Builder<'_>, progress: &mut dyn Write) -> Result<Outcome> {
    announce(progress, format_args!("fetching dependencies (not timed)"))?;
    builder.fetch("fetch")?;
    let mut trials = Vec::new();
    for index in 1..=builder.options.trials.get() {
        builder.empty_target()?;
        let duration = builder.timed_build(&format!("trial-{index}"))?;
        announce_trial(progress, index, builder.options.trials, duration)?;
        trials.push(Trial {
            duration,
            rebuilt: None,
        });
    }
    Ok(Outcome {
        trials,
        units: None,
    })
}

/// The no-change measure: one priming build, then each trial times a build.
///
/// A trial that rebuilds something is not an error of the measure: it is what the
/// measure is there to show, and the result names what was rebuilt.
fn no_change(builder: &Builder<'_>, progress: &mut dyn Write) -> Result<Outcome> {
    announce(progress, format_args!("priming build (not timed)"))?;
    let units = builder.priming_build("priming")?;
    let mut watch = Watch::start(&units);
    let mut trials = Vec::new();
    for index in 1..=builder.options.trials.get() {
        let duration = builder.timed_build(&format!("trial-{index}"))?;
        let rebuilt = watch.rebuilt_since_last_look();
        let rebuilt = watch.labels(&rebuilt);
        announce_trial(progress, index, builder.options.trials, duration)?;
        if !rebuilt.is_empty() {
            let rebuilt = rebuilt.join(", ");
            announce(
                progress,
                format_args!("warning: nothing changed, yet the build rebuilt {rebuilt}"),
            )?;
        }
        trials.push(Trial {
            duration,
            rebuilt: Some(rebuilt),
        });
    }
    Ok(Outcome {
        trials,
        units: Some(units.len()),
    })
}

/// The incremental measure: one priming build, one untimed build that adds the probe
/// function, then each trial changes the body of the probe and times a build.
///
/// Every build that follows a change must rebuild the modified crate: a build that does
/// not would time something else, and the measure stops.
fn incremental(
    builder: &Builder<'_>,
    modification: &Modification,
    progress: &mut dyn Write,
) -> Result<Outcome> {
    announce(progress, format_args!("priming build (not timed)"))?;
    let units = builder.priming_build("priming")?;
    // Cargo may name the manifest of the copy another way than the tool does: the two
    // names are compared resolved.
    let manifest = builder
        .root
        .join(&builder.layout.snapshot)
        .join(&modification.manifest);
    let manifest = fs::canonicalize(&manifest).map_err(Error::io("resolve", &manifest))?;
    let modified: BTreeSet<usize> = units
        .iter()
        .enumerate()
        .filter(|(_, unit)| !unit.build_script)
        .filter(|(_, unit)| fs::canonicalize(&unit.manifest).is_ok_and(|path| path == manifest))
        .map(|(index, _)| index)
        .collect();
    if modified.is_empty() {
        return Err(Error::UnexpectedWork {
            build: "priming build".to_owned(),
            detail: format!(
                "it did not build `{}`. The measured command is `{}`: make it build that \
                 crate, or name another one with --modified-crate",
                modification.crate_name,
                builder.command_line()?
            ),
        });
    }
    let require_rebuilt = |build: &str, rebuilt: &BTreeSet<usize>| {
        if rebuilt.is_disjoint(&modified) {
            return Err(Error::UnexpectedWork {
                build: build.to_owned(),
                detail: format!(
                    "`{}` was modified and the build did not rebuild it",
                    modification.crate_name
                ),
            });
        }
        Ok(())
    };

    let probe = Probe::open(builder.root, builder.layout, modification)?;
    let mut watch = Watch::start(&units);
    announce(
        progress,
        format_args!("build that adds the probe function (not timed)"),
    )?;
    probe.set(0)?;
    builder.timed_build("probe")?;
    require_rebuilt(
        "build that adds the probe function",
        &watch.rebuilt_since_last_look(),
    )?;

    let mut trials = Vec::new();
    for index in 1..=builder.options.trials.get() {
        probe.set(index)?;
        let duration = builder.timed_build(&format!("trial-{index}"))?;
        let rebuilt = watch.rebuilt_since_last_look();
        require_rebuilt(&format!("trial {index}"), &rebuilt)?;
        announce_trial(progress, index, builder.options.trials, duration)?;
        trials.push(Trial {
            duration,
            rebuilt: Some(watch.labels(&rebuilt)),
        });
    }
    Ok(Outcome {
        trials,
        units: Some(units.len()),
    })
}

#[cfg(test)]
mod tests {
    use std::path::MAIN_SEPARATOR_STR;

    use super::fixture::{LEAF_SOURCE, commit, fixture, git, options};
    use super::*;
    use crate::json;
    use crate::process;
    use crate::provenance;
    use crate::test_support::TemporaryDirectory;

    /// A path of the fixture, spelled the way the platform spells it.
    fn native(path: &str) -> String {
        path.replace('/', MAIN_SEPARATOR_STR)
    }

    fn measure(directory: &TemporaryDirectory, options: &Options) -> Result<Value> {
        let mut progress = Vec::new();
        run(options, directory.path(), &mut progress)
    }

    fn text<'a>(value: &'a Value, key: &str) -> &'a str {
        value.get(key).and_then(Value::as_str).unwrap_or_default()
    }

    /// What each trial rebuilt; `None` for a trial that does not say.
    fn rebuilt(result: &Value) -> Vec<Option<Vec<&str>>> {
        result
            .get("trials")
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .map(|trial| {
                let units = trial.get("rebuilt_units")?.as_array()?;
                Some(units.iter().filter_map(Value::as_str).collect())
            })
            .collect()
    }

    fn two_trials(measure: Measure) -> Options {
        let mut options = options(measure);
        options.trials = NonZeroUsize::MIN.saturating_add(1);
        options
    }

    #[test]
    fn cold_measure_builds_everything_at_each_trial() -> Result<()> {
        let directory = fixture("cold")?;
        let mut options = two_trials(Measure::Cold);
        options.keep_build_directory = true;
        let result = measure(&directory, &options)?;

        assert_eq!(text(&result, "format"), "t3dd.build-time.v1");
        assert_eq!(text(&result, "measure"), "cold");
        assert_eq!(
            text(&result, "commit"),
            git(&directory, &["rev-parse", "HEAD"])?.trim()
        );
        assert_eq!(result.get("tree_dirty"), Some(&Value::Bool(false)));
        // A cold trial builds everything: it does not list what it rebuilt.
        assert_eq!(rebuilt(&result), [None, None]);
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
        assert_eq!(provenance::tree_changes(directory.path())?, "");
        Ok(())
    }

    #[test]
    fn no_change_measure_rebuilds_nothing_and_writes_its_result() -> Result<()> {
        let directory = fixture("no-change")?;
        let mut options = two_trials(Measure::NoChange);
        options.output = Some(PathBuf::from("results/no-change.json"));
        let result = measure(&directory, &options)?;

        assert_eq!(rebuilt(&result), [Some(Vec::new()), Some(Vec::new())]);
        let workspace = result.get("workspace");
        for count in ["members", "units"] {
            assert_eq!(
                workspace.and_then(|workspace| workspace.get(count)),
                Some(&Value::count(3)),
                "{count}"
            );
        }

        // The two commands of the result: the one that replays the measure, and the one
        // that was timed.
        assert_eq!(
            text(&result, "command"),
            format!(
                "cargo xtask build-time no-change --trials 2 --profile dev --build-dir {} \
                 --output {}",
                process::quote(&native("target/xtask/build-time")),
                process::quote(&native("results/no-change.json"))
            )
        );
        let manifest = native("target/xtask/build-time/no-change/workspace/Cargo.toml");
        let target = native("target/xtask/build-time/no-change/target");
        assert_eq!(
            text(&result, "measured_command"),
            format!(
                "cargo build --profile dev --manifest-path {} --target-dir {} --config {}",
                process::quote(&manifest),
                process::quote(&target),
                process::quote(&format!("build.build-dir={}", json::quote(&target)))
            )
        );

        // The result is in the file, and the directory of the measure is gone.
        assert_eq!(
            directory.read("results/no-change.json")?,
            result.to_pretty_string()
        );
        let measure_directory = directory.path().join("target/xtask/build-time/no-change");
        assert!(!measure_directory.exists());
        assert_eq!(provenance::tree_changes(directory.path())?, "?? results/\n");
        Ok(())
    }

    #[test]
    fn incremental_measure_rebuilds_the_leaf_crate_and_leaves_the_tree_alone() -> Result<()> {
        let directory = fixture("incremental")?;
        let mut options = two_trials(Measure::Incremental);
        options.keep_build_directory = true;
        let result = measure(&directory, &options)?;

        assert_eq!(rebuilt(&result), [Some(vec!["leaf"]), Some(vec!["leaf"])]);
        let parameters = result.get("parameters");
        let parameter = |key: &str| parameters.and_then(|parameters| parameters.get(key));
        assert_eq!(parameter("modified_crate"), Some(&Value::string("leaf")));
        assert_eq!(
            parameter("modified_file"),
            Some(&Value::string(native("crates/leaf/src/lib.rs")))
        );
        assert_eq!(
            parameter("modified_crate_dependents"),
            Some(&Value::Array(Vec::new()))
        );
        assert_eq!(
            text(&result, "command"),
            format!(
                "cargo xtask build-time incremental --trials 2 --profile dev --modified-crate \
                 leaf --build-dir {} --keep-build-dir",
                process::quote(&native("target/xtask/build-time"))
            )
        );

        // The copy holds the probe function, with the value of the last trial; the
        // working tree was never written.
        let copy = "target/xtask/build-time/incremental/workspace/crates/leaf/src/lib.rs";
        let copy = directory.read(copy)?;
        assert!(copy.starts_with(LEAF_SOURCE), "{copy}");
        assert!(copy.ends_with("() -> usize {\n    2\n}\n"), "{copy}");
        assert_eq!(directory.read("crates/leaf/src/lib.rs")?, LEAF_SOURCE);
        assert_eq!(provenance::tree_changes(directory.path())?, "");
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
        assert_eq!(rebuilt(&result), [Some(vec!["app", "base", "leaf"])]);
        assert!(text(&result, "command").contains("--modified-crate base --allow-dependents"));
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
                Err(Error::CommandFailed { code, stderr, .. }) => {
                    assert_ne!(code, Some(0));
                    assert!(stderr.contains("not_defined"), "{stderr}");
                }
                other => panic!("expected a failed build, got {other:?}"),
            }
            // What the failed build printed stays there to be read.
            let logs = Path::new("target/xtask/build-time")
                .join(kind.name())
                .join("logs");
            assert!(directory.path().join(&logs).is_dir(), "{}", logs.display());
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
    fn a_measure_says_when_the_tree_differs_from_its_commit() -> Result<()> {
        let directory = fixture("dirty")?;
        let changed = format!("{LEAF_SOURCE}// Not committed.\n");
        directory.write("crates/leaf/src/lib.rs", &changed)?;
        let mut options = options(Measure::NoChange);
        options.keep_build_directory = true;
        let result = measure(&directory, &options)?;
        assert_eq!(result.get("tree_dirty"), Some(&Value::Bool(true)));
        // What is measured is the tree as it is, not the commit.
        let copy = "target/xtask/build-time/no-change/workspace/crates/leaf/src/lib.rs";
        assert_eq!(directory.read(copy)?, changed);

        commit(&directory)?;
        let result = measure(&directory, &options)?;
        assert_eq!(result.get("tree_dirty"), Some(&Value::Bool(false)));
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
        let workspace = result.get("workspace");
        assert_eq!(
            workspace.and_then(|workspace| workspace.get("units")),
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
}
