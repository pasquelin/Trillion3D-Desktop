//! The release profile a bench gives its builds again by `--config`, written once: a
//! configuration file of Cargo would change the profile of a manifest otherwise, while
//! `--config` comes before every file. And, for the tests of a bench, the check that it pins
//! the profile its manifest writes.

/// The release profile of the engine (root `Cargo.toml`, T-BUILD-1), as the `--config` settings
/// a bench gives its build; a configuration file of Cargo (`~/.cargo/config.toml`, a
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

/// The fewest keys of a profile [`pinned_profile_mismatch`] checks: a table that writes fewer
/// was not read as a profile.
#[cfg(any(test, feature = "test-support"))]
const LEAST_CHECKED: usize = 4;

/// The lines `key = value` of the table `header` (`[profile.release]`) of `manifest`, comments
/// left out, as written.
#[cfg(any(test, feature = "test-support"))]
pub fn profile_table(manifest: &str, header: &str) -> Vec<(String, String)> {
    manifest
        .split(&format!("{header}\n"))
        .nth(1)
        .and_then(|rest| rest.split("\n[").next())
        .unwrap_or("")
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .filter_map(|l| l.split_once(" = "))
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
}

/// Why the settings `pinned` do not give again the table `[profile.<profile>]` of `manifest`;
/// `None` when they do: every key the table writes pinned with its value
/// (`profile.<profile>.<key>=<value>`), four keys at least. `inherits` is not a setting of the
/// build; `strip` is passed over unless `pinned` pins it, since it changes no instruction.
#[cfg(any(test, feature = "test-support"))]
pub fn pinned_profile_mismatch(manifest: &str, profile: &str, pinned: &[&str]) -> Option<String> {
    let prefix = format!("profile.{profile}.");
    let pins = |key: &str| {
        let key = format!("{prefix}{key}=");
        pinned.iter().find_map(move |s| s.strip_prefix(&key))
    };
    let strip_pinned = pins("strip").is_some();
    let written = profile_table(manifest, &format!("[profile.{profile}]"));
    let mut checked = 0;
    for (key, value) in &written {
        if key == "inherits" || (key == "strip" && !strip_pinned) {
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

#[cfg(test)]
mod tests {
    use super::*;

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
        // Too few keys written to tell: refused.
        let short = "[profile.release]\nopt-level = 3\n";
        assert!(pinned_profile_mismatch(short, "release", &PINNED_RELEASE).is_some());
        // Another profile, inheriting: `inherits` is passed over.
        let game = "[profile.game-release]\ninherits = \"release\"\nopt-level = 3\nlto = \"fat\"\n\
                    codegen-units = 1\npanic = \"unwind\"\n";
        let pinned = PINNED_RELEASE.map(|s| {
            s.replace("release.", "game-release.")
                .replace("\"abort\"", "\"unwind\"")
        });
        let pinned: Vec<&str> = pinned.iter().map(String::as_str).collect();
        assert_eq!(pinned_profile_mismatch(game, "game-release", &pinned), None);
    }
}
