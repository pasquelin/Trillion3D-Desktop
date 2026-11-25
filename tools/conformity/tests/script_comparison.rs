//! The proof that the port leaves nothing through that the script refused
//! (`docs/design/workspace.md`, §15.7): on every case of the corpus, and on the repository, the
//! script `tools/check-conformite.sh` and the tool give the same verdict, section by section,
//! but on the changes each case lists. The script is run without its section 8, the licences,
//! which is not ported (DEC-224, answer A2), on the folder of the case. The generators give the
//! files the scripts give, to the byte. This test leaves with the scripts.
#![cfg(unix)]

mod corpus;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use corpus::{Case, Scratch, cases, make, tool_findings, tool_verdict};

/// The root of the repository.
fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The line of the script that finds its root, and what stands for it: the folder the test
/// names.
const ROOT_LINE: &str = "root=\"$(cd \"$(dirname \"$0\")/..\" && pwd)\"";
const ROOT_GIVEN: &str = "root=\"$CONFORMITY_CASE_ROOT\"";

/// Where the section of the licences starts, and what ends the script once it is cut.
const LICENCES: &str = "# ---------------------------------------------------------------------------\ntitle \"8. Licences\"";
const END: &str =
    "printf '\\n%d error(s), %d warning(s).\\n' \"$errors\" \"$warnings\"\n[ \"$errors\" -eq 0 ]\n";

/// The script, run on the folder `CONFORMITY_CASE_ROOT`, without its section of the licences.
fn script(scratch: &Path) -> Result<PathBuf, String> {
    let text = fs::read_to_string(repository().join("tools/check-conformite.sh"))
        .map_err(|error| format!("the script: {error}"))?;
    let (kept, _) = text
        .split_once(LICENCES)
        .ok_or("the script has no section of the licences")?;
    if !kept.contains(ROOT_LINE) {
        return Err("the script finds its root another way".to_owned());
    }
    let path = scratch.join("check-conformite.sh");
    fs::write(
        &path,
        format!("{}{END}", kept.replace(ROOT_LINE, ROOT_GIVEN)),
    )
    .map_err(|error| error.to_string())?;
    Ok(path)
}

/// The sections the script refuses the folder `root` in, and what it wrote.
fn script_verdict(script: &Path, root: &Path) -> Result<(BTreeSet<u8>, String), String> {
    let output = Command::new("bash")
        .arg(script)
        .env("CONFORMITY_CASE_ROOT", root)
        .output()
        .map_err(|error| format!("bash: {error}"))?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let mut refused = BTreeSet::new();
    let mut section = 0u8;
    for line in text.lines() {
        if let Some(title) = line.strip_prefix("== ") {
            section = title
                .split('.')
                .next()
                .and_then(|number| number.parse().ok())
                .unwrap_or(0);
        } else if line.starts_with("ERROR") {
            refused.insert(section);
        }
    }
    Ok((refused, text))
}

/// What is wrong with the verdicts of the script and of the tool on `case`, made in `root`.
fn fault(script: &Path, case: &Case, root: &Path) -> Option<String> {
    if let Err(error) = make(case, root) {
        return Some(format!(
            "{}: {}: cannot be made: {error}",
            case.file, case.name
        ));
    }
    let (by_script, written) = match script_verdict(script, root) {
        Ok(verdict) => verdict,
        Err(error) => return Some(format!("{}: {}: {error}", case.file, case.name)),
    };
    let by_tool = match tool_verdict(root) {
        Ok(verdict) => verdict,
        Err(error) => return Some(format!("{}: {}: {error}", case.file, case.name)),
    };
    (by_script != case.script || by_tool != case.tool).then(|| {
        format!(
            "{}: {}: the script refuses {by_script:?} (the case: {:?}), the tool {by_tool:?} \
             (the case: {:?})\n--- script\n{written}\n--- tool\n{}",
            case.file,
            case.name,
            case.script,
            case.tool,
            tool_findings(root)
        )
    })
}

#[test]
fn on_every_case_the_tool_refuses_what_the_script_refused_but_the_changes() -> Result<(), String> {
    let cases = cases()?;
    let scratch = Scratch::new("comparison")?;
    let script = script(&scratch.0)?;
    let faults: Vec<String> = std::thread::scope(|scope| {
        let running: Vec<_> = cases
            .chunks(8)
            .enumerate()
            .map(|(chunk_number, chunk)| {
                let (scratch, script) = (&scratch, &script);
                scope.spawn(move || {
                    chunk
                        .iter()
                        .enumerate()
                        .filter_map(|(number, case)| {
                            let root = scratch
                                .0
                                .join(format!("case-{}", chunk_number * 8 + number));
                            fault(script, case, &root)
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

/// On the repository, the verdicts differ only by the changes of the port: the script refuses
/// the file of the patterns (section 6), the one file the vocabulary does not read, and the
/// texts of the literals of the reader of Rust (section 7), which it takes for code; the tool
/// refuses the four scripts still there (section 2, and section 6 for the names the check
/// itself writes), which this commit's successor removes.
#[test]
fn on_the_repository_the_verdicts_differ_only_by_the_changes() -> Result<(), String> {
    let scratch = Scratch::new("repository")?;
    let script = script(&scratch.0)?;
    let root = repository();
    let (by_script, written) = script_verdict(&script, &root)?;
    let by_tool = tool_verdict(&root)?;
    assert_eq!(by_script, BTreeSet::from([6, 7]), "{written}");
    assert_eq!(by_tool, BTreeSet::from([2, 6]), "{}", tool_findings(&root));
    let report = conformity_check::check(&root, &[]).map_err(|error| error.to_string())?;
    let scripts = [
        "tools/check-conformite.sh",
        "tools/gen-carte-crates.sh",
        "tools/gen-index-specs.sh",
        "tools/normaliser-etudes.sh",
    ];
    for finding in report.errors() {
        assert!(scripts.contains(&finding.file.as_str()), "{finding}");
    }
    Ok(())
}

/// The generators give, on the same files, what the scripts gave, to the byte; the map of the
/// crates names the command that makes a crate, not the script retired before it
/// (`docs/design/workspace.md`, amendment 14, point 11).
#[test]
fn the_generators_give_what_the_scripts_gave() -> Result<(), String> {
    let scratch = Scratch::new("generators")?;
    let root = &scratch.0;
    let source = repository();
    let copy = |path: &str| -> Result<(), String> {
        let to = root.join(path);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::copy(source.join(path), &to)
            .map(|_| ())
            .map_err(|error| format!("{path}: {error}"))
    };
    for path in [
        "tools/gen-carte-crates.sh",
        "tools/gen-index-specs.sh",
        "tools/crates.tsv",
    ] {
        copy(path)?;
    }
    for entry in fs::read_dir(source.join("docs/specs")).map_err(|error| error.to_string())? {
        let name = entry.map_err(|error| error.to_string())?.file_name();
        copy(&format!("docs/specs/{}", name.to_string_lossy()))?;
    }
    fs::create_dir_all(root.join("docs/architecture")).map_err(|error| error.to_string())?;
    for script in ["tools/gen-carte-crates.sh", "tools/gen-index-specs.sh"] {
        let status = Command::new("bash")
            .arg(root.join(script))
            .output()
            .map_err(|error| error.to_string())?;
        assert!(
            status.status.success(),
            "{script}: {}",
            String::from_utf8_lossy(&status.stderr)
        );
    }
    let read = |path: &str| {
        fs::read_to_string(root.join(path)).map_err(|error| format!("{path}: {error}"))
    };
    let map = conformity_check::crate_map::generate(root).map_err(|error| error.to_string())?;
    let by_script = read(conformity_check::crate_map::CRATE_MAP)?;
    let former = "`tools/gen-squelette.sh`, qui crée la crate";
    let command = "`cargo xtask call dev.crate_skeleton.create`, qui crée la crate";
    assert_eq!(map, by_script.replace(former, command));
    assert!(by_script.contains(former));
    for (path, text) in
        conformity_check::spec_index::generate(root).map_err(|error| error.to_string())?
    {
        assert_eq!(text, read(path)?, "{path}");
    }
    Ok(())
}
