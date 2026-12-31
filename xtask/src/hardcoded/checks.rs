//! What the join of the constants of settings reads of the checks of the sets (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md,
//! `194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 46 and
//! `195-reglages-decision-019-3-les-defauts-ou-un-fait.md` point 59 (c)):
//! a bound the attribute of a setting cannot say (a range
//! with a hole) lives in a constant `Setting bound (<key>):` that the check of its set reads, and
//! the join admits it when that check names it. The reader of a file gives, when it is asked,
//! each set the derivation declares with a check (`#[settings(domain = "…", check = function)]`)
//! with the keys of its settings, and each function with the constants its body names and the
//! functions it calls; [`checked_bounds`] follows the calls, by name within the crate.

use std::collections::{HashMap, HashSet};

use syn::ext::IdentExt;
use syn::punctuated::Punctuated;
use syn::{Attribute, Expr, Fields, ItemStruct, Meta, Token, Type};

use super::reader::{last_name, text_of};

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

/// What joins the parts of the key of a setting: its domain and its name.
pub const KEY_SEPARATOR: &str = ".";

/// The type of a field that is a setting per key, by the last part of its path, as the
/// derivation reads it. A copy of the name the derivation of `t3dd_settings_macros` reads: a
/// crate of procedural macros exports no constant, so the tool cannot read the name there.
const KEYED_SETTING: &str = "KeyedSetting";

/// The last part of the key of a setting per key, as the derivation writes it: a copy of the
/// derivation's, for the same reason as [`KEYED_SETTING`].
const KEY_SEGMENT: &str = "*";

/// A set of settings with a check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetCheck {
    /// The name of its check, the last part of the path written.
    pub check: String,
    /// The keys of its settings, in the order of its fields, as the derivation names them:
    /// `domain.name`, `domain.name.*` for a setting per key.
    pub keys: Vec<String>,
}

/// A function, by its name, with what its body names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
/// setting `key` (`194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 46).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedBound {
    /// The setting.
    pub key: String,
    /// The constant, as the check writes it.
    pub written: String,
}

/// The constants the checks of the sets of `crates` name, for each setting of each set: the
/// body of the check and of every function it calls, by name, in the crate of the set. `crates`
/// gives, for each file read, its crate and what it holds.
pub fn checked_bounds(crates: &[(String, Read)]) -> Vec<CheckedBound> {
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
            for key in &set.keys {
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

/// The value the argument `name` among `arguments` is given: `domain = "task"`.
fn argument<'a>(arguments: &'a Punctuated<Meta, Token![,]>, name: &str) -> Option<&'a Expr> {
    arguments.iter().find_map(|argument| match argument {
        Meta::NameValue(pair) if pair.path.is_ident(name) => Some(&pair.value),
        _ => None,
    })
}

/// The set of settings `item` declares with a check, if it does: its keys named as the
/// derivation names them, a raw identifier without its `r#`, a setting per key ending in `.*`.
pub fn set_check(item: &ItemStruct) -> Option<SetCheck> {
    let arguments = item
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident(SETTINGS_ATTRIBUTE))
        .find_map(attribute_arguments)?;
    let domain = argument(&arguments, DOMAIN_ARGUMENT).and_then(text_of)?;
    let check = match argument(&arguments, CHECK_ARGUMENT)? {
        Expr::Path(path) => last_name(&path.path)?,
        _ => return None,
    };
    let Fields::Named(fields) = &item.fields else {
        return None;
    };
    let keys = fields
        .named
        .iter()
        .filter_map(|field| {
            let renamed = field
                .attrs
                .iter()
                .filter(|attr| attr.path().is_ident(REFLECT_ATTRIBUTE))
                .filter_map(attribute_arguments)
                .find_map(|arguments| argument(&arguments, RENAME_ARGUMENT).and_then(text_of));
            let name =
                renamed.or_else(|| field.ident.as_ref().map(|ident| ident.unraw().to_string()))?;
            let mut key = [domain.as_str(), name.as_str()].join(KEY_SEPARATOR);
            if keyed(&field.ty) {
                key.push_str(KEY_SEPARATOR);
                key.push_str(KEY_SEGMENT);
            }
            Some(key)
        })
        .collect();
    Some(SetCheck { check, keys })
}

/// Whether a field of the type `ty` is a setting per key.
fn keyed(ty: &Type) -> bool {
    match ty {
        Type::Path(path) => last_name(&path.path).is_some_and(|name| name == KEYED_SETTING),
        _ => false,
    }
}

/// Whether `name` is written as a constant: capitals, with a letter.
pub fn constant_name(name: &str) -> bool {
    name.chars().any(|letter| letter.is_ascii_uppercase())
        && !name.chars().any(|letter| letter.is_ascii_lowercase())
}
