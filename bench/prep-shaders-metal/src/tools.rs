//! The third-party programs the bench runs, found once before the run, and their versions.

use crate::settings::Settings;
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
/// of that name in a folder of the path.
fn on_the_path(name: &str, setting: &str) -> Result<PathBuf, Stop> {
    let given = Path::new(name);
    if given.components().count() > 1 {
        return if given.is_file() {
            Ok(given.to_path_buf())
        } else {
            Err(Stop::Failed(format!("{setting}: no program at {name}")))
        };
    }
    let path = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&path)
        .map(|folder| folder.join(name))
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| {
            Stop::Failed(format!(
                "{name} is not on the path; install it or name it with {setting}"
            ))
        })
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

/// The text of both outputs of `program` with `args`, trimmed; the first line only when `first`.
fn version_text(program: &Path, args: &[&str], first: bool) -> Result<String, Stop> {
    let output = output_of(program, args).map_err(Stop::Failed)?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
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
    let slangc = on_the_path(&settings.slangc, "T3DD_PREP_SHADERS_METAL_SLANGC")?;
    let xcrun = on_the_path(&settings.xcrun, "T3DD_PREP_SHADERS_METAL_XCRUN")?;
    let metal = metal_tool(&xcrun, "metal")?;
    let metallib = metal_tool(&xcrun, "metallib")?;
    let objdump = metal_tool(&xcrun, "metal-objdump")?;
    let spirv_cross_path = if spirv_cross {
        on_the_path(&settings.spirv_cross, "T3DD_PREP_SHADERS_METAL_SPIRV_CROSS")?
    } else {
        PathBuf::new()
    };
    let spirv_cross_version = if spirv_cross {
        Value::from(version_text(&spirv_cross_path, &["--revision"], false)?)
    } else {
        Value::Null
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
    let output = output_of(&tools.slangc, &["-h", "stage"]).map_err(Stop::Failed)?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    let words: Vec<String> = text
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    Ok(json!({
        "command": "slangc -h stage",
        "tile_stage": words.iter().any(|w| w == "tile"),
        "text": text.split_whitespace().collect::<Vec<_>>().join(" "),
    }))
}
