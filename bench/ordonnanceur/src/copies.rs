//! The data of this bench in the frame of its two builds (`bench_runner::pair`): the crate
//! measured, `t3dd_tasks`; its measured program; its profile, `game-release`, which unwinds
//! (DEC-204: the cleanup pads the measure looks at exist only there), pinned; the panic strategy a
//! build must be described with, `unwind`; its variables and its words. The copies, the builds,
//! their check and the launches in turn are the common frame's.

use bench_runner::pair::Frame;
use bench_runner::{GAME_RELEASE, PINNED_GAME_RELEASE};

use crate::settings::{CONTROL, EXECUTIONS, HEAD, LOTS, MAINLINE, REFERENCE, WARMUP_LOTS, WORK};

/// The crate measured, relative to the root of the repository.
pub const TASKS_CRATE: &str = "crates/t3dd_tasks";
/// The measured program, relative to the root.
const TIMED: &str = bench_runner::timed_folder!("timed");
/// The measured program, as `ps` names it.
pub const TIMED_PROGRAM: &str = bench_runner::timed_program_name!("timed");

/// The frame of the two builds of this bench.
pub static FRAME: Frame = Frame {
    bench: env!("CARGO_PKG_NAME"),
    crates: &[TASKS_CRATE],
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
    cite: " (point 30 (e))",
    raise: "N raised",
    steady: "N raised",
};

#[cfg(test)]
mod tests {
    use super::*;
    use bench_runner::test_support::{self, aarch64_level};

    /// The frame builds `game-release` and asks a build that unwinds (`Frame::built_as_asked`
    /// refuses any other, tested in `bench_runner::pair`).
    #[test]
    fn the_frame_builds_a_profile_that_unwinds() {
        assert_eq!(FRAME.panic, Some("unwind"));
        let m2 = aarch64_level("apple-m2", &["neon"]);
        assert!(
            FRAME
                .replay_build(&m2)
                .starts_with("(cd bench/ordonnanceur/timed && cargo build --profile game-release")
        );
    }

    /// The pinned profile is the effective `game-release` of the manifest: its own lines over
    /// those of `release`, which it inherits.
    #[test]
    fn the_pinned_profile_is_the_one_of_the_measured_program() {
        let manifest = include_str!("../timed/Cargo.toml");
        assert_eq!(
            test_support::pinned_profile_mismatch(manifest, GAME_RELEASE, &PINNED_GAME_RELEASE),
            None
        );
    }
}
