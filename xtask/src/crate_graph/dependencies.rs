//! The dependencies the maintainer refuses or reserves, and the citation of each entry of
//! `[workspace.dependencies]` by a design.
//!
//! The lint of Cargo that reports an unused entry of `[workspace.dependencies]` is turned
//! off: the table declares a dependency before a crate uses it. This check makes up for
//! it: an entry stays only while a design cites it, in the first column of a table of its
//! section « 10. Stack et dépendances », or while the stack table of
//! `docs/regles/04-stack-imposee.md` cites it for a work package none of whose designs is
//! validated yet.
//!
//! It reads development documents, written in French for now (DEC-059): the titles and
//! labels it looks for are constants here. The day the documents are translated, these
//! constants change in the same commit, or the check reads no design and fails loudly.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use conformity_check::layout::SECTION_HEADING;

use crate::error::{Error, Result};
use crate::words::action;
use crate::workspace::MANIFEST as ROOT_MANIFEST;

use super::maintainer_rules::{
    REFUSED_DEPENDENCIES, RESERVED_DEPENDENCIES, RESERVED_DEPENDENCIES_OWNER,
};
use super::manifest::Package;
use super::violation::Violation;

/// The table of the root manifest that declares the dependencies of the workspace.
const WORKSPACE_DEPENDENCIES_TABLE: &str = "workspace.dependencies";

/// The directory of the specs, under the workspace root: the designs are the files of the folder
/// `spec-technique` of each spec, `<family>/<spec>/spec-technique/<design>.md`.
const SPEC_DIRECTORY: &str = conformity_check::layout::SPECS_FOLDER;

/// Extension of a design: a file of Markdown.
const DESIGN_EXTENSION: &str = conformity_check::layout::MARKDOWN_EXTENSION;

/// The heading of the section of a design that lists its dependencies.
const STACK_HEADING: &str = "## 10. Stack et dépendances";

/// The line of the block « Validation » of a design that only the maintainer writes, once
/// the design is validated: the one the conformity check reads too. The status in the table
/// at the head of a design is not read: it is not the maintainer's line.
const VALIDATED_LINE: &str = "- Statut : VALIDÉ";

/// The label, in the table at the head of a design, of the row that gives the work
/// packages a design belongs to.
const WORK_PACKAGE_LABEL: &str = "**Chantier**";

/// The rule of the imposed stack, under the workspace root.
const STACK_RULE: &str = "docs/regles/04-stack-imposee.md";

/// How the heading of the column of the crates starts, in the tables of the stack rule.
const STACK_CRATE_COLUMN: &str = "Crate";

/// The heading of the column of the work packages, in the tables of the stack rule.
const STACK_WORK_PACKAGE_COLUMN: &str = "Chantier";

/// What starts the name of a work package: `P1`, `P3b`.
const WORK_PACKAGE_INITIAL: char = 'P';

/// What starts and ends a row of a Markdown table, and separates its cells.
const TABLE_BAR: char = '|';

/// What encloses a name in a Markdown text.
const CODE_QUOTE: char = '`';

/// Adds the members that depend on a refused crate, or on a reserved one they may not use,
/// to `violations`, whatever the kind of the dependency.
pub fn check_refused_and_reserved(packages: &[Package], violations: &mut Vec<Violation>) {
    for package in packages {
        for dependency in &package.dependencies {
            let name = dependency.name.as_str();
            if REFUSED_DEPENDENCIES.contains(&name) {
                violations.push(Violation::RefusedDependency {
                    name: package.name.clone(),
                    dependency: dependency.name.clone(),
                    kind: dependency.kind,
                });
            }
            if RESERVED_DEPENDENCIES.contains(&name) && package.name != RESERVED_DEPENDENCIES_OWNER
            {
                violations.push(Violation::ReservedDependency {
                    name: package.name.clone(),
                    dependency: dependency.name.clone(),
                    owner: RESERVED_DEPENDENCIES_OWNER.to_owned(),
                });
            }
        }
    }
}

/// Adds the entries of `[workspace.dependencies]` no design cites to `violations`.
pub fn check_citations(root: &Path, violations: &mut Vec<Violation>) -> Result<()> {
    let manifest = root.join(ROOT_MANIFEST);
    let text = fs::read_to_string(&manifest).map_err(Error::io(action::READ, &manifest))?;
    let entries = workspace_dependencies(&text);
    let cited = cited_names(root)?;
    for entry in entries {
        if !cited.contains(&entry) {
            violations.push(Violation::WorkspaceDependencyUncited { dependency: entry });
        }
    }
    Ok(())
}

/// The names of the entries of `[workspace.dependencies]`, in the order of the manifest:
/// the keys of the table, and the tables `[workspace.dependencies.<name>]`.
///
/// A small reading of TOML, enough for this table: a key is read only outside any array
/// or inline table, so that a value written over several lines adds no key.
fn workspace_dependencies(text: &str) -> Vec<String> {
    let mut entries = Vec::new();
    let mut inside = false;
    // Arrays and inline tables open at the end of the line read.
    let mut depth = 0_usize;
    for line in text.lines() {
        let line = without_comment(line);
        let trimmed = line.trim();
        if depth == 0 && trimmed.starts_with('[') {
            let header = trimmed
                .trim_matches(|character: char| character == '[' || character == ']')
                .trim();
            inside = header == WORKSPACE_DEPENDENCIES_TABLE;
            if let Some(name) = header
                .strip_prefix(WORKSPACE_DEPENDENCIES_TABLE)
                .and_then(|rest| rest.strip_prefix('.'))
            {
                entries.push(unquoted(name).to_owned());
            }
            continue;
        }
        let value = if depth == 0 {
            match trimmed.split_once('=') {
                Some((key, value)) if inside && !key.trim().is_empty() => {
                    entries.push(unquoted(key.trim()).to_owned());
                    value
                }
                Some((_, value)) => value,
                None => trimmed,
            }
        } else {
            trimmed
        };
        depth = depth_after(value, depth);
    }
    entries
}

/// The line without the comment that ends it, if any. A `#` inside a text value is not a
/// comment.
fn without_comment(line: &str) -> &str {
    let mut quoted = None;
    for (index, character) in line.char_indices() {
        match (character, quoted) {
            ('"' | '\'', None) => quoted = Some(character),
            (closing, Some(opening)) if closing == opening => quoted = None,
            ('#', None) => return &line[..index],
            _ => {}
        }
    }
    line
}

/// A key without the quotes that may enclose it.
fn unquoted(key: &str) -> &str {
    key.trim()
        .trim_matches(|character: char| character == '"' || character == '\'')
}

/// How deep in arrays and inline tables the reading is after `value`, starting at `depth`.
fn depth_after(value: &str, mut depth: usize) -> usize {
    let mut quoted = None;
    for character in value.chars() {
        match (character, quoted) {
            ('"' | '\'', None) => quoted = Some(character),
            (closing, Some(opening)) if closing == opening => quoted = None,
            ('[' | '{', None) => depth += 1,
            (']' | '}', None) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    depth
}

/// Every name the designs and the stack rule cite as described in the head of this file.
fn cited_names(root: &Path) -> Result<BTreeSet<String>> {
    let (mut cited, validated_work_packages) = design_citations(root)?;
    cite_open_stack_rows(root, &validated_work_packages, &mut cited)?;
    Ok(cited)
}

/// The names the section « 10. Stack et dépendances » of the designs cites, and the work
/// packages of the validated designs. No design with that section is an error.
fn design_citations(root: &Path) -> Result<(BTreeSet<String>, BTreeSet<String>)> {
    let directory = root.join(SPEC_DIRECTORY);
    let mut designs = Vec::new();
    for family in read_directories(&directory)? {
        for spec in read_directories(&family)? {
            let technical = spec.join(conformity_check::layout::TECHNICAL_SPEC);
            if !technical.is_dir() {
                continue;
            }
            let entries = fs::read_dir(&technical).map_err(Error::io(action::READ, &technical))?;
            for entry in entries {
                let path = entry.map_err(Error::io(action::READ, &technical))?.path();
                if path.is_file()
                    && path
                        .extension()
                        .is_some_and(|extension| extension == DESIGN_EXTENSION)
                {
                    designs.push(path);
                }
            }
        }
    }
    designs.sort();

    let mut cited = BTreeSet::new();
    let mut validated_work_packages = BTreeSet::new();
    let mut sections_read = 0_usize;
    for design in &designs {
        let text = fs::read_to_string(design).map_err(Error::io(action::READ, design))?;
        let mut validated = false;
        let mut work_packages = Vec::new();
        let mut in_stack = false;
        for line in text.lines() {
            if line.starts_with(VALIDATED_LINE) {
                validated = true;
            } else if let Some(cells) = table_cells(line) {
                match cells.first().copied() {
                    Some(WORK_PACKAGE_LABEL) => {
                        work_packages = cells
                            .get(1)
                            .copied()
                            .map(work_packages_in)
                            .unwrap_or_default();
                    }
                    Some(first) if in_stack => cited.extend(quoted_names(first)),
                    _ => {}
                }
            } else if line.starts_with(SECTION_HEADING) {
                in_stack = line.starts_with(STACK_HEADING);
                sections_read += usize::from(in_stack);
            }
        }
        if validated {
            validated_work_packages.extend(work_packages);
        }
    }
    if sections_read == 0 {
        return Err(Error::NoCitationSource {
            directory,
            heading: STACK_HEADING.to_owned(),
        });
    }
    Ok((cited, validated_work_packages))
}

/// The sub-directories of `directory`, in no set order.
fn read_directories(directory: &Path) -> Result<Vec<PathBuf>> {
    let entries = fs::read_dir(directory).map_err(Error::io(action::READ, directory))?;
    let mut found = Vec::new();
    for entry in entries {
        let path = entry.map_err(Error::io(action::READ, directory))?.path();
        if path.is_dir() {
            found.push(path);
        }
    }
    Ok(found)
}

/// Adds to `cited` the crates of the stack rule's rows that name a work package not in
/// `validated_work_packages`.
fn cite_open_stack_rows(
    root: &Path,
    validated_work_packages: &BTreeSet<String>,
    cited: &mut BTreeSet<String>,
) -> Result<()> {
    let rule = root.join(STACK_RULE);
    let text = fs::read_to_string(&rule).map_err(Error::io(action::READ, &rule))?;
    // The columns of the crates and of the work packages in the table being read.
    let mut columns: Option<(usize, usize)> = None;
    for line in text.lines() {
        let Some(cells) = table_cells(line) else {
            columns = None;
            continue;
        };
        let crate_column = cells
            .iter()
            .position(|cell| cell.starts_with(STACK_CRATE_COLUMN));
        let work_package_column = cells
            .iter()
            .position(|cell| *cell == STACK_WORK_PACKAGE_COLUMN);
        if let (Some(crates), Some(work_packages)) = (crate_column, work_package_column) {
            columns = Some((crates, work_packages));
            continue;
        }
        let Some((crates, work_packages)) = columns else {
            continue;
        };
        let (Some(crates), Some(work_packages)) = (cells.get(crates), cells.get(work_packages))
        else {
            continue;
        };
        let open = work_packages_in(work_packages)
            .iter()
            .any(|work_package| !validated_work_packages.contains(work_package));
        if open {
            cited.extend(
                quoted_names(crates)
                    .into_iter()
                    .filter_map(|quoted| quoted.split_whitespace().next().map(str::to_owned)),
            );
        }
    }
    Ok(())
}

/// The cells of a row of a Markdown table, trimmed; `None` for a line that is no row.
fn table_cells(line: &str) -> Option<Vec<&str>> {
    let inner = line
        .trim()
        .strip_prefix(TABLE_BAR)?
        .strip_suffix(TABLE_BAR)?;
    Some(inner.split(TABLE_BAR).map(str::trim).collect())
}

/// Fixed (structure): a text split at its backquotes alternates a piece outside and a piece
/// inside them, one in two of the pieces being quoted.
const QUOTE_ALTERNATION: usize = 2;

/// The texts enclosed in backquotes in `text`.
fn quoted_names(text: &str) -> Vec<String> {
    text.split(CODE_QUOTE)
        .skip(1)
        .step_by(QUOTE_ALTERNATION)
        .map(|quoted| quoted.trim().to_owned())
        .filter(|quoted| !quoted.is_empty())
        .collect()
}

/// The names of the work packages `text` mentions: `P` followed by digits, and a lowercase
/// letter when it has one, standing as a word of its own.
fn work_packages_in(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let characters: Vec<char> = text.chars().collect();
    let mut index = 0;
    while index < characters.len() {
        let starts_word = index == 0 || !characters[index - 1].is_alphanumeric();
        if characters[index] == WORK_PACKAGE_INITIAL && starts_word {
            let digits_end = (index + 1..characters.len())
                .find(|&next| !characters[next].is_ascii_digit())
                .unwrap_or(characters.len());
            let mut end = digits_end;
            if end < characters.len() && characters[end].is_ascii_lowercase() {
                end += 1;
            }
            let ends_word = end == characters.len() || !characters[end].is_alphanumeric();
            if digits_end > index + 1 && ends_word {
                found.push(characters[index..end].iter().collect());
                index = end;
                continue;
            }
        }
        index += 1;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crate_graph::manifest::Dependency;
    use crate::test_support::TemporaryDirectory;
    use crate::workspace::DependencyKind;

    #[test]
    fn reads_the_entries_of_the_workspace_dependencies() {
        let manifest = "[workspace]\nmembers = [\n  \"a\",\n]\n\n\
                        [workspace.dependencies]\n\
                        # glam = \"commented\"\n\
                        glam = { version = \"0.34\", features = [\n  \"std\", # x = 1\n] }\n\
                        \"quoted\" = \"1\" # a comment with = inside\n\
                        hash = { version = \"1\", note = \"a # b = c\" }\n\
                        \n[workspace.dependencies.serde]\nversion = \"1\"\n\
                        [profile.dev]\nopt-level = 1\n";
        assert_eq!(
            workspace_dependencies(manifest),
            ["glam", "quoted", "hash", "serde"]
        );
    }

    #[test]
    fn finds_the_names_of_work_packages() {
        assert_eq!(work_packages_in("P1, P4"), ["P1", "P4"]);
        assert_eq!(work_packages_in("après P3"), ["P3"]);
        assert_eq!(work_packages_in("P3b, P8"), ["P3b", "P8"]);
        assert_eq!(
            work_packages_in("P0 ; amendement 1 (§15) : P1, lot"),
            ["P0", "P1"]
        );
        assert!(work_packages_in("PIL-5, P, MP1, P1x2").is_empty());
    }

    const STACK: &str = "# Stack\n\n\
        | Domaine | Crate (version relevée) | Chantier |\n\
        |---------|-------------------------|:---:|\n\
        | Maths | `glam` 0.34, behind `t3dd_math` | P1 |\n\
        | Window | `winit` 0.30 | P2 |\n\
        | Runtime | `rkyv` 0.8 | P1, P4 |\n\
        \n| Forme | Retenue |\n|---|---|\n| `kira` | P2 |\n";

    /// A design of `work_package` that cites `cited`. Its head says `VALIDÉ` whatever
    /// `status`: only the block « Validation » counts, and it says `status`.
    fn design(status: &str, work_package: &str, cited: &str) -> String {
        format!(
            "# Design\n\n| | |\n|---|---|\n| **Chantier** | {work_package} |\n\
             | **Statut** | VALIDÉ |\n\n## 9. Before\n\n| `mimalloc` | 1 |\n\n\
             ## 10. Stack et dépendances\n\n| Dépendance | Version |\n|---|---|\n\
             | `{cited}` (imposée) | 1 |\n| `two`, `three` | 1 |\n\n\
             ## 11. After\n\n| `quanta` | 1 |\n\n## 16. Validation\n\n- Statut : {status}\n"
        )
    }

    #[test]
    fn cites_by_designs_and_by_the_stack_of_open_work_packages() -> Result<()> {
        let directory = TemporaryDirectory::create("citations");
        directory.write(
            "docs/specs/P1/001-core/001-core-sommaire-et-validation.md",
            &design("VALIDÉ", "P1", "serde"),
        );
        directory.write(
            "docs/specs/P2/010-gpu/001-gpu-sommaire-et-validation.md",
            &design("SOUMIS", "P2", "ash"),
        );
        directory.write(
            "docs/specs/P1/001-core/spec-technique/notes.txt",
            "| `ignored` |\n",
        );
        directory.write(STACK_RULE, STACK);
        directory.write(
            ROOT_MANIFEST,
            "[workspace.dependencies]\nserde = \"1\"\nash = \"1\"\nthree = \"1\"\n\
             glam = \"1\"\nwinit = \"1\"\nrkyv = \"1\"\nmimalloc = \"1\"\nquanta = \"1\"\n\
             kira = \"1\"\nignored = \"1\"\n",
        );
        let mut violations = Vec::new();
        check_citations(directory.path(), &mut violations)?;
        let uncited: Vec<&str> = violations
            .iter()
            .filter_map(|violation| match violation {
                Violation::WorkspaceDependencyUncited { dependency } => Some(dependency.as_str()),
                _ => None,
            })
            .collect();
        // `glam`: its row is of P1, validated. `winit`: of P2, open. `rkyv`: P4 is open.
        // `mimalloc` and `quanta`: outside section 10. `kira`: a table without the columns.
        assert_eq!(uncited, ["glam", "mimalloc", "quanta", "kira", "ignored"]);
        Ok(())
    }

    #[test]
    fn fails_loudly_when_no_design_has_the_section() -> Result<()> {
        let directory = TemporaryDirectory::create("citations-none");
        directory.write(
            "docs/specs/P1/001-core/001-core-sommaire-et-validation.md",
            "# Design\n\n## 10. Stack\n",
        );
        directory.write(STACK_RULE, STACK);
        directory.write(ROOT_MANIFEST, "[workspace.dependencies]\nserde = \"1\"\n");
        let mut violations = Vec::new();
        assert!(matches!(
            check_citations(directory.path(), &mut violations),
            Err(Error::NoCitationSource { .. })
        ));
        Ok(())
    }

    #[test]
    fn refuses_the_refused_and_the_reserved_crates() {
        let dependency = |name: &str, kind| Dependency {
            name: name.to_owned(),
            rename: None,
            kind,
            optional: false,
            features: Vec::new(),
            default_features: true,
            target: None,
        };
        let member =
            |name: &str, dependencies| Package::of_test(name, PathBuf::new(), &[], dependencies);
        let packages = [
            member(
                "t3dd_math",
                vec![dependency("glam", DependencyKind::Normal)],
            ),
            member(
                "t3dd_scene",
                vec![
                    dependency("wide", DependencyKind::Normal),
                    dependency("trillion3d-math", DependencyKind::Development),
                    dependency("serde", DependencyKind::Normal),
                ],
            ),
        ];
        let mut violations = Vec::new();
        check_refused_and_reserved(&packages, &mut violations);
        assert_eq!(
            violations,
            [
                Violation::ReservedDependency {
                    name: "t3dd_scene".to_owned(),
                    dependency: "wide".to_owned(),
                    owner: "t3dd_math".to_owned(),
                },
                Violation::RefusedDependency {
                    name: "t3dd_scene".to_owned(),
                    dependency: "trillion3d-math".to_owned(),
                    kind: DependencyKind::Development,
                },
            ]
        );
    }
}
