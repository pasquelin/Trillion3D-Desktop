//! The result of a measure: its statistics, and the JSON document that carries them with
//! everything needed to replay the measure.

use std::ffi::OsStr;
use std::path::Path;
use std::time::Duration;

use super::builder::Builder;
use super::layout::text_of;
use super::probe::Modification;
use crate::error::{Error, Result};
use crate::json::Value;
use crate::process;
use crate::provenance::Provenance;

/// Identifier and version of the result format. A program that reads a result checks it.
const RESULT_FORMAT: &str = "t3dd.build-time.v1";

/// What follows `cargo` to call the tool from the workspace root, through the alias
/// declared in the Cargo configuration of the workspace. Starts the replay command
/// written in a result.
const TOOL_ARGUMENTS: [&str; 2] = ["xtask", "build-time"];

/// What the paths of a result are relative to, said in the result itself.
const PATH_ANCHOR: &str = "workspace root";

/// One timed build.
#[derive(Debug)]
pub(super) struct Trial {
    /// How long the build took.
    pub(super) duration: Duration,
    /// The units it rebuilt; `None` for a cold build, which builds everything.
    pub(super) rebuilt: Option<Vec<String>>,
}

/// What a measure observed.
#[derive(Debug)]
pub(super) struct Outcome {
    /// The timed builds, in order.
    pub(super) trials: Vec<Trial>,
    /// Number of units of a full build; `None` when the measure does not list them.
    pub(super) units: Option<usize>,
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

impl Summary {
    /// The statistics of `trials`; `None` when there is none.
    fn of(trials: &[Trial]) -> Option<Self> {
        let mut durations: Vec<Duration> = trials.iter().map(|trial| trial.duration).collect();
        durations.sort_unstable();
        let count = durations.len();
        // Of an odd number, the two middle trials are the same one, and their mean is it.
        let upper = *durations.get(count / 2)?;
        let lower = *durations.get(count.checked_sub(1)? / 2)?;
        Some(Self {
            median: (lower + upper) / 2,
            min: *durations.first()?,
            max: *durations.last()?,
        })
    }
}

/// Everything the result of a measure is written from.
pub(super) struct ResultDocument<'a> {
    /// What ran its builds: what the measure was asked to do, and where it worked.
    pub(super) builder: &'a Builder<'a>,
    /// Where and when it ran.
    pub(super) provenance: &'a Provenance,
    /// What the incremental measure modified.
    pub(super) modification: Option<&'a Modification>,
    /// Where the result is written, when it is written to a file.
    pub(super) output: Option<&'a Path>,
    /// Number of members of the workspace.
    pub(super) members: usize,
    /// What the measure observed.
    pub(super) outcome: &'a Outcome,
}

impl ResultDocument<'_> {
    /// The command that replays the measure from the workspace root, every option
    /// spelled out: a replay does not depend on the defaults of the day.
    fn replay_command(&self) -> Result<String> {
        let options = self.builder.options;
        let trials = options.trials.to_string();
        let mut words: Vec<&str> = TOOL_ARGUMENTS.to_vec();
        words.extend([
            options.measure.name(),
            "--trials",
            trials.as_str(),
            "--profile",
            options.profile.as_str(),
        ]);
        if let Some(modification) = self.modification {
            words.extend(["--modified-crate", modification.crate_name.as_str()]);
            if options.allow_dependents {
                words.push("--allow-dependents");
            }
        }
        words.extend(["--build-dir", text_of(&self.builder.layout.build)?]);
        if options.keep_build_directory {
            words.push("--keep-build-dir");
        }
        if let Some(output) = self.output {
            words.extend(["--output", text_of(output)?]);
        }
        if !options.cargo_arguments.is_empty() {
            words.push("--");
            words.extend(options.cargo_arguments.iter().map(String::as_str));
        }
        Ok(process::command_line(
            process::CARGO_PROGRAM.as_ref(),
            words.into_iter().map(OsStr::new),
        ))
    }

    fn parameters(&self) -> Result<Value> {
        let options = self.builder.options;
        let mut parameters = vec![
            ("trials".to_owned(), Value::count(options.trials.get())),
            (
                "profile".to_owned(),
                Value::string(options.profile.as_str()),
            ),
        ];
        if let Some(modification) = self.modification {
            parameters.extend([
                (
                    "modified_crate".to_owned(),
                    Value::string(modification.crate_name.as_str()),
                ),
                (
                    "modified_file".to_owned(),
                    Value::string(text_of(&modification.file)?),
                ),
                (
                    "modified_crate_dependents".to_owned(),
                    Value::strings(modification.dependents.iter().map(String::as_str)),
                ),
            ]);
        }
        parameters.extend([
            (
                "build_directory".to_owned(),
                Value::string(text_of(&self.builder.layout.build)?),
            ),
            (
                "cargo_arguments".to_owned(),
                Value::strings(options.cargo_arguments.iter().map(String::as_str)),
            ),
        ]);
        Ok(Value::Object(parameters))
    }

    /// The result, as a JSON document.
    pub(super) fn to_json(&self) -> Result<Value> {
        // The number of trials is never zero: a measure always has a trial to summarize.
        let summary = Summary::of(&self.outcome.trials).ok_or_else(|| Error::UnexpectedWork {
            build: "measure".to_owned(),
            detail: "it timed no build".to_owned(),
        })?;
        let trials = self
            .outcome
            .trials
            .iter()
            .map(|trial| {
                let mut members = vec![("seconds".to_owned(), Value::seconds(trial.duration))];
                if let Some(rebuilt) = &trial.rebuilt {
                    let rebuilt = Value::strings(rebuilt.iter().map(String::as_str));
                    members.push(("rebuilt_units".to_owned(), rebuilt));
                }
                Value::Object(members)
            })
            .collect();
        let mut workspace = vec![("members".to_owned(), Value::count(self.members))];
        if let Some(units) = self.outcome.units {
            workspace.push(("units".to_owned(), Value::count(units)));
        }

        let mut result = vec![
            ("format".to_owned(), Value::string(RESULT_FORMAT)),
            (
                "measure".to_owned(),
                Value::string(self.builder.options.measure.name()),
            ),
            ("command".to_owned(), Value::string(self.replay_command()?)),
            (
                "measured_command".to_owned(),
                Value::string(self.builder.command_line()?),
            ),
            ("paths_relative_to".to_owned(), Value::string(PATH_ANCHOR)),
        ];
        result.extend(self.provenance.to_json());
        result.extend([
            ("parameters".to_owned(), self.parameters()?),
            ("workspace".to_owned(), Value::Object(workspace)),
            ("trials".to_owned(), Value::Array(trials)),
            (
                "seconds".to_owned(),
                Value::object([
                    ("median", Value::seconds(summary.median)),
                    ("min", Value::seconds(summary.min)),
                    ("max", Value::seconds(summary.max)),
                ]),
            ),
        ]);
        Ok(Value::Object(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary_of(milliseconds: &[u64]) -> Option<(Duration, Duration, Duration)> {
        let trials: Vec<Trial> = milliseconds
            .iter()
            .map(|&duration| Trial {
                duration: Duration::from_millis(duration),
                rebuilt: None,
            })
            .collect();
        Summary::of(&trials).map(|summary| (summary.median, summary.min, summary.max))
    }

    fn milliseconds(median: u64, min: u64, max: u64) -> Option<(Duration, Duration, Duration)> {
        Some((
            Duration::from_millis(median),
            Duration::from_millis(min),
            Duration::from_millis(max),
        ))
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
            Some((
                Duration::from_micros(5_500),
                Duration::from_millis(4),
                Duration::from_millis(7),
            ))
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
    fn has_no_statistics_without_a_trial() {
        assert_eq!(summary_of(&[]), None);
    }
}
