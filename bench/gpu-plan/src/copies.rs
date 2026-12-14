//! The data of this bench in the frame of its two builds (`bench_runner::pair`): the crate
//! measured, `t3dd_gpu`; its measured program; its profile, `game-release`, the profile of a
//! shipped game, which unwinds (DEC-204), pinned (`bench_runner::PINNED_GAME_RELEASE`); the panic
//! strategy a build must be described with, `unwind`; its variables and its words. The copies,
//! the builds, their check and the launches in turn are the common frame's.

use bench_runner::pair::Frame;
use bench_runner::{GAME_RELEASE, PINNED_GAME_RELEASE};

use crate::settings::{CONTROL, EXECUTIONS, HEAD, LOTS, MAINLINE, REFERENCE, WARMUP_LOTS, WORK};

/// The crate measured, relative to the root of the repository.
const GPU_CRATE: &str = "crates/t3dd_gpu";
/// The measured program, relative to the root.
const TIMED: &str = bench_runner::timed_folder!("timed");
/// The measured program, as `ps` names it.
pub const TIMED_PROGRAM: &str = bench_runner::timed_program_name!("timed");

/// The frame of the two builds of this bench.
pub static FRAME: Frame = Frame {
    bench: env!("CARGO_PKG_NAME"),
    crates: &[GPU_CRATE],
    timed: TIMED,
    program: TIMED_PROGRAM,
    profile: GAME_RELEASE,
    pinned: &PINNED_GAME_RELEASE,
    panic: Some("unwind"),
    head: HEAD,
    reference: REFERENCE,
    mainline: MAINLINE,
    control: CONTROL,
    work: WORK,
    lots: LOTS,
    warmup_lots: WARMUP_LOTS,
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
            pinned_profile_mismatch(manifest, GAME_RELEASE, &PINNED_GAME_RELEASE),
            None
        );
    }
}
