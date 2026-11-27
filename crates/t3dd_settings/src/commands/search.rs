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

use crate::commands::catalog::{SettingsCatalog, first_sentence};
use crate::commands::declared::FileSettings;
use crate::commands::forms::{CoverageResult, CoverageRow, SearchHit, SearchResult};
use t3dd_reflect::{NumericRange, Reflected, ValueKind};

use crate::decl::{DefaultOrigin, DefaultRule, GroupName, MachineRule, SettingTexts, TakesEffect};
use crate::index::SettingKey;
use crate::registry::kind::{ScalarKind, SettingKind, Shape};
use crate::registry::{Ctx, SettingsRegistry};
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
/// published with the registry of commands: what `setting.search`, `setting.describe` and
/// `setting.coverage.check` read, never a live value.
pub struct SettingsSearch {
    index: SearchIndex,
    entries: Vec<Entry>,
    /// `setting.search_page_size` at the freeze: the hits of a search that gives no `limit`.
    page_size: u32,
    coverage: CoverageResult,
    /// Every key, in the order of the names: what `setting.list`, `setting.get {prefix}` and
    /// `setting.export` walk, never sorted again.
    by_name: Vec<SettingKey>,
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
        let mut by_name: Vec<SettingKey> = (0..index.len())
            .filter_map(crate::registry::key_at)
            .collect();
        by_name.sort_unstable_by(|a, b| index.name(*a).cmp(index.name(*b)));
        Self {
            index: SearchIndex::build(&documents, settings),
            entries,
            page_size,
            coverage: coverage(registry),
            by_name,
        }
    }

    /// Every key, in the order of the names, frozen.
    pub(crate) fn by_name(&self) -> &[SettingKey] {
        &self.by_name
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

    /// The report of the coverage of the declarations (C-9), made at the freeze: what
    /// `setting.coverage.check` gives.
    pub fn coverage(&self) -> &CoverageResult {
        &self.coverage
    }
}

/// The coverage of the declarations of `registry` (C-9), on its machine and for its host:
/// what each setting lacks, its declaration and its default (within its bounds and its
/// length); the defaults still to measure; the `machine = none` whose origin is a measure on
/// the machine of measure, to read again (DEC-105); the constants the declarations name for a
/// default or a bound, which only the join of `dev.settings_coverage.check` to the listing of
/// the code verifies (`docs/design/reglages.md`, amendment 19, points 16 and 18). The test
/// `settings_coverage` freezes a registry per profile of host and per synthetic machine, and
/// reads this result on each.
fn coverage(registry: &SettingsRegistry) -> CoverageResult {
    let index = registry.decl_index();
    let mut result = CoverageResult {
        settings: u32::try_from(index.len()).unwrap_or(u32::MAX),
        ..CoverageResult::default()
    };
    let mut released = Vec::new();
    for key in (0..index.len()).filter_map(crate::registry::key_at) {
        let name = index.name(key);
        let (Some(decl), Some((set, field))) = (index.decl(key), index.location(key)) else {
            continue;
        };
        let mut lacks = declaration_lacks(registry, key);
        lacks.extend(default_lacks(registry, key, &mut released));
        if !lacks.is_empty() {
            result.incomplete.push(CoverageRow {
                name: String::from(name),
                lacks: lacks.into_iter().map(String::from).collect(),
            });
        }
        // What the declaration says, once per declaration: the settings per key of one field
        // share it, and only the first key of the field reads it; any other setting has its
        // own. One pass over the settings, each read once: linear in their count.
        if index.key_slot(key).is_some_and(|slot| slot != 0) {
            continue;
        }
        match (decl.origin, decl.machine) {
            (DefaultOrigin::ToMeasure(text), _) => {
                result.to_measure.push(format!("{}: {text}", decl.name));
            }
            (DefaultOrigin::Measure(text), MachineRule::None) => {
                result
                    .measured_without_machine
                    .push(format!("{}: {text}", decl.name));
            }
            _ => {}
        }
        let texts = registry
            .current(set, None)
            .and_then(|value| value.texts().get(field.index()));
        if let Some(texts) = texts {
            for (kind, text) in named_constants(texts) {
                result
                    .named_constants
                    .push(format!("{} ({kind}) <- {text}", decl.name));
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

/// What a set lacks whose check names a setting it does not hold (`docs/design/reglages.md`,
/// amendment 19, point 43 (b)).
const MISNAMED_CHECK: &str = "a check that names the settings of its set by their full names";

/// What a constant of a default is called in `named_constants`, as the listing of
/// the code calls it (`Setting default (<key>):`).
const DEFAULT_KIND: &str = "default";

/// What a constant of a bound is called, likewise (`Setting bound (<key>):`).
const BOUND_KIND: &str = "bound";

/// The constants the texts of a declaration name, each with what it gives: `default`, or
/// `bound` for a bound of its range or of its length. A text names a constant when it is a
/// path whose last segment is written in capitals (`t3dd_journal::RING_RECORDS_DEFAULT`).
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
        .filter(|(_, text)| names_a_constant(text))
}

/// Whether `text` is the path of a constant: segments of a name joined by `::`, the last in
/// capitals, with a letter in it.
fn names_a_constant(text: &str) -> bool {
    let text = text.strip_prefix("::").unwrap_or(text);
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

/// What the default of `key`, on the machine and for the host of `registry`, lacks: to lie
/// within its bounds and its length. A derived default is the value of its rule, which the
/// freeze reports when it falls out of its bounds (`setting.derived_out_of_bounds`).
fn default_lacks(
    registry: &SettingsRegistry,
    key: SettingKey,
    released: &mut Vec<SettingValue>,
) -> Vec<&'static str> {
    let mut lacks = Vec::new();
    let (Some(kind), Some(leaf)) = (registry.kind(key), registry.field_desc(key)) else {
        return lacks;
    };
    let (value, _) = registry.derive(key, Ctx::Common, released);
    if let Some(range) = leaf.range {
        match within(&value, kind, range) {
            Some(true) => {}
            Some(false) => lacks.push("a default within its bounds"),
            None => lacks.push("bounds of the kind of its value"),
        }
    }
    let length = match (&value, kind.shape) {
        (SettingValue::Text(text), Shape::One | Shape::Optional) => Some(text.chars().count()),
        (SettingValue::List(items), Shape::List) => Some(items.len()),
        _ => None,
    };
    if let (Some(length), Some(bounds)) = (length, leaf.length)
        && !(bounds.min..=bounds.max).contains(&u32::try_from(length).unwrap_or(u32::MAX))
    {
        lacks.push("a default within its length");
    }
    released.clear();
    lacks
}

/// Whether `value`, of `kind`, lies within `range`, as the registry bounds it: a float of 32
/// bits or the lane of a vector against the range narrowed to what such a float holds, a
/// number of another kind than its bounds by its value, the empty value only for an optional
/// setting. `None` for a value no bounds apply to, which the coverage reports instead of
/// passing over it.
fn within(value: &SettingValue, kind: SettingKind, range: NumericRange) -> Option<bool> {
    let narrow = match kind.scalar {
        ScalarKind::Float { bits } => {
            matches!(<f32 as Reflected>::VALUE_KIND, ValueKind::Float { bits: single } if single == bits)
        }
        ScalarKind::Vector { .. } => true,
        _ => false,
    };
    let range = if narrow {
        range.narrowed_to_f32()
    } else {
        range
    };
    match value {
        SettingValue::Empty => Some(kind.shape == Shape::Optional),
        SettingValue::Signed(value) => Some(range.contains_signed(*value)),
        SettingValue::Unsigned(value) => Some(range.contains_unsigned(*value)),
        SettingValue::Float(value) => Some(range.contains_float(*value)),
        // The lanes a vector uses, each within the bounds.
        SettingValue::Vector(lanes) => {
            let ScalarKind::Vector { lanes: used } = kind.scalar else {
                return None;
            };
            Some(
                lanes
                    .iter()
                    .take(usize::from(used))
                    .all(|lane| range.contains_float(f64::from(*lane))),
            )
        }
        SettingValue::List(items) => {
            let item = SettingKind {
                shape: Shape::One,
                ..kind
            };
            items
                .iter()
                .map(|value| within(value, item, range))
                .try_fold(true, |all, one| one.map(|one| all && one))
        }
        _ => None,
    }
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

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, HostProfile};

    use super::*;
    use crate::commands::declare_sets;
    use crate::decl::BoundTexts;
    use crate::registry::SettingsBuilder;

    /// The coverage of the settings of this crate, frozen on a machine that tells nothing.
    fn own_coverage() -> CoverageResult {
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        assert!(declare_sets(&mut builder).is_ok());
        let Ok((registry, _)) = builder.freeze() else {
            panic!("the settings of the registry freeze");
        };
        coverage(&registry)
    }

    #[test]
    fn coverage_lists_what_a_review_reads() {
        let result = own_coverage();
        assert!(result.incomplete.is_empty(), "{:?}", result.incomplete);
        // The one `machine = none` from a measure: the reader of the files of the author.
        assert_eq!(result.measured_without_machine.len(), 1);
        assert!(result.measured_without_machine[0].starts_with("setting.author_files: "));
        assert!(
            result
                .to_measure
                .iter()
                .any(|line| line.starts_with("setting.queue_capacity: "))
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
        let Ok((registry, _)) = builder.freeze() else {
            panic!("the settings of the registry freeze");
        };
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
        assert_eq!(hits_of("page", &[("setting.search_page_size", 1)]), 1);
        // ... never that of the list.
        assert_eq!(hits_of("page", &[("setting.list_page_size", 1)]), all);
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
        let kinds = ["sun", "spot", "area"].map(|text| match t3dd_base::NameKey::new(text) {
            Ok(key) => key,
            Err(error) => panic!("{text} is a key: {error:?}"),
        });
        builder.declare_keys("trial_kinds", &kinds);
        assert!(
            builder
                .add_set(t3dd_base::ModuleName("keyed"), KeyedTrialSettings::DECL)
                .is_ok()
        );
        let Ok((registry, _)) = builder.freeze() else {
            panic!("the keyed settings freeze");
        };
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
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        assert!(
            builder
                .add_set(t3dd_base::ModuleName("trial"), TrialSettings::DECL)
                .is_ok()
        );
        let Ok((registry, _)) = builder.freeze() else {
            panic!("the trial settings freeze");
        };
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
    fn texts_name_a_constant_only_as_a_path_in_capitals() {
        for named in [
            "PAGE_SIZE_MAX",
            "t3dd_journal::RING_RECORDS",
            "::core::u8::MAX",
        ] {
            assert!(names_a_constant(named), "{named}");
        }
        for not in [
            "4_096",
            "true",
            "ProfileLimitPolicy::Clamp",
            "16<<20",
            "-1",
            "1.0/2.0",
        ] {
            assert!(!names_a_constant(not), "{not}");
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

    #[test]
    fn coverage_reads_every_kind() {
        // The kinds of values the check bounds: a pair it does not know is reported, never
        // passed.
        let unsigned = SettingKind {
            scalar: ScalarKind::Int {
                bits: 32,
                signed: false,
            },
            shape: Shape::One,
        };
        let range = NumericRange::Unsigned { min: 1, max: 4 };
        assert_eq!(
            within(&SettingValue::Unsigned(2), unsigned, range),
            Some(true)
        );
        assert_eq!(
            within(&SettingValue::Unsigned(9), unsigned, range),
            Some(false)
        );
        // A number of another kind than its bounds, by its value, as the registry reads it.
        assert_eq!(
            within(&SettingValue::Float(2.0), unsigned, range),
            Some(true)
        );
        assert_eq!(
            within(&SettingValue::Float(9.0), unsigned, range),
            Some(false)
        );
        assert_eq!(
            within(&SettingValue::Text(Box::from("2")), unsigned, range),
            None
        );
        // The empty value only for an optional setting.
        assert_eq!(within(&SettingValue::Empty, unsigned, range), Some(false));
        let optional = SettingKind {
            shape: Shape::Optional,
            ..unsigned
        };
        assert_eq!(within(&SettingValue::Empty, optional, range), Some(true));
        // A float of 32 bits against the bounds as such a float holds them: the value of 0.1
        // in 32 bits lies past 0.1 in 64.
        let narrow = SettingKind {
            scalar: ScalarKind::Float { bits: 32 },
            shape: Shape::One,
        };
        let tenth = NumericRange::Float { min: 0.0, max: 0.1 };
        assert_eq!(
            within(&SettingValue::Float(f64::from(0.1_f32)), narrow, tenth),
            Some(true)
        );
        let vector = SettingKind {
            scalar: ScalarKind::Vector { lanes: 3 },
            shape: Shape::One,
        };
        let unit = NumericRange::Float { min: 0.0, max: 1.0 };
        // The fourth lane is unused: out of the bounds, it is not read.
        assert_eq!(
            within(&SettingValue::Vector([0.5, 0.5, 0.5, 7.0]), vector, unit),
            Some(true)
        );
        assert_eq!(
            within(&SettingValue::Vector([0.5, 1.5, 0.5, 0.0]), vector, unit),
            Some(false)
        );
        let list = SettingKind {
            shape: Shape::List,
            ..unsigned
        };
        let items = SettingValue::List(Box::new([
            SettingValue::Unsigned(1),
            SettingValue::Unsigned(5),
        ]));
        assert_eq!(within(&items, list, range), Some(false));
    }
}
