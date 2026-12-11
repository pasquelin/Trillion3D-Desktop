//! One build of a measured program, then its check by what the program says it was compiled for:
//! the one writing of « build, ask, read, check, stop » that the benches that build at a CPU
//! level share ([`crate::TimedBuild::build_at_machine_level`] and `pair` among them), and the line
//! that builds it again.

use crate::{CpuLevel, Stop, cargo_line, json_of, logged_cargo, output_of, replay_in, text_in};
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;

/// One release build of a measured program, checked by what it says of itself.
pub struct CheckedBuild<'a> {
    /// The folder `cargo` runs in.
    pub folder: &'a Path,
    /// That folder relative to the root of the repository, as the line that builds again goes
    /// there (`bench/<bench>/<program>`); `None` for the root itself.
    pub from_root: Option<&'a str>,
    /// The arguments of `cargo` (`release_build_args_with`, or the bench's own).
    pub args: &'a [String],
    /// The file that keeps what `cargo` said.
    pub log: &'a Path,
    /// The build, as an error names it (`CpuLevel::build_named`).
    pub what: &'a str,
    /// The program the build makes.
    pub program: &'a Path,
    /// The words that ask the program what it was compiled for (`--describe`, then its own).
    pub describe: &'a [&'a str],
}

/// A build checked ([`CheckedBuild::run`]).
pub struct Built {
    /// What the program says it was compiled for.
    pub compiled: Value,
    /// The build, as a line that runs again from the root of the repository.
    pub replay: String,
}

impl CheckedBuild<'_> {
    /// Builds ([`logged_cargo`]), then [`described_build`]: what the program said, and the line
    /// that builds it again; or a stop that names the build, why it is not the one asked for, and
    /// what it said.
    pub fn run(&self, check: &dyn Fn(&Value) -> Result<(), String>) -> Result<Built, Stop> {
        let _seconds = logged_cargo(self.folder, self.args, self.log, self.what)?;
        let compiled = described_build(self.program, self.describe, self.what, check)?;
        let replay = match self.from_root {
            Some(folder) => replay_in(folder, self.args.to_vec()),
            None => cargo_line(self.args.to_vec()),
        };
        Ok(Built { compiled, replay })
    }
}

/// Asks the built `program` what it was compiled for (`describe`), reads the JSON it prints and
/// checks it by `check` (`CpuLevel::check_release_described`, [`CpuLevel::check_release_with`],
/// or the bench's own): what it said, or a stop that names the build `what`, why it is not the
/// one asked for, and what it said. The part of [`CheckedBuild::run`] after `cargo`, for a bench
/// that builds its own way (`pair`).
pub(crate) fn described_build(
    program: &Path,
    describe: &[&str],
    what: &str,
    check: &dyn Fn(&Value) -> Result<(), String>,
) -> Result<Value, Stop> {
    let compiled = printed_json(
        &program.display().to_string(),
        Command::new(program).args(describe),
    )?;
    check(&compiled).map_err(|why| {
        Stop::Failed(format!(
            "{what} is not the one asked for ({why}): it describes itself as {compiled}"
        ))
    })?;
    Ok(compiled)
}

/// What `command`, the program `name`, prints, read as JSON ([`output_of`], then [`json_of`]):
/// the one reading of the JSON a program of the benches prints.
pub fn printed_json(name: &str, command: &mut Command) -> Result<Value, Stop> {
    let printed = output_of(name, command).map_err(Stop::Failed)?;
    json_of(name, &printed)
}

impl CpuLevel {
    /// The toolchain of the builds at this level, as a result writes it: the compiler, as
    /// `rustc -vV` printed it when the level was read ([`version`](Self::version), never run
    /// again), and Cargo (`cargo -V`), in the folder whose compiler read the level
    /// ([`read_in`](Self::read_in)). The one writing of that record.
    pub fn toolchain(&self) -> Result<Value, Stop> {
        Ok(json!({
            "rustc": self.version,
            "cargo": text_in(&self.read_in, "cargo", &["-V"]).map_err(Stop::Failed)?,
        }))
    }
}

/// The line of each build of a bench, by the name of the build, kept from the build for the
/// result: a build missing is refused, never written as nothing.
#[derive(Default)]
pub struct Replays(Vec<(String, String)>);

impl Replays {
    /// Keeps `line` for the build `name`.
    pub fn keep(&mut self, name: &str, line: String) {
        self.0.push((name.to_owned(), line));
    }

    /// The line of the build `name`, refused when it was not built.
    pub fn line(&self, name: &str) -> Result<&str, Stop> {
        self.0
            .iter()
            .find(|(built, _)| built == name)
            .map(|(_, line)| line.as_str())
            .ok_or_else(|| crate::not_read_before(&format!("the build {name}")))
    }
}
