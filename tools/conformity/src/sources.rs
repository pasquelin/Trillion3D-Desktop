//! The sources the binary was built from, their fingerprints carved into it at compile time,
//! and their comparison with the fingerprints of the sources present: a binary older than its
//! sources gives no verdict (`docs/design/workspace.md`, §15.7). The sources are those of the
//! package: its manifest, its code and its templates; its tests are not part of the binary.
//!
//! The sources present are those of the list the check makes of the repository, ignored files
//! left out (amendment 15, point 9), and read in its pass, once: a file of the system or of an
//! editor beside them (`.DS_Store`, `x.rs~`, `.x.rs.swp`) is no source.
//!
//! A source file added to the package and not listed here makes every binary refuse, a fresh
//! one included: the list follows the package, and a test says when it does not.

use conformity_check::{FileFingerprint, fingerprint};

/// The package, relative to the root of the repository, with its last `/`.
const PACKAGE: &str = "tools/conformity/";

/// The manifest of the package, relative to it.
const MANIFEST: &str = "Cargo.toml";
/// The folder of its code, and the extension of a file of Rust.
const CODE_FOLDER: &str = "src/";
const RUST_EXTENSION: &str = ".rs";
/// The folder of its templates, and the extensions of a template.
const TEMPLATE_FOLDER: &str = "templates/";
const TEMPLATE_EXTENSIONS: [&str; 2] = [".md", ".txt"];

/// Each source, relative to the package, with the fingerprint of the bytes it had when the
/// binary was built.
const SOURCES: [(&str, u64); 25] = [
    ("Cargo.toml", fingerprint(include_bytes!("../Cargo.toml"))),
    (
        "src/crate_map.rs",
        fingerprint(include_bytes!("crate_map.rs")),
    ),
    ("src/lib.rs", fingerprint(include_bytes!("lib.rs"))),
    ("src/main.rs", fingerprint(include_bytes!("main.rs"))),
    (
        "src/maintainer_rules.rs",
        fingerprint(include_bytes!("maintainer_rules.rs")),
    ),
    (
        "src/repository.rs",
        fingerprint(include_bytes!("repository.rs")),
    ),
    (
        "src/rust_source.rs",
        fingerprint(include_bytes!("rust_source.rs")),
    ),
    (
        "src/sections/clean_code.rs",
        fingerprint(include_bytes!("sections/clean_code.rs")),
    ),
    (
        "src/sections/documentation.rs",
        fingerprint(include_bytes!("sections/documentation.rs")),
    ),
    (
        "src/sections/gate.rs",
        fingerprint(include_bytes!("sections/gate.rs")),
    ),
    (
        "src/sections/languages.rs",
        fingerprint(include_bytes!("sections/languages.rs")),
    ),
    (
        "src/sections/mod.rs",
        fingerprint(include_bytes!("sections/mod.rs")),
    ),
    (
        "src/sections/provenance.rs",
        fingerprint(include_bytes!("sections/provenance.rs")),
    ),
    (
        "src/sections/structure.rs",
        fingerprint(include_bytes!("sections/structure.rs")),
    ),
    (
        "src/sections/vocabulary.rs",
        fingerprint(include_bytes!("sections/vocabulary.rs")),
    ),
    ("src/sources.rs", fingerprint(include_bytes!("sources.rs"))),
    (
        "src/spec_index.rs",
        fingerprint(include_bytes!("spec_index.rs")),
    ),
    ("src/text.rs", fingerprint(include_bytes!("text.rs"))),
    (
        "src/toml_document.rs",
        fingerprint(include_bytes!("toml_document.rs")),
    ),
    (
        "src/vocabulary_patterns.rs",
        fingerprint(include_bytes!("vocabulary_patterns.rs")),
    ),
    ("src/words.rs", fingerprint(include_bytes!("words.rs"))),
    (
        "templates/crate-map.md",
        fingerprint(include_bytes!("../templates/crate-map.md")),
    ),
    (
        "templates/spec-head.md",
        fingerprint(include_bytes!("../templates/spec-head.md")),
    ),
    (
        "templates/spec-index.md",
        fingerprint(include_bytes!("../templates/spec-index.md")),
    ),
    (
        "templates/spec-order.txt",
        fingerprint(include_bytes!("../templates/spec-order.txt")),
    ),
];

/// Whether the file at `path`, relative to the root of the repository, is a source of the
/// binary: the manifest of the package, a file of Rust under its code, a template under its
/// templates; never a hidden file.
pub fn is_source(path: &str) -> bool {
    let Some(rest) = path.strip_prefix(PACKAGE) else {
        return false;
    };
    let hidden = rest
        .rsplit('/')
        .next()
        .is_some_and(|name| name.starts_with('.'));
    let code = rest.starts_with(CODE_FOLDER) && rest.ends_with(RUST_EXTENSION);
    let template = rest.starts_with(TEMPLATE_FOLDER)
        && TEMPLATE_EXTENSIONS
            .iter()
            .any(|extension| rest.ends_with(extension));
    rest == MANIFEST || (!hidden && (code || template))
}

/// The sources that differ between the binary and `present`, the fingerprints of the sources the
/// pass read: changed, added or gone, by path; empty when the binary is as fresh as its sources.
pub fn changed(present: &[FileFingerprint]) -> Vec<String> {
    let built = |path: &str| {
        SOURCES
            .iter()
            .find(|(source, _)| path.strip_prefix(PACKAGE) == Some(*source))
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
            .filter(|(source, _)| {
                !present
                    .iter()
                    .any(|file| file.path.strip_prefix(PACKAGE) == Some(*source))
            })
            .map(|(source, _)| format!("{PACKAGE}{source} gone")),
    );
    changed
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use conformity_check::{Section, check_and_fingerprint};

    use super::*;

    /// The root of the repository this package lies in.
    fn root() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
    }

    /// The fingerprints of the sources of the repository at `root`, from a pass that runs the
    /// one section that reads no text.
    fn present(root: &Path) -> Result<Vec<FileFingerprint>, String> {
        check_and_fingerprint(root, &[Section::Provenance], is_source)
            .map(|report| report.fingerprints)
            .map_err(|error| error.to_string())
    }

    #[test]
    fn the_list_of_the_sources_follows_the_package() -> Result<(), String> {
        let listed: Vec<String> = SOURCES
            .iter()
            .map(|(path, _)| format!("{PACKAGE}{path}"))
            .collect();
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

    /// A folder made a repository of git, outside the repository, gone with the value.
    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _removed = fs::remove_dir_all(&self.0).is_ok();
        }
    }

    /// A repository of git that holds a copy of the sources of the package and the list of the
    /// ignored files of the repository, none of them added: git lists them as files it would
    /// follow.
    fn copy_of_the_package(label: &str) -> Result<Scratch, String> {
        let folder =
            std::env::temp_dir().join(format!("t3dd-conformity-{label}-{}", std::process::id()));
        let _cleared = fs::remove_dir_all(&folder).is_ok();
        let scratch = Scratch(folder);
        let copy = |path: &str| -> Result<(), String> {
            let target = scratch.0.join(path);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            fs::copy(root().join(path), target)
                .map(|_| ())
                .map_err(|error| format!("{path}: {error}"))
        };
        for (path, _) in SOURCES {
            copy(&format!("{PACKAGE}{path}"))?;
        }
        copy(".gitignore")?;
        let made = Command::new("git")
            .arg("-C")
            .arg(&scratch.0)
            .env(
                "GIT_CONFIG_GLOBAL",
                scratch.0.join(".git-absent-configuration"),
            )
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args([
                "-c",
                "init.defaultBranch=main",
                "-c",
                "core.hooksPath=",
                "init",
                "-q",
            ])
            .status()
            .map_err(|error| error.to_string())?;
        if !made.success() {
            return Err("git init failed".to_owned());
        }
        Ok(scratch)
    }

    /// The file at `path` of the package copied in `scratch`, written with `bytes`.
    fn write(scratch: &Scratch, path: &str, bytes: &[u8]) -> Result<(), String> {
        fs::write(scratch.0.join(PACKAGE).join(path), bytes).map_err(|error| error.to_string())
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
            write(&scratch, stray, b"x")?;
        }
        assert_eq!(changed(&present(&scratch.0)?), Vec::<String>::new());
        Ok(())
    }

    #[test]
    fn a_binary_older_than_its_sources_refuses() -> Result<(), String> {
        let scratch = copy_of_the_package("sources")?;
        assert_eq!(changed(&present(&scratch.0)?), Vec::<String>::new());
        write(&scratch, "src/text.rs", b"// changed\n")?;
        assert_eq!(
            changed(&present(&scratch.0)?),
            [format!("{PACKAGE}src/text.rs")]
        );
        write(&scratch, "src/added.rs", b"// added\n")?;
        assert_eq!(
            changed(&present(&scratch.0)?),
            [
                format!("{PACKAGE}src/added.rs"),
                format!("{PACKAGE}src/text.rs")
            ]
        );
        fs::remove_file(scratch.0.join(PACKAGE).join("src/words.rs"))
            .map_err(|error| error.to_string())?;
        assert_eq!(
            changed(&present(&scratch.0)?),
            [
                format!("{PACKAGE}src/added.rs"),
                format!("{PACKAGE}src/text.rs"),
                format!("{PACKAGE}src/words.rs gone")
            ]
        );
        Ok(())
    }
}
