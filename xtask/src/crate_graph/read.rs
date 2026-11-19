//! Reading what the check compares: the description Cargo prints of the workspace, the
//! table of crates, the generated map of the crates and the lock file.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::error::{Error, Result};
use crate::process;

/// Version of the description format asked from Cargo. An identifier of that format: the
/// fields read are the ones this version defines.
pub const METADATA_FORMAT_VERSION: &str = "1";

/// Directory, under the workspace root, that holds the layered crates of the engine.
pub const ENGINE_DIRECTORY: &str = "crates";

/// The table of crates, under the workspace root: one line per crate, columns separated
/// by tabulations. It is the authority on the layer of a crate.
pub const LAYER_TABLE: &str = "tools/crates.tsv";

/// Column of the table that holds the name of the crate, counted from zero.
const TABLE_NAME_COLUMN: usize = 0;

/// Column of the table that holds the layer of the crate, counted from zero.
const TABLE_LAYER_COLUMN: usize = 2;

/// First character of a comment line of the table.
const TABLE_COMMENT: char = '#';

/// The lock file of the workspace, under its root: it lists every package a build uses.
pub const LOCK_FILE: &str = "Cargo.lock";

/// What starts a package in the lock file.
const LOCK_PACKAGE_HEADER: &str = "[[package]]";

/// What starts any table of the lock file.
const LOCK_TABLE_START: char = '[';

/// What separates a key from its value in the lock file.
const LOCK_KEY_SEPARATOR: char = '=';

/// What encloses a text value in the lock file.
const LOCK_QUOTE: char = '"';

/// The generated map of the crates, under the workspace root.
pub const LAYER_MAP: &str = "docs/architecture/crates.md";

/// What starts, in the map, the heading of the section that lists the crates of a layer.
/// The map is a development document, written in French for now (DEC-059): the day it is
/// translated, its generator and this constant change in the same commit, or the map lists
/// no crate and the check fails loudly.
const MAP_LAYER_HEADING: &str = "### Couche ";

/// What starts any heading of the map.
const MAP_HEADING: char = '#';

/// What starts, in a section of the map, the table row of a crate: its name follows, up
/// to the closing backquote.
const MAP_CRATE_ROW: &str = "| `";

/// The layer of each crate, by name, as one declaration file gives it.
pub type Layers = BTreeMap<String, u32>;

/// What the files of the workspace declare: the layers in the table and in the map, and
/// the packages in the lock file.
pub struct Declarations {
    /// The layers the table of crates gives.
    pub table: Layers,
    /// The layers under which the map lists the crates.
    pub map: Layers,
    /// The packages of the lock file.
    pub locked: Vec<LockedPackage>,
}

impl Declarations {
    /// Reads the three declaration files under `root`. A missing file is an error, not a
    /// success: without the lock file, the packages taken from a path cannot be checked.
    pub fn read(root: &Path) -> Result<Self> {
        let read = |relative: &str| {
            let path = root.join(relative);
            fs::read_to_string(&path)
                .map_err(Error::io("read", &path))
                .map(|text| (text, path))
        };
        let (table, table_path) = read(LAYER_TABLE)?;
        let (map, map_path) = read(LAYER_MAP)?;
        let (lock, lock_path) = read(LOCK_FILE)?;
        Ok(Self {
            table: parse_table(&table, &table_path)?,
            map: parse_map(&map, &map_path)?,
            locked: parse_lock(&lock, &lock_path)?,
        })
    }
}

/// A package the lock file lists.
#[derive(Debug, PartialEq)]
pub struct LockedPackage {
    /// Its name.
    pub name: String,
    /// Its version.
    pub version: String,
    /// Whether the lock file gives it a source: a registry or a repository. A package
    /// without one is taken from a path.
    pub has_source: bool,
}

/// The description Cargo prints of the workspace that contains `directory`, its members
/// only.
///
/// Cargo resolves nothing for this: no dependency is downloaded and the lock file is
/// neither read nor written.
pub fn workspace_description(directory: &Path) -> Result<String> {
    process::capture(
        process::cargo()
            .args([
                "metadata",
                "--no-deps",
                "--format-version",
                METADATA_FORMAT_VERSION,
            ])
            .current_dir(directory),
    )
}

/// Reads the packages of the lock file: the name, the version and whether there is a
/// source, in each `[[package]]` table. Any other table ends a package.
pub fn parse_lock(text: &str, path: &Path) -> Result<Vec<LockedPackage>> {
    // The package being read: the line of its header, its name, version and source.
    type Open = (usize, Option<String>, Option<String>, bool);
    let close = |open: Open| -> Result<LockedPackage> {
        let (index, name, version, has_source) = open;
        match (name, version) {
            (Some(name), Some(version)) => Ok(LockedPackage {
                name,
                version,
                has_source,
            }),
            _ => Err(declaration(path, index)(
                "a package without a name or a version".to_owned(),
            )),
        }
    };
    let mut packages = Vec::new();
    let mut open: Option<Open> = None;
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.starts_with(LOCK_TABLE_START) {
            if let Some(package) = open.take() {
                packages.push(close(package)?);
            }
            if line == LOCK_PACKAGE_HEADER {
                open = Some((index, None, None, false));
            }
            continue;
        }
        let Some((_, name, version, has_source)) = open.as_mut() else {
            continue;
        };
        let Some((key, value)) = line.split_once(LOCK_KEY_SEPARATOR) else {
            continue;
        };
        let text_value = || {
            value
                .trim()
                .strip_prefix(LOCK_QUOTE)
                .and_then(|value| value.strip_suffix(LOCK_QUOTE))
                .map(str::to_owned)
        };
        match key.trim() {
            "name" => *name = text_value(),
            "version" => *version = text_value(),
            "source" => *has_source = true,
            _ => {}
        }
    }
    if let Some(package) = open {
        packages.push(close(package)?);
    }
    Ok(packages)
}

/// Reads the table of crates: the layer of each crate it lists.
pub fn parse_table(text: &str, path: &Path) -> Result<Layers> {
    let mut layers = Layers::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with(TABLE_COMMENT) {
            continue;
        }
        let error = declaration(path, index);
        let column = |number: usize| line.split('\t').nth(number).map(str::trim);
        let (Some(name), Some(layer)) = (column(TABLE_NAME_COLUMN), column(TABLE_LAYER_COLUMN))
        else {
            return Err(error(
                "too few columns for a crate and its layer".to_owned(),
            ));
        };
        insert_once(&mut layers, name, parse_layer(layer, &error)?, &error)?;
    }
    Ok(layers)
}

/// The error for the line at `index`, counted from zero, of the declaration file at `path`.
pub fn declaration(path: &Path, index: usize) -> impl Fn(String) -> Error {
    move |reason| Error::Declaration {
        path: path.to_path_buf(),
        line: index + 1,
        reason,
    }
}

/// Reads a layer number.
fn parse_layer(text: &str, error: &impl Fn(String) -> Error) -> Result<u32> {
    text.parse()
        .map_err(|_| error(format!("`{text}` is not a layer number")))
}

/// Records the layer of a crate, which the file must name only once.
fn insert_once(
    layers: &mut Layers,
    name: &str,
    layer: u32,
    error: &impl Fn(String) -> Error,
) -> Result<()> {
    match layers.insert(name.to_owned(), layer) {
        None => Ok(()),
        Some(_) => Err(error(format!("`{name}` is listed twice"))),
    }
}

/// Reads the map of the crates: the layer under which it lists each crate.
pub fn parse_map(text: &str, path: &Path) -> Result<Layers> {
    let mut layers = Layers::new();
    let mut section = None;
    for (index, line) in text.lines().enumerate() {
        let error = declaration(path, index);
        if let Some(heading) = line.strip_prefix(MAP_LAYER_HEADING) {
            let number = heading.split_whitespace().next().unwrap_or_default();
            section = Some(parse_layer(number, &error)?);
        } else if line.starts_with(MAP_HEADING) {
            section = None;
        } else if let (Some(layer), Some(row)) = (section, line.strip_prefix(MAP_CRATE_ROW)) {
            let Some((name, _)) = row.split_once('`') else {
                return Err(error(
                    "a crate name is not closed by a backquote".to_owned(),
                ));
            };
            insert_once(&mut layers, name, layer, &error)?;
        }
    }
    Ok(layers)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;

    use super::*;

    /// The layers of `entries`, by name.
    pub fn layers(entries: &[(&str, u32)]) -> Layers {
        entries
            .iter()
            .map(|(name, layer)| ((*name).to_owned(), *layer))
            .collect()
    }

    /// A lock file of a workspace of one member, `base`, that uses a crate of a registry,
    /// a crate of a repository, and a crate a `[patch]` takes from a path.
    pub const LOCK: &str = r#"# This file is automatically @generated by Cargo.
version = 4

[[package]]
name = "base"
version = "0.1.0"
dependencies = [
 "from_git",
 "patched",
 "serde",
]

[[package]]
name = "from_git"
version = "0.2.0"
source = "git+https://example.invalid/from_git#0123456789abcdef"

[[package]]
name = "patched"
version = "1.0.0"

[[package]]
name = "serde"
version = "1.0.219"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "0000"

[[patch.unused]]
name = "unused"
version = "3.0.0"
"#;

    #[test]
    fn reads_the_packages_of_the_lock_file() -> Result<()> {
        let locked = parse_lock(LOCK, Path::new(LOCK_FILE))?;
        let read: Vec<(&str, &str, bool)> = locked
            .iter()
            .map(|package| {
                (
                    package.name.as_str(),
                    package.version.as_str(),
                    package.has_source,
                )
            })
            .collect();
        assert_eq!(
            read,
            [
                ("base", "0.1.0", false),
                ("from_git", "0.2.0", true),
                ("patched", "1.0.0", false),
                ("serde", "1.0.219", true),
            ]
        );
        assert!(matches!(
            parse_lock("[[package]]\nname = \"lonely\"\n", Path::new(LOCK_FILE)),
            Err(Error::Declaration { line: 1, .. })
        ));
        Ok(())
    }

    #[test]
    fn reads_the_table_of_crates() -> Result<()> {
        let path = Path::new("crates.tsv");
        let text = "# name\twork package\tlayer\n\nt3dd_a\tP1\t0\tdesign\tlib\tA.\nt3dd_b\tP2\t3\n";
        assert_eq!(
            parse_table(text, path)?,
            layers(&[("t3dd_a", 0), ("t3dd_b", 3)])
        );
        // Lines ended the Windows way, cells padded with spaces, and a layer followed by
        // an empty column.
        let text = "t3dd_a \tP1\t 0\r\nt3dd_b\tP2\t3\t\r\n";
        assert_eq!(
            parse_table(text, path)?,
            layers(&[("t3dd_a", 0), ("t3dd_b", 3)])
        );
        for malformed in [
            "t3dd_a\tP1\n",
            "t3dd_a\tP1\tzero\n",
            "t3dd_a\tP1\t0\nt3dd_a\tP1\t1\n",
        ] {
            assert!(
                matches!(parse_table(malformed, path), Err(Error::Declaration { .. })),
                "{malformed:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn says_where_a_declaration_cannot_be_read() {
        let error = |result: Result<Layers>| match result {
            Err(Error::Declaration { path, line, .. }) => Some((path, line)),
            _ => None,
        };
        assert_eq!(
            error(parse_table(
                "# header\nt3dd_a\tP1\t0\n\nt3dd_b\tP1\tx\n",
                Path::new("crates.tsv")
            )),
            Some((PathBuf::from("crates.tsv"), 4))
        );
        assert_eq!(
            error(parse_map(
                "# Map\n### Couche 0 — Socle\n| `t3dd_a | P1 |\n",
                Path::new("crates.md")
            )),
            Some((PathBuf::from("crates.md"), 3))
        );
    }

    #[test]
    fn reads_the_map_of_the_crates() -> Result<()> {
        let path = Path::new("crates.md");
        let text = "## Les couches\n\n| 0 | Socle | … |\n\n### Couche 0 — Socle\n\n\
                    | Crate | Chantier |\n|-------|:---:|\n| `t3dd_a` | P1 |\n\n\
                    ### Couche 3 — Contenu\n\n| `t3dd_b` | P2 |\n\n\
                    ## Par chantier\n\n| P1 | `t3dd_a` |\n| `not_a_layer_row` | x |\n";
        assert_eq!(
            parse_map(text, path)?,
            layers(&[("t3dd_a", 0), ("t3dd_b", 3)])
        );
        assert_eq!(
            parse_map(&text.replace('\n', "\r\n"), path)?,
            layers(&[("t3dd_a", 0), ("t3dd_b", 3)])
        );
        for malformed in [
            "### Couche x — Socle\n",
            "### Couche 0 — Socle\n| `t3dd_a | P1 |\n",
            "### Couche 0 — Socle\n| `t3dd_a` |\n| `t3dd_a` |\n",
        ] {
            assert!(
                matches!(parse_map(malformed, path), Err(Error::Declaration { .. })),
                "{malformed:?}"
            );
        }
        Ok(())
    }
}
