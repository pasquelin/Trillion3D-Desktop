//! The lists of environment variables and of characters that the build-time tool (`xtask`)
//! and every bench share, written once here: the variables that change or situate a build,
//! those that would point git elsewhere, and the punctuation a shell takes as it is. A bench
//! and the tool take them from here; none keeps a copy.
//!
//! The variables of a build are split in groups that do not overlap. The tool records every
//! one of them that is set ([`is_build_variable`]); a bench refuses the ones that change what
//! it builds, records the ones that situate it, and decides for the others.

use serde_json::{Map, Value};

/// Variables of Rust and Cargo that change what a build compiles or how: a bench refuses
/// them rather than build something else than it says; the tool records them. `CARGO_INCREMENTAL`
/// is among them because it changes what a rebuild reuses.
pub const BUILD_CHANGING_VARIABLES: &[&str] = &[
    "RUSTFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "RUSTC",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTC_BOOTSTRAP",
    "CARGO_INCREMENTAL",
];

/// Prefixes of the families of variables of Cargo that change a build: every setting of its
/// `build` table (its compiler, its wrappers, its jobs, its directories), the overrides of a
/// profile, the settings of one target (its linker, its compiler flags), and the features of
/// Cargo that are not stable yet.
pub const BUILD_VARIABLE_PREFIXES: &[&str] = &[
    "CARGO_BUILD_",
    "CARGO_PROFILE_",
    "CARGO_TARGET_",
    "CARGO_UNSTABLE_",
];

/// The variables of Cargo that choose only where a build writes: in a family of
/// [`BUILD_VARIABLE_PREFIXES`], they change nothing it compiles, and a bench gives its own folder by
/// `--target-dir`, which Cargo reads before them. Recorded when set, never refused.
pub const BUILD_PLACING_VARIABLES: &[&str] = &["CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR"];

/// Variables that situate a build without changing what it compiles: the home of Cargo, the
/// tools and the software development kit of the system, the toolchain chosen, and `CI`,
/// with which Cargo turns incremental compilation off by default. Recorded when set.
pub const BUILD_SITUATING_VARIABLES: &[&str] = &[
    "CARGO_HOME",
    "DEVELOPER_DIR",
    "MACOSX_DEPLOYMENT_TARGET",
    "SDKROOT",
    "RUSTUP_TOOLCHAIN",
    "CI",
];

/// Variables that choose the C tools of a build script and their flags.
pub const C_BUILD_VARIABLES: &[&str] = &["AR", "CC", "CFLAGS", "CXX", "CXXFLAGS"];

/// Variables through which a build shares its jobs with another build tool.
pub const JOB_SHARING_VARIABLES: &[&str] = &["MAKEFLAGS", "CARGO_MAKEFLAGS"];

/// The variable of Cargo's own log: it writes more, and compiles nothing else.
pub const BUILD_LOG_VARIABLES: &[&str] = &["CARGO_LOG"];

/// Every group of variables of a build, each name in one group only.
pub const BUILD_VARIABLE_GROUPS: &[&[&str]] = &[
    BUILD_CHANGING_VARIABLES,
    BUILD_SITUATING_VARIABLES,
    C_BUILD_VARIABLES,
    JOB_SHARING_VARIABLES,
    BUILD_LOG_VARIABLES,
];

/// What a bench that builds Rust alone neither refuses nor records, and why: it has no C to
/// build (no build script that compiles C), runs no build tool beside Cargo, and Cargo's own
/// log compiles nothing else. A bench that builds C (the allocators of `prep-memoire`)
/// decides for these groups itself.
pub const LEFT_OUT_BY_RUST_ONLY_BENCHES: &[&[&str]] = &[
    C_BUILD_VARIABLES,
    JOB_SHARING_VARIABLES,
    BUILD_LOG_VARIABLES,
];

/// Whether `name` changes what a Rust build compiles or how: one of
/// [`BUILD_CHANGING_VARIABLES`], or in a family of [`BUILD_VARIABLE_PREFIXES`], the variables of
/// [`BUILD_PLACING_VARIABLES`] apart. A bench refuses it.
pub fn changes_a_build(name: &str) -> bool {
    BUILD_CHANGING_VARIABLES.contains(&name)
        || (!BUILD_PLACING_VARIABLES.contains(&name)
            && BUILD_VARIABLE_PREFIXES
                .iter()
                .any(|prefix| name.starts_with(prefix)))
}

/// Whether `name` is a variable of a build: in one of [`BUILD_VARIABLE_GROUPS`], or in a family
/// of [`BUILD_VARIABLE_PREFIXES`].
pub fn is_build_variable(name: &str) -> bool {
    changes_a_build(name)
        || BUILD_PLACING_VARIABLES.contains(&name)
        || BUILD_VARIABLE_GROUPS
            .iter()
            .any(|group| group.contains(&name))
}

/// Whether `name` situates a build without changing it: one of [`BUILD_SITUATING_VARIABLES`] or
/// of [`BUILD_PLACING_VARIABLES`]. A bench records it.
pub fn situates_a_build(name: &str) -> bool {
    BUILD_SITUATING_VARIABLES.contains(&name) || BUILD_PLACING_VARIABLES.contains(&name)
}

/// A test on the name of a variable of the environment.
pub type VariableTest = fn(&str) -> bool;

/// The environment of a bench's builds, read in `variables`: the names of the variables
/// `refuses` names (they would change what the bench builds), sorted; when there is none, the
/// variables `records` names, with their values, sorted by name: a result writes them in one
/// order, whatever the order the shell gave them in.
pub fn sort_environment(
    variables: Vec<(String, String)>,
    refuses: VariableTest,
    records: VariableTest,
) -> Result<Map<String, Value>, Vec<String>> {
    let mut changing = Vec::new();
    let mut recorded = Map::new();
    for (name, value) in variables {
        if refuses(&name) {
            changing.push(name);
        } else if records(&name) {
            recorded.insert(name, Value::String(value));
        }
    }
    if changing.is_empty() {
        recorded.sort_keys();
        Ok(recorded)
    } else {
        changing.sort();
        Err(changing)
    }
}

/// The environment of this process, as [`sort_environment`] reads it: what a bench's builds
/// would see. A variable whose name is not text is in no list, and left out; a value that is
/// not text is kept as near as text writes it.
pub(crate) fn process_environment() -> Vec<(String, String)> {
    std::env::vars_os()
        .filter_map(|(name, value)| {
            Some((
                name.into_string().ok()?,
                value.to_string_lossy().into_owned(),
            ))
        })
        .collect()
}

/// Variables through which a caller, such as a git hook, can point git at another
/// repository than the one of the folder it is given, or change how git reads it: removed
/// from every git command. The list is the one `git rev-parse --local-env-vars` prints
/// (git 2.54), the variables local to a repository, which git itself clears when it moves to
/// another one.
pub const GIT_REDIRECTING_VARIABLES: &[&str] = &[
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CONFIG",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_OBJECT_DIRECTORY",
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_GRAFT_FILE",
    "GIT_INDEX_FILE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_REPLACE_REF_BASE",
    "GIT_PREFIX",
    "GIT_SHALLOW_FILE",
    "GIT_COMMON_DIR",
];

/// Punctuation a POSIX shell takes literally outside quotes, besides ASCII letters and digits:
/// a word made of them only is written without quotes, by the tool and by every bench alike.
pub const SHELL_PLAIN_PUNCTUATION: &str = "_-./=:,@+";

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// Each name of a build stands in one group only, and no group name starts with a prefix
    /// of a family: a name is decided once.
    #[test]
    fn every_build_variable_is_in_one_list_only() {
        let mut seen = HashSet::new();
        for name in BUILD_VARIABLE_GROUPS.iter().flat_map(|group| group.iter()) {
            assert!(seen.insert(*name), "{name} is in two groups");
            assert!(
                !BUILD_VARIABLE_PREFIXES
                    .iter()
                    .any(|prefix| name.starts_with(prefix)),
                "{name} is also in a family"
            );
            assert!(is_build_variable(name));
        }
        assert!(is_build_variable(
            "CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER"
        ));
        assert!(changes_a_build("CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER"));
        assert!(changes_a_build("RUSTFLAGS"));
        assert!(!changes_a_build("SDKROOT"));
        assert!(!changes_a_build("CC"));
        assert!(!is_build_variable("HOME"));
        assert!(!is_build_variable("CARGO"));
        // Where a build writes changes nothing it compiles.
        for name in BUILD_PLACING_VARIABLES {
            assert!(is_build_variable(name) && situates_a_build(name), "{name}");
            assert!(!changes_a_build(name), "{name}");
        }
    }

    /// What a Rust-only bench leaves out is a part of the groups, and never what it refuses or
    /// records.
    #[test]
    fn a_rust_only_bench_leaves_out_neither_what_it_refuses_nor_what_it_records() {
        for name in LEFT_OUT_BY_RUST_ONLY_BENCHES
            .iter()
            .flat_map(|group| group.iter())
        {
            assert!(is_build_variable(name));
            assert!(!BUILD_CHANGING_VARIABLES.contains(name), "{name}");
            assert!(!BUILD_SITUATING_VARIABLES.contains(name), "{name}");
        }
    }

    fn vars(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    /// The variables recorded come out sorted by name, whatever their order in the shell; the
    /// refused ones too.
    #[test]
    fn the_environment_is_refused_or_recorded_in_one_order() {
        let recorded = sort_environment(
            vars(&[
                ("MACOSX_DEPLOYMENT_TARGET", "15.0"),
                ("PATH", "/bin"),
                ("CARGO_TARGET_DIR", "/t"),
                ("CARGO_HOME", "/c"),
                ("DEVELOPER_DIR", "/d"),
            ]),
            changes_a_build,
            situates_a_build,
        );
        let names: Option<Vec<String>> = recorded.ok().map(|map| map.keys().cloned().collect());
        assert_eq!(
            names,
            Some(
                [
                    "CARGO_HOME",
                    "CARGO_TARGET_DIR",
                    "DEVELOPER_DIR",
                    "MACOSX_DEPLOYMENT_TARGET"
                ]
                .map(str::to_owned)
                .to_vec()
            )
        );
        assert_eq!(
            sort_environment(
                vars(&[
                    ("RUSTFLAGS", ""),
                    ("CARGO_HOME", "/c"),
                    ("CARGO_PROFILE_X", ""),
                    ("CARGO_TARGET_DIR", "/t"),
                    ("CARGO_BUILD_RUSTFLAGS", "x"),
                    ("CARGO_PROFILE_RELEASE_LTO", "off"),
                ]),
                changes_a_build,
                situates_a_build,
            ),
            Err([
                "CARGO_BUILD_RUSTFLAGS",
                "CARGO_PROFILE_RELEASE_LTO",
                "CARGO_PROFILE_X",
                "RUSTFLAGS",
            ]
            .map(str::to_owned)
            .to_vec())
        );
    }

    /// The environment of this process, read whole: recorded in the order of the names, or
    /// every name refused, sorted.
    #[test]
    fn the_environment_of_the_process_is_read_in_one_order() {
        let recorded = sort_environment(process_environment(), |_| false, |_| true);
        let names: Vec<String> = recorded
            .as_ref()
            .map(|map| map.keys().cloned().collect())
            .unwrap_or_default();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
        let text_names = std::env::vars_os()
            .filter(|(name, _)| name.to_str().is_some())
            .count();
        assert_eq!(names.len(), text_names);
        let refused = sort_environment(process_environment(), |_| true, |_| true);
        assert!(refused.is_err_and(|refused| refused == sorted));
    }

    #[test]
    fn the_git_and_shell_lists_hold_no_twice() {
        let unique: HashSet<&str> = GIT_REDIRECTING_VARIABLES.iter().copied().collect();
        assert_eq!(unique.len(), GIT_REDIRECTING_VARIABLES.len());
        let plain: HashSet<char> = SHELL_PLAIN_PUNCTUATION.chars().collect();
        assert_eq!(plain.len(), SHELL_PLAIN_PUNCTUATION.len());
        assert!(!SHELL_PLAIN_PUNCTUATION.contains(['\'', ' ', '"', '$', '<', '>']));
    }
}
