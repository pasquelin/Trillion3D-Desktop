//! The map of the crates, `docs/architecture/crates.md`, written from the table
//! `tools/crates.tsv` (`dev.crate_map.generate`). Its fixed text is the template
//! `templates/crate-map.md`, in French like the development documentation: change the
//! template, never the file it produces.

use std::fs;
use std::path::Path;

use crate::text::numbered_lines;

/// The table of the crates, relative to the root of the repository.
pub const CRATE_TABLE: &str = "tools/crates.tsv";

/// The map, relative to the root of the repository.
pub const CRATE_MAP: &str = "docs/architecture/crates.md";

/// What starts, in the map, the heading of the section that lists the crates of a layer: the
/// number of the layer follows. The check of the crate graph reads the map by it; it is written
/// here once, for the two.
pub const MAP_LAYER_HEADING: &str = "### Couche ";

/// The fixed text of the map, with a line `@@<name>@@` where each generated part goes.
const TEMPLATE: &str = include_str!("../templates/crate-map.md");

/// The work packages, in their order. A work package the table names outside this list is an
/// error.
const WORK_PACKAGES: [&str; 15] = [
    "P0", "P1", "P2", "P3", "P3b", "P3c", "P4", "P5", "P6", "P6b", "P7", "P8", "P8b", "P9", "P10",
];

/// The names of the six layers, by number.
const LAYERS: [&str; 6] = [
    "Socle",
    "Cœur",
    "Plateforme et GPU",
    "Contenu et rendu",
    "Simulation et monde",
    "Applications et outils",
];

/// The folder of the designs, left out of a design's path in the map.
const DESIGN_FOLDER: &str = "docs/design/";

/// What starts a comment line of the table.
const TABLE_COMMENT: &str = "#";

/// Why a file cannot be generated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenerateError {
    /// What is wrong.
    pub message: String,
}

impl std::fmt::Display for GenerateError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for GenerateError {}

/// The text of `path`, relative to `root`.
pub(crate) fn read(root: &Path, path: &str) -> Result<String, GenerateError> {
    fs::read_to_string(root.join(path)).map_err(|error| GenerateError {
        message: format!("cannot read {path}: {error}"),
    })
}

/// `template` with each line `@@<name>@@` replaced by the text `parts` gives `name`.
pub(crate) fn fill(template: &str, parts: &[(&str, String)]) -> Result<String, GenerateError> {
    let mut text = String::with_capacity(template.len());
    for line in template.split_inclusive('\n') {
        let marker = line
            .trim_end_matches('\n')
            .strip_prefix("@@")
            .and_then(|rest| rest.strip_suffix("@@"));
        match marker {
            Some(name) => {
                let (_, part) = parts
                    .iter()
                    .find(|(wanted, _)| *wanted == name)
                    .ok_or_else(|| GenerateError {
                        message: format!("the template has a part `{name}` the generator lacks"),
                    })?;
                text.push_str(part);
            }
            None => text.push_str(line),
        }
    }
    Ok(text)
}

/// One crate of the table.
struct Row<'t> {
    name: &'t str,
    work_package: &'t str,
    layer: &'t str,
    design: &'t str,
    description: &'t str,
}

/// The map of the repository at `root`, as `docs/architecture/crates.md` holds it.
pub fn generate(root: &Path) -> Result<String, GenerateError> {
    let table = read(root, CRATE_TABLE)?;
    let rows: Vec<Row<'_>> = numbered_lines(&table)
        .map(|(_, line)| line)
        .filter(|line| !line.starts_with(TABLE_COMMENT) && !line.trim().is_empty())
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let field = |index: usize| fields.get(index).copied().unwrap_or_default();
            Row {
                name: field(0),
                work_package: field(1),
                layer: field(2),
                design: field(3),
                description: field(5),
            }
        })
        .collect();
    for row in &rows {
        if !WORK_PACKAGES.contains(&row.work_package) {
            return Err(GenerateError {
                message: format!(
                    "unknown work package for {}: {}",
                    row.name, row.work_package
                ),
            });
        }
        if row
            .layer
            .parse::<usize>()
            .ok()
            .is_none_or(|layer| layer >= LAYERS.len())
            || row.layer.len() != 1
        {
            return Err(GenerateError {
                message: format!("invalid layer for {}: {}", row.name, row.layer),
            });
        }
    }
    let mut layers = String::new();
    for (number, name) in LAYERS.iter().enumerate() {
        let number = number.to_string();
        layers.push_str(&format!(
            "{MAP_LAYER_HEADING}{number} — {name}\n\n\
             | Crate | Chantier | Design | Rôle |\n|-------|:---:|--------|------|\n"
        ));
        for work_package in WORK_PACKAGES {
            for row in rows
                .iter()
                .filter(|row| row.layer == number && row.work_package == work_package)
            {
                let design = row.design.strip_prefix(DESIGN_FOLDER).unwrap_or(row.design);
                layers.push_str(&format!(
                    "| `{}` | {} | `{design}` | {} |\n",
                    row.name, row.work_package, row.description
                ));
            }
        }
        layers.push('\n');
    }
    let mut work_packages = String::new();
    for work_package in WORK_PACKAGES {
        let names: Vec<String> = rows
            .iter()
            .filter(|row| row.work_package == work_package)
            .map(|row| format!("`{}`", row.name))
            .collect();
        if !names.is_empty() {
            work_packages.push_str(&format!("| {work_package} | {} |\n", names.join(", ")));
        }
    }
    fill(
        TEMPLATE,
        &[
            ("layers", layers),
            ("crate-count", format!("{} crates.\n", rows.len())),
            ("work-packages", work_packages),
        ],
    )
}
