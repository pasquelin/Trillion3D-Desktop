//! What the tests of the benches share, written once, behind two barriers: the option
//! `test-support` (a bench asks it in its `[dev-dependencies]`: no build of a bench carries it)
//! and the debug assertions, which no build of a measure has: a level of CPU and the
//! description of a build made by hand, the check that a bench pins the profile its manifest
//! writes, the root of the repository and the folder of a test.

use crate::cpu::{DESCRIBED_ARCH, DESCRIBED_DEBUG_ASSERTIONS, DESCRIBED_FEATURES};
use crate::{CpuLevel, ProcessList, SplitMix64};
use core::sync::atomic::{AtomicU64, Ordering};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

pub use crate::profile::{pinned_profile_mismatch, profile_table, toolchain_mismatch};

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
/// Unix other than Linux (`pid=,ppid=,pgid=,lstart=`: on each line the number, the parent, the
/// group, and the start, all the rest of the line): what a test of a stop reads instead of the
/// machine.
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
/// under it.
///
/// # Panics
///
/// Never in this repository: this crate lies at `bench/shared`, two folders under its root.
pub fn repository_root() -> &'static Path {
    let Some(root) = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2) else {
        panic!("bench/shared lies two folders under the root of the repository");
    };
    root
}

/// Fixed (format): the file, never made, that git run by a test reads as the configuration of the
/// person and of the system, under the folder of the test: none of theirs reaches the test.
pub const ABSENT_GIT_CONFIGURATION: &str = ".git-absent-configuration";

/// git as the tools run it ([`crate::git_command`]) in `folder`, with none of the configuration of
/// whoever runs the test: the one writing of that isolation for the tests of the tooling (`xtask`,
/// `tools/conformity`); each adds its own `-c` settings.
pub fn isolated_git(folder: &Path) -> std::process::Command {
    let mut command = crate::git_command(folder);
    command
        .env("GIT_CONFIG_GLOBAL", folder.join(ABSENT_GIT_CONFIGURATION))
        .env("GIT_CONFIG_NOSYSTEM", "1");
    command
}

/// The texts `list`, owned: what a test gives where a bench takes its words or its settings.
pub fn owned(list: &[&str]) -> Vec<String> {
    list.iter().map(|text| (*text).to_owned()).collect()
}

/// Numbers the folders of the tests of a process apart, mixed into the token of each.
static FOLDERS: AtomicU64 = AtomicU64::new(0);

/// Fixed (structure): the names a new folder of a test tries before the test fails: each meets a
/// folder already there only when another process, or another test of this one, drew the same
/// token, or a folder was left by a process stopped short.
const NAME_TRIES: u32 = 64;

/// A folder of its own for one test, new and empty, under the system's temporary folder, named
/// `t3dd-bench-test-<test>-<token>`, the token drawn for it; removed when it goes, the test passed
/// or failed. The one writing of the folder of a test of this crate, of the benches and of
/// `tools/conformity` (`001-socle-du-moteur-et-reglages/amendements/107-le-dossier-d-un-essai-la-racine-du-depot-et-git-isole.md`), made as the engine's is (`001-socle-du-moteur-et-reglages/amendements/067-les-aides-d-essai-du-socle-de-la-facade-et-de-l-hote.md` point 7 (b)):
/// `create_dir` refuses a name already there, and nothing is removed before.
#[must_use = "the folder is removed when the value goes"]
pub struct TestFolder(PathBuf);

impl TestFolder {
    /// A new, empty folder for the test `test`.
    ///
    /// # Panics
    ///
    /// When the folder cannot be made, or every name tried is already there.
    pub fn new(test: &str) -> Self {
        let base = std::env::temp_dir();
        let instant = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos() as u64);
        let start = instant ^ (u64::from(std::process::id()) << 32);
        for _ in 0..NAME_TRIES {
            // Each token drawn from the start and the count of this try: a name already there is
            // refused by `create_dir`, and the next count draws another.
            let count = FOLDERS.fetch_add(1, Ordering::Relaxed);
            let token = SplitMix64::new(start ^ count).next_u64() as u32;
            let path = base.join(format!("t3dd-bench-test-{test}-{token:08x}"));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("the folder of a test {} is made: {error}", path.display()),
            }
        }
        panic!(
            "no new folder of a test in {} after {NAME_TRIES} names",
            base.display()
        )
    }

    /// The folder of the test `test` holding `files`: each a path under it and its text.
    pub fn with(test: &str, files: &[(&str, &str)]) -> Self {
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

impl std::ops::Deref for TestFolder {
    type Target = std::path::Path;

    fn deref(&self) -> &std::path::Path {
        &self.0
    }
}

impl AsRef<std::path::Path> for TestFolder {
    fn as_ref(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        // Nothing to say when it is already gone.
        let _gone = std::fs::remove_dir_all(&self.0);
    }
}
