//! The data of this bench in the frame of its two builds (`bench_runner::pair`): the crate
//! measured, `t3dd_gpu`; its measured program; its profile, `game-release`, the profile of a
//! shipped game, which unwinds (DEC-204), pinned (`bench_runner::PINNED_GAME_RELEASE`); the panic
//! strategy a build must be described with, `unwind`; its variables and its words. The copies,
//! the builds, their check and the launches in turn are the common frame's.

use bench_runner::PINNED_GAME_RELEASE;
use bench_runner::pair::Frame;

use crate::settings::{CONTROL, EXECUTIONS, HEAD, LOTS, MAINLINE, REFERENCE};

/// The crate measured, relative to the root of the repository.
pub const GPU_CRATE: &str = "crates/t3dd_gpu";
/// The measured program, relative to the root.
pub const TIMED: &str = "bench/gpu-plan/timed";
/// The profile the measured program is built with: that of a shipped game, which unwinds
/// (DEC-204): the code of the plan and of the parts a game ships, its cleanup pads included.
pub const PROFILE: &str = "game-release";
/// The measured program, as `ps` names it.
pub const TIMED_PROGRAM: &str = "gpu-plan-timed";

/// The frame of the two builds of this bench.
pub static FRAME: Frame = Frame {
    bench: "gpu-plan",
    crates: &[GPU_CRATE],
    timed: TIMED,
    program: TIMED_PROGRAM,
    profile: PROFILE,
    pinned: &PINNED_GAME_RELEASE,
    panic: Some("unwind"),
    run_marker: ".gpu-plan-run",
    head: HEAD,
    reference: REFERENCE,
    mainline: MAINLINE,
    control: CONTROL,
    lots: LOTS,
    executions: EXECUTIONS,
    cite: "",
    raise: "more bands in an image (a plan read over more work; a variant, named apart)",
    steady: "more images in a lot",
};

#[cfg(test)]
mod tests {
    use super::*;
    use bench_runner::test_support::pinned_profile_mismatch;

    /// The pinned profile is the effective `game-release` of the measured program's manifest.
    #[test]
    fn the_pinned_profile_is_the_one_of_the_measured_program() {
        let manifest = include_str!("../timed/Cargo.toml");
        assert_eq!(
            pinned_profile_mismatch(manifest, PROFILE, &PINNED_GAME_RELEASE),
            None
        );
    }
}
