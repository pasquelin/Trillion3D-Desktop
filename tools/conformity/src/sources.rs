//! The sources the binary was built from, their fingerprints carved into it at compile time,
//! and their comparison with the fingerprints of the sources present: a binary older than its
//! sources gives no verdict (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md`, §15.7). The sources are those of the
//! package (its manifest, its code and its templates; its tests are not part of the binary), and
//! the reader of TOML it takes from the shared library of the benches ([`TOML_READER`]).
//!
//! The sources present are those of the list the check makes of the repository, ignored files
//! left out (`014-ce-que-le-code-de-lt4-conformite-en-rust-precise.md`, point 9), and read in its pass, once: a file of the system or of an
//! editor beside them (`.DS_Store`, `x.rs~`, `.x.rs.swp`) is no source.
//!
//! A source file added to the package and not listed here makes every binary refuse, a fresh
//! one included: the list follows the package, and a test says when it does not.

use conformity_check::layout::{MANIFEST, MARKDOWN_EXTENSION, RUST_FILE_SUFFIX, has_extension};
use conformity_check::{FileFingerprint, fingerprint};

/// The package, relative to the root of the repository, with its last `/`.
const PACKAGE: &str = "tools/conformity/";

/// The reader of TOML of the check, relative to the root of the repository: its verdicts on the
/// manifests rest on it, though its file is in the shared library of the benches.
const TOML_READER: &str = "bench/shared/src/toml_document.rs";

/// The folder of its code.
const CODE_FOLDER: &str = "src/";
/// The folder of its templates, and the extensions of a template.
const TEMPLATE_FOLDER: &str = "templates/";
const TEMPLATE_EXTENSIONS: &[&str] = &[MARKDOWN_EXTENSION, "txt"];

/// The source at `$path`, relative to the package (or to the root of the repository, `$path` then
/// a constant given after `at`), with the fingerprint of the bytes of `$file` when the binary was
/// built: a constant of its own each, so that no evaluation at compile time grows with the
/// package.
macro_rules! source {
    ($path:literal, $file:literal) => {
        source!(at concat!("tools/conformity/", $path), $file)
    };
    (at $path:expr, $file:literal) => {{
        const FINGERPRINT: u64 = fingerprint(include_bytes!($file));
        ($path, FINGERPRINT)
    }};
}

/// Each source, relative to the root of the repository, with the fingerprint of the bytes it had when the
/// binary was built.
const SOURCES: &[(&str, u64)] = &[
    source!(at TOML_READER, "../../../bench/shared/src/toml_document.rs"),
    source!("Cargo.toml", "../Cargo.toml"),
    source!("src/crate_map.rs", "crate_map.rs"),
    source!("src/layout.rs", "layout.rs"),
    source!("src/lib.rs", "lib.rs"),
    source!("src/main.rs", "main.rs"),
    source!("src/maintainer_rules.rs", "maintainer_rules.rs"),
    source!("src/repository.rs", "repository.rs"),
    source!("src/rust_source.rs", "rust_source.rs"),
    source!("src/sections/cited_points.rs", "sections/cited_points.rs"),
    source!("src/sections/clean_code.rs", "sections/clean_code.rs"),
    source!("src/sections/documentation.rs", "sections/documentation.rs"),
    source!("src/sections/gate.rs", "sections/gate.rs"),
    source!("src/sections/languages.rs", "sections/languages.rs"),
    source!("src/sections/mod.rs", "sections/mod.rs"),
    source!("src/sections/provenance.rs", "sections/provenance.rs"),
    source!("src/sections/structure.rs", "sections/structure.rs"),
    source!("src/sections/vocabulary.rs", "sections/vocabulary.rs"),
    source!("src/sources.rs", "sources.rs"),
    source!("src/text.rs", "text.rs"),
    source!("src/vocabulary_patterns.rs", "vocabulary_patterns.rs"),
    source!("src/words.rs", "words.rs"),
    source!("templates/crate-map.md", "../templates/crate-map.md"),
];

/// Whether the file at `path`, relative to the root of the repository, is a source of the
/// binary: the manifest of the package, a file of Rust under its code, a template under its
/// templates, never a hidden file; or the reader of TOML.
pub fn is_source(path: &str) -> bool {
    if path == TOML_READER {
        return true;
    }
    let Some(rest) = path.strip_prefix(PACKAGE) else {
        return false;
    };
    let hidden = rest
        .rsplit('/')
        .next()
        .is_some_and(|name| name.starts_with('.'));
    let code = rest.starts_with(CODE_FOLDER) && rest.ends_with(RUST_FILE_SUFFIX);
    let template = rest.starts_with(TEMPLATE_FOLDER)
        && TEMPLATE_EXTENSIONS
            .iter()
            .any(|extension| has_extension(rest, extension));
    rest == MANIFEST || (!hidden && (code || template))
}

/// The sources that differ between the binary and `present`, the fingerprints of the sources the
/// pass read: changed, added or gone, by path; empty when the binary is as fresh as its sources.
pub fn changed(present: &[FileFingerprint]) -> Vec<String> {
    let built = |path: &str| {
        SOURCES
            .iter()
            .find(|(source, _)| path == *source)
            .map(|(_, fingerprint)| *fingerprint)
    };
    let mut changed: Vec<String> = present
        .iter()
        .filter(|file| built(&file.path).is_none_or(|built| file.fingerprint != Some(built)))
        .map(|file| file.path.clone())
        .collect();
    changed.extend(
        SOURCES
            .iter()
            .filter(|(source, _)| !present.iter().any(|file| file.path == *source))
            .map(|(source, _)| format!("{source} gone")),
    );
    changed
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use conformity_check::{Section, Settings, check_and_fingerprint};

    use super::*;
    use crate::test_common::{git, write};
    use bench_runner::test_support::TestFolder;
    use bench_runner::test_support::repository_root as root;

    /// The fingerprints of the sources of the repository at `root`, from a pass that runs the
    /// one section that reads no text.
    fn present(root: &Path) -> Result<Vec<FileFingerprint>, String> {
        check_and_fingerprint(
            root,
            &[Section::Provenance],
            &Settings::default(),
            is_source,
        )
        .map(|report| report.fingerprints)
        .map_err(|error| error.to_string())
    }

    #[test]
    fn the_list_of_the_sources_follows_the_package() -> Result<(), String> {
        let listed: Vec<String> = SOURCES.iter().map(|(path, _)| (*path).to_owned()).collect();
        let present: Vec<String> = present(root())?.into_iter().map(|file| file.path).collect();
        assert_eq!(listed, present);
        // Sorted, as the pass gives them.
        let mut sorted = listed.clone();
        sorted.sort_unstable();
        assert_eq!(listed, sorted);
        Ok(())
    }

    #[test]
    fn a_binary_fresh_from_its_sources_concludes() -> Result<(), String> {
        assert_eq!(changed(&present(root())?), Vec::<String>::new());
        Ok(())
    }

    /// A repository of git, outside the repository, that holds a copy of the sources of the
    /// package and the list of the ignored files of the repository, none of them added: git lists
    /// them as files it would follow.
    fn copy_of_the_package(label: &str) -> Result<TestFolder, String> {
        let scratch = TestFolder::new(label);
        let copy = |path: &str| -> Result<(), String> {
            let target = scratch.join(path);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            fs::copy(root().join(path), target)
                .map(|_| ())
                .map_err(|error| format!("{path}: {error}"))
        };
        for (path, _) in SOURCES {
            copy(path)?;
        }
        copy(".gitignore")?;
        git(&scratch, &["init", "-q"])?;
        Ok(scratch)
    }

    /// The file at `path` of the package copied in `scratch`, written with `text`.
    fn write_in(scratch: &TestFolder, path: &str, text: &str) -> Result<(), String> {
        write(&scratch.join(PACKAGE).join(path), text)
    }

    /// The files of the system and of the editors beside the sources are no sources: a fresh
    /// binary still concludes (review of LT4, zone B, F2).
    #[test]
    fn stray_files_beside_the_sources_do_not_refuse() -> Result<(), String> {
        let scratch = copy_of_the_package("strays")?;
        for stray in [
            "src/.DS_Store",
            "src/text.rs~",
            "src/.text.rs.swp",
            "src/text.rs.bk",
            "templates/crate-map.md.orig",
            "templates/.notes.md",
        ] {
            write_in(&scratch, stray, "x")?;
        }
        assert_eq!(changed(&present(&scratch)?), Vec::<String>::new());
        Ok(())
    }

    #[test]
    fn a_binary_older_than_its_sources_refuses() -> Result<(), String> {
        let scratch = copy_of_the_package("sources")?;
        assert_eq!(changed(&present(&scratch)?), Vec::<String>::new());
        write_in(&scratch, "src/text.rs", "// changed\n")?;
        assert_eq!(
            changed(&present(&scratch)?),
            [format!("{PACKAGE}src/text.rs")]
        );
        // So does a change of the reader of TOML, outside the package.
        let reader = fs::read_to_string(root().join(TOML_READER)).map_err(|e| e.to_string())?;
        write(&scratch.join(TOML_READER), "// changed\n")?;
        assert!(changed(&present(&scratch)?).contains(&TOML_READER.to_owned()));
        write(&scratch.join(TOML_READER), &reader)?;
        write_in(&scratch, "src/added.rs", "// added\n")?;
        assert_eq!(
            changed(&present(&scratch)?),
            [
                format!("{PACKAGE}src/added.rs"),
                format!("{PACKAGE}src/text.rs")
            ]
        );
        fs::remove_file(scratch.join(PACKAGE).join("src/words.rs"))
            .map_err(|error| error.to_string())?;
        assert_eq!(
            changed(&present(&scratch)?),
            [
                format!("{PACKAGE}src/added.rs"),
                format!("{PACKAGE}src/text.rs"),
                format!("{PACKAGE}src/words.rs gone")
            ]
        );
        Ok(())
    }
}
