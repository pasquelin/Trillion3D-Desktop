//! What the tests of the measures share: a small workspace under git, written for one
//! test, and the options of a measure that stays short.

use std::num::NonZeroUsize;

use super::{DEFAULT_PROFILE, Measure, Options};
use crate::error::Result;
use crate::process;
use crate::provenance;
use crate::test_support::TemporaryDirectory;

/// What the library of the fixture crate `leaf` holds.
pub(super) const LEAF_SOURCE: &str =
    "//! Leaf.\n\n/// Two.\npub fn two() -> u32 {\n    base::one() + 1\n}\n";

fn manifest(name: &str, dependencies: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n{dependencies}")
}

/// Runs git in the fixture, with an identity of its own: a test does not depend on the
/// configuration of whoever runs it.
pub(super) fn git(directory: &TemporaryDirectory, arguments: &[&str]) -> Result<String> {
    process::capture(
        provenance::git(directory.path())
            .args(["-c", "user.name=xtask test"])
            .args(["-c", "user.email=xtask@test.invalid"])
            .args(["-c", "commit.gpgsign=false"])
            .args(arguments),
    )
}

/// Commits everything the fixture holds.
pub(super) fn commit(directory: &TemporaryDirectory) -> Result<()> {
    git(directory, &["add", "--all"])?;
    git(directory, &["commit", "--quiet", "--message", "fixture"]).map(|_| ())
}

/// A committed workspace of three crates: the library `base`, and the library `leaf` and
/// the binary `app`, which both depend on `base` and on which nothing depends.
pub(super) fn fixture(label: &str) -> Result<TemporaryDirectory> {
    let directory = TemporaryDirectory::create(label)?;
    directory.write(".gitignore", "/target/\n")?;
    directory.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\", \"app\"]\n",
    )?;
    directory.write("crates/base/Cargo.toml", &manifest("base", ""))?;
    directory.write(
        "crates/base/src/lib.rs",
        "//! Base.\n\n/// One.\npub fn one() -> u32 {\n    1\n}\n",
    )?;
    directory.write(
        "crates/leaf/Cargo.toml",
        &manifest("leaf", "[dependencies]\nbase = { path = \"../base\" }\n"),
    )?;
    directory.write("crates/leaf/src/lib.rs", LEAF_SOURCE)?;
    directory.write(
        "app/Cargo.toml",
        &manifest(
            "app",
            "[dependencies]\nbase = { path = \"../crates/base\" }\n",
        ),
    )?;
    directory.write(
        "app/src/main.rs",
        "//! App.\n\nfn main() {\n    println!(\"{}\", base::one());\n}\n",
    )?;
    git(&directory, &["init", "--quiet"])?;
    commit(&directory)?;
    Ok(directory)
}

/// The options of a measure of the fixture: one trial, the leaf crate `leaf`, the
/// defaults for the rest.
pub(super) fn options(measure: Measure) -> Options {
    Options {
        measure,
        trials: NonZeroUsize::MIN,
        profile: DEFAULT_PROFILE.to_owned(),
        modified_crate: "leaf".to_owned(),
        allow_dependents: false,
        build_directory: None,
        keep_build_directory: false,
        output: None,
        cargo_arguments: Vec::new(),
    }
}
