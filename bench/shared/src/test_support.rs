//! What the tests of the benches share, written once, behind two barriers: the option
//! `test-support` (a bench asks it in its `[dev-dependencies]`: no build of a bench carries it)
//! and the debug assertions, which no build of a measure has: a level of CPU and the
//! description of a build made by hand, and the check that a bench pins the profile its
//! manifest writes.

use crate::cpu::{DESCRIBED_ARCH, DESCRIBED_DEBUG_ASSERTIONS, DESCRIBED_FEATURES};
use crate::{CpuLevel, ProcessList};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

pub use crate::profile::{pinned_profile_mismatch, profile_table};

/// A level `level` of `arch` on `host`, its name and `native` with the same `features` (no
/// gap), the compiler's default with none, the compiler knowing that level alone.
pub fn cpu_level(host: &str, level: &str, arch: &str, features: &[&str]) -> CpuLevel {
    let features = owned(features);
    CpuLevel {
        version: String::new(),
        host: host.to_owned(),
        level: level.to_owned(),
        arch: arch.to_owned(),
        level_features: features.clone(),
        features,
        default_features: Vec::new(),
        known_levels: vec![level.to_owned()],
        read_in: PathBuf::new(),
    }
}

/// The extensions the tests of the benches give a level that has the two its floor lacks
/// (`apple-m2` over `apple-m1`), sorted.
pub const M2_FEATURES: [&str; 3] = ["bf16", "i8mm", "neon"];

/// A level `level` of an aarch64 host of Apple's systems, with `features` ([`cpu_level`]): the
/// level most tests of the benches check a build against ([`M2_FEATURES`]).
pub fn aarch64_level(level: &str, features: &[&str]) -> CpuLevel {
    cpu_level("aarch64-apple-darwin", level, "aarch64", features)
}

/// A level `level` of an x86-64 Linux host, with `features` ([`cpu_level`]): what a test gives to
/// see that a build is made for the host read, never for the host of the machine of measure.
pub fn x86_64_level(level: &str, features: &[&str]) -> CpuLevel {
    cpu_level("x86_64-unknown-linux-gnu", level, "x86_64", features)
}

/// What a measured program says of its build (`--describe`): its architecture `arch`, the
/// features `names`, those in `on` on, and its debug assertions `debug`.
pub fn described(arch: &str, names: &[&str], on: &[&str], debug: bool) -> Value {
    let features: Map<String, Value> = names
        .iter()
        .map(|n| ((*n).to_owned(), json!(on.contains(n))))
        .collect();
    json!({ DESCRIBED_ARCH: arch, DESCRIBED_FEATURES: features, DESCRIBED_DEBUG_ASSERTIONS: debug })
}

/// The processes `listing` holds, written as the listing of `ps` the stop of a tree reads on a
/// Unix other than Linux (`pid=,ppid=,lstart=`: on each line the number, the parent, and the
/// start, all the rest of the line): what a test of a stop reads instead of the machine.
pub fn process_list(listing: &str) -> Result<ProcessList, String> {
    ProcessList::from_listing(listing)
}

/// The processes `listing` holds, written as PowerShell lists them for the stop of a tree on
/// Windows (first the time of the reading, then on each line the number, the parent, and the
/// time of creation, all numbers), read as
/// the stop reads them there: what a test of the rounds of that stop reads instead of the
/// machine.
pub fn windows_process_list(listing: &str) -> Result<ProcessList, String> {
    crate::windows_list(listing)
}

/// The root of the repository: two folders above this crate (`bench/shared`), wherever the test
/// that reads it lies. The one writing of it for the tests of the benches and of the tooling
/// (`xtask`, `tools/conformity`).
///
/// The path is clean, without `..`: a tool that compares it to the paths it reads finds them
/// under it. A crate folder always has its two parents; were it not so, the same folder is given
/// unresolved.
pub fn repository_root() -> &'static Path {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.ancestors()
        .nth(2)
        .unwrap_or_else(|| Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")))
}

/// The texts `list`, owned: what a test gives where a bench takes its words or its settings.
pub fn owned(list: &[&str]) -> Vec<String> {
    list.iter().map(|text| (*text).to_owned()).collect()
}

/// A folder of its own for one test of the crate, under the system's temporary folder, named
/// after the test and the process: made empty, and removed when it goes, the test passed or
/// failed. The one cleaning of a folder of a test of the crate.
#[cfg(test)]
pub(crate) struct TestFolder(PathBuf);

#[cfg(test)]
impl TestFolder {
    /// The folder of the test `test`, made empty.
    pub(crate) fn new(test: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("bench-runner-{}-{test}", std::process::id()));
        // Nothing to say when none was left.
        let _absent = std::fs::remove_dir_all(&folder);
        assert!(
            std::fs::create_dir_all(&folder).is_ok(),
            "{}",
            folder.display()
        );
        Self(folder)
    }

    /// The folder of the test `test` holding `files`: each a path under it and its text.
    pub(crate) fn with(test: &str, files: &[(&str, &str)]) -> Self {
        let folder = Self::new(test);
        for (path, text) in files {
            let file = folder.join(path);
            let written = file
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&file, text));
            assert!(written.is_ok(), "{written:?}");
        }
        folder
    }
}

#[cfg(test)]
impl std::ops::Deref for TestFolder {
    type Target = std::path::Path;

    fn deref(&self) -> &std::path::Path {
        &self.0
    }
}

#[cfg(test)]
impl AsRef<std::path::Path> for TestFolder {
    fn as_ref(&self) -> &std::path::Path {
        &self.0
    }
}

#[cfg(test)]
impl Drop for TestFolder {
    fn drop(&mut self) {
        // Nothing to say when it is already gone.
        let _gone = std::fs::remove_dir_all(&self.0);
    }
}
