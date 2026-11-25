//! The sources the binary was built from, carved into it, and the comparison of their
//! fingerprint with that of the sources present: a binary older than its sources gives no
//! verdict (`docs/design/workspace.md`, §15.7). The sources are those of the package: its
//! manifest, its code and its templates; its tests are not part of the binary.
//!
//! A source file added to the package and not listed here makes every binary refuse, a fresh
//! one included: the list follows the package, and a test says when it does not.

use std::fs;
use std::path::Path;

/// The package, relative to the root of the repository.
const PACKAGE: &str = "tools/conformity";

/// The folders of the package whose files are sources, relative to it.
const SOURCE_FOLDERS: [&str; 2] = ["src", "templates"];

/// Each source, relative to the package, with the bytes it had when the binary was built.
const SOURCES: [(&str, &[u8]); 25] = [
    ("Cargo.toml", include_bytes!("../Cargo.toml")),
    ("src/crate_map.rs", include_bytes!("crate_map.rs")),
    ("src/lib.rs", include_bytes!("lib.rs")),
    ("src/main.rs", include_bytes!("main.rs")),
    (
        "src/maintainer_rules.rs",
        include_bytes!("maintainer_rules.rs"),
    ),
    ("src/repository.rs", include_bytes!("repository.rs")),
    ("src/rust_source.rs", include_bytes!("rust_source.rs")),
    (
        "src/sections/clean_code.rs",
        include_bytes!("sections/clean_code.rs"),
    ),
    (
        "src/sections/documentation.rs",
        include_bytes!("sections/documentation.rs"),
    ),
    ("src/sections/gate.rs", include_bytes!("sections/gate.rs")),
    (
        "src/sections/languages.rs",
        include_bytes!("sections/languages.rs"),
    ),
    ("src/sections/mod.rs", include_bytes!("sections/mod.rs")),
    (
        "src/sections/provenance.rs",
        include_bytes!("sections/provenance.rs"),
    ),
    (
        "src/sections/structure.rs",
        include_bytes!("sections/structure.rs"),
    ),
    (
        "src/sections/vocabulary.rs",
        include_bytes!("sections/vocabulary.rs"),
    ),
    ("src/sources.rs", include_bytes!("sources.rs")),
    ("src/spec_index.rs", include_bytes!("spec_index.rs")),
    ("src/text.rs", include_bytes!("text.rs")),
    ("src/toml_document.rs", include_bytes!("toml_document.rs")),
    (
        "src/vocabulary_patterns.rs",
        include_bytes!("vocabulary_patterns.rs"),
    ),
    ("src/words.rs", include_bytes!("words.rs")),
    (
        "templates/crate-map.md",
        include_bytes!("../templates/crate-map.md"),
    ),
    (
        "templates/spec-head.md",
        include_bytes!("../templates/spec-head.md"),
    ),
    (
        "templates/spec-index.md",
        include_bytes!("../templates/spec-index.md"),
    ),
    (
        "templates/spec-order.txt",
        include_bytes!("../templates/spec-order.txt"),
    ),
];

/// The fingerprint of a set of sources: FNV-1a over each path and its bytes, in the order of
/// the paths. The offset basis and the prime are those of the 64-bit variant.
fn fingerprint<'s>(sources: impl Iterator<Item = (&'s str, &'s [u8])>) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = OFFSET_BASIS;
    let mut take = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(PRIME);
        }
    };
    for (path, bytes) in sources {
        take(path.as_bytes());
        take(&[0]);
        take(&u64::try_from(bytes.len()).unwrap_or(u64::MAX).to_le_bytes());
        take(bytes);
    }
    hash
}

/// The sources of the package present under `root`, relative to the package, sorted, with
/// their bytes; a file that cannot be read has none.
fn present(root: &Path) -> Vec<(String, Option<Vec<u8>>)> {
    let package = root.join(PACKAGE);
    let mut found = vec![(
        "Cargo.toml".to_owned(),
        fs::read(package.join("Cargo.toml")).ok(),
    )];
    let mut pending: Vec<String> = SOURCE_FOLDERS
        .iter()
        .map(|folder| (*folder).to_owned())
        .collect();
    while let Some(folder) = pending.pop() {
        let Ok(entries) = fs::read_dir(package.join(&folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = format!("{folder}/{name}");
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => pending.push(path),
                Ok(kind) if kind.is_file() => {
                    let bytes = fs::read(entry.path()).ok();
                    found.push((path, bytes));
                }
                _ => {}
            }
        }
    }
    found.sort();
    found
}

/// The sources that differ between the binary and the package under `root`: changed, added
/// or gone, by path; empty when the binary is as fresh as its sources.
pub fn changed(root: &Path) -> Vec<String> {
    let present = present(root);
    let built = fingerprint(SOURCES.iter().copied());
    let now = fingerprint(
        present
            .iter()
            .map(|(path, bytes)| (path.as_str(), bytes.as_deref().unwrap_or_default())),
    );
    if built == now && present.len() == SOURCES.len() {
        return Vec::new();
    }
    let mut changed: Vec<String> = present
        .iter()
        .filter(|(path, bytes)| {
            SOURCES
                .iter()
                .find(|(built, _)| built == path)
                .is_none_or(|(_, built)| bytes.as_deref() != Some(*built))
        })
        .map(|(path, _)| format!("{PACKAGE}/{path}"))
        .collect();
    changed.extend(
        SOURCES
            .iter()
            .filter(|(built, _)| !present.iter().any(|(path, _)| path == built))
            .map(|(built, _)| format!("{PACKAGE}/{built} gone")),
    );
    if changed.is_empty() {
        changed.push(format!("{PACKAGE}: its fingerprint differs"));
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The root of the repository this package lies in.
    fn root() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
    }

    #[test]
    fn the_list_of_the_sources_follows_the_package() {
        let listed: Vec<&str> = SOURCES.iter().map(|(path, _)| *path).collect();
        let present: Vec<String> = present(root()).into_iter().map(|(path, _)| path).collect();
        assert_eq!(listed, present);
        // Sorted, as the comparison reads them.
        let mut sorted = listed.clone();
        sorted.sort_unstable();
        assert_eq!(listed, sorted);
    }

    #[test]
    fn a_binary_fresh_from_its_sources_concludes() {
        assert_eq!(changed(root()), Vec::<String>::new());
    }

    #[test]
    fn a_binary_older_than_its_sources_refuses() -> std::io::Result<()> {
        let folder =
            std::env::temp_dir().join(format!("t3dd-conformity-sources-{}", std::process::id()));
        let package = folder.join(PACKAGE);
        for (path, bytes) in SOURCES {
            let file = package.join(path);
            if let Some(parent) = file.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(file, bytes)?;
        }
        let fresh = changed(&folder);
        fs::write(package.join("src/text.rs"), b"// changed\n")?;
        let edited = changed(&folder);
        fs::write(package.join("src/added.rs"), b"// added\n")?;
        let added = changed(&folder);
        fs::remove_dir_all(&folder)?;
        assert_eq!(fresh, Vec::<String>::new());
        assert_eq!(edited, [format!("{PACKAGE}/src/text.rs")]);
        assert_eq!(
            added,
            [
                format!("{PACKAGE}/src/added.rs"),
                format!("{PACKAGE}/src/text.rs")
            ]
        );
        Ok(())
    }
}
