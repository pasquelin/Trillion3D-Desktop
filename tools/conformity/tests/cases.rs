//! Every case of the corpus gets its verdict from the tool, each section on a repository made
//! for it; and each report the port of the check answers is covered by a case.

mod common;
mod corpus;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use bench_runner::test_support::TestFolder;
use conformity_check::{Section, Settings, Severity, check, check_with};
use corpus::{Action, Case, cases, make};

/// The reports the port answers (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md`, §15.7; `docs/specs/A-FAIRE-DANS-L-ORDRE.md`): each
/// is covered by at least one case. The lints of the manifests of the benches
/// (`[lints.cargo] unused_dependencies`) are the check of the benches (`dev.bench.check`), tested
/// with it.
const REPORTS: [&str; 16] = [
    "manifest-case",
    "crate-names",
    "name-variants",
    "include-path",
    "links",
    "shader-stages",
    "languages",
    "local-paths",
    "expect-reason",
    "lints-forms",
    "workspace-by-lints",
    "header-in-text",
    "byte-order-mark",
    "unchecked",
    "static-lifetime",
    "studies",
];

/// The cases this system can make: a symbolic link needs the rights of a developer on Windows.
fn makeable(cases: Vec<Case>) -> Vec<Case> {
    let makes_links = |case: &Case| {
        case.actions
            .iter()
            .any(|action| matches!(action, Action::Link { .. } | Action::UntrackedLink { .. }))
    };
    cases
        .into_iter()
        .filter(|case| cfg!(unix) || !makes_links(case))
        .collect()
}

/// What is wrong with the verdict of the tool on `case`, made in `root`. The repository of a
/// case that gets its verdict is removed at once; that of a case in fault is kept, to look at,
/// until the end of the test.
fn tool_fault(case: &Case, root: &Path) -> Option<String> {
    let fault = verdict_fault(case, root);
    if fault.is_none() {
        let _removed = std::fs::remove_dir_all(root).is_ok();
    }
    fault
}

/// What is wrong with the verdict of the tool on `case`, made in `root`.
fn verdict_fault(case: &Case, root: &Path) -> Option<String> {
    if let Err(error) = make(case, root) {
        return Some(format!(
            "{}: {}: cannot be made: {error}",
            case.file, case.name
        ));
    }
    let report = match check(root, &[]) {
        Ok(report) => report,
        Err(error) => return Some(format!("{}: {}: {error}", case.file, case.name)),
    };
    let verdict: BTreeSet<u8> = report
        .errors()
        .map(|finding| finding.section.number())
        .collect();
    if verdict == case.tool {
        return None;
    }
    let findings: Vec<String> = report
        .findings
        .iter()
        .map(|finding| format!("  {}. {finding}", finding.section.number()))
        .collect();
    Some(format!(
        "{}: {}: the tool refuses {verdict:?}, the case says {:?}{}\n{}",
        case.file,
        case.name,
        case.tool,
        case.change
            .as_deref()
            .map(|change| format!(" ({change})"))
            .unwrap_or_default(),
        findings.join("\n")
    ))
}

#[test]
fn every_case_gets_its_verdict_from_the_tool() -> Result<(), String> {
    let cases = makeable(cases()?);
    assert!(cases.len() > 100, "{} cases", cases.len());
    let scratch = TestFolder::new("cases");
    // As many threads as the machine has cores, read where it runs (one when the system does
    // not say), each taking the next case until none is left: the load shares itself, whatever
    // each case costs. The number of a case names its folder.
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let next = AtomicUsize::new(0);
    let mut faults: Vec<(usize, String)> = std::thread::scope(|scope| {
        let running: Vec<_> = (0..cores)
            .map(|_| {
                let (scratch, cases, next) = (&scratch, &cases, &next);
                scope.spawn(move || {
                    let mut found = Vec::new();
                    loop {
                        let number = next.fetch_add(1, Ordering::Relaxed);
                        let Some(case) = cases.get(number) else {
                            break;
                        };
                        let root = scratch.join(number.to_string());
                        if let Some(fault) = tool_fault(case, &root) {
                            found.push((number, fault));
                        }
                    }
                    found
                })
            })
            .collect();
        running
            .into_iter()
            .flat_map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|_| vec![(usize::MAX, "a thread stopped".to_owned())])
            })
            .collect()
    });
    faults.sort();
    let faults: Vec<String> = faults.into_iter().map(|(_, fault)| fault).collect();
    assert!(faults.is_empty(), "{}", faults.join("\n\n"));
    Ok(())
}

#[test]
fn every_report_is_covered_by_a_case() -> Result<(), String> {
    let cases = cases()?;
    for report in REPORTS {
        assert!(
            cases
                .iter()
                .any(|case| case.report.as_deref() == Some(report)),
            "no case covers the report `{report}`"
        );
    }
    for case in &cases {
        if let Some(report) = &case.report {
            assert!(
                REPORTS.contains(&report.as_str()),
                "{}: `{report}` is no report",
                case.name
            );
        }
    }
    Ok(())
}

/// A refusal of a name says where it is and never writes it: its file, its line and its column.
#[test]
fn a_refused_name_is_placed_and_not_written() -> Result<(), String> {
    let name = concat!("vraxo", "lith");
    let scratch = TestFolder::new("placed");
    let root = scratch.join("case");
    make(
        &Case {
            file: "cases.rs".to_owned(),
            name: "placed".to_owned(),
            tool: [Section::Vocabulary.number()].into(),
            change: None,
            report: None,
            actions: vec![Action::File {
                path: "docs/a.md".to_owned(),
                content: format!("# A\n\nlike {name}\n"),
            }],
        },
        &root,
    )?;
    let report = check(&root, &[Section::Vocabulary]).map_err(|error| error.to_string())?;
    let said: Vec<String> = report.errors().map(ToString::to_string).collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with("docs/a.md:3: "), "{}", said[0]);
    assert!(said[0].contains("column 6"), "{}", said[0]);
    assert!(!said[0].contains(name), "{}", said[0]);
    Ok(())
}

/// The errors `section` finds in a repository made of `files` (path and content), each as its
/// identifier, its file and its line.
fn errors_of(
    label: &str,
    files: &[(&str, &str)],
    section: Section,
) -> Result<Vec<(&'static str, String, u32)>, String> {
    findings_of(label, files, section, Severity::Error)
}

/// The findings of `severity` that `section` finds in a repository made of `files`, each as its
/// identifier, its file and its line.
fn findings_of(
    label: &str,
    files: &[(&str, &str)],
    section: Section,
    severity: Severity,
) -> Result<Vec<(&'static str, String, u32)>, String> {
    let scratch = TestFolder::new(label);
    let case = Case {
        file: "cases.rs".to_owned(),
        name: label.to_owned(),
        tool: [section.number()].into(),
        change: None,
        report: None,
        actions: files
            .iter()
            .map(|(path, content)| Action::File {
                path: (*path).to_owned(),
                content: (*content).to_owned(),
            })
            .collect(),
    };
    let root = scratch.join("case");
    make(&case, &root)?;
    let report = check(&root, &[section]).map_err(|error| error.to_string())?;
    Ok(report
        .findings
        .iter()
        .filter(|finding| finding.severity == severity)
        .map(|finding| (finding.kind, finding.file.clone(), finding.line))
        .collect())
}

/// An identifier with a one-letter prefix is a warning in a design, never an error, and nothing
/// elsewhere in `docs/` (review of LT4, zone C, T1).
#[test]
fn an_identifier_with_a_one_letter_prefix_is_a_warning_in_designs() -> Result<(), String> {
    let text = "# Notes\n\nthe type FAbcd, and Abcd\n";
    let files = [
        ("docs/specs/P1/001-more/002-more-part.md", text),
        (
            "docs/specs/P1/001-more/001-more-sommaire-et-validation.md",
            text,
        ),
        // A study and the file of a lot, among the specs, are warned of nothing.
        ("docs/specs/P1/001-more/004-etudes-d.md", text),
        ("docs/specs/P1/033-lot/001-lot.md", text),
        ("docs/notes/c.md", text),
    ];
    let warnings = findings_of(
        "warnings",
        &files,
        Section::Documentation,
        Severity::Warning,
    )?;
    assert_eq!(
        warnings,
        [
            (
                "prefixed-identifier",
                "docs/specs/P1/001-more/001-more-sommaire-et-validation.md".to_owned(),
                3
            ),
            (
                "prefixed-identifier",
                "docs/specs/P1/001-more/002-more-part.md".to_owned(),
                3
            ),
        ]
    );
    assert!(errors_of("no-errors", &files, Section::Documentation)?.is_empty());
    Ok(())
}

/// A refusal of the Rust says the line it is on, as the other findings do
/// (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `014-ce-que-le-code-de-lt4-conformite-en-rust-precise.md`).
#[test]
fn a_refusal_of_rust_says_its_line() -> Result<(), String> {
    let found = errors_of(
        "lines",
        &[(
            "tools/a.rs",
            "//! A file.\n\nfn f() {}\n\nstatic mut COUNT: u32 = 0;\n",
        )],
        Section::CleanCode,
    )?;
    assert_eq!(found, [("static-mut", "tools/a.rs".to_owned(), 5)]);
    Ok(())
}

/// The refusals of the gate say their lines: a crate of P0 outside the list and a crate listed
/// twice, the line of their row (for a crate listed twice, the second); a design that does not
/// exist, the line of the first row that names it; a manifest that says another work package,
/// the line of its key (review of LT4, F2). A row without a design names none.
#[test]
fn the_refusals_of_the_gate_say_their_lines() -> Result<(), String> {
    let table = "# name\tchantier\tcouche\tdesign\ttype\tdescription\n\
                 t3dd_a\tP0\t1\t-\tlib\tA.\n\
                 t3dd_b\tP1\t1\tplans/b.md\tlib\tB.\n\
                 t3dd_b\tP1\t1\tplans/b.md\tlib\tB.\n\
                 t3dd_c\tP1\t1\tplans/absent.md\tlib\tC.\n\
                 t3dd_d\tP1\t1\tplans/absent.md\tlib\tD.\n\
                 t3dd_e\tP1\t1\t\tlib\tE.\n";
    let manifest = "[package]\nname = \"t3dd_b\"\n\n[package.metadata.t3dd]\n\
                    chantier = \"P2\"\ndesign = \"plans/b.md\"\n\n[lints]\nworkspace = true\n";
    let mut found = errors_of(
        "gate-lines",
        &[
            ("tools/crates.tsv", table),
            ("crates/t3dd_b/Cargo.toml", manifest),
            ("plans/b.md", "# B\n"),
        ],
        Section::Gate,
    )?;
    found.sort();
    assert_eq!(
        found,
        [
            ("crate-listed-twice", "tools/crates.tsv".to_owned(), 4),
            (
                "manifest-disagrees",
                "crates/t3dd_b/Cargo.toml".to_owned(),
                5
            ),
            ("p0-not-exempt", "tools/crates.tsv".to_owned(), 2),
            ("table-design-missing", "tools/crates.tsv".to_owned(), 5),
        ]
    );
    Ok(())
}

/// A dead link of a spec and a missing document of an origin say their lines, once each: the line
/// of the link, and the line of the key `origin` of a text of several lines.
#[test]
fn a_dead_link_and_a_missing_document_say_their_lines() -> Result<(), String> {
    let lot = "docs/specs/P1/033-lot/001-lot.md";
    let found = errors_of(
        "dead-link",
        &[(lot, "# Lot\n\n[here](001-lot.md) and [there](absent.md)\n")],
        Section::Documentation,
    )?;
    assert_eq!(found, [("dead-link", lot.to_owned(), 3)]);
    let found = errors_of(
        "origin",
        &[(
            "tools/a.rs",
            "#[setting(default = 1,\n    origin = \"reasoning: a rule \\\n        \
             (docs/regles/absent.md)\")]\nstruct A;\n",
        )],
        Section::CleanCode,
    )?;
    assert_eq!(
        found,
        [("origin-document-missing", "tools/a.rs".to_owned(), 2)]
    );
    let boundary = "crates/t3dd_a/src/lib.rs";
    let found = errors_of(
        "boundary-origin",
        &[
            ("tools/frontieres-autorisees.txt", "t3dd_a    a-library\n"),
            (
                boundary,
                "#[setting(origin = \"reasoning: docs/regles/absent.md\")]\nstruct A;\n",
            ),
            ("tools/a.rs", "include!(\"../crates/t3dd_a/src/lib.rs\");\n"),
        ],
        Section::CleanCode,
    )?;
    assert_eq!(
        found,
        [("origin-document-missing", boundary.to_owned(), 1)],
        "a file of a boundary crate brought in elsewhere says it once"
    );
    Ok(())
}

/// One thread and one per core say the same on a repository of many batches of files, with
/// findings of the sections that read texts in several of them, the gate and the clean code
/// among them, which gather what each batch gave (eighth review of LT4, T2).
#[test]
fn one_thread_and_many_say_the_same_on_many_batches() -> Result<(), String> {
    let scratch = TestFolder::new("threads");
    let mut actions = vec![
        Action::Crate {
            name: "t3dd_a".to_owned(),
            work_package: "P1".to_owned(),
            design: "plans/a.md".to_owned(),
        },
        Action::Design {
            path: "plans/a.md".to_owned(),
            status: "submitted".to_owned(),
        },
    ];
    for number in 0..40 {
        let (path, content) = match number % 4 {
            0 => (
                format!("tools/a{number}.rs"),
                "static mut COUNT: u32 = 0;\n".to_owned(),
            ),
            1 => (
                format!("docs/notes/b{number}.md"),
                "see {home}/ann/x\n".to_owned(),
            ),
            2 => (
                format!("crates/t3dd_a/src/c{number}.rs"),
                "pub fn f() {}\n".to_owned(),
            ),
            _ => (format!("tools/d{number}.rs"), "fn g() {}\n".to_owned()),
        };
        actions.push(Action::File { path, content });
    }
    let case = Case {
        file: "cases.rs".to_owned(),
        name: "threads".to_owned(),
        tool: BTreeSet::new(),
        change: None,
        report: None,
        actions,
    };
    let root = scratch.join("case");
    make(&case, &root)?;
    let threads = |threads: usize| Settings {
        threads,
        ..Settings::default()
    };
    let one = check_with(&root, &[], &threads(1)).map_err(|error| error.to_string())?;
    assert!(one.files > 40, "{} files", one.files);
    // The files make more batches than the threads asked, which the pass keeps within the cores
    // of the machine.
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let four = check_with(&root, &[], &threads(4)).map_err(|error| error.to_string())?;
    let per_core = check_with(&root, &[], &threads(0)).map_err(|error| error.to_string())?;
    assert_eq!(one.threads, 1);
    assert_eq!(four.threads, cores.min(4));
    let kinds: BTreeSet<&str> = one.errors().map(|finding| finding.kind).collect();
    assert_eq!(
        kinds,
        ["design-not-validated", "local-path", "static-mut"].into()
    );
    assert_eq!(one.findings, four.findings);
    assert_eq!(one.findings, per_core.findings);
    Ok(())
}
