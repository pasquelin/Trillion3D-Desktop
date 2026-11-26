//! Every case of the corpus gets its verdict from the tool, each section on a repository made
//! for it; and each report the port of the check answers is covered by a case.

mod corpus;

use std::path::Path;

use corpus::{Action, Case, Scratch, cases, make, tool_findings, tool_verdict};

/// The reports the port answers (`docs/design/workspace.md`, §15.7; `docs/plan/ETAT.md`): each
/// is covered by at least one case. The lints of the manifests of the benches
/// (`[lints.cargo] unused_dependencies`) are the check of the benches (`dev.bench.check`), tested
/// with it.
const REPORTS: [&str; 17] = [
    "manifest-case",
    "name-variants",
    "include-path",
    "links",
    "crate-names",
    "shader-stages",
    "languages",
    "local-paths",
    "component-name",
    "expect-reason",
    "lints-forms",
    "workspace-by-lints",
    "header-in-text",
    "byte-order-mark",
    "unchecked",
    "static-lifetime",
    "studies",
];

/// How many cases one thread makes and checks.
const CASES_PER_THREAD: usize = 8;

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

/// What is wrong with the verdict of the tool on `case`, made in `root`.
fn tool_fault(case: &Case, root: &Path) -> Option<String> {
    if let Err(error) = make(case, root) {
        return Some(format!(
            "{}: {}: cannot be made: {error}",
            case.file, case.name
        ));
    }
    match tool_verdict(root) {
        Ok(verdict) if verdict == case.tool => None,
        Ok(verdict) => Some(format!(
            "{}: {}: the tool refuses {verdict:?}, the case says {:?}{}\n{}",
            case.file,
            case.name,
            case.tool,
            case.change
                .as_deref()
                .map(|change| format!(" ({change})"))
                .unwrap_or_default(),
            tool_findings(root)
        )),
        Err(error) => Some(format!("{}: {}: {error}", case.file, case.name)),
    }
}

#[test]
fn every_case_gets_its_verdict_from_the_tool() -> Result<(), String> {
    let cases = makeable(cases()?);
    assert!(cases.len() > 100, "{} cases", cases.len());
    let scratch = Scratch::new("cases")?;
    let faults: Vec<String> = std::thread::scope(|scope| {
        let running: Vec<_> = cases
            .chunks(CASES_PER_THREAD)
            .enumerate()
            .map(|(chunk_number, chunk)| {
                let scratch = &scratch;
                scope.spawn(move || {
                    chunk
                        .iter()
                        .enumerate()
                        .filter_map(|(number, case)| {
                            let root = scratch
                                .0
                                .join(format!("{}", chunk_number * CASES_PER_THREAD + number));
                            tool_fault(case, &root)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        running
            .into_iter()
            .flat_map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|_| vec!["a thread stopped".to_owned()])
            })
            .collect()
    });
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

/// A refusal of the Rust says the line it is on, as the other findings do
/// (docs/design/workspace.md, amendment 15).
#[test]
fn a_refusal_of_rust_says_its_line() -> Result<(), String> {
    let scratch = Scratch::new("lines")?;
    let case = Case {
        file: "cases.rs".to_owned(),
        name: "a-line".to_owned(),
        tool: [7].into(),
        change: None,
        report: None,
        actions: vec![Action::File {
            path: "tools/a.rs".to_owned(),
            content: "//! A file.\n\nfn f() {}\n\nstatic mut COUNT: u32 = 0;\n".to_owned(),
        }],
    };
    let root = scratch.0.join("case");
    make(&case, &root)?;
    let report = conformity_check::check(&root, &[conformity_check::Section::CleanCode])
        .map_err(|error| error.to_string())?;
    let found: Vec<(&str, &str, u32)> = report
        .errors()
        .map(|finding| (finding.kind, finding.file.as_str(), finding.line))
        .collect();
    assert_eq!(found, [("static-mut", "tools/a.rs", 5)]);
    Ok(())
}
