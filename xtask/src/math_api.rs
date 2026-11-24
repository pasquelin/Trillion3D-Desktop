//! `dev.math_api.check`: no public signature of the maths crate names the library it wraps
//! (docs/design/core.md §3.11.4, docs/design/workspace.md §15.8).
//!
//! The maths crate keeps its libraries inside: its wrappers hold them in private fields, and
//! no other crate may name them. This check reads its source and refuses every public item
//! whose signature names one of them: a function or a method (its parameters, its result, its
//! bounds), a public field, the type of a public constant or static, a type alias, a variant of
//! a public enumeration, an implementation of a trait whose header names one, and a re-export.
//! An implementation of a trait the crate keeps to itself (not `pub`) is seen by no other
//! crate: it is not refused.
//!
//! It is a reading of the text, as `syn` parses each file: a name brought by `use` or a type
//! alias of the same file is followed, not further. Every item marked `pub` counts as public,
//! whatever module holds it: the check is stricter than the public interface, never looser.
//! What a test compiles only (`#[cfg(test)]`) is left out.

use std::fs;
use std::path::{Path, PathBuf};

use syn::{
    Fields, FnArg, GenericArgument, GenericParam, Item, PathArguments, ReturnType, Signature, Type,
    TypeParamBound, UseTree, Visibility, WherePredicate,
};

use crate::error::{Error, Result};

/// The libraries the maths crate wraps, which no public signature may name (DEC-072,
/// DEC-102).
pub const WRAPPED_LIBRARIES: [&str; 3] = ["glam", "wide", "ultraviolet"];

/// The source of the maths crate, relative to the root of the workspace.
pub const MATH_SOURCE: &str = "crates/t3dd_math/src";

/// The extension of a file of Rust source.
const RUST_EXTENSION: &str = "rs";

/// The condition of the attribute `cfg` that keeps an item for the tests only.
const TEST_CONFIGURATION: &str = "test";

/// A public signature that names a wrapped library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exposed {
    /// The file, relative to the source of the crate, with `/` between its parts.
    pub file: String,
    /// The item, as `fn name`, `struct Name`, `impl …`.
    pub item: String,
    /// The library named.
    pub library: String,
}

/// What the check read and found.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MathApiReport {
    /// The files read.
    pub files: usize,
    /// The public signatures that name a wrapped library.
    pub exposed: Vec<Exposed>,
}

/// Checks the source of the maths crate under `source`.
pub fn check(source: &Path) -> Result<MathApiReport> {
    let mut report = MathApiReport::default();
    let mut parsed_files = Vec::new();
    for file in rust_files(source)? {
        let parsed = parse_rust_file(&file)?;
        parsed_files.push((file, parsed));
    }
    // The traits the crate keeps to itself, wherever they are defined.
    let mut private_traits = Vec::new();
    for (_, parsed) in &parsed_files {
        private_traits_of(&parsed.items, &mut private_traits);
    }
    for (file, parsed) in &parsed_files {
        let shown = file
            .strip_prefix(source)
            .unwrap_or(file)
            .components()
            .map(|component| component.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        report.files += 1;
        let aliases = library_names(&parsed.items);
        let mut reader = Reader {
            file: &shown,
            aliases: &aliases,
            private_traits: &private_traits,
            exposed: &mut report.exposed,
        };
        reader.items(&parsed.items);
    }
    Ok(report)
}

/// The names of the traits `items` define without making them public, modules included.
fn private_traits_of(items: &[Item], names: &mut Vec<String>) {
    for item in items {
        match item {
            Item::Trait(definition) if !public(&definition.vis) => {
                names.push(definition.ident.to_string());
            }
            Item::Mod(module) => {
                if let Some((_, items)) = &module.content {
                    private_traits_of(items, names);
                }
            }
            _ => {}
        }
    }
}

/// Every file of Rust source under `folder`, sorted.
pub fn rust_files(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).map_err(Error::io("read directory", &directory))? {
            let path = entry
                .map_err(Error::io("read directory", &directory))?
                .path();
            if path.is_dir() {
                pending.push(path);
            } else if path
                .extension()
                .is_some_and(|extension| extension == RUST_EXTENSION)
            {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// The file of Rust source `file`, parsed.
pub fn parse_rust_file(file: &Path) -> Result<syn::File> {
    let text = fs::read_to_string(file).map_err(Error::io("read", file))?;
    syn::parse_file(&text).map_err(|error| Error::Failed {
        message: format!("cannot read `{}` as Rust: {error}", file.display()),
    })
}

/// The names a file binds to a wrapped library, by `use` (renamed or not, a library itself
/// among them) or by a type alias that names one: each with the library it stands for.
fn library_names(items: &[Item]) -> Vec<(String, String)> {
    let mut names = Vec::new();
    for item in items {
        match item {
            Item::Use(item) => uses(&item.tree, None, &mut names),
            Item::Type(alias) => {
                if let Some(library) = named_library(&alias.ty, &names) {
                    names.push((alias.ident.to_string(), library));
                }
            }
            _ => {}
        }
    }
    names
}

/// The names a `use` tree binds, under the library `library` once its first part named one.
fn uses(tree: &UseTree, library: Option<&str>, names: &mut Vec<(String, String)>) {
    let start = |ident: &syn::Ident| {
        library.map(str::to_owned).or_else(|| {
            let ident = ident.to_string();
            WRAPPED_LIBRARIES.contains(&ident.as_str()).then_some(ident)
        })
    };
    match tree {
        UseTree::Path(path) => {
            if let Some(library) = start(&path.ident) {
                uses(&path.tree, Some(&library), names);
            }
        }
        UseTree::Name(name) => {
            if let Some(library) = start(&name.ident) {
                names.push((name.ident.to_string(), library));
            }
        }
        UseTree::Rename(rename) => {
            if let Some(library) = start(&rename.ident) {
                names.push((rename.rename.to_string(), library));
            }
        }
        UseTree::Group(group) => {
            for tree in &group.items {
                uses(tree, library, names);
            }
        }
        UseTree::Glob(_) => {}
    }
}

/// The library a type names, through a path that starts with it or with a name of the file
/// bound to it.
fn named_library(ty: &Type, aliases: &[(String, String)]) -> Option<String> {
    let mut found = None;
    visit_type(ty, aliases, &mut found);
    found
}

/// Looks for a wrapped library in `ty`, and in everything it holds.
fn visit_type(ty: &Type, aliases: &[(String, String)], found: &mut Option<String>) {
    if found.is_some() {
        return;
    }
    match ty {
        Type::Path(path) => {
            if let Some(qself) = &path.qself {
                visit_type(&qself.ty, aliases, found);
            }
            visit_path(&path.path, aliases, found);
        }
        Type::Reference(reference) => visit_type(&reference.elem, aliases, found),
        Type::Ptr(pointer) => visit_type(&pointer.elem, aliases, found),
        Type::Slice(slice) => visit_type(&slice.elem, aliases, found),
        Type::Array(array) => visit_type(&array.elem, aliases, found),
        Type::Paren(inner) => visit_type(&inner.elem, aliases, found),
        Type::Group(group) => visit_type(&group.elem, aliases, found),
        Type::Tuple(tuple) => {
            for element in &tuple.elems {
                visit_type(element, aliases, found);
            }
        }
        Type::FnPtr(function) => {
            for input in &function.inputs {
                visit_type(&input.ty, aliases, found);
            }
            if let ReturnType::Type(_, output) = &function.output {
                visit_type(output, aliases, found);
            }
        }
        Type::ImplTrait(bounds) => visit_bounds(bounds.bounds.iter(), aliases, found),
        Type::TraitObject(bounds) => visit_bounds(bounds.bounds.iter(), aliases, found),
        _ => {}
    }
}

/// Looks for a wrapped library in a path and its generic arguments.
fn visit_path(path: &syn::Path, aliases: &[(String, String)], found: &mut Option<String>) {
    if let Some(first) = path.segments.first() {
        let first = first.ident.to_string();
        if WRAPPED_LIBRARIES.contains(&first.as_str()) {
            *found = Some(first);
            return;
        }
        if let Some((_, library)) = aliases.iter().find(|(name, _)| *name == first) {
            *found = Some(library.clone());
            return;
        }
    }
    for segment in &path.segments {
        if let PathArguments::AngleBracketed(arguments) = &segment.arguments {
            for argument in &arguments.args {
                match argument {
                    GenericArgument::Type(ty) => visit_type(ty, aliases, found),
                    GenericArgument::AssocType(assoc) => visit_type(&assoc.ty, aliases, found),
                    _ => {}
                }
            }
        }
        if let PathArguments::Parenthesized(arguments) = &segment.arguments {
            for input in &arguments.inputs {
                visit_type(&input.ty, aliases, found);
            }
            if let ReturnType::Type(_, output) = &arguments.output {
                visit_type(output, aliases, found);
            }
        }
    }
}

/// Looks for a wrapped library in bounds.
fn visit_bounds<'b>(
    bounds: impl Iterator<Item = &'b TypeParamBound>,
    aliases: &[(String, String)],
    found: &mut Option<String>,
) {
    for bound in bounds {
        if let TypeParamBound::Trait(bound) = bound {
            visit_path(&bound.path, aliases, found);
        }
    }
}

/// Whether an item is kept for the tests only: `#[cfg(test)]`.
pub fn for_tests(attributes: &[syn::Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        attribute.path().is_ident("cfg")
            && attribute
                .parse_args::<syn::Ident>()
                .is_ok_and(|ident| ident == TEST_CONFIGURATION)
    })
}

/// Whether a visibility is public to every crate: `pub`, not `pub(crate)` nor `pub(super)`.
pub fn public(visibility: &Visibility) -> bool {
    matches!(visibility, Visibility::Public(_))
}

/// Reads the items of one file.
struct Reader<'r> {
    file: &'r str,
    aliases: &'r [(String, String)],
    /// The traits of the crate that are not public.
    private_traits: &'r [String],
    exposed: &'r mut Vec<Exposed>,
}

impl Reader<'_> {
    fn items(&mut self, items: &[Item]) {
        for item in items {
            self.item(item);
        }
    }

    /// Records `item` when `ty` names a wrapped library.
    fn found_in(&mut self, ty: &Type, item: &str) {
        if let Some(library) = named_library(ty, self.aliases) {
            self.exposed.push(Exposed {
                file: self.file.to_owned(),
                item: item.to_owned(),
                library,
            });
        }
    }

    /// Records `item` when the signature names a wrapped library.
    fn signature(&mut self, signature: &Signature, item: &str) {
        let mut found = None;
        for input in &signature.inputs {
            if let FnArg::Typed(typed) = input {
                visit_type(&typed.ty, self.aliases, &mut found);
            }
        }
        if let ReturnType::Type(_, output) = &signature.output {
            visit_type(output, self.aliases, &mut found);
        }
        self.generics(&signature.generics, &mut found);
        if let Some(library) = found {
            self.exposed.push(Exposed {
                file: self.file.to_owned(),
                item: item.to_owned(),
                library,
            });
        }
    }

    /// Looks for a wrapped library in generic parameters and their bounds.
    fn generics(&self, generics: &syn::Generics, found: &mut Option<String>) {
        for parameter in &generics.params {
            if let GenericParam::Type(parameter) = parameter {
                visit_bounds(parameter.bounds.iter(), self.aliases, found);
                if let Some((_, default)) = &parameter.default {
                    visit_type(default, self.aliases, found);
                }
            }
        }
        if let Some(clause) = &generics.where_clause {
            for predicate in &clause.predicates {
                if let WherePredicate::Type(predicate) = predicate {
                    visit_type(&predicate.bounded_ty, self.aliases, found);
                    visit_bounds(predicate.bounds.iter(), self.aliases, found);
                }
            }
        }
    }

    fn fields(&mut self, fields: &Fields, owner: &str, every: bool) {
        for field in fields {
            if every || public(&field.vis) {
                self.found_in(&field.ty, owner);
            }
        }
    }

    fn item(&mut self, item: &Item) {
        match item {
            Item::Fn(function) if public(&function.vis) && !for_tests(&function.attrs) => {
                let name = format!("fn {}", function.sig.ident);
                self.signature(&function.sig, &name);
            }
            Item::Struct(structure) if public(&structure.vis) && !for_tests(&structure.attrs) => {
                let name = format!("struct {}", structure.ident);
                self.fields(&structure.fields, &name, false);
            }
            Item::Enum(enumeration)
                if public(&enumeration.vis) && !for_tests(&enumeration.attrs) =>
            {
                let name = format!("enum {}", enumeration.ident);
                for variant in &enumeration.variants {
                    self.fields(&variant.fields, &name, true);
                }
            }
            Item::Type(alias) if public(&alias.vis) && !for_tests(&alias.attrs) => {
                let name = format!("type {}", alias.ident);
                self.found_in(&alias.ty, &name);
            }
            Item::Const(constant) if public(&constant.vis) && !for_tests(&constant.attrs) => {
                let name = format!("const {}", constant.ident);
                self.found_in(&constant.ty, &name);
            }
            Item::Static(stat) if public(&stat.vis) && !for_tests(&stat.attrs) => {
                let name = format!("static {}", stat.ident);
                self.found_in(&stat.ty, &name);
            }
            Item::Use(used) if public(&used.vis) && !for_tests(&used.attrs) => {
                let mut names = Vec::new();
                uses(&used.tree, None, &mut names);
                if let Some((name, library)) = names.into_iter().next() {
                    self.exposed.push(Exposed {
                        file: self.file.to_owned(),
                        item: format!("use {name}"),
                        library,
                    });
                }
            }
            Item::Impl(implementation) if !for_tests(&implementation.attrs) => {
                self.implementation(implementation);
            }
            Item::Trait(definition) if public(&definition.vis) && !for_tests(&definition.attrs) => {
                for inner in &definition.items {
                    if let syn::TraitItem::Fn(method) = inner {
                        let name = format!("fn {}::{}", definition.ident, method.sig.ident);
                        self.signature(&method.sig, &name);
                    }
                }
            }
            Item::Mod(module) if !for_tests(&module.attrs) => {
                if let Some((_, items)) = &module.content {
                    self.items(items);
                }
            }
            _ => {}
        }
    }

    /// An implementation: a header that names a library (the type or the trait), and the
    /// public methods of an inherent one; every method of a trait implementation is public
    /// when its header is.
    fn implementation(&mut self, implementation: &syn::ItemImpl) {
        let private_trait = implementation.trait_.as_ref().is_some_and(|(path, _)| {
            path.segments
                .last()
                .is_some_and(|last| self.private_traits.contains(&last.ident.to_string()))
        });
        if private_trait {
            return;
        }
        let header = match &implementation.trait_ {
            Some((path, _)) => {
                let mut found = named_library(&implementation.self_ty, self.aliases);
                if found.is_none() {
                    visit_path(path, self.aliases, &mut found);
                }
                found
            }
            None => None,
        };
        if let Some(library) = header {
            self.exposed.push(Exposed {
                file: self.file.to_owned(),
                item: "impl".to_owned(),
                library,
            });
            return;
        }
        let inherent = implementation.trait_.is_none();
        for inner in &implementation.items {
            if let syn::ImplItem::Fn(method) = inner
                && (!inherent || public(&method.vis))
                && !for_tests(&method.attrs)
            {
                let name = format!("fn {}", method.sig.ident);
                self.signature(&method.sig, &name);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TemporaryDirectory;

    /// What the check finds in one file of source `text`.
    fn exposed_in(text: &str) -> Result<Vec<(String, String)>> {
        let directory = TemporaryDirectory::create("math-api")?;
        directory.write("lib.rs", text)?;
        Ok(check(directory.path())?
            .exposed
            .into_iter()
            .map(|exposed| (exposed.item, exposed.library))
            .collect())
    }

    /// The wrappers of the maths crate keep their library in a private field: nothing found.
    #[test]
    fn a_private_field_and_a_crate_function_are_not_public() -> Result<()> {
        let source = "pub struct Vec3A(glam::Vec3A);\n\
                      pub struct Pair { inner: wide::f32x4, pub width: u32 }\n\
                      pub(crate) fn to_library(v: Vec3A) -> glam::Vec3A { v.0 }\n\
                      pub(crate) trait Lane {}\nimpl Lane for wide::f32x4 {}\n\
                      impl Vec3A { pub(crate) fn raw(self) -> glam::Vec3A { self.0 } }\n\
                      #[cfg(test)]\nmod tests { pub fn witness() -> glam::Vec3 { glam::Vec3::ZERO } }\n";
        assert_eq!(exposed_in(source)?, []);
        Ok(())
    }

    /// Each kind of public signature that names a library is refused, through a full path, a
    /// name brought by `use` or by a type alias.
    #[test]
    fn every_public_signature_that_names_a_library_is_refused() -> Result<()> {
        let source = "use wide::{f32x4 as Lane};\n\
                      use glam;\n\
                      type Inner = ultraviolet::Vec3;\n\
                      pub fn one() -> glam::Vec3 { glam::Vec3::ZERO }\n\
                      pub fn two(lane: Lane) {}\n\
                      pub struct Open { pub inner: Inner }\n\
                      pub enum Choice { Library(glam::Quat) }\n\
                      pub type Alias = glam::Mat4;\n\
                      pub const ZERO: glam::Vec3 = glam::Vec3::ZERO;\n\
                      pub use glam::Vec3 as Plain;\n\
                      pub struct Mine;\n\
                      impl Mine { pub fn three(&self) -> Option<&[wide::f64x2]> { None } }\n\
                      impl From<glam::Vec3> for Mine { fn from(_: glam::Vec3) -> Self { Mine } }\n\
                      pub fn four<T: Into<glam::Vec3>>(value: T) {}\n";
        let found = exposed_in(source)?;
        let items: Vec<&str> = found.iter().map(|(item, _)| item.as_str()).collect();
        assert_eq!(
            items,
            [
                "fn one",
                "fn two",
                "struct Open",
                "enum Choice",
                "type Alias",
                "const ZERO",
                "use Plain",
                "fn three",
                "impl",
                "fn four",
            ],
            "{found:?}"
        );
        assert_eq!(found[1].1, "wide");
        assert_eq!(found[2].1, "ultraviolet");
        Ok(())
    }

    /// The maths crate of the workspace passes.
    #[test]
    fn the_maths_crate_names_no_library_in_its_public_signatures() -> Result<()> {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join(MATH_SOURCE);
        let report = check(&source)?;
        assert!(report.files > 0);
        assert_eq!(report.exposed, [], "{report:?}");
        Ok(())
    }
}
