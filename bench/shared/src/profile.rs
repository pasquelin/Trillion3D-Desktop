//! The release profile a bench gives its builds again by `--config`, written once: a
//! configuration file of Cargo would change the profile of a manifest otherwise, while
//! `--config` comes before every file. And, for the tests of a bench, the check that it pins
//! the profile its manifest writes.

use crate::toml_document::Document;

/// Fixed (format): the release profile of the engine (root `Cargo.toml`, T-BUILD-1), as the
/// `--config` settings Cargo reads: the keys and the values are what the manifest writes, a copy
/// that a test of each bench checks against it, not a choice of a bench. A bench gives them to its
/// build; a configuration file of Cargo (`~/.cargo/config.toml`, a
/// `.cargo/config.toml` above the repository) cannot change it then. Not reachable this way: a
/// profile for one named package in such a file, which comes before the profile itself. `strip`
/// is not among them: it removes the symbols once the program
/// is built and changes no instruction measured; a bench that reads a size pins it too
/// ([`PINNED_RELEASE_STRIP`]).
pub const PINNED_RELEASE: [&str; 7] = [
    "profile.release.opt-level=3",
    "profile.release.lto=\"fat\"",
    "profile.release.codegen-units=1",
    "profile.release.panic=\"abort\"",
    "profile.release.debug-assertions=false",
    "profile.release.overflow-checks=false",
    "profile.release.incremental=false",
];

/// Fixed (format): the name of the profile of a shipped game, `game-release` (root `Cargo.toml`,
/// DEC-204), whose keys [`PINNED_GAME_RELEASE`] pins.
pub const GAME_RELEASE: &str = "game-release";

/// Fixed (format): the `game-release` profile of the engine (root `Cargo.toml`, DEC-204): the
/// release profile, which it inherits, but a panic that unwinds, as the `--config` settings Cargo
/// reads; the profile of a shipped game, for a bench whose measure must see the code a game
/// ships (its cleanup pads). A copy of the manifest, which a test of each bench checks.
pub const PINNED_GAME_RELEASE: [&str; 7] = [
    "profile.game-release.opt-level=3",
    "profile.game-release.lto=\"fat\"",
    "profile.game-release.codegen-units=1",
    "profile.game-release.panic=\"unwind\"",
    "profile.game-release.debug-assertions=false",
    "profile.game-release.overflow-checks=false",
    "profile.game-release.incremental=false",
];

/// Fixed (format): the development profile of the engine (root `Cargo.toml`, `[profile.dev]` and
/// `[profile.dev.package."*"]`), as the `--config` settings Cargo reads, given again to a `dev`
/// build of a bench as [`PINNED_RELEASE`] is to a release one: a copy of the manifest, which the
/// tests of the benches that pin it check (`prep-commandes-compilation`, `prep-reglages-formats`).
pub const PINNED_DEV: [&str; 5] = [
    "profile.dev.opt-level=1",
    "profile.dev.debug=\"line-tables-only\"",
    "profile.dev.incremental=true",
    "profile.dev.package.\"*\".opt-level=3",
    "profile.dev.package.\"*\".debug=false",
];

/// Fixed (structure): the configuration file of Cargo of the repository, relative to its root: the
/// floor of each target, the CPU level of a `dev` build of the engine (a copy outside the
/// repository does not read it).
pub const REPOSITORY_CARGO_CONFIG: &str = ".cargo/config.toml";

/// The floor of `target` in [`REPOSITORY_CARGO_CONFIG`] (`config`, its text): the last `target-cpu`
/// of the flags of its table `[target.<target>]`, the name of the target quoted or not, comments
/// left out, as the compiler takes the last one given; else, when that table gives no flags, the
/// last one of `[build]`, which Cargo reads only then. `None` when they set none, or an empty one.
/// The only reading of the floor for the benches.
///
/// # Errors
///
/// `config` is not TOML; or a table `[target.'cfg(…)']`, in any form TOML gives it, decides the
/// level (it sets a `target-cpu`, or gives flags where the level is the one of `[build]`): Cargo
/// adds its flags for the targets its condition names, which this reading does not judge.
pub fn floor_cpu(config: &str, target: &str) -> Result<Option<String>, String> {
    let document = Document::read(config).map_err(|e| format!("{REPOSITORY_CARGO_CONFIG}: {e}"))?;
    // The flags of each place, `None` where none are given.
    let (mut of_target, mut of_build, mut of_conditions) = (None, None, None::<Vec<&str>>);
    for entry in &document.entries {
        let path: Vec<&str> = entry.path.iter().map(String::as_str).collect();
        match path.as_slice() {
            ["target", named, "rustflags"] if *named == target => {
                of_target = Some(entry.value.texts());
            }
            ["build", "rustflags"] => of_build = Some(entry.value.texts()),
            ["target", named, "rustflags"] if named.starts_with("cfg(") => {
                of_conditions
                    .get_or_insert_default()
                    .extend(entry.value.texts());
            }
            _ => {}
        }
    }
    // The flags are a list, or one text that holds them all.
    let level = |flags: &Option<Vec<&str>>| -> Option<String> {
        let last = |flag: &&str| {
            flag.rsplit_once("target-cpu=")
                .map(|(_, cpu)| cpu.to_owned())
        };
        let cpu = flags.as_ref()?.iter().rev().find_map(last)?;
        cpu.split(char::is_whitespace).next().map(str::to_owned)
    };
    let read = level(if of_target.is_some() {
        &of_target
    } else {
        &of_build
    });
    if level(&of_conditions).is_some()
        || (of_conditions.is_some() && of_target.is_none() && read.is_some())
    {
        return Err(format!(
            "{REPOSITORY_CARGO_CONFIG}: a table [target.'cfg(…)'] may decide the level of {target}: \
             write it in [target.{target}]"
        ));
    }
    Ok(read.filter(|cpu| !cpu.is_empty()))
}

/// `strip` of the release profile of the engine, as a `--config` setting: pinned by a bench
/// that reads the size of what it builds, beside [`PINNED_RELEASE`].
pub const PINNED_RELEASE_STRIP: &str = "profile.release.strip=\"symbols\"";

/// [`PINNED_RELEASE`], then [`PINNED_RELEASE_STRIP`]: every key of the release profile, for a
/// bench that reads a size or pins each key its manifest writes.
pub fn pinned_release_stripped() -> Vec<&'static str> {
    PINNED_RELEASE
        .into_iter()
        .chain([PINNED_RELEASE_STRIP])
        .collect()
}

/// `settings` as the arguments of a Cargo build: `--config` before each.
pub fn config_args(settings: &[&str]) -> Vec<String> {
    settings
        .iter()
        .flat_map(|setting| ["--config".to_owned(), (*setting).to_owned()])
        .collect()
}

/// Fixed (structure): the fewest keys of a profile [`pinned_profile_mismatch`] checks: a table
/// that writes fewer was not read as a profile; four is the least a release profile writes (opt-level, lto,
/// codegen-units, panic), a shape of the manifest and not a threshold of a measure.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
const LEAST_CHECKED: usize = 4;

/// The lines `key = value` of the table `header` (`[profile.release]`) of `manifest`, comments
/// left out, the spaces around `=` too, whether written or not.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub fn profile_table(manifest: &str, header: &str) -> Vec<(String, String)> {
    manifest
        .split(&format!("{header}\n"))
        .nth(1)
        .and_then(|rest| rest.split("\n[").next())
        .unwrap_or("")
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect()
}

/// The lines of the table `[profile.<profile>]` of `manifest`, then those of each of its tables
/// (`[profile.<profile>.package."*"]`), their keys under the rest of its name
/// (`package."*".opt-level`), as a `--config` setting writes them.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
fn whole_profile(manifest: &str, profile: &str) -> Vec<(String, String)> {
    let mut lines = profile_table(manifest, &format!("[profile.{profile}]"));
    let start = format!("[profile.{profile}.");
    let tables = manifest
        .lines()
        .filter_map(|line| line.strip_prefix(&start)?.strip_suffix(']'));
    for table in tables {
        let of_table = profile_table(manifest, &format!("{start}{table}]"));
        lines.extend(
            of_table
                .into_iter()
                .map(|(key, value)| (format!("{table}.{key}"), value)),
        );
    }
    lines
}

/// Why the settings `pinned` do not give again the table `[profile.<profile>]` of `manifest`;
/// `None` when they do: every key of the effective profile pinned with its value
/// (`profile.<profile>.<key>=<value>`), four keys at least. The effective profile is the table,
/// over the table it inherits (`inherits = "release"`), `inherits` itself left out; with it its
/// tables for a package or for the build scripts (`[profile.<profile>.package."*"]`,
/// `[profile.<profile>.build-override]`), whose keys come before its own in a build. `strip` is
/// passed over unless `pinned` pins it, since it changes no instruction.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub fn pinned_profile_mismatch(manifest: &str, profile: &str, pinned: &[&str]) -> Option<String> {
    let prefix = format!("profile.{profile}.");
    let pins = |key: &str| {
        let key = format!("{prefix}{key}=");
        pinned.iter().find_map(move |s| s.strip_prefix(&key))
    };
    let strip_pinned = pins("strip").is_some();
    let own = whole_profile(manifest, profile);
    let inherited = own
        .iter()
        .find(|(key, _)| key == "inherits")
        .map(|(_, parent)| whole_profile(manifest, parent.trim_matches('"')))
        .unwrap_or_default();
    let mut written = inherited;
    for (key, value) in own {
        written.retain(|(k, _)| *k != key);
        if key != "inherits" {
            written.push((key, value));
        }
    }
    let mut checked = 0;
    for (key, value) in &written {
        if key == "strip" && !strip_pinned {
            continue;
        }
        if pins(key) != Some(value.as_str()) {
            return Some(format!(
                "{key} = {value} is not pinned as written: {:?}",
                pins(key)
            ));
        }
        checked += 1;
    }
    (checked < LEAST_CHECKED)
        .then(|| format!("{checked} keys of [profile.{profile}] checked: {written:?}"))
}

/// Why the manifest `manifest` of a project of a bench, named `name` in the words, does not take
/// the toolchain of the root (`toolchain`, the text of its `rust-toolchain.toml`) or does not
/// refuse an unused dependency; `None` when it does both: its `rust-version` is the `major.minor`
/// of the channel the root pins (`1.100.0` gives `1.100`), and its table `[lints.cargo]` writes
/// `unused_dependencies = "deny"`.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub fn toolchain_mismatch(name: &str, manifest: &str, toolchain: &str) -> Option<String> {
    let channel = toolchain
        .lines()
        .find_map(|l| l.trim().strip_prefix("channel = "))
        .map(|c| c.trim_matches('"'))
        .unwrap_or("");
    let minor: Vec<&str> = channel.split('.').take(2).collect();
    if minor.len() != 2 {
        return Some(format!("{name}: no major.minor in the channel {channel:?}"));
    }
    let rust_version = format!("\nrust-version = \"{}\"\n", minor.join("."));
    if !manifest.contains(&rust_version) {
        return Some(format!("{name}: {rust_version}"));
    }
    let denied = profile_table(manifest, "\n[lints.cargo]")
        .iter()
        .any(|(key, value)| key == "unused_dependencies" && value == "\"deny\"");
    (!denied).then(|| format!("{name}: no unused_dependencies = \"deny\" in [lints.cargo]"))
}

/// Fixed (format): the folder of a release build in a target folder of Cargo.
const RELEASE_FOLDER: &str = "release";

/// The program `program` a release build wrote into `target_dir`.
pub fn released_program(target_dir: &std::path::Path, program: &str) -> std::path::PathBuf {
    target_dir.join(RELEASE_FOLDER).join(program)
}

/// The arguments of `cargo` that build a timed program in release, at the level of the machine
/// `cpu`, into `target_dir` (relative to the program's folder), with the pinned profile.
pub fn release_build_args(cpu: &crate::CpuLevel, target_dir: &str) -> Vec<String> {
    release_build_args_with(target_dir, cpu.rustflags_config(), &PINNED_RELEASE, "")
}

/// The arguments of `cargo` that build a timed program in release, with its lock, into
/// `target_dir` (relative to the program's folder), with the compiler flags of `rustflags` (the
/// setting of a level, [`crate::CpuLevel::rustflags_config`], at the machine's level or at one a
/// bench names, [`crate::CpuLevel::named`]), the
/// settings `pinned` (a pinned profile) and the features `features`, none when empty.
pub fn release_build_args_with(
    target_dir: &str,
    rustflags: String,
    pinned: &[&str],
    features: &str,
) -> Vec<String> {
    let mut args = vec![
        "build".to_owned(),
        "--release".to_owned(),
        "--locked".to_owned(),
        "--target-dir".to_owned(),
        target_dir.to_owned(),
        "--config".to_owned(),
        rustflags,
    ];
    args.extend(config_args(pinned));
    if !features.is_empty() {
        args.extend(["--features".to_owned(), features.to_owned()]);
    }
    args
}

/// The command line that replays, from the root of the repository, `cargo` with `args` in
/// `folder`: what a result writes so that its build can be made again.
pub fn replay_in(folder: &str, args: Vec<String>) -> String {
    format!("(cd {folder} && {})", cargo_line(args))
}

/// The way back to the root of the repository from `folder`, a folder relative to it, then
/// `path`, relative to the root (`bench/<bench>/<program>` and `target/x` give
/// `../../../target/x`): where a build run in the folder of a measured program writes under the
/// root.
pub fn back_to_root(folder: &str, path: &str) -> String {
    let mut words = vec![".."; std::path::Path::new(folder).components().count()];
    words.push(path);
    words.join("/")
}

/// `cargo` with `args`, as a command line.
pub fn cargo_line(args: Vec<String>) -> String {
    let mut words = vec![crate::CARGO.to_owned()];
    words.extend(args);
    crate::command_line(&words)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{aarch64_level, x86_64_level};

    /// The level applies to the host read: on an x86-64 Linux host, the key is that host's, a
    /// level a bench names as well as the machine's.
    #[test]
    fn the_build_line_carries_the_level_for_the_host_read() {
        let m2 = aarch64_level("apple-m2", &["neon"]);
        let line = replay_in(
            "bench/b/timed",
            release_build_args(&m2, "../../../target/b"),
        );
        assert!(line.starts_with("(cd bench/b/timed && cargo build --release --locked"));
        assert!(line.contains(
            "'target.\"aarch64-apple-darwin\".rustflags=[\"-C\",\"target-cpu=apple-m2\"]'"
        ));
        let linux = x86_64_level("znver4", &["avx2"]);
        assert_eq!(
            back_to_root("bench/b/timed", "target/x"),
            "../../../target/x"
        );
        let line = replay_in("bench/b/timed", release_build_args(&linux, "t"));
        assert!(line.contains(
            "'target.\"x86_64-unknown-linux-gnu\".rustflags=[\"-C\",\"target-cpu=znver4\"]'"
        ));
        assert!(!line.contains("aarch64"));
        let named = x86_64_level("x86-64-v3", &["avx2"]);
        let named = release_build_args_with("t", named.rustflags_config(), &[], "f");
        assert!(
            named.contains(
                &"target.\"x86_64-unknown-linux-gnu\".rustflags=[\"-C\",\"target-cpu=x86-64-v3\"]"
                    .to_owned()
            )
        );
        assert!(named.ends_with(&["--features".to_owned(), "f".to_owned()]));
    }

    /// Cargo's defaults of the release profile (the Cargo book, « Profiles », release), written
    /// as the pins are.
    const CARGO_RELEASE_DEFAULTS: [(&str, &str); 7] = [
        ("opt-level", "3"),
        ("lto", "false"),
        ("codegen-units", "16"),
        ("panic", "\"unwind\""),
        ("debug-assertions", "false"),
        ("overflow-checks", "false"),
        ("incremental", "false"),
    ];

    /// The pins of `game-release` are the effective profile of the root (its lines over those of
    /// `release`, which it inherits), `strip` apart; a key pinned and written in neither is Cargo's
    /// default of the release profile, which `game-release` inherits too. Its panic unwinds, where
    /// the pinned release aborts.
    #[test]
    fn the_pinned_game_release_is_the_engine_s() {
        let root = include_str!("../../../Cargo.toml");
        assert_eq!(
            pinned_profile_mismatch(root, "game-release", &PINNED_GAME_RELEASE),
            None
        );
        let game = profile_table(root, "[profile.game-release]");
        let release = profile_table(root, "[profile.release]");
        let effective = |key: &str| {
            game.iter()
                .chain(release.iter())
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(effective("panic").as_deref(), Some("\"unwind\""));
        assert!(PINNED_RELEASE.contains(&"profile.release.panic=\"abort\""));
        assert!(PINNED_GAME_RELEASE.contains(&"profile.game-release.panic=\"unwind\""));
        for setting in PINNED_GAME_RELEASE {
            let pin = setting
                .strip_prefix("profile.game-release.")
                .and_then(|s| s.split_once('='));
            assert!(pin.is_some(), "{setting}");
            let Some((key, value)) = pin else { continue };
            if effective(key).is_some() {
                continue;
            }
            let default = CARGO_RELEASE_DEFAULTS
                .iter()
                .find_map(|(k, v)| (*k == key).then_some(*v));
            assert_eq!(
                default,
                Some(value),
                "{key} is pinned, not in the root profile"
            );
        }
    }

    /// The pins are the release profile of the root, `strip` apart; a key pinned and not written
    /// there is Cargo's default there, so the pin must be that default (a key taken out of the
    /// root profile falls back to the default, and the pin would then part from the engine).
    #[test]
    fn the_pinned_release_is_the_engine_s() {
        let root = include_str!("../../../Cargo.toml");
        assert_eq!(
            pinned_profile_mismatch(root, "release", &PINNED_RELEASE),
            None
        );
        assert_eq!(
            pinned_profile_mismatch(root, "release", &pinned_release_stripped()),
            None
        );
        let written = profile_table(root, "[profile.release]");
        for setting in PINNED_RELEASE {
            let pin = setting
                .strip_prefix("profile.release.")
                .and_then(|s| s.split_once('='));
            assert!(pin.is_some(), "{setting}");
            let Some((key, value)) = pin else { continue };
            if written.iter().any(|(k, _)| k == key) {
                continue;
            }
            let default = CARGO_RELEASE_DEFAULTS
                .iter()
                .find_map(|(k, v)| (*k == key).then_some(*v));
            assert_eq!(
                default,
                Some(value),
                "{key} is pinned, not in the root profile"
            );
        }
    }

    #[test]
    fn a_profile_pinned_otherwise_than_written_is_named() {
        let manifest = "[package]\nname = \"x\"\n\n[profile.release]\nopt-level = 3\n\
                        lto = \"fat\" # the whole program\ncodegen-units = 1\npanic = \"abort\"\n\
                        strip = \"symbols\"\n\n[lints.rust]\nunsafe_code = \"forbid\"\n";
        assert_eq!(
            pinned_profile_mismatch(manifest, "release", &PINNED_RELEASE),
            None
        );
        // `strip` pinned: then checked.
        let with_strip = [
            PINNED_RELEASE.as_slice(),
            &["profile.release.strip=\"debuginfo\""],
        ]
        .concat();
        assert!(
            pinned_profile_mismatch(manifest, "release", &with_strip)
                .is_some_and(|w| w.starts_with("strip"))
        );
        let other = manifest.replace("codegen-units = 1", "codegen-units = 16");
        assert!(
            pinned_profile_mismatch(&other, "release", &PINNED_RELEASE)
                .is_some_and(|w| w.starts_with("codegen-units"))
        );
        // A key written without spaces around `=` is read as well: pinned otherwise, named.
        let tight = manifest.replace("lto = \"fat\"", "lto=\"fat\"");
        assert_eq!(
            profile_table(&tight, "[profile.release]")
                .iter()
                .find(|(k, _)| k == "lto"),
            Some(&("lto".to_owned(), "\"fat\"".to_owned()))
        );
        let thin = [
            &PINNED_RELEASE[..1],
            &["profile.release.lto=\"thin\""],
            &PINNED_RELEASE[2..],
        ]
        .concat();
        assert!(
            pinned_profile_mismatch(&tight, "release", &thin).is_some_and(|w| w.starts_with("lto"))
        );
        // A table of a package or of the build scripts comes before the profile: named too.
        for table in ["package.\"*\"", "package.x", "build-override"] {
            let with = format!("{manifest}\n[profile.release.{table}]\nopt-level = 1\n");
            let pins = format!("profile.release.{table}.opt-level=1");
            let pinned = [PINNED_RELEASE.as_slice(), &[pins.as_str()]].concat();
            assert!(
                pinned_profile_mismatch(&with, "release", &PINNED_RELEASE)
                    .is_some_and(|w| w.starts_with(table)),
                "{table}"
            );
            assert_eq!(pinned_profile_mismatch(&with, "release", &pinned), None);
        }
        // Too few keys written to tell: refused.
        let short = "[profile.release]\nopt-level = 3\n";
        assert!(pinned_profile_mismatch(short, "release", &PINNED_RELEASE).is_some());
    }

    /// The floor is read in the table of its target, its name quoted or not, comments left out.
    #[test]
    fn the_floor_is_read_in_the_table_of_its_target() {
        let floor = |config: &str, target: &str| {
            super::floor_cpu(config, target).unwrap_or_else(|e| panic!("{e}"))
        };
        let floor_is = |config: &str, target: &str, level: Option<&str>| {
            assert_eq!(
                floor(config, target).as_deref(),
                level,
                "{target}: {config}"
            );
        };
        let config = "[build]\nx = 1\n[target.aarch64-apple-darwin]\n\
                      rustflags = [\"-C\", \"target-cpu=apple-m1\"]\n[alias]\ny = \"z\"\n";
        floor_is(config, "aarch64-apple-darwin", Some("apple-m1"));
        floor_is(config, "x86_64-unknown-linux-gnu", None);
        let quoted = "[target.\"x86_64-unknown-linux-gnu\"]\nrustflags = [\"-C\", \"target-cpu=x86-64-v2\"]\n";
        floor_is(quoted, "x86_64-unknown-linux-gnu", Some("x86-64-v2"));
        let commented = "# [target.t]\n# rustflags = [\"-C\", \"target-cpu=x\"]\n[target.u]\n\
                         rustflags = [\"-C\", \"target-cpu=y\"]\n[target.t]\nrunner = \"r\"\n";
        floor_is(commented, "t", None);
        floor_is(commented, "u", Some("y"));
        // The compiler takes the last level given, on one line or over several.
        let twice = "[target.'t']\nrustflags = [\"-Ctarget-cpu=x\", \"-Ctarget-cpu=y\",\n\
                     \"-Ctarget-cpu=z\"] # target-cpu=c\n";
        floor_is(twice, "t", Some("z"));
        // The flags of `[build]` are read only when the target gives none.
        let build = "[build]\nrustflags = [\"-C\", \"target-cpu=b\"]\n[target.t]\n\
                     rustflags = [\"-g\"]\n";
        floor_is(build, "u", Some("b"));
        floor_is(build, "t", None);
        // A condition that may decide the level is said, never passed over.
        let on_condition = "[target.t]\nrustflags = [\"-Ctarget-cpu=x\"]\n\
                            [target.'cfg(unix)']\nrustflags = [\"-Ctarget-cpu=y\"]\n";
        assert!(super::floor_cpu(on_condition, "t").is_err());
        let over_build = "[build]\nrustflags = [\"-Ctarget-cpu=b\"]\n\
                          [target.'cfg(unix)']\nrustflags = [\"-g\"]\n";
        assert!(super::floor_cpu(over_build, "t").is_err());
        // So is the most common one, whose header holds `=` and `,`: its flags are not those of the
        // table above it.
        let of_system = "[target.t]\nrustflags = [\"-Ctarget-cpu=x\"]\n\
                         [target.'cfg(all(target_os = \"macos\", unix))']\n\
                         rustflags = [\"-Ctarget-cpu=y\"]\n";
        assert!(super::floor_cpu(of_system, "t").is_err());
        // So is a condition in the other forms TOML gives it, `=` in its name or an inline table.
        for condition in [
            "'cfg(target_os = \"macos\")'.rustflags = [\"-Ctarget-cpu=y\"]",
            "'cfg(unix)' = { rustflags = [\"-Ctarget-cpu=y\"] }",
        ] {
            let config = format!("[target]\n{condition}\nt.rustflags = [\"-Ctarget-cpu=x\"]\n");
            assert!(super::floor_cpu(&config, "t").is_err(), "{config}");
        }
        // The target itself is read in those forms too, its flags a list or one text.
        let inline = "[target]\nt = { rustflags = \"-C target-cpu=x -g\" }\n";
        floor_is(inline, "t", Some("x"));
        // What is not TOML has no floor to read: said, never taken for none.
        assert!(super::floor_cpu("[target.t\n", "t").is_err());
        // A `#` inside a text starts no comment.
        let hash = "[target.t]\nrustflags = [\"-Clink-arg=#x\", \"-Ctarget-cpu=y\"]\n";
        floor_is(hash, "t", Some("y"));
        // An empty level is no floor.
        let empty = "[target.t]\nrustflags = [\"-C\", \"target-cpu=\"]\n";
        floor_is(empty, "t", None);
        // The floor of the repository: one for the aarch64 target of macOS, none for a target it
        // does not name.
        let root = include_str!("../../../.cargo/config.toml");
        floor_is(root, "aarch64-apple-darwin", Some("apple-m1"));
        floor_is(root, "x86_64-unknown-linux-gnu", None);
    }

    /// A project takes the `major.minor` of the channel of the root as its `rust-version`, and
    /// refuses an unused dependency in its table `[lints.cargo]`, not elsewhere.
    #[test]
    fn a_project_off_the_toolchain_of_the_root_is_named() {
        let toolchain = "[toolchain]\nchannel = \"1.100.0\"\n";
        let manifest = "[package]\nname = \"x\"\nrust-version = \"1.100\"\npublish = false\n\n\
                        [lints.cargo]\nunused_dependencies = \"deny\"\n";
        assert_eq!(toolchain_mismatch("x", manifest, toolchain), None);
        let older = manifest.replace("1.100\"", "1.99\"");
        assert!(toolchain_mismatch("x", &older, toolchain).is_some_and(|w| w.contains("1.100")));
        let elsewhere = manifest.replace("[lints.cargo]", "[lints.rust]");
        assert!(
            toolchain_mismatch("x", &elsewhere, toolchain)
                .is_some_and(|w| w.contains("unused_dependencies"))
        );
        assert!(toolchain_mismatch("x", manifest, "[toolchain]\n").is_some());
    }
}
