//! Two guards of the settings of the engine, tests of the tooling, which the full check runs.
//!
//! **A setting changes something.** Every field of a set of settings is named somewhere in the
//! sources of the engine besides its declaration, by its own name or by the constants of its
//! declaration (`FIELD`, `FIELD_NAME`); one that waits for its lot says « Not read yet » in its
//! documentation, which the editor shows. A field that says it and is read fails too.
//!
//! **A time is not called structure.** The check `dev.hardcoded.check` admits a constant by the
//! kind its documentation gives, and does not judge it. A constant of time (a type `…Duration`, or
//! a name that ends with a unit of time) of the kind `structure` is a choice a person may want to
//! make: it is a setting, or its documentation says « Not a setting » and why.
//!
//! Their limits: they read words, not meaning. A field whose name another item bears counts as
//! read, and a count, a size or a colour called structure is not seen.

use std::collections::BTreeSet;
use std::path::Path;

use proc_macro2::{Span, TokenTree};
use syn::spanned::Spanned as _;
use syn::visit::{self, Visit};
use syn::{Attribute, Ident, Type};
use t3dd_base::test_support::{TEST_MODULE_START, without_items, without_line_comment};

use crate::crate_graph::read::ENGINE_DIRECTORY;
use crate::engine_sets::engine_sources;
use crate::error::{Error, Result};
use crate::hardcoded::reader::{documentation, test_only};
use crate::words::action;

/// Fixed (format): what the documentation of a setting nothing reads yet says.
const NOT_READ_YET: &str = "Not read yet";

/// Fixed (format): what the documentation of a constant of time that stays one says.
/// It is read in small letters: the phrase ends a sentence as well as it starts one.
const NOT_A_SETTING: &str = "not a setting";

/// Fixed (format): the kind of a constant this guard judges, as its documentation starts.
const STRUCTURE_OPENING: &str = "Fixed (structure)";

/// Fixed (standard): the end of the name of the types of a length of time.
const TIME_TYPE: &str = "Duration";

/// Fixed (structure): the ends of the name of a number of a unit of time.
const TIME_UNITS: [&str; 3] = ["_NS", "_US", "_MS"];

/// Fixed (structure): the end of the constant of a declaration that holds the name of a setting.
const NAME_CONSTANT: &str = "_NAME";

/// Fixed (structure): what starts the name of a file or a folder of aids of tests.
const TEST_AIDS_PREFIX: &str = "test_";

/// Fixed (structure): the constants of time called structure before this guard, each with its file.
/// The list only shortens: one that becomes a setting, or says why it is not one, leaves it.
const KNOWN_TIMES: [(&str, &str); 9] = [
    ("t3dd_cli/http.rs", "RATE_WINDOW"),
    ("t3dd_editor/display.rs", "LOOK_AGAIN_AFTER_NS"),
    ("t3dd_editor/events_log.rs", "PLACE_REST"),
    ("t3dd_editor/selftest.rs", "HIDDEN_HOLD"),
    ("t3dd_editor/selftest.rs", "SETTLE_TIMEOUT"),
    ("t3dd_editor/selftest.rs", "WORLD_TIMEOUT"),
    ("t3dd_platform/winit_backend.rs", "FOCUS_SETTLES"),
    ("t3dd_present/thread.rs", "QUEUE_RETRY_PAUSE"),
    ("t3dd_renderer/module/mod.rs", "COME_BACK_AFTER_NS"),
];

/// A field of a set of settings.
struct Field {
    /// Its set and its name, for the message of the guard.
    shown: String,
    /// Its name.
    name: String,
    /// Whether its documentation says that nothing reads it yet.
    waits: bool,
}

/// What the guards read in one source.
#[derive(Default)]
struct Source {
    /// The fields of its sets of settings.
    fields: Vec<Field>,
    /// The lines of the declarations of these sets, each the first and the last, from 1.
    declarations: Vec<(usize, usize)>,
    /// The constants of time called structure, without a reason to stay constants.
    times: Vec<String>,
}

/// The documentation of `attrs`, each run of spaces and of ends of lines one space: a phrase cut
/// between two lines is found.
fn said(attrs: &[Attribute]) -> String {
    let text = documentation(attrs);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether an attribute `#[<path>(…)]` of `attrs` holds the word `word` among its arguments, the
/// texts and what an argument holds within itself not counted: `domain` of
/// `#[settings(domain = "…")]`.
fn marked(attrs: &[Attribute], path: &str, word: &str) -> bool {
    attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident(path))
        .filter_map(|attribute| attribute.meta.require_list().ok())
        .flat_map(|list| list.tokens.clone())
        .any(|token| matches!(token, TokenTree::Ident(one) if one == word))
}

/// The words of `text`: its runs of letters, digits and underscores.
fn words_of(text: &str) -> BTreeSet<String> {
    text.split(|one: char| !(one.is_alphanumeric() || one == '_'))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

impl Source {
    /// Judges the constant `name` of the type `ty`.
    fn constant(&mut self, attrs: &[Attribute], name: &Ident, ty: &Type) {
        let name = name.to_string();
        let last = match ty {
            Type::Path(path) => path.path.segments.last(),
            _ => None,
        };
        let timed = TIME_UNITS.iter().any(|unit| name.ends_with(unit))
            || last.is_some_and(|last| last.ident.to_string().ends_with(TIME_TYPE));
        if !timed || test_only(attrs) {
            return;
        }
        let said = said(attrs);
        if said.starts_with(STRUCTURE_OPENING) && !said.to_lowercase().contains(NOT_A_SETTING) {
            self.times.push(name);
        }
    }

    /// Notes the lines of `span` as those of a declaration.
    fn declaration(&mut self, span: Span) {
        self.declarations.push((span.start().line, span.end().line));
    }
}

impl<'ast> Visit<'ast> for Source {
    fn visit_item_mod(&mut self, module: &'ast syn::ItemMod) {
        if !test_only(&module.attrs) {
            visit::visit_item_mod(self, module);
        }
    }

    fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
        self.constant(&item.attrs, &item.ident, &item.ty);
    }

    fn visit_item_static(&mut self, item: &'ast syn::ItemStatic) {
        self.constant(&item.attrs, &item.ident, &item.ty);
    }

    fn visit_impl_item_const(&mut self, item: &'ast syn::ImplItemConst) {
        self.constant(&item.attrs, &item.ident, &item.ty);
    }

    fn visit_item_struct(&mut self, item: &'ast syn::ItemStruct) {
        if !marked(&item.attrs, "settings", "domain") || test_only(&item.attrs) {
            return;
        }
        self.declaration(item.span());
        for field in &item.fields {
            // A setting of the build is read by the option of the build it stands for.
            let built = marked(&field.attrs, "setting", "build");
            if let Some(name) = &field.ident
                && !built
            {
                self.fields.push(Field {
                    shown: format!("{}.{name}", item.ident),
                    name: name.to_string(),
                    waits: said(&field.attrs).contains(NOT_READ_YET),
                });
            }
        }
    }
}

/// What the guards read in the source `text`, and the words of its code besides the declarations of
/// its sets, its comments and its modules of tests.
fn read(text: &str) -> syn::Result<(Source, BTreeSet<String>)> {
    let mut source = Source::default();
    source.visit_file(&syn::parse_file(text)?);
    let mut code = String::with_capacity(text.len());
    for (at, line) in text.lines().enumerate() {
        let line_number = at + 1;
        let declared = source
            .declarations
            .iter()
            .any(|(first, last)| (*first..=*last).contains(&line_number));
        if !declared {
            code.push_str(line);
        }
        code.push('\n');
    }
    let code = without_items(&code, &[TEST_MODULE_START]);
    let words = code
        .lines()
        .flat_map(|line| words_of(without_line_comment(line)))
        .collect();
    Ok((source, words))
}

/// What is wrong with `fields`, given the words of the code of the engine: a setting nothing reads
/// that does not say it, and one that says it and is read.
fn misread(fields: &[Field], words: &BTreeSet<String>) -> Vec<String> {
    let mut wrong = Vec::new();
    for field in fields {
        let constant = field.name.to_uppercase();
        let read = words.contains(&field.name)
            || words.contains(&constant)
            || words.contains(&format!("{constant}{NAME_CONSTANT}"));
        match (read, field.waits) {
            (false, false) => wrong.push(format!("{}: nothing reads it", field.shown)),
            (true, true) => wrong.push(format!("{}: it is read, and says not", field.shown)),
            _ => {}
        }
    }
    wrong
}

/// Every source of the crates under `crates`, but the aids of their tests, each with its name.
fn sources(crates: &Path) -> Result<Vec<(String, Source, BTreeSet<String>)>> {
    let mut found = Vec::new();
    for (file, path) in engine_sources(crates)? {
        if file
            .split('/')
            .any(|part| part.starts_with(TEST_AIDS_PREFIX))
        {
            continue;
        }
        let text = std::fs::read_to_string(&path).map_err(Error::io(action::READ, &path))?;
        let (source, words) =
            read(&text).map_err(|error| Error::Usage(format!("{file}: {error}")))?;
        found.push((file, source, words));
    }
    Ok(found)
}

#[test]
fn every_setting_of_the_engine_is_read_or_says_it_waits() -> Result<()> {
    let root = bench_runner::test_support::repository_root();
    let mut fields = Vec::new();
    let mut words = BTreeSet::new();
    for (_, source, of_file) in sources(&root.join(ENGINE_DIRECTORY))? {
        fields.extend(source.fields);
        words.extend(of_file);
    }
    assert!(!fields.is_empty(), "the settings of the engine are read");
    let wrong = misread(&fields, &words);
    assert!(
        wrong.is_empty(),
        "give an effect to the setting, or write « Not read yet: … » in its documentation; take \
         the phrase away once it is read: {wrong:#?}"
    );
    Ok(())
}

#[test]
fn no_new_time_is_a_constant_of_structure() -> Result<()> {
    let root = bench_runner::test_support::repository_root();
    let mut found = Vec::new();
    for (file, source, _) in sources(&root.join(ENGINE_DIRECTORY))? {
        found.extend(source.times.into_iter().map(|name| (file.clone(), name)));
    }
    found.sort();
    let known = KNOWN_TIMES.map(|(file, name)| (file.to_owned(), name.to_owned()));
    assert_eq!(
        found, known,
        "declare a setting for a new time, or write « Not a setting: … » in its documentation; \
         take a time that left the code out of `KNOWN_TIMES`"
    );
    Ok(())
}

#[test]
fn a_setting_nothing_reads_is_told_and_one_that_waits_is_not() -> syn::Result<()> {
    let text = "/// The set.\n\
        #[derive(Settings)]\n\
        #[settings(domain = \"d\")]\n\
        struct S {\n\
        /// Read by its name: what its reader has not read yet.\n\
        named: u32,\n\
        /// Read by its constant.\n\
        listed: u32,\n\
        /// Nothing reads it.\n\
        #[setting(origin = \"the build of a day\")]\n\
        forgotten: u32,\n\
        /// It waits. Not read\n\
        /// yet: its lot comes.\n\
        waiting: u32,\n\
        /// Not read yet.\n\
        stale: u32,\n\
        #[setting(origin = \"o\", takes_effect = build(value = V))]\n\
        built: bool,\n\
        }\n\
        struct Other { free: u32 }\n\
        fn f(s: &S) -> u32 { s.named + s.stale } // forgotten\n\
        const KEY: &str = S::LISTED_NAME;\n\
        #[cfg(test)]\nmod checks {\n    fn g(s: &S) -> u32 { s.forgotten }\n}\n";
    let (source, words) = read(text)?;
    assert_eq!(
        misread(&source.fields, &words),
        [
            "S.forgotten: nothing reads it",
            "S.stale: it is read, and says not"
        ]
    );
    Ok(())
}

#[test]
fn a_time_called_structure_is_told_unless_it_says_why() -> syn::Result<()> {
    let text = "/// Fixed (structure): a wait.\n\
        const WAIT: core::time::Duration = D;\n\
        /// Fixed (structure): a pause.\n\
        static PAUSE_MS: u32 = 5;\n\
        /// Fixed (structure): a wait. Not a\n\
        /// setting: the system asks it.\n\
        const ASKED: Duration = D;\n\
        /// Fixed (standard): a wait of a standard.\n\
        const STANDARD: Duration = D;\n\
        /// Fixed (structure): a count.\n\
        const ITEMS: u32 = 5;\n\
        impl S {\n\
        /// Fixed (structure): a delay.\n\
        const DELAY: NanoDuration = D;\n\
        }\n\
        #[cfg(test)]\nmod checks {\n\
        /// Fixed (structure): the wait of a test.\n\
        const TEST_WAIT: Duration = D;\n\
        }\n";
    let (source, _) = read(text)?;
    assert_eq!(source.times, ["WAIT", "PAUSE_MS", "DELAY"]);
    Ok(())
}
