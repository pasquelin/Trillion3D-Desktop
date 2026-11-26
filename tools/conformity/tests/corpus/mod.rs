//! The corpus of cases of the conformity check (`docs/design/workspace.md`, §15.7): the files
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
//! - `=== design <path> <validated|submitted|amended>`: a design with that status.
//!
//! The base of every case is `tools/crates.tsv`, with its line of comment. No case writes a name
//! of the studied engine nor a local path (DEC-119): markers stand for them, filled from the
//! patterns of the package (`vocabulary_patterns::pattern`) and from words put together here.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use conformity_check::vocabulary_patterns::pattern;
use conformity_check::{Section, check};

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
    /// The report of `docs/plan/ETAT.md` the case covers.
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
                .filter(|number| (1..=7).contains(number))
                .ok_or_else(|| format!("`{number}` is not a section"))
        })
        .collect()
}

/// `text` with its markers filled.
pub fn expand(text: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(rest.get(..start).unwrap_or_default());
        let after = rest.get(start + 1..).unwrap_or_default();
        let Some(end) = after.find('}') else {
            out.push('{');
            rest = after;
            continue;
        };
        let marker = after.get(..end).unwrap_or_default();
        match filled(marker) {
            Some(value) => out.push_str(&value),
            // A brace of the text itself, as in Rust.
            None => {
                out.push('{');
                out.push_str(marker);
                out.push('}');
            }
        }
        rest = after.get(end + 1..).unwrap_or_default();
    }
    out.push_str(rest);
    Ok(out)
}

/// What a marker stands for; `None` when it is no marker.
fn filled(marker: &str) -> Option<String> {
    // The homes of the users, put together here: no file of the repository writes one.
    match marker {
        "home" => return Some(format!("/{}", "Users")),
        "home-linux" => return Some(format!("/{}", "home")),
        "home-windows" => return Some(format!("C:\\{}", "Users")),
        // The same, its separator doubled, as a text of Rust, JSON or TOML writes it.
        "home-windows-doubled" => return Some(format!("C:\\\\{}", "Users")),
        "bom" => return Some('\u{feff}'.to_string()),
        "tab" => return Some('\t'.to_string()),
        _ => {}
    }
    let (kind, index) = marker.split_once(':')?;
    // `{cut:N:K}`: the root N with its first letter and its letter K in capitals, so that a
    // change of case falls inside it (`XYZabc`).
    if kind == "cut" {
        let (index, capital) = index.split_once(':')?;
        let (index, capital): (usize, usize) = (index.parse().ok()?, capital.parse().ok()?);
        let root = pattern("root", index)?;
        return Some(
            root.char_indices()
                .map(|(at, letter)| {
                    if at == 0 || at == capital {
                        letter.to_ascii_uppercase()
                    } else {
                        letter
                    }
                })
                .collect(),
        );
    }
    let index: usize = index.parse().ok()?;
    if kind == "split" {
        let root = pattern("root", index)?;
        let (head, tail) = root.split_at(2);
        return Some(format!("{head}_{tail}"));
    }
    let lower = kind.to_ascii_lowercase();
    let (base, small) = match lower.strip_suffix("-lower") {
        Some(base) => (base.to_owned(), true),
        None => (lower.clone(), false),
    };
    let value = pattern(&base, index)?;
    if small {
        Some(value.to_ascii_lowercase())
    } else if kind == lower {
        Some(value.to_owned())
    } else if kind
        .chars()
        .all(|character| !character.is_ascii_lowercase())
    {
        Some(value.to_ascii_uppercase())
    } else {
        let mut characters = value.chars();
        Some(
            characters
                .next()
                .map(|first| first.to_ascii_uppercase().to_string() + characters.as_str())
                .unwrap_or_default(),
        )
    }
}

/// A folder that lasts as long as the value, under the temporary folder of the system.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(label: &str) -> Result<Self, String> {
        let path =
            std::env::temp_dir().join(format!("t3dd-conformity-{label}-{}", std::process::id()));
        let _cleared = fs::remove_dir_all(&path).is_ok();
        fs::create_dir_all(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.0).is_ok();
    }
}

/// Writes `content` at `path`, its folders made.
fn write(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    fs::write(path, content).map_err(|error| format!("{}: {error}", path.display()))
}

/// Makes `case` in the empty folder `root`, a repository of git listing its files.
pub fn make(case: &Case, root: &Path) -> Result<(), String> {
    write(&root.join(TABLE), BASE_TABLE)?;
    let mut untracked = Vec::new();
    for action in &case.actions {
        match action {
            Action::File { path, content } => write(&root.join(expand(path)?), &expand(content)?)?,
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

/// Runs git in `root`, with none of the configuration or hooks of whoever runs the test.
fn git(root: &Path, arguments: &[&str]) -> Result<(), String> {
    let absent = root.join(".git-absent-configuration");
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .env("GIT_CONFIG_GLOBAL", &absent)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(["-c", "init.defaultBranch=main", "-c", "core.hooksPath="])
        .args(arguments)
        .output()
        .map_err(|error| format!("git: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "git {}: {}",
            arguments.join(" "),
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

/// The sections the tool refuses the repository at `root` in.
pub fn tool_verdict(root: &Path) -> Result<BTreeSet<u8>, String> {
    let report = check(root, &[]).map_err(|error| error.to_string())?;
    Ok(report
        .errors()
        .map(|finding| finding.section.number())
        .collect())
}

/// What the tool found in the repository at `root`, for a message.
pub fn tool_findings(root: &Path) -> String {
    match check(root, &Section::ALL) {
        Ok(report) => report
            .findings
            .iter()
            .map(|finding| format!("  {}. {finding}", finding.section.number()))
            .collect::<Vec<_>>()
            .join("\n"),
        Err(error) => error.to_string(),
    }
}
