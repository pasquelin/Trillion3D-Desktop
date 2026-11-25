//! What the commands that run at once read (`docs/design/reglages.md` §9, amendment 16, point
//! 6): `setting.search`, `setting.get_schema`, `setting.coverage.check`. Nothing live: the
//! catalogue (`SettingsCatalog`) and the search (`SettingsSearch`), both made once at the
//! freeze, on the thread of the facade, and published with the registry of commands; read
//! without a lock from any thread.
//!
//! The search ranks the settings by the one ranking of the engine, that of `command.search`
//! (`t3dd_command::SearchIndex`, BM25F over four fields): the name, the first line of the
//! description, the rest of it, and the unit, the group and the module. Built once.

use serde_json::{Map, Value};
use t3dd_command::settings::SearchSettings;
use t3dd_command::{FIELDS, SearchIndex};
use t3dd_reflect::value_as;

use crate::commands::catalog::SettingsCatalog;
use crate::commands::declared::{FILE_SET, FileSettings};
use crate::commands::forms::{CoverageResult, CoverageRow, SearchHit, SearchResult};
use crate::decl::{DefaultOrigin, DefaultRule, GroupName, MachineRule, TakesEffect};
use crate::index::SettingKey;
use crate::registry::SettingsRegistry;
use crate::registry::kind::ScalarKind;

/// What the search keeps of one setting: its texts, drawn from the full schema.
#[derive(Clone, Debug)]
struct Entry {
    name: Box<str>,
    summary: Box<str>,
    description: Box<str>,
    /// Its schema, JSON Schema 2020-12, as the catalogue wrote it.
    schema: Box<str>,
}

/// The search of the settings and the texts of each setting, made once at the freeze and
/// published with the registry of commands: what `setting.search`, `setting.describe` and
/// `setting.coverage.check` read, never a live value.
pub struct SettingsSearch {
    index: SearchIndex,
    entries: Vec<Entry>,
    /// `setting.list_page_size` at the freeze: the hits of a search that gives no `limit`.
    page_size: u32,
    coverage: CoverageResult,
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
                text("x-t3dd-unit"),
                text("x-t3dd-group"),
                text("x-t3dd-module")
            );
            words.push([name.replace(['.', '_'], " "), summary.clone(), rest, others]);
            entries.push(Entry {
                name: Box::from(name),
                summary: summary.into_boxed_str(),
                description: description.into_boxed_str(),
                schema: schema.to_string().into_boxed_str(),
            });
        }
        let documents: Vec<[&str; FIELDS]> = words
            .iter()
            .map(|fields| core::array::from_fn(|field| fields[field].as_str()))
            .collect();
        let page_size = registry
            .current(&FILE_SET, None)
            .and_then(|set| value_as::<FileSettings>(set))
            .map_or_else(
                || FileSettings::default().list_page_size,
                |held| held.list_page_size,
            );
        Self {
            index: SearchIndex::build(&documents, settings),
            entries,
            page_size,
            coverage: coverage(registry),
        }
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

    /// The schema of `key`, as the catalogue wrote it.
    pub(crate) fn schema_of(&self, key: SettingKey) -> &str {
        self.entries
            .get(key.index())
            .map_or("{}", |entry| &entry.schema)
    }

    /// The description of `key`, its spaces folded.
    pub(crate) fn description_of(&self, key: SettingKey) -> &str {
        self.entries
            .get(key.index())
            .map_or("", |entry| &entry.description)
    }

    /// The report of the coverage of the declarations (C-9), made at the freeze.
    pub(crate) fn coverage(&self) -> &CoverageResult {
        &self.coverage
    }
}

/// The first sentence of a description: up to its first full stop followed by the end or by a
/// capital.
fn first_sentence(text: &str) -> String {
    for (at, _) in text.match_indices('.') {
        let rest = &text[at + 1..];
        let after = rest.trim_start();
        if rest.is_empty()
            || (after.len() < rest.len() && after.chars().next().is_some_and(char::is_uppercase))
        {
            return String::from(&text[..=at]);
        }
    }
    String::from(text)
}

/// The coverage of the declarations of `registry` (C-9): what each setting lacks, and the
/// defaults still to measure. What a declaration says is the same on every machine; that each
/// default lies within its bounds on every synthetic machine is the test `settings_coverage`'s,
/// which freezes a registry per machine.
fn coverage(registry: &SettingsRegistry) -> CoverageResult {
    let index = registry.decl_index();
    let mut result = CoverageResult {
        settings: u32::try_from(index.len()).unwrap_or(u32::MAX),
        ..CoverageResult::default()
    };
    for key in (0..index.len()).filter_map(crate::registry::key_at) {
        let name = index.name(key);
        if let Some(DefaultOrigin::ToMeasure(text)) = index.decl(key).map(|decl| decl.origin) {
            result.to_measure.push(format!("{name}: {text}"));
        }
        let lacks = declaration_lacks(registry, key);
        if !lacks.is_empty() {
            result.incomplete.push(CoverageRow {
                name: String::from(name),
                lacks: lacks.into_iter().map(String::from).collect(),
            });
        }
    }
    result
}

/// What the declaration of `key` lacks for the coverage of the settings (C-9), the same on
/// every machine: the origin of its default, bounds and a unit for a number, a description, a
/// group of one segment or `group = none`, a source besides its default (none for a setting
/// fixed by the build), the reason of its moment of effect, `machine = none` or a derived
/// default. The one rule of the declarations: `setting.coverage.check` and the test
/// `settings_coverage` both read it (`docs/design/reglages.md`, amendment 17, point 9); what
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
