//! The third-party programs the bench runs, found once before the run, and their versions.

use crate::settings::{SLANGC_VAR, SPIRV_CROSS_VAR, Settings, XCRUN_VAR};
use bench_runner::Stop;
use serde_json::{Value, json};
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The programs of a run, each an absolute path.
#[derive(Debug, Clone, Default)]
pub struct Tools {
    /// The program of Slang.
    pub slangc: PathBuf,
    /// The program of SPIRV-Cross; empty when no chain of the run asks for it.
    pub spirv_cross: PathBuf,
    /// The compiler of Metal.
    pub metal: PathBuf,
    /// The linker of the libraries of Metal.
    pub metallib: PathBuf,
    /// The reader of the libraries of Metal, which prints their AIR.
    pub objdump: PathBuf,
    /// The versions, as the result writes them.
    pub versions: Value,
}

/// The program `name`: itself when it holds a separator of folders, otherwise the first file
/// of that name in a folder of the path; always made absolute, each step running in the folder
/// of its case.
fn on_the_path(name: &str, setting: &str) -> Result<PathBuf, Stop> {
    let given = Path::new(name);
    let found = if given.components().count() > 1 {
        given
            .is_file()
            .then(|| given.to_path_buf())
            .ok_or_else(|| Stop::Failed(format!("{setting}: no program at {name}")))?
    } else {
        let path = env::var_os("PATH").unwrap_or_default();
        env::split_paths(&path)
            .map(|folder| folder.join(name))
            .find(|candidate| candidate.is_file())
            .ok_or_else(|| {
                Stop::Failed(format!(
                    "{name} is not on the path; install it or name it with {setting}"
                ))
            })?
    };
    std::path::absolute(&found).map_err(|e| Stop::Failed(format!("{setting}: {name}: {e}")))
}

/// The command that runs `program` with `args`.
pub fn command(program: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(program);
    command.args(args);
    command
}

/// The text of both outputs of `program` with `args`, trimmed; the first line only when `first`.
fn version_text(program: &Path, args: &[&str], first: bool) -> Result<String, Stop> {
    let (printed, said) =
        bench_runner::outputs_of(&program.display().to_string(), &mut command(program, args))
            .map_err(Stop::Failed)?;
    let text = format!("{printed}\n{said}");
    let text = text.trim();
    Ok(if first {
        text.lines().next().unwrap_or_default().to_owned()
    } else {
        text.to_owned()
    })
}

/// The tool of Metal `name`, found by `xcrun -f`.
fn metal_tool(xcrun: &Path, name: &str) -> Result<PathBuf, Stop> {
    let printed = bench_runner::output_of(
        &xcrun.display().to_string(),
        &mut command(xcrun, &["-f", name]),
    )
    .map_err(Stop::Failed)?;
    let path = PathBuf::from(printed);
    if path.is_file() {
        Ok(path)
    } else {
        Err(Stop::Failed(format!("xcrun -f {name} gives no program")))
    }
}

/// Finds every program of the run, and reads its version. `spirv_cross` says whether a chain of
/// the run asks for SPIRV-Cross.
pub fn find(settings: &Settings, spirv_cross: bool) -> Result<Tools, Stop> {
    let slangc = on_the_path(&settings.slangc, SLANGC_VAR)?;
    let xcrun = on_the_path(&settings.xcrun, XCRUN_VAR)?;
    let metal = metal_tool(&xcrun, "metal")?;
    let metallib = metal_tool(&xcrun, "metallib")?;
    let objdump = metal_tool(&xcrun, "metal-objdump")?;
    let (spirv_cross_path, spirv_cross_version) = if spirv_cross {
        let path = on_the_path(&settings.spirv_cross, SPIRV_CROSS_VAR)?;
        let version = Value::from(version_text(&path, &["--revision"], false)?);
        (path, version)
    } else {
        (PathBuf::new(), Value::Null)
    };
    let versions = json!({
        "slangc": version_text(&slangc, &["-v"], true)?,
        "metal": version_text(&metal, &["--version"], true)?,
        "metallib": version_text(&metallib, &["--version"], true)?,
        "spirv_cross": spirv_cross_version,
    });
    Ok(Tools {
        slangc,
        spirv_cross: spirv_cross_path,
        metal,
        metallib,
        objdump,
        versions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program named by a relative path is made absolute: the steps run in the folder of their
    /// case, where the relative path would name nothing.
    #[test]
    fn a_relative_program_is_made_absolute() {
        let found = on_the_path("src/tools.rs", "TEST_SETTING");
        assert!(found.is_ok_and(|path| path.is_absolute() && path.is_file()));
    }
}
