//! The gate of the storage (docs/design/ecs.md §10): no public signature of the crate names a
//! type of the storage, and the storage makes nothing public but the number of a chunk. What
//! the compiler's visibility does not check across modules of one crate, this reading of the
//! sources does.

use std::fs;
use std::path::{Path, PathBuf};

/// The one public type of `src/storage`.
const PUBLIC_STORAGE_TYPE: &str = "BlockIndex";

/// The kinds of items a declaration starts with.
const ITEM_KINDS: [&str; 6] = ["struct", "enum", "trait", "type", "fn", "union"];

/// Every Rust file under `dir`.
fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            rust_files(&path, out)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// The lines of code of a file: its tests and its comments left out.
fn code_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("#[cfg(test)]") {
            break;
        }
        let trimmed = line.trim_start();
        if !trimmed.starts_with("//") {
            lines.push(line);
        }
    }
    lines
}

/// The words of a piece of code.
fn words(code: &str) -> impl Iterator<Item = &str> {
    code.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
}

/// The names of the types declared in a file.
fn declared_types(lines: &[&str], out: &mut Vec<String>) {
    for line in lines {
        let mut tokens = words(line).peekable();
        while let Some(token) = tokens.next() {
            if ["struct", "enum", "trait", "type"].contains(&token)
                && let Some(name) = tokens.peek()
            {
                out.push((*name).to_owned());
            }
        }
    }
}

/// The public declarations of a file (`pub` without a restriction), each with its signature
/// up to its body or its end.
fn public_signatures(lines: &[&str]) -> Vec<String> {
    let mut signatures = Vec::new();
    let mut at = 0;
    while let Some(line) = lines.get(at) {
        let trimmed = line.trim_start();
        if trimmed.starts_with("pub ") {
            let mut signature = String::new();
            for part in lines.iter().skip(at) {
                signature.push_str(part);
                signature.push(' ');
                if part.contains('{')
                    || part.trim_end().ends_with(';')
                    || part.trim_end().ends_with(',')
                {
                    break;
                }
            }
            signatures.push(signature);
        }
        at += 1;
    }
    signatures
}

#[test]
fn public_api_names_no_storage_type() -> Result<(), Box<dyn std::error::Error>> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let storage = source.join("storage");
    let mut storage_files = Vec::new();
    rust_files(&storage, &mut storage_files)?;
    assert!(!storage_files.is_empty());
    let mut hidden = Vec::new();
    for file in &storage_files {
        let text = fs::read_to_string(file)?;
        let lines = code_lines(&text);
        declared_types(&lines, &mut hidden);
        // Nothing of the storage is public, but the number of a chunk.
        for signature in public_signatures(&lines) {
            let mut tokens = words(&signature).skip_while(|word| !ITEM_KINDS.contains(word));
            let named = tokens.nth(1);
            assert_eq!(
                named,
                Some(PUBLIC_STORAGE_TYPE),
                "{}: public outside the gate: {signature}",
                file.display()
            );
        }
    }
    hidden.retain(|name| name != PUBLIC_STORAGE_TYPE);
    assert!(hidden.iter().any(|name| name == "Stores"));
    let mut files = Vec::new();
    rust_files(&source, &mut files)?;
    let mut checked = 0;
    for file in files.iter().filter(|file| !file.starts_with(&storage)) {
        let text = fs::read_to_string(file)?;
        for signature in public_signatures(&code_lines(&text)) {
            checked += 1;
            if let Some(name) =
                words(&signature).find(|word| hidden.iter().any(|hidden| hidden == word))
            {
                return Err(format!(
                    "{}: a public signature names `{name}`, a type of the storage: {signature}",
                    file.display()
                )
                .into());
            }
        }
    }
    assert!(checked > 50, "{checked} public signatures read");
    Ok(())
}
