//! Under the `deterministic` feature, no fused multiply-add may run: one rounds once with a
//! fused instruction and twice without, so its last bit depends on whether the machine has
//! the instruction. The crate calls none at all, in any build: this test reads its whole
//! source, sub-folders included, and refuses any call by name.
//!
//! It is a reading of the text: it cannot see a fusion made inside a library or chosen by
//! the compiler. The library operations that fuse on some machines are replaced, under the
//! option, by the crate's own scalar code; the cross product and the inverse are compared bit
//! for bit with their formula on every architecture (`deterministic_fixed_order`). The full
//! guarantee comes from `deterministic_values_match_fixture`, whose values, written on
//! aarch64, the continuous integration compares bit for bit on x86-64.

use std::error::Error;
use std::path::{Path, PathBuf};

type TestResult = Result<(), Box<dyn Error>>;

/// The names of the fused operations of the standard library and of the packed types.
const FUSED: [&str; 6] = [
    "mul_add",
    "mul_sub",
    "mul_neg_add",
    "mul_neg_sub",
    "fma",
    "fmaf",
];

/// Whether `word` appears in `code` as a whole identifier.
fn names(code: &str, word: &str) -> bool {
    let is_identifier = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(word).any(|(at, _)| {
        let before = code[..at].chars().next_back();
        let after = code[at + word.len()..].chars().next();
        !before.is_some_and(is_identifier) && !after.is_some_and(is_identifier)
    })
}

/// Every Rust file under `folder`, sub-folders included.
fn rust_files(folder: &Path, found: &mut Vec<PathBuf>) -> Result<(), Box<dyn Error>> {
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            rust_files(&path, found)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            found.push(path);
        }
    }
    Ok(())
}

#[test]
fn deterministic_has_no_mul_add() -> TestResult {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut paths = Vec::new();
    rust_files(&source, &mut paths)?;
    let mut files = 0;
    for path in paths {
        let text = std::fs::read_to_string(&path)?;
        for (number, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            for word in FUSED {
                assert!(
                    !names(code, word),
                    "{}:{}: `{word}` is a fused multiply-add",
                    path.display(),
                    number + 1
                );
            }
        }
        files += 1;
    }
    assert!(files > 0, "no source read in {}", source.display());
    assert!(names("x.mul_add(a, b)", "mul_add"));
    assert!(!names("let information = 1;", "fma"));
    Ok(())
}
