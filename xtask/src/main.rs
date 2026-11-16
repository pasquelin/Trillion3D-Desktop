//! Workspace tooling, run as `cargo xtask <command>`.
//!
//! - `build-time` measures how long the workspace takes to build: from an empty build
//!   directory, after a one-line change in a leaf crate, and when nothing changed.
//! - `crate-graph` verifies that the crates form layers and that nothing depends in a
//!   circle.
//!
//! Every command runs from a terminal without interaction and answers in JSON on standard
//! output. Progress and errors go to standard error. The exit status is 0 on success, 1
//! on failure and 2 on a command line that is not understood.
//!
//! The tool has no dependency: it is a member of the workspace it measures, and whatever
//! it pulled in would weigh on every build it times.

mod build_time;
mod cli;
mod crate_graph;
mod error;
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
use crate::error::{Error, Result};
use crate::workspace::Workspace;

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
        Invocation::CrateGraph => {
            let report = crate_graph::verify(&Workspace::load(&current_directory()?)?)?;
            print(&report.to_json().to_pretty_string())?;
            let mut stderr = io::stderr().lock();
            for violation in &report.violations {
                writeln!(stderr, "crate-graph: {violation}")
                    .map_err(Error::io("write", "standard error"))?;
            }
            Ok(if report.violations.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Invocation::BuildTime(options) => {
            let result = build_time::run(&options, &current_directory()?, &mut io::stderr())?;
            // A result written to a file is not printed too: one place holds it.
            if options.output.is_none() {
                print(&result.to_pretty_string())?;
            }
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
