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

/// Whether `sign` can be part of a word of Rust.
fn in_word(sign: char) -> bool {
    sign.is_alphanumeric() || sign == '_'
}

/// The code `code` with its comments (of a line, of a block, nested) and the insides of its
/// strings and characters (raw or not) blanked: each sign a space, each line kept where it was,
/// so that neither a comment nor a string is read as code, and a `//` in a string hides nothing.
fn code_only(code: &str) -> String {
    let signs: Vec<char> = code.chars().collect();
    let mut out = String::with_capacity(code.len());
    let blank = |out: &mut String, sign: char| out.push(if sign == '\n' { '\n' } else { ' ' });
    let mut at = 0;
    while at < signs.len() {
        let sign = signs[at];
        let next = signs.get(at + 1).copied();
        if sign == '/' && next == Some('/') {
            while at < signs.len() && signs[at] != '\n' {
                blank(&mut out, signs[at]);
                at += 1;
            }
        } else if sign == '/' && next == Some('*') {
            let mut depth = 0;
            while at < signs.len() {
                let pair = (signs[at], signs.get(at + 1).copied());
                let width = match pair {
                    ('/', Some('*')) => {
                        depth += 1;
                        2
                    }
                    ('*', Some('/')) => {
                        depth -= 1;
                        2
                    }
                    _ => 1,
                };
                for _ in 0..width {
                    blank(&mut out, signs[at]);
                    at += 1;
                }
                if depth == 0 {
                    break;
                }
            }
        } else if sign == 'r' && !after_word_but_byte(&signs, at) && matches!(next, Some('"' | '#'))
        {
            // A raw string: `r`, its hashes, `"`, up to `"` and as many hashes.
            let hashes = signs[at + 1..]
                .iter()
                .take_while(|sign| **sign == '#')
                .count();
            if signs.get(at + 1 + hashes) != Some(&'"') {
                out.push(sign);
                at += 1;
                continue;
            }
            for sign in &signs[at..at + 2 + hashes] {
                out.push(*sign);
            }
            at += 2 + hashes;
            while at < signs.len() {
                let closes = signs[at] == '"'
                    && signs[at + 1..]
                        .iter()
                        .take(hashes)
                        .filter(|sign| **sign == '#')
                        .count()
                        == hashes;
                if closes {
                    for sign in &signs[at..at + 1 + hashes] {
                        out.push(*sign);
                    }
                    at += 1 + hashes;
                    break;
                }
                blank(&mut out, signs[at]);
                at += 1;
            }
        } else if sign == '"' {
            out.push(sign);
            at += 1;
            while at < signs.len() && signs[at] != '"' {
                let width = if signs[at] == '\\' { 2 } else { 1 };
                for sign in signs.iter().skip(at).take(width) {
                    blank(&mut out, *sign);
                }
                at += width;
            }
            if at < signs.len() {
                out.push('"');
                at += 1;
            }
        } else if sign == '\'' && !after_word_but_byte(&signs, at) {
            // A character (`'a'`, `'\n'`, `'\''`, `'\u{2026}'`, `b'"'`), or a lifetime, left as
            // it is. Escaped, it closes past the sign escaped.
            let end = if next == Some('\\') {
                signs
                    .get(at + 3..)
                    .and_then(|rest| rest.iter().position(|sign| *sign == '\''))
                    .map(|end| at + 3 + end)
            } else {
                (signs.get(at + 2) == Some(&'\'')).then_some(at + 2)
            };
            let Some(end) = end else {
                out.push(sign);
                at += 1;
                continue;
            };
            out.push('\'');
            for sign in &signs[at + 1..end] {
                blank(&mut out, *sign);
            }
            out.push('\'');
            at = end + 1;
        } else {
            out.push(sign);
            at += 1;
        }
    }
    out
}

/// Whether the sign at `at` follows a word, other than the `b` or the `c` of a string of bytes or
/// of C (`br"`, `cr"`, `b'`).
fn after_word_but_byte(signs: &[char], at: usize) -> bool {
    match at.checked_sub(1).map(|before| signs[before]) {
        Some('b' | 'c') => at >= 2 && in_word(signs[at - 2]),
        Some(before) => in_word(before),
        None => false,
    }
}

/// The faults of the code `code` of one file, an `impl` block counted only for a type of
/// `public`, and a blanket `impl` (of a trait for every type of a parameter) only for a trait of
/// `public`: each its line and what it is.
fn faults(code: &str, public: &[String]) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let text = code_only(code);
    let line_of = |at: usize| text[..at].matches('\n').count() + 1;
    for (at, _) in text.match_indices("pub ") {
        // `pub(crate)` and the like never match `pub `; a word that ends in `pub` is no keyword.
        if text[..at].chars().next_back().is_some_and(in_word) {
            continue;
        }
        let rest = text[at + "pub ".len()..].trim_start_matches("const ");
        for keyword in ["fn ", "struct ", "enum ", "trait ", "type "] {
            let Some(item) = rest.strip_prefix(keyword) else {
                continue;
            };
            let name_end = item.find(|sign: char| !in_word(sign)).unwrap_or(item.len());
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
        let mut parts = head.rsplitn(2, " for ");
        let of = parts.next().unwrap_or(head).trim();
        let name = of.split(['<', ' ']).next().unwrap_or_default();
        if public.iter().any(|public| public == name) {
            found.push((line_of(at), format!("an impl block of {name} is generic")));
            continue;
        }
        // A blanket impl: of a trait for a type written with a parameter of the block itself
        // (`T`, `&T`, `Box<T>`, `[T]`, `*const T`), so for every type.
        let names: Vec<&str> = params
            .split(',')
            .map(|param| {
                let param = param.split(':').next().unwrap_or_default().trim();
                param.strip_prefix("const ").unwrap_or(param).trim()
            })
            .collect();
        let blanket = of
            .split(|sign: char| !in_word(sign))
            .any(|word| names.contains(&word));
        let trait_name = parts
            .next()
            .map(|of_trait| of_trait.trim().split(['<', ' ']).next().unwrap_or_default());
        if let Some(trait_name) = trait_name.filter(|_| blanket)
            && public.iter().any(|public| public == trait_name)
        {
            found.push((
                line_of(at),
                format!("a blanket impl of {trait_name} is generic"),
            ));
        }
    }
    found
}

/// The names of the structures, enumerations and traits written `pub` in `code`.
fn public_types(code: &str) -> Vec<String> {
    code_only(code)
        .lines()
        .filter_map(|line| {
            let line = line.trim_start();
            line.strip_prefix("pub struct ")
                .or_else(|| line.strip_prefix("pub enum "))
                .or_else(|| line.strip_prefix("pub trait "))
        })
        .map(|rest| {
            let end = rest.find(|sign: char| !in_word(sign)).unwrap_or(rest.len());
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
                // pub fn h<T>() {}\n\
                const URL: &str = \"http://pub fn i<T>()\"; pub fn j<T>() {}\n\
                /* pub fn k<T>() {} /* nested */ pub fn l<T>() {} */\n\
                pub fn m<T>() {} /* a comment */\n\
                const S: &str = r#\"pub fn n<T>() \"// \"#; pub fn o<T>() {}\n\
                const C: char = '\"'; pub fn p<T>() {}\n\
                impl<T: Copy> Lines for T {}\n\
                impl<T> Private for T {}\n\
                const B: u8 = b'\"'; pub fn q<T>() {}\n\
                const Q: [char; 2] = ['\\'','\"']; pub fn r<T>() {}\n\
                const CR: &CStr = cr#\"pub fn s<T>() \" \"#; pub fn t<T>() {}\n\
                impl<T: Copy> Lines for &T {}\n\
                impl<T> Lines for Box<T> {}\n\
                impl<T> Lines for [T] {}\n\
                impl<T> Lines for *const T {}\n\
                impl<T> Private for Box<T> {}\n";
    let public = [String::from("E"), String::from("Lines")];
    let mut lines: Vec<usize> = faults(code, &public)
        .into_iter()
        .map(|(line, _)| line)
        .collect();
    lines.sort_unstable();
    assert_eq!(
        lines,
        [
            1, 2, 3, 4, 5, 6, 11, 13, 14, 15, 16, 18, 19, 20, 21, 22, 23, 24
        ]
    );
    assert_eq!(
        public_types("pub struct E<T>(T);\nstruct F;\npub trait G {}\n// pub enum H {}\n"),
        ["E", "G"]
    );
}
