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
//! Without instrumentation, the proof is made twice: with the crate's default features,
//! and with the feature `sink-platform` on, which is reserved for the tracer of each
//! platform and must add nothing to an executable while it is not wired to one. Each
//! comparison is between builds of the same features: two sets of features give two
//! builds of the crate, whose symbols bear different names.
//!
//! The proof runs on macOS, the system of the reference machine, where building the same
//! program twice in the same place gives the same file. That is not so everywhere: some
//! linkers write the time of the build into the executable, and there two equal programs
//! would compare as different.

#![cfg(target_os = "macos")]

mod support;

use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::{env, fs};

use support::{built_executable, json_string};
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

/// The sets of features of `t3dd_profiling` each comparison is made with.
const WITHOUT_INSTRUMENTATION: [&[&str]; 2] = [&[], &["sink-platform"]];
const WITH_INSTRUMENTATION: [&[&str]; 1] = [&["instrumentation"]];

#[test]
fn calls_change_the_executable_only_when_instrumentation_is_compiled_in()
-> Result<(), Box<dyn Error>> {
    let feature_sets: &[&[&str]] = if INSTRUMENTED {
        &WITH_INSTRUMENTATION
    } else {
        &WITHOUT_INSTRUMENTATION
    };
    for &features in feature_sets {
        for profile in PROFILES {
            let bare = build_probe(profile, None, features)?;
            let instrumented = build_probe(profile, Some(INSTRUMENTED_VARIANT), features)?;
            let control = build_probe(profile, Some(CONTROL_VARIANT), features)?;

            assert!(
                bare != control,
                "profile `{profile}`, features {features:?}: the control build is the same \
                 executable as the bare loop, so this comparison cannot tell two programs \
                 apart",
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
                    "profile `{profile}`, features {features:?}: instrumentation is compiled \
                     out, yet calling the interface changed the executable ({} bytes with the \
                     calls, {} without). Build the `{PROBE}` example with and without \
                     `{PROBE_VARIABLE}={INSTRUMENTED_VARIANT}`, passing `--emit=asm` to the \
                     compiler, to see what the calls left behind",
                    instrumented.len(),
                    bare.len(),
                );
            }
        }
    }
    Ok(())
}

/// Builds one variant of the probe with `profile` and the `features` of `t3dd_profiling`,
/// and returns the bytes of its executable.
///
/// Every build goes to the same directory, kept apart from the one of the workspace:
/// only the probe is rebuilt from one variant to the next. The executable read is the one
/// Cargo reports for this very build, wherever the configuration of the machine has it
/// put: a path worked out here could be the path of a file left by an earlier run.
fn build_probe(
    profile: &str,
    variant: Option<&str>,
    features: &[&str],
) -> Result<Vec<u8>, Box<dyn Error>> {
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
    if !features.is_empty() {
        build.arg("--features").arg(features.join(","));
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

    let executable = built_executable(&String::from_utf8(output.stdout)?, PROBE)?;
    fs::read(&executable)
        .map_err(|error| format!("cannot read `{}`: {error}", executable.display()).into())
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
        built_executable(messages, PROBE)?,
        Path::new(r#"/a "b"/c\d/codegen_probe"#)
    );

    let without_probe = r#"{"reason":"build-finished","success":true}"#;
    assert!(built_executable(without_probe, PROBE).is_err());
    assert!(json_string(r"C:\u0041").is_err());
    assert!(json_string("no end").is_err());
    Ok(())
}
