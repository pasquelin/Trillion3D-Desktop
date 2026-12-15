//! Part F: the weight of the design's dependencies, in build time and in executable size.
//!
//! The witness (`weight/`) is built in three sets of features: (a) `sysctl` alone, (b) with
//! `gdt-cpus`, (c) with `objc2-foundation` too. Each build runs in a fresh copy of the witness
//! under the root's `target/` (ignored by git, outside the folders the bench checks), so that
//! the repository's Cargo configuration applies as it does to the engine, the working tree is
//! never written, and a cold build has no build folder to reuse. Cold build (profile `dev`,
//! `--timings`), then an incremental build after an edit of `src/main.rs`; the variants take
//! turns from one repetition to the next. Then one release build of each, for its size. The
//! sources of the dependencies were fetched before the measure; the builds run `--offline`.

use crate::fields;
use crate::params::{F_REPEATS_SETTING, Params};
use crate::percentiles::add_percentiles;
use bench_runner::{Context, PINNED_RELEASE, Stop, config_args};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// The witness, relative to the root.
pub const WITNESS: &str = bench_runner::timed_folder!("weight");
/// Where its copies are built, relative to the root.
const BUILDS: &str = bench_runner::timed_build_folder!("weight");
/// The program the witness builds.
const PROGRAM: &str = bench_runner::timed_program_name!("weight");
/// Fixed (structure): the build folder of a copy, in its own folder.
const TARGET: &str = "target";
/// The files of the witness that a copy needs.
const FILES: [&str; 3] = ["Cargo.toml", "Cargo.lock", "src/main.rs"];
/// The three variants of the demand: name, features.
const VARIANTS: [(&str, &str); 3] = [
    ("a-sysctl", ""),
    ("b-sysctl-gdt-cpus", "with-gdt-cpus"),
    (
        "c-sysctl-gdt-cpus-objc2-foundation",
        "with-objc2-foundation",
    ),
];
/// What an incremental build follows: a line added to `src/main.rs`.
const EDIT: &str = "\n// An edit, for the incremental build of part F.\n";

/// A fresh copy of the witness in `to`.
fn copy_witness(root: &Path, to: &Path) -> Result<(), Stop> {
    let _absent = std::fs::remove_dir_all(to);
    std::fs::create_dir_all(to.join("src")).map_err(bench_runner::failed_on(to))?;
    for file in FILES {
        let from = root.join(WITNESS).join(file);
        std::fs::copy(&from, to.join(file)).map_err(bench_runner::failed_on(&from))?;
    }
    Ok(())
}

/// The arguments of one build of the copy in `folder`.
fn build_args(folder: &Path, features: &str, release: bool) -> Vec<String> {
    let mut args = vec![
        "build".to_owned(),
        "--locked".to_owned(),
        "--offline".to_owned(),
        "--target-dir".to_owned(),
        folder.join(TARGET).to_string_lossy().into_owned(),
    ];
    if release {
        args.push("--release".to_owned());
        args.extend(config_args(&PINNED_RELEASE));
    } else {
        args.push("--timings".to_owned());
    }
    if !features.is_empty() {
        args.extend(["--features".to_owned(), features.to_owned()]);
    }
    args
}

/// The folder of a run's copies, removed when dropped: after the builds, and when one fails
/// (its copies and their `target/` would stay otherwise).
struct Copies(PathBuf);

impl Drop for Copies {
    fn drop(&mut self) {
        let _absent = std::fs::remove_dir_all(&self.0);
    }
}

/// One build, timed from the start of Cargo to its end; its output kept in `log`.
fn build(folder: &Path, features: &str, release: bool, log: &Path) -> Result<f64, Stop> {
    let args = build_args(folder, features, release);
    bench_runner::logged_cargo(folder, &args, log, "a build of part F")
}

/// The statistics of `values`, with the keys of the other parts' (the probe's `summary`), and
/// the samples in the order they were taken.
fn statistics(values: &[f64]) -> Value {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mut out = Map::new();
    out.insert(fields::COUNT.into(), json!(sorted.len()));
    out.insert("samples".into(), json!(values));
    out.insert(fields::MEAN.into(), json!(bench_runner::mean(values)));
    out.insert(fields::MIN.into(), json!(sorted.first()));
    add_percentiles(
        &mut out,
        &|p| bench_runner::quantile(&sorted, p),
        json!(sorted.last()),
    );
    Value::Object(out)
}

pub fn run(context: &Context, p: &Params) -> Result<Value, Stop> {
    let stamp = context.raw.file_name().map_or_else(
        || fields::RUN.to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    let copies = Copies(context.root.join(BUILDS).join(stamp));
    let base = &copies.0;
    let repeats = usize::try_from(p.whole(F_REPEATS_SETTING)?).unwrap_or(1);
    let mut cold: Vec<Vec<f64>> = vec![Vec::new(); VARIANTS.len()];
    let mut incremental: Vec<Vec<f64>> = vec![Vec::new(); VARIANTS.len()];
    for repeat in 0..repeats {
        for k in (0..VARIANTS.len()).map(|k| (k + repeat) % VARIANTS.len()) {
            let (name, features) = VARIANTS[k];
            let folder = base.join(format!("{name}-{repeat}"));
            copy_witness(&context.root, &folder)?;
            let log = |what: &str| context.raw.join(format!("f-{name}-{repeat}-{what}.log"));
            cold[k].push(build(&folder, features, false, &log("cold"))?);
            let timings = folder.join(TARGET).join("cargo-timings/cargo-timing.html");
            let kept = context
                .raw
                .join(format!("f-{name}-{repeat}-cold-timings.html"));
            std::fs::copy(&timings, &kept).map_err(bench_runner::failed_on(&timings))?;
            let main = folder.join("src/main.rs");
            let mut source =
                std::fs::read_to_string(&main).map_err(bench_runner::failed_on(&main))?;
            source.push_str(EDIT);
            std::fs::write(&main, source).map_err(bench_runner::failed_on(&main))?;
            incremental[k].push(build(&folder, features, false, &log("incremental"))?);
            std::fs::remove_dir_all(&folder).map_err(bench_runner::failed_on(&folder))?;
        }
    }
    let mut variants = Vec::new();
    for (k, (name, features)) in VARIANTS.iter().enumerate() {
        let folder = base.join(format!("{name}-release"));
        copy_witness(&context.root, &folder)?;
        let log = context.raw.join(format!("f-{name}-release.log"));
        let seconds = build(&folder, features, true, &log)?;
        let program = bench_runner::released_program(&folder.join(TARGET), PROGRAM);
        let bytes = std::fs::metadata(&program)
            .map_err(bench_runner::failed_on(&program))?
            .len();
        std::fs::remove_dir_all(&folder).map_err(bench_runner::failed_on(&folder))?;
        variants.push(json!({
            "variant": name,
            "features": features,
            "dev_build": format!("cargo {}", build_args(Path::new("<copy>"), features, false).join(" ")),
            "cold_build_seconds": statistics(&cold[k]),
            "incremental_build_seconds": statistics(&incremental[k]),
            "release_build_seconds": seconds,
            "release_executable_bytes": bytes,
        }));
    }
    drop(copies);
    Ok(json!({
        "repeats": repeats,
        "copies_built_under": BUILDS,
        "configuration": "the repository's .cargo/config.toml applies (CPU level apple-m1, the floor of every build of the engine); release profile of the engine given by --config",
        "incremental_edit": EDIT,
        "variants": variants,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_of_a_copy_exist() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for file in FILES {
            assert!(root.join(WITNESS).join(file).is_file(), "{file}");
        }
    }

    #[test]
    fn the_variants_name_features_of_the_witness() {
        let manifest = include_str!("../weight/Cargo.toml");
        for (_, features) in VARIANTS {
            if !features.is_empty() {
                assert!(manifest.contains(&format!("\n{features} = ")), "{features}");
            }
        }
        let release = build_args(Path::new("/x"), "with-gdt-cpus", true);
        assert!(release.contains(&"--release".to_owned()));
        assert!(!release.contains(&"--timings".to_owned()));
        assert!(build_args(Path::new("/x"), "", false).contains(&"--timings".to_owned()));
    }
}
