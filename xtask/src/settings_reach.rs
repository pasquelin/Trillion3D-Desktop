//! Two guards of the settings of the engine, tests of the tooling, which the full check runs.
//!
//! **A setting changes something.** Every field of a set of settings is taken from a value
//! (`set.field`, `Set { field, .. }`), or named by the constants of its declaration (`FIELD`,
//! `FIELD_NAME`) or by a text that is its whole name (`"domain.field"`), in the crate that declares it or in one that names its set; one that waits for its
//! lot says « Not read yet » in its documentation, which the editor shows. A field that says it and
//! is read fails too.
//!
//! **A time is not called structure.** The check `dev.hardcoded.check` admits a constant by the
//! kind its documentation gives, and does not judge it. A constant of time (a type `…Duration`, or
//! a name that ends with a unit of time) of the kind `structure` is a choice a person may want to
//! make: it is a setting, or its documentation says « Not a setting » and why.
//!
//! Their limits: they read words, not meaning. A field counts as read when the same crate takes a
//! field of the same name from another value, and a count, a size or a colour called structure is
//! not seen.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use proc_macro2::{Span, TokenStream, TokenTree};
use syn::spanned::Spanned as _;
use syn::visit::{self, Visit};
use syn::{Attribute, Ident, Member, Type};
use t3dd_base::test_support::{TEST_MODULE_START, without_items};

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
const TIME_UNITS: [&str; 4] = ["_NS", "_US", "_MS", "_S"];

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
    /// Its set.
    set: String,
    /// The domain of its set, between its quotes.
    domain: String,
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
    /// The words of its code, besides the declarations of its sets and its modules of tests; one
    /// taken from a value is there with its dot too (`.width`), a text with its quotes.
    words: BTreeSet<String>,
}

/// The documentation of `attrs`, each run of spaces and of ends of lines one space: a phrase cut
/// between two lines is found.
fn said(attrs: &[Attribute]) -> String {
    let text = documentation(attrs);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What follows the word `word` among the arguments of an attribute `#[<path>(…)]` of `attrs`, the
/// texts and what an argument holds within itself not looked at: `= "…"` for `domain` of
/// `#[settings(domain = "…")]`.
fn after_word(
    attrs: &[Attribute],
    path: &str,
    word: &str,
) -> Option<impl Iterator<Item = TokenTree>> {
    attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident(path))
        .filter_map(|attribute| attribute.meta.require_list().ok())
        .find_map(|list| {
            let mut tokens = list.tokens.clone().into_iter();
            tokens
                .any(|token| matches!(token, TokenTree::Ident(one) if one == word))
                .then_some(tokens)
        })
}

/// How `words` hold the field `name` taken from a value.
fn taken(name: &str) -> String {
    format!(".{name}")
}

/// Adds the words of `code` to `words`, each of its texts as one word, its quotes with it.
fn add_words(code: TokenStream, words: &mut BTreeSet<String>) {
    // One dot takes a field; two make a range.
    let mut dots = 0_u32;
    for token in code {
        let before = core::mem::take(&mut dots);
        match token {
            TokenTree::Group(group) => add_words(group.stream(), words),
            TokenTree::Punct(sign) if sign.as_char() == '.' => dots = before + 1,
            TokenTree::Ident(word) => {
                let word = word.to_string();
                if before == 1 {
                    words.insert(taken(&word));
                }
                words.insert(word);
            }
            TokenTree::Literal(text) => {
                words.insert(text.to_string());
            }
            TokenTree::Punct(_) => {}
        }
    }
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
        let Some(mut after) = after_word(&item.attrs, "settings", "domain") else {
            return;
        };
        let Some(TokenTree::Literal(domain)) = after.nth(1).filter(|_| !test_only(&item.attrs))
        else {
            return;
        };
        self.declaration(item.span());
        for field in &item.fields {
            // A setting of the build is read by the option of the build it stands for.
            let built = after_word(&field.attrs, "setting", "build").is_some();
            if let Some(name) = &field.ident
                && !built
            {
                self.fields.push(Field {
                    set: item.ident.to_string(),
                    domain: domain.to_string(),
                    name: name.to_string(),
                    waits: said(&field.attrs).contains(NOT_READ_YET),
                });
            }
        }
    }

    fn visit_field_pat(&mut self, field: &'ast syn::FieldPat) {
        if let Member::Named(name) = &field.member {
            self.words.insert(taken(&name.to_string()));
        }
        visit::visit_field_pat(self, field);
    }
}

/// What the guards read in the source `text`.
fn read(text: &str) -> syn::Result<Source> {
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
    add_words(syn::parse_str(&code)?, &mut source.words);
    Ok(source)
}

/// The crate of the source `file` ([`engine_sources`]).
fn crate_of(file: &str) -> &str {
    file.split_once('/').map_or(file, |(name, _)| name)
}

/// What is wrong with the settings of `sources`: one nothing reads that does not say it, and one
/// that says it and is read.
fn misread(sources: &[(String, Source)]) -> Vec<String> {
    let mut words: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (file, source) in sources {
        let of_crate = words.entry(crate_of(file)).or_default();
        of_crate.extend(source.words.iter().map(String::as_str));
    }
    let mut wrong = Vec::new();
    for (file, source) in sources {
        for Field {
            set,
            domain,
            name,
            waits,
        } in &source.fields
        {
            let constant = name.to_uppercase();
            let ways = [
                taken(name),
                format!("{constant}{NAME_CONSTANT}"),
                constant,
                format!("{}.{name}\"", domain.trim_end_matches('"')),
            ];
            let read = words
                .iter()
                .filter(|(of, words)| **of == crate_of(file) || words.contains(set.as_str()))
                .any(|(_, words)| ways.iter().any(|way| words.contains(way.as_str())));
            match (read, *waits) {
                (false, false) => wrong.push(format!("{set}.{name}: nothing reads it")),
                (true, true) => wrong.push(format!("{set}.{name}: it is read, and says not")),
                _ => {}
            }
        }
    }
    wrong
}

/// Every source of the crates under `crates`, but the aids of their tests, each with its name.
fn sources(crates: &Path) -> Result<Vec<(String, Source)>> {
    let mut found = Vec::new();
    for (file, path) in engine_sources(crates)? {
        if file
            .split('/')
            .any(|part| part.starts_with(TEST_AIDS_PREFIX))
        {
            continue;
        }
        let text = std::fs::read_to_string(&path).map_err(Error::io(action::READ, &path))?;
        let source = read(&text).map_err(|error| Error::Usage(format!("{file}: {error}")))?;
        found.push((file, source));
    }
    Ok(found)
}

/// Both guards on the engine, its sources read once.
#[test]
fn every_setting_of_the_engine_is_read_and_no_new_time_is_structure() -> Result<()> {
    let root = bench_runner::test_support::repository_root();
    let sources = sources(&root.join(ENGINE_DIRECTORY))?;
    assert!(
        sources.iter().any(|(_, source)| !source.fields.is_empty()),
        "the settings of the engine are read"
    );
    let wrong = misread(&sources);
    assert!(
        wrong.is_empty(),
        "give an effect to the setting, or write « Not read yet: … » in its documentation; take \
         the phrase away once it is read: {wrong:#?}"
    );
    let mut times: Vec<(&str, &str)> = sources
        .iter()
        .flat_map(|(file, source)| {
            source
                .times
                .iter()
                .map(|name| (file.as_str(), name.as_str()))
        })
        .collect();
    times.sort_unstable();
    assert_eq!(
        times, KNOWN_TIMES,
        "declare a setting for a new time, or write « Not a setting: … » in its documentation; \
         take a time that left the code out of `KNOWN_TIMES`"
    );
    Ok(())
}

/// Faults: a word that is no reading (a parameter, a text, the end of a range, the field of a crate
/// that does not know the set) counted as one; a reading by a pattern or by another crate not seen.
#[test]
fn a_setting_nothing_reads_is_told_and_one_that_waits_is_not() -> syn::Result<()> {
    let declaring = "/// The set.\n\
        #[derive(Settings)]\n\
        #[settings(domain = \"d\")]\n\
        struct S {\n\
        /// Read by its name: what its reader has not read yet.\n\
        named: u32,\n\
        /// Read by its constant.\n\
        listed: u32,\n\
        /// Read by a pattern.\n\
        parted: u32,\n\
        /// Read by another crate.\n\
        lent: u32,\n\
        /// Read by its whole name.\n\
        asked: u32,\n\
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
        fn f(s: &S, forgotten: u32) -> u32 { s.named + s.stale } // s.forgotten\n\
        fn h(S { parted, .. }: &S) -> bool { (0..forgotten).contains(parted) }\n\
        const TOLD: &str = \"see d.forgotten and d.waiting\";\n\
        const ASKED_FOR: &str = \"d.asked\";\n\
        const KEY: &str = S::LISTED_NAME;\n\
        #[cfg(test)]\nmod checks {\n    fn g(s: &S) -> u32 { s.forgotten }\n}\n";
    let sources = [
        ("one/lib.rs".to_owned(), read(declaring)?),
        (
            "two/lib.rs".to_owned(),
            read("fn f(s: &one::S) -> u32 { s.lent }")?,
        ),
        (
            "three/lib.rs".to_owned(),
            read("fn f(s: &Else) -> u32 { s.forgotten }")?,
        ),
    ];
    assert_eq!(
        misread(&sources),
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
        /// Fixed (structure): a rest.\n\
        const REST_S: u32 = 5;\n\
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
    let source = read(text)?;
    assert_eq!(source.times, ["WAIT", "PAUSE_MS", "REST_S", "DELAY"]);
    Ok(())
}
