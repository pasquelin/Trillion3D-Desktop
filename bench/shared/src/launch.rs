//! One launch of a measured program, written once for every bench: its command line
//! (`--describe`, or the settings of the launch and the words its bench adds), the one shape of
//! its result, where the result goes, and the exit status of the process.

use crate::arguments::{WordKind, needed, read_word_value, read_words, word_list};
use crate::pair::control::read_json;
use crate::params_reader::PARAMS;
use crate::{
    AFTER_THE_NAME, EXIT_FAILED, EXIT_USAGE, ParamsReader, build_description, stream_json,
};
use serde_json::{Value, json};
use std::process::ExitCode;
use std::str::FromStr;

/// The word that asks a measured program only what its build was compiled for.
const DESCRIBE: &str = "--describe";

/// The value of a word that writes a result on the standard output instead of a file.
const STANDARD_OUTPUT: &str = "-";

/// The arguments of a timed program in `args`, its command line with the program's name first
/// (`std::env::args()`), each with its value: `--describe` and each of `flags` have none (an
/// empty value), each of `valued` takes the word that follows it; any other word is refused, and
/// a word given twice ([`read_words`], the rule of every timed program).
fn timed_arguments(
    args: impl IntoIterator<Item = String>,
    valued: &[&str],
    flags: &[&str],
) -> Result<Vec<(String, String)>, String> {
    read_words(args.into_iter().skip(1), &|word| {
        if word == DESCRIBE || flags.contains(&word) {
            Ok(WordKind::Flag)
        } else if valued.contains(&word) {
            Ok(WordKind::Valued)
        } else {
            Err(format!(
                "unknown argument '{word}'; see the head of src/main.rs"
            ))
        }
    })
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
        self.given(name).ok_or_else(|| needed(name))
    }

    /// The value of `name` read as a `T`, as every timed program reads one.
    fn value<T: FromStr>(&self, name: &str) -> Result<T, String> {
        read_word_value(name, self.text(name)?)
    }

    /// The value of `name`, a whole number.
    pub fn whole(&self, name: &str) -> Result<u64, String> {
        self.value(name)
    }

    /// The value of `name`, a count or a size in memory.
    pub fn count(&self, name: &str) -> Result<usize, String> {
        self.value(name)
    }

    /// The value of `name`, a list of counts separated by commas (none for the empty text or `-`).
    pub fn counts(&self, name: &str) -> Result<Vec<usize>, String> {
        word_list(self.text(name)?)
            .map(|item| read_word_value(name, item))
            .collect()
    }

    /// The value of `name`, a list of texts separated by commas, each trimmed (none for the empty
    /// text or `-`).
    pub fn texts(&self, name: &str) -> Result<Vec<&str>, String> {
        Ok(word_list(self.text(name)?).collect())
    }

    /// The settings of the launch: the JSON object of `--params`, which the bench's command
    /// writes.
    pub fn params(&self) -> Result<Value, String> {
        settings_from_text(self.text(PARAMS)?, PARAMS)
    }

    /// The settings of the launch read from the file `name` gives (`--params`), and that file's
    /// name, which a [`ParamsReader::from_source`] of them names in its errors: refused, the
    /// file named, when it cannot be read, is no JSON, or is not an object.
    pub fn params_file(&self, name: &str) -> Result<(Value, String), String> {
        let source = self.text(name)?.to_owned();
        let params = read_json(std::path::Path::new(&source))?;
        Ok((settings_object(params, &source)?, source))
    }

    /// Writes `value`, one line of JSON, to the file `name` gives, in place of what was there; to
    /// the standard output when `name` gives `-`.
    pub fn write(&self, name: &str, value: &Value) -> Result<(), String> {
        written_line(self.text(name)?, value)
    }

    /// Answers the launch: with `--describe`, what the build was compiled for (`compiled`), on
    /// the standard output; otherwise the settings read (`--params`), measured by `measure`, and
    /// the result ([`launch_result`]) written where `output` says (a word of the launch, or the
    /// standard output for `None`). The one shape of a launch of a measured program; `measure`
    /// writes what it adds itself ([`TimedLaunch::write`]).
    pub fn answer(
        &self,
        compiled: &dyn Fn() -> Value,
        output: Option<&str>,
        measure: &dyn Fn(&ParamsReader) -> Result<Value, String>,
    ) -> Result<(), String> {
        if self.describes() {
            return written_line(STANDARD_OUTPUT, &compiled());
        }
        // Where the result goes, read before the measure: a word missing never costs a measure.
        let target = match output {
            Some(word) => self.text(word)?,
            None => STANDARD_OUTPUT,
        };
        let params = self.params()?;
        let result = measure(&ParamsReader::new(&params))?;
        written_line(target, &launch_result(compiled(), params, result))
    }
}

/// The settings of a launch given as the text `text` on its command line, read from `source` (the
/// word an error names): refused when they are no JSON or not an object. The one reading of
/// settings given as text, for a launch read by [`TimedLaunch`] or by its own words.
pub fn settings_from_text(text: &str, source: &str) -> Result<Value, String> {
    let params = serde_json::from_str(text).map_err(|e| format!("{source}: {e}"))?;
    settings_object(params, source)
}

/// `params`, the settings of a launch read from `source`, when they are an object: a list or a
/// number would be read as settings that lack every field.
fn settings_object(params: Value, source: &str) -> Result<Value, String> {
    if params.is_object() {
        Ok(params)
    } else {
        Err(format!("{source}: the settings are not a JSON object"))
    }
}

/// Writes `value`, one line of JSON, to the file `target`, or to the standard output for `-`:
/// streamed through a buffer, never built whole as a text first (a raw result is large); an
/// output closed under the program is an error, not a panic.
fn written_line(target: &str, value: &Value) -> Result<(), String> {
    if target == STANDARD_OUTPUT {
        stream_json(&mut std::io::stdout().lock(), value, false)
            .map_err(|e| format!("the standard output: {e}"))
    } else {
        std::fs::File::create(target)
            .and_then(|mut file| stream_json(&mut file, value, false))
            .map_err(|e| format!("{target}: {e}"))
    }
}

/// The result of a launch, the one shape every measured program gives its bench's command: what
/// the build was compiled for, the settings it was given, and what it measured.
pub fn launch_result(compiled: Value, params: Value, result: Value) -> Value {
    json!({ "compiled": compiled, "params": params, "result": result })
}

/// One launch of a measured program that prints its result: [`TimedLaunch::answer`], with the
/// description every measured program gives ([`build_description`]) and the result on the
/// standard output. `valued` declares `--params` and the other words the launch takes, which
/// `measure` reads.
pub fn printed_launch(
    valued: &[&str],
    measure: &dyn Fn(&TimedLaunch, &ParamsReader) -> Result<Value, String>,
) -> Result<(), String> {
    let launch = TimedLaunch::read(valued)?;
    launch.answer(&build_description, None, &|reader| measure(&launch, reader))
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
        // A word given twice, valued or a flag: refused, as every timed program refuses it.
        assert_eq!(
            timed_arguments(
                owned(&["timed", "--part", "x", "--part", "y"]),
                &valued,
                &flags
            ),
            Err("--part given twice".to_owned())
        );
        assert_eq!(
            timed_arguments(owned(&["timed", "--exact", "--exact"]), &valued, &flags),
            Err("--exact given twice".to_owned())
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
            Err("--output is needed".to_owned())
        );
        assert!(given(&["timed", "--describe"]).is_ok_and(|launch| launch.describes()));
        assert!(given(&["timed", "--exact"]).is_ok_and(|launch| launch.flag("--exact")));
        let broken = given(&["timed", "--params", "{"]);
        assert!(
            broken.is_ok_and(|launch| launch.params().is_err_and(|e| e.starts_with("--params: ")))
        );
        // Settings that are not an object are refused, not read as settings that lack all.
        let listed = given(&["timed", "--params", "[1]"]);
        assert!(listed.is_ok_and(|launch| {
            launch.params() == Err("--params: the settings are not a JSON object".to_owned())
        }));
        // Settings given by a launch's own words are read the same way.
        assert_eq!(
            settings_from_text("7", "settings"),
            Err("settings: the settings are not a JSON object".to_owned())
        );
        assert!(settings_from_text("{", "settings").is_err_and(|e| e.starts_with("settings: ")));
    }

    /// The values of the words of a launch are read as every timed program reads one: numbers,
    /// lists cut as every list of the benches, the word named in a refusal.
    #[test]
    fn the_values_of_a_launch_are_read_one_way() {
        let given = |words: &[&str]| {
            timed_arguments(owned(words), &["--n", "--sizes", "--names"], &[])
                .map(|given| TimedLaunch { given })
        };
        let Ok(launch) = given(&["timed", "--n", " 7", "--sizes", "64, 128", "--names", "a,b"])
        else {
            panic!("the words are declared");
        };
        assert_eq!(launch.whole("--n"), Ok(7));
        assert_eq!(launch.count("--n"), Ok(7));
        assert_eq!(launch.counts("--sizes"), Ok(vec![64, 128]));
        assert_eq!(launch.texts("--names"), Ok(vec!["a", "b"]));
        assert_eq!(
            launch.whole("--names"),
            Err("--names: cannot read 'a,b'".to_owned())
        );
        assert_eq!(
            launch.counts("--names"),
            Err("--names: cannot read 'a'".to_owned())
        );
        let empty = given(&["timed", "--sizes", "-"]);
        assert!(empty.is_ok_and(|launch| launch.counts("--sizes") == Ok(Vec::new())));
    }

    /// Settings read from a file name it in their errors, and are refused when not an object.
    #[test]
    fn settings_read_from_a_file_name_it() {
        /// The folder of the test, removed when the test ends, passed or failed.
        struct Removed(std::path::PathBuf);
        impl Drop for Removed {
            fn drop(&mut self) {
                // Nothing to say when it is already gone.
                let _gone = std::fs::remove_dir_all(&self.0);
            }
        }
        let folder =
            Removed(std::env::temp_dir().join(format!("t3dd-launch-{}", std::process::id())));
        assert!(std::fs::create_dir_all(&folder.0).is_ok());
        let file = folder.0.join("p.json");
        let path = file.display().to_string();
        let launch = |text: &str| {
            assert!(std::fs::write(&file, text).is_ok());
            TimedLaunch {
                given: vec![("--params".to_owned(), path.clone())],
            }
            .params_file("--params")
        };
        assert_eq!(launch(r#"{"a":1}"#), Ok((json!({ "a": 1 }), path.clone())));
        assert_eq!(
            launch("[]"),
            Err(format!("{path}: the settings are not a JSON object"))
        );
        assert!(launch("{").is_err_and(|e| e.starts_with(&format!("{path}: "))));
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
