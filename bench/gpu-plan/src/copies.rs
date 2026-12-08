//! The common frame of the two builds (README.md of the bench, « Le cadre commun des deux bâtis »):
//! one source of the measured program, written once and built twice, where only the crate
//! `t3dd_gpu` changes. Each build is made in a temporary copy of the repository at the bench's
//! commit, outside the repository, where `crates/t3dd_gpu` is put back as it is at the head in one
//! and at the reference in the other: every other crate, the measured program and its lock file,
//! the manifest of the workspace, the Cargo configuration and the toolchain are the bench's, the
//! same in both. The same profile (the release profile of the engine, pinned), the same CPU level,
//! the same command. Nothing is written in the repository; the copies and their builds go with the
//! run folder (DEC-131).

use bench_runner::{CpuLevel, PINNED_RELEASE, Stop, git_command, output_of};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The crate measured, relative to the root of the repository.
pub const GPU_CRATE: &str = "crates/t3dd_gpu";
/// The measured program, relative to the root.
pub const TIMED: &str = "bench/gpu-plan/timed";
/// The build folder, at the root of a copy.
const BUILD_FOLDER: &str = "target";
/// The profile the measured program is built with: the release profile of the engine.
pub const PROFILE: &str = "release";
/// The measured program, as `ps` names it.
pub const TIMED_PROGRAM: &str = "gpu-plan-timed";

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
    let mut archive = git_command(repository)
        .args(["archive", "--format=tar", commit, "--"])
        .args(paths)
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
    let gpu = into.join(GPU_CRATE);
    fs::remove_dir_all(&gpu).map_err(|e| failed(&gpu, e))?;
    extract(repository, crate_commit, &[GPU_CRATE], &into)?;
    if !gpu.join("Cargo.toml").is_file() {
        return Err(Stop::Failed(format!(
            "the copy of the {} has no {GPU_CRATE} of {crate_commit}",
            build.name()
        )));
    }
    Ok(WorkCopy { build, root: into })
}

/// The arguments of the build at the level of `cpu`, run in the measured program's folder of a
/// copy: the release profile of the engine, pinned, with the lock.
pub fn build_args(cpu: &CpuLevel) -> Vec<String> {
    bench_runner::release_build_args(cpu, &bench_runner::back_to_root(TIMED, BUILD_FOLDER))
}

/// The build at the level of `cpu`, as a line that runs again from the root of a copy.
pub fn replay_build(cpu: &CpuLevel) -> String {
    bench_runner::replay_in(TIMED, build_args(cpu))
}

/// The pinned profile, as the result writes it.
pub fn pinned_profile() -> Vec<&'static str> {
    PINNED_RELEASE.to_vec()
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

/// Whether a build is the one asked for, or why not: the check every bench shares, its level and
/// no debug assertions (`CpuLevel::check_release_described`).
pub fn built_as_asked(compiled: &Value, cpu: &CpuLevel) -> Result<(), String> {
    cpu.check_release_described(compiled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bench_runner::test_support::{self, cpu_level, pinned_profile_mismatch};

    /// The pinned profile is the release profile of the measured program's manifest.
    #[test]
    fn the_pinned_profile_is_the_one_of_the_measured_program() {
        let manifest = include_str!("../timed/Cargo.toml");
        assert_eq!(
            pinned_profile_mismatch(manifest, PROFILE, &PINNED_RELEASE),
            None
        );
    }

    /// The build line carries the profile, the lock and the level for the host read.
    #[test]
    fn the_build_line_carries_the_profile_and_the_level_for_the_host_read() {
        let m2 = cpu_level("aarch64-apple-darwin", "apple-m2", "aarch64", &["neon"]);
        let line = replay_build(&m2);
        assert!(
            line.starts_with("(cd bench/gpu-plan/timed && cargo build --release --locked"),
            "{line}"
        );
        assert!(line.contains(
            "'target.\"aarch64-apple-darwin\".rustflags=[\"-C\",\"target-cpu=apple-m2\"]'"
        ));
    }

    /// A build with debug assertions, or at another level, is refused.
    #[test]
    fn a_build_not_as_asked_is_refused() {
        let m2 = cpu_level(
            "aarch64-apple-darwin",
            "apple-m2",
            "aarch64",
            &["bf16", "i8mm", "neon"],
        );
        let names = ["neon", "bf16", "i8mm", "sse2", "avx2"];
        let on = ["neon", "bf16", "i8mm"];
        let described = |on: &[&str], debug| test_support::described("aarch64", &names, on, debug);
        assert!(built_as_asked(&described(&on, false), &m2).is_ok());
        assert!(built_as_asked(&described(&["neon"], false), &m2).is_err());
        assert_eq!(
            built_as_asked(&described(&on, true), &m2),
            Err("built with debug assertions".to_owned())
        );
    }
}
