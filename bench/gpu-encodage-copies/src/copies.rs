//! The data of this bench in the frame of its two builds (`bench_runner::pair`): the crates
//! measured, `t3dd_gpu_words`, `t3dd_gpu`, `t3dd_gpu_metal` and `t3dd_metal_bridge`, put back
//! together (the changes of docs/design/gpu.md amendment 34, lines 1 and 2, span them, and the
//! words of amendment 68 lie under all three); its measured program; its
//! profile, `game-release`, the profile of a shipped game, which unwinds (DEC-204), pinned
//! (`bench_runner::PINNED_GAME_RELEASE`); the panic strategy a build must be described with,
//! `unwind`; its variables and its words. The copies, the builds, their check and the launches in
//! turn are the common frame's.

use bench_runner::PINNED_GAME_RELEASE;
use bench_runner::pair::Frame;

use crate::settings::{CONTROL, EXECUTIONS, HEAD, LOTS, MAINLINE, REFERENCE};

/// The crates measured, relative to the root of the repository: the words the layer and the
/// boundary share, the layer, its realization on Metal and the boundary of that realization, whose
/// interfaces the lines measured change together. A reference older than the words keeps the
/// bench's, which its crates never call (`bench_runner::pair`).
const MEASURED_CRATES: &[&str] = &[
    "crates/t3dd_gpu_words",
    "crates/t3dd_gpu",
    "crates/t3dd_gpu_metal",
    "crates/t3dd_metal_bridge",
];
/// The measured program, relative to the root.
const TIMED: &str = "bench/gpu-encodage-copies/timed";
/// The profile the measured program is built with: that of a shipped game, which unwinds
/// (DEC-204): the code of the encoding and of the presentation a game ships, its cleanup pads
/// included.
const PROFILE: &str = "game-release";
/// The measured program, as `ps` names it.
pub const TIMED_PROGRAM: &str = "gpu-encodage-copies-timed";

/// The frame of the two builds of this bench.
pub static FRAME: Frame = Frame {
    bench: "gpu-encodage-copies",
    crates: MEASURED_CRATES,
    timed: TIMED,
    program: TIMED_PROGRAM,
    profile: PROFILE,
    pinned: &PINNED_GAME_RELEASE,
    panic: Some("unwind"),
    run_marker: ".gpu-encodage-copies-run",
    head: HEAD,
    reference: REFERENCE,
    mainline: MAINLINE,
    control: CONTROL,
    lots: LOTS,
    executions: EXECUTIONS,
    cite: "",
    raise: "more copies in a band (a reading of the clock over more commands; a variant, named \
            apart)",
    steady: "more images or turns in a lot",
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

    /// Every crate the frame puts back is built into the measured program: its lock file holds
    /// each; and the frame names the program's folder.
    #[test]
    fn the_measured_program_holds_every_crate_put_back() {
        let lock = include_str!("../timed/Cargo.lock");
        for dir in MEASURED_CRATES {
            let name = dir.rsplit('/').next().unwrap_or(dir);
            assert!(lock.contains(&format!("name = \"{name}\"")), "{name}");
        }
        assert!(TIMED.ends_with(&format!("{}/timed", FRAME.bench)));
    }
}
