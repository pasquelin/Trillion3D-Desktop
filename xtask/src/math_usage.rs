//! `dev.math_usage.measure`: which public elements of the maths crate each crate of the engine
//! names, and which no crate names (docs/design/core.md §3.11.4 and §9; docs/design/workspace.md
//! §15.8).
//!
//! The interface of the maths crate grows on demand: a method exists only once a crate needs
//! it. This reading follows that: per crate of the engine that depends on the maths crate, the
//! public elements of the maths crate it names (types, functions, methods, constants), and the
//! public elements no crate names, which are candidates for removal. A record for the report of
//! a work package, with no threshold and no step.
//!
//! It is a reading of the text, as `dev.math_api.check` is: the public elements are the items
//! marked `pub` in the source of the maths crate (a method as `Type::method`, an associated
//! constant as `Type::NAME`), and a crate names an element when its source holds the
//! identifier of the element's last part, outside comments and literals. A method named
//! like a method of another type is counted as named: the reading may find an element named
//! that is not, never the reverse.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use syn::{ImplItem, Item};

use crate::crate_graph::manifest::{self, Package};
use crate::error::{Error, Result};
use crate::math_api::{MATH_SOURCE, for_tests, parse_rust_file, public, rust_files};

/// The name of the maths crate.
const MATH_CRATE: &str = "t3dd_math";

/// The folder of the crates of the engine, relative to the root of the workspace.
const ENGINE_CRATES: &str = "crates";

/// What one crate names of the maths crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrateUsage {
    /// The crate.
    pub name: String,
    /// The public elements of the maths crate it names, sorted.
    pub named: Vec<String>,
}

/// What the reading found.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MathUsage {
    /// The public elements of the maths crate, sorted.
    pub elements: Vec<String>,
    /// Per crate of the engine that depends on the maths crate, what it names; sorted by name.
    pub crates: Vec<CrateUsage>,
    /// The public elements no crate names, sorted.
    pub unnamed: Vec<String>,
}

/// Reads the workspace that contains `directory`.
pub fn measure(directory: &Path) -> Result<MathUsage> {
    let (workspace, packages) = manifest::read_workspace(directory)?;
    let root = workspace.root.as_path();
    let elements = public_elements(&root.join(MATH_SOURCE))?;
    let mut usage = MathUsage {
        elements: elements.iter().cloned().collect(),
        ..MathUsage::default()
    };
    let engine = root.join(ENGINE_CRATES);
    let mut named_by_any = BTreeSet::new();
    for package in packages.iter().filter(|package| depends_on_maths(package)) {
        let Some(folder) = package.manifest.parent() else {
            continue;
        };
        if !folder.starts_with(&engine) {
            continue;
        }
        let mut identifiers = BTreeSet::new();
        for file in rust_files(folder)? {
            let text = fs::read_to_string(&file).map_err(Error::io("read", &file))?;
            identifiers.extend(identifiers_of(&text));
        }
        let named: Vec<String> = elements
            .iter()
            .filter(|element| identifiers.contains(last_part(element)))
            .cloned()
            .collect();
        named_by_any.extend(named.iter().cloned());
        usage.crates.push(CrateUsage {
            name: package.name.clone(),
            named,
        });
    }
    usage.unnamed = elements
        .into_iter()
        .filter(|element| !named_by_any.contains(element))
        .collect();
    Ok(usage)
}

/// Whether a member depends on the maths crate, in any kind of dependency.
fn depends_on_maths(package: &Package) -> bool {
    package.name != MATH_CRATE
        && package
            .dependencies
            .iter()
            .any(|dependency| dependency.name == MATH_CRATE)
}

/// The last part of an element: the identifier a crate writes to name it.
fn last_part(element: &str) -> &str {
    element.rsplit("::").next().unwrap_or(element)
}

/// The public elements of the source under `source`.
pub fn public_elements(source: &Path) -> Result<BTreeSet<String>> {
    let mut elements = BTreeSet::new();
    for file in rust_files(source)? {
        collect(&parse_rust_file(&file)?.items, &mut elements);
    }
    Ok(elements)
}

/// The type an implementation is for, by its last name.
fn implemented_type(implementation: &syn::ItemImpl) -> Option<String> {
    match implementation.self_ty.as_ref() {
        syn::Type::Path(path) => path
            .path
            .segments
            .last()
            .map(|segment| segment.ident.to_string()),
        _ => None,
    }
}

/// Collects the public elements of `items`.
fn collect(items: &[Item], elements: &mut BTreeSet<String>) {
    for item in items {
        let (name, visibility, attributes) = match item {
            Item::Struct(item) => (item.ident.to_string(), &item.vis, &item.attrs),
            Item::Enum(item) => (item.ident.to_string(), &item.vis, &item.attrs),
            Item::Trait(item) => (item.ident.to_string(), &item.vis, &item.attrs),
            Item::Type(item) => (item.ident.to_string(), &item.vis, &item.attrs),
            Item::Fn(item) => (item.sig.ident.to_string(), &item.vis, &item.attrs),
            Item::Const(item) => (item.ident.to_string(), &item.vis, &item.attrs),
            Item::Static(item) => (item.ident.to_string(), &item.vis, &item.attrs),
            Item::Mod(module) => {
                if !for_tests(&module.attrs)
                    && let Some((_, items)) = &module.content
                {
                    collect(items, elements);
                }
                continue;
            }
            Item::Impl(implementation) => {
                if implementation.trait_.is_none()
                    && !for_tests(&implementation.attrs)
                    && let Some(owner) = implemented_type(implementation)
                {
                    for inner in &implementation.items {
                        match inner {
                            ImplItem::Fn(method)
                                if public(&method.vis) && !for_tests(&method.attrs) =>
                            {
                                elements.insert(format!("{owner}::{}", method.sig.ident));
                            }
                            ImplItem::Const(constant) if public(&constant.vis) => {
                                elements.insert(format!("{owner}::{}", constant.ident));
                            }
                            _ => {}
                        }
                    }
                }
                continue;
            }
            _ => continue,
        };
        if public(visibility) && !for_tests(attributes) {
            elements.insert(name);
        }
    }
}

/// The identifiers of a source text, outside comments, strings and characters: a lexical
/// reading, enough to tell which names a crate writes.
pub fn identifiers_of(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let characters: Vec<char> = text.chars().collect();
    let mut index = 0;
    let at = |index: usize| characters.get(index).copied();
    while let Some(character) = at(index) {
        match character {
            '/' if at(index + 1) == Some('/') => {
                while at(index).is_some_and(|character| character != '\n') {
                    index += 1;
                }
            }
            '/' if at(index + 1) == Some('*') => {
                let mut depth = 0_usize;
                while let Some(character) = at(index) {
                    if character == '/' && at(index + 1) == Some('*') {
                        depth += 1;
                        index += 2;
                    } else if character == '*' && at(index + 1) == Some('/') {
                        depth -= 1;
                        index += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        index += 1;
                    }
                }
            }
            '"' => index = after_string(&characters, index + 1),
            '\'' => index = after_quote(&characters, index),
            'r' | 'b' | 'c' if starts_literal(&characters, index) => {
                index = after_prefixed_literal(&characters, index);
            }
            character if character.is_ascii_digit() => {
                while at(index)
                    .is_some_and(|character| character.is_alphanumeric() || character == '_')
                {
                    index += 1;
                }
            }
            character if character.is_alphabetic() || character == '_' => {
                let start = index;
                while at(index)
                    .is_some_and(|character| character.is_alphanumeric() || character == '_')
                {
                    index += 1;
                }
                found.insert(characters[start..index].iter().collect());
            }
            _ => index += 1,
        }
    }
    found
}

/// Whether a literal with a prefix starts at `index`: `r"`, `r#`, `b"`, `b'`, `br`, `c"`,
/// `cr`; a raw identifier (`r#name`) is not one.
fn starts_literal(characters: &[char], index: usize) -> bool {
    let next = characters.get(index + 1).copied();
    let after = characters.get(index + 2).copied();
    match (characters[index], next) {
        (_, Some('"')) => true,
        ('b', Some('\'')) => true,
        ('r', Some('#')) => after.is_some_and(|character| character == '"' || character == '#'),
        ('b' | 'c', Some('r')) => {
            after.is_some_and(|character| character == '"' || character == '#')
        }
        _ => false,
    }
}

/// The index after a literal with a prefix that starts at `index`.
fn after_prefixed_literal(characters: &[char], mut index: usize) -> usize {
    // The prefix: `b`, `c`, then `r` for a raw literal.
    if matches!(characters[index], 'b' | 'c') {
        index += 1;
    }
    if characters.get(index) == Some(&'\'') {
        return after_quote(characters, index);
    }
    if characters.get(index) != Some(&'r') {
        return after_string(characters, index + 1);
    }
    index += 1;
    let mut hashes = 0;
    while characters.get(index) == Some(&'#') {
        hashes += 1;
        index += 1;
    }
    // The opening quote, then up to a quote followed by as many hashes.
    index += 1;
    while index < characters.len() {
        if characters[index] == '"'
            && (1..=hashes).all(|offset| characters.get(index + offset) == Some(&'#'))
        {
            return index + 1 + hashes;
        }
        index += 1;
    }
    index
}

/// The index after a string whose content starts at `index`.
fn after_string(characters: &[char], mut index: usize) -> usize {
    while let Some(&character) = characters.get(index) {
        match character {
            '\\' => index += 2,
            '"' => return index + 1,
            _ => index += 1,
        }
    }
    index
}

/// The index after a character literal, or after the quote of a lifetime, at `index`.
fn after_quote(characters: &[char], index: usize) -> usize {
    match (characters.get(index + 1), characters.get(index + 2)) {
        (Some('\\'), _) => {
            // The escaped character, which may be a quote itself, then up to the closing one.
            let mut end = index + 3;
            while characters
                .get(end)
                .is_some_and(|character| *character != '\'')
            {
                end += 1;
            }
            end + 1
        }
        (Some(_), Some('\'')) => index + 3,
        // A lifetime: its name is read as an identifier, harmless.
        _ => index + 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TemporaryDirectory;

    /// Counts how many crates name each element.
    fn named_counts(usage: &MathUsage) -> std::collections::BTreeMap<&str, usize> {
        let mut counts: std::collections::BTreeMap<&str, usize> = usage
            .elements
            .iter()
            .map(|element| (element.as_str(), 0))
            .collect();
        for crate_usage in &usage.crates {
            for element in &crate_usage.named {
                if let Some(count) = counts.get_mut(element.as_str()) {
                    *count += 1;
                }
            }
        }
        counts
    }

    #[test]
    fn reads_the_identifiers_outside_comments_and_literals() {
        let text = "// Vec3 in a comment\n/* nested /* Quat */ Mat4 */\n\
                    let a = \"Ray in a string\\\"\"; let b = r#\"Aabb\"#;\n\
                    let c = 'x'; let d = b'y'; fn f<'life>(s: &'life Sphere) -> Frustum { 1u32; c\"Plane\" }\n";
        let found = identifiers_of(text);
        for named in ["Sphere", "Frustum", "life", "f", "a", "s"] {
            assert!(found.contains(named), "{named}: {found:?}");
        }
        for hidden in [
            "Vec3", "Quat", "Mat4", "Ray", "Aabb", "u32", "Plane", "x", "y",
        ] {
            assert!(!found.contains(hidden), "{hidden}: {found:?}");
        }
    }

    /// An escaped quote in a character literal ends at its own closing quote: what follows is
    /// read, not taken for the inside of a literal.
    #[test]
    fn an_escaped_quote_ends_its_literal() {
        let found = identifiers_of("let q = '\\''; let r = Sphere; let s = 'a'; Frustum");
        for named in ["Sphere", "Frustum", "r", "s"] {
            assert!(found.contains(named), "{named}: {found:?}");
        }
        // Close to it, a quote then a character then a quote: read as a literal of its own,
        // it would open a string at `"` and hide the rest.
        let found = identifiers_of("match c { '\\''|'\"' => Ray, _ => Plane }");
        for named in ["Ray", "Plane"] {
            assert!(found.contains(named), "{named}: {found:?}");
        }
    }

    #[test]
    fn lists_the_public_elements() -> Result<()> {
        let directory = TemporaryDirectory::create("math-usage")?;
        directory.write(
            "lib.rs",
            "pub struct Vec3;\nstruct Hidden;\npub(crate) fn inside() {}\n\
             impl Vec3 { pub const ZERO: Self = Vec3; pub fn dot(&self) {} fn private(&self) {} }\n\
             impl Clone for Vec3 { fn clone(&self) -> Self { Vec3 } }\n\
             pub mod draw { pub fn sequence() {} }\n\
             #[cfg(test)]\nmod tests { pub fn witness() {} }\n",
        )?;
        let elements: Vec<String> = public_elements(directory.path())?.into_iter().collect();
        assert_eq!(elements, ["Vec3", "Vec3::ZERO", "Vec3::dot", "sequence"]);
        Ok(())
    }

    /// On the workspace: every element is counted at most once per crate, the crates that
    /// depend on the maths crate are read, and what no crate names is listed.
    #[test]
    fn reads_the_workspace() -> Result<()> {
        let usage = measure(Path::new(env!("CARGO_MANIFEST_DIR")))?;
        assert!(!usage.elements.is_empty());
        assert!(
            usage
                .crates
                .iter()
                .all(|crate_usage| crate_usage.name != MATH_CRATE)
        );
        let counts = named_counts(&usage);
        for element in &usage.unnamed {
            assert_eq!(counts.get(element.as_str()), Some(&0), "{element}");
        }
        Ok(())
    }
}
