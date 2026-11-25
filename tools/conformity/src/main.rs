//! `conformity-check`: the conformity check of the repository that holds the current folder,
//! from a terminal.
//!
//! ```text
//! conformity-check [--json] [--section <name or number>]... [--help]
//! ```
//!
//! It writes each section and what it found, or, with `--json`, one JSON object
//! (`t3dd.conformity.v1`). Its exit status is the one of the terminal of the commands
//! (docs/design/commandes.md §3.12.1): 0 the repository conforms (warnings allowed), 1 it does
//! not, or the check could not run, 2 the command line is not understood, 3 refused: the binary
//! is older than its sources, and gives no verdict (`sources_changed`).
//!
//! Built once outside a measure (`cargo build -p conformity-check`), it runs straight from the
//! build folder while a measure holds the machine, without Cargo.

mod sources;

use std::io::{self, Write};
use std::process::ExitCode;

use conformity_check::{Report, Section, Severity, check, root_of};
use serde_json::{Value, json};

/// The exit statuses (docs/design/commandes.md §3.12.1).
const EXIT_FAILED: u8 = 1;
const EXIT_USAGE: u8 = 2;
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
    help: bool,
}

const USAGE: &str = "Usage: conformity-check [--json] [--section <name or number>]... [--help]\n\
\n\
Checks the repository that holds the current folder against the rules of the project. Sections:\n";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let mut out = io::stdout().lock();
    let mut errors = io::stderr().lock();
    ExitCode::from(run(&arguments, &mut out, &mut errors))
}

/// Runs the binary with `arguments`, its name left out; gives its exit status.
fn run(arguments: &[String], out: &mut dyn Write, errors: &mut dyn Write) -> u8 {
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
    let root = match std::env::current_dir()
        .map_err(|error| error.to_string())
        .and_then(|start| root_of(&start).map_err(|error| error.to_string()))
    {
        Ok(root) => root,
        Err(message) => {
            let _said = writeln!(errors, "error: {message}").is_ok();
            return EXIT_FAILED;
        }
    };
    let changed = sources::changed(&root);
    if !changed.is_empty() {
        let message = format!(
            "the binary is older than its sources ({}): it gives no verdict. Build it again, \
             outside a measure: {REBUILD}",
            changed.join(", ")
        );
        let written = if asked.json {
            writeln!(
                out,
                "{}",
                json!({
                    "format": FORMAT,
                    "refused": { "reason": SOURCES_CHANGED, "message": message, "rebuild": REBUILD },
                })
            )
        } else {
            Ok(())
        };
        let _said = writeln!(errors, "refused: {message}").is_ok() && written.is_ok();
        return EXIT_REFUSED;
    }
    let report = match check(&root, &asked.sections) {
        Ok(report) => report,
        Err(error) => {
            let _said = writeln!(errors, "error: {error}").is_ok();
            return EXIT_FAILED;
        }
    };
    let written = if asked.json {
        writeln!(out, "{}", as_json(&report))
    } else {
        out.write_all(as_text(&report).as_bytes())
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
            other => return Err(format!("`{other}` is not understood")),
        }
    }
    Ok(asked)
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
        "\n{} error(s), {} warning(s).\n",
        report.errors().count(),
        report.warnings().count()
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
                help: false,
            })
        );
        assert!(asked(&words("--section")).is_err());
        assert!(asked(&words("--section nine")).is_err());
        assert!(asked(&words("--licences")).is_err());
        let mut out = Vec::new();
        let mut errors = Vec::new();
        assert_eq!(run(&words("--nope"), &mut out, &mut errors), EXIT_USAGE);
        assert_eq!(run(&words("--help"), &mut out, &mut errors), 0);
        assert!(String::from_utf8_lossy(&out).contains("clean-code"));
    }
}
