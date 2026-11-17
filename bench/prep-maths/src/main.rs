//! The command of the preparatory bench `prep-maths`: the maths libraries that may sit under
//! `t3dd_math`, compared loop by loop on the reference machine (README.md of the bench).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --manifest-path bench/prep-maths/Cargo.toml --target-dir target/bench/prep-maths -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, wait, conditions, result file) is `bench-runner`'s. This
//! command does what is the bench's own:
//!
//! - it finds the maths library of Trillion3D, read only: the repository named by
//!   `T3DD_TRILLION3D_MOTOR`, or else `Trillion3D-Motor` beside the main working tree of this
//!   repository; it links `kernels/trillion3d-math` (ignored by git) to its package, records the
//!   commit, refuses a measure when the package has changes, and checks that the package is
//!   unchanged after the build and after the run, ignored files included;
//! - it builds the timed loops (`kernels/`) once per variant, each in a build folder of its own,
//!   the CPU level given by `--config` as `.cargo/config.toml` says (never by `RUSTFLAGS`);
//! - it runs each build, then compares the medians the demand's questions ask about.
//!
//! Settings, besides those of `bench-runner` and of the loops (`kernels/src/main.rs`):
//! `T3DD_TRILLION3D_MOTOR` (see above) and `T3DD_PREP_MATHS_VARIANTS`, the builds to run, by
//! name, separated by commas [default: all three].

use bench_runner::{Bench, Context, text_in};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// One build of the loops.
struct Variant {
    name: &'static str,
    cpu: &'static str,
    features: &'static str,
    /// Which cases this build times: `all`, `glam` or `f32` (the others are computed for their
    /// exactness only).
    timed: &'static str,
}

const VARIANTS: [Variant; 3] = [
    // Every case, at the level of the reference machine.
    Variant {
        name: "apple-m2",
        cpu: "apple-m2",
        features: "",
        timed: "all",
    },
    // glam without its SIMD paths (Q-M5).
    Variant {
        name: "apple-m2-glam-scalar",
        cpu: "apple-m2",
        features: "glam-scalar",
        timed: "glam",
    },
    // The floor of the engine, single precision only (Q-M6).
    Variant {
        name: "apple-m1",
        cpu: "apple-m1",
        features: "",
        timed: "f32",
    },
];

/// The repository of Trillion3D beside the main working tree of this one.
const SIBLING: &str = "Trillion3D-Motor";
/// The maths package in that repository.
const PACKAGE: &str = "packages/math/rust";

#[derive(Default)]
struct PrepMaths {
    motor: PathBuf,
    located_by: &'static str,
    commit: String,
    package_clean: bool,
    package_state: String,
    variants: Vec<&'static Variant>,
    versions: Value,
    toolchain: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepMaths::default())
}

fn kernels(root: &Path) -> PathBuf {
    root.join("bench/prep-maths/kernels")
}

fn build_dir(root: &Path, variant: &Variant) -> PathBuf {
    root.join("target/bench/prep-maths-kernels")
        .join(variant.name)
}

impl PrepMaths {
    /// The package's state, ignored files included: what a build could leave behind.
    fn state(&self) -> Result<String, String> {
        let head = text_in(&self.motor, "git", &["rev-parse", "HEAD"])?;
        let files = text_in(
            &self.motor,
            "git",
            &[
                "status",
                "--porcelain",
                "--ignored",
                "--untracked-files=all",
                "--",
                PACKAGE,
            ],
        )?;
        Ok(format!("{head}\n{files}"))
    }

    fn unchanged(&self, when: &str) -> Result<(), String> {
        if self.state()? != self.package_state {
            return Err(format!(
                "the maths package of Trillion3D changed {when}; it is read only"
            ));
        }
        Ok(())
    }

    fn locate(&mut self, root: &Path) -> Result<(), String> {
        (self.motor, self.located_by) = match std::env::var("T3DD_TRILLION3D_MOTOR") {
            Ok(path) => (PathBuf::from(path), "T3DD_TRILLION3D_MOTOR"),
            Err(_) => {
                let common = text_in(
                    root,
                    "git",
                    &["rev-parse", "--path-format=absolute", "--git-common-dir"],
                )?;
                let main_tree = Path::new(&common).parent().unwrap_or(root).to_path_buf();
                let beside = main_tree.parent().unwrap_or(&main_tree).join(SIBLING);
                (beside, "beside the main working tree")
            }
        };
        let manifest = std::fs::read_to_string(self.motor.join(PACKAGE).join("Cargo.toml"))
            .map_err(|e| {
                format!(
                    "cannot read the maths package of Trillion3D ({e}); set T3DD_TRILLION3D_MOTOR"
                )
            })?;
        if !manifest.contains("name = \"trillion3d-math\"") {
            return Err("the package found is not trillion3d-math".into());
        }
        Ok(())
    }

    /// `kernels/trillion3d-math`, a link to the package: made anew at each run.
    fn link(&self, root: &Path) -> Result<(), String> {
        let link = kernels(root).join("trillion3d-math");
        match std::fs::symlink_metadata(&link) {
            Ok(meta) if meta.file_type().is_symlink() => {
                std::fs::remove_file(&link).map_err(|e| format!("{}: {e}", link.display()))?;
            }
            Ok(_) => return Err(format!("{} exists and is not a link", link.display())),
            Err(_) => {}
        }
        std::os::unix::fs::symlink(self.motor.join(PACKAGE), &link)
            .map_err(|e| format!("{}: {e}", link.display()))
    }
}

/// The arguments of the build of `variant`, from the folder of the loops.
fn build_args(root: &Path, variant: &Variant) -> Vec<String> {
    let mut args = vec![
        "build".to_owned(),
        "--release".to_owned(),
        "--locked".to_owned(),
        "--target-dir".to_owned(),
        build_dir(root, variant).display().to_string(),
        "--config".to_owned(),
        format!(
            "target.aarch64-apple-darwin.rustflags=[\"-C\",\"target-cpu={}\"]",
            variant.cpu
        ),
    ];
    if !variant.features.is_empty() {
        args.extend(["--features".to_owned(), variant.features.to_owned()]);
    }
    args
}

impl Bench for PrepMaths {
    fn name(&self) -> &'static str {
        "prep-maths"
    }

    fn default_output(&self) -> &'static str {
        "bench/resultats/P1/prep-maths.json"
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/prep-maths/Cargo.toml --target-dir target/bench/prep-maths --"
    }

    fn build(&mut self, context: &Context) -> Result<(), String> {
        let root = &context.root;
        self.locate(root)?;
        // One reading gives the commit (its first line), the changes and the state kept.
        self.package_state = self.state()?;
        let mut lines = self.package_state.lines();
        self.commit = lines.next().unwrap_or_default().to_owned();
        let changes: Vec<&str> = lines.filter(|line| !line.starts_with("!!")).collect();
        self.package_clean = changes.is_empty();
        if !self.package_clean && !context.trial {
            return Err(format!(
                "the maths package of Trillion3D has changes; a measure reads a commit:\n{}",
                changes.join("\n")
            ));
        }
        self.link(root)?;

        let chosen = std::env::var("T3DD_PREP_MATHS_VARIANTS").unwrap_or_default();
        self.variants = VARIANTS
            .iter()
            .filter(|v| chosen.is_empty() || chosen.split(',').any(|c| c.trim() == v.name))
            .collect();
        if self.variants.is_empty() {
            return Err(format!(
                "T3DD_PREP_MATHS_VARIANTS names no build: '{chosen}'"
            ));
        }

        let dir = kernels(root);
        let metadata = text_in(
            &dir,
            "cargo",
            &["metadata", "--format-version", "1", "--locked"],
        )?;
        let metadata: Value = serde_json::from_str(&metadata).map_err(|e| e.to_string())?;
        let wanted = [
            "glam",
            "wide",
            "ultraviolet",
            "trillion3d-math",
            "libm",
            "serde_json",
        ];
        let mut versions: Vec<Value> = metadata["packages"]
            .as_array()
            .map(|all| {
                all.iter()
                    .filter(|p| p["name"].as_str().is_some_and(|n| wanted.contains(&n)))
                    .map(|p| json!({ "name": p["name"], "version": p["version"], "license": p["license"] }))
                    .collect()
            })
            .unwrap_or_default();
        versions.sort_by_key(|v| v.to_string());
        self.versions = json!(versions);
        self.toolchain = json!({
            "rustc": text_in(&dir, "rustc", &["-vV"])?,
            "cargo": text_in(&dir, "cargo", &["-V"])?,
        });

        for &variant in &self.variants {
            eprintln!("prep-maths: building {}", variant.name);
            let output = Command::new("cargo")
                .args(build_args(root, variant))
                .current_dir(&dir)
                .output()
                .map_err(|e| format!("cargo: {e}"))?;
            let log = context.raw.join(format!("build-{}.log", variant.name));
            let mut text = output.stdout;
            text.extend(output.stderr);
            std::fs::write(&log, &text).map_err(|e| format!("{}: {e}", log.display()))?;
            if !output.status.success() {
                return Err(format!(
                    "the build of {} failed; its log: {}",
                    variant.name,
                    log.display()
                ));
            }
        }
        self.unchanged("during the build")
    }

    fn run(&mut self, context: &Context) -> Result<Value, String> {
        let root = &context.root;
        let mut outputs = Vec::new();
        for &variant in &self.variants {
            let program = build_dir(root, variant).join("release/prep-maths-kernels");
            let output = context.raw.join(format!("{}.json", variant.name));
            let mut command = Command::new(&program);
            command
                .args([
                    "--variant",
                    variant.name,
                    "--timed",
                    variant.timed,
                    "--output",
                ])
                .arg(&output);
            if context.trial {
                command.arg("--trial");
            }
            let status = command
                .status()
                .map_err(|e| format!("{}: {e}", program.display()))?;
            if !status.success() {
                return Err(format!(
                    "the loops of {} failed ({status}); their output: {}",
                    variant.name,
                    output.display()
                ));
            }
            outputs.push((variant, output));
        }
        self.unchanged("during the run")?;

        // The outputs are read once every variant has run: nothing but the loops runs between
        // two of them.
        let mut runs = Vec::new();
        for (variant, output) in outputs {
            let read = std::fs::read_to_string(&output)
                .map_err(|e| format!("{}: {e}", output.display()))?;
            let result: Value = serde_json::from_str(&read).map_err(|e| e.to_string())?;
            runs.push((variant, result));
        }
        // The coverage table is the same in every variant: kept once, from the first.
        let mut coverage = Value::Null;
        for (_, result) in &mut runs {
            let removed = result
                .as_object_mut()
                .and_then(|fields| fields.remove("coverage"));
            if coverage.is_null()
                && let Some(table) = removed
            {
                coverage = table;
            }
        }
        let comparisons = compare(&runs);
        let variants: Vec<Value> = runs
            .into_iter()
            .map(|(v, result)| {
                json!({
                    "name": v.name,
                    "cpu": v.cpu,
                    "features": v.features,
                    "timed": v.timed,
                    "build": format!("(in bench/prep-maths/kernels) cargo {}", build_args(Path::new("<root>"), v).join(" ")),
                    "result": result,
                })
            })
            .collect();
        Ok(json!({
            "trillion3d": {
                "repository": SIBLING,
                "package": PACKAGE,
                "located_by": self.located_by,
                "commit": self.commit,
                "package_clean": self.package_clean,
                "package_unchanged_after_build_and_run": true,
            },
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "noise_rule": "a gap between two medians is read only past twice the larger interquartile range of the two; otherwise: in the noise",
            "coverage": coverage,
            "comparisons": comparisons,
            "variants": variants,
        }))
    }
}

/// One timed case of one build.
struct Timed<'a> {
    variant: &'static str,
    case: &'a Value,
}

impl Timed<'_> {
    fn field(&self, key: &str) -> &str {
        self.case[key].as_str().unwrap_or("")
    }

    fn label(&self) -> String {
        format!("{}:{}", self.variant, self.field("id"))
    }
}

/// The comparisons the demand's questions read: medians, ratio, and whether the gap is past the
/// noise. `a` is the first named; `ratio_b_over_a` above 1 means `a` is faster.
fn compare(runs: &[(&Variant, Value)]) -> Vec<Value> {
    let timed: Vec<Timed> = runs
        .iter()
        .flat_map(|(v, r)| {
            r["cases"]
                .as_array()
                .into_iter()
                .flatten()
                .map(move |case| Timed {
                    variant: v.name,
                    case,
                })
        })
        .filter(|t| t.case["timings"].as_array().is_some_and(|a| !a.is_empty()))
        .collect();
    let mut out = Vec::new();
    for a in &timed {
        for b in &timed {
            let same_op = a.field("op") == b.field("op");
            let same_precision = same_op && a.field("precision") == b.field("precision");
            let same_id = a.field("id") == b.field("id");
            let question = match (
                (a.variant, b.variant),
                (a.field("candidate"), b.field("candidate")),
            ) {
                (("apple-m2", "apple-m2"), ("glam", "trillion3d-math")) if same_op => "Q-M1",
                (("apple-m2", "apple-m2"), ("wide", "glam")) if same_precision => "Q-M3",
                (("apple-m2", "apple-m2"), ("ultraviolet", "wide")) if same_precision => "Q-M4",
                (("apple-m2", "apple-m2-glam-scalar"), ("glam", "glam")) if same_id => "Q-M5",
                (("apple-m2", "apple-m1"), _) if same_id => "Q-M6",
                _ => continue,
            };
            out.extend(pairs(question, a, b));
        }
    }
    out
}

/// The statistics of `case` at size `n`.
fn at_size<'a>(case: &'a Value, n: &Value) -> Option<&'a Value> {
    case["timings"]
        .as_array()?
        .iter()
        .find(|x| x["n"] == *n)
        .map(|x| &x["ns_per_element"])
}

fn pairs(question: &str, a: &Timed, b: &Timed) -> Vec<Value> {
    let mut out = Vec::new();
    for at in a.case["timings"].as_array().into_iter().flatten() {
        let Some(sb) = at_size(b.case, &at["n"]) else {
            continue;
        };
        let sa = &at["ns_per_element"];
        let (Some(ma), Some(mb), Some(ia), Some(ib)) = (
            sa["median"].as_f64(),
            sb["median"].as_f64(),
            sa["iqr"].as_f64(),
            sb["iqr"].as_f64(),
        ) else {
            continue;
        };
        let noise = 2.0 * ia.max(ib);
        let verdict = if (ma - mb).abs() <= noise {
            "in the noise"
        } else if ma < mb {
            "a faster"
        } else {
            "b faster"
        };
        out.push(json!({
            "question": question,
            "a": a.label(),
            "b": b.label(),
            "n": at["n"],
            "median_a": ma,
            "median_b": mb,
            "ratio_b_over_a": mb / ma,
            "noise_threshold": noise,
            "verdict": verdict,
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_given_by_config_never_by_rustflags() {
        let args = build_args(Path::new("/r"), &VARIANTS[0]);
        assert!(args.iter().any(|a| a == "--config"));
        assert!(args.iter().any(|a| a.contains("target-cpu=apple-m2")));
        assert!(args.iter().all(|a| !a.contains("RUSTFLAGS")));
    }
}
