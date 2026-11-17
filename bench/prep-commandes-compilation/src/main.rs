//! The command of the preparatory bench `prep-commandes-compilation`: what the dependencies of
//! `commandes.md` cost to build, and what the forms of the host's entry point weigh in an
//! executable (README.md of the bench; demand: bench 4 of
//! `docs/plan/P1-bancs-preparatoires/commandes.md`).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --manifest-path bench/prep-commandes-compilation/Cargo.toml --target-dir target/bench/prep-commandes-compilation -- [--trial] [--output <file>]
//! ```
//!
//! The machine side is `bench-runner`'s. Each trial, each leaf of `leaves/` (in turn, the
//! order turning from one trial to the next) is copied with the echo server it may use into a
//! folder of its own outside the repository, then built there: in `dev`, cold (an empty build
//! folder), after a one-line edit, with no change; the host-side leaves and the witness also in
//! `release`, cold, and their executable weighed. Every build is offline, locked, and runs
//! alone.
//!
//! Settings, besides those of `bench-runner`:
//!
//! | Variable | Default | Meaning |
//! |----------|---------|---------|
//! | `T3DD_PREP_COMPILATION_LEAVES` | all of them | the leaves, by name without `leaf-` |
//! | `T3DD_PREP_COMPILATION_TRIALS` | 5 | trials of each build |
//! | `T3DD_PREP_COMPILATION_RELEASE_LEAVES` | `h-a,h-b,h-c,witness` | leaves also built in release and weighed; empty (`""`): none |
//! | `T3DD_PREP_COMMANDES_TMPDIR` | `$TMPDIR` | folder of the copies and their build folders, outside the repository |

use bench_runner::{Bench, Context, Stop, text_in, whole_setting};
use prep_commandes_common::{
    self as common, EmptyList, MACHINE_CPU, PINNED_RELEASE, Scratch, list_setting,
};
use serde_json::{Map, Value, json};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Instant;

/// The leaves, by name without `leaf-`: A, B (empty and with the fifty types), C, the
/// host-side executables, the witness, and D.
const LEAVES: [&str; 17] = [
    "a-empty",
    "a-types",
    "b-empty",
    "b-types",
    "c",
    "h-a",
    "h-b",
    "h-c",
    "witness",
    "d-nix",
    "d-mio",
    "d-tokio",
    "d-serde-json",
    "d-rmcp",
    "d-hyper",
    "d-clap",
    "d-schemars",
];

/// The folders a copy takes, relative to the root: the leaves, and the echo server the
/// host-side leaves use; their relative places are kept.
const LEAVES_FOLDER: &str = "bench/prep-commandes-compilation/leaves";
const ECHO_FOLDER: &str = "bench/prep-commandes-common/echo";

/// The CPU level of a `dev` build of the engine: its floor, as `.cargo/config.toml` of the
/// repository gives it (a copy outside the repository does not read that file).
const DEV_CPU: &str = "apple-m1";

/// The `dev` profile of the engine (root Cargo.toml), given again by `--config`, as the
/// release profile is.
const PINNED_DEV: [&str; 5] = [
    "profile.dev.opt-level=1",
    "profile.dev.debug=\"line-tables-only\"",
    "profile.dev.incremental=true",
    "profile.dev.package.\"*\".opt-level=3",
    "profile.dev.package.\"*\".debug=false",
];

/// The symbols are removed as the release profile of the repository does.
const RELEASE_STRIP: &str = "profile.release.strip=\"symbols\"";

/// The release profile a build gives by `--config`: the engine's, and its stripping.
fn release_profile() -> Vec<&'static str> {
    PINNED_RELEASE
        .iter()
        .copied()
        .chain([RELEASE_STRIP])
        .collect()
}

/// The source of a leaf, in its folder: a library's or an executable's.
const LEAF_SOURCES: [&str; 2] = ["src/lib.rs", "src/main.rs"];

/// The edited line of a leaf, and what it becomes.
const EDITED_LINE: &str = "REVISION: u32 = 0;";

/// The demand's rule (a): `schemars` justifies the gap by the build too if it adds this much
/// to a cold build, or this share to the incremental build, of the crate of fifty types.
const SCHEMARS_COLD_S: f64 = 1.0;
const SCHEMARS_INCREMENTAL_SHARE: f64 = 0.10;

struct Params {
    leaves: Vec<String>,
    trials: u64,
    release_leaves: Vec<String>,
    temporary: PathBuf,
    recorded: Map<String, Value>,
}

#[derive(Default)]
struct PrepCommandesCompilation {
    params: Option<Params>,
    toolchain: Value,
    versions: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepCommandesCompilation::default())
}

fn read_params(root: &Path) -> Result<Params, Stop> {
    let leaves = list_setting(
        "T3DD_PREP_COMPILATION_LEAVES",
        &LEAVES.join(","),
        &LEAVES,
        EmptyList::Refused,
    )?;
    let release_leaves = list_setting(
        "T3DD_PREP_COMPILATION_RELEASE_LEAVES",
        "h-a,h-b,h-c,witness",
        &LEAVES,
        EmptyList::Allowed,
    )?;
    Ok(Params {
        leaves,
        trials: whole_setting("T3DD_PREP_COMPILATION_TRIALS", 5, 1)?,
        release_leaves,
        temporary: common::temporary_folder(root)?,
        recorded: common::build_environment()?,
    })
}

impl PrepCommandesCompilation {
    fn params(&self) -> Result<&Params, Stop> {
        self.params
            .as_ref()
            .ok_or_else(|| Stop::Failed("the settings were not read".into()))
    }
}

/// The folder of the source of a leaf, in a copy.
fn leaf_folder(copy: &Path, leaf: &str) -> PathBuf {
    copy.join(LEAVES_FOLDER).join(format!("leaf-{leaf}"))
}

/// The arguments of a build of `leaf` in a copy whose manifest is `manifest`.
fn build_args(manifest: &Path, target: &Path, leaf: &str, release: bool) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "build".into(),
        "--offline".into(),
        "--locked".into(),
        "--manifest-path".into(),
        manifest.display().to_string(),
        "--package".into(),
        format!("leaf-{leaf}"),
        "--target-dir".into(),
        target.display().to_string(),
        "--config".into(),
        format!(
            "target.aarch64-apple-darwin.rustflags=[\"-C\",\"target-cpu={}\"]",
            if release { MACHINE_CPU } else { DEV_CPU }
        ),
    ];
    let profile: Vec<&str> = if release {
        args.push("--release".into());
        release_profile()
    } else {
        PINNED_DEV.to_vec()
    };
    for setting in profile {
        args.extend(["--config".into(), setting.into()]);
    }
    args
}

/// One build: its wall time, and the packages Cargo says it compiled.
struct Built {
    seconds: f64,
    compiled: u64,
}

fn build(folder: &Path, args: &[String], log: &Path) -> Result<Built, Stop> {
    let start = Instant::now();
    let output = Command::new("cargo")
        .args(args)
        .current_dir(folder)
        .env("CARGO_TERM_COLOR", "never")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Stop::Failed(format!("cargo: {e}")))?;
    let seconds = start.elapsed().as_secs_f64();
    let errors = String::from_utf8_lossy(&output.stderr);
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .and_then(|mut file| write!(file, "$ cargo {}\n{errors}", args.join(" ")))
        .map_err(|e| Stop::Failed(format!("{}: {e}", log.display())))?;
    if !output.status.success() {
        return Err(Stop::Failed(format!(
            "a build failed; its log: {}",
            log.display()
        )));
    }
    let compiled = errors
        .lines()
        .filter(|l| l.trim_start().starts_with("Compiling "))
        .count() as u64;
    Ok(Built { seconds, compiled })
}

/// Copies the files of `from` that a build reads (manifests, lock files, sources) into `to`.
fn copy_tree(from: &Path, to: &Path) -> Result<(), Stop> {
    let fail = |e: std::io::Error, p: &Path| Stop::Failed(format!("{}: {e}", p.display()));
    std::fs::create_dir_all(to).map_err(|e| fail(e, to))?;
    for entry in std::fs::read_dir(from).map_err(|e| fail(e, from))? {
        let entry = entry.map_err(|e| fail(e, from))?;
        let name = entry.file_name();
        let path = entry.path();
        if path.is_dir() {
            if name != "target" {
                copy_tree(&path, &to.join(&name))?;
            }
        } else {
            std::fs::copy(&path, to.join(&name)).map_err(|e| fail(e, &path))?;
        }
    }
    Ok(())
}

/// What one trial of one leaf measured.
struct Trial {
    cold: Built,
    incremental: Built,
    no_change: Built,
    release: Option<(Built, u64)>,
}

/// One trial of one leaf, in a copy of its own.
fn trial(
    context: &Context,
    scratch: &Path,
    leaf: &str,
    number: u64,
    release: bool,
) -> Result<Trial, Stop> {
    let copy = scratch.join(format!("t{number}-{leaf}"));
    copy_tree(&context.root.join(LEAVES_FOLDER), &copy.join(LEAVES_FOLDER))?;
    copy_tree(&context.root.join(ECHO_FOLDER), &copy.join(ECHO_FOLDER))?;
    let manifest = copy.join(LEAVES_FOLDER).join("Cargo.toml");
    let log = context.raw.join(format!("build-{leaf}-t{number}.log"));
    let dev_target = copy.join("target-dev");
    let args = build_args(&manifest, &dev_target, leaf, false);
    let cold = build(&copy, &args, &log)?;
    let source = LEAF_SOURCES
        .iter()
        .map(|s| leaf_folder(&copy, leaf).join(s))
        .find(|p| p.exists())
        .ok_or_else(|| Stop::Failed(format!("leaf-{leaf}: no source")))?;
    let text = std::fs::read_to_string(&source)
        .map_err(|e| Stop::Failed(format!("{}: {e}", source.display())))?;
    if !text.contains(EDITED_LINE) {
        return Err(Stop::Failed(format!(
            "leaf-{leaf}: no line `{EDITED_LINE}` to edit"
        )));
    }
    let edited = text.replacen(EDITED_LINE, &format!("REVISION: u32 = {};", number + 1), 1);
    std::fs::write(&source, edited)
        .map_err(|e| Stop::Failed(format!("{}: {e}", source.display())))?;
    let incremental = build(&copy, &args, &log)?;
    let no_change = build(&copy, &args, &log)?;
    if incremental.compiled == 0 || no_change.compiled != 0 {
        return Err(Stop::Failed(format!(
            "leaf-{leaf}: the edit compiled {} packages, the build with no change {}; its log: {}",
            incremental.compiled,
            no_change.compiled,
            log.display()
        )));
    }
    let release = if release {
        let target = copy.join("target-release");
        let built = build(&copy, &build_args(&manifest, &target, leaf, true), &log)?;
        let program = target.join("release").join(format!("leaf-{leaf}"));
        let size = std::fs::metadata(&program)
            .map_err(|e| Stop::Failed(format!("{}: {e}", program.display())))?
            .len();
        Some((built, size))
    } else {
        None
    };
    std::fs::remove_dir_all(&copy).map_err(|e| Stop::Failed(format!("{}: {e}", copy.display())))?;
    Ok(Trial {
        cold,
        incremental,
        no_change,
        release,
    })
}

/// The statistics of some seconds.
fn stats(values: &[f64]) -> Value {
    let mut sorted = values.to_vec();
    common::summary(&mut sorted)
}

impl Bench for PrepCommandesCompilation {
    fn name(&self) -> &'static str {
        "prep-commandes-compilation"
    }

    fn default_output(&self) -> &'static str {
        "bench/resultats/P1/prep-commandes-compilation.json"
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/prep-commandes-compilation/Cargo.toml --target-dir target/bench/prep-commandes-compilation --"
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        &[]
    }

    fn settings(&mut self, root: &Path, _trial: bool) -> Result<Value, Stop> {
        let p = read_params(root)?;
        let written = json!({
            "leaves": p.leaves,
            "trials": p.trials,
            "release_leaves": p.release_leaves,
            "dev_cpu": DEV_CPU,
            "release_cpu": MACHINE_CPU,
            "dev_profile": PINNED_DEV,
            "release_profile": release_profile(),
            "temporary_folder": p.temporary.display().to_string(),
            "build_environment": p.recorded,
        });
        self.params = Some(p);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let manifest = format!("{LEAVES_FOLDER}/Cargo.toml");
        // Every package downloaded and unpacked now: the builds run offline.
        text_in(
            &context.root,
            "cargo",
            &["fetch", "--locked", "--manifest-path", &manifest],
        )
        .map_err(Stop::Failed)?;
        self.toolchain = common::toolchain(&context.root)?;
        self.versions = common::resolved_versions(
            &context.root,
            &manifest,
            "",
            &[
                "serde",
                "serde_json",
                "schemars",
                "tokio",
                "rmcp",
                "hyper",
                "hyper-util",
                "clap",
                "mio",
                "nix",
            ],
        )?;
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        let scratch = Scratch::create(&p.temporary, "compilation")?;
        let mut measured: Vec<(String, Vec<Trial>)> =
            p.leaves.iter().map(|l| (l.clone(), Vec::new())).collect();
        let mut log = Vec::new();
        for number in 0..p.trials {
            let started = Instant::now();
            for leaf in common::rotated(&p.leaves, number as usize) {
                eprintln!("trial {} of {}: leaf-{leaf}", number + 1, p.trials);
                let release = p.release_leaves.contains(&leaf);
                let one = trial(context, scratch.path(), &leaf, number, release)?;
                if let Some((_, list)) = measured.iter_mut().find(|(l, _)| *l == leaf) {
                    list.push(one);
                }
            }
            log.push(json!({
                "trial": number,
                "seconds": started.elapsed().as_secs_f64(),
                "conditions_after": context.machine.conditions(),
            }));
        }
        drop(scratch);
        let leaves: Vec<Value> = measured
            .iter()
            .map(|(leaf, trials)| leaf_json(leaf, trials))
            .collect();
        Ok(json!({
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "noise_rule": common::NOISE_RULE,
            "trials": log,
            "rules": {
                "a_schemars": schemars_rule(&leaves),
                "c_host_forms": host_forms(&leaves),
            },
            "leaves": leaves,
        }))
    }
}

/// A leaf's trials: each build's seconds and packages, and their statistics; the executable's
/// size and its gap to the witness's.
fn leaf_json(leaf: &str, trials: &[Trial]) -> Value {
    let seconds = |pick: &dyn Fn(&Trial) -> f64| -> Vec<f64> { trials.iter().map(pick).collect() };
    let cold = seconds(&|t| t.cold.seconds);
    let incremental = seconds(&|t| t.incremental.seconds);
    let no_change = seconds(&|t| t.no_change.seconds);
    let release: Vec<f64> = trials
        .iter()
        .filter_map(|t| t.release.as_ref().map(|r| r.0.seconds))
        .collect();
    let sizes: Vec<u64> = trials
        .iter()
        .filter_map(|t| t.release.as_ref().map(|r| r.1))
        .collect();
    json!({
        "leaf": leaf,
        "dev": {
            "cold_seconds": cold,
            "incremental_seconds": incremental,
            "no_change_seconds": no_change,
            "cold": stats(&cold),
            "incremental": stats(&incremental),
            "no_change": stats(&no_change),
            "packages_compiled_cold": trials.iter().map(|t| t.cold.compiled).collect::<Vec<_>>(),
            "packages_compiled_incremental": trials.iter().map(|t| t.incremental.compiled).collect::<Vec<_>>(),
        },
        "release": if release.is_empty() { Value::Null } else { json!({
            "cold_seconds": release,
            "cold": stats(&release),
            "packages_compiled_cold": trials.iter().filter_map(|t| t.release.as_ref().map(|r| r.0.compiled)).collect::<Vec<_>>(),
            "executable_bytes": sizes,
        })},
    })
}

fn find<'a>(leaves: &'a [Value], leaf: &str) -> Option<&'a Value> {
    leaves.iter().find(|l| l["leaf"] == leaf)
}

/// (a) B − A, at the crate of fifty types: past 1.0 s cold or 10 % incremental, the gap of the
/// stack (no `schemars` in the core) is justified by the build too. The empty leaves published.
fn schemars_rule(leaves: &[Value]) -> Value {
    let median =
        |leaf: &str, build: &str| find(leaves, leaf).and_then(|l| l["dev"][build]["p50"].as_f64());
    let pair = |a: &str, b: &str| {
        let cold = median(b, "cold").zip(median(a, "cold")).map(|(b, a)| b - a);
        let incremental = median(b, "incremental")
            .zip(median(a, "incremental"))
            .map(|(b, a)| (b - a) / a);
        let noise = |build: &str| match (find(leaves, a), find(leaves, b)) {
            (Some(x), Some(y)) => common::noise_verdict(&x["dev"][build], &y["dev"][build]),
            _ => "not measured",
        };
        json!({
            "a": format!("leaf-{a}"),
            "b": format!("leaf-{b}"),
            "cold_b_minus_a_seconds": cold,
            "cold_verdict": noise("cold"),
            "incremental_b_over_a_share": incremental,
            "incremental_verdict": noise("incremental"),
        })
    };
    let types = pair("a-types", "b-types");
    let cold = types["cold_b_minus_a_seconds"].as_f64();
    let incremental = types["incremental_b_over_a_share"].as_f64();
    let justified = match (cold, incremental) {
        (None, None) => Value::Null,
        _ => json!(
            cold.is_some_and(|c| c >= SCHEMARS_COLD_S)
                || incremental.is_some_and(|i| i >= SCHEMARS_INCREMENTAL_SHARE)
        ),
    };
    json!({
        "rule": "if B − A ≥ 1.0 s cold or ≥ 10 % on the incremental build of the crate of fifty types, the gap of the stack (no schemars in the core) is justified by the build too; otherwise by the unity of the reflection alone (medians of the trials; the empty leaves published)",
        "fifty_types": types,
        "empty": pair("a-empty", "b-empty"),
        "justified_by_the_build_too": justified,
    })
}

/// (c) The host-side forms: executable size, its gap to the witness, release and dev cold
/// builds, side by side; the lightest first by size, then by cold build, as the common rule
/// reads them.
fn host_forms(leaves: &[Value]) -> Value {
    let witness =
        find(leaves, "witness").and_then(|w| w["release"]["executable_bytes"][0].as_u64());
    let mut forms: Vec<Value> = [("A", "h-a"), ("B", "h-b"), ("C", "h-c")]
        .iter()
        .filter_map(|(form, leaf)| {
            let l = find(leaves, leaf)?;
            let size = l["release"]["executable_bytes"][0].as_u64();
            Some(json!({
                "form": form,
                "leaf": format!("leaf-{leaf}"),
                "executable_bytes": size,
                "over_witness_bytes": size.zip(witness).map(|(s, w)| s as i64 - w as i64),
                "release_cold_seconds_p50": l["release"]["cold"]["p50"],
                "dev_cold_seconds_p50": l["dev"]["cold"]["p50"],
                "dev_incremental_seconds_p50": l["dev"]["incremental"]["p50"],
            }))
        })
        .collect();
    forms.sort_by(|a, b| {
        let key = |v: &Value| {
            (
                v["executable_bytes"].as_u64().unwrap_or(u64::MAX),
                v["release_cold_seconds_p50"].as_f64().unwrap_or(f64::MAX),
            )
        };
        let (ka, kb) = (key(a), key(b));
        ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
    });
    json!({
        "rule": "published; the common rule reads them to part two forms that both hold the latency budgets: the lighter in executable size, then in cold build",
        "witness_executable_bytes": witness,
        "lightest_first": forms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_leaves_are_the_members_of_the_workspace() {
        let manifest = include_str!("../leaves/Cargo.toml");
        for leaf in LEAVES {
            assert!(manifest.contains(&format!("\"leaf-{leaf}\"")), "{leaf}");
        }
        assert_eq!(manifest.matches("\"leaf-").count(), LEAVES.len());
    }

    #[test]
    fn every_leaf_has_the_line_to_edit() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("leaves");
        for leaf in LEAVES {
            let folder = root.join(format!("leaf-{leaf}"));
            let text = LEAF_SOURCES
                .iter()
                .filter_map(|f| std::fs::read_to_string(folder.join(f)).ok())
                .next()
                .unwrap_or_default();
            assert_eq!(text.matches(EDITED_LINE).count(), 1, "{leaf}");
        }
    }

    /// The profiles given by `--config` are those of the root manifest, and the dev level is
    /// the floor of `.cargo/config.toml`.
    #[test]
    fn the_profiles_and_the_dev_level_are_the_engine_s() {
        let manifest = include_str!("../../../Cargo.toml");
        let table = |name: &str| -> Vec<(String, String)> {
            manifest
                .split(&format!("[{name}]\n"))
                .nth(1)
                .and_then(|rest| rest.split("\n[").next())
                .unwrap_or("")
                .lines()
                .map(|l| l.split('#').next().unwrap_or("").trim())
                .filter_map(|l| l.split_once(" = "))
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect()
        };
        for (name, prefix) in [
            ("profile.dev", "profile.dev."),
            ("profile.dev.package.\"*\"", "profile.dev.package.\"*\"."),
        ] {
            let written = table(name);
            assert!(!written.is_empty(), "{name}");
            for (key, value) in written {
                let pinned = PINNED_DEV
                    .iter()
                    .find_map(|s| s.strip_prefix(&format!("{prefix}{key}=")));
                assert_eq!(pinned, Some(value.as_str()), "{name}.{key}");
            }
        }
        let config = include_str!("../../../.cargo/config.toml");
        assert!(config.contains(&format!("rustflags = [\"-C\", \"target-cpu={DEV_CPU}\"]")));
        let leaves = include_str!("../leaves/Cargo.toml");
        assert!(leaves.contains("[profile.dev.package.\"*\"]\nopt-level = 3\ndebug = false"));
    }

    #[test]
    fn a_build_names_its_leaf_level_and_profile() {
        let args = build_args(Path::new("/c/Cargo.toml"), Path::new("/c/t"), "h-a", true);
        let line = args.join(" ");
        assert!(line.contains("--package leaf-h-a"));
        assert!(line.contains("target-cpu=apple-m2"));
        assert!(line.contains("--release"));
        assert!(line.contains(RELEASE_STRIP));
        let dev = build_args(
            Path::new("/c/Cargo.toml"),
            Path::new("/c/t"),
            "a-types",
            false,
        )
        .join(" ");
        assert!(dev.contains("target-cpu=apple-m1") && !dev.contains("--release"));
        assert!(dev.contains("--offline --locked"));
    }

    #[test]
    fn the_schemars_rule_reads_the_fifty_types() {
        let leaf = |name: &str, cold: f64, incremental: f64| {
            json!({ "leaf": name, "dev": {
                "cold": { "p50": cold, "iqr": 0.1 },
                "incremental": { "p50": incremental, "iqr": 0.01 } } })
        };
        let rule = |b_cold: f64, b_incr: f64| {
            schemars_rule(&[leaf("a-types", 10.0, 1.0), leaf("b-types", b_cold, b_incr)])
                ["justified_by_the_build_too"]
                .clone()
        };
        assert_eq!(rule(10.9, 1.05), json!(false));
        assert_eq!(rule(11.0, 1.0), json!(true));
        assert_eq!(rule(10.0, 1.1), json!(true));
        assert_eq!(
            schemars_rule(&[])["justified_by_the_build_too"],
            Value::Null
        );
    }

    #[test]
    fn the_forms_are_ranked_by_size_then_build() {
        let leaf = |name: &str, size: u64, cold: f64| {
            json!({ "leaf": name, "release": { "executable_bytes": [size], "cold": { "p50": cold } },
                    "dev": {} })
        };
        let ranked = host_forms(&[
            leaf("witness", 100, 1.0),
            leaf("h-a", 300, 5.0),
            leaf("h-b", 200, 9.0),
            leaf("h-c", 200, 8.0),
        ]);
        let order: Vec<&str> = ranked["lightest_first"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| f["form"].as_str())
            .collect();
        assert_eq!(order, vec!["C", "B", "A"]);
        assert_eq!(ranked["lightest_first"][2]["over_witness_bytes"], 200);
    }
}
