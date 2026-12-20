//! References to a section of a design, `<design>#<section>`: what justifies a build
//! script or a feature tied to a platform.
//!
//! The design is a file relative to the workspace root. The section is the text of one
//! of its headings, or how that text starts, up to a space: `3.6` finds the heading
//! `### 3.6 Les modules d'un projet`, and so does its whole text.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use conformity_check::layout::lines_outside_code;

/// What separates the design from the section in a reference.
const SECTION_SEPARATOR: char = '#';

/// What starts a heading of a design.
const HEADING_MARK: char = '#';

/// Finds the sections references name, reading each design once.
pub struct Sections<'r> {
    root: &'r Path,
    /// The headings of each design read, without their marks; `None` for a design that
    /// cannot be read.
    headings: BTreeMap<PathBuf, Option<Vec<String>>>,
}

impl<'r> Sections<'r> {
    /// Finds sections in the designs under `root`.
    pub fn new(root: &'r Path) -> Self {
        Self {
            root,
            headings: BTreeMap::new(),
        }
    }

    /// Whether `reference` names a design that exists and a section it has. A path that leaves
    /// the workspace, absolute or through `..`, names none: it would hold on one machine only.
    pub fn exists(&mut self, reference: &str) -> bool {
        let Some((design, section)) = reference.split_once(SECTION_SEPARATOR) else {
            return false;
        };
        let section = section.trim();
        let inside = Path::new(design)
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
        if design.is_empty() || section.is_empty() || !inside {
            return false;
        }
        let path = self.root.join(design);
        let headings = self
            .headings
            .entry(path)
            .or_insert_with_key(|path| fs::read_to_string(path).ok().map(|text| headings(&text)));
        headings.as_ref().is_some_and(|headings| {
            headings.iter().any(|heading| {
                heading
                    .strip_prefix(section)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
            })
        })
    }
}

/// The headings of a Markdown text, without their marks; a line of a block of code is none.
fn headings(text: &str) -> Vec<String> {
    lines_outside_code(text)
        .filter(|line| line.starts_with(HEADING_MARK))
        .map(|line| line.trim_start_matches(HEADING_MARK).trim().to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Result;
    use crate::test_support::TemporaryDirectory;

    #[test]
    fn finds_a_section_by_its_number_or_its_whole_heading() -> Result<()> {
        let directory = TemporaryDirectory::create("sections");
        directory.write(
            "docs/design/sky.md",
            "# Design\n\n## 3. Architecture\n\n### 3.6 Les modules d'un projet\n\ntext #3.7\n\n\
             ```toml\n# 3.8 a comment\n```\n",
        );
        let absolute = format!("{}/docs/design/sky.md#3.6", directory.path().display());
        let mut sections = Sections::new(directory.path());
        for found in [
            "docs/design/sky.md#3.6",
            "docs/design/sky.md#3.6 Les modules d'un projet",
            "docs/design/sky.md#3.",
            "docs/design/sky.md#Design",
        ] {
            assert!(sections.exists(found), "{found}");
        }
        for missing in [
            "docs/design/sky.md#3.7",
            "docs/design/sky.md#3",
            "docs/design/sky.md#",
            "docs/design/sky.md",
            "docs/design/sea.md#3.6",
            "#3.6",
            "docs/design/sky.md#3.8",
            "docs/../docs/design/sky.md#3.6",
            absolute.as_str(),
        ] {
            assert!(!sections.exists(missing), "{missing}");
        }
        Ok(())
    }
}
