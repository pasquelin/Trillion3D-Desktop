//! The samples of `xtask/tests/hardcoded/`, admitted and refused, against the rule of
//! docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md §3.15: each refused literal is on a line that names its reason.

use std::path::{Path, PathBuf};

use super::reader::{self, REASONS};
use super::{Options, Report, check, given_root, listed_files, matches_part};
use crate::error::{Error, Result};
use crate::test_support::TemporaryDirectory;
use crate::words::action;

/// The folder of the samples.
fn samples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/hardcoded")
}

/// What starts the comment that names the reasons of a line of a sample.
const MARK: &str = "// refused: ";

/// The reasons each line of `text` names, as (line, reason), in their order.
fn marked(text: &str) -> Vec<(usize, String)> {
    let mut expected = Vec::new();
    for (line, content) in (1..).zip(text.lines()) {
        if let Some((_, reasons)) = content.split_once(MARK) {
            for reason in reasons.split(',') {
                expected.push((line, reason.trim().to_owned()));
            }
        }
    }
    expected
}

/// The options of the check of `paths`, with the list admitted by default.
fn options(paths: &[&str]) -> Options {
    Options {
        paths: paths.iter().map(|path| (*path).to_owned()).collect(),
        excluded_paths: Vec::new(),
        allowed_literals: crate::settings::HardcodedSettings::default()
            .allowed_literals
            .iter()
            .collect(),
        bounds: false,
        threads: crate::settings::HardcodedSettings::default().thread_count(),
    }
}

/// The setting of the threads sets how many read: one per core when 0, the number asked
/// otherwise, never more than the cores read nor than the files: a number set beyond reason
/// starts no more threads than the machine runs at once.
#[test]
fn the_threads_asked_are_the_threads_that_read() {
    assert_eq!(super::worker_count(0, 8, 100), 8);
    assert_eq!(super::worker_count(1, 8, 100), 1);
    assert_eq!(super::worker_count(3, 8, 100), 3);
    assert_eq!(super::worker_count(12, 8, 100), 8);
    assert_eq!(super::worker_count(50, 8, 4), 4);
    assert_eq!(super::worker_count(usize::MAX, 8, 100), 8);
    // Run for real: a count beyond reason reads every item, on the cores of the machine.
    let items: Vec<usize> = (0..64).collect();
    let read = super::in_parallel(&items, usize::MAX, &|item| Ok(item * 2));
    assert!(read.is_ok_and(|doubled| {
        doubled
            .iter()
            .zip(&items)
            .all(|(twice, item)| *twice == item * 2)
    }));
}

/// The check of the folder `root`, every file of it, with the list admitted by default.
fn checked(root: &Path, paths: &[&str]) -> Result<Report> {
    check(root, &options(paths))
}

/// The refusals of `report` in `file`, as (line, reason).
fn found_in(report: &Report, file: &str) -> Vec<(usize, String)> {
    report
        .findings
        .iter()
        .filter(|finding| finding.file == file)
        .map(|finding| (finding.refused.line, finding.refused.reason.to_owned()))
        .collect()
}

/// `files` as the report shows them, relative to `root`.
fn shown_all(root: &Path, files: &[PathBuf]) -> Vec<String> {
    files.iter().map(|file| super::shown(root, file)).collect()
}

/// The text of the sample `name`.
fn sample(name: &str) -> Result<String> {
    let path = samples().join(name);
    std::fs::read_to_string(&path).map_err(Error::io(action::READ, &path))
}

#[test]
fn the_admitted_sample_has_nothing_refused() -> Result<()> {
    let report = checked(&samples(), &["admitted.rs"])?;
    assert_eq!(report.files, 1);
    assert_eq!(report.findings, Vec::new(), "{:#?}", report.findings);
    Ok(())
}

#[test]
fn every_refused_case_is_found_with_its_reason() -> Result<()> {
    let report = checked(&samples(), &["refused.rs"])?;
    let expected = marked(&sample("refused.rs")?);
    assert!(!expected.is_empty());
    assert_eq!(found_in(&report, "refused.rs"), expected);
    // Every reason has its case.
    for reason in REASONS {
        assert!(
            expected.iter().any(|(_, said)| said == reason),
            "{reason} has a case"
        );
    }
    // Each refusal says its column and the literal as written.
    let negative = report
        .findings
        .iter()
        .find(|finding| finding.refused.literal == "-1");
    assert!(negative.is_some_and(|finding| finding.refused.column > 1));
    assert!(
        report
            .findings
            .iter()
            .any(|finding| finding.refused.literal == "1_000")
    );
    Ok(())
}

/// The constants of a default or a bound of a setting are listed, each with its key and its
/// path, for the coverage of the settings to join them to the declarations (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md,
/// `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, points 7 and 16); one seen less far than its kind admits is not listed
/// (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, point 8).
#[test]
fn the_setting_constants_are_listed_with_their_path() -> Result<()> {
    let report = checked(&samples(), &["admitted.rs", "refused.rs"])?;
    let listed: Vec<(&str, &str, &str)> = report
        .setting_constants
        .iter()
        .map(|constant| {
            (
                constant.constant.kind.word(),
                constant.constant.key.as_str(),
                constant.path.as_str(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            (
                "default",
                "memory.budget_bytes",
                "admitted::BUDGET_BYTES_DEFAULT"
            ),
            (
                "bound",
                "memory.budget_bytes",
                "admitted::BUDGET_BYTES_MOST"
            ),
            ("default", "memory.pool_count", "admitted::Budget::POOLS"),
            ("bound", "memory.trait_most", "admitted::Bounds::MOST"),
            ("bound", "memory.impl_most", "admitted::Budget::MOST"),
            ("bound", "memory.crate_most", "admitted::CRATE_MOST"),
            (
                "bound",
                "memory.private_least",
                "admitted::private_module::PRIVATE_LEAST"
            ),
        ]
    );
    assert!(
        report
            .setting_constants
            .iter()
            .all(|constant| constant.file == "admitted.rs" && constant.constant.line > 1)
    );
    Ok(())
}

/// Each call of `build_setting!` whose key and variable are written as texts is listed, by any
/// path to the macro, with its line; the code of tests is left out.
#[test]
fn the_build_settings_are_listed_with_their_variable() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-build-settings");
    directory.write(
        "crates/t3dd_a/src/lib.rs",
        "const A: BuildSetting =\n    build_setting!(\"a.b_c\", \"T3DD_A_B_C\", D, L, M);\n\
         const B: BuildSetting = t3dd_base::build_setting!(\n    \"a_b.c\",\n    \"T3DD_A_B_C\",\n    D,\n    L,\n    M\n);\n\
         const C: BuildSetting = build_setting!(KEY, VARIABLE, D, L, M);\n\
         #[cfg(test)]\nconst T: BuildSetting = build_setting!(\"t.t\", \"T3DD_T_T\", D, L, M);\n",
    );
    let report = checked(directory.path(), &["crates/*/src"])?;
    let listed: Vec<(&str, &str, &str, usize)> = report
        .build_settings
        .iter()
        .map(|listed| {
            (
                listed.file.as_str(),
                listed.setting.key.as_str(),
                listed.setting.variable.as_str(),
                listed.setting.line,
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("crates/t3dd_a/src/lib.rs", "a.b_c", "T3DD_A_B_C", 2),
            ("crates/t3dd_a/src/lib.rs", "a_b.c", "T3DD_A_B_C", 3),
        ]
    );
    Ok(())
}

/// The constants the check of a set names, through the functions it calls by name in its
/// crate, are given for each setting of the set; a function of another crate or of the tests is
/// not followed.
#[test]
fn the_constants_the_check_of_a_set_names_are_given_for_its_settings() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-checks");
    directory.write(
        "crates/t3dd_a/src/lib.rs",
        "#[settings(domain = \"a.topology\", group = none, check = topology_valid)]\n\
         struct TopologySettings {\n    interval_ms: u32,\n    #[reflect(rename = \"ratio\")]\n    same_ratio: f64,\n    r#type: u32,\n    levels: KeyedSetting<u32>,\n}\n\
         fn topology_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {\n    interval_valid(set.read(TopologySettings::INTERVAL_MS.field))?;\n    ratio_valid(1);\n    Ok(())\n}\n\
         fn interval_valid(value: u64) -> Result<(), CombinationError> {\n    helper(value < INTERVAL_LEAST_MS || matches!(value, 0 | GAP_LEAST..=GAP_MOST))\n}\n\
         fn ratio_valid(value: u64) -> bool {\n    match value {\n        2 | RATIO_LEAST..RATIO_MOST => true,\n        RATIO_ALONE => true,\n        _ => false,\n    }\n}\n\
         #[cfg(test)]\nfn helper(_: bool) -> Result<(), CombinationError> {\n    check(TESTS_ONLY)\n}\n",
    );
    directory.write(
        "crates/t3dd_b/src/lib.rs",
        "fn helper(_: bool) -> Result<(), CombinationError> {\n    check(OTHER_CRATE)\n}\n",
    );
    // Gathered only when asked: the check alone has no use for them.
    let unasked = checked(directory.path(), &["crates/*/src"])?;
    assert!(unasked.checked_bounds.is_empty());
    let report = check(
        directory.path(),
        &Options {
            bounds: true,
            ..options(&["crates/*/src"])
        },
    )?;
    let bounds: Vec<(&str, &str)> = report
        .checked_bounds
        .iter()
        .map(|bound| (bound.key.as_str(), bound.written.as_str()))
        .collect();
    // Each setting of the set, with every constant named: in an expression, as a bound of a
    // range in a pattern of `matches!` or of an arm, as a pattern alone; a literal of a
    // pattern is never refused.
    let keys = [
        "a.topology.interval_ms",
        "a.topology.ratio",
        "a.topology.type",
        "a.topology.levels.*",
    ];
    let named = [
        "GAP_LEAST",
        "GAP_MOST",
        "INTERVAL_LEAST_MS",
        "RATIO_ALONE",
        "RATIO_LEAST",
        "RATIO_MOST",
        "TopologySettings::INTERVAL_MS",
    ];
    let expected: Vec<(&str, &str)> = keys
        .iter()
        .flat_map(|key| named.iter().map(move |constant| (*key, *constant)))
        .collect();
    assert_eq!(bounds, expected);
    assert!(report.findings.is_empty(), "{:?}", report.findings);
    Ok(())
}

/// The path of a constant in its crate, from the place of its file.
#[test]
fn the_path_of_a_constant_follows_its_module() {
    let root = Path::new("/r");
    let path = |file: &str, within: &[&str], owner: Option<&str>| {
        super::constant_path(
            root,
            &root.join(file),
            &reader::SettingConstant {
                kind: reader::SettingConstantKind::Default,
                key: "a.b".to_owned(),
                name: "NAME".to_owned(),
                line: 1,
                within: within.iter().map(|part| (*part).to_owned()).collect(),
                owner: owner.map(str::to_owned),
            },
        )
    };
    assert_eq!(
        path("crates/t3dd_alloc/src/lib.rs", &[], None),
        "t3dd_alloc::NAME"
    );
    assert_eq!(
        path("crates/t3dd_alloc/src/budget/mod.rs", &["inner"], None),
        "t3dd_alloc::budget::inner::NAME"
    );
    assert_eq!(
        path("crates/t3dd_alloc/src/budget/rules.rs", &[], Some("Budget")),
        "t3dd_alloc::budget::rules::Budget::NAME"
    );
}

#[test]
fn the_modules_of_tests_in_their_own_files_are_left_out() -> Result<()> {
    let root = samples().join("layout");
    let report = checked(&root, &["."])?;
    // The root and its kept module are read; the tests, their folder, the module moved by
    // `path` and the tests of the kept module are left out.
    assert_eq!((report.files, report.test_files), (2, 4));
    assert_eq!(
        found_in(&report, "lib.rs"),
        marked(&sample("layout/lib.rs")?)
    );
    assert_eq!(
        found_in(&report, "kept.rs"),
        marked(&sample("layout/kept.rs")?)
    );
    assert_eq!(report.findings.len(), 2);
    Ok(())
}

/// A negative literal is refused at its minus, written with it, token by token as in an
/// expression.
#[test]
fn a_negative_literal_is_refused_at_its_minus() -> Result<()> {
    let text = sample("refused.rs")?;
    let report = checked(&samples(), &["refused.rs"])?;
    for needle in ["    -1 //", "\"least\": -1"] {
        let (line, content) = (1..)
            .zip(text.lines())
            .find(|(_, content)| content.contains(needle))
            .ok_or_else(|| Error::Failed {
                message: format!("the sample holds no `{needle}`"),
            })?;
        let column = content.find("-1").map(|at| at + 1);
        assert!(
            report.findings.iter().any(|finding| {
                finding.refused.line == line
                    && Some(finding.refused.column) == column
                    && finding.refused.literal == "-1"
            }),
            "{needle}"
        );
    }
    Ok(())
}

#[test]
fn the_list_admitted_is_the_one_given() -> Result<()> {
    let root = samples();
    let report = check(
        &root,
        &Options {
            allowed_literals: vec![-1, 2, 3, 16],
            ..options(&["refused.rs"])
        },
    )?;
    // A constant of one literal says what it is, whatever the list admits: its literal is
    // refused for that reason alone.
    let (alone, others): (Vec<_>, Vec<_>) = report
        .findings
        .iter()
        .partition(|finding| finding.refused.reason == reader::CONSTANT_WITHOUT_PHRASE);
    let literals: Vec<&str> = others
        .iter()
        .map(|finding| finding.refused.literal.as_str())
        .collect();
    for admitted in ["-1", "2", "3", "16"] {
        assert!(!literals.contains(&admitted), "{admitted}");
    }
    // 0 is no longer admitted: the `[0; 16]` of the sample is refused.
    assert!(literals.contains(&"0"));
    assert!(alone.iter().any(|finding| finding.refused.literal == "-1"));
    Ok(())
}

#[test]
fn a_file_that_does_not_read_fails_the_check() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-unreadable");
    directory.write("crates/t3dd_a/src/lib.rs", "fn broken( {\n");
    let outcome = checked(directory.path(), &["crates/*/src"]);
    assert!(
        matches!(&outcome, Err(Error::Failed { message }) if message.contains("lib.rs")),
        "{outcome:?}"
    );
    Ok(())
}

/// Of several files that do not read, the check names the same at every run: the first, in the
/// order of the paths, of the earliest wave that meets one (here they all are in one wave).
#[test]
fn the_first_file_that_does_not_read_is_the_one_named() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-unreadables");
    // Many files, so that several threads meet one that does not read.
    for at in 0..32 {
        directory.write(&format!("crates/t3dd_a/src/f{at:02}.rs"), "fn broken( {\n");
    }
    let outcome = checked(directory.path(), &["crates/t3dd_a/src/*.rs"]);
    assert!(
        matches!(&outcome, Err(Error::Failed { message }) if message.contains("f00.rs")),
        "{outcome:?}"
    );
    Ok(())
}

/// A module of tests in a file of its own, and every file below it, is never opened: a file
/// of tests that does not read fails nothing.
#[test]
fn a_file_of_tests_is_never_opened() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-unopened");
    directory.write(
        "crates/t3dd_a/src/lib.rs",
        "mod inner;\n#[cfg(test)]\nmod tests;\n",
    );
    directory.write("crates/t3dd_a/src/inner.rs", "fn a() -> u32 {\n    5\n}\n");
    directory.write("crates/t3dd_a/src/tests.rs", "mod deeper;\nfn broken( {\n");
    directory.write("crates/t3dd_a/src/tests/deeper.rs", "fn broken( {\n");
    let report = checked(directory.path(), &["crates/*/src"])?;
    assert_eq!((report.files, report.test_files), (2, 2));
    assert_eq!(report.findings.len(), 1);
    Ok(())
}

/// A folder given by hand inside a crate is left out whole when the `mod.rs` above it declares
/// it a module of tests.
#[test]
fn a_folder_declared_tests_by_the_mod_file_above_is_left_out() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-declared-mod");
    directory.write("crates/t3dd_a/Cargo.toml", "[package]\nname = \"t3dd_a\"\n");
    directory.write("crates/t3dd_a/src/lib.rs", "mod foo;\n");
    directory.write("crates/t3dd_a/src/foo/mod.rs", "#[cfg(test)]\nmod bar;\n");
    // A file that does not read: opened, it would fail the check.
    directory.write("crates/t3dd_a/src/foo/bar/x.rs", "fn broken( {\n");
    let report = checked(directory.path(), &["crates/t3dd_a/src/foo/bar"])?;
    assert!(report.findings.is_empty());
    assert_eq!((report.files, report.test_files), (0, 1));
    Ok(())
}

/// A module of tests declared in a module written inline, whose folder has no file of its own,
/// is left out unopened: its declarer is the file further up that writes the inline module.
#[test]
fn a_module_of_tests_declared_inline_is_never_opened() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-inline-tests");
    directory.write(
        "crates/t3dd_a/src/lib.rs",
        "mod a {\n    mod b {\n        #[cfg(test)]\n        mod tests;\n    }\n}\n",
    );
    directory.write("crates/t3dd_a/src/a/b/tests.rs", "fn broken( {\n");
    let report = checked(directory.path(), &["crates/*/src"])?;
    assert_eq!((report.files, report.test_files), (1, 1));
    Ok(())
}

/// A module of tests written inline that declares, at any depth, a module in another file
/// leaves that file out unopened, as a module of tests declared in another file does.
#[test]
fn a_module_declared_within_an_inline_module_of_tests_is_never_opened() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-within-inline-tests");
    directory.write(
        "crates/t3dd_a/src/lib.rs",
        "#[cfg(test)]\nmod tests {\n    mod helpers;\n    mod inner {\n        mod deeper;\n    }\n}\n\
         #[cfg(test)]\nmod whole {\n    fn aid() {}\n}\n",
    );
    directory.write("crates/t3dd_a/src/tests/helpers.rs", "fn broken( {\n");
    directory.write("crates/t3dd_a/src/tests/inner/deeper.rs", "fn broken( {\n");
    let report = checked(directory.path(), &["crates/*/src"])?;
    assert_eq!((report.files, report.test_files), (1, 2));
    Ok(())
}

/// A link is never followed: in a folder read, or named by a path, it is refused by its name,
/// so that no walk leaves the repository or goes round in a loop.
#[cfg(unix)]
#[test]
fn a_link_is_refused_by_its_name() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-links");
    directory.write("crates/t3dd_a/src/lib.rs", "fn a() {}\n");
    let link = |target: &str, at: &str| {
        std::os::unix::fs::symlink(directory.path().join(target), directory.path().join(at))
            .map_err(Error::io(action::LINK, at))
    };
    link("crates/t3dd_a", "crates/t3dd_a/src/back")?;
    let outcome = checked(directory.path(), &["crates/*/src"]);
    assert!(
        matches!(&outcome, Err(Error::Usage(message)) if message.contains("back")),
        "{outcome:?}"
    );
    std::fs::remove_file(directory.path().join("crates/t3dd_a/src/back"))
        .map_err(Error::io(action::REMOVE, "back"))?;
    link("crates/t3dd_a", "crates/linked")?;
    for paths in [["crates/linked"], ["crates/link*"]] {
        let outcome = checked(directory.path(), &paths);
        assert!(
            matches!(&outcome, Err(Error::Usage(message)) if message.contains("linked")),
            "{outcome:?}"
        );
    }
    Ok(())
}

/// A path given by hand that names a package leaves out its tests, benches and examples, as
/// the default path does (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md §3.15; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, point 6 (b)); a
/// folder of tests named itself is read.
#[test]
fn a_package_given_by_hand_leaves_its_tests_out() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-package");
    directory.write("crates/t3dd_a/Cargo.toml", "[package]\nname = \"t3dd_a\"\n");
    directory.write("crates/t3dd_a/src/lib.rs", "fn a() -> u32 {\n    5\n}\n");
    directory.write("crates/t3dd_a/tests/a.rs", "fn t() -> u32 {\n    6\n}\n");
    directory.write(
        "crates/t3dd_a/tests/inner/main.rs",
        "fn i() -> u32 {\n    7\n}\n",
    );
    directory.write("crates/t3dd_a/benches/b.rs", "fn b() -> u32 {\n    8\n}\n");
    directory.write("crates/t3dd_a/examples/e.rs", "fn e() -> u32 {\n    9\n}\n");
    let report = checked(directory.path(), &["crates/t3dd_a"])?;
    let files: Vec<&str> = report
        .findings
        .iter()
        .map(|finding| finding.file.as_str())
        .collect();
    assert_eq!(files, ["crates/t3dd_a/src/lib.rs"]);
    assert_eq!(report.files, 1);
    // The folder of tests named itself is what was asked.
    let named = checked(directory.path(), &["crates/t3dd_a/tests"])?;
    assert_eq!(named.files, 2);
    Ok(())
}

/// A folder of a crate given by hand leaves out the module of tests its file declares beside
/// it, as when the whole crate is read.
#[test]
fn a_folder_given_by_hand_leaves_the_tests_its_module_declares_out() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-declared");
    directory.write("crates/t3dd_a/Cargo.toml", "[package]\nname = \"t3dd_a\"\n");
    directory.write("crates/t3dd_a/src/lib.rs", "mod foo;\n");
    directory.write(
        "crates/t3dd_a/src/foo.rs",
        "mod inner;\n#[cfg(test)]\nmod tests;\n",
    );
    directory.write(
        "crates/t3dd_a/src/foo/inner.rs",
        "fn a() -> u32 {\n    5\n}\n",
    );
    directory.write(
        "crates/t3dd_a/src/foo/tests.rs",
        "fn t() -> u32 {\n    6\n}\n",
    );
    let report = checked(directory.path(), &["crates/t3dd_a/src/foo"])?;
    let files: Vec<&str> = report
        .findings
        .iter()
        .map(|finding| finding.file.as_str())
        .collect();
    assert_eq!(files, ["crates/t3dd_a/src/foo/inner.rs"]);
    assert_eq!((report.files, report.test_files), (1, 1));
    Ok(())
}

/// Another working tree is read through its root, given absolute, the paths relative to it; a
/// relative root, a folder inside a repository and a folder in none are refused.
#[test]
fn another_working_tree_is_read_from_its_root() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-root");
    directory.write("crates/t3dd_a/src/lib.rs", "fn a() -> u32 {\n    5\n}\n");
    crate::test_support::commit(&directory)?;
    let root = given_root(directory.path())?;
    let report = checked(&root, &["crates/*/src"])?;
    assert_eq!(report.files, 1);
    assert_eq!(report.findings.len(), 1);
    let usage = |given: &Path| matches!(given_root(given), Err(Error::Usage(_)));
    assert!(usage(Path::new("crates")));
    assert!(usage(&directory.path().join("crates")));
    let outside = TemporaryDirectory::create("hardcoded-root-none");
    assert!(usage(outside.path()));
    Ok(())
}

#[test]
fn the_paths_are_read_with_their_wildcards() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-paths");
    directory.write("crates/t3dd_a/src/lib.rs", "fn a() -> u32 { 5 }\n");
    directory.write("crates/t3dd_b/src/inner/deep.rs", "fn b() {}\n");
    directory.write("crates/t3dd_b/tests/out.rs", "fn c() -> u32 { 6 }\n");
    directory.write("crates/t3dd_b/src/notes.txt", "7\n");
    let files = listed_files(directory.path(), &["crates/*/src".to_owned()], &[])?;
    assert_eq!(
        shown_all(directory.path(), &files),
        [
            "crates/t3dd_a/src/lib.rs",
            "crates/t3dd_b/src/inner/deep.rs"
        ]
    );
    // A part with a wildcard inside a name, and a file named.
    let files = listed_files(
        directory.path(),
        &[
            "crates/t3dd_*/tests".to_owned(),
            "crates/t3dd_a/src/lib.rs".to_owned(),
        ],
        &[],
    )?;
    assert_eq!(files.len(), 2);
    // A path that names nothing, or one outside the repository, is refused.
    for refused in ["crates/*/absent", "../crates", "/crates", ""] {
        assert!(
            matches!(
                listed_files(directory.path(), &[refused.to_owned()], &[]),
                Err(Error::Usage(_))
            ),
            "{refused}"
        );
    }
    Ok(())
}

/// A path that writes a name otherwise than the disk is refused, on a disk that opens it all the
/// same as on one that does not: it never reads as a path whose files are left out.
#[test]
fn a_path_written_in_another_case_is_refused() {
    let directory = TemporaryDirectory::create("hardcoded-case");
    directory.write("crates/t3dd_a/src/lib.rs", "fn a() -> u32 { 5 }\n");
    for refused in ["Crates/*/src", "crates/*/SRC", "crates/T3dd_a/src"] {
        let listed = listed_files(directory.path(), &[refused.to_owned()], &[]);
        assert!(matches!(listed, Err(Error::Usage(_))), "{refused}");
    }
}

/// The modules of tests a path places are left out where the compiler looks for them, and
/// nothing else: the files beside them are read. A file a path names holds its modules beside
/// it, whatever its name.
#[test]
fn the_modules_of_tests_placed_by_a_path_are_left_out_where_they_lie() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-path-places");
    let literal = "fn a() -> u32 {\n    5\n}\n";
    directory.write(
        "crates/t3dd_a/src/lib.rs",
        "#[cfg(test)]\n#[path = \".\"]\nmod inline { mod helper; }\n\
         #[cfg(test)]\n#[cfg_attr(unix, path = \"one.rs\")]\n#[cfg_attr(windows, path = \"two.rs\")]\nmod system;\n\
         #[cfg(test)]\n#[path = \"checks/start.rs\"]\nmod start;\n\
         #[path = \"code/named.rs\"]\nmod named;\nmod engine;\n",
    );
    directory.write("crates/t3dd_a/src/checks/start.rs", "mod beside;\n");
    directory.write(
        "crates/t3dd_a/src/code/named.rs",
        "#[cfg(test)]\nmod tests;\n",
    );
    for left_out in ["helper", "one", "two", "checks/beside", "code/tests"] {
        directory.write(&format!("crates/t3dd_a/src/{left_out}.rs"), literal);
    }
    // Beside the module of tests, code of the engine.
    for read in ["engine", "checks/other", "code/named/tests"] {
        directory.write(&format!("crates/t3dd_a/src/{read}.rs"), literal);
    }
    let report = checked(directory.path(), &["crates/*/src"])?;
    let mut files: Vec<&str> = report
        .findings
        .iter()
        .map(|finding| finding.file.as_str())
        .collect();
    files.sort_unstable();
    assert_eq!(
        files,
        [
            "crates/t3dd_a/src/checks/other.rs",
            "crates/t3dd_a/src/code/named/tests.rs",
            "crates/t3dd_a/src/engine.rs",
        ]
    );
    Ok(())
}

/// A root a manifest names holds its modules beside it, and is the one that declares them: a
/// module of tests there is never opened, and the folder of its name is code of the engine.
#[test]
fn the_modules_of_a_root_a_manifest_names_are_left_out_where_they_lie() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-named-roots");
    let literal = "fn a() -> u32 {\n    5\n}\n";
    directory.write(
        "crates/t3dd_a/Cargo.toml",
        "[package]\nname = \"t3dd_a\"\n[lib]\npath = \"src/start.rs\"\n",
    );
    directory.write(
        "crates/t3dd_a/src/start.rs",
        "#[cfg(test)]\nmod checks;\nmod engine;\n",
    );
    directory.write(
        "crates/t3dd_a/src/checks.rs",
        "this is not Rust, and it is never opened",
    );
    directory.write("crates/t3dd_a/src/engine.rs", literal);
    directory.write("crates/t3dd_a/src/start/checks.rs", literal);
    let report = checked(directory.path(), &["crates/*/src"])?;
    let files: Vec<&str> = report
        .findings
        .iter()
        .map(|finding| finding.file.as_str())
        .collect();
    assert_eq!(
        files,
        [
            "crates/t3dd_a/src/engine.rs",
            "crates/t3dd_a/src/start/checks.rs"
        ]
    );
    Ok(())
}

/// A folder of `dev.hardcoded.excluded_paths` leaves its files out of every path that reads
/// them, and a path whose every file is left out is no path that names nothing.
#[test]
fn an_excluded_folder_is_left_out_of_the_paths() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-excluded");
    directory.write("bench/old/src/main.rs", "fn a() -> u32 { 5 }\n");
    directory.write("bench/old/timed/src/main.rs", "fn b() -> u32 { 6 }\n");
    directory.write("bench/new/src/main.rs", "fn c() -> u32 { 7 }\n");
    let paths = ["bench/*/src".to_owned(), "bench/*/*/src".to_owned()];
    let files = listed_files(directory.path(), &paths, &["bench/old".to_owned()])?;
    assert_eq!(
        shown_all(directory.path(), &files),
        ["bench/new/src/main.rs"]
    );
    let report = check(
        directory.path(),
        &Options {
            excluded_paths: vec!["bench/old".to_owned()],
            ..options(&["bench/*/src", "bench/*/*/src"])
        },
    )?;
    assert_eq!(found_in(&report, "bench/old/src/main.rs"), []);
    assert_eq!(report.findings.len(), 1);
    // The only path, every file of it left out: nothing to read, and no refusal.
    let none = listed_files(
        directory.path(),
        &["bench/old/src".to_owned()],
        &["bench/old".to_owned()],
    )?;
    assert!(none.is_empty());
    Ok(())
}

/// A path whose every file lies under a folder left out further down is no path that names
/// nothing: it reads nothing, and is not refused.
#[test]
fn a_path_whose_files_all_lie_under_a_folder_left_out_below_it_is_not_refused() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-excluded-below");
    directory.write("bench/old/src/main.rs", "fn a() -> u32 { 5 }\n");
    directory.write("bench/old/timed/src/main.rs", "fn b() -> u32 { 6 }\n");
    let files = listed_files(
        directory.path(),
        &["bench".to_owned()],
        &["bench/old".to_owned()],
    )?;
    assert!(files.is_empty(), "{files:?}");
    Ok(())
}

/// A file named in `dev.hardcoded.excluded_paths` is left out of the folder that holds it, the
/// other files of the folder read.
#[test]
fn an_excluded_file_is_left_out_of_its_folder() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-excluded-file");
    directory.write("bench/new/src/main.rs", "fn a() -> u32 { 5 }\n");
    directory.write("bench/new/src/old.rs", "fn b() -> u32 { 6 }\n");
    let files = listed_files(
        directory.path(),
        &["bench/*/src".to_owned()],
        &["bench/new/src/old.rs".to_owned()],
    )?;
    assert_eq!(
        shown_all(directory.path(), &files),
        ["bench/new/src/main.rs"]
    );
    Ok(())
}

/// A folder of `dev.hardcoded.excluded_paths` that no longer exists, one with a wildcard, the root
/// and one outside the repository are refused: the list keeps nothing dead, and leaves out only
/// what it names.
#[test]
fn an_excluded_folder_absent_or_with_a_wildcard_is_refused() -> Result<()> {
    let directory = TemporaryDirectory::create("hardcoded-excluded-refused");
    directory.write("bench/new/src/main.rs", "fn c() {}\n");
    let paths = ["bench/*/src".to_owned()];
    for refused in ["bench/gone", "bench/*", "../bench", "/bench", ""] {
        let listed = listed_files(directory.path(), &paths, &[refused.to_owned()]);
        assert!(matches!(listed, Err(Error::Usage(_))), "{refused}");
    }
    let gone = listed_files(directory.path(), &paths, &["bench/gone".to_owned()]);
    assert!(
        matches!(&gone, Err(Error::Usage(message)) if message.contains("take it out of the list")),
        "{gone:?}"
    );
    // The root itself would leave everything out, and the check would read nothing.
    for root in [".", "./"] {
        let whole = listed_files(directory.path(), &paths, &[root.to_owned()]);
        assert!(
            matches!(&whole, Err(Error::Usage(message)) if message.contains("names the root")),
            "{whole:?}"
        );
    }
    Ok(())
}

/// The folder of the benches, at the root of the repository.
const BENCHES: &str = "bench";

/// The sixteen preparatory benches present in `bench/` on 2026-11-29, left out of the check as
/// they are (DEC-254, docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`). Closed: a bench is never added.
/// A copy of the default of `dev.hardcoded.excluded_paths` kept apart on purpose: a default
/// lengthened by hand still fails here.
const PREPARATORY_BENCHES: &[&str] = &[
    "bench/prep-commandes-common",
    "bench/prep-commandes-compilation",
    "bench/prep-commandes-mcp-liste",
    "bench/prep-commandes-recherche",
    "bench/prep-commandes-reveil",
    "bench/prep-commandes-socket",
    "bench/prep-ecs",
    "bench/prep-frame-attente",
    "bench/prep-maths",
    "bench/prep-memoire",
    "bench/prep-ordonnanceur",
    "bench/prep-pistes",
    "bench/prep-reglages-formats",
    "bench/prep-reglages-lecture",
    "bench/prep-scene-formats",
    "bench/prep-temps-rationnel",
];

/// The folders left out of the check, as the repository resolves them, are some of the sixteen
/// preparatory benches, and every other folder of `bench/` that holds sources is read: a bench
/// written since is checked, never added to the list.
#[test]
fn the_list_of_the_benches_left_out_is_closed() -> Result<()> {
    let root = bench_runner::test_support::repository_root();
    let resolved =
        crate::settings::resolve(root, &crate::settings::Session::new()).map_err(|error| {
            Error::Failed {
                message: format!("{error:?}"),
            }
        })?;
    let held: crate::settings::HardcodedSettings = resolved.set();
    let paths = crate::settings::texts(&held.paths);
    let excluded = crate::settings::texts(&held.excluded_paths);
    for folder in &excluded {
        assert!(
            PREPARATORY_BENCHES.contains(&folder.as_str()),
            "`{folder}` is left out of dev.hardcoded.check but is none of the sixteen \
             preparatory benches: lift its numbers instead (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, amendment 26)"
        );
    }
    // Only the paths whose first part is `bench` can read a bench: the rest of the repository is
    // not walked.
    let mut bench_paths: Vec<String> = Vec::new();
    for path in paths {
        if super::pattern_parts(&path, super::PATHS_SETTING)?.first() == Some(&BENCHES) {
            bench_paths.push(path);
        }
    }
    let read: std::collections::HashSet<PathBuf> = listed_files(root, &bench_paths, &excluded)?
        .into_iter()
        .collect();
    let left_out = super::excluded_folders(root, &excluded)?;
    let source = crate::math_api::SOURCE_FOLDER;
    for parts in [&[BENCHES, "*", source][..], &[BENCHES, "*", "*", source]] {
        for folder in super::matching_places(root, parts)? {
            if !folder.is_dir() || super::lies_in(&left_out, &folder) {
                continue;
            }
            for file in super::engine_files(&folder)? {
                assert!(
                    read.contains(&file),
                    "`{}` is in no path of dev.hardcoded.check: every bench but the sixteen \
                     preparatory ones is read",
                    super::shown(root, &file)
                );
            }
        }
    }
    Ok(())
}

#[test]
fn a_wildcard_stands_for_any_text_within_one_part() {
    assert!(matches_part("*", "t3dd_base"));
    assert!(matches_part("t3dd_*", "t3dd_base"));
    assert!(matches_part("*_base", "t3dd_base"));
    assert!(matches_part("t*d*e", "t3dd_base"));
    assert!(!matches_part("t3dd_*", "other"));
    assert!(!matches_part("src", "srcs"));
    assert!(matches_part("src", "src"));
}

#[test]
fn a_constant_is_justified_by_the_start_of_its_documentation() {
    let justified = |source: &str| match syn::parse_str::<syn::ItemConst>(source) {
        Ok(item) => reader::justified(&item.attrs),
        Err(error) => panic!("{source}: {error}"),
    };
    for kind in reader::FIXED_KINDS {
        assert!(justified(&format!(
            "/// Fixed ({kind}): a reason.\nconst A: u32 = 5;"
        )));
    }
    assert!(!justified(
        "/// Fixed (other): a reason.\nconst A: u32 = 5;"
    ));
    assert!(!justified("/// Fixed (math):\nconst A: u32 = 5;"));
    assert!(!justified("/// Fixed (math)\nconst A: u32 = 5;"));
    assert!(!justified("const A: u32 = 5;"));
    // The reason may follow on the next line.
    assert!(justified(
        "/// Fixed (math):\n/// the reason, below.\nconst A: u32 = 5;"
    ));
}
