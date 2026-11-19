//! The CPU level of the machine a bench runs on, read on it, never assumed (DEC-148): what the
//! compiler calls `native` there, and the target features it turns on at a level. A bench builds
//! its measured program at the level read, checks the build against the features of that level,
//! and writes the level in its result. One reading, for every bench that needs it.

use crate::text_in;
use std::path::Path;

/// The CPU level of this machine, as the compiler of `folder` names it: what `native` stands
/// for in `rustc --print target-cpus`, run in `folder` so that the toolchain is the bench's.
/// An error when the compiler cannot run or says no level for `native`.
pub fn machine_cpu(folder: &Path) -> Result<String, String> {
    let listed = text_in(folder, "rustc", &["--print", "target-cpus"])?;
    native_level(&listed).map(str::to_owned).ok_or_else(|| {
        "rustc --print target-cpus: no level for `native` (expected \"(currently <level>)\")"
            .to_owned()
    })
}

/// The target features the compiler of `folder` turns on at `level`, sorted: the
/// `target_feature` lines of `rustc --print cfg -C target-cpu=<level>`.
pub fn cpu_features(folder: &Path, level: &str) -> Result<Vec<String>, String> {
    let flag = format!("target-cpu={level}");
    let printed = text_in(folder, "rustc", &["--print", "cfg", "-C", &flag])?;
    Ok(features_in(&printed))
}

/// The level after `(currently ` on the line of `native`, in the list of `--print target-cpus`.
fn native_level(listed: &str) -> Option<&str> {
    let line = listed
        .lines()
        .find(|l| l.split_whitespace().next() == Some("native"))?;
    let level = line.split_once("(currently ")?.1.split_once(')')?.0.trim();
    (!level.is_empty()).then_some(level)
}

/// The names of the `target_feature="…"` lines of `--print cfg`, sorted.
fn features_in(printed: &str) -> Vec<String> {
    let mut features: Vec<String> = printed
        .lines()
        .filter_map(|l| l.trim().strip_prefix("target_feature=\""))
        .filter_map(|rest| rest.strip_suffix('"'))
        .map(str::to_owned)
        .collect();
    features.sort();
    features
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_native_level_is_read_from_its_line() {
        let listed = "Available CPUs for this target:\n    \
                      native          - Select the CPU of the current host (currently apple-m2).\n    \
                      a64fx\n    apple-m1\n";
        assert_eq!(native_level(listed), Some("apple-m2"));
        let x86 = "    native - Select the CPU of the current host (currently znver4).\n";
        assert_eq!(native_level(x86), Some("znver4"));
        assert_eq!(native_level("    apple-m1\n    native\n"), None);
        assert_eq!(native_level("    native (currently )\n"), None);
        assert_eq!(native_level("    nativex (currently apple-m2)\n"), None);
    }

    #[test]
    fn the_features_of_a_level_are_read_sorted() {
        let printed = "debug_assertions\ntarget_arch=\"aarch64\"\ntarget_feature=\"neon\"\n\
                       target_feature=\"bf16\"\ntarget_feature=\"i8mm\"\ntarget_os=\"macos\"\n";
        assert_eq!(features_in(printed), ["bf16", "i8mm", "neon"]);
        assert!(features_in("target_os=\"macos\"\n").is_empty());
    }

    /// The compiler of this machine names a level for `native`, and `neon` is on at it on
    /// aarch64: read on the machine, nothing written for one.
    #[test]
    fn the_level_of_this_machine_is_read() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let level = machine_cpu(here);
        assert!(level.as_ref().is_ok_and(|l| !l.is_empty()), "{level:?}");
        let features = cpu_features(here, &level.unwrap_or_default());
        assert!(features.is_ok(), "{features:?}");
        if cfg!(target_arch = "aarch64") {
            assert!(features.unwrap_or_default().iter().any(|f| f == "neon"));
        }
    }
}
