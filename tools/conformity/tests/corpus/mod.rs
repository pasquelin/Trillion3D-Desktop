//! The corpus of cases of the conformity check
//! (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md`,
//! §15.7): the files
//! `*.case` of this folder, one per section, each holding cases. A case is made at run time in
//! a folder of its own, outside the repository, made a repository of git, and checked there.
//!
//! The corpus was rebuilt from the cases the lots of the former bash check replayed, plus one
//! case per report the port answers; while the script still lived, a test ran the script and
//! the tool on every case and gave the same verdicts, but on the changes each case names.
//!
//! The grammar of a file: comment lines (`#`) before the first case; then cases. A case starts
//! with a line `### case <name> | tool: <sections>`, optionally followed by
//! `| change: <what the port changed that the case shows>` and `| report: <report it covers>`;
//! `<sections>` are the numbers of the sections that refuse the case, separated by `,`, or `-`
//! for none. Then its files:
//!
//! - `=== <path>`: a file, its lines up to the next `===` or `###` (blank lines at its end left
//!   out);
//! - `=== link <path> -> <target>`: a symbolic link git follows;
//! - `=== untracked-link <path> -> <target>`: a symbolic link made after git has listed the
//!   files, which it does not follow; made over a file of the case, it takes the place of a
//!   file git follows;
//! - `=== delete <path>`: a file of the base removed;
//! - `=== crate <name> <work package> <design>`: a crate whose manifest takes the lints of the
//!   workspace, and its row in `tools/crates.tsv`;
//! - `=== design <path> <validated|submitted|amended>`: a design with that status; `amended`
//!   writes `AMENDÉ`, a status DEC-322 removed, in the head over a validated block: only the
//!   block counts.
//!
//! The base of every case is `tools/crates.tsv`, with its line of comment. No case writes a
//! refused name nor a local path: markers stand for them, filled from words put together here. The
//! names are words invented for these tests, whose fingerprints the lists hold.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use conformity_check::Section;

use crate::common::{git, write};

/// The folder of the corpus.
pub const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/corpus");

/// The table of the crates every case starts from.
const BASE_TABLE: &str = "# name\tchantier\tcouche\tdesign\ttype\tdescription\n";
const TABLE: &str = "tools/crates.tsv";

/// One thing a case makes.
#[derive(Clone, Debug)]
pub enum Action {
    File {
        path: String,
        content: String,
    },
    Link {
        path: String,
        target: String,
    },
    UntrackedLink {
        path: String,
        target: String,
    },
    Delete {
        path: String,
    },
    Crate {
        name: String,
        work_package: String,
        design: String,
    },
    Design {
        path: String,
        status: String,
    },
}

/// One case.
#[derive(Clone, Debug)]
pub struct Case {
    /// The file of the corpus it is in, and its name there.
    pub file: String,
    pub name: String,
    /// The sections that refuse it.
    pub tool: BTreeSet<u8>,
    /// What the port changed that the case shows, when it shows a change.
    pub change: Option<String>,
    /// The report of `docs/specs/A-FAIRE-DANS-L-ORDRE.md` the case covers.
    pub report: Option<String>,
    pub actions: Vec<Action>,
}

/// Every case of the corpus, in the order of its files.
pub fn cases() -> Result<Vec<Case>, String> {
    let mut files: Vec<PathBuf> = fs::read_dir(CORPUS)
        .map_err(|error| format!("the corpus: {error}"))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "case")
        })
        .collect();
    files.sort();
    let mut cases = Vec::new();
    for path in files {
        let text =
            fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let file = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        cases.extend(parse(&file, &text)?);
    }
    Ok(cases)
}

/// The cases of the text of one file of the corpus.
fn parse(file: &str, text: &str) -> Result<Vec<Case>, String> {
    let mut cases: Vec<Case> = Vec::new();
    let mut lines: Option<(String, Vec<String>)> = None;
    let close = |cases: &mut Vec<Case>, lines: &mut Option<(String, Vec<String>)>| {
        if let (Some(case), Some((path, mut content))) = (cases.last_mut(), lines.take()) {
            while content.last().is_some_and(String::is_empty) {
                content.pop();
            }
            let mut text = content.join("\n");
            text.push('\n');
            case.actions.push(Action::File {
                path,
                content: text,
            });
        }
    };
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("### case ") {
            close(&mut cases, &mut lines);
            cases.push(head_of(file, head)?);
        } else if let Some(directive) = line.strip_prefix("=== ") {
            close(&mut cases, &mut lines);
            let case = cases
                .last_mut()
                .ok_or_else(|| format!("{file}: a file before any case"))?;
            let words: Vec<&str> = directive.split_whitespace().collect();
            match words.as_slice() {
                ["link", path, "->", target] => case.actions.push(Action::Link {
                    path: (*path).to_owned(),
                    target: (*target).to_owned(),
                }),
                ["untracked-link", path, "->", target] => {
                    case.actions.push(Action::UntrackedLink {
                        path: (*path).to_owned(),
                        target: (*target).to_owned(),
                    })
                }
                ["delete", path] => case.actions.push(Action::Delete {
                    path: (*path).to_owned(),
                }),
                ["crate", name, work_package, design] => case.actions.push(Action::Crate {
                    name: (*name).to_owned(),
                    work_package: (*work_package).to_owned(),
                    design: (*design).to_owned(),
                }),
                ["design", path, status] => case.actions.push(Action::Design {
                    path: (*path).to_owned(),
                    status: (*status).to_owned(),
                }),
                [path] => lines = Some(((*path).to_owned(), Vec::new())),
                _ => return Err(format!("{file}: `=== {directive}` is not understood")),
            }
        } else if let Some((_, content)) = lines.as_mut() {
            content.push(line.to_owned());
        } else if !cases.is_empty() && !line.is_empty() {
            return Err(format!("{file}: `{line}` lies outside a file"));
        }
    }
    close(&mut cases, &mut lines);
    Ok(cases)
}

/// The head of a case.
fn head_of(file: &str, head: &str) -> Result<Case, String> {
    let mut parts = head.split(" | ");
    let name = parts.next().unwrap_or_default().trim().to_owned();
    let mut case = Case {
        file: file.to_owned(),
        name: name.clone(),
        tool: BTreeSet::new(),
        change: None,
        report: None,
        actions: Vec::new(),
    };
    let mut verdict = false;
    for part in parts {
        let (key, value) = part
            .split_once(": ")
            .ok_or_else(|| format!("{file}: {name}: `{part}` is not `key: value`"))?;
        match key {
            "tool" => {
                case.tool = sections(value).map_err(|error| format!("{file}: {name}: {error}"))?;
                verdict = true;
            }
            "change" => case.change = Some(value.to_owned()),
            "report" => case.report = Some(value.to_owned()),
            _ => return Err(format!("{file}: {name}: `{key}` is no key of a case")),
        }
    }
    if !verdict {
        return Err(format!("{file}: {name}: a case says its verdict"));
    }
    Ok(case)
}

/// The sections a list names.
fn sections(value: &str) -> Result<BTreeSet<u8>, String> {
    if value.trim() == "-" {
        return Ok(BTreeSet::new());
    }
    value
        .split(',')
        .map(|number| {
            number
                .trim()
                .parse::<u8>()
                .ok()
                .filter(|number| {
                    Section::ALL
                        .iter()
                        .any(|section| section.number() == *number)
                })
                .ok_or_else(|| format!("`{number}` is not a section"))
        })
        .collect()
}

/// `text` with its markers filled. A brace that opens no marker is a brace of the text itself,
/// as in Rust, and the reading goes on right after it, so that a marker after it on the line is
/// still filled.
fn expand(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(rest.get(..start).unwrap_or_default());
        let after = rest.get(start + 1..).unwrap_or_default();
        let marker = after
            .split_once('}')
            .and_then(|(marker, next)| Some((filled(marker)?, next)));
        match marker {
            Some((value, next)) => {
                out.push_str(value);
                rest = next;
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// What a marker stands for; `None` when it is no marker. Each value is put together here: no file
/// of the repository writes one.
fn filled(marker: &str) -> Option<&'static str> {
    Some(match marker {
        // The homes of the users.
        "home" => concat!("/", "Users"),
        "home-linux" => concat!("/", "home"),
        "home-windows" => concat!("C:\\", "Users"),
        // The same, its separator doubled, as a text of Rust, JSON or TOML writes it.
        "home-windows-doubled" => concat!("C:\\\\", "Users"),
        // A name refused everywhere, in its forms: glued, with a capital, in capitals, cut by a
        // separator, cut by a change of case, cut by a space.
        "name" => concat!("vraxo", "lith"),
        "Name" => concat!("Vraxo", "lith"),
        "NAME" => concat!("VRAXO", "LITH"),
        "split" => concat!("vraxo", "_", "lith"),
        "cut" => concat!("Vraxo", "Lith"),
        "spaced" => concat!("Vraxo", " ", "lith"),
        // A name refused in the code and in the user documentation only.
        "code" => concat!("mirquen", "dal"),
        "Code" => concat!("Mirquen", "dal"),
        // A name refused only as the name of a thing: a file, a folder, a package, a crate.
        "unit" => concat!("quor", "vane"),
        // The endings of file refused: one part, then two.
        "ending" => concat!("vra", "xo"),
        "ENDING" => concat!("VRA", "XO"),
        "pair-ending" => concat!("zor", "vel.cs"),
        "Pair-ending" => concat!("Zor", "vel.cs"),
        "bom" => "\u{feff}",
        "tab" => "\t",
        _ => return None,
    })
}

/// Makes `case` in the empty folder `root`, a repository of git listing its files.
pub fn make(case: &Case, root: &Path) -> Result<(), String> {
    write(&root.join(TABLE), BASE_TABLE)?;
    let mut untracked = Vec::new();
    for action in &case.actions {
        match action {
            Action::File { path, content } => write(&root.join(expand(path)), &expand(content))?,
            Action::Link { path, target } => link(&root.join(path), target)?,
            Action::UntrackedLink { path, target } => untracked.push((path, target)),
            Action::Delete { path } => {
                fs::remove_file(root.join(path)).map_err(|error| format!("{path}: {error}"))?;
            }
            Action::Crate {
                name,
                work_package,
                design,
            } => {
                write(
                    &root.join(format!("crates/{name}/Cargo.toml")),
                    &format!(
                        "[package]\nname = \"{name}\"\n\n[package.metadata.t3dd]\n\
                         chantier = \"{work_package}\"\ndesign = \"{design}\"\n\n\
                         [lints]\nworkspace = true\n"
                    ),
                )?;
                let table = root.join(TABLE);
                let mut text = fs::read_to_string(&table).map_err(|error| error.to_string())?;
                text.push_str(&format!(
                    "{name}\t{work_package}\t1\t{design}\tlib\tA crate.\n"
                ));
                write(&table, &text)?;
            }
            Action::Design { path, status } => {
                let (head, block) = match status.as_str() {
                    "validated" => ("VALIDÉ", "VALIDÉ"),
                    "submitted" => ("SOUMIS", "SOUMIS"),
                    "amended" => ("AMENDÉ", "VALIDÉ"),
                    other => return Err(format!("`{other}` is no status of a design")),
                };
                write(
                    &root.join(path),
                    &format!(
                        "# Design\n\n| | |\n|---|---|\n| **Statut** | {head} |\n\n\
                         ## 16. Validation\n\n- Statut : {block}\n"
                    ),
                )?;
            }
        }
    }
    git(root, &["init", "-q"])?;
    git(root, &["add", "-A"])?;
    for (path, target) in untracked {
        // Over a file git follows, the link takes its place on the disk, out of git's sight.
        let path = root.join(path);
        if path.is_file() {
            fs::remove_file(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        }
        link(&path, target)?;
    }
    Ok(())
}

/// A symbolic link at `path` to `target`.
#[cfg(unix)]
fn link(path: &Path, target: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::os::unix::fs::symlink(target, path).map_err(|error| format!("{}: {error}", path.display()))
}

/// No symbolic link without the rights of a developer: the cases that make one are left out.
#[cfg(not(unix))]
fn link(path: &Path, _target: &str) -> Result<(), String> {
    Err(format!(
        "{}: no symbolic link on this system",
        path.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A brace of the text before a marker leaves the marker filled; a brace that opens no marker
    /// stays (review of LT4, zone C, F1).
    #[test]
    fn the_markers_are_filled() {
        let home = expand("{home}");
        assert_eq!(
            expand("fn f() { let p = \"{home}/x\"; }"),
            format!("fn f() {{ let p = \"{home}/x\"; }}")
        );
        assert_eq!(expand("struct S { x: u8 }"), "struct S { x: u8 }");
        assert_eq!(expand("{{x}}"), "{{x}}");
    }
}
