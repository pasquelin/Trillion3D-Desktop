//! The public surface of the crate holds no generic (docs/design/editeur.md §3.2, D14): no
//! function, method, type or trait written `pub` takes a parameter of type or of constant, nor
//! an `impl Trait`, and no `impl` block of a type takes one. What another crate gives a control
//! is a `&dyn` trait, a slice or a concrete type, so that no code of the controls is compiled
//! again in the crate that calls them. Read from the sources: the crate's own files, the files of
//! tests left out.

use std::path::{Path, PathBuf};

/// The files of the crate that hold only tests, by the end of their name.
const TEST_FILES: &[&str] = &["tests.rs", "test_kit.rs"];

/// Every file of Rust under `folder`, the files of tests left out.
pub(crate) fn sources(folder: &Path, into: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        panic!("the folder {} reads", folder.display());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, into);
        } else if path.extension().is_some_and(|extension| extension == "rs")
            && !TEST_FILES
                .iter()
                .any(|end| path.to_string_lossy().ends_with(end))
        {
            into.push(path);
        }
    }
}

/// Whether the parameters written between `<` and `>`, `params`, hold one that is not a
/// lifetime.
fn holds_a_type(params: &str) -> bool {
    params
        .split(',')
        .map(str::trim)
        .any(|param| !param.is_empty() && !param.starts_with('\''))
}

/// The parameters between the `<` at the start of `rest` and its matching `>`, if it starts so.
fn parameters(rest: &str) -> Option<&str> {
    let inner = rest.strip_prefix('<')?;
    let mut depth = 1;
    for (at, sign) in inner.char_indices() {
        match sign {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&inner[..at]);
                }
            }
            _ => {}
        }
    }
    None
}

/// The faults of the code `code` of one file, an `impl` block counted only for a type of
/// `public`: each its line and what it is.
fn faults(code: &str, public: &[String]) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    // The code without its comments, line by line: a line's comment never hides code after it.
    let lines: Vec<&str> = code
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default())
        .collect();
    let text = lines.join("\n");
    let line_of = |at: usize| text[..at].matches('\n').count() + 1;
    for (at, _) in text.match_indices("pub ") {
        // `pub(crate)` and the like never match `pub `; a word that ends in `pub` is no keyword.
        if text[..at]
            .chars()
            .next_back()
            .is_some_and(|before| before.is_alphanumeric() || before == '_')
        {
            continue;
        }
        let rest = text[at + "pub ".len()..].trim_start_matches("const ");
        for keyword in ["fn ", "struct ", "enum ", "trait ", "type "] {
            let Some(item) = rest.strip_prefix(keyword) else {
                continue;
            };
            let name_end = item
                .find(|sign: char| !(sign.is_alphanumeric() || sign == '_'))
                .unwrap_or(item.len());
            let after_name = &item[name_end..];
            if parameters(after_name).is_some_and(holds_a_type) {
                found.push((
                    line_of(at),
                    format!("{keyword}{} is generic", &item[..name_end]),
                ));
            }
            if keyword == "fn " {
                let signature = after_name.split(['{', ';']).next().unwrap_or_default();
                if signature.contains("impl ") {
                    found.push((
                        line_of(at),
                        format!("fn {} takes or gives an impl Trait", &item[..name_end]),
                    ));
                }
            }
        }
    }
    for (at, _) in text.match_indices("impl<") {
        let rest = &text[at + "impl".len()..];
        let Some(params) = parameters(rest).filter(|params| holds_a_type(params)) else {
            continue;
        };
        // The type the block is of: the last word before its `{`, past a trait it implements.
        let head = rest[params.len() + 2..]
            .split('{')
            .next()
            .unwrap_or_default();
        let of = head.rsplit(" for ").next().unwrap_or(head).trim();
        let name = of.split(['<', ' ']).next().unwrap_or_default();
        if public.iter().any(|public| public == name) {
            found.push((line_of(at), format!("an impl block of {name} is generic")));
        }
    }
    found
}

/// The names of the structures and enumerations written `pub` in `code`.
fn public_types(code: &str) -> Vec<String> {
    code.lines()
        .filter_map(|line| {
            let line = line.trim_start();
            line.strip_prefix("pub struct ")
                .or_else(|| line.strip_prefix("pub enum "))
        })
        .map(|rest| {
            let end = rest
                .find(|sign: char| !(sign.is_alphanumeric() || sign == '_'))
                .unwrap_or(rest.len());
            String::from(&rest[..end])
        })
        .collect()
}

#[test]
fn the_public_surface_holds_no_generic() {
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    files.sort();
    assert!(files.len() > 1, "the sources are read");
    let mut codes = Vec::new();
    for file in &files {
        let Ok(code) = std::fs::read_to_string(file) else {
            panic!("{} reads", file.display());
        };
        codes.push((file, code));
    }
    let public: Vec<String> = codes
        .iter()
        .flat_map(|(_, code)| public_types(code))
        .collect();
    let mut all = Vec::new();
    for (file, code) in &codes {
        for (line, fault) in faults(code, &public) {
            all.push(format!("{}:{line}: {fault}", file.display()));
        }
    }
    assert!(all.is_empty(), "{}", all.join("\n"));
}

#[test]
fn the_reading_finds_each_kind_of_generic() {
    let code = "pub fn a<T: Copy>(t: T) {}\n\
                pub fn b(f: impl Fn()) {}\n\
                pub fn c() -> impl Iterator<Item = u8> { 0..1 }\n\
                pub struct D<const N: usize>;\n\
                impl<T> E<T> {}\n\
                impl<T: Copy> Lines for E<T> {}\n\
                impl<T> Hidden<T> {}\n\
                pub(crate) fn f<T>(t: T) {}\n\
                pub fn g<'a>(x: &'a dyn Fn()) {}\n\
                // pub fn h<T>() {}\n";
    let public = [String::from("E")];
    let lines: Vec<usize> = faults(code, &public)
        .into_iter()
        .map(|(line, _)| line)
        .collect();
    assert_eq!(lines, [1, 2, 3, 4, 5, 6]);
    assert_eq!(public_types("pub struct E<T>(T);\nstruct F;\n"), ["E"]);
}
