//! What is this bench's own in the frame of its two builds (`bench_runner::pair`): the crate
//! measured, `t3dd_tasks`; its measured program; its profile, `game-release`, which unwinds
//! (DEC-204: the cleanup pads the measure looks at exist only there), pinned; and the check of
//! what each build was compiled for. The copies, the builds and the launches in turn are the
//! common frame's.

use bench_runner::CpuLevel;
use bench_runner::pair::Frame;
use serde_json::Value;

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
    profile_folder: PROFILE,
    run_marker: ".ordonnanceur-run",
    head: HEAD,
    reference: REFERENCE,
    mainline: MAINLINE,
    control: CONTROL,
    lots: LOTS,
    executions: EXECUTIONS,
    cite: " (point 30 (e))",
    raise: "N raised",
    build_args,
    built_as_asked,
};

/// The arguments of the build at the level of `cpu`, run in the measured program's folder of a
/// copy.
pub fn build_args(cpu: &CpuLevel) -> Vec<String> {
    let mut args = vec![
        "build".to_owned(),
        "--profile".to_owned(),
        PROFILE.to_owned(),
        "--locked".to_owned(),
        "--target-dir".to_owned(),
        FRAME.target_dir(),
        "--config".to_owned(),
        cpu.rustflags_config(),
    ];
    args.extend(bench_runner::config_args(PINNED_PROFILE));
    args
}

/// Whether a build is the one asked for, or why not: the check every bench shares
/// (`CpuLevel::check_described`), then this bench's own: no debug assertions, and a profile that
/// unwinds.
pub fn built_as_asked(compiled: &Value, cpu: &CpuLevel) -> Result<(), String> {
    cpu.check_release_described(compiled)?;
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
    use bench_runner::test_support::{self, cpu_level};
    use serde_json::json;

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

    /// The build line carries the profile, the lock and the level for the host read.
    #[test]
    fn the_build_line_carries_the_profile_and_the_level_for_the_host_read() {
        let m2 = cpu_level("aarch64-apple-darwin", "apple-m2", "aarch64", &["neon"]);
        let line = FRAME.replay_build(&m2);
        assert!(line.starts_with(
            "(cd bench/ordonnanceur/timed && cargo build --profile game-release --locked"
        ));
        assert!(line.contains(
            "'target.\"aarch64-apple-darwin\".rustflags=[\"-C\",\"target-cpu=apple-m2\"]'"
        ));
    }

    fn described(on: &[&str], debug: bool, panic: &str) -> Value {
        let names = ["neon", "bf16", "i8mm", "sse2", "avx2"];
        let mut described = test_support::described("aarch64", &names, on, debug);
        described["panic"] = json!(panic);
        described
    }

    /// A build is checked by the common check, then by this bench's own: no debug assertions,
    /// and a profile that unwinds.
    #[test]
    fn a_build_that_does_not_unwind_is_refused() {
        let m2 = cpu_level(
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
