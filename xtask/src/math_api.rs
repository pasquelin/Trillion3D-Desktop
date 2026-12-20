//! `dev.math_api.check`: no public signature of the maths crate names the library it wraps
//! (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md §3.11.4, docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md §15.8).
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
//! It is a reading of the text, as `syn` parses each file: a name brought by `use`, by
//! `extern crate … as` or by a type alias is followed through every module of the crate, from
//! one file to another, and in the modules written inside the one that brings it; a name a macro
//! brings is not. A file is the module its place names: an attribute `path` is not read.
//! Every item marked `pub` counts as public, whatever module holds it: within that reading, the
//! check is stricter than the public interface, never looser. What a test compiles only
//! (`#[cfg(test)]`) is left out.

use std::collections::{BTreeMap, BTreeSet};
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
use crate::hardcoded::reader::test_only;
use crate::words::action;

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

/// A public signature that names a wrapped library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exposed {
    /// The file, relative to the source of the crate, with `/` between its parts.
    pub file: String,
    /// The item, as `fn name`, `struct Name`, `impl …`.
    pub item: String,
    /// The line of the signature, from 1: that of its keyword, past its documentation and its
    /// attributes (`proc-macro2` keeps the positions, its option `span-locations`:
    /// docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, amendment 15).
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
    t3dd_base::saturated_u32(span.start().line)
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
/// the traits the crate keeps to itself, the names its modules bind and its signatures. A trait
/// or a name may be defined in a file read after one that uses it: each signature is kept with
/// the paths it names, and judged once every file is read.
pub fn check(source: &Path) -> Result<MathApiReport> {
    let files = rust_files(source)?;
    let mut private_traits = Vec::new();
    let mut names = Names::default();
    let mut shown_items = Vec::new();
    for file in &files {
        let relative = file.strip_prefix(source).unwrap_or(file);
        let shown = joined(relative);
        let module = module_of(relative);
        with_rust_file(file, |parsed| {
            private_traits_of(&parsed.items, &mut private_traits);
            names.read(&parsed.items, &module, &module);
            Reader {
                file: &shown,
                module,
                implemented: None,
                header: None,
                shown: &mut shown_items,
                line: 0,
            }
            .items(&parsed.items);
        })?;
    }
    let mut exposed = Vec::new();
    // The headers that name a library: what their implementation holds is said with them.
    let mut refused_headers = BTreeSet::new();
    for (index, shown) in shown_items.into_iter().enumerate() {
        let kept_inside = shown
            .implemented
            .as_ref()
            .is_some_and(|name| private_traits.contains(name))
            || shown
                .header
                .is_some_and(|header| refused_headers.contains(&header));
        let found = shown
            .paths
            .iter()
            .find_map(|path| Some((path, names.library(&shown.module, path)?)));
        let Some((path, library)) = found else {
            continue;
        };
        refused_headers.insert(index);
        if !kept_inside {
            let item = shown.named.iter().find(|(_, named)| named == path);
            exposed.push(Exposed {
                file: shown.file,
                item: item.map_or(shown.item, |(name, _)| format!("use {name}")),
                line: shown.line,
                library,
            });
        }
    }
    Ok(MathApiReport {
        files: files.len(),
        exposed,
    })
}

/// A path as the source writes it, part by part: `crate::simd::Lane`.
type Segments = Vec<String>;

/// The module of the file `relative` to the source: the folders above it, then its name, but for
/// the root of the crate and a `mod.rs`, which are the module of their folder.
fn module_of(relative: &Path) -> Segments {
    let mut parts: Segments = relative
        .with_extension("")
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    if parts
        .last()
        .is_some_and(|last| MODULE_ROOTS.contains(&last.as_str()))
    {
        parts.pop();
    }
    parts
}

/// The names, without their extension, of the files that are the module of their folder.
const MODULE_ROOTS: &[&str] = &["lib", "main", "mod"];

/// The names one module binds.
#[derive(Debug, Default)]
struct ModuleNames {
    /// The module of the file that holds it: the names of the modules between the two are read
    /// too, stricter than the language, which a nested module asks `super` for.
    file: Segments,
    /// Each name, with the paths it stands for: one for a `use`, those of its type for an alias.
    bound: Vec<(String, Vec<Segments>)>,
    /// The paths whose every name is brought (`use path::*`).
    globs: Vec<Segments>,
}

/// The names the modules of a crate bind, to follow a path to a wrapped library.
#[derive(Debug, Default)]
struct Names {
    modules: BTreeMap<Segments, ModuleNames>,
    /// The names `extern crate … as` binds at the root: read from every module.
    externs: Vec<(String, Segments)>,
}

impl Names {
    /// Reads the names `items`, the items of the module `module` of the file whose module is
    /// `file`, bind, and those of the modules written inside.
    fn read(&mut self, items: &[Item], module: &[String], file: &[String]) {
        let mut names = ModuleNames {
            file: file.to_vec(),
            ..ModuleNames::default()
        };
        for item in items {
            match item {
                Item::Use(used) => {
                    for (name, path) in uses_of(&used.tree) {
                        if name == GLOB_NAME {
                            names.globs.push(path);
                        } else {
                            names.bound.push((name, vec![path]));
                        }
                    }
                }
                Item::ExternCrate(declared) => {
                    let path = vec![declared.ident.to_string()];
                    if let Some((_, name)) = &declared.rename {
                        if module.is_empty() {
                            self.externs.push((name.to_string(), path.clone()));
                        }
                        names.bound.push((name.to_string(), vec![path]));
                    }
                }
                Item::Type(alias) => {
                    let mut paths = Vec::new();
                    visit_type(&alias.ty, &mut paths);
                    names.bound.push((alias.ident.to_string(), paths));
                }
                Item::Mod(inner) if !test_only(&inner.attrs) => {
                    if let Some((_, items)) = &inner.content {
                        self.read(items, &child(module, &inner.ident.to_string()), file);
                    }
                }
                _ => {}
            }
        }
        // Two files of one module (`a.rs` and `a/mod.rs`) do not compile together: the names
        // of both are read all the same.
        let known = self.modules.entry(module.to_vec()).or_default();
        known.file = names.file;
        known.bound.extend(names.bound);
        known.globs.extend(names.globs);
    }

    /// The wrapped library the path `path`, written in the module `from`, leads to.
    fn library(&self, from: &[String], path: &[String]) -> Option<String> {
        self.follow(from, path, &mut Trail::default())
    }

    /// [`Names::library`], past what `trail` holds.
    fn follow(&self, from: &[String], path: &[String], trail: &mut Trail) -> Option<String> {
        let (first, rest) = path.split_first()?;
        if !trail.followed.insert((from.to_vec(), path.to_vec())) {
            return None;
        }
        match first.as_str() {
            "crate" => return self.inside(&[], rest, trail),
            "self" => return self.inside(from, rest, trail),
            "super" => {
                let (_, above) = from.split_last()?;
                return if rest.first().is_some_and(|next| next == "super") {
                    self.follow(above, rest, trail)
                } else {
                    self.inside(above, rest, trail)
                };
            }
            library if WRAPPED_LIBRARIES.contains(&library) => return Some(first.clone()),
            _ => {}
        }
        let file = self
            .modules
            .get(from)
            .map_or(from.len(), |names| names.file.len());
        (file..=from.len())
            .rev()
            .find_map(|end| self.inside(&from[..end], path, trail))
            .or_else(|| {
                let (_, library) = self.externs.iter().find(|(name, _)| name == first)?;
                self.follow(&[], library, trail)
            })
    }

    /// The wrapped library the path `path`, read inside the module `module`, leads to: through a
    /// name it binds, a module under it, or a module whose every name it brings. A library whose
    /// every name is brought is not followed: that import is refused itself.
    fn inside(&self, module: &[String], path: &[String], trail: &mut Trail) -> Option<String> {
        let (first, rest) = path.split_first()?;
        let names = self.modules.get(module);
        for (index, (name, starts)) in names
            .iter()
            .flat_map(|names| names.bound.iter().enumerate())
        {
            if name != first {
                continue;
            }
            let found = trail.through((module.to_vec(), Brought::Name(index)), |trail| {
                starts.iter().find_map(|start| {
                    let onward: Segments = start.iter().chain(rest).cloned().collect();
                    self.follow(module, &onward, trail)
                })
            });
            if found.is_some() {
                return found;
            }
        }
        if let Some(library) = self.inside(&child(module, first), rest, trail) {
            return Some(library);
        }
        names
            .iter()
            .flat_map(|names| names.globs.iter().enumerate())
            .find_map(|(index, glob)| {
                trail.through((module.to_vec(), Brought::Every(index)), |trail| {
                    if self.follow(module, glob, &mut trail.clone()).is_some() {
                        return None;
                    }
                    let onward: Segments = glob.iter().chain(path).cloned().collect();
                    self.follow(module, &onward, trail)
                })
            })
    }
}

/// What a module brings from elsewhere, by its place among its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Brought {
    /// One name.
    Name(usize),
    /// Every name of a path.
    Every(usize),
}

/// The way of one search through the names, so that it ends whatever the names bring: modules
/// that bring one another, and a name that stands for a path through itself (`use a::a`).
#[derive(Debug, Clone, Default)]
struct Trail {
    /// The paths followed, each from its module: not followed again.
    followed: BTreeSet<(Segments, Segments)>,
    /// What the way goes through now, each once.
    through: BTreeSet<(Segments, Brought)>,
}

impl Trail {
    /// What `search` finds going through `brought`; nothing when the way goes through it already.
    fn through(
        &mut self,
        brought: (Segments, Brought),
        search: impl FnOnce(&mut Self) -> Option<String>,
    ) -> Option<String> {
        if !self.through.insert(brought.clone()) {
            return None;
        }
        let found = search(self);
        self.through.remove(&brought);
        found
    }
}

/// The path of the module `name` of the module `module`.
fn child(module: &[String], name: &str) -> Segments {
    let mut path = module.to_vec();
    path.push(name.to_owned());
    path
}

/// What `read` draws from the file of Rust `file`, read as a tree of `syn`. The tree is let go
/// before this returns, read or not, and so is what `proc-macro2` keeps on this thread for its
/// positions (a copy of the file and its starts of lines): whatever `read` keeps holds no
/// position, and a process that reads many files holds one at a time.
pub fn with_rust_file<T>(file: &Path, read: impl FnOnce(&syn::File) -> T) -> Result<T> {
    let text = fs::read_to_string(file).map_err(Error::io(action::READ, file))?;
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
        for entry in
            fs::read_dir(&directory).map_err(Error::io(action::READ_DIRECTORY, &directory))?
        {
            let entry = entry.map_err(Error::io(action::READ_DIRECTORY, &directory))?;
            let path = entry.path();
            let kind = entry
                .file_type()
                .map_err(Error::io(action::READ_KIND, &path))?;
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

/// The names a `use` tree binds, each with the path it stands for; [`GLOB_NAME`] for every name
/// of a path.
fn uses_of(tree: &UseTree) -> Vec<(String, Segments)> {
    let mut names = Vec::new();
    uses(tree, &[], &mut names);
    names
}

/// [`uses_of`], under the path `above`.
fn uses(tree: &UseTree, above: &[String], names: &mut Vec<(String, Segments)>) {
    // `self`, at the end of a path, is the path itself.
    let under = |ident: &syn::Ident| {
        if ident == "self" && !above.is_empty() {
            above.to_vec()
        } else {
            child(above, &ident.to_string())
        }
    };
    match tree {
        UseTree::Path(path) => uses(&path.tree, &under(&path.ident), names),
        UseTree::Name(name) => {
            let path = under(&name.ident);
            names.push((path.last().cloned().unwrap_or_default(), path));
        }
        UseTree::Rename(rename) => {
            names.push((rename.rename.to_string(), under(&rename.ident)));
        }
        UseTree::Group(group) => {
            for tree in &group.items {
                uses(tree, above, names);
            }
        }
        UseTree::Glob(_) => names.push((GLOB_NAME.to_owned(), above.to_vec())),
    }
}

/// The name a glob import binds, in the names of [`uses_of`]: every name of its path.
const GLOB_NAME: &str = "*";

/// Adds to `found` the paths `ty` names, and those of everything it holds.
fn visit_type(ty: &Type, found: &mut Vec<Segments>) {
    match ty {
        Type::Path(path) => {
            if let Some(qself) = &path.qself {
                visit_type(&qself.ty, found);
            }
            visit_path(&path.path, found);
        }
        Type::Reference(reference) => visit_type(&reference.elem, found),
        Type::Ptr(pointer) => visit_type(&pointer.elem, found),
        Type::Slice(slice) => visit_type(&slice.elem, found),
        Type::Array(array) => visit_type(&array.elem, found),
        Type::Paren(inner) => visit_type(&inner.elem, found),
        Type::Group(group) => visit_type(&group.elem, found),
        Type::Tuple(tuple) => {
            for element in &tuple.elems {
                visit_type(element, found);
            }
        }
        Type::FnPtr(function) => {
            for input in &function.inputs {
                visit_type(&input.ty, found);
            }
            if let ReturnType::Type(_, output) = &function.output {
                visit_type(output, found);
            }
        }
        Type::ImplTrait(bounds) => visit_bounds(bounds.bounds.iter(), found),
        Type::TraitObject(bounds) => visit_bounds(bounds.bounds.iter(), found),
        _ => {}
    }
}

/// Adds to `found` a path and those of its generic arguments.
fn visit_path(path: &syn::Path, found: &mut Vec<Segments>) {
    found.push(
        path.segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect(),
    );
    for segment in &path.segments {
        if let PathArguments::AngleBracketed(arguments) = &segment.arguments {
            for argument in &arguments.args {
                match argument {
                    GenericArgument::Type(ty) => visit_type(ty, found),
                    GenericArgument::AssocType(assoc) => visit_type(&assoc.ty, found),
                    _ => {}
                }
            }
        }
        if let PathArguments::Parenthesized(arguments) = &segment.arguments {
            for input in &arguments.inputs {
                visit_type(&input.ty, found);
            }
            if let ReturnType::Type(_, output) = &arguments.output {
                visit_type(output, found);
            }
        }
    }
}

/// Adds to `found` the paths of bounds.
fn visit_bounds<'b>(bounds: impl Iterator<Item = &'b TypeParamBound>, found: &mut Vec<Segments>) {
    for bound in bounds {
        if let TypeParamBound::Trait(bound) = bound {
            visit_path(&bound.path, found);
        }
    }
}

/// Whether a visibility is public to every crate: `pub`, not `pub(crate)` nor `pub(super)`.
pub fn public(visibility: &Visibility) -> bool {
    matches!(visibility, Visibility::Public(_))
}

/// A public signature, as it is read: judged once every file is ([`check`]).
struct Shown {
    /// The trait of its implementation, by its last name.
    implemented: Option<String>,
    /// The header of its implementation, by its place among the signatures.
    header: Option<usize>,
    file: String,
    item: String,
    line: u32,
    /// The module that holds it.
    module: Segments,
    /// The paths it names.
    paths: Vec<Segments>,
    /// For a re-export, each name it gives, with its path.
    named: Vec<(String, Segments)>,
}

/// Reads the items of one file.
struct Reader<'r> {
    file: &'r str,
    /// The module being read.
    module: Segments,
    /// The trait of the implementation being read, by its last name; `None` outside an
    /// implementation of a trait.
    implemented: Option<String>,
    /// The header of the implementation being read, by its place in `shown`.
    header: Option<usize>,
    /// The public signatures read.
    shown: &'r mut Vec<Shown>,
    /// The line of the item being read.
    line: u32,
}

impl Reader<'_> {
    fn items(&mut self, items: &[Item]) {
        for item in items {
            self.item(item);
        }
    }

    /// Records `item`, which names the paths of `ty`.
    fn found_in(&mut self, ty: &Type, item: &str) {
        let mut found = Vec::new();
        visit_type(ty, &mut found);
        self.record(found, item);
    }

    /// Records `item`, which names the paths of the signature.
    fn signature(&mut self, signature: &Signature, item: &str) {
        let mut found = Vec::new();
        for input in &signature.inputs {
            if let FnArg::Typed(typed) = input {
                visit_type(&typed.ty, &mut found);
            }
        }
        if let ReturnType::Type(_, output) = &signature.output {
            visit_type(output, &mut found);
        }
        self.generics(&signature.generics, &mut found);
        self.record(found, item);
    }

    /// Records `item`, which names the paths of its generic parameters, their bounds, their
    /// defaults and their `where` clause.
    fn generics_of(&mut self, generics: &syn::Generics, item: &str) {
        let mut found = Vec::new();
        self.generics(generics, &mut found);
        self.record(found, item);
    }

    /// Records `item` as naming the paths `found`, when it names any.
    fn record(&mut self, found: Vec<Segments>, item: &str) {
        self.record_named(found, item, Vec::new());
    }

    /// [`Reader::record`], with the names `named` a re-export gives.
    fn record_named(&mut self, paths: Vec<Segments>, item: &str, named: Vec<(String, Segments)>) {
        if paths.is_empty() {
            return;
        }
        self.shown.push(Shown {
            implemented: self.implemented.clone(),
            header: self.header,
            file: self.file.to_owned(),
            item: item.to_owned(),
            line: self.line,
            module: self.module.clone(),
            paths,
            named,
        });
    }

    /// Adds to `found` the paths of generic parameters and their bounds.
    fn generics(&self, generics: &syn::Generics, found: &mut Vec<Segments>) {
        for parameter in &generics.params {
            match parameter {
                GenericParam::Type(parameter) => {
                    visit_bounds(parameter.bounds.iter(), found);
                    if let Some((_, default)) = &parameter.default {
                        visit_type(default, found);
                    }
                }
                GenericParam::Const(parameter) => visit_type(&parameter.ty, found),
                GenericParam::Lifetime(_) => {}
            }
        }
        if let Some(clause) = &generics.where_clause {
            for predicate in &clause.predicates {
                if let WherePredicate::Type(predicate) = predicate {
                    visit_type(&predicate.bounded_ty, found);
                    visit_bounds(predicate.bounds.iter(), found);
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
            Item::Fn(function) if public(&function.vis) && !test_only(&function.attrs) => {
                let name = format!("fn {}", function.sig.ident);
                self.signature(&function.sig, &name);
            }
            Item::Struct(structure) if public(&structure.vis) && !test_only(&structure.attrs) => {
                let name = format!("struct {}", structure.ident);
                self.generics_of(&structure.generics, &name);
                self.fields(&structure.fields, &name, false);
            }
            Item::Union(union) if public(&union.vis) && !test_only(&union.attrs) => {
                let name = format!("union {}", union.ident);
                self.generics_of(&union.generics, &name);
                for field in &union.fields.named {
                    if public(&field.vis) {
                        self.found_in(&field.ty, &name);
                    }
                }
            }
            Item::Enum(enumeration)
                if public(&enumeration.vis) && !test_only(&enumeration.attrs) =>
            {
                let name = format!("enum {}", enumeration.ident);
                self.generics_of(&enumeration.generics, &name);
                for variant in &enumeration.variants {
                    self.fields(&variant.fields, &name, true);
                }
            }
            Item::Type(alias) if public(&alias.vis) && !test_only(&alias.attrs) => {
                let name = format!("type {}", alias.ident);
                self.generics_of(&alias.generics, &name);
                self.found_in(&alias.ty, &name);
            }
            Item::Const(constant) if public(&constant.vis) && !test_only(&constant.attrs) => {
                let name = format!("const {}", constant.ident);
                self.found_in(&constant.ty, &name);
            }
            Item::Static(stat) if public(&stat.vis) && !test_only(&stat.attrs) => {
                let name = format!("static {}", stat.ident);
                self.found_in(&stat.ty, &name);
            }
            Item::Use(used) if !test_only(&used.attrs) => {
                // A re-export of a library; and a glob import of one, public or not: what it
                // brings cannot be followed.
                let named: Vec<(String, Segments)> = uses_of(&used.tree)
                    .into_iter()
                    .filter(|(name, _)| public(&used.vis) || name == GLOB_NAME)
                    .collect();
                let paths = named.iter().map(|(_, path)| path.clone()).collect();
                self.record_named(paths, "use", named);
            }
            Item::Impl(implementation) if !test_only(&implementation.attrs) => {
                self.implementation(implementation);
            }
            Item::Trait(definition) if public(&definition.vis) && !test_only(&definition.attrs) => {
                self.public_trait(definition);
            }
            Item::Mod(module) if !test_only(&module.attrs) => {
                if let Some((_, items)) = &module.content {
                    let mut inner = Reader {
                        file: self.file,
                        module: child(&self.module, &module.ident.to_string()),
                        implemented: None,
                        header: None,
                        shown: self.shown,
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
        let mut found = Vec::new();
        visit_bounds(definition.supertraits.iter(), &mut found);
        self.generics(&definition.generics, &mut found);
        self.record(found, &name);
        for inner in &definition.items {
            self.line = trait_item_line(inner);
            match inner {
                syn::TraitItem::Fn(method) if !test_only(&method.attrs) => {
                    let item = format!("fn {}::{}", definition.ident, method.sig.ident);
                    self.signature(&method.sig, &item);
                }
                syn::TraitItem::Type(associated) => {
                    let item = format!("type {}::{}", definition.ident, associated.ident);
                    let mut found = Vec::new();
                    visit_bounds(associated.bounds.iter(), &mut found);
                    self.generics(&associated.generics, &mut found);
                    if let Some((_, default)) = &associated.default {
                        visit_type(default, &mut found);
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
        self.header = None;
    }

    /// The header and the items of `implementation`, as [`Reader::implementation`] reads them.
    fn implementation_parts(&mut self, implementation: &syn::ItemImpl) {
        let mut header = Vec::new();
        if let Some((path, _)) = &implementation.trait_ {
            visit_type(&implementation.self_ty, &mut header);
            visit_path(path, &mut header);
        }
        self.generics(&implementation.generics, &mut header);
        if !header.is_empty() {
            let place = self.shown.len();
            self.record(header, "impl");
            self.header = Some(place);
        }
        let inherent = implementation.trait_.is_none();
        for inner in &implementation.items {
            self.line = impl_item_line(inner);
            match inner {
                syn::ImplItem::Fn(method)
                    if (!inherent || public(&method.vis)) && !test_only(&method.attrs) =>
                {
                    let name = format!("fn {}", method.sig.ident);
                    self.signature(&method.sig, &name);
                }
                syn::ImplItem::Type(associated) if !inherent || public(&associated.vis) => {
                    let name = format!("type {}", associated.ident);
                    let mut found = Vec::new();
                    self.generics(&associated.generics, &mut found);
                    visit_type(&associated.ty, &mut found);
                    self.record(found, &name);
                }
                syn::ImplItem::Const(constant)
                    if (!inherent || public(&constant.vis)) && !test_only(&constant.attrs) =>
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

    /// What the check finds in the source of `directory`: each item exposed and its line.
    fn exposed_lines(directory: &TemporaryDirectory) -> Result<Vec<(String, u32)>> {
        Ok(check(directory.path())?
            .exposed
            .into_iter()
            .map(|exposed| (exposed.item, exposed.line))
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
        let lines = exposed_lines(&directory)?;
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
        let lines = exposed_lines(&directory)?;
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

    /// A library renamed is followed from one file to another, through the modules, a re-export,
    /// `extern crate … as` and the names of the module above, in whatever order they are written.
    #[test]
    fn a_library_renamed_elsewhere_is_followed() -> Result<()> {
        let exposed = |files: &[(&str, &str)]| -> Result<Vec<String>> {
            let directory = TemporaryDirectory::create("math-api-followed");
            for (file, text) in files {
                directory.write(file, text);
            }
            Ok(check(directory.path())?
                .exposed
                .into_iter()
                .map(|exposed| format!("{}: {}", exposed.file, exposed.item))
                .collect())
        };
        let renamed = ("raw.rs", "pub(crate) use glam::Vec3 as Raw;\n");
        for (text, item) in [
            ("pub fn f() -> crate::raw::Raw { todo!() }", "fn f"),
            ("use crate::raw::Raw as Mine;\npub fn f(m: Mine) {}", "fn f"),
            ("use super::raw;\npub struct S(pub raw::Raw);", "struct S"),
            ("use crate::raw::*;\npub type T = Raw;", "type T"),
            ("pub use crate::raw::Raw;", "use Raw"),
        ] {
            assert_eq!(
                exposed(&[renamed, ("a/mod.rs", text)])?,
                [format!("a/mod.rs: {item}")],
                "{text}"
            );
        }
        for (text, item) in [
            (
                "extern crate glam as g;\npub fn f() -> g::Vec3 { todo!() }",
                "fn f",
            ),
            ("use glam as g;\npub use g::Vec3;", "use Vec3"),
            ("use glam as g;\npub use g::*;", "use *"),
            ("pub type T = Inner;\ntype Inner = glam::Vec3;", "type T"),
            (
                "use glam::Vec3 as V;\nmod inner { type W = super::V; pub fn f(w: W) {} }",
                "fn f",
            ),
        ] {
            assert_eq!(
                exposed(&[("lib.rs", text)])?,
                [format!("lib.rs: {item}")],
                "{text}"
            );
        }
        assert_eq!(
            exposed(&[
                ("lib.rs", "extern crate glam as g;\n"),
                ("a.rs", "pub fn f() -> g::Vec3 { todo!() }\n"),
            ])?,
            ["a.rs: fn f"]
        );
        // A name of the crate, names that bring one another, and one of another module.
        for text in [
            "pub struct Raw;\npub fn f() -> Raw { todo!() }",
            "use self::b as a;\nuse self::a as b;\npub fn f() -> a::X { todo!() }",
            "pub fn f() -> Raw { todo!() }",
            "pub use raw::raw;\npub use raw::*;\npub fn f() -> raw::X { todo!() }",
            "use a::*;\nmod a { pub use super::*; }\npub fn f() -> Missing { todo!() }",
        ] {
            assert_eq!(
                exposed(&[renamed, ("lib.rs", text)])?,
                Vec::<String>::new(),
                "{text}"
            );
        }
        Ok(())
    }

    /// The maths crate of the workspace passes.
    #[test]
    fn the_maths_crate_names_no_library_in_its_public_signatures() -> Result<()> {
        let source = math_source(bench_runner::test_support::repository_root());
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
