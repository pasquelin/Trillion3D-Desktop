//! What the tests of the measures share: a small workspace under git, written for one
//! test, and the options of a measure that stays short.

use std::num::NonZeroUsize;

use super::{DEFAULT_PROFILE, Measure, Options, Seed};
use crate::error::Result;
use crate::test_support::{TemporaryDirectory, commit, package_manifest};
use crate::workspace::Workspace;

/// What the library of the fixture crate `leaf` holds.
pub(super) const LEAF_SOURCE: &str =
    "//! Leaf.\n\n/// Two.\npub fn two() -> u32 {\n    base::one() + 1\n}\n";

/// A committed workspace of four crates: the library `base`; the library `leaf` and the
/// binary `app`, which both depend on `base` and on which nothing depends; and the
/// library `tool`, a member that a plain `cargo build` leaves out.
pub(super) fn fixture(label: &str) -> Result<TemporaryDirectory> {
    let directory = TemporaryDirectory::create(label)?;
    directory.write(".gitignore", "/target/\n")?;
    directory.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\", \"app\", \"tool\"]\n\
         default-members = [\"crates/*\", \"app\"]\n",
    )?;
    directory.write("crates/base/Cargo.toml", &package_manifest("base", ""))?;
    directory.write(
        "crates/base/src/lib.rs",
        "//! Base.\n\n/// One.\npub fn one() -> u32 {\n    1\n}\n",
    )?;
    directory.write(
        "crates/leaf/Cargo.toml",
        &package_manifest("leaf", "[dependencies]\nbase = { path = \"../base\" }\n"),
    )?;
    directory.write("crates/leaf/src/lib.rs", LEAF_SOURCE)?;
    directory.write(
        "app/Cargo.toml",
        &package_manifest(
            "app",
            "[dependencies]\nbase = { path = \"../crates/base\" }\n",
        ),
    )?;
    directory.write(
        "app/src/main.rs",
        "//! App.\n\nfn main() {\n    println!(\"{}\", base::one());\n}\n",
    )?;
    directory.write("tool/Cargo.toml", &package_manifest("tool", ""))?;
    directory.write("tool/src/lib.rs", "//! Tool.\n")?;
    commit(&directory)?;
    Ok(directory)
}

/// A workspace that exists only as its description: enough to place a layout. Its
/// directory is a repository, as every workspace a measure runs on.
pub(super) fn described(directory: &TemporaryDirectory) -> Result<Workspace> {
    directory.write("README", "")?;
    commit(directory)?;
    Ok(Workspace::new(
        directory.path().to_path_buf(),
        directory.path().join("target"),
        Vec::new(),
        Vec::new(),
    ))
}

/// The options of a measure of the fixture: one trial, the leaf crate `leaf`, the
/// defaults for the rest, those of the settings read from their declarations.
pub(super) fn options(measure: Measure) -> Options {
    let settings = crate::settings::BuildTimeSettings::default();
    Options {
        measure,
        trials: NonZeroUsize::MIN,
        profile: DEFAULT_PROFILE.to_owned(),
        modified_crate: "leaf".to_owned(),
        allow_dependents: false,
        build_directory: None,
        keep_build_directory: false,
        cargo_color: settings.cargo_color.color(),
        trial_timeout: None,
        seed: Seed::None,
        cargo_arguments: Vec::new(),
        failed_log_lines: usize::try_from(settings.failed_log_lines).unwrap_or(usize::MAX),
        log_read_chunk_bytes: std::num::NonZeroU64::new(u64::from(settings.log_read_chunk_bytes))
            .unwrap_or(std::num::NonZeroU64::MIN),
    }
}
