//! The common frame of the two builds (docs/design/ordonnanceur.md, amendment 34, point 10 (2)
//! and point 30 (c)): one source of the measured program, written once and built twice, where
//! only the crate `t3dd_tasks` changes. Each build is made in a temporary copy of the repository
//! at the bench's commit, outside the repository, where `crates/t3dd_tasks` is put back as it is
//! at the head in one and at the reference in the other: every other crate, the measured
//! program and its lock file, the manifest of the workspace, the Cargo configuration and the
//! toolchain are the bench's, the same in both. The same profile (`game-release`, which
//! unwinds), the same CPU level, the same command. Nothing is written in the repository; the
//! copies and their builds go with the run folder (DEC-131).

use bench_runner::{CpuLevel, GIT_REDIRECTING_VARIABLES, Stop, command_line, output_of};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The crate measured, relative to the root of the repository.
pub const TASKS_CRATE: &str = "crates/t3dd_tasks";
/// The measured program, relative to the root, and the way back.
pub const TIMED: &str = "bench/ordonnanceur/timed";
const TIMED_TO_ROOT: &str = "../../..";
/// The build folder, at the root of a copy.
const BUILD_FOLDER: &str = "target";
/// The profile of a shipped game, which unwinds (DEC-204): the cleanup pads the measure looks at
/// exist only there.
pub const PROFILE: &str = "game-release";
/// The measured program, as `ps` names it.
pub const TIMED_PROGRAM: &str = "ordonnanceur-timed";

/// The profile `game-release` of `timed/Cargo.toml` — the release profile of the engine, which
/// unwinds — given again by `--config`, so that a Cargo configuration file cannot change it.
const PINNED_PROFILE: &[&str] = &[
    "profile.game-release.opt-level=3",
    "profile.game-release.lto=\"fat\"",
    "profile.game-release.codegen-units=1",
    "profile.game-release.panic=\"unwind\"",
    "profile.game-release.debug-assertions=false",
    "profile.game-release.overflow-checks=false",
    "profile.game-release.incremental=false",
];

/// One of the two builds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Build {
    /// The crate as the reference has it.
    Reference,
    /// The crate as the head has it.
    Head,
}

impl Build {
    /// Both builds, in the order they are made and launched first.
    pub const BOTH: &[Build] = &[Build::Reference, Build::Head];

    /// Its name, in the result and as the folder of its copy.
    pub fn name(self) -> &'static str {
        match self {
            Build::Reference => "reference",
            Build::Head => "head",
        }
    }
}

/// A copy of the repository for one build.
pub struct WorkCopy {
    pub build: Build,
    /// Its root.
    pub root: PathBuf,
}

/// Unpacks the tree of `commit` — the `paths` of it, or all of it — into `into`, through
/// `git archive` read by `tar`: nothing is written in the repository, not even its index.
fn extract(repository: &Path, commit: &str, paths: &[&str], into: &Path) -> Result<(), Stop> {
    let mut archive = Command::new("git");
    for variable in GIT_REDIRECTING_VARIABLES {
        archive.env_remove(variable);
    }
    let mut archive = archive
        .arg("--no-optional-locks")
        .args(["archive", "--format=tar", commit, "--"])
        .args(paths)
        .current_dir(repository)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Stop::Failed(format!("git archive {commit}: {e}")))?;
    let stream = archive
        .stdout
        .take()
        .ok_or_else(|| Stop::Failed(format!("git archive {commit}: no output")))?;
    let unpacked = Command::new("tar")
        .args(["-x", "-f", "-", "-C"])
        .arg(into)
        .stdin(stream)
        .output();
    let archived = archive
        .wait_with_output()
        .map_err(|e| Stop::Failed(format!("git archive {commit}: {e}")))?;
    let unpacked = unpacked.map_err(|e| Stop::Failed(format!("tar: {e}")))?;
    // Both said when either failed: a `tar` that stops (a full disk) ends `git archive` on a
    // broken pipe, and a `git archive` that fails leaves `tar` an archive cut short.
    if !archived.status.success() || !unpacked.status.success() {
        return Err(Stop::Failed(format!(
            "git archive {commit}: {}: {}; tar, into {}: {}: {}",
            archived.status,
            String::from_utf8_lossy(&archived.stderr).trim(),
            into.display(),
            unpacked.status,
            String::from_utf8_lossy(&unpacked.stderr).trim()
        )));
    }
    Ok(())
}

/// The copy of `build` in `into`, made new: the tree of `bench_commit`, then the crate measured
/// put back as it is at `crate_commit`, its files of the bench's commit removed first (a file
/// the crate does not have at `crate_commit` is not left).
pub fn make(
    repository: &Path,
    bench_commit: &str,
    build: Build,
    crate_commit: &str,
    into: PathBuf,
) -> Result<WorkCopy, Stop> {
    let failed = |what: &Path, e: std::io::Error| Stop::Failed(format!("{}: {e}", what.display()));
    fs::create_dir(&into).map_err(|e| failed(&into, e))?;
    extract(repository, bench_commit, &[], &into)?;
    let tasks = into.join(TASKS_CRATE);
    fs::remove_dir_all(&tasks).map_err(|e| failed(&tasks, e))?;
    extract(repository, crate_commit, &[TASKS_CRATE], &into)?;
    if !tasks.join("Cargo.toml").is_file() {
        return Err(Stop::Failed(format!(
            "the copy of the {} has no {TASKS_CRATE} of {crate_commit}",
            build.name()
        )));
    }
    Ok(WorkCopy { build, root: into })
}

/// The arguments of the build at the level of `cpu`, run in the measured program's folder of a
/// copy.
pub fn build_args(cpu: &CpuLevel) -> Vec<String> {
    let mut args = vec![
        "build".to_owned(),
        "--profile".to_owned(),
        PROFILE.to_owned(),
        "--locked".to_owned(),
        "--target-dir".to_owned(),
        format!("{TIMED_TO_ROOT}/{BUILD_FOLDER}"),
        "--config".to_owned(),
        cpu.rustflags_config(),
    ];
    for &setting in PINNED_PROFILE {
        args.extend(["--config".to_owned(), setting.to_owned()]);
    }
    args
}

/// The build at the level of `cpu`, as a line that runs again from the root of a copy.
pub fn replay_build(cpu: &CpuLevel) -> String {
    let mut words = vec!["cargo".to_owned()];
    words.extend(build_args(cpu));
    format!("(cd {TIMED} && {})", command_line(&words))
}

impl WorkCopy {
    /// The measured program of this copy, once built.
    pub fn program(&self) -> PathBuf {
        self.root
            .join(BUILD_FOLDER)
            .join(PROFILE)
            .join(format!("{TIMED_PROGRAM}{}", std::env::consts::EXE_SUFFIX))
    }

    /// The folder of the measured program in this copy.
    pub fn timed(&self) -> PathBuf {
        self.root.join(TIMED)
    }

    /// Builds the measured program of this copy at the level of `cpu`.
    pub fn build(&self, cpu: &CpuLevel) -> Result<(), Stop> {
        output_of(
            "cargo",
            Command::new("cargo")
                .args(build_args(cpu))
                .current_dir(self.timed()),
        )
        .map(drop)
        .map_err(|e| {
            Stop::Failed(format!(
                "the build of the {} failed: {e}",
                self.build.name()
            ))
        })
    }
}

/// Whether a build is the one asked for, or why not: the check every bench shares
/// (`CpuLevel::check_described`), then this bench's own: no debug assertions, and a profile that
/// unwinds.
pub fn built_as_asked(compiled: &Value, cpu: &CpuLevel) -> Result<(), String> {
    cpu.check_described(compiled)?;
    if compiled["debug_assertions"].as_bool() != Some(false) {
        return Err("built with debug assertions".to_owned());
    }
    if compiled["panic"].as_str() != Some("unwind") {
        return Err(format!(
            "built with the panic strategy {}, not unwind",
            compiled["panic"]
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The pinned profile is the effective `game-release` of the manifest: its own lines over
    /// those of `release`, which it inherits.
    #[test]
    fn the_pinned_profile_is_the_one_of_the_measured_program() {
        let manifest = include_str!("../timed/Cargo.toml");
        let section = |name: &str| -> Vec<(String, String)> {
            manifest
                .split(&format!("[profile.{name}]"))
                .nth(1)
                .and_then(|rest| rest.split("\n[").next())
                .unwrap_or("")
                .lines()
                .map(|l| l.split('#').next().unwrap_or("").trim())
                .filter(|l| !l.is_empty())
                .filter_map(|l| l.split_once(" = "))
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect()
        };
        let game = section(PROFILE);
        assert!(game.contains(&("inherits".to_owned(), "\"release\"".to_owned())));
        let mut effective = section("release");
        for (key, value) in game {
            effective.retain(|(k, _)| *k != key);
            effective.push((key, value));
        }
        let mut checked = 0;
        for (key, value) in &effective {
            // `strip` removes the symbols once the program is built: no instruction changes.
            if key == "strip" || key == "inherits" {
                continue;
            }
            let pinned = PINNED_PROFILE
                .iter()
                .find_map(|s| s.strip_prefix(&format!("profile.{PROFILE}.{key}=")));
            assert_eq!(pinned, Some(value.as_str()), "{key}");
            checked += 1;
        }
        assert_eq!(checked, 4, "{effective:?}");
    }

    fn level(host: &str, level: &str, arch: &str, features: &[&str]) -> CpuLevel {
        CpuLevel {
            version: String::new(),
            host: host.to_owned(),
            level: level.to_owned(),
            arch: arch.to_owned(),
            features: features.iter().map(|f| (*f).to_owned()).collect(),
            level_features: features.iter().map(|f| (*f).to_owned()).collect(),
            default_features: Vec::new(),
        }
    }

    /// The build line carries the profile, the lock and the level for the host read.
    #[test]
    fn the_build_line_carries_the_profile_and_the_level_for_the_host_read() {
        let m2 = level("aarch64-apple-darwin", "apple-m2", "aarch64", &["neon"]);
        let line = replay_build(&m2);
        assert!(line.starts_with(
            "(cd bench/ordonnanceur/timed && cargo build --profile game-release --locked"
        ));
        assert!(line.contains(
            "'target.\"aarch64-apple-darwin\".rustflags=[\"-C\",\"target-cpu=apple-m2\"]'"
        ));
        assert_eq!(
            TIMED_TO_ROOT.split('/').count(),
            Path::new(TIMED).components().count()
        );
    }

    fn described(on: &[&str], debug: bool, panic: &str) -> Value {
        let names = ["neon", "bf16", "i8mm", "sse2", "avx2"];
        let features: serde_json::Map<String, Value> = names
            .iter()
            .map(|n| ((*n).to_owned(), json!(on.contains(n))))
            .collect();
        json!({ "target_arch": "aarch64", "target_features": features, "debug_assertions": debug, "panic": panic })
    }

    /// A build is checked by the common check, then by this bench's own: no debug assertions,
    /// and a profile that unwinds.
    #[test]
    fn a_build_that_does_not_unwind_is_refused() {
        let m2 = level(
            "aarch64-apple-darwin",
            "apple-m2",
            "aarch64",
            &["bf16", "i8mm", "neon"],
        );
        let on = ["neon", "bf16", "i8mm"];
        assert!(built_as_asked(&described(&on, false, "unwind"), &m2).is_ok());
        assert!(built_as_asked(&described(&["neon"], false, "unwind"), &m2).is_err());
        assert_eq!(
            built_as_asked(&described(&on, true, "unwind"), &m2),
            Err("built with debug assertions".to_owned())
        );
        assert!(built_as_asked(&described(&on, false, "abort"), &m2).is_err());
    }
}
