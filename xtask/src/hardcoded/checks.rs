//! What the join of the constants of settings reads of the checks of the sets (reglages.md,
//! amendment 19, points 46 and 59 (c)): a bound the attribute of a setting cannot say (a range
//! with a hole) lives in a constant `Setting bound (<key>):` that the check of its set reads, and
//! the join admits it when that check names it. One file gives each set the derivation declares
//! with a check (`#[settings(domain = "…", check = function)]`), the names of its settings, and
//! each function with the constants its body names and the functions it calls; the check of
//! [`super::check`] follows the calls, by name within the crate.

use std::collections::{HashMap, HashSet};

use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{
    Attribute, Expr, ExprCall, ExprLit, ExprPath, Fields, ImplItemFn, ItemFn, ItemImpl, ItemMod,
    ItemStruct, Lit, Macro, Meta, Token,
};

use super::reader::test_only;

/// The attribute of the derivation that declares a set of settings.
const SETTINGS_ATTRIBUTE: &str = "settings";

/// The argument of that attribute that names the domain of the set.
const DOMAIN_ARGUMENT: &str = "domain";

/// The argument of that attribute that names the check of the set.
const CHECK_ARGUMENT: &str = "check";

/// The attribute of the reflection, where a field may be renamed.
const REFLECT_ATTRIBUTE: &str = "reflect";

/// The argument of the reflection that renames a field.
const RENAME_ARGUMENT: &str = "rename";

/// What joins the domain of a set and the name of one of its settings, in a key.
const KEY_SEPARATOR: &str = ".";

/// What separates the parts of a path of Rust, as a path is written back.
const PATH_SEPARATOR: &str = "::";

/// A set of settings with a check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetCheck {
    /// The domain of its settings.
    pub domain: String,
    /// The name of its check, the last part of the path written.
    pub check: String,
    /// The names of its settings, in the order of its fields.
    pub settings: Vec<String>,
}

/// A function, by its name, with what its body names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionNames {
    /// Its name.
    pub name: String,
    /// The constants its body names, as written (`REREAD_INTERVAL_LEAST_MS`, `Self::MOST`).
    pub constants: Vec<String>,
    /// The functions its body calls by a path, by the last part of the path.
    pub calls: Vec<String>,
}

/// What one file holds for the join.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Read {
    /// The sets with a check, in their order in the file.
    pub sets: Vec<SetCheck>,
    /// The functions, in their order in the file; the code of tests left out.
    pub functions: Vec<FunctionNames>,
}

/// A constant that the check of the set of a setting names: a bound the join admits for the
/// setting `key` (point 46).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedBound {
    /// The setting.
    pub key: String,
    /// The constant, as the check writes it.
    pub written: String,
}

/// Reads the tree `file`.
pub fn read(file: &syn::File) -> Read {
    let mut reader = FileReader::default();
    reader.visit_file(file);
    reader.read
}

/// The constants the checks of the sets of `crates` name, for each setting of each set: the
/// body of the check and of every function it calls, by name, in the crate of the set. `crates`
/// gives, for each file read, its crate and what it holds.
pub fn checked_bounds(crates: &[(String, &Read)]) -> Vec<CheckedBound> {
    let mut functions: HashMap<(&str, &str), Vec<&FunctionNames>> = HashMap::new();
    for (crate_name, read) in crates {
        for function in &read.functions {
            functions
                .entry((crate_name.as_str(), function.name.as_str()))
                .or_default()
                .push(function);
        }
    }
    let mut bounds = Vec::new();
    for (crate_name, read) in crates {
        for set in &read.sets {
            let mut named: Vec<&str> = Vec::new();
            let mut seen: HashSet<&str> = HashSet::new();
            let mut next = vec![set.check.as_str()];
            while let Some(name) = next.pop() {
                if !seen.insert(name) {
                    continue;
                }
                for function in functions
                    .get(&(crate_name.as_str(), name))
                    .into_iter()
                    .flatten()
                {
                    named.extend(function.constants.iter().map(String::as_str));
                    next.extend(function.calls.iter().map(String::as_str));
                }
            }
            named.sort_unstable();
            named.dedup();
            for setting in &set.settings {
                let key = [set.domain.as_str(), setting.as_str()].join(KEY_SEPARATOR);
                bounds.extend(named.iter().map(|written| CheckedBound {
                    key: key.clone(),
                    written: (*written).to_owned(),
                }));
            }
        }
    }
    bounds
}

/// The arguments of the attribute `attr`, when they read as a list of items.
fn attribute_arguments(attr: &Attribute) -> Option<Punctuated<Meta, Token![,]>> {
    attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
        .ok()
}

/// The value of the argument `name` among `arguments`, as a text: `domain = "task"`.
fn text_argument(arguments: &Punctuated<Meta, Token![,]>, name: &str) -> Option<String> {
    arguments.iter().find_map(|argument| match argument {
        Meta::NameValue(pair) if pair.path.is_ident(name) => match &pair.value {
            Expr::Lit(ExprLit {
                lit: Lit::Str(text),
                ..
            }) => Some(text.value()),
            _ => None,
        },
        _ => None,
    })
}

/// The last part of the path the argument `name` among `arguments` gives: `check = task_valid`.
fn path_argument(arguments: &Punctuated<Meta, Token![,]>, name: &str) -> Option<String> {
    arguments.iter().find_map(|argument| match argument {
        Meta::NameValue(pair) if pair.path.is_ident(name) => match &pair.value {
            Expr::Path(path) => path
                .path
                .segments
                .last()
                .map(|segment| segment.ident.to_string()),
            _ => None,
        },
        _ => None,
    })
}

/// The set of settings `item` declares with a check, if it does.
fn set_check(item: &ItemStruct) -> Option<SetCheck> {
    let arguments = item
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident(SETTINGS_ATTRIBUTE))
        .find_map(attribute_arguments)?;
    let domain = text_argument(&arguments, DOMAIN_ARGUMENT)?;
    let check = path_argument(&arguments, CHECK_ARGUMENT)?;
    let Fields::Named(fields) = &item.fields else {
        return None;
    };
    let settings = fields
        .named
        .iter()
        .filter_map(|field| {
            let renamed = field
                .attrs
                .iter()
                .filter(|attr| attr.path().is_ident(REFLECT_ATTRIBUTE))
                .filter_map(attribute_arguments)
                .find_map(|arguments| text_argument(&arguments, RENAME_ARGUMENT));
            renamed.or_else(|| field.ident.as_ref().map(ToString::to_string))
        })
        .collect();
    Some(SetCheck {
        domain,
        check,
        settings,
    })
}

/// Whether `name` is written as a constant: capitals, with a letter.
fn constant_name(name: &str) -> bool {
    name.chars().any(|letter| letter.is_ascii_uppercase())
        && !name.chars().any(|letter| letter.is_ascii_lowercase())
}

/// The visitor of one file.
#[derive(Default)]
struct FileReader {
    read: Read,
}

impl FileReader {
    /// Notes the function `name`, whose body `read` reads.
    fn function(&mut self, name: String, read: impl FnOnce(&mut BodyReader)) {
        let mut body = BodyReader::default();
        read(&mut body);
        self.read.functions.push(FunctionNames {
            name,
            constants: body.constants,
            calls: body.calls,
        });
    }
}

impl<'ast> Visit<'ast> for FileReader {
    fn visit_item_mod(&mut self, module: &'ast ItemMod) {
        if !test_only(&module.attrs) {
            visit::visit_item_mod(self, module);
        }
    }

    fn visit_item_impl(&mut self, block: &'ast ItemImpl) {
        if !test_only(&block.attrs) {
            visit::visit_item_impl(self, block);
        }
    }

    fn visit_item_struct(&mut self, item: &'ast ItemStruct) {
        if !test_only(&item.attrs)
            && let Some(set) = set_check(item)
        {
            self.read.sets.push(set);
        }
    }

    fn visit_item_fn(&mut self, item: &'ast ItemFn) {
        if !test_only(&item.attrs) {
            self.function(item.sig.ident.to_string(), |body| {
                body.visit_block(&item.block);
            });
        }
    }

    fn visit_impl_item_fn(&mut self, item: &'ast ImplItemFn) {
        if !test_only(&item.attrs) {
            self.function(item.sig.ident.to_string(), |body| {
                body.visit_block(&item.block);
            });
        }
    }
}

/// The visitor of the body of one function.
#[derive(Default)]
struct BodyReader {
    constants: Vec<String>,
    calls: Vec<String>,
}

impl<'ast> Visit<'ast> for BodyReader {
    fn visit_expr_path(&mut self, expr: &'ast ExprPath) {
        if expr
            .path
            .segments
            .last()
            .is_some_and(|last| constant_name(&last.ident.to_string()))
        {
            let written: Vec<String> = expr
                .path
                .segments
                .iter()
                .map(|segment| segment.ident.to_string())
                .collect();
            self.constants.push(written.join(PATH_SEPARATOR));
        }
    }

    fn visit_expr_call(&mut self, call: &'ast ExprCall) {
        if let Expr::Path(function) = &*call.func
            && let Some(last) = function.path.segments.last()
        {
            self.calls.push(last.ident.to_string());
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_macro(&mut self, mac: &'ast Macro) {
        if let Ok(arguments) = mac.parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated)
        {
            for argument in &arguments {
                self.visit_expr(argument);
            }
        }
    }
}
