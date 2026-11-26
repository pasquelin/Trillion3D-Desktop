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

use crate::crate_graph::maintainer_rules::RESERVED_DEPENDENCIES_OWNER as MATH_CRATE;
use crate::crate_graph::manifest::{self, Package};
use crate::crate_graph::read::ENGINE_DIRECTORY;
use crate::error::{Error, Result};
use crate::math_api::{for_tests, math_source, parse_rust_file, public, rust_files};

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
    let elements = public_elements(&math_source(root))?;
    let mut usage = MathUsage {
        elements: elements.iter().cloned().collect(),
        ..MathUsage::default()
    };
    let engine = root.join(ENGINE_DIRECTORY);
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
            identifiers.extend(identifiers_of(&text).map_err(|error| Error::Failed {
                message: format!(
                    "cannot read `{}` as tokens of Rust: {error}",
                    file.display()
                ),
            })?);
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
    let elements = elements_of(source);
    // Every token read is gone, whether the reading ended or failed: the copy of each file,
    // and of its starts of lines, that `proc-macro2` keeps on this thread for the positions is
    // let go, as after the check of the maths API.
    proc_macro2::extra::invalidate_current_thread_spans();
    elements
}

/// Reads each file of Rust under `source` for its public elements.
fn elements_of(source: &Path) -> Result<BTreeSet<String>> {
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

/// The identifiers of a source text, outside comments and literals: the tokens of Rust as
/// `proc_macro2` reads them (the reader of `syn`), every group opened. A raw identifier
/// (`r#type`) is read without its prefix. A comment of documentation becomes an attribute
/// `doc`, whose text is a literal: only the word `doc` is read of it. A text that is not made
/// of tokens of Rust (a delimiter left open) is an error.
pub fn identifiers_of(text: &str) -> std::result::Result<BTreeSet<String>, proc_macro2::LexError> {
    let mut found = BTreeSet::new();
    let read = text
        .parse::<proc_macro2::TokenStream>()
        .map(|stream| collect_identifiers(stream, &mut found));
    // Every token read is gone: the copy of the text, and of its starts of lines, that
    // `proc-macro2` keeps on this thread for the positions is let go, so that reading many
    // files does not keep them all.
    proc_macro2::extra::invalidate_current_thread_spans();
    read.map(|()| found)
}

/// Collects the identifiers of `stream`, and of every group it holds.
fn collect_identifiers(stream: proc_macro2::TokenStream, found: &mut BTreeSet<String>) {
    for tree in stream {
        match tree {
            proc_macro2::TokenTree::Ident(ident) => {
                let name = ident.to_string();
                found.insert(match name.strip_prefix(RAW_IDENTIFIER_PREFIX) {
                    Some(bare) => bare.to_owned(),
                    None => name,
                });
            }
            proc_macro2::TokenTree::Group(group) => collect_identifiers(group.stream(), found),
            proc_macro2::TokenTree::Punct(_) | proc_macro2::TokenTree::Literal(_) => {}
        }
    }
}

/// What starts a raw identifier, which names the same element as the bare one.
const RAW_IDENTIFIER_PREFIX: &str = "r#";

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
    fn reads_the_identifiers_outside_comments_and_literals() -> Result<()> {
        let text = "// Vec3 in a comment\n/* nested /* Quat */ Mat4 */\n/// Ray in a comment of documentation\n\
                    let a = \"Ray in a string\\\"\"; let b = r#\"Aabb\"#;\n\
                    let c = 'x'; let d = b'y'; fn f<'life>(s: &'life Sphere) -> Frustum { 1u32; c\"Plane\"; r#type }\n";
        let found = lexed(text)?;
        for named in ["Sphere", "Frustum", "life", "f", "a", "s", "type"] {
            assert!(found.contains(named), "{named}: {found:?}");
        }
        for hidden in [
            "Vec3", "Quat", "Mat4", "Ray", "Aabb", "u32", "Plane", "x", "y", "r#type",
        ] {
            assert!(!found.contains(hidden), "{hidden}: {found:?}");
        }
        // A text that is not made of tokens of Rust says so.
        assert!(identifiers_of("fn open( {").is_err());
        Ok(())
    }

    /// The identifiers of `text`, or the error of the test.
    fn lexed(text: &str) -> Result<BTreeSet<String>> {
        identifiers_of(text).map_err(|error| Error::Failed {
            message: error.to_string(),
        })
    }

    /// An escaped quote in a character literal ends at its own closing quote: what follows is
    /// read, not taken for the inside of a literal.
    #[test]
    fn an_escaped_quote_ends_its_literal() -> Result<()> {
        let found = lexed("let q = '\\''; let r = Sphere; let s = 'a'; Frustum")?;
        for named in ["Sphere", "Frustum", "r", "s"] {
            assert!(found.contains(named), "{named}: {found:?}");
        }
        // Close to it, a quote then a character then a quote: read as a literal of its own,
        // it would open a string at `"` and hide the rest.
        let found = lexed("match c { '\\''|'\"' => Ray, _ => Plane }")?;
        for named in ["Ray", "Plane"] {
            assert!(found.contains(named), "{named}: {found:?}");
        }
        Ok(())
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
