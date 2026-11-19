//! What the tests that build an example of this crate share: the build itself, and
//! reading, in the messages Cargo prints for it, where it put the executable.

use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What marks, among the messages Cargo prints for a build, the one that reports a
/// compiled target, and in it the path of the executable. Fixed by the format of those
/// messages.
const ARTIFACT_MESSAGE: &str = r#""reason":"compiler-artifact""#;
const EXECUTABLE_FIELD: &str = r#""executable":""#;

/// Builds the example `example` of this crate, with the arguments `configure` adds, in
/// `subdirectory` of the directory Cargo gives the tests, kept apart from the one of the
/// workspace: where Cargo put its executable.
///
/// The executable is the one Cargo reports for this very build, wherever the
/// configuration of the machine has it put: a path worked out here could be the path of a
/// file left by an earlier run.
pub fn build_example(
    subdirectory: &str,
    example: &str,
    configure: impl FnOnce(&mut Command),
) -> Result<PathBuf, Box<dyn Error>> {
    let cargo = env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let mut build = Command::new(cargo);
    build
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["build", "--quiet", "--locked"])
        .args(["--package", env!("CARGO_PKG_NAME"), "--example", example])
        .arg("--target-dir")
        .arg(Path::new(env!("CARGO_TARGET_TMPDIR")).join(subdirectory))
        // One message per compiled target on the standard output; errors stay readable
        // on the other.
        .arg("--message-format=json-render-diagnostics");
    configure(&mut build);

    let output = build.output()?;
    if !output.status.success() {
        return Err(format!(
            "building `{example}` with {:?} failed ({}):\n{}",
            build.get_args().collect::<Vec<_>>(),
            output.status,
            String::from_utf8_lossy(&output.stderr),
        )
        .into());
    }
    built_executable(&String::from_utf8(output.stdout)?, example)
}

/// Finds, in the messages Cargo printed for a build, where it put the executable of the
/// example `example`.
pub fn built_executable(messages: &str, example: &str) -> Result<PathBuf, Box<dyn Error>> {
    let target = format!(r#""name":"{example}""#);
    for message in messages.lines() {
        if !message.contains(ARTIFACT_MESSAGE) || !message.contains(&target) {
            continue;
        }
        if let Some((_, path)) = message.split_once(EXECUTABLE_FIELD) {
            return json_string(path).map(PathBuf::from);
        }
    }
    Err(format!("Cargo reported no executable for `{example}`:\n{messages}").into())
}

/// Reads a JSON string from just past its opening quote.
///
/// Only the escapes a path can need are read. Any other stops the test: a path read wrong
/// could be the path of another file.
pub fn json_string(text: &str) -> Result<String, Box<dyn Error>> {
    let mut value = String::new();
    let mut characters = text.chars();
    loop {
        match characters.next() {
            Some('"') => return Ok(value),
            Some('\\') => match characters.next() {
                Some(escaped @ ('"' | '\\' | '/')) => value.push(escaped),
                other => return Err(format!("escape {other:?} not read in `{text}`").into()),
            },
            Some(character) => value.push(character),
            None => return Err(format!("string without an end: `{text}`").into()),
        }
    }
}
