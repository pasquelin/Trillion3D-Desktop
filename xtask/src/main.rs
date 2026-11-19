//! Workspace tooling, run as `cargo xtask <command>`.
//!
//! - `build-time` measures how long the workspace takes to build: from an empty build
//!   directory, after a one-line change in a leaf crate, and when nothing changed.
//! - `crate-graph` verifies the rules the crates keep between them: layers without
//!   cycles, nothing taken from a path where no member lives, what the manifests declare
//!   about modules, features tied to platforms, refused and reserved dependencies, the
//!   citation of the shared dependencies, the graph of each game, a single stable compiler.
//! - `features-list` prints the features permitted on a system; `target-check` compiles
//!   crates for the phone and web targets.
//!
//! Every command runs from a terminal without interaction. The measures and the check
//! answer in JSON on standard output, the help in text. Progress and errors go to
//! standard error. The exit statuses are those `error.rs` declares, which the help lists.
//!
//! The tool is a member of the workspace, though not a default one: a plain
//! `cargo build`, the build it times, leaves it out.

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

    if let Some(invocation) = features::parse(&arguments) {
        match invocation? {
            features::Invocation::Help => print(&usage())?,
            features::Invocation::Run(command) => {
                features::run(&command, &current_directory()?)?;
            }
        }
        return Ok(ExitCode::SUCCESS);
    }
    match cli::parse(&arguments)? {
        Invocation::Help => {
            print(&usage())?;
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
    }
}

/// The help of the tool, every command included.
fn usage() -> String {
    format!("{}{}", cli::usage(), features::usage())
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
