//! `dev.crate_skeleton.create`: the crates of `tools/crates.tsv` that do not exist yet, made
//! empty, never one that exists (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md §15.7, question A1; the generator in
//! bash it replaces wrote the same files, byte for byte).
//!
//! Each crate made has a manifest that names its work package, its layer and its design, and a
//! library that says it is empty until its design is validated. A crate whose manifest exists
//! is left as it is: the command is safe to run again.

use std::fs;
use std::path::Path;

use crate::crate_graph::read::ENGINE_DIRECTORY;
use crate::error::{Error, Result};
use crate::words::{TABLE_COLUMN_SEPARATOR, TABLE_COMMENT, action};

// The table of the crates, relative to the root of the repository: named once, with the
// generator of the map, in the conformity package.
use conformity_check::crate_map::{CRATE_TABLE, NO_DESIGN};
use conformity_check::layout::MANIFEST;

/// Fixed (format): the columns of a line of `tools/crates.tsv`: name, work package, layer,
/// design, type, description.
const COLUMNS: usize = 6;

/// The type of a crate of procedural macros, in the table.
const MACRO_TYPE: &str = "macro";

/// The library of a crate, relative to its folder.
const LIBRARY: &str = "src/lib.rs";

/// One line of the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableLine {
    /// The name of the crate.
    pub name: String,
    /// Its work package.
    pub package: String,
    /// Its layer.
    pub layer: String,
    /// Its design, or [`NO_DESIGN`].
    pub design: String,
    /// `lib` or `macro`.
    pub kind: String,
    /// What it does, in English.
    pub description: String,
}

/// The lines of the table `text`, comments and empty lines left out. A line with fewer columns
/// leaves the last ones empty.
pub fn read_table(text: &str) -> Vec<TableLine> {
    text.lines()
        .filter(|line| !line.is_empty() && !line.starts_with(TABLE_COMMENT))
        .map(|line| {
            let mut columns = line
                .splitn(COLUMNS, TABLE_COLUMN_SEPARATOR)
                .map(str::to_owned);
            let mut next = || columns.next().unwrap_or_default();
            TableLine {
                name: next(),
                package: next(),
                layer: next(),
                design: next(),
                kind: next(),
                description: next(),
            }
        })
        .filter(|line| !line.name.is_empty())
        .collect()
}

/// The manifest of a crate made for `line`.
pub fn manifest_text(line: &TableLine) -> String {
    let mut text = format!(
        "[package]\nname = \"{}\"\ndescription = \"{}\"\nversion.workspace = true\n\
         edition.workspace = true\nrust-version.workspace = true\npublish.workspace = true\n",
        line.name, line.description
    );
    if line.kind == MACRO_TYPE {
        text.push_str("\n[lib]\nproc-macro = true\n");
    }
    text.push_str(&format!(
        "\n# Porte de validation : le contrôle de conformité (`tools/check.sh conformity`) refuse\n\
         # tout code dans cette crate tant que son design ne porte pas « Statut : VALIDÉ ».\n\
         [package.metadata.t3dd]\nchantier = \"{}\"\ncouche = {}\ndesign = \"{}\"\n\
         \n[lints]\nworkspace = true\n",
        line.package, line.layer, line.design
    ));
    text
}

/// The library of a crate made for `line`.
pub fn library_text(line: &TableLine) -> String {
    let package = if line.design == NO_DESIGN {
        "//! No work package assigned yet: see open question O-3 in `docs/specs/000-suivi/052-decisions.md`.\n"
            .to_owned()
    } else {
        format!(
            "//! Work package {}. Design: `{}`.\n",
            line.package, line.design
        )
    };
    format!(
        "//! {}\n//!\n{package}//! Intentionally empty until that design is validated\n\
         //! (`docs/regles/01-lire-specifier-concevoir.md`).\n",
        line.description
    )
}

/// The table of the repository at `root`, the crate `only`, when one is named, refused if the
/// table has none of that name: what a run and its dry run refuse alike.
pub fn table_of(root: &Path, only: Option<&str>) -> Result<Vec<TableLine>> {
    let table_path = root.join(CRATE_TABLE);
    let table =
        read_table(&fs::read_to_string(&table_path).map_err(Error::io(action::READ, &table_path))?);
    if let Some(name) = only
        && !table.iter().any(|line| line.name == name)
    {
        return Err(Error::Usage(format!(
            "`{name}` is not a crate of {CRATE_TABLE}"
        )));
    }
    Ok(table)
}

/// Makes, under the root of the repository `root`, the crates of the table that do not exist:
/// every one, or the one named `only`. Gives the crates made, in the order of the table.
pub fn create(root: &Path, only: Option<&str>) -> Result<Vec<String>> {
    let table = table_of(root, only)?;
    let mut created = Vec::new();
    for line in table
        .iter()
        .filter(|line| only.is_none_or(|name| line.name == name))
    {
        let folder = root.join(ENGINE_DIRECTORY).join(&line.name);
        if folder.join(MANIFEST).exists() {
            continue;
        }
        write_new(&folder.join(MANIFEST), &manifest_text(line))?;
        write_new(&folder.join(LIBRARY), &library_text(line))?;
        created.push(line.name.clone());
    }
    Ok(created)
}

/// Writes `text` into a file that must not exist, its folder made: never one written over. The
/// one rule of the repository for it, `bench_runner::write_new`, which says its error with the
/// path; the command answers it as a failure to make the crate, as an error of the system would.
fn write_new(path: &Path, text: &str) -> Result<()> {
    bench_runner::write_new(path, text).map_err(|message| Error::Failed {
        message: format!("cannot create {message}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TemporaryDirectory;

    const TABLE: &str = "# A comment.\n\n\
        t3dd_kept\tP1\t0\tdocs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md\tlib\tKept as it is.\n\
        t3dd_new\tP2\t3\tdocs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md\tlib\tA new crate.\n\
        t3dd_new_macros\tP2\t3\tdocs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md\tmacro\tIts macros.\n\
        t3dd_later\t-\t9\t-\tlib\tLater.\n";

    /// The files the generator in bash wrote, byte for byte.
    #[test]
    fn writes_the_files_of_the_generator() {
        let lines = read_table(TABLE);
        assert_eq!(lines.len(), 4);
        assert_eq!(
            manifest_text(&lines[2]),
            "[package]\nname = \"t3dd_new_macros\"\ndescription = \"Its macros.\"\n\
             version.workspace = true\nedition.workspace = true\nrust-version.workspace = true\n\
             publish.workspace = true\n\n[lib]\nproc-macro = true\n\n\
             # Porte de validation : le contrôle de conformité (`tools/check.sh conformity`) refuse\n\
             # tout code dans cette crate tant que son design ne porte pas « Statut : VALIDÉ ».\n\
             [package.metadata.t3dd]\nchantier = \"P2\"\ncouche = 3\n\
             design = \"docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md\"\n\n[lints]\nworkspace = true\n"
        );
        assert_eq!(
            library_text(&lines[1]),
            "//! A new crate.\n//!\n//! Work package P2. Design: `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`.\n\
             //! Intentionally empty until that design is validated\n\
             //! (`docs/regles/01-lire-specifier-concevoir.md`).\n"
        );
        assert!(library_text(&lines[3]).contains("open question O-3"));
    }

    #[test]
    fn makes_the_crates_that_do_not_exist_and_never_one_that_does() -> Result<()> {
        let root = TemporaryDirectory::create("crate-skeleton");
        root.write(CRATE_TABLE, TABLE);
        root.write("crates/t3dd_kept/Cargo.toml", "# mine\n");
        assert_eq!(create(root.path(), Some("t3dd_new"))?, ["t3dd_new"]);
        assert_eq!(
            create(root.path(), None)?,
            ["t3dd_new_macros", "t3dd_later"]
        );
        assert_eq!(root.read("crates/t3dd_kept/Cargo.toml")?, "# mine\n");
        assert!(create(root.path(), None)?.is_empty());
        assert!(matches!(
            create(root.path(), Some("t3dd_absent")),
            Err(Error::Usage(_))
        ));
        Ok(())
    }
}
