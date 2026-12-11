//! One launch of a measured program, written once for every bench: its command line
//! (`--describe`, or the settings of the launch and the words its bench adds), the one shape of
//! its result, where the result goes, and the exit status of the process.

use crate::params_reader::PARAMS;
use crate::{AFTER_THE_NAME, EXIT_FAILED, EXIT_USAGE, ParamsReader, build_description};
use serde_json::{Value, json};
use std::process::ExitCode;

/// The word that asks a measured program only what its build was compiled for.
const DESCRIBE: &str = "--describe";

/// The arguments of a timed program in `args`, its command line with the program's name first
/// (`std::env::args()`), each with its value: `--describe` and each of `flags` have none (an
/// empty value), each of `valued` takes the word that follows it; any other word is refused.
fn timed_arguments(
    args: impl IntoIterator<Item = String>,
    valued: &[&str],
    flags: &[&str],
) -> Result<Vec<(String, String)>, String> {
    let mut args = args.into_iter().skip(1);
    let mut given = Vec::new();
    while let Some(arg) = args.next() {
        if arg == DESCRIBE || flags.contains(&arg.as_str()) {
            given.push((arg, String::new()));
        } else if valued.contains(&arg.as_str()) {
            let value = args.next().ok_or_else(|| format!("{arg} needs a value"))?;
            given.push((arg, value));
        } else {
            return Err(format!(
                "unknown argument '{arg}'; see the head of src/main.rs"
            ));
        }
    }
    Ok(given)
}

/// The command line of one launch of a measured program: `--describe`, which asks only what the
/// build was compiled for, and the words its bench declares, each with its value.
pub struct TimedLaunch {
    given: Vec<(String, String)>,
}

impl TimedLaunch {
    /// The command line of this process: `--describe`, and each word of `valued` with the word
    /// that follows it; any other word is refused.
    pub fn read(valued: &[&str]) -> Result<Self, String> {
        Self::read_with_flags(valued, &[])
    }

    /// [`TimedLaunch::read`], each word of `flags` taken alone, without a value.
    pub fn read_with_flags(valued: &[&str], flags: &[&str]) -> Result<Self, String> {
        Ok(Self {
            given: timed_arguments(std::env::args(), valued, flags)?,
        })
    }

    /// Whether the launch asks only what the build was compiled for (`--describe`).
    pub fn describes(&self) -> bool {
        self.flag(DESCRIBE)
    }

    /// Whether the word `name`, a flag, is given.
    pub fn flag(&self, name: &str) -> bool {
        self.given.iter().any(|(given, _)| given == name)
    }

    /// The value of `name` (`--params`, `--output`…), or `None` when it is not given.
    pub fn given(&self, name: &str) -> Option<&str> {
        self.given
            .iter()
            .find(|(given, _)| given == name)
            .map(|(_, value)| value.as_str())
    }

    /// The value of `name`, which the launch needs.
    pub fn text(&self, name: &str) -> Result<&str, String> {
        self.given(name)
            .ok_or_else(|| format!("{name} is required"))
    }

    /// The settings of the launch: the JSON object of `--params`, which the bench's command
    /// writes.
    pub fn params(&self) -> Result<Value, String> {
        serde_json::from_str(self.text(PARAMS)?).map_err(|e| format!("{PARAMS}: {e}"))
    }

    /// Writes `value`, one line of JSON, to the file `name` gives, in place of what was there; to
    /// the standard output when `name` gives `-`.
    pub fn write(&self, name: &str, value: &Value) -> Result<(), String> {
        match self.text(name)? {
            "-" => {
                println!("{value}");
                Ok(())
            }
            path => std::fs::write(path, value.to_string()).map_err(|e| format!("{path}: {e}")),
        }
    }
}

/// The result of a launch, the one shape every measured program gives its bench's command: what
/// the build was compiled for, the settings it was given, and what it measured.
pub fn launch_result(compiled: Value, params: Value, result: Value) -> Value {
    json!({ "compiled": compiled, "params": params, "result": result })
}

/// One launch of a measured program that prints its result: with `--describe`, prints what the
/// build was compiled for ([`build_description`]); otherwise reads the settings (`--params`),
/// lets `measure` measure with them, and prints the result ([`launch_result`]), one line of
/// JSON. `valued` declares `--params` and the other words the launch takes, which `measure`
/// reads.
pub fn printed_launch(
    valued: &[&str],
    measure: &dyn Fn(&TimedLaunch, &ParamsReader) -> Result<Value, String>,
) -> Result<(), String> {
    let launch = TimedLaunch::read(valued)?;
    if launch.describes() {
        println!("{}", build_description());
        return Ok(());
    }
    let params = launch.params()?;
    let result = measure(&launch, &ParamsReader::new(&params))?;
    println!("{}", launch_result(build_description(), params, result));
    Ok(())
}

/// The exit status of the measured program `program` that ends on `outcome`: success, or its
/// error written on the error output after its name, and the status of a failure.
pub fn program_exit(program: &str, outcome: Result<(), String>) -> ExitCode {
    program_exit_with(program, outcome, EXIT_FAILED)
}

/// [`program_exit`], an error ending with the status `error_status`.
pub fn program_exit_with(program: &str, outcome: Result<(), String>, error_status: u8) -> ExitCode {
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => ended(program, &message, error_status),
    }
}

/// The exit status of the measured program `program` whose loads check what they compute, that
/// ends on `outcome`: success when every check passed; a check failed, `failed_check` written
/// after its name and the status of a failure; an error, written so, and the status of a
/// command line not understood.
pub fn checked_program_exit(
    program: &str,
    failed_check: &str,
    outcome: Result<bool, String>,
) -> ExitCode {
    match outcome {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ended(program, failed_check, EXIT_FAILED),
        Err(message) => ended(program, &message, EXIT_USAGE),
    }
}

/// Writes `message` after the name `program` on the error output (`<name>: <message>`,
/// [`AFTER_THE_NAME`]); the exit status `status`. The one writing of the last word of a program
/// of the benches that stops, a bench ([`crate::main`]) or the program it measures.
pub(crate) fn ended(program: &str, message: &str, status: u8) -> ExitCode {
    eprintln!("{program}{AFTER_THE_NAME}{message}");
    ExitCode::from(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::owned;

    #[test]
    fn a_timed_program_takes_its_arguments_and_refuses_the_rest() {
        let valued = ["--params", "--part"];
        let flags = ["--exact"];
        assert_eq!(
            timed_arguments(
                owned(&[
                    "timed",
                    "--describe",
                    "--params",
                    "a b",
                    "--exact",
                    "--part",
                    "x"
                ]),
                &valued,
                &flags
            ),
            Ok(vec![
                ("--describe".to_owned(), String::new()),
                ("--params".to_owned(), "a b".to_owned()),
                ("--exact".to_owned(), String::new()),
                ("--part".to_owned(), "x".to_owned()),
            ])
        );
        assert_eq!(
            timed_arguments(owned(&["timed"]), &valued, &[]),
            Ok(Vec::new())
        );
        // A word nobody declared, a flag not declared, and a valued word with no value after it.
        assert_eq!(
            timed_arguments(owned(&["timed", "--describe", "--speed"]), &valued, &flags),
            Err("unknown argument '--speed'; see the head of src/main.rs".to_owned())
        );
        assert_eq!(
            timed_arguments(owned(&["timed", "--exact"]), &valued, &[]),
            Err("unknown argument '--exact'; see the head of src/main.rs".to_owned())
        );
        assert_eq!(
            timed_arguments(
                owned(&["timed", "--part", "x", "--params"]),
                &valued,
                &flags
            ),
            Err("--params needs a value".to_owned())
        );
    }

    #[test]
    fn a_launch_reads_its_words_and_its_settings() {
        let given = |words: &[&str]| {
            timed_arguments(owned(words), &["--params", "--output"], &["--exact"])
                .map(|given| TimedLaunch { given })
        };
        let Ok(launch) = given(&["timed", "--params", r#"{"a":1}"#]) else {
            panic!("the words are declared");
        };
        assert!(!launch.describes());
        assert!(!launch.flag("--exact"));
        assert_eq!(launch.params(), Ok(json!({ "a": 1 })));
        assert_eq!(launch.given("--output"), None);
        assert_eq!(
            launch.text("--output"),
            Err("--output is required".to_owned())
        );
        assert!(given(&["timed", "--describe"]).is_ok_and(|launch| launch.describes()));
        assert!(given(&["timed", "--exact"]).is_ok_and(|launch| launch.flag("--exact")));
        let broken = given(&["timed", "--params", "{"]);
        assert!(
            broken.is_ok_and(|launch| launch.params().is_err_and(|e| e.starts_with("--params: ")))
        );
    }

    #[test]
    fn the_exit_status_follows_the_outcome() {
        let error = || Err("e".to_owned());
        assert_eq!(program_exit("p", Ok(())), ExitCode::SUCCESS);
        assert_eq!(program_exit("p", error()), ExitCode::from(EXIT_FAILED));
        assert_eq!(
            program_exit_with("p", error(), EXIT_USAGE),
            ExitCode::from(EXIT_USAGE)
        );
        assert_eq!(checked_program_exit("p", "c", Ok(true)), ExitCode::SUCCESS);
        assert_eq!(
            checked_program_exit("p", "c", Ok(false)),
            ExitCode::from(EXIT_FAILED)
        );
        assert_eq!(
            checked_program_exit("p", "c", Err("e".to_owned())),
            ExitCode::from(EXIT_USAGE)
        );
    }

    #[test]
    fn a_result_holds_the_build_the_settings_and_the_measure() {
        assert_eq!(
            launch_result(json!(1), json!(2), json!(3)),
            json!({ "compiled": 1, "params": 2, "result": 3 })
        );
    }
}
