//! `conformity-check`: the conformity check of the repository that holds the current folder,
//! from a terminal.
//!
//! ```text
//! conformity-check [--json] [--section <name or number>]... [--threads <count>]
//!                  [--files-per-batch <count>] [--header-stem-chars <count>] [--help]
//! ```
//!
//! `--threads` is the setting `dev.conformity.threads`: how many threads read the files, one per
//! core when 0 (its default); 1 while a bench holds the machine. `--files-per-batch` is
//! `dev.conformity.files_per_batch`, `--header-stem-chars` is
//! `dev.conformity.header_stem_chars`; the defaults when not given.
//!
//! It writes each section and what it found, or, with `--json`, one JSON object
//! (`t3dd.conformity.v1`). Its exit status is the one of the terminal of the commands
//! (docs/design/commandes.md §3.12.1): 0 the repository conforms (warnings allowed), 1 it does
//! not, or the check could not run (with `--json`, said in an object `failed`), 2 the command
//! line is not understood, 3 refused: the binary is older than its sources, and gives no verdict
//! (`sources_changed`). Its sources are read in the pass of the check, with the other files.
//!
//! Built once outside a measure (`cargo build -p conformity-check`), it runs straight from the
//! build folder while a measure holds the machine, without Cargo, with `--threads 1`.

mod sources;

use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::process::ExitCode;

use conformity_check::{
    LEAST_FILES_PER_BATCH, Report, Section, Settings, Severity, check_and_fingerprint, root_of,
};
use serde_json::{Value, json};

/// Fixed (format): the exit status of a repository that does not conform, the one set of the
/// tooling (docs/design/commandes.md §3.12.1).
const EXIT_FAILED: u8 = 1;
/// Fixed (format): the exit status of a command line not understood (commandes.md §3.12.1).
const EXIT_USAGE: u8 = 2;
/// Fixed (format): the exit status of a program refused, older than its sources (commandes.md
/// §3.12.1).
const EXIT_REFUSED: u8 = 3;

/// The format of the answer in JSON.
const FORMAT: &str = "t3dd.conformity.v1";

/// The reason of a refusal by a binary older than its sources.
const SOURCES_CHANGED: &str = "sources_changed";

/// The command that builds the binary again.
const REBUILD: &str = "cargo build -p conformity-check";

/// What the command line asks.
#[derive(Debug, Default, PartialEq, Eq)]
struct Asked {
    json: bool,
    sections: Vec<Section>,
    /// The settings `dev.conformity.*`.
    settings: Settings,
    help: bool,
}

const USAGE: &str = "Usage: conformity-check [--json] [--section <name or number>]... \
[--threads <count>] [--files-per-batch <count>] [--header-stem-chars <count>] [--help]\n\
\n\
Checks the repository that holds the current folder against the rules of the project.\n\
--threads is the setting dev.conformity.threads: how many threads read the files, one per core \
when 0 (the default); give 1 while a bench holds the machine.\n\
--files-per-batch is the setting dev.conformity.files_per_batch: how many files a thread takes \
at a time, at least 1.\n\
--header-stem-chars is the setting dev.conformity.header_stem_chars: how many letters, digits \
or _ a name needs before .h to be read as a C header.\n\
\n\
Sections:\n";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let mut out = io::stdout().lock();
    let mut errors = io::stderr().lock();
    let start = std::env::current_dir();
    ExitCode::from(run(&arguments, &start, &mut out, &mut errors))
}

/// Runs the binary with `arguments`, its name left out, on the repository that holds `start`,
/// the current folder as the system gives it; gives its exit status.
fn run(
    arguments: &[String],
    start: &io::Result<PathBuf>,
    out: &mut dyn Write,
    errors: &mut dyn Write,
) -> u8 {
    let asked = match asked(arguments) {
        Ok(asked) => asked,
        Err(message) => {
            let _said = writeln!(errors, "error: {message}\n{}", usage()).is_ok();
            return EXIT_USAGE;
        }
    };
    if asked.help {
        return if out.write_all(usage().as_bytes()).is_ok() {
            0
        } else {
            EXIT_FAILED
        };
    }
    let start = match start {
        Ok(start) => start,
        Err(error) => {
            let message = format!("cannot read the current folder: {error}");
            return failed(&message, asked.json, out, errors);
        }
    };
    let report = match root_of(start).and_then(|root| {
        check_and_fingerprint(&root, &asked.sections, &asked.settings, sources::is_source)
    }) {
        Ok(report) => report,
        Err(error) => return failed(&error.to_string(), asked.json, out, errors),
    };
    answer(&report, asked.json, out, errors)
}

/// Answers `report`, in JSON when `json`: refused when the binary is older than its sources;
/// gives the exit status. A check whose thread stopped outside a section is not judged against
/// its sources, whose fingerprints it lacks: it answers its findings, and fails. A defect on a
/// named file keeps every fingerprint: a stale binary still refuses.
fn answer(report: &Report, json: bool, out: &mut dyn Write, errors: &mut dyn Write) -> u8 {
    let changed = if report.lost_files() {
        Vec::new()
    } else {
        sources::changed(&report.fingerprints)
    };
    if !changed.is_empty() {
        let message = format!(
            "the binary is older than its sources ({}): it gives no verdict. Build it again, \
             outside a measure: {REBUILD}",
            changed.join(", ")
        );
        let answer = json.then(|| {
            json!({
                "format": FORMAT,
                "refused": { "reason": SOURCES_CHANGED, "message": message, "rebuild": REBUILD },
            })
        });
        tell(answer, &format!("refused: {message}"), out, errors);
        return EXIT_REFUSED;
    }
    let written = if json {
        writeln!(out, "{}", as_json(report))
    } else {
        out.write_all(as_text(report).as_bytes())
    };
    match (written, report.passed()) {
        (Err(error), _) => {
            let _said = writeln!(errors, "error: cannot write the answer: {error}").is_ok();
            EXIT_FAILED
        }
        (Ok(()), true) => 0,
        (Ok(()), false) => EXIT_FAILED,
    }
}

/// Says that the check could not run, for `message`: on the standard error, and with `json`
/// also as an object on the standard output; gives the exit status.
fn failed(message: &str, json: bool, out: &mut dyn Write, errors: &mut dyn Write) -> u8 {
    let answer = json.then(|| json!({ "format": FORMAT, "failed": { "message": message } }));
    tell(answer, &format!("error: {message}"), out, errors);
    EXIT_FAILED
}

/// Writes `said` on the standard error, and `answer`, when there is one, as a line of JSON on
/// the standard output.
fn tell(answer: Option<Value>, said: &str, out: &mut dyn Write, errors: &mut dyn Write) {
    let written = answer.map_or(Ok(()), |answer| writeln!(out, "{answer}"));
    let _said = writeln!(errors, "{said}").is_ok() && written.is_ok();
}

/// The usage, with the sections.
fn usage() -> String {
    let mut text = USAGE.to_owned();
    for section in Section::ALL {
        text.push_str(&format!(
            "  {} {:<14} {}\n",
            section.number(),
            section.name(),
            section.title()
        ));
    }
    text
}

/// Reads the command line.
fn asked(arguments: &[String]) -> Result<Asked, String> {
    let mut asked = Asked::default();
    let mut words = arguments.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--json" => asked.json = true,
            "--help" | "-h" => asked.help = true,
            "--section" => {
                let name = words
                    .next()
                    .ok_or_else(|| "`--section` needs a name or a number".to_owned())?;
                let section =
                    Section::named(name).ok_or_else(|| format!("`{name}` is not a section"))?;
                asked.sections.push(section);
            }
            "--threads" => asked.settings.threads = count(word, words.next())?,
            "--files-per-batch" => {
                let files = count(word, words.next())?;
                asked.settings.files_per_batch = NonZeroUsize::new(files).ok_or_else(|| {
                    format!("`{word}` takes at least {LEAST_FILES_PER_BATCH} file, not {files}")
                })?;
            }
            "--header-stem-chars" => {
                asked.settings.header_stem_chars = count(word, words.next())?;
            }
            other => return Err(format!("`{other}` is not understood")),
        }
    }
    Ok(asked)
}

/// The count `given` after the option `option`.
fn count(option: &str, given: Option<&String>) -> Result<usize, String> {
    let given = given.ok_or_else(|| format!("`{option}` needs a count"))?;
    given
        .parse()
        .map_err(|_| format!("`{given}` is not a count, after `{option}`"))
}

/// The answer in text: each section, `ok` or what it found, then the counts.
fn as_text(report: &Report) -> String {
    let mut text = String::new();
    for section in &report.sections {
        text.push_str(&format!("\n== {}. {}\n", section.number(), section.title()));
        for finding in report.of(*section) {
            let label = match finding.severity {
                Severity::Error => "ERROR  ",
                Severity::Warning => "WARNING",
            };
            text.push_str(&format!("{label} {finding}\n"));
        }
        if !report
            .of(*section)
            .any(|finding| finding.severity == Severity::Error)
        {
            text.push_str("ok\n");
        }
    }
    text.push_str(&format!(
        "\n{} error(s), {} warning(s); {} files listed, read on {} thread(s).\n",
        report.errors().count(),
        report.warnings().count(),
        report.files,
        report.threads
    ));
    text
}

/// The answer in JSON.
fn as_json(report: &Report) -> Value {
    let findings: Vec<Value> = report
        .findings
        .iter()
        .map(|finding| {
            json!({
                "section": finding.section.name(),
                "severity": match finding.severity {
                    Severity::Error => "error",
                    Severity::Warning => "warning",
                },
                "kind": finding.kind,
                "file": finding.file,
                "line": finding.line,
                "message": finding.message,
            })
        })
        .collect();
    let sections: Vec<Value> = report
        .sections
        .iter()
        .map(|section| {
            let count = |severity: Severity| {
                report
                    .of(*section)
                    .filter(|finding| finding.severity == severity)
                    .count()
            };
            json!({
                "number": section.number(),
                "name": section.name(),
                "errors": count(Severity::Error),
                "warnings": count(Severity::Warning),
            })
        })
        .collect();
    json!({
        "format": FORMAT,
        "passed": report.passed(),
        "files": report.files,
        "threads": report.threads,
        "sections": sections,
        "findings": findings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn the_command_line_is_read_or_refused() {
        assert_eq!(
            asked(&words("--json --section 3 --section gate")),
            Ok(Asked {
                json: true,
                sections: vec![Section::Documentation, Section::Gate],
                settings: Settings::default(),
                help: false,
            })
        );
        assert_eq!(
            asked(&words(
                "--threads 1 --files-per-batch 2 --header-stem-chars 5"
            ))
            .map(|asked| asked.settings),
            Ok(Settings {
                threads: 1,
                files_per_batch: NonZeroUsize::MIN.saturating_add(1),
                header_stem_chars: 5,
            })
        );
        for refused in [
            "--threads",
            "--threads many",
            "--files-per-batch 0",
            "--files-per-batch",
            "--header-stem-chars -1",
        ] {
            assert!(asked(&words(refused)).is_err(), "{refused}");
        }
        assert!(asked(&words("--section")).is_err());
        assert!(asked(&words("--section nine")).is_err());
        assert!(asked(&words("--licences")).is_err());
        let mut out = Vec::new();
        let mut errors = Vec::new();
        let here = Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
        assert_eq!(
            run(&words("--nope"), &here, &mut out, &mut errors),
            EXIT_USAGE
        );
        assert_eq!(run(&words("--help"), &here, &mut out, &mut errors), 0);
        assert!(String::from_utf8_lossy(&out).contains("clean-code"));
    }

    /// With `--json`, a check that cannot run says so in JSON on the standard output, as a
    /// refusal does (review of LT4, zone B, F5).
    #[test]
    fn a_check_that_cannot_run_answers_in_json() -> Result<(), String> {
        let outside =
            std::env::temp_dir().join(format!("t3dd-conformity-outside-{}", std::process::id()));
        std::fs::create_dir_all(&outside).map_err(|error| error.to_string())?;
        let mut out = Vec::new();
        let mut errors = Vec::new();
        let status = run(
            &words("--json"),
            &Ok(outside.clone()),
            &mut out,
            &mut errors,
        );
        let _removed = std::fs::remove_dir_all(&outside).is_ok();
        assert_eq!(status, EXIT_FAILED);
        let answer: Value = serde_json::from_slice(&out).map_err(|error| error.to_string())?;
        assert_eq!(answer["format"], FORMAT);
        assert!(answer["failed"]["message"].is_string(), "{answer}");
        assert!(!errors.is_empty());
        Ok(())
    }

    /// A current folder that cannot be read is said with the error of the system (second
    /// review of LT4, F3).
    #[test]
    fn a_current_folder_that_cannot_be_read_is_said() -> Result<(), String> {
        let mut out = Vec::new();
        let mut errors = Vec::new();
        let gone = Err(io::Error::other("the folder is gone"));
        let status = run(&words("--json"), &gone, &mut out, &mut errors);
        assert_eq!(status, EXIT_FAILED);
        let answer: Value = serde_json::from_slice(&out).map_err(|error| error.to_string())?;
        let message = answer["failed"]["message"].as_str().unwrap_or_default();
        assert!(message.contains("the folder is gone"), "{message}");
        Ok(())
    }

    /// A report whose one finding is a defect of the tool on `file` (empty: a thread lost).
    fn defective_on(file: &str) -> Report {
        Report {
            sections: vec![Section::Provenance],
            files: 1,
            findings: vec![conformity_check::Finding {
                section: Section::Provenance,
                severity: Severity::Error,
                kind: conformity_check::CHECK_DEFECT,
                file: file.to_owned(),
                line: 0,
                message: "stopped".to_owned(),
            }],
            fingerprints: Vec::new(),
            threads: 1,
        }
    }

    /// A check whose thread stopped outside a section has lost the fingerprints that thread
    /// took: it is not judged against its sources, answers its findings, the defect among
    /// them, and fails (second review of LT4, M1).
    #[test]
    fn a_check_that_lost_a_thread_is_not_refused_as_older_than_its_sources() {
        let mut out = Vec::new();
        let mut errors = Vec::new();
        let report = defective_on("");
        assert_eq!(answer(&report, false, &mut out, &mut errors), EXIT_FAILED);
        assert!(String::from_utf8_lossy(&out).contains(conformity_check::CHECK_DEFECT));
    }

    /// A defect on a named file keeps every fingerprint: a binary older than its sources still
    /// refuses, with status 3 (third review of LT4, D-1).
    #[test]
    fn a_defect_on_a_file_still_refuses_a_stale_binary() {
        let mut out = Vec::new();
        let mut errors = Vec::new();
        let report = defective_on("a.rs");
        assert_eq!(answer(&report, false, &mut out, &mut errors), EXIT_REFUSED);
    }
}
