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

/// The lines of code of a file: its module of tests (`#[cfg(test)]` then `mod tests`) and its
/// comments left out.
fn code_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut all = text.lines().peekable();
    while let Some(line) = all.next() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("#[cfg(test)]")
            && all
                .peek()
                .is_some_and(|next| next.trim_start().starts_with("mod tests"))
        {
            break;
        }
        if trimmed.starts_with("//") {
            continue;
        }
        // A comment at the end of a line is left out too, never a `//` inside a string.
        lines.push(without_comment(line));
    }
    lines
}

/// `line` without its comment: what comes from a `//` outside a string.
fn without_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    let mut previous = ' ';
    for (at, c) in line.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
        } else if c == '/' && previous == '/' {
            return line.get(..at - 1).unwrap_or(line);
        }
        previous = c;
    }
    line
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

/// Whether `code` holds the word `pub` at `at`, unrestricted (`pub` then a space, never
/// `pub(crate)`), not inside another word.
fn public_at(code: &[char], at: usize) -> bool {
    let before = at
        .checked_sub(1)
        .and_then(|before| code.get(before))
        .is_none_or(|c| !(c.is_alphanumeric() || *c == '_'));
    before
        && code.get(at) == Some(&'p')
        && code.get(at + 1) == Some(&'u')
        && code.get(at + 2) == Some(&'b')
        && code.get(at + 3).is_some_and(|c| c.is_whitespace())
}

/// The public declarations of a file (`pub` without a restriction), each with its signature
/// up to its body or its end, at the depth of the declaration: parentheses, brackets and angle
/// brackets balanced, so that a signature over several lines, or with a `,` or a `{` inside
/// its types, is read whole. `->` and `=>` are no brackets, nor is any `<` or `>` after
/// the `=` of a `const` or a `static` (an expression: `<<`, `>>`, `<=`, `>=`); a string
/// is read whole. A `pub trait` and a `pub enum` are read with their body: the signatures of a
/// trait, the data of the variants.
fn public_signatures(lines: &[&str]) -> Vec<String> {
    let code: Vec<char> = lines.join("\n").chars().collect();
    let mut signatures = Vec::new();
    let mut at = 0;
    while at < code.len() {
        if !public_at(&code, at) {
            at += 1;
            continue;
        }
        let mut signature = String::new();
        let mut depth = 0_i32;
        let mut body = 0_i32;
        let mut in_string = false;
        let mut escaped = false;
        let mut expression = false;
        let mut end = at;
        while let Some(&c) = code.get(end) {
            let previous = end
                .checked_sub(1)
                .and_then(|before| code.get(before))
                .copied();
            let next = code.get(end + 1).copied();
            end += 1;
            signature.push(c);
            if in_string {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    in_string = false;
                }
                continue;
            }
            // An arrow is no bracket. In a type, `>>` closes two brackets; in an expression
            // (after the `=`), no `<` or `>` is a bracket: `<<`, `>>`, `<=` and `>=` included.
            let paired = matches!((previous, c), (Some('-' | '='), '>'));
            match c {
                '"' => in_string = true,
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                '<' if !paired && !expression => depth += 1,
                '>' if !paired && !expression => depth -= 1,
                '=' if depth == 0
                    && !matches!(next, Some('=' | '>'))
                    && !matches!(previous, Some('=' | '!' | '<' | '>')) =>
                {
                    expression = true;
                }
                _ => {}
            }
            if depth > 0 {
                continue;
            }
            let kind = words(&signature).nth(1).unwrap_or("");
            let whole_body = kind == "trait" || kind == "enum";
            match c {
                '{' if whole_body => body += 1,
                '{' if !expression => break,
                '}' if body > 1 => body -= 1,
                '}' if body == 1 => break,
                // The end of a field, or the last field of a structure.
                ',' | '}' if body == 0 && !expression => break,
                ';' if body == 0 => break,
                _ => {}
            }
        }
        signatures.push(signature);
        at = end;
    }
    signatures
}

#[test]
fn reader_reads_whole_signatures() {
    let text = "\
pub const MAX: u32 = 1 << 24;
pub const SITE: &str = \"https://example.org/a;b\"; // a comment: Stores
pub fn read<T: Into<u64>>(value: T, limit: u32) -> Result<Vec<u8>, ()> {
    value >= limit
}
pub trait Shape {
    fn area(&self) -> f64;
}
#[cfg(test)]
pub fn not_a_test_module() {}
#[cfg(test)]
mod tests {
    pub fn hidden() {}
}
";
    let lines = code_lines(text);
    let signatures = public_signatures(&lines);
    let names: Vec<Option<&str>> = signatures
        .iter()
        .map(|signature| words(signature).nth(2))
        .collect();
    assert_eq!(
        names,
        [
            Some("MAX"),
            Some("SITE"),
            Some("read"),
            Some("Shape"),
            Some("not_a_test_module")
        ]
    );
    let site = signatures.get(1).map_or("", String::as_str);
    assert!(site.contains("example.org/a;b") && !site.contains("Stores"));
    let read = signatures.get(2).map_or("", String::as_str);
    assert!(read.contains("Result<Vec<u8>, ()>") && read.ends_with('{'));
    let shape = signatures.get(3).map_or("", String::as_str);
    assert!(shape.contains("fn area"));
}

#[test]
fn reader_reads_the_rules_to_their_end() -> Result<(), Box<dyn std::error::Error>> {
    // Shifts and comparisons in the constants of the rules, read past them to the last item.
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/registry/rules.rs");
    let text = fs::read_to_string(path)?;
    let signatures = public_signatures(&code_lines(&text));
    let named = |name: &str| {
        signatures
            .iter()
            .any(|signature| words(signature).take(4).any(|word| word == name))
    };
    // The public items, after the constants (bounds read from declarations, a subtraction), to
    // the last method.
    for name in [
        "EcsFacts",
        "EcsRules",
        "with_rules",
        "chunk_target",
        "bounded",
    ] {
        assert!(named(name), "`{name}` not read");
    }
    // The defaults and bounds stay inside the crate: no public signature names them.
    for name in [
        "ENTITY_MAX_MAX",
        "L1D_UNKNOWN_BYTES",
        "LOG_RETAINED_TICKS_MAX",
        "chunk_target_bytes_rule",
        "log_max_bytes_rule",
    ] {
        assert!(!named(name), "`{name}` read as public");
    }
    Ok(())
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
