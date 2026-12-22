//! Where the compiler looks for the file of a module a source declares, written once: the walk
//! of the modules of the check of the hard-coded values, the rule of the sources of the crate
//! graph, and the files a crate compiles as its own for the check of the build settings.
//!
//! The rule is the language's (the Rust Reference, « Module source filenames » and « The path
//! attribute ») and `rustc`'s (`rustc_expand::module`). The modules of a file lie in a folder of
//! its name beside it, or beside it for the root of a crate, a `mod.rs`, and a file a `#[path]`
//! or an `include!` names. A `#[path]` starts from the folder of the file, or from the one the
//! inline modules around it give; on a module written inline, it names the folder of its
//! modules. Under `cfg_attr`, the condition is not judged: every place is told.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use syn::ext::IdentExt;
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Attribute, ItemMod, Meta, Token};

use super::reader::text_of;
use crate::bench_projects::plain_relative;
use crate::math_api::RUST_EXTENSION;

/// Fixed (format): the attribute that gives a module the file of its code, `#[path = "…"]`.
pub(crate) const PATH_ATTRIBUTE: &str = "path";

/// Fixed (format): the attribute that gives other attributes under a condition,
/// `#[cfg_attr(<condition>, …)]`.
pub(crate) const CONDITIONAL_ATTRIBUTE: &str = "cfg_attr";

/// An inline module around a declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineModule {
    /// Its name.
    pub name: String,
    /// The folders its modules may lie in, as [`written_places`] reads them.
    pub places: Vec<Option<String>>,
}

impl InlineModule {
    /// The inline module `module`.
    pub(crate) fn of(module: &ItemMod) -> Self {
        Self {
            name: module.ident.unraw().to_string(),
            places: written_places(&module.attrs),
        }
    }
}

/// A module whose code lies in another file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredModule {
    /// The inline modules around the declaration, outermost first.
    pub within: Vec<InlineModule>,
    /// Its name.
    pub name: String,
    /// The places its attributes may give, as [`written_places`] reads them.
    pub places: Vec<Option<String>>,
}

impl DeclaredModule {
    /// Whether a path places it: its own, or that of an inline module around it.
    pub(crate) fn placed_by_a_path(&self) -> bool {
        let given = |places: &[Option<String>]| places.iter().any(Option::is_some);
        given(&self.places) || self.within.iter().any(|inline| given(&inline.places))
    }

    /// The module `module`, declared inside the inline modules `within`.
    fn of(module: &ItemMod, within: &[InlineModule]) -> Self {
        let InlineModule { name, places } = InlineModule::of(module);
        Self {
            within: within.to_vec(),
            name,
            places,
        }
    }
}

/// The modules a source declares in other files that the walk of the modules follows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Modules {
    /// The modules of tests, left out: those declared in another file (`#[cfg(test)] mod tests;`),
    /// alone or within an inline module of tests, at any depth.
    pub tests: Vec<DeclaredModule>,
    /// The other modules whose file a `#[path]` may name.
    pub by_path: Vec<DeclaredModule>,
}

impl Modules {
    /// Adds `module`, declared inside the inline modules `within`, code of tests when
    /// `of_tests` says so. One of tests written inline gives the modules it declares in other
    /// files.
    pub(crate) fn add(&mut self, module: &ItemMod, within: &[InlineModule], of_tests: bool) {
        if of_tests {
            let mut found = Declared {
                within: within.to_vec(),
                modules: std::mem::take(&mut self.tests),
            };
            found.visit_item_mod(module);
            self.tests = found.modules;
        } else if module.content.is_none() && names_a_path(&module.attrs) {
            self.by_path.push(DeclaredModule::of(module, within));
        }
    }
}

/// Every module `parsed` declares in another file, at any depth of its inline modules.
pub(crate) fn declared_in(parsed: &syn::File) -> Vec<DeclaredModule> {
    let mut found = Declared {
        within: Vec::new(),
        modules: Vec::new(),
    };
    found.visit_file(parsed);
    found.modules
}

/// The visitor of [`declared_in`].
struct Declared {
    within: Vec<InlineModule>,
    modules: Vec<DeclaredModule>,
}

impl<'ast> Visit<'ast> for Declared {
    fn visit_item_mod(&mut self, module: &'ast ItemMod) {
        if module.content.is_none() {
            self.modules.push(DeclaredModule::of(module, &self.within));
            return;
        }
        self.within.push(InlineModule::of(module));
        visit::visit_item_mod(self, module);
        self.within.pop();
    }
}

/// The places the attributes `attrs` of a module may give it: the path of each `#[path = "…"]`
/// under `#[cfg_attr(<condition>, …)]`, at any depth, up to the first written plainly, which
/// always holds; without one, `None` too, the place of its name.
pub(crate) fn written_places(attrs: &[Attribute]) -> Vec<Option<String>> {
    let mut places = Vec::new();
    for attr in attrs {
        paths_in(&attr.meta, &mut places);
        if named(attr.path(), PATH_ATTRIBUTE) {
            return places;
        }
    }
    places.push(None);
    places
}

/// Whether the attributes `attrs` of a module may give it a path.
pub(crate) fn names_a_path(attrs: &[Attribute]) -> bool {
    written_places(attrs).iter().any(Option::is_some)
}

/// Adds to `places` every path the attribute `meta` gives, plainly or under `cfg_attr`.
fn paths_in(meta: &Meta, places: &mut Vec<Option<String>>) {
    match meta {
        Meta::NameValue(pair) if named(&pair.path, PATH_ATTRIBUTE) => {
            places.extend(text_of(&pair.value).map(Some));
        }
        Meta::List(list) if named(&list.path, CONDITIONAL_ATTRIBUTE) => {
            let given = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated);
            for inner in given.into_iter().flatten().skip(1) {
                paths_in(&inner, places);
            }
        }
        _ => {}
    }
}

/// Whether `path` is the single name `name`, written raw (`r#…`) or not.
fn named(path: &syn::Path, name: &str) -> bool {
    path.get_ident().is_some_and(|ident| ident.unraw() == name)
}

/// A place a module may lie at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModulePlace {
    /// Its file; one found by its name may be a `mod.rs` in the folder of that name instead.
    pub(crate) file: PathBuf,
    /// Whether a `#[path]` names it.
    pub(crate) by_path: bool,
}

/// The places the module `module`, declared in `file`, may lie at. `beside` says whether the
/// modules of `file` lie in its own folder, or in a folder of its name beside it.
pub(crate) fn module_places(
    file: &Path,
    beside: bool,
    module: &DeclaredModule,
) -> Vec<ModulePlace> {
    let Some(folder) = file.parent() else {
        return Vec::new();
    };
    // Each folder the declaration may lie in, with the name of the file as long as no folder of
    // it was entered: a `#[path]` starts above it, a name enters it.
    let own = if beside { None } else { file.file_stem() };
    let mut folders = vec![(folder.to_path_buf(), own)];
    for inline in &module.within {
        folders = folders
            .iter()
            .flat_map(|(folder, own)| {
                inline.places.iter().map(|place| match place {
                    Some(path) => (folder.join(path), None),
                    None => (entered(folder, *own).join(&inline.name), None),
                })
            })
            .collect();
    }
    folders
        .iter()
        .flat_map(|(folder, own)| {
            module.places.iter().map(|place| match place {
                Some(path) => folder.join(path),
                None => entered(folder, *own)
                    .join(&module.name)
                    .with_extension(RUST_EXTENSION),
            })
        })
        .zip(module.places.iter().cycle())
        .map(|(place, written)| ModulePlace {
            // Its `.` and `..` resolved as written: a place is compared with the files read.
            file: plain_relative(Path::new(""), &place).unwrap_or(place),
            by_path: written.is_some(),
        })
        .collect()
}

/// The folder `own` of `folder`, when the modules of a file lie in a folder of its name.
fn entered(folder: &Path, own: Option<&OsStr>) -> PathBuf {
    own.map_or_else(|| folder.to_path_buf(), |own| folder.join(own))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::{Error, Result};

    /// The places of the modules `text` declares, as the file `file`.
    fn places(file: &str, beside: bool, text: &str) -> Result<Vec<(String, bool)>> {
        let declared =
            crate::math_api::with_rust_text(text, declared_in).map_err(|error| Error::Failed {
                message: error.to_string(),
            })?;
        Ok(declared
            .iter()
            .flat_map(|module| module_places(Path::new(file), beside, module))
            .map(|place| (crate::math_api::joined(&place.file), place.by_path))
            .collect())
    }

    /// Each place is the one `rustc` looks at, for a file whose modules lie beside it and for
    /// another.
    #[test]
    fn a_module_is_looked_for_where_the_compiler_does() -> Result<()> {
        for (text, beside, in_its_folder) in [
            ("mod m;", "src/m.rs", "src/a/m.rs"),
            ("#[path = \"x.rs\"] mod m;", "src/x.rs", "src/x.rs"),
            ("#[path = \"../x.rs\"] mod m;", "x.rs", "x.rs"),
            ("mod i { mod m; }", "src/i/m.rs", "src/a/i/m.rs"),
            (
                "mod i { #[path = \"x.rs\"] mod m; }",
                "src/i/x.rs",
                "src/a/i/x.rs",
            ),
            (
                "#[path = \"d\"] mod i { mod m; }",
                "src/d/m.rs",
                "src/d/m.rs",
            ),
            (
                "#[path = \"d\"] mod i { mod j { #[path = \"x.rs\"] mod m; } }",
                "src/d/j/x.rs",
                "src/d/j/x.rs",
            ),
            (
                "mod r#type { mod r#fn; }",
                "src/type/fn.rs",
                "src/a/type/fn.rs",
            ),
        ] {
            let by_path = text.contains("\"] mod m;");
            assert_eq!(
                places("src/a.rs", true, text)?,
                [(beside.to_owned(), by_path)],
                "{text}"
            );
            assert_eq!(
                places("src/a.rs", false, text)?,
                [(in_its_folder.to_owned(), by_path)],
                "{text}"
            );
        }
        Ok(())
    }

    /// Every path a condition may give is told, with the place of the name when none is sure.
    #[test]
    fn every_path_under_a_condition_is_told() -> Result<()> {
        let files = |text: &str| -> Result<Vec<String>> {
            Ok(places("src/lib.rs", true, text)?
                .into_iter()
                .map(|(file, _)| file)
                .collect())
        };
        assert_eq!(
            files(
                "#[cfg_attr(unix, path = \"u.rs\")]\n\
                 #[cfg_attr(windows, cfg_attr(test, path = \"w.rs\"))]\nmod m;"
            )?,
            ["src/u.rs", "src/w.rs", "src/m.rs"]
        );
        assert_eq!(
            files(
                "#[cfg_attr(unix, path = \"u.rs\")]\n#[path = \"p.rs\"]\n\
                 #[cfg_attr(windows, path = \"w.rs\")]\nmod m;"
            )?,
            ["src/u.rs", "src/p.rs"]
        );
        assert_eq!(
            files("#[cfg_attr(unix, path = \"u\")]\nmod i { mod m; }")?,
            ["src/u/m.rs", "src/i/m.rs"]
        );
        Ok(())
    }
}
