//! The map of the crates, `docs/architecture/crates.md`, written from the table
//! `tools/crates.tsv` (`dev.crate_map.generate`). Its fixed text is the template
//! `templates/crate-map.md`, in French like the development documentation: change the
//! template, never the file it produces.

use std::fs;
use std::path::Path;

use crate::repository::followed_under;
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

/// The folder of the plan, which holds a brief per work package: `P<number><letters>-….md`.
const PLAN: &str = "docs/plan";
/// What starts the name of a brief, before the number of its work package, and what ends it.
const BRIEF_PREFIX: &str = "P";
const BRIEF_SUFFIX: &str = ".md";

/// How many fields a row of the table has: name, work package, layer, design, kind,
/// description.
const TABLE_FIELDS: usize = 6;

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

/// The work packages of the repository at `root`, in the order of the plan: those its briefs
/// name, right in `docs/plan/` (`P3d-personnages.md` names `P3d`), by their number, then their
/// letters. The briefs are the files git follows that lie on the disk: a draft not added names
/// no work package, nor does a brief removed from the disk whose removal git has not yet been
/// given. Unlike the check, which also reads the files git would follow, a file git does not
/// follow counts not. A work package the table names outside them is an error.
fn work_packages(root: &Path) -> Result<Vec<String>, GenerateError> {
    let followed = followed_under(root, PLAN).map_err(|error| GenerateError {
        message: format!("cannot list {PLAN}: {error}"),
    })?;
    let mut found: Vec<(u32, String)> = Vec::new();
    // What lies on the disk, its links not followed, as the check reads it.
    let on_disk = |path: &str| {
        fs::symlink_metadata(root.join(path)).is_ok_and(|metadata| metadata.file_type().is_file())
    };
    for path in followed.iter().filter(|path| on_disk(path)) {
        let name = path
            .strip_prefix(PLAN)
            .and_then(|rest| rest.strip_prefix('/'))
            .filter(|name| !name.contains('/'));
        if let Some((number, work_package)) = name.and_then(brief_work_package) {
            found.push((number, work_package.to_owned()));
        }
    }
    found.sort();
    found.dedup();
    Ok(found
        .into_iter()
        .map(|(_, work_package)| work_package)
        .collect())
}

/// The work package a brief of the plan named `name` is for, with its number: `P`, digits,
/// small letters, then `-` and the rest of a name ending in `.md`.
fn brief_work_package(name: &str) -> Option<(u32, &str)> {
    let (work_package, rest) = name.split_once('-')?;
    let after = work_package.strip_prefix(BRIEF_PREFIX)?;
    let count = after.bytes().take_while(u8::is_ascii_digit).count();
    let number = after.get(..count)?.parse().ok()?;
    let letters = after.get(count..)?;
    (letters.bytes().all(|byte| byte.is_ascii_lowercase()) && rest.ends_with(BRIEF_SUFFIX))
        .then_some((number, work_package))
}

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

/// One row of the table of the crates.
pub struct TableRow<'t> {
    /// Its line in the table, from 1.
    pub line: u32,
    /// How many fields it has, cut at each tab.
    pub fields: usize,
    /// The name of the crate, its first field.
    pub name: &'t str,
    /// Its work package, the second.
    pub work_package: &'t str,
    /// Its layer, the third.
    pub layer: &'t str,
    /// Its design, the fourth: a path from the root, or `-`.
    pub design: &'t str,
    /// What it does, the sixth.
    pub description: &'t str,
}

/// The rows of `text`, the table of the crates, its comment lines and its blank lines left
/// out; each row cut at its tabs, the blanks around each field left out. The one reader of the
/// table: the map, the gate of the check and the check of the crate graph read it here.
pub fn table_rows(text: &str) -> Vec<TableRow<'_>> {
    numbered_lines(text)
        .filter(|(_, line)| !line.starts_with(TABLE_COMMENT) && !line.trim().is_empty())
        .map(|(line, text)| {
            let mut fields = [""; TABLE_FIELDS];
            let mut count = 0;
            for (slot, field) in text.split('\t').enumerate() {
                if let Some(kept) = fields.get_mut(slot) {
                    *kept = field.trim();
                }
                count += 1;
            }
            let [name, work_package, layer, design, _, description] = fields;
            TableRow {
                line,
                fields: count,
                name,
                work_package,
                layer,
                design,
                description,
            }
        })
        .collect()
}

/// The map of the repository at `root`, as `docs/architecture/crates.md` holds it.
pub fn generate(root: &Path) -> Result<String, GenerateError> {
    let table = read(root, CRATE_TABLE)?;
    let rows = table_rows(&table);
    let work_packages = work_packages(root)?;
    for row in &rows {
        if !work_packages.iter().any(|known| known == row.work_package) {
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
        for work_package in &work_packages {
            for row in rows
                .iter()
                .filter(|row| row.layer == number && row.work_package == *work_package)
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
    let mut by_work_package = String::new();
    for work_package in &work_packages {
        let names: Vec<String> = rows
            .iter()
            .filter(|row| row.work_package == *work_package)
            .map(|row| format!("`{}`", row.name))
            .collect();
        if !names.is_empty() {
            by_work_package.push_str(&format!("| {work_package} | {} |\n", names.join(", ")));
        }
    }
    fill(
        TEMPLATE,
        &[
            ("layers", layers),
            ("crate-count", format!("{} crates.\n", rows.len())),
            ("work-packages", by_work_package),
        ],
    )
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    /// Runs git in `folder`, with none of the configuration or hooks of whoever runs the test.
    fn run_in(folder: &Path, arguments: &[&str]) -> Result<(), String> {
        let status = Command::new("git")
            .arg("-C")
            .arg(folder)
            .env(
                "GIT_CONFIG_GLOBAL",
                folder.join(".git-absent-configuration"),
            )
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(["-c", "init.defaultBranch=main", "-c", "core.hooksPath="])
            .args(arguments)
            .status()
            .map_err(|error| error.to_string())?;
        status
            .success()
            .then_some(())
            .ok_or_else(|| format!("{} failed", arguments.join(" ")))
    }

    /// A brief git follows but that is gone from the disk, its removal not yet given to git,
    /// names no work package (third review of LT4, D-2).
    #[test]
    fn a_brief_gone_from_the_disk_names_no_work_package() -> Result<(), String> {
        let folder =
            std::env::temp_dir().join(format!("t3dd-conformity-briefs-{}", std::process::id()));
        let _cleared = fs::remove_dir_all(&folder).is_ok();
        let plan = folder.join(PLAN);
        fs::create_dir_all(&plan).map_err(|error| error.to_string())?;
        for brief in ["P1-coeur.md", "P2-gpu.md"] {
            fs::write(plan.join(brief), "# Brief\n").map_err(|error| error.to_string())?;
        }
        let made = run_in(&folder, &["init", "-q"]).and_then(|()| run_in(&folder, &["add", "-A"]));
        let removed = fs::remove_file(plan.join("P2-gpu.md")).map_err(|error| error.to_string());
        let found = made
            .and(removed)
            .and_then(|()| work_packages(&folder).map_err(|error| error.to_string()));
        let _cleared = fs::remove_dir_all(&folder).is_ok();
        assert_eq!(found?, ["P1"]);
        Ok(())
    }
}
