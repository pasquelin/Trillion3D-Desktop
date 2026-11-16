//! The command line of the tool: what it accepts, and its help.

use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::slice;

use crate::build_time::{
    DEFAULT_BUILD_SUBDIRECTORY, DEFAULT_MODIFIED_CRATE, DEFAULT_PROFILE, DEFAULT_TRIALS, Measure,
    Options,
};
use crate::error::{Error, Result};

/// Name of the command that verifies the crate graph.
const CRATE_GRAPH_COMMAND: &str = "crate-graph";

/// Name of the command that measures the build time. The name of a measure follows it.
const BUILD_TIME_COMMAND: &str = "build-time";

/// Name of the command that prints the help.
const HELP_COMMAND: &str = "help";

/// The options that ask for the help, wherever they are written.
const HELP_OPTIONS: [&str; 2] = ["--help", "-h"];

/// What separates the options of the tool from the arguments passed on to Cargo.
const CARGO_ARGUMENTS_SEPARATOR: &str = "--";

/// The default number of trials, checked when the tool is compiled: a default of zero
/// does not build.
const DEFAULT_TRIAL_COUNT: NonZeroUsize = match NonZeroUsize::new(DEFAULT_TRIALS) {
    Some(trials) => trials,
    None => panic!("the default number of trials must be at least 1"),
};

/// What the tool is asked to do.
#[derive(Debug)]
pub enum Invocation {
    /// Print the help.
    Help,
    /// Verify the layers and the absence of cycles in the crate graph.
    CrateGraph,
    /// Run a build-time measure.
    BuildTime(Options),
}

/// The help of the tool.
pub fn usage() -> String {
    format!(
        "Workspace tooling. Every command runs without interaction and answers in JSON on\n\
         standard output; progress and errors go to standard error.\n\
         \n\
         Usage:\n\
         \x20 cargo xtask {BUILD_TIME_COMMAND} <{measures}> [options] [-- <cargo build arguments>]\n\
         \x20 cargo xtask {CRATE_GRAPH_COMMAND}\n\
         \x20 cargo xtask {HELP_COMMAND}\n\
         \n\
         {BUILD_TIME_COMMAND}: times `cargo build` on a copy of the workspace, never on the\n\
         working tree, and reports the median of the trials.\n\
         \x20 cold           each trial starts from an empty build directory\n\
         \x20 incremental    each trial follows a one-line change in a leaf crate\n\
         \x20 no-change      each trial follows a build, with nothing changed\n\
         \n\
         Options of {BUILD_TIME_COMMAND}:\n\
         \x20 --trials <N>             number of timed builds [default: {DEFAULT_TRIALS}]\n\
         \x20 --profile <NAME>         Cargo profile of the measured build [default: {DEFAULT_PROFILE}]\n\
         \x20 --modified-crate <NAME>  crate changed before each incremental trial\n\
         \x20                          [default: {DEFAULT_MODIFIED_CRATE}]\n\
         \x20 --allow-dependents       accept a modified crate that other crates depend on\n\
         \x20 --build-dir <DIR>        where the measure copies and builds the workspace\n\
         \x20                          [default: <target directory>/{DEFAULT_BUILD_SUBDIRECTORY}]\n\
         \x20 --keep-build-dir         keep the directory of the measure when it ends\n\
         \x20 --output <FILE>          write the result to a file instead of standard output\n\
         \n\
         {CRATE_GRAPH_COMMAND}: fails if a crate depends on a higher layer, if crates depend on one\n\
         another in a circle, or if the declarations of the layers disagree.\n\
         \n\
         Exit status: 0 on success, 1 on failure, 2 on a command line that is not understood.\n",
        measures = measure_names("|"),
    )
}

/// The names of every measure, in the order of the help, joined by `separator`.
fn measure_names(separator: &str) -> String {
    Measure::ALL.map(Measure::name).join(separator)
}

/// Reads the arguments of the tool, without the name of the program.
pub fn parse(arguments: &[String]) -> Result<Invocation> {
    // Asking for help wins over the rest of the line, up to what is passed on to Cargo.
    let asks_for_help = arguments
        .iter()
        .take_while(|argument| *argument != CARGO_ARGUMENTS_SEPARATOR)
        .any(|argument| HELP_OPTIONS.contains(&argument.as_str()));
    if asks_for_help {
        return Ok(Invocation::Help);
    }
    let mut arguments = arguments.iter();
    match arguments.next().map(String::as_str) {
        None => Err(Error::Usage(format!(
            "no command given. Run `cargo xtask {HELP_COMMAND}`"
        ))),
        Some(HELP_COMMAND) => Ok(Invocation::Help),
        Some(CRATE_GRAPH_COMMAND) => match arguments.next() {
            None => Ok(Invocation::CrateGraph),
            Some(extra) => Err(Error::Usage(format!(
                "`{CRATE_GRAPH_COMMAND}` takes no argument, and `{extra}` was given"
            ))),
        },
        Some(BUILD_TIME_COMMAND) => build_time(arguments).map(Invocation::BuildTime),
        Some(other) => Err(Error::Usage(format!(
            "unknown command `{other}`. Run `cargo xtask {HELP_COMMAND}`"
        ))),
    }
}

fn build_time(mut arguments: slice::Iter<'_, String>) -> Result<Options> {
    let name = arguments.next().ok_or_else(|| {
        Error::Usage(format!(
            "`{BUILD_TIME_COMMAND}` needs the name of a measure: {}",
            measure_names(", ")
        ))
    })?;
    let measure = Measure::ALL
        .into_iter()
        .find(|measure| measure.name() == name)
        .ok_or_else(|| {
            Error::Usage(format!(
                "unknown measure `{name}`: choose among {}",
                measure_names(", ")
            ))
        })?;

    let mut trials = None;
    let mut profile = None;
    let mut modified_crate = None;
    let mut build_directory = None;
    let mut output = None;
    let mut allow_dependents = None;
    let mut keep_build_directory = None;
    let mut cargo_arguments = Vec::new();
    while let Some(argument) = arguments.next() {
        if argument == CARGO_ARGUMENTS_SEPARATOR {
            cargo_arguments = arguments.by_ref().cloned().collect();
            break;
        }
        // An option is written `--name value` or `--name=value`.
        let (name, inline) = match argument.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (argument.as_str(), None),
        };
        let mut value = || match inline {
            Some(value) => Ok(value.to_owned()),
            None => arguments
                .next()
                .cloned()
                .ok_or_else(|| Error::Usage(format!("`{name}` needs a value"))),
        };
        match name {
            "--trials" => set(&mut trials, name, parse_trials(&value()?)?)?,
            "--profile" => set(&mut profile, name, value()?)?,
            "--modified-crate" => set(&mut modified_crate, name, value()?)?,
            "--build-dir" => set(&mut build_directory, name, PathBuf::from(value()?))?,
            "--output" => set(&mut output, name, PathBuf::from(value()?))?,
            "--allow-dependents" => set(&mut allow_dependents, name, flag(name, inline)?)?,
            "--keep-build-dir" => set(&mut keep_build_directory, name, flag(name, inline)?)?,
            _ => {
                return Err(Error::Usage(format!(
                    "unknown option `{name}` for `{BUILD_TIME_COMMAND}`. Arguments for the \
                     measured build go after `{CARGO_ARGUMENTS_SEPARATOR}`"
                )));
            }
        }
    }

    if measure != Measure::Incremental {
        for (given, name) in [
            (modified_crate.is_some(), "--modified-crate"),
            (allow_dependents.is_some(), "--allow-dependents"),
        ] {
            if given {
                return Err(Error::Usage(format!(
                    "`{name}` only applies to `{BUILD_TIME_COMMAND} {}`",
                    Measure::Incremental.name()
                )));
            }
        }
    }
    Ok(Options {
        measure,
        trials: trials.unwrap_or(DEFAULT_TRIAL_COUNT),
        profile: profile.unwrap_or_else(|| DEFAULT_PROFILE.to_owned()),
        modified_crate: modified_crate.unwrap_or_else(|| DEFAULT_MODIFIED_CRATE.to_owned()),
        allow_dependents: allow_dependents.unwrap_or(false),
        build_directory,
        keep_build_directory: keep_build_directory.unwrap_or(false),
        output,
        cargo_arguments,
    })
}

/// Records the value of an option, which may be given once.
fn set<T>(slot: &mut Option<T>, name: &str, value: T) -> Result<()> {
    if slot.replace(value).is_some() {
        return Err(Error::Usage(format!("`{name}` is given twice")));
    }
    Ok(())
}

/// The value of an option that takes none: it is on as soon as it is written.
fn flag(name: &str, inline: Option<&str>) -> Result<bool> {
    match inline {
        None => Ok(true),
        Some(_) => Err(Error::Usage(format!("`{name}` takes no value"))),
    }
}

fn parse_trials(text: &str) -> Result<NonZeroUsize> {
    text.parse().map_err(|_| {
        Error::Usage(format!(
            "--trials must be a whole number, at least 1: `{text}` is not"
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    fn options(line: &str) -> Result<Options> {
        match parse(&words(line))? {
            Invocation::BuildTime(options) => Ok(options),
            other => Err(Error::Usage(format!(
                "expected a build-time invocation, got {other:?}"
            ))),
        }
    }

    fn is_usage_error(line: &str) -> bool {
        matches!(parse(&words(line)), Err(Error::Usage(_)))
    }

    #[test]
    fn applies_the_defaults() -> Result<()> {
        let options = options("build-time cold")?;
        assert_eq!(options.measure, Measure::Cold);
        assert_eq!(options.trials.get(), DEFAULT_TRIALS);
        assert_eq!(options.profile, DEFAULT_PROFILE);
        assert_eq!(options.modified_crate, DEFAULT_MODIFIED_CRATE);
        assert_eq!(options.build_directory, None);
        assert_eq!(options.output, None);
        assert!(!options.allow_dependents && !options.keep_build_directory);
        assert!(options.cargo_arguments.is_empty());
        Ok(())
    }

    #[test]
    fn reads_every_option_in_both_spellings() -> Result<()> {
        let options = options(
            "build-time incremental --trials 3 --profile=release --modified-crate t3dd_base \
             --allow-dependents --build-dir=/tmp/b --keep-build-dir --output out.json \
             -- --config a=1 --trials",
        )?;
        assert_eq!(options.measure, Measure::Incremental);
        assert_eq!(options.trials.get(), 3);
        assert_eq!(options.profile, "release");
        assert_eq!(options.modified_crate, "t3dd_base");
        assert_eq!(options.build_directory, Some(PathBuf::from("/tmp/b")));
        assert_eq!(options.output, Some(PathBuf::from("out.json")));
        assert!(options.allow_dependents && options.keep_build_directory);
        assert_eq!(options.cargo_arguments, ["--config", "a=1", "--trials"]);
        Ok(())
    }

    #[test]
    fn reads_the_other_commands() -> Result<()> {
        assert!(matches!(
            parse(&words("crate-graph"))?,
            Invocation::CrateGraph
        ));
        for help in [
            "help",
            "--help",
            "-h",
            "build-time --help",
            "build-time cold -h",
            "crate-graph --help",
        ] {
            assert!(matches!(parse(&words(help))?, Invocation::Help), "{help}");
        }
        // After the separator, `--help` belongs to the measured build.
        let options = options("build-time no-change -- --help")?;
        assert_eq!(options.measure, Measure::NoChange);
        assert_eq!(options.cargo_arguments, ["--help"]);
        Ok(())
    }

    #[test]
    fn refuses_what_it_does_not_understand() {
        for line in [
            "",
            "measure",
            "crate-graph now",
            "build-time",
            "build-time warm",
            "build-time cold --trials",
            "build-time cold --trials 0",
            "build-time cold --trials -1",
            "build-time cold --trials five",
            "build-time cold --trials 2 --trials 3",
            "build-time cold --jobs 2",
            "build-time cold extra",
            "build-time cold --keep-build-dir=yes",
            "build-time cold --modified-crate t3dd_base",
            "build-time no-change --allow-dependents",
        ] {
            assert!(is_usage_error(line), "`{line}` should be refused");
        }
    }

    #[test]
    fn documents_every_measure_and_default() {
        let usage = usage();
        for measure in Measure::ALL {
            assert!(usage.contains(measure.name()), "{}", measure.name());
        }
        for default in [
            DEFAULT_PROFILE,
            DEFAULT_MODIFIED_CRATE,
            DEFAULT_BUILD_SUBDIRECTORY,
        ] {
            assert!(usage.contains(default), "{default}");
        }
        assert!(usage.contains(&format!("[default: {DEFAULT_TRIALS}]")));
    }
}
