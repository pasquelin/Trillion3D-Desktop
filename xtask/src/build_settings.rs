//! `dev.build_settings.check`: the tests of each crate that reads a numeric build setting,
//! played again with every one of its build settings at the least value it admits, then at the
//! most (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, §15; docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md §3.13). A build setting is
//! otherwise compiled at its default only, and the effect of another value seen by hand.
//!
//! The tool never knows the bounds: they are expressions of each crate. It gives the variable
//! of each setting one of the two words [`t3dd_base::BUILD_VALUE_LEAST`] and
//! [`t3dd_base::BUILD_VALUE_MOST`], which the reader of `t3dd_base` resolves to the bound at
//! compile time. Unless the range of a setting is one value, one of the two differs from its
//! default.
//!
//! The crates and their variables are read from the declarations, never written here: each
//! call of `build_setting!` that the check of the hard-coded values lists, its crate the member
//! of the workspace whose folder holds its file, and every member whose code compiles that file
//! as one of its own, by a `#[path]` on a module or an `include!` (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md,
//! `021-l-etape-build-settings-bornes-des-reglages-de-build.md` point 3): such a member compiles the setting too, read from the same variable,
//! so its tests are played with the same variables. So is every member that declares a setting
//! fixed by the build (`takes_effect = build(…)`) whose key is that of a build setting another
//! member declares: the value it shows is the constant that other member compiles, and its tests
//! prove it only with the variable set (`001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md`
//! §3.13, issue 55). A crate is tested with its own features
//! permitted on this system on (`cargo test --package` takes no feature of another member), in a
//! build directory of its own, so that the build of the workspace is not compiled again after
//! the check.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use syn::ext::IdentExt;
use syn::visit::{self, Visit};

use crate::bench_projects::plain_relative;
use crate::crate_graph::manifest::{MemberFolders, Package};
use crate::error::{Error, Result};
use crate::features::features_argument;
use crate::hardcoded::crate_roots::{BUILD_SCRIPT, CRATE_ROOT_FOLDERS, CrateRoots};
use crate::hardcoded::module_files::{
    CONDITIONAL_ATTRIBUTE, PATH_ATTRIBUTE, declared_in, module_places,
};
use crate::hardcoded::{ListedBuildSetting, MODULE_FILE, in_parallel};
use crate::math_api::{SOURCE_FOLDER, joined, with_rust_text};
use crate::process::{self, say};
use crate::words::action;

/// The two bounds every build setting of a crate is set to in turn, as the words its variable
/// takes.
pub const BOUNDS: &[&str] = &[t3dd_base::BUILD_VALUE_LEAST, t3dd_base::BUILD_VALUE_MOST];

/// Where the builds of the check go, under the root of the repository.
pub const BUILD_SETTINGS_TARGET: &str =
    t3dd_base::joined_text!(crate::workspace::DEFAULT_BUILD_FOLDER, "/build-settings");

/// What starts the line the test harness writes for a test.
const TEST_LINE_OPENING: &str = "test ";

/// What ends the line the test harness writes for a test that failed.
const FAILED_TEST_END: &str = " ... FAILED";

/// Fixed (format): the tokens of a pair `key = value` in the list of an attribute.
const PAIR_TOKENS: usize = 3;

/// Fixed (format): the macro that compiles a file in place, `include!("…")`.
const INCLUDE_MACRO: &str = "include";

/// Fixed (format): the macro that joins texts at compile time, `concat!(…)`.
const CONCAT_MACRO: &str = "concat";

/// Fixed (format): the macro that reads a variable of the build at compile time, `env!("…")`.
const ENV_MACRO: &str = "env";

/// Fixed (format): the crates of the standard library that give these macros, written
/// `std::include!` or `core::include!` as well as `include!`.
const STANDARD_CRATES: &[&str] = &["std", "core"];

/// Fixed (standard): the variable of the build that names the folder where a build script
/// writes the code it makes, which Cargo sets.
const BUILD_OUTPUT_VARIABLE: &str = "OUT_DIR";

/// Fixed (format): what marks an attribute, before its bracket.
const ATTRIBUTE_MARK: &str = "#";

/// Fixed (format): what opens an outer attribute, after its mark.
const ATTRIBUTE_BRACKET: &str = "[";

/// Fixed (format): what opens a raw name, `r#path`.
const RAW_NAME_OPENING: &str = "r#";

/// Fixed (format): what follows the name of a macro where it is called.
const MACRO_CALL: &str = "!";

/// Fixed (format): the attribute of a set of settings, `#[settings(domain = "…", …)]`.
const SETTINGS_ATTRIBUTE: &str = "settings";

/// Fixed (format): the key of that attribute that names the domain of its settings.
const DOMAIN_KEY: &str = "domain";

/// Fixed (format): the attribute of one setting, `#[setting(…)]`.
const SETTING_ATTRIBUTE: &str = "setting";

/// Fixed (format): the key of that attribute that says when a new value applies.
const TAKES_EFFECT_KEY: &str = "takes_effect";

/// Fixed (format): the value of that key for a setting fixed by the build, `build(…)`.
const BUILD_EFFECT: &str = "build";

/// Fixed (format): the attribute of the reflection of a field, whose `rename = "…"` names the
/// setting in place of the field.
const REFLECT_ATTRIBUTE: &str = "reflect";

/// Fixed (format): the key of that attribute that renames the field.
const RENAME_KEY: &str = "rename";

/// Fixed (format): what joins the domain of a set and the name of one of its settings in a key.
const KEY_SEPARATOR: &str = ".";

/// Fixed (format): what binds a key of an attribute to its value.
const VALUE_MARK: char = '=';

/// A crate that reads numeric build settings, and the variables of the build that give them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reader {
    /// The package.
    pub package: String,
    /// The variables of its build settings, sorted, each once.
    pub variables: Vec<String>,
}

/// What the tests of a crate gave with its build settings at one bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundRun {
    /// The bound, as the word its variables were given.
    pub bound: &'static str,
    /// Whether its tests built and passed.
    pub passed: bool,
    /// The tests that failed, as the test harness names them.
    pub failed_tests: Vec<String>,
}

/// What the tests of a crate gave at each bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrateRuns {
    /// The crate and its variables.
    pub reader: Reader,
    /// One run per bound, in the order of [`BOUNDS`].
    pub runs: Vec<BoundRun>,
}

impl CrateRuns {
    /// Whether every run passed.
    pub fn passed(&self) -> bool {
        self.runs.iter().all(|run| run.passed)
    }
}

/// A file that a member compiles as one of its own: its code names it by a `#[path]` on a module
/// or by an `include!`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BorrowedFile {
    /// The member whose code names the file.
    pub package: String,
    /// The file, relative to the root, its parts separated by `/`.
    pub file: String,
}

/// A setting fixed by the build (`takes_effect = build(…)`) that a member declares, by its key:
/// the value it shows is the one the build compiled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownSetting {
    /// The member whose code declares it.
    pub package: String,
    /// Its key, its domain and its name joined by a dot.
    pub key: String,
}

/// The crates of `members`, in the repository at `root`, that declare the build settings
/// `listed`, compile a file that declares one as one of their own (`borrowed`), or declare a
/// setting fixed by the build of the key of one (`shown`), by name, each with its variables. A
/// setting whose file lies in no member is refused: it would never be checked.
pub fn readers(
    root: &Path,
    members: &[Package],
    listed: &[ListedBuildSetting],
    borrowed: &[BorrowedFile],
    shown: &[ShownSetting],
) -> Result<Vec<Reader>> {
    let folders = MemberFolders::of(root, members);
    let mut variables: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for declared in listed {
        let package = folders
            .member_of(Path::new(&declared.file))
            .ok_or_else(|| Error::Failed {
                message: format!(
                    "the build setting `{}` is declared in `{}`, outside every member of the \
                     workspace: no test of a crate would read it",
                    declared.setting.key, declared.file
                ),
            })?;
        variables
            .entry(package)
            .or_default()
            .push(declared.setting.variable.clone());
        for borrower in borrowed
            .iter()
            .filter(|borrower| borrower.file == declared.file)
        {
            variables
                .entry(&borrower.package)
                .or_default()
                .push(declared.setting.variable.clone());
        }
        for holder in shown
            .iter()
            .filter(|holder| holder.key == declared.setting.key)
        {
            variables
                .entry(&holder.package)
                .or_default()
                .push(declared.setting.variable.clone());
        }
    }
    Ok(variables
        .into_iter()
        .map(|(package, mut variables)| {
            variables.sort();
            variables.dedup();
            Reader {
                package: package.to_owned(),
                variables,
            }
        })
        .collect())
}

/// The files among those of `listed` that a member of `members`, in the repository at `root`,
/// compiles as one of its own, by that member, each once. The files a member compiles are the
/// files of Rust where Cargo looks for its code (its folders `src`, `tests`, `benches` and
/// `examples`, and its `build.rs`; a member inside another read as itself), the file each of its
/// targets starts from, wherever its manifest puts it, the files these name by a `#[path]` on a
/// module, written plainly or under `cfg_attr`, or by an `include!` of a literal path, and the
/// modules those files declare in their turn. The files are read on `threads` threads, one per
/// core of the machine when 0 (`dev.hardcoded.threads`). A file where Cargo looks is parsed only
/// when its text holds such an attribute or such a call; one that is not UTF-8 or not Rust
/// compiles nothing and is passed over, as the files of a corpus of tests are. An `include!` of
/// anything but a literal path is refused, its file named: the check could not say what it
/// compiles.
pub fn borrowed_files(
    root: &Path,
    members: &[Package],
    listed: &[ListedBuildSetting],
    threads: usize,
) -> Result<Vec<BorrowedFile>> {
    let declaring: HashSet<&str> = listed
        .iter()
        .map(|declared| declared.file.as_str())
        .collect();
    if declaring.is_empty() {
        return Ok(Vec::new());
    }
    let mut files = own_files(members)?;
    // Each file a member compiles past those where Cargo looks, once for each way it is read.
    let mut met: HashSet<Compiled<'_>> = HashSet::new();
    let mut told: HashSet<(&str, PathBuf)> = HashSet::new();
    let mut borrowed = Vec::new();
    while !files.is_empty() {
        let named = in_parallel(&files, threads, &named_files)?;
        let mut next = Vec::new();
        for (compiled, targets) in files.iter().zip(named) {
            let package = compiled.package;
            if compiled.whole
                && let Some(relative) = plain_relative(root, &compiled.file)
            {
                let shown = joined(&relative);
                if declaring.contains(shown.as_str()) && told.insert((package, relative)) {
                    borrowed.push(BorrowedFile {
                        package: package.to_owned(),
                        file: shown,
                    });
                }
            }
            let targets = targets.into_iter().map(|(file, beside)| Compiled {
                package,
                file,
                beside,
                whole: true,
            });
            next.extend(targets.filter(|target| met.insert(target.clone())));
        }
        files = next;
    }
    Ok(borrowed)
}

/// The settings fixed by the build (`takes_effect = build(…)`) that `members` declare whose key
/// is that of one of the build settings `listed`, by member, each once. They are read in the files
/// of Rust where Cargo looks for the code of each member and in the files its targets start from,
/// on `threads` threads, one per core of the machine when 0 (`dev.hardcoded.threads`): the
/// fields of each structure whose `#[settings(…)]` names a domain, their keys the domain and the
/// name of the field joined by a dot, or the name `#[reflect(rename = "…")]` gives. A file is
/// parsed only when its text holds `takes_effect`; one that is absent, not UTF-8 or not Rust
/// declares nothing.
pub fn shown_settings(
    members: &[Package],
    listed: &[ListedBuildSetting],
    threads: usize,
) -> Result<Vec<ShownSetting>> {
    let keys: HashSet<&str> = listed
        .iter()
        .map(|declared| declared.setting.key.as_str())
        .collect();
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let files = own_files(members)?;
    let found = in_parallel(&files, threads, &|compiled: &Compiled<'_>| {
        fixed_by_the_build(&compiled.file)
    })?;
    let mut told: HashSet<(&str, String)> = HashSet::new();
    let mut shown = Vec::new();
    for (compiled, declared) in files.iter().zip(found) {
        for key in declared {
            if keys.contains(key.as_str()) && told.insert((compiled.package, key.clone())) {
                shown.push(ShownSetting {
                    package: compiled.package.to_owned(),
                    key,
                });
            }
        }
    }
    Ok(shown)
}

/// The keys of the settings fixed by the build the file `file` declares; none when it is absent,
/// not UTF-8, not Rust, or holds no `takes_effect` in its text.
fn fixed_by_the_build(file: &Path) -> Result<Vec<String>> {
    if !file.is_file() {
        return Ok(Vec::new());
    }
    let bytes = fs::read(file).map_err(Error::io(action::READ, file))?;
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return Ok(Vec::new());
    };
    if !text.contains(TAKES_EFFECT_KEY) {
        return Ok(Vec::new());
    }
    let mut sets = FixedSettings { keys: Vec::new() };
    Ok(with_rust_text(text, |parsed| {
        sets.visit_file(parsed);
        sets.keys
    })
    .unwrap_or_default())
}

/// The keys of the settings fixed by the build the structures of one file declare.
struct FixedSettings {
    /// The keys found, in the order of the file.
    keys: Vec<String>,
}

impl<'ast> Visit<'ast> for FixedSettings {
    fn visit_item_struct(&mut self, item: &'ast syn::ItemStruct) {
        let domain = item
            .attrs
            .iter()
            .find_map(|attribute| text_of(attribute, SETTINGS_ATTRIBUTE, DOMAIN_KEY));
        if let (Some(domain), syn::Fields::Named(fields)) = (domain, &item.fields) {
            for field in &fields.named {
                if !field.attrs.iter().any(fixed_by_the_build_attribute) {
                    continue;
                }
                let name = field
                    .attrs
                    .iter()
                    .find_map(|attribute| text_of(attribute, REFLECT_ATTRIBUTE, RENAME_KEY))
                    .or_else(|| field.ident.as_ref().map(|name| name.unraw().to_string()));
                if let Some(name) = name {
                    self.keys.push(format!("{domain}{KEY_SEPARATOR}{name}"));
                }
            }
        }
        visit::visit_item_struct(self, item);
    }
}

/// The tokens of the list of `attribute` when it is the attribute `name`, written `#[name(…)]`.
fn list_of(attribute: &syn::Attribute, name: &str) -> Option<Vec<proc_macro2::TokenTree>> {
    let syn::Meta::List(list) = &attribute.meta else {
        return None;
    };
    list.path
        .is_ident(name)
        .then(|| list.tokens.clone().into_iter().collect())
}

/// The literal text `key = "…"` gives at the top of the list of the attribute `name`, written
/// `#[name(…, key = "…", …)]`.
fn text_of(attribute: &syn::Attribute, name: &str, key: &str) -> Option<String> {
    let tokens = list_of(attribute, name)?;
    tokens.windows(PAIR_TOKENS).find_map(|three| match three {
        [
            proc_macro2::TokenTree::Ident(written),
            proc_macro2::TokenTree::Punct(mark),
            proc_macro2::TokenTree::Literal(value),
        ] if written == key && mark.as_char() == VALUE_MARK => match syn::Lit::new(value.clone()) {
            syn::Lit::Str(text) => Some(text.value()),
            _ => None,
        },
        _ => None,
    })
}

/// Whether `attribute` is `#[setting(…)]` and says `takes_effect = build(…)` at the top of its
/// list.
fn fixed_by_the_build_attribute(attribute: &syn::Attribute) -> bool {
    list_of(attribute, SETTING_ATTRIBUTE).is_some_and(|tokens| {
        tokens.windows(PAIR_TOKENS).any(|three| {
            matches!(three, [
                proc_macro2::TokenTree::Ident(written),
                proc_macro2::TokenTree::Punct(mark),
                proc_macro2::TokenTree::Ident(effect),
            ] if written == TAKES_EFFECT_KEY && mark.as_char() == VALUE_MARK && effect == BUILD_EFFECT)
        })
    })
}

/// A file a member compiles, and how it is read.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Compiled<'a> {
    /// The member.
    package: &'a str,
    /// The file; it may be absent, as the place of a module may.
    file: PathBuf,
    /// Whether its modules lie beside it, not in a folder of its name.
    beside: bool,
    /// Whether every module it declares is followed, not only those that a path places: no
    /// folder read holds them.
    whole: bool,
}

/// The files where Cargo looks for the code of each of `members`, and those its targets start
/// from elsewhere.
fn own_files(members: &[Package]) -> Result<Vec<Compiled<'_>>> {
    let member_folders: HashSet<&Path> = members
        .iter()
        .filter_map(|member| member.manifest.parent())
        .collect();
    let mut files = Vec::new();
    for member in members {
        let Some(folder) = member.manifest.parent() else {
            continue;
        };
        let mut own: BTreeSet<PathBuf> = BTreeSet::new();
        for code in std::iter::once(&SOURCE_FOLDER).chain(CRATE_ROOT_FOLDERS) {
            let place = folder.join(code);
            if place.is_dir() {
                own.extend(crate::math_api::rust_files_except(&place, &|_, path| {
                    member_folders.contains(path)
                })?);
            }
        }
        let script = folder.join(BUILD_SCRIPT);
        if script.is_file() {
            own.insert(script);
        }
        let roots = CrateRoots::of_package(folder);
        let mut elsewhere: Vec<&PathBuf> =
            roots.named().filter(|root| !own.contains(*root)).collect();
        elsewhere.sort_unstable();
        files.extend(elsewhere.into_iter().map(|root| Compiled {
            package: &member.name,
            file: root.clone(),
            beside: true,
            whole: true,
        }));
        files.extend(own.into_iter().map(|file| Compiled {
            package: &member.name,
            beside: roots.modules_beside(&file),
            file,
            whole: false,
        }));
    }
    Ok(files)
}

/// The files the code of `compiled` names as code, each with whether its own modules lie beside
/// it; none when it is absent, not UTF-8, not Rust, or names none in its text.
fn named_files(compiled: &Compiled<'_>) -> Result<Vec<(PathBuf, bool)>> {
    let file = compiled.file.as_path();
    if compiled.whole && !file.is_file() {
        return Ok(Vec::new());
    }
    let bytes = fs::read(file).map_err(Error::io(action::READ, file))?;
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return Ok(Vec::new());
    };
    if !compiled.whole && !may_name_a_file(text) {
        return Ok(Vec::new());
    }
    let mut included = IncludedFiles {
        file,
        files: Vec::new(),
        refused: None,
    };
    let Ok(modules) = with_rust_text(text, |parsed| {
        included.visit_file(parsed);
        declared_in(parsed)
    }) else {
        return Ok(Vec::new());
    };
    if let Some(refused) = included.refused {
        return Err(Error::Failed {
            message: format!(
                "`{}` calls `include!` with `{refused}`, not a literal path: the check of the \
                 build settings cannot say which file it compiles. Write the path as a literal \
                 (`include!(\"file.rs\")`); code the build script writes is named \
                 `include!(concat!(env!(\"OUT_DIR\"), \"/file.rs\"))`, which the check passes over",
                file.display()
            ),
        });
    }
    // The compiler looks for the modules of a file included beside that file.
    let mut named: Vec<(PathBuf, bool)> = included
        .files
        .into_iter()
        .map(|file| (file, true))
        .collect();
    for module in modules
        .iter()
        .filter(|module| compiled.whole || module.placed_by_a_path())
    {
        for place in module_places(file, compiled.beside, module) {
            if place.by_path {
                named.push((place.file, true));
            } else {
                named.push((place.file.with_extension("").join(MODULE_FILE), true));
                named.push((place.file, false));
            }
        }
    }
    Ok(named)
}

/// Whether `text` may name a file of code: an outer attribute in it opens on `path` or
/// `cfg_attr`, written raw (`r#…`) or not, or it calls `include!`; spaces between the mark, the
/// bracket and the name, or between the name of the macro and its `!`, are seen. Cheap, so that
/// only such a file is parsed.
fn may_name_a_file(text: &str) -> bool {
    let after = |at: usize, word: &str| text[at + word.len()..].trim_start();
    text.match_indices(INCLUDE_MACRO)
        .any(|(at, word)| after(at, word).starts_with(MACRO_CALL))
        || text.match_indices(ATTRIBUTE_MARK).any(|(at, mark)| {
            let Some(rest) = after(at, mark).strip_prefix(ATTRIBUTE_BRACKET) else {
                return false;
            };
            let rest = rest.trim_start();
            let rest = rest.strip_prefix(RAW_NAME_OPENING).unwrap_or(rest);
            rest.starts_with(PATH_ATTRIBUTE) || rest.starts_with(CONDITIONAL_ATTRIBUTE)
        })
}

/// Whether `path` names the macro `name` of the standard library: `name`, `std::name` or
/// `core::name`, each part compared without `r#`.
fn standard_macro(path: &syn::Path, name: &str) -> bool {
    let mut parts = path.segments.iter().map(|segment| segment.ident.unraw());
    match (parts.next(), parts.next(), parts.next()) {
        (Some(only), None, None) => only == name,
        (Some(library), Some(last), None) => {
            STANDARD_CRATES.iter().any(|held| library == held) && last == name
        }
        _ => false,
    }
}

/// The literal text the body of `called` gives, followed by the comma a macro admits after it.
fn literal_text(called: &syn::Macro) -> Option<String> {
    let literal = |input: syn::parse::ParseStream<'_>| {
        let text: syn::LitStr = input.parse()?;
        let _: Option<syn::Token![,]> = input.parse()?;
        Ok(text)
    };
    called
        .parse_body_with(literal)
        .ok()
        .map(|text| text.value())
}

/// Whether the `include!` `called` names code the build script writes in its folder of output:
/// `include!(concat!(env!("OUT_DIR"), …))`. That code is made by the build, never a file of the
/// repository, so it declares no build setting of a crate: the check passes it over.
fn made_by_the_build(called: &syn::Macro) -> bool {
    type Arguments = syn::punctuated::Punctuated<syn::Expr, syn::Token![,]>;
    let first_macro = |of: &syn::Macro| -> Option<syn::Macro> {
        let arguments = of.parse_body_with(Arguments::parse_terminated).ok()?;
        match arguments.into_iter().next()? {
            syn::Expr::Macro(inner) => Some(inner.mac),
            _ => None,
        }
    };
    first_macro(called).is_some_and(|joined| {
        standard_macro(&joined.path, CONCAT_MACRO)
            && first_macro(&joined).is_some_and(|variable| {
                standard_macro(&variable.path, ENV_MACRO)
                    && literal_text(&variable).as_deref() == Some(BUILD_OUTPUT_VARIABLE)
            })
    })
}

/// The files the code of one file compiles in place: the target of each `include!` of a literal
/// path.
struct IncludedFiles<'a> {
    /// The file read.
    file: &'a Path,
    /// The files included.
    files: Vec<PathBuf>,
    /// What the first `include!` that is neither a literal path nor code made by the build
    /// gives, as written.
    refused: Option<String>,
}

impl<'ast> Visit<'ast> for IncludedFiles<'_> {
    fn visit_macro(&mut self, called: &'ast syn::Macro) {
        if standard_macro(&called.path, INCLUDE_MACRO) {
            match literal_text(called) {
                Some(path) => {
                    if let Some(folder) = self.file.parent() {
                        self.files.push(folder.join(path));
                    }
                }
                // Code the build script writes: no file of the repository (see
                // `made_by_the_build`).
                None if made_by_the_build(called) => {}
                None => {
                    self.refused
                        .get_or_insert_with(|| called.tokens.to_string());
                }
            }
        }
        visit::visit_macro(self, called);
    }
}

/// The command that runs the tests of `reader`, in the repository at `root`, with the
/// `features` given and each of its variables set to `bound`: every test, past a failure,
/// against the lock file, in [`BUILD_SETTINGS_TARGET`].
pub fn test_command(root: &Path, reader: &Reader, bound: &str, features: &[String]) -> Command {
    let mut command = process::cargo();
    command
        .current_dir(root)
        .args(["test", "--locked", "--no-fail-fast", "--package"])
        .arg(&reader.package)
        .arg("--target-dir")
        .arg(root.join(BUILD_SETTINGS_TARGET));
    let argument = features_argument(features);
    if !argument.is_empty() {
        command.arg(argument);
    }
    for variable in &reader.variables {
        command.env(variable, bound);
    }
    command
}

/// Runs the tests of each of `readers`, in the repository at `root`, at each bound of
/// [`BOUNDS`] in turn, with the features `features_of` gives its package. What Cargo and the
/// tests say goes to `progress` as it comes, each run announced before it starts and said once
/// it ends.
pub fn check(
    root: &Path,
    readers: &[Reader],
    features_of: &dyn Fn(&str) -> Vec<String>,
    progress: &mut dyn Write,
) -> Result<Vec<CrateRuns>> {
    let mut checked = Vec::with_capacity(readers.len());
    for reader in readers {
        let features = features_of(&reader.package);
        let mut runs = Vec::with_capacity(BOUNDS.len());
        for &bound in BOUNDS {
            say(
                progress,
                &format!(
                    "-- {} with {} at `{bound}`",
                    reader.package,
                    reader.variables.join(", ")
                ),
            )?;
            let run = run_tests(
                &mut test_command(root, reader, bound, &features),
                bound,
                progress,
            )?;
            say(progress, &Said(&reader.package, &run).to_string())?;
            runs.push(run);
        }
        checked.push(CrateRuns {
            reader: reader.clone(),
            runs,
        });
    }
    Ok(checked)
}

/// The failure of the check: each crate whose tests failed at a bound, with the tests that
/// failed; nothing when every run passed.
pub fn outcome(checked: &[CrateRuns]) -> Result<()> {
    let failed: Vec<String> = checked
        .iter()
        .flat_map(|crate_runs| {
            crate_runs
                .runs
                .iter()
                .filter(|run| !run.passed)
                .map(|run| Said(&crate_runs.reader.package, run).to_string())
        })
        .collect();
    if failed.is_empty() {
        return Ok(());
    }
    Err(Error::Failed {
        message: format!(
            "the tests of a crate failed with its build settings at a bound: {}",
            failed.join("; ")
        ),
    })
}

/// A run said in words: the crate, the bound, and what failed.
struct Said<'a>(&'a str, &'a BoundRun);

impl std::fmt::Display for Said<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self(package, run) = self;
        write!(formatter, "{package} at `{}`: ", run.bound)?;
        if run.passed {
            formatter.write_str("passed")
        } else if run.failed_tests.is_empty() {
            formatter.write_str(
                "FAILED, no test named: the build failed or a test program stopped, as Cargo says \
                 above",
            )
        } else {
            write!(formatter, "FAILED: {}", run.failed_tests.join(", "))
        }
    }
}

/// Runs `command` to its end, what it writes on its standard output passed on to `echo` line by
/// line as it comes, and read for the tests that failed; its error stream is the tool's. When
/// the output cannot be read, Cargo is stopped and waited for before the error
/// ([`process::run_reading`]).
fn run_tests(command: &mut Command, bound: &'static str, echo: &mut dyn Write) -> Result<BoundRun> {
    let mut failed_tests = Vec::new();
    let ((), status) = process::run_reading(command, |output| {
        read_tests(output, &mut failed_tests, echo)
    })?;
    Ok(BoundRun {
        bound,
        passed: status.success(),
        failed_tests,
    })
}

/// Reads the lines of `output`, each passed on to `echo`, and adds to `failed` each test the
/// harness says failed, by its name.
fn read_tests(output: impl BufRead, failed: &mut Vec<String>, echo: &mut dyn Write) -> Result<()> {
    for line in output.split(b'\n') {
        let line = line.map_err(Error::io(action::READ, "the output of cargo test"))?;
        let line = String::from_utf8_lossy(&line);
        say(echo, &line)?;
        if let Some(name) = failed_test(&line) {
            failed.push(name.to_owned());
        }
    }
    Ok(())
}

/// The name of the test a line of the harness says failed: `test <name> ... FAILED`.
fn failed_test(line: &str) -> Option<&str> {
    line.trim_end()
        .strip_prefix(TEST_LINE_OPENING)?
        .strip_suffix(FAILED_TEST_END)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardcoded::BuildSettingRead;

    /// The build setting `key` of the variable `variable`, declared in `file`.
    fn declared(file: &str, key: &str, variable: &str) -> ListedBuildSetting {
        ListedBuildSetting {
            file: file.to_owned(),
            setting: BuildSettingRead {
                key: key.to_owned(),
                variable: variable.to_owned(),
                line: 1,
            },
        }
    }

    /// Each crate is the member whose folder holds the file, the deepest one when a member
    /// lies inside another; its variables sorted, each once, the crates by name.
    #[test]
    fn the_crates_and_their_variables_are_read_from_the_declarations() -> Result<()> {
        let root = Path::new("/repository");
        let members = [
            Package::member_of_test(root, "crates/t3dd_scene", "t3dd_scene"),
            Package::member_of_test(root, "crates/t3dd_reflect", "t3dd_reflect"),
            Package::member_of_test(root, "crates/t3dd_reflect/inner", "inner"),
            Package::member_of_test(root, "crates/t3dd_none", "t3dd_none"),
        ];
        let listed = [
            declared("crates/t3dd_scene/src/a.rs", "scene.a.b", "T3DD_SCENE_A_B"),
            declared(
                "crates/t3dd_reflect/src/p.rs",
                "reflect.p.z",
                "T3DD_REFLECT_P_Z",
            ),
            declared(
                "crates/t3dd_reflect/src/q.rs",
                "reflect.p.a",
                "T3DD_REFLECT_P_A",
            ),
            declared(
                "crates/t3dd_reflect/src/q.rs",
                "reflect.p.a",
                "T3DD_REFLECT_P_A",
            ),
            declared(
                "crates/t3dd_reflect/inner/src/lib.rs",
                "inner.a.b",
                "T3DD_INNER_A_B",
            ),
        ];
        let found = readers(root, &members, &listed, &[], &[])?;
        let reader = |package: &str, variables: &[&str]| Reader {
            package: package.to_owned(),
            variables: variables
                .iter()
                .map(|&variable| variable.to_owned())
                .collect(),
        };
        assert_eq!(
            found,
            [
                reader("inner", &["T3DD_INNER_A_B"]),
                reader("t3dd_reflect", &["T3DD_REFLECT_P_A", "T3DD_REFLECT_P_Z"]),
                reader("t3dd_scene", &["T3DD_SCENE_A_B"]),
            ]
        );
        assert!(readers(root, &members, &[], &[], &[])?.is_empty());
        Ok(())
    }

    /// A declaration in no member is refused, its key and its file named.
    #[test]
    fn a_setting_outside_every_member_is_refused() {
        let root = Path::new("/repository");
        let members = [Package::member_of_test(
            root,
            "crates/t3dd_scene",
            "t3dd_scene",
        )];
        let listed = [declared(
            "tools/loose/src/a.rs",
            "loose.a.b",
            "T3DD_LOOSE_A_B",
        )];
        let refused = readers(root, &members, &listed, &[], &[]).map_err(|error| error.to_string());
        assert!(
            refused
                .as_ref()
                .is_err_and(|message| message.contains("`loose.a.b`")
                    && message.contains("`tools/loose/src/a.rs`")),
            "{refused:?}"
        );
    }

    /// A member that compiles the file of a declaration as one of its own reads its variables
    /// too, with its own, each once; a file borrowed that declares nothing adds nothing.
    #[test]
    fn a_crate_that_compiles_the_file_of_another_reads_its_variables() -> Result<()> {
        let root = Path::new("/repository");
        let members = [
            Package::member_of_test(root, "crates/t3dd_reflect", "t3dd_reflect"),
            Package::member_of_test(root, "crates/t3dd_macros", "t3dd_macros"),
        ];
        let listed = [
            declared(
                "crates/t3dd_reflect/src/tables.rs",
                "reflect.p.a",
                "T3DD_REFLECT_P_A",
            ),
            declared(
                "crates/t3dd_macros/src/lib.rs",
                "macros.p.b",
                "T3DD_MACROS_P_B",
            ),
        ];
        let borrowed = |file: &str| BorrowedFile {
            package: "t3dd_macros".to_owned(),
            file: file.to_owned(),
        };
        let found = readers(
            root,
            &members,
            &listed,
            &[
                borrowed("crates/t3dd_reflect/src/tables.rs"),
                borrowed("crates/t3dd_reflect/src/tables.rs"),
                borrowed("crates/t3dd_reflect/src/other.rs"),
            ],
            &[],
        )?;
        let variables: Vec<(&str, Vec<&str>)> = found
            .iter()
            .map(|reader| {
                (
                    reader.package.as_str(),
                    reader.variables.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            variables,
            [
                ("t3dd_macros", vec!["T3DD_MACROS_P_B", "T3DD_REFLECT_P_A"]),
                ("t3dd_reflect", vec!["T3DD_REFLECT_P_A"]),
            ]
        );
        Ok(())
    }

    /// A member that declares a setting fixed by the build of the key of a build setting
    /// another member declares reads its variable, and only that one; a setting of a key no
    /// build setting gives adds nothing. Fault seen failing: the crate of the settings of the
    /// tasks, which shows a constant of the topology, was never played with its variable.
    #[test]
    fn a_crate_that_shows_the_setting_of_another_reads_its_variable() -> Result<()> {
        let root = Path::new("/repository");
        let members = [
            Package::member_of_test(root, "crates/t3dd_topology", "t3dd_topology"),
            Package::member_of_test(root, "crates/t3dd_tasks", "t3dd_tasks"),
        ];
        let listed = [
            declared(
                "crates/t3dd_topology/src/probe.rs",
                "task.throttle.probe_pieces",
                "T3DD_TASK_THROTTLE_PROBE_PIECES",
            ),
            declared(
                "crates/t3dd_topology/src/probe.rs",
                "topology.other.thing",
                "T3DD_TOPOLOGY_OTHER_THING",
            ),
        ];
        let shown = |key: &str| ShownSetting {
            package: "t3dd_tasks".to_owned(),
            key: key.to_owned(),
        };
        let found = readers(
            root,
            &members,
            &listed,
            &[],
            &[
                shown("task.throttle.probe_pieces"),
                shown("task.spin.other"),
            ],
        )?;
        let variables: Vec<(&str, Vec<&str>)> = found
            .iter()
            .map(|reader| {
                (
                    reader.package.as_str(),
                    reader.variables.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            variables,
            [
                ("t3dd_tasks", vec!["T3DD_TASK_THROTTLE_PROBE_PIECES"]),
                (
                    "t3dd_topology",
                    vec![
                        "T3DD_TASK_THROTTLE_PROBE_PIECES",
                        "T3DD_TOPOLOGY_OTHER_THING"
                    ]
                ),
            ]
        );
        Ok(())
    }

    /// The settings fixed by the build are read where a member keeps its code: the domain of the
    /// set joined to the name of the field, or to the name the reflection gives it, in a
    /// structure at the top of a file or inside a module, a raw name without its `r#`; a setting
    /// that takes effect otherwise, a structure without a domain, a key no build setting gives,
    /// and a file that is not Rust are passed over; each key once per member.
    #[test]
    fn the_settings_fixed_by_the_build_are_found() -> Result<()> {
        let directory = crate::test_support::TemporaryDirectory::create("shown");
        let root = directory.path();
        let members = [
            Package::member_of_test(root, "crates/tasks", "tasks"),
            Package::member_of_test(root, "crates/other", "other"),
        ];
        directory.write(
            "crates/tasks/src/settings.rs",
            "#[derive(Settings)]\n\
             #[settings(domain = \"task.throttle\", group = none)]\n\
             pub struct Throttle {\n\
                 #[setting(default = 16, takes_effect = build(value = X, reason = \"r\"))]\n\
                 pub probe_pieces: u64,\n\
                 #[setting(default = 1, takes_effect = reload(host, reason = \"r\"))]\n\
                 pub reloaded: u64,\n\
                 #[reflect(rename = \"renamed\")]\n\
                 #[setting(default = 2, takes_effect = build(value = Y, reason = \"r\"))]\n\
                 pub written: u64,\n\
                 #[setting(default = 3, takes_effect = build(value = Z, reason = \"r\"))]\n\
                 pub not_listed: u64,\n\
             }\n\
             mod inner {\n\
                 #[settings(domain = \"task.spin\")]\n\
                 struct Spin {\n\
                     #[setting(takes_effect = build(value = W, reason = \"r\"))]\n\
                     r#type: u64,\n\
                 }\n\
             }\n\
             struct NoDomain {\n\
                 #[setting(takes_effect = build(value = V, reason = \"r\"))]\n\
                 alone: u64,\n\
             }\n",
        );
        directory.write(
            "crates/tasks/tests/again.rs",
            "#[settings(domain = \"task.throttle\")]\n\
             struct Again {\n\
                 #[setting(takes_effect = build(value = X, reason = \"r\"))]\n\
                 probe_pieces: u64,\n\
             }\n",
        );
        directory.write("crates/other/src/lib.rs", "takes_effect = build( fn (\n");
        let listed: Vec<ListedBuildSetting> = [
            "task.throttle.probe_pieces",
            "task.throttle.renamed",
            "task.throttle.reloaded",
            "task.spin.type",
            "alone",
        ]
        .into_iter()
        .map(|key| declared("crates/topology/src/probe.rs", key, "T3DD_ANY"))
        .collect();
        let mut found = shown_settings(&members, &listed, 0)?;
        found.sort_by(|one, other| one.key.cmp(&other.key));
        let found: Vec<(&str, &str)> = found
            .iter()
            .map(|shown| (shown.package.as_str(), shown.key.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("tasks", "task.spin.type"),
                ("tasks", "task.throttle.probe_pieces"),
                ("tasks", "task.throttle.renamed"),
            ]
        );
        assert!(shown_settings(&members, &[], 0)?.is_empty());
        Ok(())
    }

    /// The files a member compiles as its own are found by a `#[path]` on a module, plain or
    /// under `cfg_attr`, at the top of a file or inside an inline module (a raw name read without
    /// its `r#`), and by an `include!`, its path written with or without `std::`; a file named
    /// that declares nothing, a member inside another read as itself, a folder where Cargo looks
    /// for no code, and a file that is not UTF-8 or not Rust are passed over.
    #[test]
    fn the_files_a_crate_compiles_as_its_own_are_found() -> Result<()> {
        let directory = crate::test_support::TemporaryDirectory::create("borrowed");
        let root = directory.path();
        let members = [
            Package::member_of_test(root, "crates/owner", "owner"),
            Package::member_of_test(root, "crates/borrower", "borrower"),
            Package::member_of_test(root, "crates/borrower/inner", "inner"),
        ];
        for name in [
            "tables", "deep", "kept", "plain", "chosen", "script", "tool", "comma",
        ] {
            directory.write(
                &format!("crates/owner/src/{name}.rs"),
                "pub const A: u32 = 1;\n",
            );
        }
        directory.write(
            "crates/borrower/src/lib.rs",
            "#[path = \"../../owner/src/tables.rs\"]\nmod tables;\n\
             #[path = \"../../owner/src/plain.rs\"]\nmod plain;\nmod nested;\n\
             #[cfg_attr(unix, path = \"../../owner/src/chosen.rs\")]\nmod chosen;\n",
        );
        // Inside an inline module of a file that is not a `mod.rs`, the path starts from the
        // folder named after the file, then the folder of the inline module, its raw name
        // without `r#`.
        directory.write(
            "crates/borrower/src/nested.rs",
            "mod r#type {\n    #[path = \"../../../../owner/src/deep.rs\"]\n    mod deep;\n}\n",
        );
        // A file directly in `src/bin` is the root of a program: its modules lie beside it.
        directory.write(
            "crates/borrower/src/bin/tool.rs",
            "mod inside {\n    #[path = \"../../../../owner/src/tool.rs\"]\n    mod tool;\n}\n",
        );
        directory.write(
            "crates/borrower/tests/kept.rs",
            "std::include!(\"../../owner/src/kept.rs\");\n",
        );
        directory.write(
            "crates/borrower/build.rs",
            "include!(\"../owner/src/script.rs\");\n",
        );
        // `core::include!` with the comma it admits; a macro of another path is not it.
        directory.write(
            "crates/borrower/tests/comma.rs",
            "core::include!(\"../../owner/src/comma.rs\",);\n\
             elsewhere::include!(anything);\n",
        );
        // Read as `inner`, never as `borrower`.
        directory.write(
            "crates/borrower/inner/src/lib.rs",
            "include!(\"../../../owner/src/tables.rs\");\n",
        );
        // Where Cargo looks for no code, not UTF-8, not Rust: passed over.
        directory.write(
            "crates/borrower/target/debug/build/lib.rs",
            "include!(\"../../../../owner/src/tables.rs\");\n",
        );
        directory.write(
            "crates/borrower/tests/corpus/broken.rs",
            "include!(\"../../../owner/src/deep.rs\"); fn (\n",
        );
        let not_utf8 = root.join("crates/borrower/tests/latin.rs");
        fs::write(
            &not_utf8,
            b"include!(\"../../owner/src/deep.rs\"); // \xe9\n",
        )
        .map_err(Error::io(action::WRITE, &not_utf8))?;
        let listed: Vec<ListedBuildSetting> = [
            "tables", "deep", "kept", "chosen", "script", "tool", "comma",
        ]
        .into_iter()
        .map(|name| {
            declared(
                &format!("crates/owner/src/{name}.rs"),
                "owner.a.a",
                "T3DD_OWNER_A_A",
            )
        })
        .collect();
        let mut found = borrowed_files(root, &members, &listed, 0)?;
        found.sort_by(|one, other| (&one.package, &one.file).cmp(&(&other.package, &other.file)));
        let found: Vec<(&str, &str)> = found
            .iter()
            .map(|borrowed| (borrowed.package.as_str(), borrowed.file.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("borrower", "crates/owner/src/chosen.rs"),
                ("borrower", "crates/owner/src/comma.rs"),
                ("borrower", "crates/owner/src/deep.rs"),
                ("borrower", "crates/owner/src/kept.rs"),
                ("borrower", "crates/owner/src/script.rs"),
                ("borrower", "crates/owner/src/tables.rs"),
                ("borrower", "crates/owner/src/tool.rs"),
                ("inner", "crates/owner/src/tables.rs"),
            ]
        );
        assert!(borrowed_files(root, &members, &[], 0)?.is_empty());
        Ok(())
    }

    /// What a file compiled from elsewhere declares in its turn is followed, its modules beside
    /// it; so are the modules of an inline module a path places, and the file a target starts
    /// from outside the folders where Cargo looks, with its modules.
    #[test]
    fn the_modules_of_a_file_compiled_from_elsewhere_are_followed() -> Result<()> {
        let directory = crate::test_support::TemporaryDirectory::create("borrowed-further");
        let root = directory.path();
        let members = [
            Package::member_of_test(root, "crates/owner", "owner"),
            Package::member_of_test(root, "crates/borrower", "borrower"),
            Package::member_of_test(root, "crates/target", "target"),
        ];
        for (file, text) in [
            (
                "crates/borrower/src/lib.rs",
                "#[path = \"../../owner/src/way.rs\"]\nmod way;\n\
                 #[path = \"../../owner/src/folder\"]\nmod inline { mod within; }\n",
            ),
            ("crates/owner/src/way.rs", "mod beside;\n"),
            ("crates/owner/src/beside.rs", "mod below;\n"),
            ("crates/owner/src/beside/below/mod.rs", "mod last;\n"),
            ("crates/owner/src/beside/below/last.rs", ""),
            ("crates/owner/src/folder/within.rs", ""),
            (
                "crates/target/Cargo.toml",
                "[package]\nname = \"target\"\n[lib]\npath = \"../shared/start.rs\"\n",
            ),
            ("crates/shared/start.rs", "mod next;\n"),
            ("crates/shared/next.rs", ""),
        ] {
            directory.write(file, text);
        }
        let expected = [
            ("borrower", "crates/owner/src/beside.rs"),
            ("borrower", "crates/owner/src/beside/below/last.rs"),
            ("borrower", "crates/owner/src/folder/within.rs"),
            ("target", "crates/shared/next.rs"),
            ("target", "crates/shared/start.rs"),
        ];
        let listed = expected.map(|(_, file)| declared(file, "owner.a.a", "T3DD_OWNER_A_A"));
        let found = borrowed_files(root, &members, &listed, 0)?;
        let mut found: Vec<(&str, &str)> = found
            .iter()
            .map(|borrowed| (borrowed.package.as_str(), borrowed.file.as_str()))
            .collect();
        found.sort_unstable();
        assert_eq!(found, expected);
        Ok(())
    }

    /// The filter of the text lets through every file that may name another, its attribute
    /// written raw or not, and only those.
    #[test]
    fn the_filter_of_the_text_sees_raw_attributes() {
        for named in [
            "#[path = \"a.rs\"] mod a;",
            "#[ r#path = \"a.rs\"] mod a;",
            "#[r#cfg_attr(unix, path = \"a.rs\")] mod a;",
            "# [path = \"a.rs\"] mod a;",
            "include!(\"a.rs\");",
            "include ! (\"a.rs\");",
        ] {
            assert!(may_name_a_file(named), "{named}");
        }
        for plain in [
            "#[derive(Debug)] struct A;",
            "let path = 1;",
            "include_str!(\"a\");",
            "#![path_inner] fn a() {}",
        ] {
            assert!(!may_name_a_file(plain), "{plain}");
        }
    }

    /// The files are read on the threads asked (`dev.hardcoded.threads`): one, a few, more than
    /// the files, or one per core when 0, the same files are found, in the same order.
    #[test]
    fn the_borrowed_files_are_the_same_on_any_count_of_threads() -> Result<()> {
        let directory = crate::test_support::TemporaryDirectory::create("borrowed-threads");
        let root = directory.path();
        let members = [
            Package::member_of_test(root, "crates/owner", "owner"),
            Package::member_of_test(root, "crates/borrower", "borrower"),
        ];
        let names: Vec<String> = (0..12).map(|at| format!("part{at}")).collect();
        let mut listed = Vec::new();
        for name in &names {
            directory.write(
                &format!("crates/owner/src/{name}.rs"),
                "pub const A: u32 = 1;\n",
            );
            directory.write(
                &format!("crates/borrower/src/{name}.rs"),
                &format!("include!(\"../../owner/src/{name}.rs\");\n"),
            );
            listed.push(declared(
                &format!("crates/owner/src/{name}.rs"),
                "owner.a.a",
                "T3DD_OWNER_A_A",
            ));
        }
        let alone = borrowed_files(root, &members, &listed, 1)?;
        assert_eq!(alone.len(), names.len());
        for threads in [0, 3, 64] {
            assert_eq!(borrowed_files(root, &members, &listed, threads)?, alone);
        }
        Ok(())
    }

    /// An `include!` of anything but a literal path is refused, its file, what it gives and
    /// what to write instead named: the check could not say which file it compiles.
    #[test]
    fn an_include_of_no_literal_path_is_refused() -> Result<()> {
        let directory = crate::test_support::TemporaryDirectory::create("borrowed-refused");
        let root = directory.path();
        let members = [Package::member_of_test(root, "crates/borrower", "borrower")];
        let listed = [declared(
            "crates/owner/src/a.rs",
            "owner.a.a",
            "T3DD_OWNER_A_A",
        )];
        for refused_call in [
            "include!(concat!(\"a\", \".rs\"));\n",
            "include!(concat!(env!(\"HOME\"), \"/a.rs\"));\n",
            "include!(made_here!());\n",
        ] {
            directory.write("crates/borrower/src/lib.rs", refused_call);
            let refused =
                borrowed_files(root, &members, &listed, 0).map_err(|error| error.to_string());
            assert!(
                refused
                    .as_ref()
                    .is_err_and(|message| message.contains("lib.rs")
                        && message.contains("not a literal path")
                        && message.contains("Write the path as a literal")
                        && message.contains("OUT_DIR")),
                "{refused_call}: {refused:?}"
            );
        }
        Ok(())
    }

    /// The code a build script writes, `include!(concat!(env!("OUT_DIR"), …))`, written with or
    /// without the paths of the standard library, is no file of the repository: passed over,
    /// never refused, beside a literal `include!` that is read.
    #[test]
    fn the_code_the_build_writes_is_passed_over() -> Result<()> {
        let directory = crate::test_support::TemporaryDirectory::create("borrowed-made");
        let root = directory.path();
        let members = [Package::member_of_test(root, "crates/borrower", "borrower")];
        directory.write("crates/owner/src/a.rs", "pub const A: u32 = 1;\n");
        directory.write(
            "crates/borrower/src/lib.rs",
            "include!(concat!(env!(\"OUT_DIR\"), \"/made.rs\"));\n\
             std::include!(std::concat!(core::env!(\"OUT_DIR\"), \"/other.rs\",),);\n\
             include!(\"../../owner/src/a.rs\");\n",
        );
        let listed = [declared(
            "crates/owner/src/a.rs",
            "owner.a.a",
            "T3DD_OWNER_A_A",
        )];
        let found = borrowed_files(root, &members, &listed, 0)?;
        assert_eq!(
            found,
            [BorrowedFile {
                package: "borrower".to_owned(),
                file: "crates/owner/src/a.rs".to_owned(),
            }]
        );
        Ok(())
    }

    /// The workspace itself: the crate of the macros of the reflection compiles the file of the
    /// tables of the patterns, which declares a build setting, as one of its own; the setting is
    /// read from its declaration.
    #[test]
    fn the_macros_of_the_reflection_read_the_build_setting_of_its_patterns() -> Result<()> {
        let root = bench_runner::test_support::repository_root();
        let (_, members) = crate::crate_graph::manifest::read_workspace(root)?;
        let tables = "crates/t3dd_reflect/src/pattern_tables.rs";
        let declared = crate::hardcoded::check(
            root,
            &crate::hardcoded::Options {
                paths: vec![tables.to_owned()],
                excluded_paths: Vec::new(),
                allowed_literals: Vec::new(),
                bounds: false,
                threads: 1,
            },
        )?
        .build_settings;
        assert!(!declared.is_empty(), "no build setting in `{tables}`");
        let found = borrowed_files(root, &members, &declared, 0)?;
        assert!(
            found.iter().any(
                |borrowed| borrowed.package == "t3dd_reflect_macros" && borrowed.file == tables
            ),
            "{found:?}"
        );
        let readers = readers(root, &members, &declared, &found, &[])?;
        let macros = readers
            .iter()
            .find(|reader| reader.package == "t3dd_reflect_macros");
        assert!(
            macros.is_some_and(|reader| declared
                .iter()
                .all(|one| reader.variables.contains(&one.setting.variable))),
            "{readers:?}"
        );
        Ok(())
    }

    /// The command tests the package alone, past a failure, in its own build directory, with
    /// the features of the package, every variable of the package set to the bound.
    #[test]
    fn the_tests_run_with_every_variable_at_the_bound() {
        let root = Path::new("/repository");
        let reader = Reader {
            package: "t3dd_reflect".to_owned(),
            variables: vec!["T3DD_A_B".to_owned(), "T3DD_C_D".to_owned()],
        };
        let command = test_command(
            root,
            &reader,
            t3dd_base::BUILD_VALUE_MOST,
            &["t3dd_reflect/fast".to_owned()],
        );
        let arguments: Vec<String> = command
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            arguments,
            [
                "test",
                "--locked",
                "--no-fail-fast",
                "--package",
                "t3dd_reflect",
                "--target-dir",
                &root.join(BUILD_SETTINGS_TARGET).display().to_string(),
                "--features=t3dd_reflect/fast",
            ]
        );
        let variables: Vec<(String, Option<String>)> = command
            .get_envs()
            .map(|(name, value)| {
                (
                    name.to_string_lossy().into_owned(),
                    value.map(|value| value.to_string_lossy().into_owned()),
                )
            })
            .collect();
        assert_eq!(
            variables,
            [
                ("T3DD_A_B".to_owned(), Some("most".to_owned())),
                ("T3DD_C_D".to_owned(), Some("most".to_owned())),
            ]
        );
        assert_eq!(BOUNDS, ["least", "most"]);
        let bare = test_command(root, &reader, t3dd_base::BUILD_VALUE_LEAST, &[]);
        assert!(bare.get_args().all(|argument| {
            !argument
                .to_string_lossy()
                .starts_with(crate::words::FEATURES_OPTION)
        }));
    }

    /// The tests the harness says failed are read, by their names, the unit tests and the
    /// examples of the documentation alike; every line is passed on.
    #[test]
    fn reads_the_tests_that_failed() -> Result<()> {
        let output = "\nrunning 3 tests\ntest a::passes ... ok\ntest a::fails ... FAILED\n\
                      test b::ignored ... ignored\n\nfailures:\n\n---- a::fails stdout ----\n\
                      test crates/x/src/lib.rs - item (line 12) ... FAILED\r\n\
                      test result: FAILED. 1 passed; 2 failed\n";
        let mut failed = Vec::new();
        let mut echoed = Vec::new();
        read_tests(output.as_bytes(), &mut failed, &mut echoed)?;
        assert_eq!(failed, ["a::fails", "crates/x/src/lib.rs - item (line 12)"]);
        assert_eq!(String::from_utf8_lossy(&echoed), output);
        Ok(())
    }

    /// A crate that failed at a bound is said with the bound and its tests; one that failed
    /// without a test failing is said not to have built; every run passing is no failure.
    #[test]
    fn the_failure_names_each_crate_its_bound_and_its_tests() {
        let run = |bound, passed, tests: &[&str]| BoundRun {
            bound,
            passed,
            failed_tests: tests.iter().map(|&test| test.to_owned()).collect(),
        };
        let crate_runs = |package: &str, runs| CrateRuns {
            reader: Reader {
                package: package.to_owned(),
                variables: Vec::new(),
            },
            runs,
        };
        let passing = crate_runs(
            "t3dd_a",
            vec![run("least", true, &[]), run("most", true, &[])],
        );
        assert!(passing.passed());
        assert!(outcome(std::slice::from_ref(&passing)).is_ok());
        let failing = [
            passing,
            crate_runs(
                "t3dd_b",
                vec![
                    run("least", false, &["x::y", "x::z"]),
                    run("most", false, &[]),
                ],
            ),
        ];
        assert!(!failing[1].passed());
        let said = outcome(&failing).map_err(|error| error.to_string());
        assert_eq!(
            said,
            Err(
                "the tests of a crate failed with its build settings at a bound: t3dd_b at \
                 `least`: FAILED: x::y, x::z; t3dd_b at `most`: FAILED, no test named: the \
                 build failed or a test program stopped, as Cargo says above"
                    .to_owned()
            )
        );
    }
}
