//! The CPU level of the machine a bench runs on, read on it, never assumed (DEC-148): the target
//! the compiler builds for there; the name it gives to `native`; the target features of
//! `native` itself, which the compiler detects on the machine and which are the ones that count
//! (a virtual machine that hides an extension, one turned off by the firmware, a hybrid chip:
//! `native` is more or less than its name); the architecture; and the features the compiler
//! turns on with no level given. It also gives the `--config` argument that builds for that
//! target at the name, plus exactly the features `native` adds to or takes from it: the build
//! has the features of `native`, from a line that does not say `native` and runs again as it is
//! written. One read of a level by its name ([`at_level`]), one writing of the gap
//! ([`CpuLevel::target_feature_flag`]), and the part of the check of a build every bench shares
//! ([`CpuLevel::check_described`]). Used today by `prep-frame-attente`, `prep-pistes`, the four
//! benches of `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (through `bench/prep-commandes-common/`), and, at a level their
//! question names ([`CpuLevel::named`]), `prep-maths`, `prep-memoire`, `prep-scene-formats`,
//! `prep-ecs`, `prep-reglages-formats` and `prep-ordonnanceur`; any bench that builds a measured
//! program at a level can take it the same way.

use crate::{Stop, collect, collect_with_errors, command_in, start};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Fixed (format): the CPU level the demands of the preparatory benches of P1 name for their
/// builds, the level of the measuring machine they were written for (an M2 Max): a name the
/// compiler checks against the machine that runs them ([`CpuLevel::named`]), never a trait of a
/// machine assumed (DEC-148).
pub const PREPARATORY_CPU_LEVEL: &str = crate::preparatory_cpu_level!();

/// [`PREPARATORY_CPU_LEVEL`] as a text written in the source, the one writing of it: for a name
/// built from it in a constant (`concat!`), as the variants of a bench named after their level.
#[macro_export]
macro_rules! preparatory_cpu_level {
    () => {
        "apple-m2"
    };
}

/// The field of a written level that says how its name was read.
const LEVEL_READ_WITH_FIELD: &str = "level_read_with";
/// The field that says how the features a build is checked against were read.
const NATIVE_FEATURES_READ_WITH_FIELD: &str = "native_features_read_with";

/// How each part of a [`CpuLevel`] is read, written in a result with it.
const HOST_READ_WITH: &str = "rustc -vV (the line host:)";
const LEVEL_READ_WITH: &str = "rustc --print target-cpus (what native stands for)";
const LEVEL_FEATURES_READ_WITH: &str =
    "rustc --print cfg -C target-cpu=<level> (target_arch and target_feature)";
const NATIVE_FEATURES_READ_WITH: &str =
    "rustc --print cfg -C target-cpu=native (the features detected on this machine)";
const DEFAULT_FEATURES_READ_WITH: &str = "rustc --print cfg (no target-cpu: the default level)";

/// Why a level named was not read ([`CpuLevel::read_named`]).
enum NamedStop {
    /// The compiler does not know it, it is `native`, or the machine lacks one of its features.
    Refused(String),
    /// The compiler cannot be read.
    Unread(String),
}

/// The CPU level of this machine, and what the compiler says of it.
#[derive(Debug)]
pub struct CpuLevel {
    /// The folder whose compiler read this level ([`machine_cpu`]): a level named after it is read
    /// by the same compiler ([`named`](Self::named)).
    pub(crate) read_in: PathBuf,
    /// What `rustc -vV` printed, read for the host: a bench writes it as its toolchain instead
    /// of running the compiler again.
    pub version: String,
    /// The target the compiler builds for when given none (`aarch64-apple-darwin`).
    pub host: String,
    /// The name the compiler gives to `native` on this machine (`apple-m2`).
    pub level: String,
    /// The architecture at that level, as `target_arch` names it (`aarch64`).
    pub arch: String,
    /// The target features of `native`, sorted: those the compiler detects on this machine,
    /// which the build must have and a build is checked against.
    pub features: Vec<String>,
    /// The target features the name `level` alone turns on, sorted. Where they differ from
    /// [`features`](Self::features), [`rustflags_config`](Self::rustflags_config) adds the gap.
    pub level_features: Vec<String>,
    /// The target features on with no level given, sorted: the compiler's default level for the
    /// host, today equal to the floor of `.cargo/config.toml` for this target (`apple-m1` for
    /// `aarch64-apple-darwin`) by coincidence, not read from that file; a test,
    /// `the_floor_of_the_repository_is_the_compiler_s_default` (in
    /// `bench/prep-frame-attente/src/main.rs`), keeps that coincidence.
    pub default_features: Vec<String>,
    /// The CPU levels the compiler knows for the host (`rustc --print target-cpus`, `native`
    /// among them): a level a bench names is refused when it is not one of them
    /// ([`level_refused`](Self::level_refused)).
    pub(crate) known_levels: Vec<String>,
}

/// The name the compiler gives the level of the machine it runs on: a result that wrote it, and
/// a replay built with it, would say nothing of the level that was built.
const HOST_LEVEL_ALIAS: &str = "native";

/// The keys of what a measured program says of its build (`describe`) that
/// [`CpuLevel::check_described`] reads: its architecture, and its target features, each on or
/// off.
pub(crate) const DESCRIBED_ARCH: &str = "target_arch";
pub(crate) const DESCRIBED_FEATURES: &str = "target_features";
/// The field of a description that says whether the program was built with debug assertions.
pub(crate) const DESCRIBED_DEBUG_ASSERTIONS: &str = "debug_assertions";

/// Whether a measured program that describes its build as `described` was built without debug
/// assertions, or why not: the check of a build in release, its CPU level apart (a WebAssembly
/// build, compiled for its runner's machine, has none to check).
pub fn check_no_debug_assertions(described: &Value) -> Result<(), String> {
    if described[DESCRIBED_DEBUG_ASSERTIONS].as_bool() != Some(false) {
        return Err("built with debug assertions".to_owned());
    }
    Ok(())
}

/// What the compiler turns on at one CPU level ([`at_level`]).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct AtLevel {
    /// The architecture, as `target_arch` names it (`aarch64`).
    pub arch: String,
    /// The target features, sorted: those the compiler names (an unstable one is not listed).
    pub features: Vec<String>,
}

/// What the compiler of `folder` turns on at the CPU level `level`, run in `folder` so that the
/// toolchain is the bench's (`rustc --print cfg -C target-cpu=<level>`): the one read of a level
/// by its name, for the machine's ([`machine_cpu`]) and for a level a bench is given. An error
/// when the compiler cannot run, or says no architecture. With it, what the compiler wrote on its
/// error output reading it: a level it does not know, it ignores, building at its default, and
/// says so there.
fn at_level(folder: &Path, level: &str) -> Result<(AtLevel, String), String> {
    let flag = format!("target-cpu={level}");
    let (printed, said) = collect_with_errors(
        "rustc",
        start(
            "rustc",
            &mut command_in(folder, "rustc", &["--print", "cfg", "-C", &flag]),
        ),
    )?;
    let arch = arch_in(&printed)
        .ok_or_else(|| format!("{LEVEL_FEATURES_READ_WITH}: no target_arch at {level}"))?
        .to_owned();
    let at = AtLevel {
        arch,
        features: target_features_in(&printed),
    };
    Ok((at, said))
}

/// The CPU level of this machine, as the compiler of `folder` sees it, run in `folder` so that
/// the toolchain is the bench's. The four reads that do not depend on the level's name run
/// together; the one at the name (`at_level`) follows. An error when the compiler cannot run,
/// or says no host, no name for `native`, or no architecture at that name.
pub fn machine_cpu(folder: &Path) -> Result<CpuLevel, String> {
    let version = start("rustc", &mut command_in(folder, "rustc", &["-vV"]));
    let listed = start(
        "rustc",
        &mut command_in(folder, "rustc", &["--print", "target-cpus"]),
    );
    let default = start(
        "rustc",
        &mut command_in(folder, "rustc", &["--print", "cfg"]),
    );
    let native = start(
        "rustc",
        &mut command_in(
            folder,
            "rustc",
            &[
                "--print",
                "cfg",
                "-C",
                &format!("target-cpu={HOST_LEVEL_ALIAS}"),
            ],
        ),
    );
    // Every child is collected before any error returns: none is left running.
    let (version, listed, default, native) = (
        collect("rustc", version),
        collect("rustc", listed),
        collect("rustc", default),
        collect("rustc", native),
    );
    let (version, listed, default, native) = (version?, listed?, default?, native?);
    let host = host_in(&version)
        .ok_or_else(|| format!("{HOST_READ_WITH}: no host in {version:?}"))?
        .to_owned();
    let level = native_level(&listed)
        .ok_or_else(|| format!("{LEVEL_READ_WITH}: no level (expected \"(currently <level>)\")"))?
        .to_owned();
    let (at_name, _said) = at_level(folder, &level)?;
    Ok(CpuLevel {
        host,
        level,
        arch: at_name.arch,
        features: target_features_in(&native),
        level_features: at_name.features,
        default_features: target_features_in(&default),
        known_levels: known_levels_in(&listed).map(str::to_owned).collect(),
        version,
        read_in: folder.to_owned(),
    })
}

/// The level `level` a bench fixes, on this machine as the compiler of `folder` reads it
/// ([`machine_cpu`], then [`CpuLevel::named`]), before any build: a failure, the bench stopped,
/// when the compiler does not know it or the machine does not run it. Its `version` is what
/// `rustc -vV` printed, the toolchain a result writes.
pub fn named_level(folder: &Path, level: &str) -> Result<CpuLevel, Stop> {
    machine_cpu(folder).map_err(Stop::Failed)?.named(level)
}

impl CpuLevel {
    /// The `--config` argument that builds for the host with the features of `native`:
    /// `target."<host>".rustflags=["-C","target-cpu=<level>"]`, and when `native` differs from
    /// its name, `"-C","target-feature=<gap>"` after it ([`feature_gap`](Self::feature_gap)).
    /// Cargo builds for the host when it is given no `--target`, so the key is the host read,
    /// never a target written in a bench; quoted, so that a host with a dot in its name stays
    /// one key.
    pub fn rustflags_config(&self) -> String {
        let completed = self
            .target_feature_flag()
            .map(|flag| format!(",\"-C\",\"{flag}\""))
            .unwrap_or_default();
        format!(
            "target.\"{}\".rustflags=[\"-C\",\"target-cpu={}\"{completed}]",
            self.host, self.level
        )
    }

    /// What `native` adds to its name (`+feature`) and takes from it (`-feature`), sorted by
    /// feature: empty when the machine is its name. Of the features the compiler names.
    pub fn feature_gap(&self) -> Vec<String> {
        gap_between(&self.features, &self.level_features)
    }

    /// The flag of `rustc` that completes the name to `native`, `target-feature=<gap>` (the
    /// [`feature_gap`](Self::feature_gap), joined by commas), given after `-C`: the one writing
    /// of the gap, for [`rustflags_config`](Self::rustflags_config) and for a bench that builds
    /// its own list of flags. `None` when the gap is empty.
    pub fn target_feature_flag(&self) -> Option<String> {
        let gap = self.feature_gap();
        (!gap.is_empty()).then(|| format!("target-feature={}", gap.join(",")))
    }

    /// The level `level` on this machine's host, as the compiler that read the machine's gives its
    /// features (`at_level` in `read_in`; the machine's own level not read
    /// again): the level a bench builds at when its question names one, built for the host read
    /// ([`rustflags_config`](Self::rustflags_config)). For a level the bench fixes itself: a
    /// failure (1) when the compiler does not know it (`level_refused`),
    /// when the machine lacks one of its features (`at_named`: the stable compiler does not say the
    /// unstable ones, `sme` for one, so that `apple-m4` passes on an `apple-m2`), or when the
    /// compiler cannot be read; [`named_by_setting`](Self::named_by_setting) for a level a setting
    /// gives.
    pub fn named(&self, level: &str) -> Result<CpuLevel, Stop> {
        self.read_named(level).map_err(|stop| match stop {
            NamedStop::Refused(why) | NamedStop::Unread(why) => Stop::Failed(why),
        })
    }

    /// [`named`](Self::named) for a level the setting `setting` gives, the setting named in the
    /// stop: a refusal is one of usage (2), the setting to change; a compiler that cannot be read
    /// stays a failure (1). The one rule of a level given by a setting.
    pub fn named_by_setting(&self, setting: &str, level: &str) -> Result<CpuLevel, Stop> {
        self.read_named(level).map_err(|stop| match stop {
            NamedStop::Refused(why) => Stop::Usage(format!("{setting}: {why}")),
            NamedStop::Unread(why) => Stop::Failed(format!("{setting}: {why}")),
        })
    }

    /// [`named`](Self::named), the refusal of the level told apart from a compiler that cannot be
    /// read.
    fn read_named(&self, level: &str) -> Result<CpuLevel, NamedStop> {
        // `native` refused before the compiler runs: nothing it says would take it.
        if let Some(why) = self.level_refused(level, "") {
            return Err(NamedStop::Refused(why));
        }
        // The machine's own level, already read by its name: not read again.
        let at = if level == self.level {
            AtLevel {
                arch: self.arch.clone(),
                features: self.level_features.clone(),
            }
        } else {
            let (at, said) = at_level(&self.read_in, level).map_err(NamedStop::Unread)?;
            if let Some(why) = self.level_refused(level, &said) {
                return Err(NamedStop::Refused(why));
            }
            at
        };
        self.at_named(level, at).map_err(NamedStop::Refused)
    }

    /// Why a bench may not name the level `level`, or `None`, `said` being what the compiler
    /// wrote on its error output reading it: `native`, which names no level (a result or a
    /// replay that wrote it would not say which was built); or a level the compiler does not
    /// know for the host, at which it would build at its default without failing, a result then
    /// carrying a name that was not built (DEC-148). A level is known when the compiler lists it
    /// ([`known_levels`](Self::known_levels)), or when it reads it without a word that names it
    /// (between quotes or backquotes; the compiler's warning is the only trace of a level it does
    /// not know): it takes some names it does not list (`apple-m2`, another name of a level it
    /// lists). The one writing of this refusal.
    fn level_refused(&self, level: &str, said: &str) -> Option<String> {
        let listed = self.known_levels.iter().any(|known| known == level);
        if level == HOST_LEVEL_ALIAS {
            Some(format!(
                "'{HOST_LEVEL_ALIAS}' names no level, and a result or a replay that wrote it would \
                 not say which was built; give a level by its name (rustc --print target-cpus)"
            ))
        } else if !listed
            && (said.contains(&format!("'{level}'")) || said.contains(&format!("`{level}`")))
        {
            Some(format!(
                "'{level}' is not a CPU level rustc knows for {} (rustc --print target-cpus; \
                 rustc says: {said})",
                self.host
            ))
        } else {
            None
        }
    }

    /// The level `level` on this machine's host, its features those `at` gives, both the ones a
    /// build is checked against and the ones of its name: no gap, no `target-feature`. Refused,
    /// the features missing named, when one of them is not among this machine's
    /// ([`features`](Self::features)): a program built there would hold instructions this
    /// machine does not run. So is the machine's own name when it hides features of it, which its
    /// result would carry falsely: the level read ([`machine_cpu`]) builds with the features the
    /// machine has, its gap written.
    pub(crate) fn at_named(&self, level: &str, at: AtLevel) -> Result<CpuLevel, String> {
        let missing: Vec<&str> = at
            .features
            .iter()
            .filter(|f| !self.features.contains(f))
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            let missing = missing.join(", ");
            // A virtual machine often hides features of the processor it names.
            return Err(if level == self.level {
                format!(
                    "this machine is named '{level}' but hides features of that level: {missing}; \
                     a build at that name would not run here, and one without them is not that \
                     level: name a level it has whole, or build at the level read on the machine, \
                     which leaves them out and writes the gap"
                )
            } else {
                format!(
                    "the level '{level}' turns on features this machine ({}) does not have: \
                     {missing}",
                    self.level
                )
            });
        }
        Ok(CpuLevel {
            version: self.version.clone(),
            host: self.host.clone(),
            level: level.to_owned(),
            arch: at.arch,
            level_features: at.features.clone(),
            features: at.features,
            default_features: self.default_features.clone(),
            known_levels: self.known_levels.clone(),
            read_in: self.read_in.clone(),
        })
    }

    /// Whether a measured program that describes its build as `described` (`target_arch`, and
    /// `target_features`: each feature it reports, on or off) was built at this level, or why
    /// not: the architecture of the level; each feature it reports on exactly when it is among
    /// [`features`](Self::features) (those of `native`, the name plus its gap, for the
    /// machine's level); and one of them at least on, since a list that checks nothing is
    /// refused (on another architecture, a level never applied would pass). The part of the
    /// check every bench shares; a bench adds its own (debug assertions, the count of the
    /// allocations).
    pub fn check_described(&self, described: &Value) -> Result<(), String> {
        let arch = described[DESCRIBED_ARCH].as_str();
        if arch != Some(self.arch.as_str()) {
            return Err(format!(
                "built for the architecture {}, not {} of the host {}",
                arch.unwrap_or("none"),
                self.arch,
                self.host
            ));
        }
        let Some(features) = described[DESCRIBED_FEATURES].as_object() else {
            return Err("the program describes no target features".to_owned());
        };
        let on_at_level = |name: &String| self.features.contains(name);
        let differing: Vec<&str> = features
            .iter()
            .filter(|(name, on)| on.as_bool() != Some(on_at_level(name)))
            .map(|(name, _)| name.as_str())
            .collect();
        if !differing.is_empty() {
            return Err(format!(
                "these features are not as the level {} with its gap {:?} sets them: {}",
                self.level,
                self.feature_gap(),
                differing.join(", ")
            ));
        }
        if !features.keys().any(on_at_level) {
            return Err(format!(
                "none of the features the program describes ({}) is on at the level {} with its \
                 gap: the check would check nothing; describe one of this architecture",
                features
                    .keys()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join(", "),
                self.level
            ));
        }
        Ok(())
    }

    /// [`check_described`](Self::check_described), then no debug assertions
    /// ([`check_no_debug_assertions`]): the check of a measured program built in release at this
    /// level, to which a bench adds its own (the count of the allocations, the panic strategy).
    pub fn check_release_described(&self, described: &Value) -> Result<(), String> {
        self.check_described(described)?;
        check_no_debug_assertions(described)
    }

    /// [`check_release_described`](Self::check_release_described), then the `options` a bench
    /// asks of its build (`{"simd": true}`, its allocator, its panic strategy): each held by the
    /// description (`describes`), or refused, what the build says of them written. The one check
    /// « level, release, options » of the benches.
    pub fn check_release_with(&self, described: &Value, options: &Value) -> Result<(), String> {
        self.check_release_described(described)?;
        if crate::describes(described, options) {
            return Ok(());
        }
        let said: serde_json::Map<String, Value> = options
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, _)| (key.clone(), described[key.as_str()].clone()))
            .collect();
        Err(format!(
            "its options are not {options}: it says {}",
            Value::Object(said)
        ))
    }

    /// The build `what` at this level, as an error names it: `<what> (host <host>, level
    /// <level>)`, the one writing of that name.
    pub fn build_named(&self, what: &str) -> String {
        format!("{what} (host {}, level {})", self.host, self.level)
    }

    /// Of the features a measured program describes (`target_features`), those `native` sets
    /// otherwise than the default (`differing_from_default`):
    /// the check of its build tells the level from the default through these only.
    pub fn described_differing_from_default(&self, described: &Value) -> Vec<String> {
        let names = described[DESCRIBED_FEATURES]
            .as_object()
            .into_iter()
            .flat_map(|f| f.keys().map(String::as_str));
        self.differing_from_default(names)
    }

    /// What a result writes of the level ([`written`](Self::written)), and whether the check of
    /// the build `described` tells native from the compiler's default
    /// (`level_checked_against_default`: one feature at least that it describes set otherwise by
    /// the two), through which features (`features_differing_from_default`).
    pub fn written_with_default_check(&self, described: &Value, read_in: &str) -> Value {
        let differing = self.described_differing_from_default(described);
        let mut written = self.written(read_in);
        written["level_checked_against_default"] = json!(!differing.is_empty());
        written["features_differing_from_default"] = json!(differing);
        written
    }

    /// Of the features `names`, those `native` sets otherwise than the default, sorted: a
    /// build checked feature by feature against native shows the level acted only through
    /// these. Empty, the check cannot tell native (the level read plus its gap) from the
    /// default.
    fn differing_from_default<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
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

    /// [`CpuLevel::written`] for a level a bench was given rather than read on the machine: how
    /// its name (`level_read_with`) and the features a build is checked against
    /// (`features_read_with`) were read, in place of how the machine's are.
    pub fn written_given(
        &self,
        read_in: &str,
        level_read_with: &str,
        features_read_with: &str,
    ) -> Value {
        let mut written = self.written(read_in);
        written[LEVEL_READ_WITH_FIELD] = json!(level_read_with);
        written[NATIVE_FEATURES_READ_WITH_FIELD] = json!(features_read_with);
        written
    }

    /// What a result writes of the level: its parts, how each was read, and where (`read_in`,
    /// the folder given to [`machine_cpu`], as the bench names it).
    pub fn written(&self, read_in: &str) -> Value {
        json!({
            "host": self.host,
            "level": self.level,
            "target_arch": self.arch,
            "target_features": self.features,
            "level_target_features": self.level_features,
            "feature_gap": self.feature_gap(),
            "default_target_features": self.default_features,
            "host_read_with": HOST_READ_WITH,
            LEVEL_READ_WITH_FIELD: LEVEL_READ_WITH,
            NATIVE_FEATURES_READ_WITH_FIELD: NATIVE_FEATURES_READ_WITH,
            "level_features_read_with": LEVEL_FEATURES_READ_WITH,
            "default_features_read_with": DEFAULT_FEATURES_READ_WITH,
            "read_in": read_in,
        })
    }
}

/// The features to add to `level` (`+name`) and to take from it (`-name`) to have `native`,
/// sorted by name. Both lists are sorted.
fn gap_between(native: &[String], level: &[String]) -> Vec<String> {
    let added = native
        .iter()
        .filter(|f| !level.contains(f))
        .map(|f| ('+', f));
    let taken = level
        .iter()
        .filter(|f| !native.contains(f))
        .map(|f| ('-', f));
    let mut gap: Vec<(char, &String)> = added.chain(taken).collect();
    gap.sort_by(|a, b| a.1.cmp(b.1));
    gap.into_iter()
        .map(|(sign, f)| format!("{sign}{f}"))
        .collect()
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
        .find(|l| l.split_whitespace().next() == Some(HOST_LEVEL_ALIAS))?;
    let level = line.split_once("(currently ")?.1.split_once(')')?.0.trim();
    (!level.is_empty()).then_some(level)
}

/// The CPU levels `rustc --print target-cpus` lists: the first word of each indented line.
fn known_levels_in(listed: &str) -> impl Iterator<Item = &str> {
    listed
        .lines()
        .filter(|l| l.starts_with(char::is_whitespace))
        .filter_map(|l| l.split_whitespace().next())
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

/// The names of the `target_feature="…"` lines of `rustc --print cfg`, sorted: the features
/// the compiler names (an unstable one is not listed). A bench that reads a level of its own
/// takes [`at_level`].
fn target_features_in(printed: &str) -> Vec<String> {
    let mut features: Vec<String> = cfg_values(printed, "target_feature")
        .map(str::to_owned)
        .collect();
    features.sort();
    features
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{aarch64_level, cpu_level, described, owned};

    /// A level named by a bench, on this machine: its own features, no gap; refused when it
    /// turns on one the machine lacks, that one named.
    #[test]
    fn a_named_level_takes_its_features_and_is_refused_past_the_machine() {
        let machine = aarch64_level("apple-m2", &["bf16", "i8mm", "neon"]);
        let at = |features: &[&str]| AtLevel {
            arch: "aarch64".to_owned(),
            features: features.iter().map(|f| (*f).to_owned()).collect(),
        };
        let m1 = machine.at_named("apple-m1", at(&["neon"]));
        assert!(m1.as_ref().is_ok_and(|cpu| cpu.level == "apple-m1"
            && cpu.features == ["neon"]
            && cpu.feature_gap().is_empty()
            && cpu.host == "aarch64-apple-darwin"));
        let names = ["neon", "bf16", "i8mm"];
        assert!(m1.is_ok_and(|cpu| {
            cpu.check_release_described(&described("aarch64", &names, &["neon"], false))
                .is_ok()
                && cpu
                    .check_release_described(&described("aarch64", &names, &names, false))
                    .is_err()
        }));
        let past = machine.at_named("apple-m9", at(&["neon", "sve2"]));
        assert!(past.is_err_and(|m| m.contains("sve2") && !m.contains("neon")));
    }

    /// The levels the compiler lists are read from their lines; a level a bench names is refused
    /// when it is `native` or none of them, on whatever host: an x86-64 machine never takes the
    /// name of an Apple chip.
    #[test]
    fn a_named_level_is_one_the_compiler_lists() {
        let listed = "Available CPUs for this target:\n    native          - Select the CPU of \
                      the current host (currently apple-m2).\n    a64fx\n    apple-m1\n    \
                      apple-m2\n";
        let known: Vec<&str> = known_levels_in(listed).collect();
        assert_eq!(known, ["native", "a64fx", "apple-m1", "apple-m2"]);
        let m2 = CpuLevel {
            known_levels: owned(&known),
            ..aarch64_level("apple-m2", &["neon"])
        };
        let unknown = |level: &str| {
            format!("'{level}' is not a recognized processor for this target (ignoring processor)")
        };
        assert_eq!(m2.level_refused("apple-m1", ""), None);
        // Not listed, but read without a word: another name of a level it lists.
        assert_eq!(m2.level_refused("apple-m3", ""), None);
        assert!(
            m2.level_refused("native", "")
                .is_some_and(|w| w.contains("names no level"))
        );
        assert!(
            m2.level_refused("apple-m9", &unknown("apple-m9"))
                .is_some_and(|w| w.contains("'apple-m9'"))
        );
        // The name between backquotes, as the compiler quotes elsewhere, is read too.
        assert!(
            m2.level_refused(
                "apple-m9",
                "`apple-m9` is not a recognized processor for this target"
            )
            .is_some()
        );
        let x86 = CpuLevel {
            known_levels: owned(&["native", "x86-64", "znver4"]),
            ..level("x86_64-unknown-linux-gnu", "znver4")
        };
        assert!(
            x86.level_refused("apple-m2", &unknown("apple-m2"))
                .is_some_and(|w| w.contains("'apple-m2'") && w.contains("x86_64-unknown-linux-gnu"))
        );
        // A level taken by its name keeps the levels known, for a level named after it.
        let at = AtLevel {
            arch: "aarch64".to_owned(),
            features: owned(&["neon"]),
        };
        assert!(
            m2.at_named("apple-m1", at)
                .is_ok_and(|m1| m1.known_levels == m2.known_levels)
        );
    }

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
        assert_eq!(target_features_in(printed), ["bf16", "i8mm", "neon"]);
        assert!(target_features_in("target_os=\"macos\"\n").is_empty());
        assert_eq!(arch_in("target_os=\"macos\"\n"), None);
    }

    /// A level of no architecture and no features: each test sets what it reads.
    fn level(host: &str, level: &str) -> CpuLevel {
        cpu_level(host, level, "", &[])
    }

    /// `native` read beside its name, on texts of `--print cfg`: a machine that hides `avx512f`
    /// and has `sha` its name lacks. The gap is read, then given to the build as
    /// `target-feature`, so that the line written builds what `native` would.
    #[test]
    fn a_native_that_is_not_its_name_completes_the_build() {
        let at_name = "target_arch=\"x86_64\"\ntarget_feature=\"avx2\"\n\
                       target_feature=\"avx512f\"\ntarget_feature=\"sse2\"\n";
        let at_native = "target_arch=\"x86_64\"\ntarget_feature=\"avx2\"\n\
                         target_feature=\"sha\"\ntarget_feature=\"sse2\"\n";
        let read = CpuLevel {
            arch: arch_in(at_native).unwrap_or_default().to_owned(),
            features: target_features_in(at_native),
            level_features: target_features_in(at_name),
            ..level("x86_64-unknown-linux-gnu", "znver4")
        };
        assert_eq!(read.feature_gap(), ["-avx512f", "+sha"]);
        assert_eq!(
            read.target_feature_flag().as_deref(),
            Some("target-feature=-avx512f,+sha")
        );
        assert_eq!(
            read.rustflags_config(),
            "target.\"x86_64-unknown-linux-gnu\".rustflags=\
             [\"-C\",\"target-cpu=znver4\",\"-C\",\"target-feature=-avx512f,+sha\"]"
        );
        let written = read.written("here");
        assert_eq!(written["feature_gap"], json!(["-avx512f", "+sha"]));
        assert_eq!(written["target_features"], json!(["avx2", "sha", "sse2"]));
        assert_eq!(
            written["level_target_features"],
            json!(["avx2", "avx512f", "sse2"])
        );
        let same = CpuLevel {
            features: target_features_in(at_name),
            level_features: target_features_in(at_name),
            ..level("x86_64-unknown-linux-gnu", "znver4")
        };
        assert!(same.feature_gap().is_empty());
        assert_eq!(same.target_feature_flag(), None);
        assert!(!same.rustflags_config().contains("target-feature"));
    }

    /// The check every bench shares: the architecture, each feature reported on exactly when
    /// `native` has it (the name plus its gap), and one of them at least on.
    #[test]
    fn a_build_is_checked_against_the_features_of_native() {
        let names = [
            "neon", "bf16", "i8mm", "sse2", "sse4.2", "avx2", "fma", "avx512f",
        ];
        let m2_with = |native: &[&str]| CpuLevel {
            arch: "aarch64".to_owned(),
            features: native.iter().map(|f| (*f).to_owned()).collect(),
            level_features: ["bf16", "i8mm", "neon"].map(str::to_owned).to_vec(),
            ..level("aarch64-apple-darwin", "apple-m2")
        };
        let m2 = m2_with(&["bf16", "i8mm", "neon"]);
        let at_m2 = ["neon", "bf16", "i8mm"];
        assert_eq!(
            m2.check_described(&described("aarch64", &names, &at_m2, false)),
            Ok(())
        );
        // A feature of the level missing, or one on that the level lacks: named.
        let missing = m2.check_described(&described("aarch64", &names, &["neon"], false));
        assert!(
            missing
                .as_ref()
                .is_err_and(|w| w.contains("bf16, i8mm") && w.contains("apple-m2")),
            "{missing:?}"
        );
        let past = m2.check_described(&described(
            "aarch64",
            &names,
            &["neon", "bf16", "i8mm", "fma"],
            false,
        ));
        assert!(
            past.as_ref().is_err_and(|w| w.ends_with(": fma")),
            "{past:?}"
        );
        // Checked against native, not the name: a machine that hides `i8mm` from its name.
        let hidden = m2_with(&["bf16", "neon"]);
        assert_eq!(
            hidden.check_described(&described("aarch64", &names, &["neon", "bf16"], false)),
            Ok(())
        );
        let as_name = hidden.check_described(&described("aarch64", &names, &at_m2, false));
        assert!(
            as_name.as_ref().is_err_and(|w| w.contains("[\"-i8mm\"]")),
            "{as_name:?}"
        );
        // Another architecture, or none said.
        let other = m2.check_described(&described("x86_64", &names, &["sse2"], false));
        assert!(
            other
                .as_ref()
                .is_err_and(|w| w.contains("architecture x86_64, not aarch64")),
            "{other:?}"
        );
        let none = m2.check_described(&json!({ "target_features": {} }));
        assert!(
            none.as_ref()
                .is_err_and(|w| w.contains("architecture none,")),
            "{none:?}"
        );
        // No features described, or none on at the level: the check would check nothing.
        let unsaid = m2.check_described(&json!({ "target_arch": "aarch64" }));
        assert!(
            unsaid
                .as_ref()
                .is_err_and(|w| w.contains("no target features")),
            "{unsaid:?}"
        );
        let bare = CpuLevel {
            arch: "riscv64".to_owned(),
            features: vec!["m".to_owned()],
            ..level("riscv64gc-unknown-linux-gnu", "generic-rv64")
        };
        let nothing = bare.check_described(&described("riscv64", &names, &[], false));
        assert!(
            nothing.as_ref().is_err_and(|w| w.contains("check nothing")),
            "{nothing:?}"
        );
        let empty = m2.check_described(&described("aarch64", &[], &[], false));
        assert!(
            empty.as_ref().is_err_and(|w| w.contains("check nothing")),
            "{empty:?}"
        );
    }

    /// The check of a build in release: the common check, then no debug assertions, its refusal
    /// said once for every bench.
    #[test]
    fn a_build_in_release_is_checked_by_the_common_check_then_without_debug_assertions() {
        let names = ["neon", "bf16", "i8mm", "sse2", "avx2"];
        let m2 = aarch64_level("apple-m2", &["bf16", "i8mm", "neon"]);
        let on = ["neon", "bf16", "i8mm"];
        assert_eq!(
            m2.check_release_described(&described("aarch64", &names, &on, false)),
            Ok(())
        );
        // The common check's refusal, word for word.
        let missing = described("aarch64", &names, &["neon"], false);
        assert!(m2.check_release_described(&missing).is_err());
        assert_eq!(
            m2.check_release_described(&missing),
            m2.check_described(&missing)
        );
        // Built with debug assertions, or not said: refused though the common check passes.
        let debug = described("aarch64", &names, &on, true);
        assert_eq!(m2.check_described(&debug), Ok(()));
        assert_eq!(
            m2.check_release_described(&debug),
            Err("built with debug assertions".to_owned())
        );
        let mut unsaid = described("aarch64", &names, &on, false);
        unsaid["debug_assertions"] = Value::Null;
        assert!(m2.check_release_described(&unsaid).is_err());
        assert_eq!(
            check_no_debug_assertions(&described("wasm32", &[], &[], false)),
            Ok(())
        );
    }

    /// The check tells the level from the default only through the described features the two
    /// set otherwise: `bf16` and `i8mm` at `apple-m2`, none at `apple-m1` (the default of the
    /// host), which the result says.
    #[test]
    fn the_result_says_whether_the_check_tells_the_level_from_the_default() {
        let names = ["neon", "bf16", "i8mm", "sse2", "avx2"];
        let m2 = CpuLevel {
            default_features: vec!["neon".to_owned()],
            ..aarch64_level("apple-m2", &["bf16", "i8mm", "neon"])
        };
        let m2_build = described("aarch64", &names, &["neon", "bf16", "i8mm"], false);
        let check = m2.written_with_default_check(&m2_build, "here");
        assert_eq!(check["level_checked_against_default"], json!(true));
        assert_eq!(
            check["features_differing_from_default"],
            json!(["bf16", "i8mm"])
        );
        assert_eq!(check["read_in"], json!("here"));
        let m1 = CpuLevel {
            default_features: vec!["neon".to_owned()],
            ..aarch64_level("apple-m1", &["neon"])
        };
        let m1_build = described("aarch64", &names, &["neon"], false);
        let check = m1.written_with_default_check(&m1_build, "here");
        assert_eq!(check["level_checked_against_default"], json!(false));
        assert_eq!(check["features_differing_from_default"], json!([]));
        assert!(m1.described_differing_from_default(&m1_build).is_empty());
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
            written["level_features_read_with"]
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

    /// The folder of this crate, in which the compiler of this machine is asked.
    fn here() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
    }

    /// The level of this machine, read in [`here`]; a reading that fails fails the test.
    fn read_here() -> CpuLevel {
        match machine_cpu(here()) {
            Ok(read) => read,
            Err(error) => panic!("the level of this machine is read: {error}"),
        }
    }

    /// Cargo takes the key as it is written, quoted host included: read for this machine's host
    /// and level, given to `cargo metadata` on this project, which parses every `--config` and
    /// refuses one it cannot.
    #[test]
    fn cargo_takes_the_config_as_written() {
        let read = read_here();
        let metadata = |config: &str| {
            crate::text_in(
                here(),
                "cargo",
                &[
                    "metadata",
                    "--format-version",
                    "1",
                    "--no-deps",
                    "--offline",
                    "--config",
                    config,
                ],
            )
        };
        let config = read.rustflags_config();
        let taken = metadata(&config);
        assert!(taken.is_ok(), "{config}: {taken:?}");
        // The form with a gap to `native` too, whatever this machine's gap.
        let gapped = CpuLevel {
            features: vec!["sve".to_owned()],
            ..level(&read.host, &read.level)
        };
        let config = gapped.rustflags_config();
        assert!(config.contains("target-feature=+sve"), "{config}");
        let taken = metadata(&config);
        assert!(taken.is_ok(), "{config}: {taken:?}");
        let refused = metadata("target.\"x");
        assert!(
            refused.is_err(),
            "a broken key must be refused: {refused:?}"
        );
    }

    /// A level the compiler of this machine does not know for its host, and `native`, are
    /// refused by name: the compiler would build at its default without a word, and a result
    /// would carry the name given (an x86-64 build marked `apple-m2`, DEC-148). Nothing here
    /// depends on the features of this machine.
    #[test]
    fn a_level_the_compiler_does_not_know_is_refused() {
        let read = read_here();
        let unknown = read.named("t3dd-no-such-level");
        assert!(
            unknown.as_ref().is_err_and(|w| matches!(w, Stop::Failed(_))
                && w.message().contains("'t3dd-no-such-level'")
                && w.message().contains(&read.host)),
            "{unknown:?}"
        );
        // Given by a setting, the refusal is one of usage, the setting named.
        let given = read.named_by_setting("T3DD_X_CPU", "t3dd-no-such-level");
        assert!(
            given.as_ref().is_err_and(|w| matches!(w, Stop::Usage(_))
                && w.message().starts_with("T3DD_X_CPU: ")
                && w.message().contains("'t3dd-no-such-level'")),
            "{given:?}"
        );
        let alias = read.named("native");
        assert!(
            alias
                .as_ref()
                .is_err_and(|w| w.message().contains("names no level")),
            "{alias:?}"
        );
    }

    /// The level of the machine, given by its name, is built for the host read, never a host
    /// written in a bench; refused on a machine that hides features of that name (a virtual
    /// machine, issue #147), the hidden ones and the ways out said: a program built at the whole
    /// name would hold instructions the machine does not run, and a build without them is not that
    /// level. The level read on the machine builds there with the features it has, the gap written.
    #[test]
    fn the_name_of_a_machine_that_hides_features_is_refused_and_its_level_read_is_built() {
        let whole = cpu_level(
            "x86_64-unknown-linux-gnu",
            "emeraldrapids",
            "x86_64",
            &["avx2", "avx512fp16", "avxvnni", "sse2"],
        );
        let own = whole.named(&whole.level);
        assert!(
            own.as_ref().is_ok_and(|own| {
                own.rustflags_config() == whole.rustflags_config()
                    && own
                        .rustflags_config()
                        .starts_with("target.\"x86_64-unknown-linux-gnu\".")
            }),
            "{own:?}"
        );

        let hiding = CpuLevel {
            features: owned(&["avx2", "sse2"]),
            ..whole
        };
        let refused = hiding.named(&hiding.level);
        assert!(
            refused.as_ref().is_err_and(|why| {
                let why = why.message();
                why.contains("avx512fp16, avxvnni")
                    && why.contains("hides")
                    && !why.contains("avx2")
            }),
            "{refused:?}"
        );
        assert!(
            hiding
                .rustflags_config()
                .ends_with("\"target-feature=-avx512fp16,-avxvnni\"]")
        );
        let written = hiding.written("here");
        assert_eq!(written["target_features"], json!(["avx2", "sse2"]));
        assert_eq!(written["feature_gap"], json!(["-avx512fp16", "-avxvnni"]));
        // A level this machine has whole is taken by its name.
        let lower = AtLevel {
            arch: "x86_64".to_owned(),
            features: owned(&["avx2", "sse2"]),
        };
        assert!(
            hiding
                .at_named("x86-64-v3", lower)
                .is_ok_and(|at| at.feature_gap().is_empty())
        );
    }

    /// The compiler of this machine names a host, a level for `native` and an architecture at
    /// it, the same as the one this test was built for: read on the machine, nothing written
    /// for one.
    #[test]
    fn the_level_of_this_machine_is_read() {
        let read = read_here();
        assert!(!read.host.is_empty() && !read.level.is_empty());
        assert_eq!(read.arch, std::env::consts::ARCH);
        assert!(read.version.contains(&format!("host: {}", read.host)));
        assert!(!read.features.is_empty() && !read.level_features.is_empty());
        // The name plus the gap gives the features of `native`, as the compiler names them: read
        // with the flags the build is given, nothing compiled.
        let level = format!("target-cpu={}", read.level);
        let gap = format!("target-feature={}", read.feature_gap().join(","));
        let mut args = vec!["--print", "cfg", "-C", &level];
        if !read.feature_gap().is_empty() {
            args.extend(["-C", &gap]);
        }
        let built = crate::text_in(here(), "rustc", &args);
        assert!(built.is_ok(), "{built:?}");
        assert_eq!(
            target_features_in(&built.unwrap_or_default()),
            read.features
        );
    }
}
