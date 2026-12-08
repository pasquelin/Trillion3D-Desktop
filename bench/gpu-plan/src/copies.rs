//! What is this bench's own in the frame of its two builds (`bench_runner::pair`): the crate
//! measured, `t3dd_gpu`; its measured program; its profile, the release profile of the engine,
//! pinned (`bench_runner::PINNED_RELEASE`); and the check of what each build was compiled for.
//! The copies, the builds and the launches in turn are the common frame's.

use bench_runner::pair::Frame;
use bench_runner::{CpuLevel, PINNED_RELEASE};
use serde_json::Value;

use crate::settings::{CONTROL, EXECUTIONS, HEAD, LOTS, MAINLINE, REFERENCE};

/// The crate measured, relative to the root of the repository.
pub const GPU_CRATE: &str = "crates/t3dd_gpu";
/// The measured program, relative to the root.
pub const TIMED: &str = "bench/gpu-plan/timed";
/// The profile the measured program is built with: the release profile of the engine.
pub const PROFILE: &str = "release";
/// The measured program, as `ps` names it.
pub const TIMED_PROGRAM: &str = "gpu-plan-timed";

/// The frame of the two builds of this bench.
pub static FRAME: Frame = Frame {
    bench: "gpu-plan",
    crate_dir: GPU_CRATE,
    timed: TIMED,
    program: TIMED_PROGRAM,
    profile_folder: PROFILE,
    run_marker: ".gpu-plan-run",
    head: HEAD,
    reference: REFERENCE,
    mainline: MAINLINE,
    control: CONTROL,
    lots: LOTS,
    executions: EXECUTIONS,
    cite: "",
    raise: "more images in a lot",
    build_args,
    built_as_asked,
};

/// The arguments of the build at the level of `cpu`, run in the measured program's folder of a
/// copy: the release profile of the engine, pinned, with the lock.
pub fn build_args(cpu: &CpuLevel) -> Vec<String> {
    bench_runner::release_build_args(cpu, &FRAME.target_dir())
}

/// The pinned profile, as the result writes it.
pub fn pinned_profile() -> Vec<&'static str> {
    PINNED_RELEASE.to_vec()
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
        let line = FRAME.replay_build(&m2);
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
