//! The result of a measure: its statistics, and the JSON document that carries them with
//! everything needed to replay the measure.

use std::num::NonZeroUsize;
use std::path::Path;
use std::time::Duration;

use super::Measure;
use super::builder::Builder;
use super::layout::{Layout, text_of};
use super::probe::{Modification, names};
use crate::document;
use crate::error::Result;
use crate::provenance::{Linker, Provenance, without_home};
use crate::workspace::Workspace;
use serde_json::Value;

/// Identifier and version of the result format. A program that reads a result checks it.
/// Version 2 writes the linker the build links with, the color of the timed builds, the
/// measure `fresh-tree` and its seed; the results of version 1 stay as they are.
pub(super) const RESULT_FORMAT: &str = "t3dd.build-time.v2";

/// What the paths of a result are relative to, said in the result itself.
const PATH_ANCHOR: &str = "workspace root";

/// Fixed (format): the number of the first trial, as the result writes it: trials are
/// numbered from one.
const FIRST_TRIAL: usize = 1;

/// What a trial compiled.
#[derive(Debug)]
pub(super) enum Compiled {
    /// Every unit of the build, as a cold trial must: they are counted, not named.
    Every,
    /// These units, named.
    Named(Vec<String>),
    /// These packages, named as the log of the build names them: a trial of the measure
    /// `fresh-tree`, in a tree of its own.
    Packages(Vec<String>),
}

/// One timed build.
#[derive(Debug)]
pub(super) struct Trial {
    /// How long the build took.
    pub(super) duration: Duration,
    /// What it compiled.
    pub(super) compiled: Compiled,
    /// Whether its build waited for a lock another Cargo held: the wait is in its duration.
    pub(super) waited_for_cargo: bool,
}

impl Trial {
    /// The trial as the result writes it, `units` the number of units of a full build. A wait for
    /// another Cargo is written only when there was one.
    fn to_json(&self, units: usize) -> Value {
        let mut members = vec![("seconds", document::seconds(self.duration))];
        match &self.compiled {
            Compiled::Every => {
                members.push(("compiled_units", document::count(units)));
            }
            Compiled::Named(units) => members.extend([
                ("compiled_units", document::count(units.len())),
                (
                    "rebuilt_units",
                    document::strings(units.iter().map(String::as_str)),
                ),
            ]),
            Compiled::Packages(packages) => members.push((
                "compiled_packages",
                document::strings(packages.iter().map(String::as_str)),
            )),
        }
        if self.waited_for_cargo {
            members.push(("waited_for_another_cargo", Value::Bool(true)));
        }
        document::object(members)
    }
}

/// The timed builds of a measure, in order. There is always at least one: a measure runs
/// as many as it is asked, and it is never asked for none.
#[derive(Debug)]
pub(super) struct Trials(Vec<Trial>);

impl Trials {
    /// Runs `count` trials, numbered from one, and stops at the first that fails.
    ///
    /// Nothing is reserved from `count`, a value the user typed: a typo there stops at
    /// the first trial that fails, not at an allocation.
    pub(super) fn run(
        count: NonZeroUsize,
        mut trial: impl FnMut(usize) -> Result<Trial>,
    ) -> Result<Self> {
        let mut trials = Vec::new();
        for index in 1..=count.get() {
            trials.push(trial(index)?);
        }
        Ok(Self(trials))
    }
}

/// What a measure observed.
#[derive(Debug)]
pub(super) struct Outcome {
    /// The timed builds.
    pub(super) trials: Trials,
    /// The lines the system printed on the thermal state of the machine, before the
    /// trials and after them; `None` where it is not read.
    pub(super) thermal_state: (Option<Vec<String>>, Option<Vec<String>>),
    /// Number of units of a full build.
    pub(super) units: usize,
    /// Number of members of the workspace a full build covers.
    pub(super) members_built: usize,
    /// Indices of the members that depend on the modified crate and that the build
    /// covers, sorted: the dependents an incremental trial may compile. Empty for the
    /// other measures.
    pub(super) dependents_built: Vec<usize>,
    /// The linker the commands of the compiler of the priming build name (`-C linker=`);
    /// `None` when none does.
    pub(super) named_linker: Option<String>,
}

/// The statistics of the trials of a measure.
#[derive(Debug)]
struct Summary {
    /// The median: the middle trial, or the mean of the two middle ones.
    median: Duration,
    /// The shortest trial.
    min: Duration,
    /// The longest trial.
    max: Duration,
}

/// Fixed (math): the halves of a sorted count, whose middle trials make the median.
const MIDDLE_HALVES: usize = 2;

/// Fixed (math): the two middle trials whose mean is the median of an even count.
const MEAN_OF_TWO: u32 = 2;

impl Summary {
    fn of(trials: &Trials) -> Self {
        let mut durations: Vec<Duration> = trials.0.iter().map(|trial| trial.duration).collect();
        durations.sort_unstable();
        let count = durations.len();
        // `Trials` is never empty, so every index below is in bounds. Of an odd number, the
        // two middle trials are the same one, and their mean is it.
        let lower = durations[(count - 1) / MIDDLE_HALVES];
        let upper = durations[count / MIDDLE_HALVES];
        Self {
            median: (lower + upper) / MEAN_OF_TWO,
            min: durations[0],
            max: durations[count - 1],
        }
    }
}

/// Everything the result of a measure is written from.
pub(super) struct ResultDocument<'a> {
    /// What ran its builds: what the measure was asked to do, and where it worked.
    pub(super) builder: &'a Builder<'a>,
    /// The workspace measured.
    pub(super) workspace: &'a Workspace,
    /// Where and when it ran.
    pub(super) provenance: &'a Provenance,
    /// What the incremental measure modified.
    pub(super) modification: Option<&'a Modification>,
    /// What the measure observed.
    pub(super) outcome: &'a Outcome,
    /// The linker the build links with.
    pub(super) linker: &'a Linker,
    /// The home directory of the user, written as a label wherever a path of the result
    /// would show it.
    pub(super) home: Option<&'a Path>,
}

/// Where each trial of `fresh-tree` builds, as the patterns of its paths: the copy of the
/// workspace (`…/fresh/<n>/workspace`) and the target directory (`…/fresh/<n>/target`), `<n>`
/// the number of the trial. The home directory `home` is written as a label, as in every path
/// of a result.
fn fresh_trees(layout: &Layout, home: Option<&Path>) -> Result<Value> {
    let trees = layout.fresh_tree_pattern();
    Ok(document::object([
        (
            "workspace",
            document::string(without_home(text_of(&trees.workspace)?, home)),
        ),
        (
            "target",
            document::string(without_home(text_of(&trees.target)?, home)),
        ),
    ]))
}

impl ResultDocument<'_> {
    /// The command that replays the measure from the workspace root.
    fn replay_command(&self) -> Result<String> {
        // From the root, the build directory is the one the measure used, as it is shown.
        let build = text_of(&self.builder.layout.build)?;
        Ok(super::replay_command(
            self.builder.options,
            self.modification
                .map(|modification| modification.crate_name.as_str()),
            build,
            self.home,
        ))
    }

    fn parameters(&self) -> Result<Value> {
        let home = self.home;
        let options = self.builder.options;
        let mut parameters = vec![
            ("trials", document::count(options.trials.get())),
            ("profile", document::string(options.profile.as_str())),
        ];
        if let Some(modification) = self.modification {
            let dependents = names(self.workspace, &self.outcome.dependents_built);
            parameters.extend([
                (
                    "modified_crate",
                    document::string(modification.crate_name.as_str()),
                ),
                (
                    "modified_file",
                    document::string(text_of(&modification.file)?),
                ),
                (
                    "modified_crate_dependents",
                    document::strings(dependents.iter().map(String::as_str)),
                ),
                ("allow_dependents", Value::Bool(options.allow_dependents)),
            ]);
        }
        if options.measure == Measure::FreshTree {
            parameters.push(("seed", document::string(options.seed.written(home))));
        }
        parameters.extend([
            ("cargo_color", document::string(options.cargo_color.name())),
            (
                "trial_timeout_seconds",
                Value::from(options.trial_timeout.map_or(0, |limit| limit.get())),
            ),
            (
                "keep_build_directory",
                Value::Bool(options.keep_build_directory),
            ),
            (
                "build_directory",
                document::string(without_home(text_of(&self.builder.layout.build)?, home)),
            ),
            (
                "cargo_arguments",
                Value::Array(
                    options
                        .cargo_arguments
                        .iter()
                        .map(|argument| document::string(without_home(argument, home)))
                        .collect(),
                ),
            ),
        ]);
        Ok(document::object(parameters))
    }

    /// The result, as a JSON document. The home directory of the user is written as a
    /// label wherever a path would show it: a build directory placed there is replayed
    /// once the label is replaced.
    pub(super) fn to_json(&self) -> Result<Value> {
        let outcome = self.outcome;
        let summary = Summary::of(&outcome.trials);
        let trials = outcome
            .trials
            .0
            .iter()
            .map(|trial| trial.to_json(outcome.units))
            .collect();

        let measure = self.builder.options.measure;
        // Each trial of `fresh-tree` builds a tree of its own: the command names the first,
        // and the result says where the others are.
        let measured_tree = match measure {
            Measure::FreshTree => self.builder.layout.fresh_tree(FIRST_TRIAL),
            Measure::Cold | Measure::Incremental | Measure::NoChange => {
                self.builder.layout.main_tree()
            }
        };
        let mut result = vec![
            ("format", document::string(RESULT_FORMAT)),
            ("measure", document::string(measure.name())),
            ("command", document::string(self.replay_command()?)),
            (
                "measured_command",
                document::string(self.builder.command_line_in(&measured_tree, self.home)?),
            ),
        ];
        if measure == Measure::FreshTree {
            result.push((
                "measured_command_tree",
                fresh_trees(self.builder.layout, self.home)?,
            ));
        }
        result.push(("paths_relative_to", document::string(PATH_ANCHOR)));
        // The linker as the result writes it: the home directory a label, as everywhere.
        let hidden =
            |text: &Option<String>| text.as_deref().map(|text| without_home(text, self.home));
        let linker = Linker {
            version: hidden(&self.linker.version),
            program: hidden(&self.linker.program),
            source: self.linker.source.clone(),
        };
        result.extend(self.provenance.to_json(&linker));
        result.extend([
            ("parameters", self.parameters()?),
            (
                "workspace",
                document::object([
                    (
                        "members_total",
                        document::count(self.workspace.members().len()),
                    ),
                    ("members_built", document::count(outcome.members_built)),
                    ("units", document::count(outcome.units)),
                ]),
            ),
            ("trials", Value::Array(trials)),
            (
                "thermal_state",
                document::object([
                    ("before_trials", lines(&outcome.thermal_state.0)),
                    ("after_trials", lines(&outcome.thermal_state.1)),
                ]),
            ),
            (
                "seconds",
                document::object([
                    ("median", document::seconds(summary.median)),
                    ("min", document::seconds(summary.min)),
                    ("max", document::seconds(summary.max)),
                ]),
            ),
        ]);
        Ok(document::object(result))
    }
}

/// Lines read from the system, as they were printed; `null` when they were not read.
fn lines(read: &Option<Vec<String>>) -> Value {
    read.as_ref().map_or(Value::Null, |lines| {
        document::strings(lines.iter().map(String::as_str))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_time::fixture::{described, options};
    use crate::test_support::TemporaryDirectory;

    /// A build directory under the home directory: the trees of `fresh-tree` are written with
    /// the label of the home, never with the home itself.
    #[test]
    fn the_trees_of_fresh_tree_hide_the_home_directory() -> Result<()> {
        let workspace = TemporaryDirectory::create("trees-workspace");
        let home = TemporaryDirectory::create("trees-home");
        let mut asked = options(Measure::FreshTree)?;
        asked.build_directory = Some(home.path().join("builds"));
        let layout = Layout::plan(&described(&workspace)?, workspace.path(), &asked)?;
        let trees = fresh_trees(&layout, Some(home.path()))?;
        let home_text = home.path().display().to_string();
        for key in ["workspace", "target"] {
            let path = trees.get(key).and_then(Value::as_str).unwrap_or_default();
            let expected = Path::new("<home>")
                .join("builds/fresh-tree/fresh/<n>")
                .join(key);
            assert_eq!(Path::new(path), expected, "{path}");
            assert!(!path.contains(&home_text), "{path}");
        }
        Ok(())
    }

    fn summary_of(milliseconds: &[u64]) -> (Duration, Duration, Duration) {
        let trials = Trials(
            milliseconds
                .iter()
                .map(|&duration| Trial {
                    duration: Duration::from_millis(duration),
                    compiled: Compiled::Every,
                    waited_for_cargo: false,
                })
                .collect(),
        );
        let summary = Summary::of(&trials);
        (summary.median, summary.min, summary.max)
    }

    fn milliseconds(median: u64, min: u64, max: u64) -> (Duration, Duration, Duration) {
        (
            Duration::from_millis(median),
            Duration::from_millis(min),
            Duration::from_millis(max),
        )
    }

    #[test]
    fn takes_the_middle_trial_of_an_odd_number() {
        assert_eq!(
            summary_of(&[500, 100, 900, 300, 200]),
            milliseconds(300, 100, 900)
        );
        assert_eq!(summary_of(&[40]), milliseconds(40, 40, 40));
    }

    #[test]
    fn takes_the_mean_of_the_two_middle_trials_of_an_even_number() {
        assert_eq!(
            summary_of(&[400, 100, 300, 200]),
            milliseconds(250, 100, 400)
        );
        assert_eq!(
            summary_of(&[7, 4]),
            (
                Duration::from_micros(5_500),
                Duration::from_millis(4),
                Duration::from_millis(7),
            )
        );
    }

    #[test]
    fn never_reports_the_best_trial_as_the_result() {
        // One fast trial among slow ones does not pull the median down.
        assert_eq!(
            summary_of(&[900, 900, 10, 900, 900]),
            milliseconds(900, 10, 900)
        );
    }

    #[test]
    fn a_trial_that_waited_for_another_cargo_says_it() {
        let written = |waited_for_cargo| {
            Trial {
                duration: Duration::ZERO,
                compiled: Compiled::Every,
                waited_for_cargo,
            }
            .to_json(3)
            .get("waited_for_another_cargo")
            .cloned()
        };
        assert_eq!(written(true), Some(Value::Bool(true)));
        assert_eq!(written(false), None);
    }

    #[test]
    fn stops_at_the_first_trial_that_fails() {
        let mut ran = 0;
        let trials = Trials::run(NonZeroUsize::MIN.saturating_add(2), |index| {
            ran += 1;
            if index == 2 {
                return Err(crate::error::Error::ClockBeforeEpoch);
            }
            Ok(Trial {
                duration: Duration::ZERO,
                compiled: Compiled::Every,
                waited_for_cargo: false,
            })
        });
        assert!(trials.is_err());
        assert_eq!(ran, 2);
    }
}
