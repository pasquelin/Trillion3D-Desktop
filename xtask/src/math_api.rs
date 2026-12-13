//! `dev.math_api.check`: no public signature of the maths crate names the library it wraps
//! (docs/design/core.md §3.11.4, docs/design/workspace.md §15.8).
//!
//! The maths crate keeps its libraries inside: its wrappers hold them in private fields, and
//! no other crate may name them. This check reads its source and refuses every public item
//! whose signature names one of them:
//!
//! - a function or a method: its parameters, its result, its generic parameters, their bounds
//!   and defaults, its `where` clause;
//! - a public field of a structure or a union, any field of a variant of a public enumeration,
//!   and the generic parameters of the type;
//! - the type of a public constant or static, a type alias and its generic parameters;
//! - an implementation: its header (the type, the trait, the generic parameters and their
//!   `where` clause), its associated types, its associated constants (all of those of a trait,
//!   the public ones of an inherent one) and its methods;
//! - a public trait: its super-traits, its generic parameters, the bounds and defaults of its
//!   associated types, the types of its associated constants, its methods;
//! - a re-export, a glob one (`pub use glam::*`) among them; and any glob import of a library,
//!   public or not, since a reading of the text cannot follow the names it brings.
//!
//! An implementation of a trait the crate keeps to itself (not `pub`) is seen by no other
//! crate: it is not refused.
//!
//! It is a reading of the text, as `syn` parses each file: a name brought by `use` or a type
//! alias of the same file is followed, in the module that brings it and the modules written
//! inside it; a name brought from another file, by `extern crate … as`, or by a macro, is not.
//! Every item marked `pub` counts as public, whatever module holds it: within that reading, the
//! check is stricter than the public interface, never looser. What a test compiles only
//! (`#[cfg(test)]`) is left out.

use std::fs;
use std::path::{Path, PathBuf};

use syn::spanned::Spanned;
use syn::{
    Fields, FnArg, GenericArgument, GenericParam, Item, PathArguments, ReturnType, Signature, Type,
    TypeParamBound, UseTree, Visibility, WherePredicate,
};

use crate::crate_graph::maintainer_rules::{
    RESERVED_DEPENDENCIES as WRAPPED_LIBRARIES, RESERVED_DEPENDENCIES_OWNER as MATH_CRATE,
};
use crate::crate_graph::read::ENGINE_DIRECTORY;
use crate::error::{Error, Result};

/// The folder of the source of a crate, in its folder.
pub const SOURCE_FOLDER: &str = "src";

/// The source of the maths crate, under the root of the workspace `root`: the crate the
/// maintainer's rules name as the one that wraps the libraries ([`MATH_CRATE`]), in the folder
/// of the crates. The libraries and the crate are read there, never copied (DEC-072, DEC-102).
pub fn math_source(root: &Path) -> PathBuf {
    root.join(ENGINE_DIRECTORY)
        .join(MATH_CRATE)
        .join(SOURCE_FOLDER)
}

/// The extension of a file of Rust source.
pub use conformity_check::layout::RUST_EXTENSION;

/// The condition of the attribute `cfg` that keeps an item for the tests only.
const TEST_CONFIGURATION: &str = "test";

/// A public signature that names a wrapped library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exposed {
    /// The file, relative to the source of the crate, with `/` between its parts.
    pub file: String,
    /// The item, as `fn name`, `struct Name`, `impl …`.
    pub item: String,
    /// The line of the signature, from 1: that of its keyword, past its documentation and its
    /// attributes (`proc-macro2` keeps the positions, its option `span-locations`:
    /// docs/design/workspace.md, amendment 15).
    pub line: u32,
    /// The library named.
    pub library: String,
}

/// The line, from 1, an element of the source starts on: its first token, which may be its
/// documentation or an attribute.
fn line_of(element: &impl Spanned) -> u32 {
    line_at(element.span())
}

/// The line, from 1, a token starts on.
fn line_at(span: proc_macro2::Span) -> u32 {
    crate::commands::saturated(span.start().line)
}

/// The line of the signature of `item`: that of its keyword (`fn`, `struct`, `impl`…), past its
/// documentation and its attributes; its first token for an item without a keyword.
fn item_line(item: &Item) -> u32 {
    match item {
        Item::Fn(function) => line_at(function.sig.fn_token.span),
        Item::Struct(structure) => line_at(structure.struct_token.span),
        Item::Union(union) => line_at(union.union_token.span),
        Item::Enum(enumeration) => line_at(enumeration.enum_token.span),
        Item::Type(alias) => line_at(alias.type_token.span),
        Item::Trait(definition) => line_at(definition.trait_token.span),
        Item::Impl(implementation) => line_at(implementation.impl_token.span),
        Item::Use(used) => line_at(used.use_token.span),
        Item::Const(constant) => line_at(constant.const_token.span),
        Item::Static(value) => line_at(value.static_token.span),
        Item::Mod(module) => line_at(module.mod_token.span),
        other => line_of(other),
    }
}

/// The line of the signature of an item of a trait: that of its keyword.
fn trait_item_line(item: &syn::TraitItem) -> u32 {
    match item {
        syn::TraitItem::Fn(method) => line_at(method.sig.fn_token.span),
        syn::TraitItem::Type(associated) => line_at(associated.type_token.span),
        syn::TraitItem::Const(constant) => line_at(constant.const_token.span),
        other => line_of(other),
    }
}

/// The line of the signature of an item of an implementation: that of its keyword.
fn impl_item_line(item: &syn::ImplItem) -> u32 {
    match item {
        syn::ImplItem::Fn(method) => line_at(method.sig.fn_token.span),
        syn::ImplItem::Type(associated) => line_at(associated.type_token.span),
        syn::ImplItem::Const(constant) => line_at(constant.const_token.span),
        other => line_of(other),
    }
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
///
/// Each file is read once, one at a time, with what `proc-macro2` keeps for its positions: for
/// the traits the crate keeps to itself and for its signatures. A trait may be defined in a
/// file read after one of its implementations: what an implementation of a trait shows is kept
/// with the name of that trait, and let go once every file is read when the trait is private.
pub fn check(source: &Path) -> Result<MathApiReport> {
    let files = rust_files(source)?;
    let mut private_traits = Vec::new();
    let mut found = Vec::new();
    for file in &files {
        let shown = joined(file.strip_prefix(source).unwrap_or(file));
        with_rust_file(file, |parsed| {
            private_traits_of(&parsed.items, &mut private_traits);
            let aliases = library_names(&parsed.items);
            let mut reader = Reader {
                file: &shown,
                aliases: &aliases,
                implemented: None,
                found: &mut found,
                line: 0,
            };
            reader.items(&parsed.items);
        })?;
    }
    let exposed = found
        .into_iter()
        .filter(|(implemented, _)| {
            implemented
                .as_ref()
                .is_none_or(|name| !private_traits.contains(name))
        })
        .map(|(_, exposed)| exposed)
        .collect();
    Ok(MathApiReport {
        files: files.len(),
        exposed,
    })
}

/// What `read` draws from the file of Rust `file`, read as a tree of `syn`. The tree is let go
/// before this returns, read or not, and so is what `proc-macro2` keeps on this thread for its
/// positions (a copy of the file and its starts of lines): whatever `read` keeps holds no
/// position, and a process that reads many files holds one at a time.
pub fn with_rust_file<T>(file: &Path, read: impl FnOnce(&syn::File) -> T) -> Result<T> {
    let text = fs::read_to_string(file).map_err(Error::io("read", file))?;
    with_rust_text(&text, read).map_err(|error| Error::Failed {
        message: format!("cannot read `{}` as Rust: {error}", file.display()),
    })
}

/// What `read` draws from `text`, read as a tree of `syn`. The tree is let go before this
/// returns, read or not, and so is what `proc-macro2` keeps on this thread for its positions,
/// as [`with_rust_file`] says.
pub fn with_rust_text<T>(
    text: &str,
    read: impl FnOnce(&syn::File) -> T,
) -> std::result::Result<T, syn::Error> {
    let drawn = syn::parse_file(text).map(|parsed| read(&parsed));
    proc_macro2::extra::invalidate_current_thread_spans();
    drawn
}

/// The parts of `path` separated by `/`, whatever the separator of the system: a path as the
/// reports and git write it.
pub fn joined(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// What `read` draws from `text`, read as tokens of Rust. The tokens are let go before this
/// returns, read or not, and so is what `proc-macro2` keeps on this thread for their positions,
/// as [`with_rust_file`] does for a tree.
pub fn with_tokens<T>(
    text: &str,
    read: impl FnOnce(proc_macro2::TokenStream) -> T,
) -> std::result::Result<T, proc_macro2::LexError> {
    let drawn = text.parse::<proc_macro2::TokenStream>().map(read);
    proc_macro2::extra::invalidate_current_thread_spans();
    drawn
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
    rust_files_except(folder, &|_, _| false)
}

/// The files of Rust under `folder`, sorted, without the folders `left_out` names (given the
/// folder that holds one, and the folder). A link is refused, named: followed, it could lead out
/// of the repository, or around in a loop.
pub fn rust_files_except(
    folder: &Path,
    left_out: &dyn Fn(&Path, &Path) -> bool,
) -> Result<Vec<PathBuf>> {
    walk_rust_files(folder, left_out, &mut |path| Err(linked(&path)))
}

/// The files of Rust under `folder`, sorted, and the links met under it, sorted, never followed:
/// for a check that tells a link as one of its findings rather than stopping on it.
pub fn rust_files_and_links(folder: &Path) -> Result<(Vec<PathBuf>, Vec<PathBuf>)> {
    let mut links = Vec::new();
    let files = walk_rust_files(folder, &|_, _| false, &mut |path| {
        links.push(path);
        Ok(())
    })?;
    links.sort();
    Ok((files, links))
}

/// The files of Rust under `folder`, sorted, without the folders `left_out` names; each link met
/// given to `link`, never followed, which may stop the walk.
fn walk_rust_files(
    folder: &Path,
    left_out: &dyn Fn(&Path, &Path) -> bool,
    link: &mut dyn FnMut(PathBuf) -> Result<()>,
) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).map_err(Error::io("read directory", &directory))? {
            let entry = entry.map_err(Error::io("read directory", &directory))?;
            let path = entry.path();
            let kind = entry
                .file_type()
                .map_err(Error::io("read the kind of", &path))?;
            if kind.is_symlink() {
                link(path)?;
            } else if kind.is_dir() {
                if !left_out(&directory, &path) {
                    pending.push(path);
                }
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

/// The refusal of the link `path`, which a walk of the files does not follow.
pub fn linked(path: &Path) -> Error {
    Error::Usage(format!(
        "`{}` is a link: the files read are never reached through a link, which could lead out \
         of the repository or around in a loop",
        path.display()
    ))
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
        UseTree::Glob(_) => {
            if let Some(library) = library {
                names.push((GLOB_NAME.to_owned(), library.to_owned()));
            }
        }
    }
}

/// The name a glob import binds, in the names of [`uses`]: every name of the library.
const GLOB_NAME: &str = "*";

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
    /// The trait of the implementation being read, by its last name; `None` outside an
    /// implementation of a trait.
    implemented: Option<String>,
    /// The signatures found, each with the trait of its implementation.
    found: &'r mut Vec<(Option<String>, Exposed)>,
    /// The line of the item being read.
    line: u32,
}

impl Reader<'_> {
    fn items(&mut self, items: &[Item]) {
        for item in items {
            self.item(item);
        }
    }

    /// Records `item` when `ty` names a wrapped library.
    fn found_in(&mut self, ty: &Type, item: &str) {
        let found = named_library(ty, self.aliases);
        self.record(found, item);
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
        self.record(found, item);
    }

    /// Records `item` when its generic parameters, their bounds, their defaults or their
    /// `where` clause name a wrapped library.
    fn generics_of(&mut self, generics: &syn::Generics, item: &str) {
        let mut found = None;
        self.generics(generics, &mut found);
        self.record(found, item);
    }

    /// Records `item` as naming `found`, when it names a library.
    fn record(&mut self, found: Option<String>, item: &str) {
        if let Some(library) = found {
            self.found.push((
                self.implemented.clone(),
                Exposed {
                    file: self.file.to_owned(),
                    item: item.to_owned(),
                    line: self.line,
                    library,
                },
            ));
        }
    }

    /// Looks for a wrapped library in generic parameters and their bounds.
    fn generics(&self, generics: &syn::Generics, found: &mut Option<String>) {
        for parameter in &generics.params {
            match parameter {
                GenericParam::Type(parameter) => {
                    visit_bounds(parameter.bounds.iter(), self.aliases, found);
                    if let Some((_, default)) = &parameter.default {
                        visit_type(default, self.aliases, found);
                    }
                }
                GenericParam::Const(parameter) => visit_type(&parameter.ty, self.aliases, found),
                GenericParam::Lifetime(_) => {}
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
        self.line = item_line(item);
        match item {
            Item::Fn(function) if public(&function.vis) && !for_tests(&function.attrs) => {
                let name = format!("fn {}", function.sig.ident);
                self.signature(&function.sig, &name);
            }
            Item::Struct(structure) if public(&structure.vis) && !for_tests(&structure.attrs) => {
                let name = format!("struct {}", structure.ident);
                self.generics_of(&structure.generics, &name);
                self.fields(&structure.fields, &name, false);
            }
            Item::Union(union) if public(&union.vis) && !for_tests(&union.attrs) => {
                let name = format!("union {}", union.ident);
                self.generics_of(&union.generics, &name);
                for field in &union.fields.named {
                    if public(&field.vis) {
                        self.found_in(&field.ty, &name);
                    }
                }
            }
            Item::Enum(enumeration)
                if public(&enumeration.vis) && !for_tests(&enumeration.attrs) =>
            {
                let name = format!("enum {}", enumeration.ident);
                self.generics_of(&enumeration.generics, &name);
                for variant in &enumeration.variants {
                    self.fields(&variant.fields, &name, true);
                }
            }
            Item::Type(alias) if public(&alias.vis) && !for_tests(&alias.attrs) => {
                let name = format!("type {}", alias.ident);
                self.generics_of(&alias.generics, &name);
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
            Item::Use(used) if !for_tests(&used.attrs) => {
                let mut names = Vec::new();
                uses(&used.tree, None, &mut names);
                // A re-export of a library; and a glob import of one, public or not: what it
                // brings cannot be followed.
                let exposed = names
                    .into_iter()
                    .find(|(name, _)| public(&used.vis) || name.as_str() == GLOB_NAME);
                if let Some((name, library)) = exposed {
                    self.record(Some(library), &format!("use {name}"));
                }
            }
            Item::Impl(implementation) if !for_tests(&implementation.attrs) => {
                self.implementation(implementation);
            }
            Item::Trait(definition) if public(&definition.vis) && !for_tests(&definition.attrs) => {
                self.public_trait(definition);
            }
            Item::Mod(module) if !for_tests(&module.attrs) => {
                if let Some((_, items)) = &module.content {
                    // The names the module brings join those of the modules around it.
                    let mut aliases = self.aliases.to_vec();
                    aliases.extend(library_names(items));
                    let mut inner = Reader {
                        file: self.file,
                        aliases: &aliases,
                        implemented: None,
                        found: self.found,
                        line: self.line,
                    };
                    inner.items(items);
                }
            }
            _ => {}
        }
    }

    /// A public trait: its super-traits, its generic parameters, the bounds and defaults of its
    /// associated types, the types of its associated constants, its methods.
    fn public_trait(&mut self, definition: &syn::ItemTrait) {
        let name = format!("trait {}", definition.ident);
        let mut found = None;
        visit_bounds(definition.supertraits.iter(), self.aliases, &mut found);
        self.generics(&definition.generics, &mut found);
        self.record(found, &name);
        for inner in &definition.items {
            self.line = trait_item_line(inner);
            match inner {
                syn::TraitItem::Fn(method) if !for_tests(&method.attrs) => {
                    let item = format!("fn {}::{}", definition.ident, method.sig.ident);
                    self.signature(&method.sig, &item);
                }
                syn::TraitItem::Type(associated) => {
                    let item = format!("type {}::{}", definition.ident, associated.ident);
                    let mut found = None;
                    visit_bounds(associated.bounds.iter(), self.aliases, &mut found);
                    self.generics(&associated.generics, &mut found);
                    if let Some((_, default)) = &associated.default {
                        visit_type(default, self.aliases, &mut found);
                    }
                    self.record(found, &item);
                }
                syn::TraitItem::Const(constant) => {
                    let item = format!("const {}::{}", definition.ident, constant.ident);
                    self.found_in(&constant.ty, &item);
                }
                _ => {}
            }
        }
    }

    /// An implementation: a header that names a library (the type or the trait of a trait
    /// implementation, the generic parameters and their `where` clause of any), its associated
    /// types and constants, and its methods. Every item of a trait implementation is public
    /// when its header is; an inherent one shows its public items. What it shows is found with
    /// the name of its trait: [`check`] lets it go when the trait is private.
    fn implementation(&mut self, implementation: &syn::ItemImpl) {
        self.implemented = implementation
            .trait_
            .as_ref()
            .and_then(|(path, _)| path.segments.last())
            .map(|last| last.ident.to_string());
        self.implementation_parts(implementation);
        self.implemented = None;
    }

    /// The header and the items of `implementation`, as [`Reader::implementation`] reads them.
    fn implementation_parts(&mut self, implementation: &syn::ItemImpl) {
        let mut header = None;
        if let Some((path, _)) = &implementation.trait_ {
            visit_type(&implementation.self_ty, self.aliases, &mut header);
            visit_path(path, self.aliases, &mut header);
        }
        self.generics(&implementation.generics, &mut header);
        if header.is_some() {
            self.record(header, "impl");
            return;
        }
        let inherent = implementation.trait_.is_none();
        for inner in &implementation.items {
            self.line = impl_item_line(inner);
            match inner {
                syn::ImplItem::Fn(method)
                    if (!inherent || public(&method.vis)) && !for_tests(&method.attrs) =>
                {
                    let name = format!("fn {}", method.sig.ident);
                    self.signature(&method.sig, &name);
                }
                syn::ImplItem::Type(associated) if !inherent || public(&associated.vis) => {
                    let name = format!("type {}", associated.ident);
                    let mut found = None;
                    self.generics(&associated.generics, &mut found);
                    visit_type(&associated.ty, self.aliases, &mut found);
                    self.record(found, &name);
                }
                syn::ImplItem::Const(constant)
                    if (!inherent || public(&constant.vis)) && !for_tests(&constant.attrs) =>
                {
                    let name = format!("const {}", constant.ident);
                    self.found_in(&constant.ty, &name);
                }
                _ => {}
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
        let directory = TemporaryDirectory::create("math-api");
        directory.write("lib.rs", text);
        Ok(check(directory.path())?
            .exposed
            .into_iter()
            .map(|exposed| (exposed.item, exposed.library))
            .collect())
    }

    /// Each signature refused says the line its item starts on, a method the line of the
    /// method, not of its implementation.
    #[test]
    fn a_refused_signature_says_its_line() -> Result<()> {
        let directory = TemporaryDirectory::create("math-api-lines");
        directory.write(
            "lib.rs",
            "pub struct Mine;\n\n\
             pub fn one() -> glam::Vec3 { glam::Vec3::ZERO }\n\
             impl Mine {\n\
             \x20   pub fn two(&self) -> wide::f32x4 { wide::f32x4::ZERO }\n\
             }\n",
        );
        let lines: Vec<(String, u32)> = check(directory.path())?
            .exposed
            .into_iter()
            .map(|exposed| (exposed.item, exposed.line))
            .collect();
        assert_eq!(lines, [("fn one".to_owned(), 3), ("fn two".to_owned(), 5)]);
        Ok(())
    }

    /// A private trait defined in a file read after one of its implementations still leaves
    /// that implementation out: each file is read once (fifth review of LT4, T1).
    #[test]
    fn a_private_trait_read_after_its_implementation_leaves_it_out() -> Result<()> {
        let directory = TemporaryDirectory::create("math-api-order");
        directory.write(
            "a.rs",
            "pub struct Mine;\nimpl Inner for Mine { type Raw = glam::Vec3; }\n",
        );
        directory.write("b.rs", "trait Inner { type Raw; }\n");
        let report = check(directory.path())?;
        assert_eq!(report.files, 2);
        assert_eq!(report.exposed, Vec::<Exposed>::new());
        Ok(())
    }

    /// A documented signature, with attributes, says the line of its keyword, not of its first
    /// line of documentation (review of LT4, zone D, F1).
    #[test]
    fn a_documented_signature_says_the_line_of_its_keyword() -> Result<()> {
        let directory = TemporaryDirectory::create("math-api-documented");
        directory.write(
            "lib.rs",
            "/// A struct.\n\
             pub struct Mine;\n\n\
             /// One.\n\
             ///\n\
             /// More.\n\
             #[inline]\n\
             pub fn one() -> glam::Vec3 { glam::Vec3::ZERO }\n\
             impl Mine {\n\
             \x20   /// Two.\n\
             \x20   #[must_use]\n\
             \x20   pub fn two(&self) -> wide::f32x4 { wide::f32x4::ZERO }\n\
             }\n\
             /// Three.\n\
             pub trait Third {\n\
             \x20   /// Four.\n\
             \x20   fn four(&self) -> glam::Vec2;\n\
             }\n\
             /// Five.\n\
             pub struct Five(pub glam::Vec4);\n",
        );
        let lines: Vec<(String, u32)> = check(directory.path())?
            .exposed
            .into_iter()
            .map(|exposed| (exposed.item, exposed.line))
            .collect();
        assert_eq!(
            lines,
            [
                ("fn one".to_owned(), 8),
                ("fn two".to_owned(), 12),
                ("fn Third::four".to_owned(), 17),
                ("struct Five".to_owned(), 20),
            ]
        );
        Ok(())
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

    /// Each way a library leaks through what surrounds a signature is refused, one witness
    /// crate per way: the associated types and constants and the generic parameters of an
    /// implementation, a glob re-export or import, the super-traits, generic parameters,
    /// associated types and constants of a public trait, the generic parameters of a structure,
    /// an enumeration and an alias, a public union, and a name a module of the file brings.
    #[test]
    fn every_way_around_a_signature_is_refused() -> Result<()> {
        let witnesses = [
            (
                "impl Deref for Mine { type Target = glam::Vec3A; fn deref(&self) -> &Self::Target { todo!() } }",
                "type Target",
            ),
            (
                "impl Add for Mine { type Output = glam::Vec3; fn add(self, _: Self) -> Self::Output { todo!() } }",
                "type Output",
            ),
            (
                "impl Mine { pub const ORIGIN: glam::Vec3 = glam::Vec3::ZERO; }",
                "const ORIGIN",
            ),
            (
                "impl Space for Mine { const ORIGIN: glam::Vec3 = glam::Vec3::ZERO; }",
                "const ORIGIN",
            ),
            (
                "impl<T: Into<glam::Vec3>> Mine<T> { pub fn get(&self) {} }",
                "impl",
            ),
            ("pub use glam::*;", "use *"),
            ("use wide::*;", "use *"),
            ("pub trait Lerp: Into<glam::Vec3> {}", "trait Lerp"),
            ("pub trait Grid<T = glam::Vec3> {}", "trait Grid"),
            (
                "pub trait Space { const ORIGIN: glam::Vec3; }",
                "const Space::ORIGIN",
            ),
            (
                "pub trait Field { type Value: Into<glam::Vec3>; }",
                "type Field::Value",
            ),
            (
                "pub trait Field { type Value = glam::Vec3; }",
                "type Field::Value",
            ),
            ("pub struct Grid<T = glam::Vec3>(T);", "struct Grid"),
            ("pub enum Either<T = glam::Vec3> { One(T) }", "enum Either"),
            ("pub type Pair<T = glam::Vec3> = (T, T);", "type Pair"),
            ("pub union Bits { pub lane: wide::f32x4 }", "union Bits"),
            (
                "pub mod simd { use wide::f32x4; pub fn lanes() -> f32x4 { todo!() } }",
                "fn lanes",
            ),
        ];
        for (source, item) in witnesses {
            let found = exposed_in(&format!("pub struct Mine;\n{source}\n"))?;
            assert!(
                found.iter().any(|(found, _)| found == item),
                "{source}: {found:?}"
            );
        }
        // A private trait keeps its implementations to the crate, associated types included.
        let kept = "pub struct Mine;\ntrait Inner { type Raw; }\n\
                    impl Inner for Mine { type Raw = glam::Vec3; }\n";
        assert_eq!(exposed_in(kept)?, []);
        Ok(())
    }

    /// The maths crate of the workspace passes.
    #[test]
    fn the_maths_crate_names_no_library_in_its_public_signatures() -> Result<()> {
        let source = math_source(&Path::new(env!("CARGO_MANIFEST_DIR")).join(".."));
        assert!(
            source.ends_with("crates/t3dd_math/src"),
            "{}",
            source.display()
        );
        let report = check(&source)?;
        assert!(report.files > 0);
        assert_eq!(report.exposed, [], "{report:?}");
        Ok(())
    }
}
