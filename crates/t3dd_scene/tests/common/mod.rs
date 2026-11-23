//! What the tests of the format and of the migration share: the golden files and, with the
//! engine, the test types, their migration steps, a sink of records and a reading.

#[cfg(feature = "engine")]
pub mod types;

/// The golden files under `tests/golden/<dir>`, at any depth, sorted by path.
pub fn golden(dir: &str) -> Result<Vec<(std::path::PathBuf, String)>, std::io::Error> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(dir);
    let mut found = Vec::new();
    let mut directories = vec![root];
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(&directory)? {
            let path = entry?.path();
            if path.is_dir() {
                directories.push(path);
            } else if path
                .extension()
                .is_some_and(|extension| extension == "toml")
            {
                let text = std::fs::read_to_string(&path)?;
                found.push((path, text));
            }
        }
    }
    found.sort();
    Ok(found)
}
