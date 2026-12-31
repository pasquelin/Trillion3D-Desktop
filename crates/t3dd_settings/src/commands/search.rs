//! What the commands that run at once read (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/171-reglages-surface-de-commande.md` §9, `001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md`, point
//! 6): `setting.search` and `setting.get_schema`; and the coverage of the declarations, which
//! `setting.coverage.check` computes at node S2 from the state of the service
//! (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
//! point 48 (a)). Nothing live in what is frozen: the catalogue (`SettingsCatalog`) and the search
//! (`SettingsSearch`), both made once at the freeze, on the thread of the facade, and published
//! with the registry of commands; read without a lock from any thread.
//!
//! The search ranks the settings by the one ranking of the engine, that of `command.search`
//! (`t3dd_command::SearchIndex`, BM25F over four fields): the name, the first line of the
//! description, the rest of it, and the unit, the group and the module. Built once.

use serde_json::{Map, Value};
use t3dd_base::CODE_SEPARATOR;
use t3dd_command::settings::SearchSettings;
use t3dd_command::{FIELDS, SearchIndex};
use t3dd_reflect::{Reflect, ReflectError, check_bounds, resolve, value_as};

use crate::commands::catalog::{SettingsCatalog, first_sentence, schema_words};
use crate::commands::declared::FileSettings;
use crate::commands::forms::{CoverageResult, CoverageRow, SearchHit, SearchResult};
use crate::decl::{
    DefaultOrigin, DefaultRule, GroupName, MachineRule, SettingSetValue, SettingTexts, TakesEffect,
};
use crate::index::{DeclIndex, SettingKey};
use crate::registry::kind::ScalarKind;
use crate::registry::{Ctx, SettingsRegistry, write_at};
use crate::value::SettingValue;

/// What the search keeps of one setting: its texts, drawn from the full schema (the schema
/// itself is read where the catalogue keeps it, `SettingsCatalog::schema_of`).
#[derive(Clone, Debug)]
struct Entry {
    name: Box<str>,
    summary: Box<str>,
    description: Box<str>,
}

/// The search of the settings and the texts of each setting, made once at the freeze and
/// published with the registry of commands: what `setting.search` and `setting.describe`
/// read, never a live value.
pub struct SettingsSearch {
    index: SearchIndex,
    entries: Vec<Entry>,
    /// `setting.search_page_size` at the freeze: the hits of a search that gives no `limit`.
    page_size: u32,
    /// Every key, in the order of the names: what `setting.list`, `setting.get {prefix}` and
    /// `setting.export` walk, never sorted again.
    name_order: NameOrder,
}

/// Every key of a registry in the order of its names, made once (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
/// `001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`, point 1): at the freeze of the search, in the job of a preview, or once per call
/// of a tool. Made only by [`NameOrder::of`], so that an order a page walks is always sorted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameOrder {
    keys: Box<[SettingKey]>,
    /// The count of the declarations of the index it was made of: a page checks it against its
    /// registry in a build of development, a rough guard by the count alone (two registries of
    /// the same count pass it).
    declared: usize,
}

impl NameOrder {
    /// Every key of `index`, sorted by name.
    pub fn of(index: &DeclIndex) -> Self {
        let mut keys: Box<[SettingKey]> = (0..index.len())
            .filter_map(crate::registry::key_at)
            .collect();
        keys.sort_unstable_by(|a, b| index.name(*a).cmp(index.name(*b)));
        Self {
            keys,
            declared: index.len(),
        }
    }

    /// The count of the declarations of the index it was made of.
    pub(crate) fn declared(&self) -> usize {
        self.declared
    }

    /// The keys, in the order of their names.
    pub(crate) fn keys(&self) -> &[SettingKey] {
        &self.keys
    }
}

impl SettingsSearch {
    /// The search of the settings of `registry`, frozen, whose catalogue is `catalog`, ranked
    /// with the settings of the search of the commands: once, on the thread of the facade.
    pub fn freeze(
        registry: &SettingsRegistry,
        catalog: &SettingsCatalog,
        settings: &SearchSettings,
    ) -> Self {
        let document: Value = serde_json::from_slice(&catalog.schema().full).unwrap_or_default();
        let empty = Map::new();
        let null = Value::Null;
        let defs = document
            .get("$defs")
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        let index = catalog.index();
        let mut entries = Vec::with_capacity(index.len());
        let mut words = Vec::with_capacity(index.len());
        for key in (0..index.len()).filter_map(crate::registry::key_at) {
            let name = index.name(key);
            // Borrowed, not copied: each schema is written once, below.
            let schema = defs.get(name).unwrap_or(&null);
            let text = |field: &str| schema.get(field).and_then(Value::as_str).unwrap_or("");
            let description = text("description").split_whitespace().collect::<Vec<_>>();
            let description = description.join(" ");
            let summary = first_sentence(&description);
            let rest = description
                .get(summary.len()..)
                .unwrap_or_default()
                .trim()
                .to_owned();
            let others = format!(
                "{} {} {}",
                text(schema_words::UNIT),
                text(schema_words::GROUP),
                text(schema_words::MODULE)
            );
            words.push([name.replace(['.', '_'], " "), summary.clone(), rest, others]);
            entries.push(Entry {
                name: Box::from(name),
                summary: summary.into_boxed_str(),
                description: description.into_boxed_str(),
            });
        }
        let documents: Vec<[&str; FIELDS]> = words
            .iter()
            .map(|fields| core::array::from_fn(|field| fields[field].as_str()))
            .collect();
        let page_size = registry
            .current(FileSettings::DECL, None)
            .and_then(|set| value_as::<FileSettings>(set))
            .map_or_else(
                || FileSettings::SEARCH_PAGE_SIZE_DEFAULT,
                |held| held.search_page_size,
            );
        Self {
            index: SearchIndex::build(&documents, settings),
            entries,
            page_size,
            name_order: NameOrder::of(index),
        }
    }

    /// Every key, in the order of the names, frozen with the search: what a page of
    /// `setting.list`, `setting.get {prefix}` and `setting.export` walks.
    pub fn name_order(&self) -> &NameOrder {
        &self.name_order
    }

    /// The settings that match `query`, best first, at most `limit` (the page frozen with
    /// the search when 0).
    pub(crate) fn search(&self, query: &str, limit: u32) -> SearchResult {
        let limit = if limit == 0 { self.page_size } else { limit };
        let hits = self
            .index
            .search(query, usize::try_from(limit).unwrap_or(usize::MAX));
        SearchResult {
            hits: hits
                .into_iter()
                .filter_map(|hit| {
                    let entry = self.entries.get(hit.rank)?;
                    Some(SearchHit {
                        name: String::from(&*entry.name),
                        summary: String::from(&*entry.summary),
                        score: hit.score,
                    })
                })
                .collect(),
        }
    }

    /// The description of `key`, its spaces folded.
    pub(crate) fn description_of(&self, key: SettingKey) -> &str {
        self.entries
            .get(key.index())
            .map_or("", |entry| &entry.description)
    }

    /// The report of the coverage of the declarations of `registry`, computed now, from its state
    /// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    /// point 48 (a)): what `setting.coverage.check` answers at each call, and what the check of the
    /// coverage reads on each host and each machine. No host computes it at its start.
    pub fn coverage_of(registry: &SettingsRegistry) -> CoverageResult {
        coverage(registry)
    }
}

/// The coverage of the declarations of `registry` (C-9), on its machine and for its host:
/// what each declaration lacks, its declaration and its default (within its bounds, its
/// length and its pattern, a derived one within its bounds without being brought there); the
/// defaults still to measure; the `machine = none` whose origin is a measure on the machine
/// of measure, to read again (DEC-105); the constants the declarations name for a default or a
/// bound, which only the join of `dev.settings_coverage.check` to the listing of the code verifies
/// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
/// points 16, 18 and 41 (c)); the checks of a set that named a setting it does not hold (point 43
/// (b)). One line per declaration: the settings per key of one field share theirs, read at the
/// first key. Computed at each call of `setting.coverage.check`, at node S2, and by
/// `SettingsSearch::coverage_of`, which the test `settings_coverage` calls on a registry per
/// profile of host and per synthetic machine; never at the start of a host (point 48 (a)).
fn coverage(registry: &SettingsRegistry) -> CoverageResult {
    let index = registry.decl_index();
    let mut result = CoverageResult {
        settings: t3dd_base::saturated_u32(index.len()),
        ..CoverageResult::default()
    };
    let mut released = Vec::new();
    // A copy of each set, its defaults put in one by one for the reflection to check.
    let mut copies: Vec<Option<Box<dyn SettingSetValue>>> = Vec::new();
    for key in (0..index.len()).filter_map(crate::registry::key_at) {
        // A key whose module gives its default names the constant of that default, under the
        // full name of the key (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md`).
        // A default the manifest of its module gives names no constant.
        if let Some(default) = index.key_default(key)
            && !super::catalog::given_by_manifest(default.text)
        {
            for constant in constants_in(default.text) {
                result
                    .named_constants
                    .push(named_line(index.name(key), DEFAULT_KIND, constant));
            }
        }
        // The settings per key of one field share one declaration, read at the first key: one
        // pass over the settings, each read once, linear in their count.
        if index.key_slot(key).is_some_and(|slot| slot != 0) {
            continue;
        }
        let (Some(decl), Some((set, field))) = (index.decl(key), index.location(key)) else {
            continue;
        };
        let mut lacks = declaration_lacks(registry, key);
        lacks.extend(default_lacks(registry, key, &mut copies, &mut released));
        if !lacks.is_empty() {
            result.incomplete.push(CoverageRow {
                name: String::from(decl.name),
                lacks: lacks.into_iter().map(String::from).collect(),
            });
        }
        match (decl.origin, decl.machine) {
            (DefaultOrigin::ToMeasure(text), _) => {
                result
                    .to_measure
                    .push(format!("{}{CODE_SEPARATOR}{text}", decl.name));
            }
            (DefaultOrigin::Measure(text), MachineRule::None) => {
                result
                    .measured_without_machine
                    .push(format!("{}{CODE_SEPARATOR}{text}", decl.name));
            }
            _ => {}
        }
        let texts = registry
            .current(set, None)
            .and_then(|value| value.texts().get(field.index()));
        if let Some(texts) = texts {
            for (kind, constant) in named_constants(texts) {
                result
                    .named_constants
                    .push(named_line(decl.name, kind, constant));
            }
        }
    }
    // A check that named a setting its set does not hold: a fault of its declaration.
    for decl in registry.misnamed_checks() {
        result.incomplete.push(CoverageRow {
            name: String::from(decl.type_name),
            lacks: vec![String::from(MISNAMED_CHECK)],
        });
    }
    result
}

/// What a set lacks whose check names a setting it does not hold
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
/// `001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
/// point 43 (b)).
const MISNAMED_CHECK: &str = "a check that names the settings of its set by their full names";

/// The line of `named_constants` that says `constant` gives the `kind` of `name`:
/// `<name> (<kind>) <- <path>`.
fn named_line(name: &str, kind: &str, constant: &str) -> String {
    format!("{name} ({kind}) <- {constant}")
}

/// What a constant of a default is called in `named_constants`, as the listing of the code
/// calls it (`Setting default (<key>):`).
const DEFAULT_KIND: &str = "default";

/// What a constant of a bound is called, likewise (`Setting bound (<key>):`).
const BOUND_KIND: &str = "bound";

/// The constants the texts of a declaration name, each with what it gives: `default`, or
/// `bound` for a bound of its range or of its length. A constant is a path whose last segment
/// is written in capitals, alone or anywhere in an expression: under a sign, a conversion, an
/// operator or a constructor (`Some(t3dd_kit::MOST)`, `MOST_BIAS as i16`, `-OFFSET`,
/// `RING_RECORDS * 2`;
/// `001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
/// points 41 (c) and 42 (c)).
fn named_constants(texts: &SettingTexts) -> impl Iterator<Item = (&'static str, &'static str)> {
    let bounds = [texts.range, texts.length]
        .into_iter()
        .flatten()
        .flat_map(|bounds| [bounds.least, bounds.greatest]);
    texts
        .default
        .iter()
        .map(|text| (DEFAULT_KIND, *text))
        .chain(bounds.map(|text| (BOUND_KIND, text)))
        .flat_map(|(kind, text)| constants_in(text).map(move |constant| (kind, constant)))
}

/// The constants named in `text`: each path of names joined by `::` whose last segment is in
/// capitals, with a letter in it, out of a text or a character between quotes
/// (`String::from("RGB")` names none;
/// `001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
/// point 48 (e)).
fn constants_in(text: &'static str) -> impl Iterator<Item = &'static str> {
    unquoted(text).into_iter().flat_map(|part| {
        part.split(|letter: char| {
            !(letter.is_ascii_alphanumeric() || letter == '_' || letter == ':')
        })
        .map(|path| path.trim_matches(':'))
        .filter(|path| names_a_constant(path))
    })
}

/// The parts of `text` out of quotes: a text between `"`, its escapes read, and a character
/// between `'`.
fn unquoted(text: &'static str) -> Vec<&'static str> {
    let mut parts = Vec::new();
    let mut from = 0;
    let mut letters = text.char_indices();
    while let Some((at, letter)) = letters.next() {
        if letter != '"' && letter != '\'' {
            continue;
        }
        parts.push(&text[from..at]);
        // To the closing quote, past an escaped one.
        let mut escaped = false;
        from = text.len();
        for (end, inner) in letters.by_ref() {
            if escaped {
                escaped = false;
            } else if inner == '\\' {
                escaped = true;
            } else if inner == letter {
                from = end + inner.len_utf8();
                break;
            }
        }
    }
    parts.push(&text[from..]);
    parts
}

/// Whether `text` is the path of a constant: segments of a name joined by `::`, the last in
/// capitals, with a letter in it.
fn names_a_constant(text: &str) -> bool {
    let (path, last) = text.rsplit_once("::").unwrap_or(("", text));
    let word = |segment: &str| {
        !segment.is_empty()
            && segment
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !segment.starts_with(|c: char| c.is_ascii_digit())
    };
    (path.is_empty() || path.split("::").all(word))
        && word(last)
        && last.chars().any(|c| c.is_ascii_uppercase())
        && !last.chars().any(|c| c.is_ascii_lowercase())
}

/// What a derived default lacks that the rule brought within its bounds on this machine.
const DERIVED_WITHIN: &str = "a derived default within its bounds on this machine";

/// What the default of `key`, on the machine and for the host of `registry`, lacks: to be one
/// the reflection admits, within its bounds, its length and its pattern, by the one check of the
/// reflection (`t3dd_reflect::check_bounds`,
/// `001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
/// point 41 (c)), on a copy of its set kept in `copies`; a derived default, not to be brought
/// within its bounds. A fixed default is read where the registry holds it, never copied.
fn default_lacks(
    registry: &SettingsRegistry,
    key: SettingKey,
    copies: &mut Vec<Option<Box<dyn SettingSetValue>>>,
    released: &mut Vec<SettingValue>,
) -> Vec<&'static str> {
    let mut lacks = Vec::new();
    let Some(info) = registry.info(key) else {
        return lacks;
    };
    let derived = info.decl.default.is_derived().then(|| {
        let (value, brought_within) = registry.derive(key, Ctx::Common, released);
        if brought_within {
            lacks.push(DERIVED_WITHIN);
        }
        value
    });
    if copies.len() <= info.set {
        copies.resize_with(info.set + 1, || None);
    }
    let copy = match copies.get_mut(info.set) {
        Some(Some(copy)) => Some(copy),
        Some(slot) => {
            *slot = registry.set_copy(info.set);
            slot.as_mut()
        }
        None => None,
    };
    let Some(copy) = copy else {
        return lacks;
    };
    // A key whose module gives its default holds that default, checked at the freeze; the
    // declaration's, for every key of a setting per key, is read at the rank past every key.
    let past_keys = info
        .decl
        .keys
        .and_then(|keys| registry.decl_index().keys_of(keys))
        .map(<[_]>::len);
    let of_declaration;
    let value = match (&derived, past_keys) {
        (Some(value), _) => value,
        (None, Some(rank)) => {
            of_declaration = copy.read_keyed(info.field, rank);
            &of_declaration
        }
        (None, None) => &info.declared,
    };
    let checked = write_at(&mut **copy, info.field, info.key_slot, value)
        .map_err(|_| ReflectError::TypeMismatch)
        .and_then(|()| {
            let reflected: &dyn Reflect = &**copy;
            resolve(reflected, &info.path).and_then(|leaf| check_bounds(info.leaf, leaf))
        });
    match checked {
        Ok(()) => {}
        Err(ReflectError::OutOfRange) => lacks.push("a default within its bounds"),
        Err(ReflectError::TooLong | ReflectError::TooShort) => {
            lacks.push("a default within its length");
        }
        Err(ReflectError::PatternMismatch) => lacks.push("a default that matches its pattern"),
        Err(_) => lacks.push("a default of the kind of its setting"),
    }
    released.clear();
    lacks
}

/// What the declaration of `key` lacks for the coverage of the settings (C-9), the same on
/// every machine: the origin of its default, bounds and a unit for a number, a description, a
/// group of one segment or `group = none`, a source besides its default (none for a setting
/// fixed by the build), the reason of its moment of effect, `machine = none` or a derived
/// default. The one rule of the declarations: `setting.coverage.check` and the test
/// `settings_coverage` both read it (`001-socle-du-moteur-et-reglages/192-reglages-decision-017-validation.md`, point 9); what
/// only shows while running (a default within its bounds on each machine) is checked there.
/// Without the texts of the reflection in this build, a description cannot be read and is not
/// asked.
pub fn declaration_lacks(registry: &SettingsRegistry, key: SettingKey) -> Vec<&'static str> {
    let index = registry.decl_index();
    let (Some(decl), Some((set, field)), Some(kind), Some(leaf)) = (
        index.decl(key),
        index.location(key),
        registry.kind(key),
        registry.field_desc(key),
    ) else {
        return vec!["a declaration the registry knows"];
    };
    let mut lacks = Vec::new();
    let numeric = matches!(
        kind.scalar,
        ScalarKind::Int { .. } | ScalarKind::Float { .. } | ScalarKind::Vector { .. }
    );
    let origin = match decl.origin {
        DefaultOrigin::Measure(text)
        | DefaultOrigin::Trillion3d(text)
        | DefaultOrigin::Standard(text)
        | DefaultOrigin::Fact(text)
        | DefaultOrigin::Reasoning(text)
        | DefaultOrigin::ToMeasure(text) => text,
    };
    if origin.trim().is_empty() {
        lacks.push("the origin of its default");
    }
    if numeric && leaf.range.is_none() {
        lacks.push("bounds");
    }
    if (numeric || kind.scalar == ScalarKind::Rate) && leaf.unit.is_none() {
        lacks.push("a unit");
    }
    if t3dd_command::texts_present() && leaf.texts.doc().is_none_or(|doc| doc.trim().is_empty()) {
        lacks.push("a description");
    }
    if let GroupName::Named(group) = set.group_of(field)
        && (group.is_empty() || group.contains('.'))
    {
        lacks.push("a group of one segment, or `group = none`");
    }
    // A setting fixed by the build is in no file: it has no source to write, and must say
    // none; any other has one at least.
    let built = matches!(decl.takes_effect, TakesEffect::Build { .. });
    if built == decl.sources.has_writable_source() {
        lacks.push(if built {
            "no source: it is fixed by the build"
        } else {
            "a source besides its default"
        });
    }
    let reason = match decl.takes_effect {
        TakesEffect::NextBoundary => "immediate",
        TakesEffect::Reload { reason, .. } | TakesEffect::Build { reason } => reason,
    };
    if reason.trim().is_empty() {
        lacks.push("the reason of its moment of effect");
    }
    if !matches!(decl.default, DefaultRule::Derived { .. }) && decl.machine != MachineRule::None {
        lacks.push("`machine = none` or a derived default");
    }
    lacks
}

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, HostProfile};

    use super::*;
    use crate::commands::declare_sets;
    use crate::decl::BoundTexts;
    use crate::registry::SettingsBuilder;
    use crate::test_support::{freeze, frozen_sets};

    /// The coverage of the settings of this crate, frozen on a machine that tells nothing.
    fn own_coverage() -> CoverageResult {
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        assert!(declare_sets(&mut builder).is_ok());
        coverage(&freeze(builder))
    }

    #[test]
    fn coverage_lists_what_a_review_reads() {
        let result = own_coverage();
        assert!(result.incomplete.is_empty(), "{:?}", result.incomplete);
        // The one `machine = none` from a measure: the reader of the files of the author.
        assert_eq!(result.measured_without_machine.len(), 1);
        let author_files = format!(
            "{}{CODE_SEPARATOR}",
            crate::RegistrySettings::AUTHOR_FILES_NAME
        );
        assert!(result.measured_without_machine[0].starts_with(&author_files));
        assert!(
            result
                .to_measure
                .iter()
                .any(|line| line.starts_with(&format!(
                    "{}{CODE_SEPARATOR}",
                    FileSettings::QUEUE_CAPACITY_NAME
                )))
        );
        // A bound named by a constant: the size of a page, by the limit of the protocol.
        assert!(
            result
                .named_constants
                .iter()
                .any(|line| line == "setting.list_page_size (bound) <- PAGE_SIZE_MAX"),
            "{:?}",
            result.named_constants
        );
    }

    /// The hits of `query` without a limit, in a registry of this crate whose session sets
    /// `values` before the freeze.
    fn hits_of(query: &str, values: &[(&str, u64)]) -> usize {
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        assert!(declare_sets(&mut builder).is_ok());
        let arguments: Vec<crate::registry::CommandLineSetting> = (0..)
            .zip(values)
            .map(
                |(argument, (name, value))| crate::registry::CommandLineSetting {
                    target: Box::from(*name),
                    value: crate::source::EntryValue::Value(SettingValue::Unsigned(*value)),
                    argument,
                },
            )
            .collect();
        builder.add_command_line(&arguments);
        let registry = freeze(builder);
        let catalog = SettingsCatalog::freeze(&registry);
        let search = SettingsSearch::freeze(&registry, &catalog, &SearchSettings::default());
        search.search(query, 0).hits.len()
    }

    #[test]
    fn search_page_follows_its_own_setting() {
        // Both sizes of a page answer the word, and more than one hit is found.
        let all = hits_of("page", &[]);
        assert!(all > 1, "{all}");
        // The page of the search is its own setting...
        assert_eq!(
            hits_of(
                "page",
                &[(crate::commands::FileSettings::SEARCH_PAGE_SIZE_NAME, 1)]
            ),
            1
        );
        // ... never that of the list.
        assert_eq!(
            hits_of(
                "page",
                &[(crate::commands::FileSettings::LIST_PAGE_SIZE_NAME, 1)]
            ),
            all
        );
    }

    /// A set whose default lies out of its bounds, which only the coverage refuses.
    #[derive(Clone, Debug, PartialEq, crate::Settings, t3dd_reflect::Reflect)]
    #[reflect(name = "trial.coverage_settings", version = 1, default)]
    #[settings(domain = "trial", group = none)]
    struct TrialSettings {
        /// A count whose default lies past its bounds.
        #[reflect(range(1..=4), unit = "none")]
        #[setting(default = 9, machine = none, origin = "reasoning: a test",
                  sources = "project", writer = author)]
        count: u32,
    }

    /// A set with a setting per key whose default waits for a measure.
    #[derive(Clone, Debug, PartialEq, crate::Settings, t3dd_reflect::Reflect)]
    #[reflect(name = "trial.keyed_settings", version = 1, default)]
    #[settings(domain = "keyed", group = none)]
    struct KeyedTrialSettings {
        /// A level per kind.
        #[reflect(range(0..=5), unit = "none")]
        #[setting(default = 2, machine = none, origin = "to_measure: a bench of the tests",
                  sources = "project", writer = author, keys = "trial_kinds")]
        level: crate::KeyedSetting<u8>,
    }

    #[test]
    fn coverage_reads_a_declaration_once_for_all_its_keys() {
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        let kinds = ["sun", "spot", "area"].map(t3dd_base::test_support::name_key);
        builder.declare_keys("trial_kinds", &kinds.map(crate::DeclaredKey::from));
        assert!(
            builder
                .add_set(t3dd_base::ModuleName("keyed"), KeyedTrialSettings::DECL)
                .is_ok()
        );
        let registry = freeze(builder);
        // Three settings, one declaration: said once.
        let keyed = (0..registry.len())
            .filter_map(crate::registry::key_at)
            .filter(|key| registry.decl_index().name(*key).starts_with("keyed."))
            .count();
        assert_eq!(keyed, kinds.len());
        let result = coverage(&registry);
        let said: Vec<&String> = result
            .to_measure
            .iter()
            .filter(|line| line.starts_with("keyed."))
            .collect();
        assert_eq!(said, ["keyed.level.*: a bench of the tests"]);
    }

    #[test]
    fn coverage_refuses_a_default_out_of_its_bounds() {
        let registry = frozen_sets(HostKind::Game, &[("trial", TrialSettings::DECL)]);
        let result = coverage(&registry);
        assert!(
            result.incomplete.iter().any(
                |row| row.name == "trial.count" && row.lacks == ["a default within its bounds"]
            ),
            "{:?}",
            result.incomplete
        );
    }

    #[test]
    fn constants_are_named_alone_or_inside_an_expression() {
        let cases: [(&'static str, &[&str]); 19] = [
            // Between quotes, a text or a character names nothing.
            (r#"String::from("RGB")"#, &[]),
            ("pick('A', MOST)", &["MOST"]),
            (r#"label("A \" B", NAME)"#, &["NAME"]),
            ("PAGE_SIZE_MAX", &["PAGE_SIZE_MAX"]),
            (
                "t3dd_journal::RING_RECORDS",
                &["t3dd_journal::RING_RECORDS"],
            ),
            ("::core::u8::MAX", &["core::u8::MAX"]),
            ("Some(t3dd_kit::MOST)", &["t3dd_kit::MOST"]),
            ("MOST_BIAS as i16", &["MOST_BIAS"]),
            ("-OFFSET", &["OFFSET"]),
            ("RING_RECORDS*2", &["RING_RECORDS"]),
            ("String::from(NAME_DEFAULT)", &["NAME_DEFAULT"]),
            (
                "crate::commands::forms::PATH_BYTES as u32",
                &["crate::commands::forms::PATH_BYTES"],
            ),
            ("16*MIB", &["MIB"]),
            ("4_096", &[]),
            ("true", &[]),
            ("ProfileLimitPolicy::Clamp", &[]),
            ("16<<20", &[]),
            ("-1", &[]),
            ("1.0/2.0", &[]),
        ];
        for (text, constants) in cases {
            assert_eq!(constants_in(text).collect::<Vec<_>>(), constants, "{text}");
        }
        let texts = SettingTexts {
            default: &["MOST"],
            range: Some(BoundTexts {
                least: "1",
                greatest: "crate::MOST",
            }),
            length: None,
        };
        assert_eq!(
            named_constants(&texts).collect::<Vec<_>>(),
            [("default", "MOST"), ("bound", "crate::MOST")]
        );
    }
}
