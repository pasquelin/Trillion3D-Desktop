//! The command line of the tool: what it accepts, its help, and the command line that
//! asks for a measure again. Every name a user types is written once, here.

use std::ffi::OsStr;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::slice;

use crate::build_time::{
    DEFAULT_BUILD_SUBDIRECTORY, DEFAULT_MODIFIED_CRATE, DEFAULT_PROFILE, DEFAULT_TRIALS, Measure,
    Options,
};
use crate::crate_graph::platform_features::PLATFORMS;
use crate::error::{EXIT_FAILURE, EXIT_USAGE, Error, Result};
use crate::features::{PHONE_TARGETS, WEB_TARGET};
use crate::process;
use crate::provenance::{HOME_LABEL, without_home};

/// What follows `cargo` to call the tool: the alias the Cargo configuration of the
/// workspace declares.
pub const TOOL_ALIAS: &str = "xtask";

/// Name of the command that verifies the crate graph.
pub const CRATE_GRAPH_COMMAND: &str = "crate-graph";

/// Name of the command that measures the build time. The name of a measure follows it.
pub const BUILD_TIME_COMMAND: &str = "build-time";

/// Name of the command that prints the features permitted on a system
/// (`dev.features.list`).
pub const FEATURES_LIST_COMMAND: &str = "features-list";

/// Name of the command that compiles crates for targets the machine does not run
/// (`dev.target.check`). The name of a selection follows it.
pub const TARGET_CHECK_COMMAND: &str = "target-check";

/// Name of the command that prints the help.
pub const HELP_COMMAND: &str = "help";

/// Option of `features-list` that names the system.
const PLATFORM_OPTION: &str = "--platform";

/// The selection of `target-check` that compiles the crates of the foundation for the
/// phone targets.
const SOCLE_SELECTION: &str = "socle";

/// The selection of `target-check` that compiles and analyses the crates the web target
/// compiles.
const WEB_SELECTION: &str = "web";

/// The options that ask for the help, as the first argument or in the place of an option.
const HELP_OPTIONS: [&str; 2] = ["--help", "-h"];

/// What separates the options of the tool from the arguments passed on to Cargo.
const CARGO_ARGUMENTS_SEPARATOR: &str = "--";

/// What separates the name of an option from its value when both are one argument.
const INLINE_VALUE_SEPARATOR: char = '=';

/// What starts an option, and what a value given as the next argument may not start with.
const OPTION_PREFIX: char = '-';

/// Option that sets the number of trials.
pub const TRIALS_OPTION: &str = "--trials";

/// Option that sets the Cargo profile of the measured build.
pub const PROFILE_OPTION: &str = "--profile";

/// Option that names the crate the incremental measure modifies.
pub const MODIFIED_CRATE_OPTION: &str = "--modified-crate";

/// Option that accepts a modified crate other crates depend on.
pub const ALLOW_DEPENDENTS_OPTION: &str = "--allow-dependents";

/// Option that sets where a measure works.
pub const BUILD_DIR_OPTION: &str = "--build-dir";

/// Option that keeps the directory of a measure when it ends.
pub const KEEP_BUILD_DIR_OPTION: &str = "--keep-build-dir";

/// Option that writes the result to a file.
pub const OUTPUT_OPTION: &str = "--output";

/// Width of the column of measure and option names in the help.
const HELP_NAME_COLUMN: usize = 25;

/// What the tool is asked to do.
#[derive(Debug)]
pub enum Invocation {
    /// Print the help.
    Help,
    /// Verify the rules of the crate graph.
    CrateGraph,
    /// Run a build-time measure.
    BuildTime(Options),
    /// Print the features permitted on a system.
    FeaturesList {
        /// The system, among the platforms of the project.
        platform: String,
    },
    /// Compile a selection of crates for the targets the machine does not run.
    TargetCheck {
        /// The selection: the crates of the web target when true, the crates of the
        /// foundation otherwise.
        web: bool,
    },
}

/// The help of the tool.
pub fn usage() -> String {
    // One row of the help: a name in its column, then what it does. A row with no name
    // continues the one above.
    let row = |name: &str, text: &str| format!("  {name:<HELP_NAME_COLUMN$}{text}\n");
    let measures_help = Measure::ALL
        .map(|measure| row(measure.name(), measure_summary(measure)))
        .concat();
    let options = [
        row(
            &format!("{TRIALS_OPTION} <N>"),
            &format!("number of timed builds [default: {DEFAULT_TRIALS}]"),
        ),
        row(
            &format!("{PROFILE_OPTION} <NAME>"),
            &format!("Cargo profile of the measured build [default: {DEFAULT_PROFILE}]"),
        ),
        row(
            &format!("{MODIFIED_CRATE_OPTION} <NAME>"),
            "crate changed before each incremental trial",
        ),
        row("", &format!("[default: {DEFAULT_MODIFIED_CRATE}]")),
        row(
            ALLOW_DEPENDENTS_OPTION,
            "accept a modified crate that other crates depend on",
        ),
        row(
            &format!("{BUILD_DIR_OPTION} <DIR>"),
            "where the measure copies and builds the workspace",
        ),
        row(
            "",
            &format!("[default: <target directory>/{DEFAULT_BUILD_SUBDIRECTORY}]"),
        ),
        row(
            KEEP_BUILD_DIR_OPTION,
            "keep the directory of the measure when it ends",
        ),
        row(
            &format!("{OUTPUT_OPTION} <FILE>"),
            "write the result to a file instead of standard output",
        ),
    ]
    .concat();
    format!(
        "Workspace tooling. Every command runs without interaction. The measures and the\n\
         check answer in JSON on standard output, the help in text; progress and errors go\n\
         to standard error.\n\
         \n\
         Usage:\n\
         \x20 cargo {TOOL_ALIAS} {BUILD_TIME_COMMAND} <{measures}> [options] [{CARGO_ARGUMENTS_SEPARATOR} <cargo build arguments>]\n\
         \x20 cargo {TOOL_ALIAS} {CRATE_GRAPH_COMMAND}\n\
         \x20 cargo {TOOL_ALIAS} {FEATURES_LIST_COMMAND} [{PLATFORM_OPTION} <{platforms}>]\n\
         \x20 cargo {TOOL_ALIAS} {TARGET_CHECK_COMMAND} <{SOCLE_SELECTION}|{WEB_SELECTION}>\n\
         \x20 cargo {TOOL_ALIAS} {HELP_COMMAND}\n\
         \n\
         {BUILD_TIME_COMMAND}: times `cargo build` on a copy of the workspace, never on the\n\
         working tree, and reports the median of the trials.\n\
         {measures_help}\
         \n\
         Options of {BUILD_TIME_COMMAND}:\n\
         {options}\
         \n\
         A value that starts with `{OPTION_PREFIX}` is written `<option>{INLINE_VALUE_SEPARATOR}<value>`.\n\
         \n\
         {CRATE_GRAPH_COMMAND}: fails if a crate depends on a higher layer, if crates depend on one\n\
         another in a circle, if the declarations of the layers disagree, or if the workspace\n\
         takes a crate from a path where no member lives: by a dependency, a `[patch]` or a\n\
         `[replace]`. It also checks what the manifests declare about modules and the\n\
         foundation, the features tied to a platform, the dependencies the maintainer refuses\n\
         or reserves, that a design cites each entry of `[workspace.dependencies]`, the graph\n\
         of each game, the `paths` key of the configuration of Cargo, and one stable compiler.\n\
         Each violation has a stable `kind` and its `fields`.\n\
         \n\
         {FEATURES_LIST_COMMAND}: prints, as one `--features=` argument, every feature permitted\n\
         on a system [default: this one]: every feature, but those a manifest ties to other\n\
         systems and those that turn such a feature on.\n\
         \n\
         {TARGET_CHECK_COMMAND} {SOCLE_SELECTION}: compiles the crates of `kind = \"socle\"` for {phones}.\n\
         {TARGET_CHECK_COMMAND} {WEB_SELECTION}: compiles for {WEB_TARGET} the crates marked `web-target = true`,\n\
         then analyses them with `tools/clippy-web/clippy.toml`. A target that is not installed\n\
         is said, and refused, before anything is compiled.\n\
         \n\
         Exit status: 0 on success, {EXIT_FAILURE} on failure, {EXIT_USAGE} on a command line that is not understood.\n",
        measures = measure_names("|"),
        platforms = PLATFORMS.join("|"),
        phones = PHONE_TARGETS.join(" and "),
    )
}

/// What a measure does, for the help.
fn measure_summary(measure: Measure) -> &'static str {
    match measure {
        Measure::Cold => "each trial starts from an empty build directory",
        Measure::Incremental => "each trial follows a one-line change in a leaf crate",
        Measure::NoChange => "each trial follows a build, with nothing changed",
    }
}

/// The names of every measure, in the order of the help, joined by `separator`.
fn measure_names(separator: &str) -> String {
    Measure::ALL.map(Measure::name).join(separator)
}

/// Whether an argument asks for the help.
fn is_help(argument: &str) -> bool {
    HELP_OPTIONS.contains(&argument)
}

/// The advice that ends a refused command line.
fn see_help() -> String {
    format!("Run `cargo {TOOL_ALIAS} {HELP_COMMAND}`")
}

/// The advice that ends a refused argument of `build-time`.
fn cargo_arguments_hint() -> String {
    format!("Arguments for the measured build go after `{CARGO_ARGUMENTS_SEPARATOR}`")
}

/// Reads the arguments of the tool, without the name of the program.
///
/// The help is asked for by the first argument, or by a help option where an option of a
/// known command may stand; anywhere else, it is an argument like another.
pub fn parse(arguments: &[String]) -> Result<Invocation> {
    let mut arguments = arguments.iter();
    match arguments.next().map(String::as_str) {
        None => Err(Error::Usage(format!("no command given. {}", see_help()))),
        Some(first) if first == HELP_COMMAND || is_help(first) => match arguments.next() {
            None => Ok(Invocation::Help),
            Some(extra) => Err(Error::Usage(format!(
                "`{first}` takes no argument, and `{extra}` was given"
            ))),
        },
        Some(CRATE_GRAPH_COMMAND) => match arguments.next().map(String::as_str) {
            None => Ok(Invocation::CrateGraph),
            Some(help) if is_help(help) => Ok(Invocation::Help),
            Some(extra) => Err(Error::Usage(format!(
                "`{CRATE_GRAPH_COMMAND}` takes no argument, and `{extra}` was given"
            ))),
        },
        Some(BUILD_TIME_COMMAND) => build_time(arguments),
        Some(FEATURES_LIST_COMMAND) => features_list(arguments.as_slice()),
        Some(TARGET_CHECK_COMMAND) => target_check(arguments.as_slice()),
        Some(other) => Err(Error::Usage(format!(
            "unknown command `{other}`. {}",
            see_help()
        ))),
    }
}

/// Whether a help option stands among `arguments`, where only options and names stand.
fn asks_for_help(arguments: &[String]) -> bool {
    arguments.iter().any(|argument| is_help(argument))
}

fn target_check(arguments: &[String]) -> Result<Invocation> {
    if asks_for_help(arguments) {
        return Ok(Invocation::Help);
    }
    match arguments {
        [selection] if selection == SOCLE_SELECTION => Ok(Invocation::TargetCheck { web: false }),
        [selection] if selection == WEB_SELECTION => Ok(Invocation::TargetCheck { web: true }),
        _ => Err(Error::Usage(format!(
            "`{TARGET_CHECK_COMMAND}` takes one argument, `{SOCLE_SELECTION}` or \
             `{WEB_SELECTION}`"
        ))),
    }
}

fn features_list(arguments: &[String]) -> Result<Invocation> {
    if asks_for_help(arguments) {
        return Ok(Invocation::Help);
    }
    let not_understood = || {
        Error::Usage(format!(
            "`{FEATURES_LIST_COMMAND}` takes `{PLATFORM_OPTION} <{}>` at most",
            PLATFORMS.join("|")
        ))
    };
    let platform = match arguments {
        [] => current_platform().map(str::to_owned).ok_or_else(|| {
            Error::Usage(format!(
                "this system is none of {}: name one with `{PLATFORM_OPTION}`",
                PLATFORMS.join(", ")
            ))
        })?,
        [option, value] if option == PLATFORM_OPTION => value.clone(),
        [option] => option
            .strip_prefix(PLATFORM_OPTION)
            .and_then(|rest| rest.strip_prefix(INLINE_VALUE_SEPARATOR))
            .map(str::to_owned)
            .ok_or_else(not_understood)?,
        _ => return Err(not_understood()),
    };
    if !PLATFORMS.contains(&platform.as_str()) {
        return Err(Error::Usage(format!(
            "unknown platform `{platform}`: choose among {}",
            PLATFORMS.join(", ")
        )));
    }
    Ok(Invocation::FeaturesList { platform })
}

/// The system the tool runs on, as the marks of features name it.
fn current_platform() -> Option<&'static str> {
    PLATFORMS
        .into_iter()
        .find(|platform| *platform == std::env::consts::OS)
}

fn build_time(mut arguments: slice::Iter<'_, String>) -> Result<Invocation> {
    let name = arguments.next().ok_or_else(|| {
        Error::Usage(format!(
            "`{BUILD_TIME_COMMAND}` needs the name of a measure: {}",
            measure_names(", ")
        ))
    })?;
    if is_help(name) {
        return Ok(Invocation::Help);
    }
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
        if is_help(argument) {
            return Ok(Invocation::Help);
        }
        if !argument.starts_with(OPTION_PREFIX) {
            return Err(Error::Usage(format!(
                "unexpected argument `{argument}` for `{BUILD_TIME_COMMAND} {name}`. {}",
                cargo_arguments_hint()
            )));
        }
        // An option is written `--name value` or `--name=value`.
        let (option, inline) = match argument.split_once(INLINE_VALUE_SEPARATOR) {
            Some((option, value)) => (option, Some(value)),
            None => (argument.as_str(), None),
        };
        let mut value = || value_of(option, inline, &mut arguments);
        match option {
            TRIALS_OPTION => set(&mut trials, option, parse_trials(value()?)?)?,
            PROFILE_OPTION => set(&mut profile, option, value()?.to_owned())?,
            MODIFIED_CRATE_OPTION => set(&mut modified_crate, option, value()?.to_owned())?,
            BUILD_DIR_OPTION => set(&mut build_directory, option, path_of(option, value()?)?)?,
            OUTPUT_OPTION => set(&mut output, option, path_of(option, value()?)?)?,
            ALLOW_DEPENDENTS_OPTION => set(&mut allow_dependents, option, flag(option, inline)?)?,
            KEEP_BUILD_DIR_OPTION => {
                set(&mut keep_build_directory, option, flag(option, inline)?)?;
            }
            _ => {
                return Err(Error::Usage(format!(
                    "unknown option `{option}` for `{BUILD_TIME_COMMAND}`. {}",
                    cargo_arguments_hint()
                )));
            }
        }
    }

    if measure != Measure::Incremental {
        for (given, option) in [
            (modified_crate.is_some(), MODIFIED_CRATE_OPTION),
            (allow_dependents.is_some(), ALLOW_DEPENDENTS_OPTION),
        ] {
            if given {
                return Err(Error::Usage(format!(
                    "`{option}` only applies to `{BUILD_TIME_COMMAND} {}`",
                    Measure::Incremental.name()
                )));
            }
        }
    }
    Ok(Invocation::BuildTime(Options {
        measure,
        trials: trials.unwrap_or(DEFAULT_TRIALS),
        profile: profile.unwrap_or_else(|| DEFAULT_PROFILE.to_owned()),
        modified_crate: modified_crate.unwrap_or_else(|| DEFAULT_MODIFIED_CRATE.to_owned()),
        allow_dependents: allow_dependents.unwrap_or(false),
        build_directory,
        keep_build_directory: keep_build_directory.unwrap_or(false),
        output,
        cargo_arguments,
    }))
}

/// The value of `option`: the one written after it with `=`, or the next argument.
///
/// A value is never empty. The next argument is not taken as the value when it starts like
/// an option: `--output --release` is a forgotten value, not a file named `--release`.
fn value_of<'a>(
    option: &str,
    inline: Option<&'a str>,
    arguments: &mut slice::Iter<'a, String>,
) -> Result<&'a str> {
    let value = match inline {
        Some(value) => value,
        None => match arguments.next() {
            None => return Err(Error::Usage(format!("`{option}` needs a value"))),
            Some(next) if next.starts_with(OPTION_PREFIX) => {
                return Err(Error::Usage(format!(
                    "`{option}` needs a value, and `{next}` is not taken as one: write \
                     `{option}{INLINE_VALUE_SEPARATOR}{next}` for a value that starts with \
                     `{OPTION_PREFIX}`"
                )));
            }
            Some(next) => next.as_str(),
        },
    };
    if value.is_empty() {
        return Err(Error::Usage(format!(
            "`{option}` needs a value that is not empty"
        )));
    }
    Ok(value)
}

/// The path an option names. A path that holds the label a result writes for the home
/// directory is refused: it comes from a published command, where the label stands for a
/// directory the user must write back.
fn path_of(option: &str, value: &str) -> Result<PathBuf> {
    if value.contains(HOME_LABEL) {
        return Err(Error::Usage(format!(
            "`{option}` names `{value}`: replace `{HOME_LABEL}` with your home directory"
        )));
    }
    Ok(PathBuf::from(value))
}

/// Records the value of an option, which may be given once.
fn set<T>(slot: &mut Option<T>, option: &str, value: T) -> Result<()> {
    if slot.replace(value).is_some() {
        return Err(Error::Usage(format!("`{option}` is given twice")));
    }
    Ok(())
}

/// The value of an option that takes none: it is on as soon as it is written.
fn flag(option: &str, inline: Option<&str>) -> Result<bool> {
    match inline {
        None => Ok(true),
        Some(_) => Err(Error::Usage(format!("`{option}` takes no value"))),
    }
}

fn parse_trials(text: &str) -> Result<NonZeroUsize> {
    text.parse().map_err(|_| {
        Error::Usage(format!(
            "{TRIALS_OPTION} must be a whole number, at least 1: `{text}` is not"
        ))
    })
}

/// The command that asks for the measure `options` describe, from the workspace root,
/// every option spelled out: a replay does not depend on the defaults of the day. The
/// build directory is `build_directory`, as seen from the root, whatever `options` say.
///
/// Every option that takes a value is written as one word, `--name=value`: a value that
/// starts like an option is read back as a value. The home directory `home` is written as
/// a label in each word, before the word is quoted: the label is then quoted with it. The
/// output file is left out: it does not change what is measured, and a replay that wrote
/// to it would overwrite the result it replays.
pub fn replay_command(options: &Options, build_directory: &str, home: Option<&Path>) -> String {
    let valued = |option: &str, value: &str| format!("{option}{INLINE_VALUE_SEPARATOR}{value}");
    let mut words = vec![
        TOOL_ALIAS.to_owned(),
        BUILD_TIME_COMMAND.to_owned(),
        options.measure.name().to_owned(),
        valued(TRIALS_OPTION, &options.trials.to_string()),
        valued(PROFILE_OPTION, &options.profile),
    ];
    if options.measure == Measure::Incremental {
        words.push(valued(MODIFIED_CRATE_OPTION, &options.modified_crate));
        if options.allow_dependents {
            words.push(ALLOW_DEPENDENTS_OPTION.to_owned());
        }
    }
    words.push(valued(BUILD_DIR_OPTION, build_directory));
    if options.keep_build_directory {
        words.push(KEEP_BUILD_DIR_OPTION.to_owned());
    }
    if !options.cargo_arguments.is_empty() {
        words.push(CARGO_ARGUMENTS_SEPARATOR.to_owned());
        words.extend(options.cargo_arguments.iter().cloned());
    }
    let words: Vec<String> = words.iter().map(|word| without_home(word, home)).collect();
    process::command_line(
        process::CARGO_PROGRAM.as_ref(),
        words.iter().map(OsStr::new),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::shell_words;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    fn options_of(arguments: &[String]) -> Result<Options> {
        match parse(arguments)? {
            Invocation::BuildTime(options) => Ok(options),
            other => Err(Error::Usage(format!(
                "expected a build-time invocation, got {other:?}"
            ))),
        }
    }

    fn options(line: &str) -> Result<Options> {
        options_of(&words(line))
    }

    fn is_usage_error(arguments: &[String]) -> bool {
        matches!(parse(arguments), Err(Error::Usage(_)))
    }

    #[test]
    fn applies_the_defaults() -> Result<()> {
        let options = options("build-time cold")?;
        assert_eq!(options.measure, Measure::Cold);
        assert_eq!(options.trials, DEFAULT_TRIALS);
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
        let given = options(
            "build-time incremental --trials 3 --profile=release --modified-crate t3dd_base \
             --allow-dependents --build-dir=/tmp/b --keep-build-dir --output out.json \
             -- --config a=1 --trials",
        )?;
        assert_eq!(given.measure, Measure::Incremental);
        assert_eq!(given.trials.get(), 3);
        assert_eq!(given.profile, "release");
        assert_eq!(given.modified_crate, "t3dd_base");
        assert_eq!(given.build_directory, Some(PathBuf::from("/tmp/b")));
        assert_eq!(given.output, Some(PathBuf::from("out.json")));
        assert!(given.allow_dependents && given.keep_build_directory);
        assert_eq!(given.cargo_arguments, ["--config", "a=1", "--trials"]);
        // A value that starts like an option is given after `=`.
        let dashed = options("build-time cold --output=--out.json --build-dir=-b")?;
        assert_eq!(dashed.output, Some(PathBuf::from("--out.json")));
        assert_eq!(dashed.build_directory, Some(PathBuf::from("-b")));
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
            "build-time cold --trials 2 --help",
            "crate-graph --help",
            "features-list --help",
            "target-check -h",
            "target-check web --help",
        ] {
            assert!(matches!(parse(&words(help))?, Invocation::Help), "{help}");
        }
        assert!(matches!(
            parse(&words("features-list --platform linux"))?,
            Invocation::FeaturesList { platform } if platform == "linux"
        ));
        assert!(matches!(
            parse(&words("features-list --platform=windows"))?,
            Invocation::FeaturesList { platform } if platform == "windows"
        ));
        assert!(matches!(
            parse(&words("target-check web"))?,
            Invocation::TargetCheck { web: true }
        ));
        assert!(matches!(
            parse(&words("target-check socle"))?,
            Invocation::TargetCheck { web: false }
        ));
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
            "bogus --help",
            "help build-time",
            "--help extra",
            "crate-graph now",
            "build-time",
            "build-time warm",
            "build-time warm --help",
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
            // A value that is missing is not taken from what follows.
            "build-time cold --output -- --release",
            "build-time cold --profile --keep-build-dir",
            "build-time cold --output -h",
            "build-time cold --build-dir --trials 2",
            // A value is never empty.
            "build-time cold --output=",
            "build-time cold --profile=",
            "build-time cold --build-dir=",
            "build-time incremental --modified-crate=",
            // A path copied from a result, with the label of the home directory left in.
            "build-time cold --build-dir=<home>/b",
            "build-time cold --output <home>/r.json",
            "features-list --platform beos",
            "features-list --platform",
            "features-list --platform=",
            "features-list linux",
            "target-check",
            "target-check phone",
            "target-check web socle",
        ] {
            assert!(is_usage_error(&words(line)), "`{line}` should be refused");
        }
        let empty = ["build-time", "cold", "--output", ""].map(str::to_owned);
        assert!(is_usage_error(&empty));
    }

    #[test]
    fn reports_a_stray_word_as_an_unexpected_argument() {
        match parse(&words("build-time cold extra")) {
            Err(Error::Usage(message)) => {
                assert!(
                    message.starts_with("unexpected argument `extra`"),
                    "{message}"
                );
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn documents_every_option_measure_and_default() {
        let usage = usage();
        for name in [
            CRATE_GRAPH_COMMAND,
            FEATURES_LIST_COMMAND,
            TARGET_CHECK_COMMAND,
            PLATFORM_OPTION,
            SOCLE_SELECTION,
            WEB_SELECTION,
            WEB_TARGET,
        ]
        .into_iter()
        .chain(PLATFORMS)
        .chain(PHONE_TARGETS)
        {
            assert!(usage.contains(name), "{name}");
        }
        // The help says that it alone answers in text.
        assert!(usage.contains("the help in text"), "{usage}");
        for measure in Measure::ALL {
            assert!(usage.contains(measure.name()), "{}", measure.name());
        }
        for option in [
            TRIALS_OPTION,
            PROFILE_OPTION,
            MODIFIED_CRATE_OPTION,
            ALLOW_DEPENDENTS_OPTION,
            BUILD_DIR_OPTION,
            KEEP_BUILD_DIR_OPTION,
            OUTPUT_OPTION,
        ] {
            assert!(usage.contains(option), "{option}");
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

    #[test]
    fn the_replay_command_asks_for_the_same_measure() -> Result<()> {
        for line in [
            "build-time cold",
            "build-time no-change --trials 7 --profile release --keep-build-dir",
            "build-time incremental --modified-crate t3dd_base --allow-dependents \
             --build-dir measures --output result.json -- --package t3dd_base --config a=1",
        ] {
            let mut asked = options(line)?;
            for build_directory in ["target/it's measured", "-m", "--m"] {
                // Given or left to its default, the build directory of the measure is the
                // one the replay names.
                for given in [Some(PathBuf::from(build_directory)), None] {
                    asked.build_directory = given;
                    let replay = replay_command(&asked, build_directory, None);
                    let words = shell_words(&replay);
                    assert_eq!(
                        words.get(..2),
                        Some(&[process::CARGO_PROGRAM.to_owned(), TOOL_ALIAS.to_owned()][..]),
                        "{replay}"
                    );
                    let replayed = options_of(words.get(2..).unwrap_or_default())?;
                    // Everything but the output file comes back.
                    let mut expected = options(line)?;
                    expected.output = None;
                    expected.build_directory = Some(PathBuf::from(build_directory));
                    assert_eq!(replayed, expected, "{replay}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn writes_the_home_label_inside_one_quoted_word() -> Result<()> {
        let asked = options("build-time cold -- --config /Users/ann/x.toml")?;
        let replay = replay_command(&asked, "/Users/ann/b", Some(Path::new("/Users/ann")));
        assert!(!replay.contains("/Users/ann"), "{replay}");
        // Pasted as it is, the command gives each word whole: no redirection.
        let words = shell_words(&replay);
        assert!(
            words.contains(&format!("{BUILD_DIR_OPTION}={HOME_LABEL}/b")),
            "{words:?}"
        );
        assert!(words.contains(&format!("{HOME_LABEL}/x.toml")), "{words:?}");
        // And the tool asks for the home directory in place of the label.
        match options_of(words.get(2..).unwrap_or_default()) {
            Err(Error::Usage(message)) => assert!(message.contains(HOME_LABEL), "{message}"),
            other => panic!("expected a refusal, got {other:?}"),
        }
        Ok(())
    }
}
