//! Workspace tooling, run as `cargo xtask <command>`.
//!
//! - `build-time` measures how long the workspace takes to build: from an empty build
//!   directory, after a one-line change in a leaf crate, when nothing changed, and the first
//!   build of a working tree just made; `build-time series` runs one measure alone on a
//!   quiet machine and writes it with the conditions it ran in.
//! - `bench-check` checks the projects of `bench/`, outside the workspace.
//! - `crate-graph` verifies the rules the crates keep between them: layers without
//!   cycles, nothing taken from a path where no member lives, what the manifests declare
//!   about modules, features tied to platforms, refused and reserved dependencies, the
//!   citation of the shared dependencies, the graph of each game, a single stable compiler.
//! - `features-list` prints the features permitted on a system; `target-check` compiles
//!   crates for the phone and web targets.
//!
//! Every command runs from a terminal without interaction. The measures and the checks
//! answer in JSON on standard output, the help in text. Progress and errors go to
//! standard error. The exit statuses are those `error.rs` declares, which the help lists.
//!
//! The tool is a member of the workspace, though not a default one: a plain
//! `cargo build`, the build it times, leaves it out.

mod bench_projects;
mod build_time;
mod cli;
mod crate_graph;
mod error;
mod features;
mod json;
mod process;
mod provenance;
#[cfg(test)]
mod test_support;
mod workspace;

use std::env;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use crate::build_time::series::{self, Seat};
use crate::cli::Invocation;
use crate::crate_graph::Settings;
use crate::error::{EXIT_FAILURE, Error, Result};

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            // Nothing more can be done if the error stream itself is closed.
            let _ = writeln!(io::stderr(), "error: {error}");
            error.exit_code()
        }
    }
}

fn run() -> Result<ExitCode> {
    let arguments = env::args_os()
        .skip(1)
        .map(|argument| {
            argument.into_string().map_err(|argument| {
                Error::Usage(format!(
                    "the argument `{}` is not UTF-8 text",
                    argument.display()
                ))
            })
        })
        .collect::<Result<Vec<String>>>()?;

    match cli::parse(&arguments)? {
        Invocation::Help => {
            print(&cli::usage())?;
            Ok(ExitCode::SUCCESS)
        }
        Invocation::FeaturesList { platform } => {
            features::list_features(&current_directory()?, &platform)?;
            Ok(ExitCode::SUCCESS)
        }
        Invocation::TargetCheck { web } => {
            features::check_targets(&current_directory()?, web)?;
            Ok(ExitCode::SUCCESS)
        }
        Invocation::CrateGraph => {
            // The settings of the check take their defaults until the settings registry
            // reaches the tooling (docs/design/workspace.md, §15.4 and §15.12).
            let report = crate_graph::verify_at(&current_directory()?, &Settings::default())?;
            report.print()?;
            Ok(if report.violations.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(EXIT_FAILURE)
            })
        }
        Invocation::BuildTime(options) => {
            build_time::run(
                &options,
                &current_directory()?,
                &mut io::stdout(),
                &mut io::stderr(),
            )?;
            Ok(ExitCode::SUCCESS)
        }
        Invocation::Series(options) => {
            let start = current_directory()?;
            let lock = bench_runner::machine_lock();
            let written = series::run(
                &options,
                &start,
                &Seat {
                    lock: &lock,
                    cargo: &process::cargo_program(),
                    is_set: &|name| std::env::var_os(name).is_some(),
                },
                &mut io::stderr(),
            )?;
            // The answer names the result written, from the root of the repository or with
            // its personal paths hidden; the log lies beside it.
            let root = process::repository_root(&start)?;
            let answer = json::Value::object([(
                "result",
                json::Value::string(series::shown_result(&written, &root)),
            )]);
            print(&answer.to_pretty_string())?;
            Ok(ExitCode::SUCCESS)
        }
        Invocation::BenchCheck { projects } => {
            let start = current_directory()?;
            let root = process::repository_root(&start)?;
            let report = bench_projects::check(&root, &start, &projects, &mut io::stderr())?;
            print(&report.to_json().to_pretty_string())?;
            report.outcome()?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

/// The directory the tool was started from, where a command looks for the workspace.
fn current_directory() -> Result<PathBuf> {
    env::current_dir().map_err(Error::io("read", "the current directory"))
}

/// Writes the answer of a command on standard output.
fn print(text: &str) -> Result<()> {
    io::stdout()
        .write_all(text.as_bytes())
        .map_err(Error::io("write", "standard output"))
}
