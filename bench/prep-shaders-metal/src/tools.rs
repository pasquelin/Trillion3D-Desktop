//! The third-party programs the bench runs, found once before the run, and their versions.

use crate::settings::{SLANGC_VAR, SPIRV_CROSS_VAR, Settings, XCRUN_VAR};
use bench_runner::Stop;
use serde_json::{Value, json};
use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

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

/// Runs `program` with `args`, its outputs read; a failure to launch or a status other than
/// success is an error that names the program and the first lines of its error output.
pub fn output_of(program: &Path, args: &[&str]) -> Result<Output, String> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{} does not start: {e}", program.display()))?;
    if output.status.success() {
        Ok(output)
    } else {
        Err(format!(
            "{} {}: {}; {}",
            program.display(),
            args.join(" "),
            output.status,
            first_lines(&output.stderr)
        ))
    }
}

/// Fixed (structure): the lines of an error output a message keeps.
const KEPT_ERROR_LINES: usize = 6;

/// The first lines of an output, joined, for a message.
pub fn first_lines(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(KEPT_ERROR_LINES)
        .collect::<Vec<_>>()
        .join(" | ")
}

/// The text of both outputs of `program` with `args`, the standard output first.
fn both_outputs(program: &Path, args: &[&str]) -> Result<String, Stop> {
    let output = output_of(program, args).map_err(Stop::Failed)?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok(text)
}

/// The text of both outputs of `program` with `args`, trimmed; the first line only when `first`.
fn version_text(program: &Path, args: &[&str], first: bool) -> Result<String, Stop> {
    let text = both_outputs(program, args)?;
    let text = text.trim();
    Ok(if first {
        text.lines().next().unwrap_or_default().to_owned()
    } else {
        text.to_owned()
    })
}

/// The tool of Metal `name`, found by `xcrun -f`.
fn metal_tool(xcrun: &Path, name: &str) -> Result<PathBuf, Stop> {
    let output = output_of(xcrun, &["-f", name]).map_err(Stop::Failed)?;
    let path = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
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

/// The stages `slangc` knows (`slangc -h stage`), and whether one of them is a stage of tile.
pub fn slang_stages(tools: &Tools) -> Result<Value, Stop> {
    let text = both_outputs(&tools.slangc, &["-h", "stage"])?;
    let tile_stage = text
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .any(|w| w.eq_ignore_ascii_case("tile"));
    Ok(json!({
        "command": "slangc -h stage",
        "tile_stage": tile_stage,
        "text": text.split_whitespace().collect::<Vec<_>>().join(" "),
    }))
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
