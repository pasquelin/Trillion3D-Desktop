//! The data of this bench in the frame of its two builds (`bench_runner::pair`): the crate
//! measured, `t3dd_tasks`; its measured program; its profile, `game-release`, which unwinds
//! (DEC-204: the cleanup pads the measure looks at exist only there), pinned; the panic strategy a
//! build must be described with, `unwind`; its variables and its words. The copies, the builds,
//! their check and the launches in turn are the common frame's.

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

/// The frame of the two builds of this bench.
pub static FRAME: Frame = Frame {
    bench: "ordonnanceur",
    crate_dir: TASKS_CRATE,
    timed: TIMED,
    program: TIMED_PROGRAM,
    profile: PROFILE,
    pinned: PINNED_PROFILE,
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
    use serde_json::json;

    /// The frame builds `game-release`, which unwinds, and refuses a build that aborts.
    #[test]
    fn the_frame_builds_a_profile_that_unwinds() {
        assert_eq!(FRAME.panic, Some("unwind"));
        let m2 = cpu_level(
            "aarch64-apple-darwin",
            "apple-m2",
            "aarch64",
            &["bf16", "i8mm", "neon"],
        );
        assert!(
            FRAME
                .replay_build(&m2)
                .starts_with("(cd bench/ordonnanceur/timed && cargo build --profile game-release")
        );
        let names = ["neon", "bf16", "i8mm", "sse2", "avx2"];
        let mut described =
            test_support::described("aarch64", &names, &["neon", "bf16", "i8mm"], false);
        described["panic"] = json!("unwind");
        assert!(FRAME.built_as_asked(&described, &m2).is_ok());
        described["panic"] = json!("abort");
        assert!(FRAME.built_as_asked(&described, &m2).is_err());
    }

    /// The pinned profile is the effective `game-release` of the manifest: its own lines over
    /// those of `release`, which it inherits.
    #[test]
    fn the_pinned_profile_is_the_one_of_the_measured_program() {
        let manifest = include_str!("../timed/Cargo.toml");
        let section =
            |name: &str| test_support::profile_table(manifest, &format!("[profile.{name}]"));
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
}
