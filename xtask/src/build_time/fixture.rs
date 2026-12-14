//! What the tests of the measures share: a small workspace under git, written for one
//! test, and the options of a measure that stays short.

use std::num::NonZeroUsize;
use std::path::Path;

use super::{DEFAULT_BUILD_SUBDIRECTORY, DEFAULT_PROFILE, Measure, Options, Seed};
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
    let directory = TemporaryDirectory::create(label);
    directory.write(t3dd_project::IGNORE_FILE, "/target/\n");
    directory.write(
        crate::workspace::MANIFEST,
        "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\", \"app\", \"tool\"]\n\
         default-members = [\"crates/*\", \"app\"]\n",
    );
    directory.write("crates/base/Cargo.toml", &package_manifest("base", ""));
    directory.write(
        "crates/base/src/lib.rs",
        "//! Base.\n\n/// One.\npub fn one() -> u32 {\n    1\n}\n",
    );
    directory.write(
        "crates/leaf/Cargo.toml",
        &package_manifest("leaf", "[dependencies]\nbase = { path = \"../base\" }\n"),
    );
    directory.write("crates/leaf/src/lib.rs", LEAF_SOURCE);
    directory.write(
        "app/Cargo.toml",
        &package_manifest(
            "app",
            "[dependencies]\nbase = { path = \"../crates/base\" }\n",
        ),
    );
    directory.write(
        "app/src/main.rs",
        "//! App.\n\nfn main() {\n    println!(\"{}\", base::one());\n}\n",
    );
    directory.write("tool/Cargo.toml", &package_manifest("tool", ""));
    directory.write("tool/src/lib.rs", "//! Tool.\n");
    commit(&directory)?;
    Ok(directory)
}

/// A workspace that exists only as its description: enough to place a layout. Its
/// directory is a repository, as every workspace a measure runs on.
pub(super) fn described(directory: &TemporaryDirectory) -> Result<Workspace> {
    directory.write("README", "");
    commit(directory)?;
    Ok(Workspace::new(
        directory.path().to_path_buf(),
        directory
            .path()
            .join(crate::workspace::DEFAULT_BUILD_FOLDER),
        Vec::new(),
        Vec::new(),
    ))
}

/// The options of a measure of the fixture: one trial, the leaf crate `leaf`, the build
/// directory `target/xtask/build-time` of the fixture, the defaults for the rest, those of
/// the settings read from their declarations; a default out of
/// its bounds is the error said.
pub(super) fn options(measure: Measure) -> Result<Options> {
    let settings = crate::settings::BuildTimeSettings::default();
    Ok(Options {
        measure,
        trials: NonZeroUsize::MIN,
        profile: DEFAULT_PROFILE.to_owned(),
        modified_crate: Some("leaf".to_owned()),
        allow_dependents: false,
        // Named, relative to the fixture: never the default under the target directory, which
        // the environment of the check (`CARGO_TARGET_DIR`) or a configuration of Cargo may move
        // into one shared by every test, with one lock.
        build_directory: Some(
            Path::new(crate::workspace::DEFAULT_BUILD_FOLDER).join(DEFAULT_BUILD_SUBDIRECTORY),
        ),
        keep_build_directory: false,
        cargo_color: settings.cargo_color.color(),
        trial_timeout: None,
        seed: Seed::None,
        cargo_arguments: Vec::new(),
        failed_log_lines: settings.shown_log_lines(),
        log_read_chunk_bytes: settings.log_chunk()?,
        stop_reads: settings.stop_tries()?,
        stop_read_pause: settings.stop_read_pause(),
        stop_rounds: settings.stop_round_count()?,
        #[cfg(unix)]
        frozen_poll: settings.frozen_poll()?,
    })
}
