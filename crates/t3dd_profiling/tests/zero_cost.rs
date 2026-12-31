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
//! Without instrumentation, the proof also shows that the feature `sink-platform`, reserved
//! for the tracer of each platform and compiled empty (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md`,
//! §15.17), adds nothing: the loop that calls the whole interface, built with the release
//! profile and the feature on, is the same file as the same loop built with it off. One
//! build more. In the release profile only: the dev profile keeps in the file the names of
//! the probe's own functions, which carry a hash of the features of its dependencies, so
//! two sets of features give two files whatever the code.
//!
//! Every build of the probe is linked without the identifier the linker of macOS derives
//! from its inputs (`-no_uuid`): that identifier, and the signature that covers it, change
//! with the features of a dependency even when the code and the data do not.
//!
//! The proof runs on macOS, the system of the reference machine, where building the same
//! program twice in the same place gives the same file. That is not so everywhere: some
//! linkers write the time of the build into the executable, and there two equal programs
//! would compare as different.

#![cfg(target_os = "macos")]

mod support;

use std::error::Error;
use std::fs;
use std::path::Path;

use support::{build_example, built_executable, json_string};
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

/// The features of `t3dd_profiling` the comparison is made with, without instrumentation
/// and with it.
const WITHOUT_INSTRUMENTATION: &[&str] = &[];
const WITH_INSTRUMENTATION: &[&str] = &["instrumentation"];

/// The features of the build that shows the reserved platform sink adds nothing, and the
/// profile it is made with: the one that ships.
const WITH_PLATFORM_SINK: &[&str] = &["sink-platform"];
const PLATFORM_SINK_PROFILE: &str = "release";

/// What the final link of every build of the probe is given: no identifier derived from
/// the inputs of the link (see the head of this file).
const PROBE_LINK_ARGUMENTS: [&str; 2] = ["-C", "link-arg=-Wl,-no_uuid"];

#[test]
fn calls_change_the_executable_only_when_instrumentation_is_compiled_in()
-> Result<(), Box<dyn Error>> {
    let features = if INSTRUMENTED {
        WITH_INSTRUMENTATION
    } else {
        WITHOUT_INSTRUMENTATION
    };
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
            if profile == PLATFORM_SINK_PROFILE {
                // The reference is the build just made, with the option off.
                let with_sink =
                    build_probe(profile, Some(INSTRUMENTED_VARIANT), WITH_PLATFORM_SINK)?;
                assert!(
                    with_sink == instrumented,
                    "profile `{profile}`: the feature `sink-platform` is compiled empty, yet \
                     it changed the executable ({} bytes with it, {} without)",
                    with_sink.len(),
                    instrumented.len(),
                );
            }
        }
    }
    Ok(())
}

/// Builds one variant of the probe with `profile` and the `features` of `t3dd_profiling`,
/// and returns the bytes of its executable.
///
/// Every build goes to the same directory: only the probe is rebuilt from one variant to
/// the next.
fn build_probe(
    profile: &str,
    variant: Option<&str>,
    features: &[&str],
) -> Result<Vec<u8>, Box<dyn Error>> {
    let executable = build_example(PROBE, profile, |build| {
        if !features.is_empty() {
            build.arg("--features").arg(features.join(","));
        }
        build.arg("--").args(PROBE_LINK_ARGUMENTS);
        match variant {
            Some(variant) => build.env(PROBE_VARIABLE, variant),
            None => build.env_remove(PROBE_VARIABLE),
        };
    })?;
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
