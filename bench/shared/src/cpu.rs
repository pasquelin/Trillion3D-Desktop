//! The CPU level of the machine a bench runs on, read on it, never assumed (DEC-148): the target
//! the compiler builds for there, the level it calls `native`, the architecture and target
//! features that level turns on, and those the compiler turns on with no level given. It also
//! gives the `--config` argument that builds for that target at that level, so that the level
//! read is the level built. Used today by `prep-frame-attente`; any bench that builds a measured
//! program at the machine's level can take it the same way.

use crate::{collect, start};
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;

/// How each part of a [`CpuLevel`] is read, written in a result with it.
const HOST_READ_WITH: &str = "rustc -vV (the line host:)";
const LEVEL_READ_WITH: &str = "rustc --print target-cpus (what native stands for)";
const FEATURES_READ_WITH: &str =
    "rustc --print cfg -C target-cpu=<level> (target_arch and target_feature)";
const DEFAULT_FEATURES_READ_WITH: &str = "rustc --print cfg (no target-cpu: the default level)";

/// The CPU level of this machine, and what the compiler says of it.
#[derive(Debug)]
pub struct CpuLevel {
    /// What `rustc -vV` printed, read for the host: a bench writes it as its toolchain instead
    /// of running the compiler again.
    pub version: String,
    /// The target the compiler builds for when given none (`aarch64-apple-darwin`).
    pub host: String,
    /// The level the compiler calls `native` on this machine (`apple-m2`).
    pub level: String,
    /// The architecture at that level, as `target_arch` names it (`aarch64`).
    pub arch: String,
    /// The target features on at that level, sorted.
    pub features: Vec<String>,
    /// The target features on with no level given (the compiler's default for the host),
    /// sorted: a build the level never reached has these.
    pub default_features: Vec<String>,
}

/// `rustc` with `args`, run in `folder`.
fn rustc_in(folder: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("rustc");
    command.args(args).current_dir(folder);
    command
}

/// The CPU level of this machine, as the compiler of `folder` sees it, run in `folder` so that
/// the toolchain is the bench's. The three reads that do not depend on the level run together;
/// the one at the level follows. An error when the compiler cannot run, or says no host, no
/// level for `native`, or no architecture at that level.
pub fn machine_cpu(folder: &Path) -> Result<CpuLevel, String> {
    let version = start("rustc", &mut rustc_in(folder, &["-vV"]));
    let listed = start("rustc", &mut rustc_in(folder, &["--print", "target-cpus"]));
    let default = start("rustc", &mut rustc_in(folder, &["--print", "cfg"]));
    // Every child is collected before any error returns: none is left running.
    let (version, listed, default) = (
        collect("rustc", version),
        collect("rustc", listed),
        collect("rustc", default),
    );
    let (version, listed, default) = (version?, listed?, default?);
    let host = host_in(&version)
        .ok_or_else(|| format!("{HOST_READ_WITH}: no host in {version:?}"))?
        .to_owned();
    let level = native_level(&listed)
        .ok_or_else(|| format!("{LEVEL_READ_WITH}: no level (expected \"(currently <level>)\")"))?
        .to_owned();
    let flag = format!("target-cpu={level}");
    let printed = collect(
        "rustc",
        start(
            "rustc",
            &mut rustc_in(folder, &["--print", "cfg", "-C", &flag]),
        ),
    )?;
    let arch = arch_in(&printed)
        .ok_or_else(|| format!("{FEATURES_READ_WITH}: no target_arch at {level}"))?
        .to_owned();
    Ok(CpuLevel {
        host,
        level,
        arch,
        features: features_in(&printed),
        default_features: features_in(&default),
        version,
    })
}

impl CpuLevel {
    /// The `--config` argument that builds for the host at this level:
    /// `target."<host>".rustflags=["-C","target-cpu=<level>"]`. Cargo builds for the host when
    /// it is given no `--target`, so the key is the host read, never a target written in a
    /// bench; quoted, so that a host with a dot in its name stays one key.
    pub fn rustflags_config(&self) -> String {
        format!(
            "target.\"{}\".rustflags=[\"-C\",\"target-cpu={}\"]",
            self.host, self.level
        )
    }

    /// Of the features `names`, those the level sets otherwise than the default, sorted: a
    /// build checked feature by feature against the level shows the level acted only through
    /// these. Empty, the check cannot tell the level read from the default.
    pub fn differing_from_default<'a>(
        &self,
        names: impl IntoIterator<Item = &'a str>,
    ) -> Vec<String> {
        let mut differing: Vec<String> = names
            .into_iter()
            .filter(|name| {
                self.features.iter().any(|f| f == name)
                    != self.default_features.iter().any(|f| f == name)
            })
            .map(str::to_owned)
            .collect();
        differing.sort();
        differing.dedup();
        differing
    }

    /// What a result writes of the level: its parts, how each was read, and where (`read_in`,
    /// the folder given to [`machine_cpu`], as the bench names it).
    pub fn written(&self, read_in: &str) -> Value {
        json!({
            "host": self.host,
            "level": self.level,
            "target_arch": self.arch,
            "target_features": self.features,
            "default_target_features": self.default_features,
            "host_read_with": HOST_READ_WITH,
            "level_read_with": LEVEL_READ_WITH,
            "features_read_with": FEATURES_READ_WITH,
            "default_features_read_with": DEFAULT_FEATURES_READ_WITH,
            "read_in": read_in,
        })
    }
}

/// The value of the line `host:` of `rustc -vV`.
fn host_in(version: &str) -> Option<&str> {
    let host = version
        .lines()
        .find_map(|l| l.trim().strip_prefix("host:"))?
        .trim();
    (!host.is_empty()).then_some(host)
}

/// The level after `(currently ` on the line of `native`, in the list of `--print target-cpus`.
fn native_level(listed: &str) -> Option<&str> {
    let line = listed
        .lines()
        .find(|l| l.split_whitespace().next() == Some("native"))?;
    let level = line.split_once("(currently ")?.1.split_once(')')?.0.trim();
    (!level.is_empty()).then_some(level)
}

/// The value of the `key="…"` lines of `--print cfg`.
fn cfg_values<'a>(printed: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
    printed.lines().filter_map(move |l| {
        l.trim()
            .strip_prefix(key)?
            .strip_prefix("=\"")?
            .strip_suffix('"')
    })
}

/// The architecture of `--print cfg`: its `target_arch` line.
fn arch_in(printed: &str) -> Option<&str> {
    cfg_values(printed, "target_arch").find(|a| !a.is_empty())
}

/// The names of the `target_feature="…"` lines of `--print cfg`, sorted.
fn features_in(printed: &str) -> Vec<String> {
    let mut features: Vec<String> = cfg_values(printed, "target_feature")
        .map(str::to_owned)
        .collect();
    features.sort();
    features
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_is_read_from_its_line() {
        let version = "rustc 1.100.0 (0ef1bc386 2026-11-09)\nbinary: rustc\n\
                       host: aarch64-apple-darwin\nrelease: 1.100.0\n";
        assert_eq!(host_in(version), Some("aarch64-apple-darwin"));
        assert_eq!(
            host_in("host: x86_64-unknown-linux-gnu\n"),
            Some("x86_64-unknown-linux-gnu")
        );
        assert_eq!(host_in("binary: rustc\nhost:\n"), None);
        assert_eq!(host_in("binary: rustc\n"), None);
    }

    #[test]
    fn the_native_level_is_read_from_its_line() {
        let listed = concat!(
            "Available CPUs for this target:\n",
            "    native          - Select the CPU of the current host (currently apple-m2).\n",
            "    a64fx\n    apple-m1\n",
        );
        assert_eq!(native_level(listed), Some("apple-m2"));
        let x86 = "    native - Select the CPU of the current host (currently znver4).\n";
        assert_eq!(native_level(x86), Some("znver4"));
        assert_eq!(native_level("    apple-m1\n    native\n"), None);
        assert_eq!(native_level("    native (currently )\n"), None);
        assert_eq!(native_level("    nativex (currently apple-m2)\n"), None);
    }

    #[test]
    fn the_arch_and_features_of_a_level_are_read() {
        let printed = "debug_assertions\ntarget_arch=\"aarch64\"\ntarget_feature=\"neon\"\n\
                       target_feature=\"bf16\"\ntarget_feature=\"i8mm\"\ntarget_os=\"macos\"\n\
                       target_feature_like=\"no\"\n";
        assert_eq!(arch_in(printed), Some("aarch64"));
        assert_eq!(features_in(printed), ["bf16", "i8mm", "neon"]);
        assert!(features_in("target_os=\"macos\"\n").is_empty());
        assert_eq!(arch_in("target_os=\"macos\"\n"), None);
    }

    fn level(host: &str, level: &str) -> CpuLevel {
        CpuLevel {
            version: String::new(),
            host: host.to_owned(),
            level: level.to_owned(),
            arch: String::new(),
            features: Vec::new(),
            default_features: Vec::new(),
        }
    }

    /// The key is built on the host read: on another host, another key, never one written for
    /// one machine.
    #[test]
    fn the_config_builds_for_the_host_at_the_level() {
        assert_eq!(
            level("aarch64-apple-darwin", "apple-m2").rustflags_config(),
            "target.\"aarch64-apple-darwin\".rustflags=[\"-C\",\"target-cpu=apple-m2\"]"
        );
        assert_eq!(
            level("x86_64-unknown-linux-gnu", "znver4").rustflags_config(),
            "target.\"x86_64-unknown-linux-gnu\".rustflags=[\"-C\",\"target-cpu=znver4\"]"
        );
        let written = level("x86_64-pc-windows-msvc", "alderlake").written("here");
        assert_eq!(written["host"], "x86_64-pc-windows-msvc");
        assert_eq!(written["read_in"], "here");
        assert_eq!(written["level"], "alderlake");
        assert!(
            written["default_features_read_with"]
                .as_str()
                .is_some_and(|w| w.contains("rustc --print cfg"))
        );
        assert!(
            written["features_read_with"]
                .as_str()
                .is_some_and(|w| w.contains("rustc --print cfg -C target-cpu="))
        );
    }

    #[test]
    fn the_features_the_level_sets_otherwise_than_the_default_are_named() {
        let m2 = CpuLevel {
            features: ["bf16", "i8mm", "neon"].map(str::to_owned).to_vec(),
            default_features: ["neon"].map(str::to_owned).to_vec(),
            ..level("aarch64-apple-darwin", "apple-m2")
        };
        assert_eq!(
            m2.differing_from_default(["neon", "i8mm", "bf16", "avx2", "bf16"]),
            ["bf16", "i8mm"]
        );
        assert!(m2.differing_from_default(["neon", "sse2"]).is_empty());
        let same = CpuLevel {
            features: ["neon"].map(str::to_owned).to_vec(),
            default_features: ["neon"].map(str::to_owned).to_vec(),
            ..level("aarch64-apple-darwin", "apple-m1")
        };
        assert!(same.differing_from_default(["neon", "bf16"]).is_empty());
    }

    /// Cargo takes the key as it is written, quoted host included: read for this machine's host
    /// and level, given to `cargo metadata` on this project, which parses every `--config` and
    /// refuses one it cannot.
    #[test]
    fn cargo_takes_the_config_as_written() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let read = machine_cpu(here);
        assert!(read.is_ok(), "{read:?}");
        let Ok(read) = read else { return };
        let config = read.rustflags_config();
        let taken = crate::text_in(
            here,
            "cargo",
            &[
                "metadata",
                "--format-version",
                "1",
                "--no-deps",
                "--offline",
                "--config",
                &config,
            ],
        );
        assert!(taken.is_ok(), "{config}: {taken:?}");
        let refused = crate::text_in(
            here,
            "cargo",
            &[
                "metadata",
                "--format-version",
                "1",
                "--no-deps",
                "--offline",
                "--config",
                "target.\"x",
            ],
        );
        assert!(
            refused.is_err(),
            "a broken key must be refused: {refused:?}"
        );
    }

    /// The compiler of this machine names a host, a level for `native` and an architecture at
    /// it, the same as the one this test was built for: read on the machine, nothing written
    /// for one.
    #[test]
    fn the_level_of_this_machine_is_read() {
        let read = machine_cpu(Path::new(env!("CARGO_MANIFEST_DIR")));
        assert!(read.is_ok(), "{read:?}");
        let Ok(read) = read else { return };
        assert!(!read.host.is_empty() && !read.level.is_empty());
        assert_eq!(read.arch, std::env::consts::ARCH);
        assert!(read.version.contains(&format!("host: {}", read.host)));
    }
}
