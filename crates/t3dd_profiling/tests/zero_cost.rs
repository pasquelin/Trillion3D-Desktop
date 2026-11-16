//! Proof that instrumentation calls cost nothing in a build without instrumentation.
//!
//! The program `examples/codegen_probe.rs` is built several times, with the Cargo profiles
//! the engine uses, and the executables are compared byte for byte:
//!
//! - its bare frame loop, with no instrumentation call;
//! - the same loop calling the whole interface of `t3dd_profiling`;
//! - the bare loop with one extra operation per frame, as a control.
//!
//! Without instrumentation the first two must be the same file: not one instruction, not
//! one byte of data is added by the calls. The control must differ from them, which shows
//! that the comparison can tell two programs apart and that each build really took its
//! variant into account.
//!
//! Run with the `instrumentation` feature, the test checks the opposite: the calls must
//! change the executable. That first run builds the profiler client twice and is slow.
//!
//! The proof runs on macOS, the system of the reference machine, where building the same
//! program twice in the same place gives the same file. That is not so everywhere: some
//! linkers write the time of the build into the executable, and there two equal programs
//! would compare as different.

#![cfg(target_os = "macos")]

use std::error::Error;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use t3dd_profiling::INSTRUMENTED;

/// The example target that is built and compared.
const PROBE: &str = "codegen_probe";

/// The build-time switch the probe reads, and the values it knows.
const PROBE_VARIABLE: &str = "T3DD_PROFILING_PROBE";
const INSTRUMENTED_VARIANT: &str = "instrumented";
const CONTROL_VARIANT: &str = "control";

/// The Cargo profiles the claim is checked for: the one of everyday iteration, which
/// optimizes little, and the one that ships. The `profiling` profile is the release one
/// with symbols kept, and is only used with instrumentation.
const PROFILES: [&str; 2] = ["dev", "release"];

/// What marks, among the messages Cargo prints for a build, the one that reports a
/// compiled target, and in it the path of the executable. Fixed by the format of those
/// messages.
const ARTIFACT_MESSAGE: &str = r#""reason":"compiler-artifact""#;
const EXECUTABLE_FIELD: &str = r#""executable":""#;

#[test]
fn calls_change_the_executable_only_when_instrumentation_is_compiled_in()
-> Result<(), Box<dyn Error>> {
    for profile in PROFILES {
        let bare = build_probe(profile, None)?;
        let instrumented = build_probe(profile, Some(INSTRUMENTED_VARIANT))?;
        let control = build_probe(profile, Some(CONTROL_VARIANT))?;

        assert!(
            bare != control,
            "profile `{profile}`: the control build is the same executable as the bare \
             loop, so this comparison cannot tell two programs apart",
        );
        if INSTRUMENTED {
            assert!(
                bare != instrumented,
                "profile `{profile}`: instrumentation is compiled in, yet calling the \
                 interface left the executable unchanged",
            );
        } else {
            assert!(
                bare == instrumented,
                "profile `{profile}`: instrumentation is compiled out, yet calling the \
                 interface changed the executable ({} bytes with the calls, {} without). \
                 Build the `{PROBE}` example with and without \
                 `{PROBE_VARIABLE}={INSTRUMENTED_VARIANT}`, passing `--emit=asm` to the \
                 compiler, to see what the calls left behind",
                instrumented.len(),
                bare.len(),
            );
        }
    }
    Ok(())
}

/// Builds one variant of the probe with `profile` and returns the bytes of its executable.
///
/// Every build goes to the same directory, kept apart from the one of the workspace:
/// only the probe is rebuilt from one variant to the next. The executable read is the one
/// Cargo reports for this very build, wherever the configuration of the machine has it
/// put: a path worked out here could be the path of a file left by an earlier run.
fn build_probe(profile: &str, variant: Option<&str>) -> Result<Vec<u8>, Box<dyn Error>> {
    let target_directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join("zero_cost");
    let cargo = env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));

    let mut build = Command::new(cargo);
    build
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["build", "--quiet", "--locked"])
        .args(["--package", env!("CARGO_PKG_NAME"), "--example", PROBE])
        .args(["--profile", profile])
        .arg("--target-dir")
        .arg(&target_directory)
        // Debug information describes the source text, which differs between variants by
        // construction, and it would bring build timestamps into the executable.
        .arg("--config")
        .arg(format!("profile.{profile}.debug=false"))
        // One message per compiled target on the standard output; errors stay readable
        // on the other.
        .arg("--message-format=json-render-diagnostics");
    if INSTRUMENTED {
        build.args(["--features", "instrumentation"]);
    }
    match variant {
        Some(variant) => build.env(PROBE_VARIABLE, variant),
        None => build.env_remove(PROBE_VARIABLE),
    };

    let output = build.output()?;
    if !output.status.success() {
        return Err(format!(
            "building the probe with profile `{profile}` failed ({}):\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr),
        )
        .into());
    }

    let executable = built_executable(&String::from_utf8(output.stdout)?)?;
    fs::read(&executable)
        .map_err(|error| format!("cannot read `{}`: {error}", executable.display()).into())
}

/// Finds, in the messages Cargo printed for a build, where it put the probe executable.
fn built_executable(messages: &str) -> Result<PathBuf, Box<dyn Error>> {
    let probe_target = format!(r#""name":"{PROBE}""#);
    for message in messages.lines() {
        if !message.contains(ARTIFACT_MESSAGE) || !message.contains(&probe_target) {
            continue;
        }
        if let Some((_, path)) = message.split_once(EXECUTABLE_FIELD) {
            return json_string(path).map(PathBuf::from);
        }
    }
    Err(format!("Cargo reported no executable for `{PROBE}`:\n{messages}").into())
}

/// Reads a JSON string from just past its opening quote.
///
/// Only the escapes a path can need are read. Any other stops the test: a path read wrong
/// could be the path of another file.
fn json_string(text: &str) -> Result<String, Box<dyn Error>> {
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

#[test]
fn the_executable_is_read_from_the_messages_of_cargo() -> Result<(), Box<dyn Error>> {
    let messages = concat!(
        r#"{"reason":"compiler-artifact","target":{"name":"t3dd_profiling"},"executable":null}"#,
        "\n",
        r#"{"reason":"compiler-artifact","target":{"name":"codegen_probe"},"#,
        r#""executable":"/a \"b\"/c\\d/codegen_probe","fresh":false}"#,
        "\n",
        r#"{"reason":"build-finished","success":true}"#,
    );
    assert_eq!(
        built_executable(messages)?,
        Path::new(r#"/a "b"/c\d/codegen_probe"#)
    );

    let without_probe = r#"{"reason":"build-finished","success":true}"#;
    assert!(built_executable(without_probe).is_err());
    assert!(json_string(r"C:\u0041").is_err());
    assert!(json_string("no end").is_err());
    Ok(())
}
