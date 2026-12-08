//! The data of this bench in the frame of its two builds (`bench_runner::pair`): the crate
//! measured, `t3dd_tasks`; its measured program; its profile, `game-release`, which unwinds
//! (DEC-204: the cleanup pads the measure looks at exist only there), pinned; the panic strategy a
//! build must be described with, `unwind`; its variables and its words. The copies, the builds,
//! their check and the launches in turn are the common frame's.

use bench_runner::PINNED_GAME_RELEASE;
use bench_runner::pair::Frame;

use crate::settings::{CONTROL, EXECUTIONS, HEAD, LOTS, MAINLINE, REFERENCE};

/// The crate measured, relative to the root of the repository.
pub const TASKS_CRATE: &str = "crates/t3dd_tasks";
/// The measured program, relative to the root.
pub const TIMED: &str = "bench/ordonnanceur/timed";
/// The profile of a shipped game, which unwinds (DEC-204): the cleanup pads the measure looks at
/// exist only there.
pub const PROFILE: &str = "game-release";
/// The measured program, as `ps` names it.
pub const TIMED_PROGRAM: &str = "ordonnanceur-timed";

/// The frame of the two builds of this bench.
pub static FRAME: Frame = Frame {
    bench: "ordonnanceur",
    crates: &[TASKS_CRATE],
    timed: TIMED,
    program: TIMED_PROGRAM,
    profile: PROFILE,
    pinned: &PINNED_GAME_RELEASE,
    panic: Some("unwind"),
    run_marker: ".ordonnanceur-run",
    head: HEAD,
    reference: REFERENCE,
    mainline: MAINLINE,
    control: CONTROL,
    lots: LOTS,
    executions: EXECUTIONS,
    cite: " (point 30 (e))",
    raise: "N raised",
    steady: "N raised",
};

#[cfg(test)]
mod tests {
    use super::*;
    use bench_runner::test_support::{self, cpu_level};

    /// The frame builds `game-release` and asks a build that unwinds (`Frame::built_as_asked`
    /// refuses any other, tested in `bench_runner::pair`).
    #[test]
    fn the_frame_builds_a_profile_that_unwinds() {
        assert_eq!(FRAME.panic, Some("unwind"));
        let m2 = cpu_level("aarch64-apple-darwin", "apple-m2", "aarch64", &["neon"]);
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
            test_support::pinned_profile_mismatch(manifest, PROFILE, &PINNED_GAME_RELEASE),
            None
        );
    }
}
