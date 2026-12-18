//! What the tests of the format and of the migration share: the golden files and, with the
//! engine, the test types, their migration steps, a sink of records and a reading.
//!
//! The aids that read a document (`read_context`, `read_document`, `open_document`...) are those
//! of the crate, taken from `t3dd_scene::test_support` where a test uses them. The other files
//! beside this one are not modules of `common`: each test file that uses one takes it by its path
//! (`#[path = "common/prepared.rs"] mod prepared;`). A test file builds as a crate of its own,
//! where an item it never uses is a warning; declared here, they would be in every test file, used
//! or not.

#[cfg(feature = "engine")]
pub mod types;

/// The golden files under `tests/golden/<dir>`, at any depth, sorted by path.
pub fn golden(dir: &str) -> Result<Vec<(std::path::PathBuf, String)>, std::io::Error> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(dir);
    t3dd_base::test_support::files_ending_in(&root, "toml")?
        .into_iter()
        .map(|path| std::fs::read_to_string(&path).map(|text| (path, text)))
        .collect()
}
