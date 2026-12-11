//! One build of a measured program, then its check by what the program says it was compiled for:
//! the one writing of « build, ask, read, check, stop » that the benches that build at a CPU
//! level share ([`crate::TimedBuild::build_at_machine_level`] among them).

use crate::{Stop, json_of, logged_cargo, output_of};
use serde_json::Value;
use std::path::Path;
use std::process::Command;

/// One release build of a measured program, checked by what it says of itself.
pub struct CheckedBuild<'a> {
    /// The folder `cargo` runs in.
    pub folder: &'a Path,
    /// The arguments of `cargo` (`release_build_args_with`, or the bench's own).
    pub args: &'a [String],
    /// The file that keeps what `cargo` said.
    pub log: &'a Path,
    /// The build, as an error names it (`the build of m2`).
    pub what: &'a str,
    /// The program the build makes.
    pub program: &'a Path,
    /// The words that ask the program what it was compiled for (`--describe`, then its own).
    pub describe: &'a [&'a str],
}

impl CheckedBuild<'_> {
    /// Builds ([`logged_cargo`]), asks the program what it was compiled for, reads the JSON it
    /// prints, and checks it by `check` (`CpuLevel::check_release_described`, then the bench's
    /// own): what the program said, or a stop that names the build, why it is not the one asked
    /// for, and what it said.
    pub fn run(&self, check: &dyn Fn(&Value) -> Result<(), String>) -> Result<Value, Stop> {
        let _seconds = logged_cargo(self.folder, self.args, self.log, self.what)?;
        let name = self.program.display().to_string();
        let printed = output_of(&name, Command::new(self.program).args(self.describe))
            .map_err(Stop::Failed)?;
        let compiled = json_of(&format!("{name} {}", self.describe.join(" ")), &printed)?;
        check(&compiled).map_err(|why| {
            Stop::Failed(format!(
                "{} is not the one asked for ({why}): it describes itself as {compiled}",
                self.what
            ))
        })?;
        Ok(compiled)
    }
}
