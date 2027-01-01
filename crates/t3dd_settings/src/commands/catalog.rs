//! The catalogue of the settings, frozen once (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.14; `001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md`,
//! points 1 and 11): a copy of the index of the names and the schema of every setting present,
//! JSON Schema 2020-12, in two forms. It holds no live value: what changes after the freeze
//! (the effective values, the profiles read from the files) is read at S2.
//!
//! The schema of each setting is the one the single writer of schemas of the commands writes
//! from the descriptors of the reflection (`t3dd_command::schema_of`), with the annotations of
//! the settings (`x-t3dd-*`); a derived default admits `"auto"`. The document validates a file
//! of settings: `format`, `values`, `select`, `profiles`, `platforms`, `match`, `limits`,
//! `meta`, `merge_conflict`. The page of the manual is drawn from the same document
//! (`settings_manual`): the help cannot drift from the code.
//!
//! What one schema for every file leaves unsaid: which source a file gives (a setting of the
//! player alone is admitted in `values` of a file of the author), the empty table by which a
//! file of the author empties an optional setting in `values` (admitted in a profile), the
//! bytes of a text (`maxLength` counts characters), and the period of a rate under a
//! nanosecond.

use serde_json::{Map, Value, json};
use t3dd_collections::ContentHash;
use t3dd_command::{SCHEMA_DIALECT, SchemaStyle, VALUE_KIND_MARK, schema_of};
use t3dd_reflect::NumericRange;

use crate::commands::answer::{
    BUILD_TEXT, NAME_KEY_TEXT, NEXT_STEP_TEXT, RELOAD_OF, RESTART_TEXT, reload_effect_text,
};
use crate::commands::forms::{SchemaArgs, SchemaFormat, SchemaResult};
use crate::commands::observe::{LIMIT_MAX, LIMIT_MIN};
use crate::decl::{
    DefaultOrigin, DefaultRule, GroupName, MachineRule, OnlyIn, ReloadTarget, Selects, SettingDecl,
    Source, TakesEffect, Writer,
};
use crate::file::{AUTO, FORMAT, KeptEntries, SELECT, VALUES, write_player_file};
use crate::index::{DeclIndex, SettingKey};
use crate::own::RegistrySettings;
use crate::registry::SettingsRegistry;
use crate::registry::kind::{ScalarKind, Shape};
use crate::source::{EntryValue, SourceEntry, SourceSnapshot, ValueOrigin};
use crate::value::SettingValue;

/// The texts a schema keeps from the form it replaces: its description and its unit.
const KEPT_TEXTS: &[&str] = &["description", schema_words::UNIT];

/// The schema of the settings, in its two forms, made once.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SchemaBytes {
    /// Names, types, bounds and one line of description: what an editor or an agent loads
    /// first.
    pub index: Box<[u8]>,
    /// The same, with the full descriptions.
    pub full: Box<[u8]>,
    /// The hash of the full form: the same schema, the same fingerprint.
    pub fingerprint: ContentHash,
}

/// The catalogue frozen at the freeze of the registry.
#[derive(Clone, Debug)]
pub struct SettingsCatalog {
    index: DeclIndex,
    schema: SchemaBytes,
    /// Where the schema of each setting lies in the full schema, by key: `setting.describe`
    /// reads it there, never from a second copy.
    ranges: Vec<core::ops::Range<usize>>,
    builds: u32,
    /// The settings marked `admin`, made once here: what a prefix or `all` is compared with
    /// at the gate, without a search of every setting.
    marked: Box<[SettingKey]>,
    /// What the derived defaults of the settings marked `admin` read: a fact simulated or
    /// given back among them moves a marked setting.
    marked_reads: Box<[&'static str]>,
}

impl SettingsCatalog {
    /// The catalogue of `registry`, frozen: once, on the thread of the facade.
    pub fn freeze(registry: &SettingsRegistry) -> Self {
        let mut builds = 0;
        let (schema, ranges) = build_schema(registry, &mut builds);
        let index = registry.decl_index().clone();
        let marked: Box<[SettingKey]> = (0..index.len())
            .filter_map(crate::registry::key_at)
            .filter(|key| index.decl(*key).is_some_and(|decl| decl.admin))
            .collect();
        let mut marked_reads: Vec<&'static str> = marked
            .iter()
            .filter_map(|key| match index.decl(*key).map(|decl| decl.default) {
                Some(DefaultRule::Derived { reads, .. }) => Some(reads),
                _ => None,
            })
            .flatten()
            .copied()
            .collect();
        marked_reads.sort_unstable();
        marked_reads.dedup();
        Self {
            index,
            schema,
            ranges,
            builds,
            marked,
            marked_reads: marked_reads.into_boxed_slice(),
        }
    }

    /// The name of the setting marked `admin` that `name` names (by its name or a former name,
    /// its address `@…` aside); none for another. A lookup in the frozen index: no lock, no
    /// allocation.
    pub(crate) fn marked_name(&self, name: &str) -> Option<&str> {
        match self.index.lookup(crate::address::bare_name(name)) {
            crate::index::Lookup::Found { key, .. } => self
                .index
                .decl(key)
                .filter(|decl| decl.admin)
                .map(|_| self.index.name(key)),
            crate::index::Lookup::ModuleAbsent(_) | crate::index::Lookup::Unknown => None,
        }
    }

    /// The settings marked `admin`, in the order of the index.
    pub(crate) fn marked_keys(&self) -> &[SettingKey] {
        &self.marked
    }

    /// The names of the settings marked `admin`, in the order of the index.
    pub(crate) fn marked_names(&self) -> impl Iterator<Item = &str> + '_ {
        self.marked.iter().map(|key| self.index.name(*key))
    }

    /// Whether the derived default of a setting marked `admin` reads the fact `fact`: by its
    /// name, or by a family `a.*` it is under.
    pub(crate) fn moves_a_marked_setting(&self, fact: &str) -> bool {
        self.marked_reads.iter().any(|read| reads(read, fact))
    }

    /// Whether any derived default of a setting marked `admin` reads a fact or a setting.
    pub(crate) fn marked_read_anything(&self) -> bool {
        !self.marked_reads.is_empty()
    }

    /// The names of the settings marked `admin` whose derived default reads `fact`, or reads
    /// anything when `fact` is none: what a plan names for a person.
    pub(crate) fn marked_reading<'s>(
        &'s self,
        fact: Option<&'s str>,
    ) -> impl Iterator<Item = &'s str> + 's {
        self.marked.iter().filter_map(move |key| {
            let Some(DefaultRule::Derived { reads: read, .. }) =
                self.index.decl(*key).map(|decl| decl.default)
            else {
                return None;
            };
            let moved = match fact {
                Some(fact) => read.iter().any(|read| reads(read, fact)),
                None => !read.is_empty(),
            };
            moved.then(|| self.index.name(*key))
        })
    }

    /// The schema of `key` (JSON Schema 2020-12), as it lies in the full schema; `{}` for a
    /// key the catalogue does not know.
    pub(crate) fn schema_of(&self, key: SettingKey) -> &str {
        self.ranges
            .get(key.index())
            .filter(|range| !range.is_empty())
            .and_then(|range| self.schema.full.get(range.clone()))
            .and_then(|bytes| core::str::from_utf8(bytes).ok())
            .unwrap_or("{}")
    }

    /// The names of the settings present, as the registry froze them.
    pub fn index(&self) -> &DeclIndex {
        &self.index
    }

    /// The schema.
    pub fn schema(&self) -> &SchemaBytes {
        &self.schema
    }

    /// How many times this catalogue built its schema: once, at its freeze.
    pub fn schema_builds(&self) -> u32 {
        self.builds
    }
}

/// What `setting.get_schema` answers on `catalog`: the fingerprint as text, and the bytes of the
/// form `args.format` asks, none with `fingerprint_only`; the one writing of this answer, which a
/// tool calls on the catalogue of its own registry (`001-socle-du-moteur-et-reglages/232-reglages-decision-054-la-reponse-du-schema-et-les-listes-de-codes-d.md`).
pub fn schema_answer(catalog: &SettingsCatalog, args: &SchemaArgs) -> SchemaResult {
    let schema = catalog.schema();
    let bytes = match args.format {
        SchemaFormat::Index => &schema.index,
        SchemaFormat::Full => &schema.full,
    };
    SchemaResult {
        fingerprint: schema.fingerprint.to_string(),
        schema: if args.fingerprint_only {
            String::new()
        } else {
            String::from_utf8_lossy(bytes).into_owned()
        },
    }
}

/// Whether the read `read` of a derived default (a name, or a family `a.*`) reads `fact`.
fn reads(read: &str, fact: &str) -> bool {
    match read.strip_suffix('*') {
        Some(family) => fact.starts_with(family),
        None => read == fact,
    }
}

/// The schema of `registry` in its two forms, counted in `builds`: the one place it is made;
/// and where the schema of each setting lies in the full form, by key.
fn build_schema(
    registry: &SettingsRegistry,
    builds: &mut u32,
) -> (SchemaBytes, Vec<core::ops::Range<usize>>) {
    *builds += 1;
    let defaults = default_values(registry);
    let document = schema_document(registry, &defaults, true);
    let full = to_bytes(&document);
    let ranges = def_ranges(registry, &document, &full);
    let index = to_bytes(&schema_document(registry, &defaults, false));
    (
        SchemaBytes {
            fingerprint: ContentHash::of(&full),
            index,
            full,
        },
        ranges,
    )
}

/// The key of the definitions in the bytes of the schema, as `serde_json` writes it.
const DEFS_KEY: &[u8] = b"\"$defs\":";

/// Where the schema of each setting (`$defs`, by its name) lies in `full`, the bytes of
/// `document`, by key: each found after its name, in the order the document wrote them; an
/// empty range for a setting the document does not define.
fn def_ranges(
    registry: &SettingsRegistry,
    document: &Value,
    full: &[u8],
) -> Vec<core::ops::Range<usize>> {
    let index = registry.decl_index();
    let mut ranges = vec![0..0; index.len()];
    let Some(defs) = document.get("$defs").and_then(Value::as_object) else {
        return ranges;
    };
    // The definitions are written last, under `$defs`: each name is looked for from there,
    // never at its mention in `properties`.
    let Some(mut from) = full
        .windows(DEFS_KEY.len())
        .position(|window| window == DEFS_KEY)
        .map(|at| at + DEFS_KEY.len())
    else {
        return ranges;
    };
    for (name, def) in defs {
        let (Ok(head), Ok(bytes)) = (serde_json::to_vec(name), serde_json::to_vec(def)) else {
            continue;
        };
        let crate::index::Lookup::Found { key, .. } = index.lookup(name) else {
            continue;
        };
        // `"name":` then the definition, written as the whole document writes it.
        let Some(at) = full.get(from..).and_then(|rest| {
            rest.windows(head.len() + 1)
                .position(|window| window[..head.len()] == head[..] && window[head.len()] == b':')
        }) else {
            continue;
        };
        let start = from + at + head.len() + 1;
        let end = start + bytes.len();
        if full.get(start..end) == Some(&bytes[..]) {
            ranges[key.index()] = start..end;
            from = end;
        }
    }
    ranges
}

/// The bytes of a document: compact, its keys in the order they were written.
fn to_bytes(document: &Value) -> Box<[u8]> {
    serde_json::to_vec(document)
        .unwrap_or_default()
        .into_boxed_slice()
}

/// The defaults of the settings whose default is not a rule, as a file of the player writes
/// them, by name: one file written with every such default, read back.
fn default_values(registry: &SettingsRegistry) -> Map<String, Value> {
    let index = registry.decl_index();
    let keys: Vec<SettingKey> = (0..registry.len())
        .filter_map(crate::registry::key_at)
        .filter(|key| {
            registry
                .info(*key)
                .is_some_and(|info| !info.decl.default.is_derived())
        })
        .collect();
    let entry = |key: SettingKey| {
        // The default of the declaration, where the build gave another value too.
        let value =
            registry
                .info(key)
                .map_or(SettingValue::Empty, |info| match info.decl.default {
                    DefaultRule::Built { declared } => declared(),
                    _ => info.declared.clone(),
                });
        (
            key,
            SourceEntry {
                value: EntryValue::Value(value),
                origin: ValueOrigin::Code,
            },
        )
    };
    let written = |keys: &[SettingKey]| {
        let snapshot = SourceSnapshot {
            values: keys.iter().map(|key| entry(*key)).collect(),
            ..SourceSnapshot::default()
        };
        let mut text = String::new();
        write_player_file(index, &snapshot, &KeptEntries::default(), "", &mut text).ok()?;
        serde_json::from_str::<Value>(&text).ok()
    };
    let mut values = Map::new();
    let mut take = |document: Value| {
        for section in [VALUES, SELECT] {
            if let Some(Value::Object(entries)) = document.get(section) {
                for (name, value) in entries {
                    values.insert(name.clone(), value.clone());
                }
            }
        }
    };
    match written(&keys) {
        Some(document) => take(document),
        // A default a file of the player cannot write (a float that is not finite): each
        // default alone, the one refused left without its annotation.
        None => {
            for key in &keys {
                if let Some(document) = written(core::slice::from_ref(key)) {
                    take(document);
                }
            }
        }
    }
    values
}

/// The schema of every setting, of the files that hold them, and the tree of the domains;
/// `full` with the full descriptions, else their first sentence.
fn schema_document(
    registry: &SettingsRegistry,
    defaults: &Map<String, Value>,
    full: bool,
) -> Value {
    let index = registry.decl_index();
    let caps = Caps::declared(registry);
    // The schema of each set, written once by the writer of the commands.
    let set_schemas: Vec<Value> = registry
        .sets
        .iter()
        .map(|state| schema_of(state.reference.type_desc(), SchemaStyle { texts: full }))
        .collect();
    let mut defs = Map::new();
    let mut values = Map::new();
    let mut select = Map::new();
    let mut limits = Map::new();
    let mut domains = Map::new();
    let mut selectors = Vec::new();
    for key in (0..registry.len()).filter_map(crate::registry::key_at) {
        let Some(info) = registry.info(key) else {
            continue;
        };
        let name = index.name(key);
        let decl = info.decl;
        let mut schema = set_schemas
            .get(info.set)
            .and_then(|set| field_schema(set, registry, info.set, decl.path))
            .unwrap_or_else(|| json!({}));
        if info.key_slot.is_some() {
            // One key holds one item; the texts are those of the setting.
            let mut item = schema.get("items").cloned().unwrap_or_else(|| json!({}));
            keep_texts(&schema, &mut item);
            schema = item;
        }
        refine(&mut schema, info.kind.scalar);
        caps.bound(&mut schema, info.kind.shape == Shape::List);
        // A derived default admits `"auto"`; the description and the annotations go on the
        // whole.
        if decl.default.is_derived() {
            let description = schema
                .as_object_mut()
                .and_then(|map| map.remove("description"));
            schema = json!({"anyOf": [schema, {"const": AUTO}]});
            if let (Some(description), Value::Object(map)) = (description, &mut schema) {
                map.insert("description".to_owned(), description);
            }
        }
        if let Value::Object(map) = &mut schema {
            if !full && let Some(line) = info.leaf.texts.doc().map(first_sentence) {
                map.insert("description".to_owned(), Value::from(line));
            }
            annotate(map, registry, key, decl, defaults.get(name));
        }
        defs.insert(name.to_owned(), schema);
        let entry = entry_of(decl, name);
        let numeric = info.kind.shape == Shape::One
            && matches!(
                info.kind.scalar,
                ScalarKind::Int { .. } | ScalarKind::Float { .. }
            );
        if numeric {
            // A limit is a value, never the rule: the schema without its `"auto"`.
            let rule = if decl.default.is_derived() {
                "/anyOf/0"
            } else {
                ""
            };
            let plain = json!({"$ref": format!("#/$defs/{}{rule}", pointer_escaped(name))});
            limits.insert(
                name.to_owned(),
                json!({
                    "type": "object",
                    "properties": {"min": plain.clone(), "max": plain},
                    "additionalProperties": false
                }),
            );
        }
        match decl.selects {
            Some(selects) => {
                select.insert(name.to_owned(), entry);
                selectors.push((key, selects));
            }
            None => {
                values.insert(name.to_owned(), entry);
            }
        }
        let domain = registry
            .sets
            .get(info.set)
            .map_or("", |state| state.decl.domain);
        let entry = domains
            .entry(domain.to_owned())
            .or_insert_with(|| json!({"groups": [], "settings": []}));
        if let Some(Value::Array(settings)) = entry.get_mut("settings") {
            settings.push(Value::from(name));
        }
        if let (GroupName::Named(group), Some(Value::Array(groups))) =
            (info.group, entry.get_mut("groups"))
            && !groups.iter().any(|held| held == group)
        {
            groups.push(Value::from(group));
        }
    }
    let (profiles, selector_list) = profile_schemas(registry, &selectors, &mut defs);
    json!({
        "$schema": SCHEMA_DIALECT,
        "title": "Settings",
        "description": "A file of settings: the files of the author in TOML, the file of the player in JSON.",
        "type": "object",
        "properties": {
            "format": {"const": FORMAT},
            VALUES: {"type": "object", "properties": values, "additionalProperties": false},
            SELECT: {"type": "object", "properties": select, "additionalProperties": false},
            "profiles": {"type": "object", "properties": profiles, "additionalProperties": false},
            "platforms": {
                "type": "object",
                "properties": {"order": {"type": "array", "items": {"type": "string", "pattern": name_key_pattern()}}},
                "additionalProperties": false
            },
            "match": {"type": "object"},
            "limits": {"type": "object", "properties": limits, "additionalProperties": false},
            "meta": {"type": "object"},
            "merge_conflict": {"type": "array", "items": {"type": "object"}}
        },
        "required": ["format"],
        "additionalProperties": false,
        schema_words::FORMAT: FORMAT,
        schema_words::DOMAINS: domains,
        schema_words::SELECTORS: selector_list,
        "$defs": defs
    })
}

/// How a setting is written in a section of a file: a reference to its schema; a setting of
/// the build is read, never written in a file.
fn entry_of(decl: &SettingDecl, name: &str) -> Value {
    match decl.takes_effect {
        TakesEffect::Build { .. } => json!({
            "not": {},
            "description": "Fixed by the build: changed through the configuration of the build, never in a file."
        }),
        _ => json!({"$ref": format!("#/$defs/{}", pointer_escaped(name))}),
    }
}

/// Copies into `into` the description and the unit of `from`, when `from` has them.
fn keep_texts(from: &Value, into: &mut Value) {
    if let Value::Object(into) = into {
        for &key in KEPT_TEXTS {
            if let Some(text) = from.get(key) {
                into.insert(key.to_owned(), text.clone());
            }
        }
    }
}

/// The bounds a cap of the registry can take, as its setting declares them.
#[derive(Clone, Copy)]
struct Cap {
    setting: &'static str,
    least: u64,
    most: u64,
}

impl Cap {
    /// The cap the setting `named` gives, read from its declaration.
    fn declared(registry: &SettingsRegistry, named: Option<&'static SettingDecl>) -> Option<Self> {
        let decl = named?;
        let crate::index::Lookup::Found { key, .. } = registry.decl_index().lookup(decl.name)
        else {
            return None;
        };
        match registry.info(key)?.leaf.range {
            Some(NumericRange::Unsigned { min, max }) => Some(Self {
                setting: decl.name,
                least: min,
                most: max,
            }),
            _ => None,
        }
    }
}

/// The caps every text and list of the registry obeys (`setting.max_text_bytes`,
/// `setting.max_list_items`): the most each can be raised to, never its value in force, which
/// changes after the freeze. The registry refuses what is past the value in force.
struct Caps {
    text: Option<Cap>,
    items: Option<Cap>,
}

impl Caps {
    fn declared(registry: &SettingsRegistry) -> Self {
        Self {
            text: Cap::declared(registry, RegistrySettings::MAX_TEXT_BYTES.decl()),
            items: Cap::declared(registry, RegistrySettings::MAX_LIST_ITEMS.decl()),
        }
    }

    /// Writes the most each cap admits on every text of `schema`, and on its array when it is
    /// the schema of a list (`list`), where no tighter bound is declared; and names the setting
    /// of the cap wherever the cap may be under the bound (`schema_words::CAPPED_BY`). Only a
    /// list is capped, as the registry caps it: a vector is an array of the schema too, its
    /// length fixed by its type. What stays unsaid: the cap of a text counts bytes, `maxLength`
    /// counts characters, so a text of characters of several bytes may pass the schema and be
    /// refused.
    fn bound(&self, schema: &mut Value, list: bool) {
        match schema {
            Value::Object(map) => {
                let bound = match map.get("type").and_then(Value::as_str) {
                    Some("string") => self.text.map(|cap| ("maxLength", cap)),
                    Some("array") if list => self.items.map(|cap| ("maxItems", cap)),
                    _ => None,
                };
                if let Some((key, cap)) = bound {
                    let most = map
                        .get(key)
                        .and_then(Value::as_u64)
                        .map_or(cap.most, |declared| declared.min(cap.most));
                    map.insert(key.to_owned(), Value::from(most));
                    // The names of a choice are fixed: no length to bound.
                    if most > cap.least && !map.contains_key("enum") {
                        map.insert(schema_words::CAPPED_BY.to_owned(), Value::from(cap.setting));
                    }
                }
                // The list itself is capped, never what it holds; a choice of forms (`anyOf`)
                // keeps the list at its level.
                for (key, value) in map.iter_mut() {
                    let level = list && matches!(key.as_str(), "anyOf" | "oneOf");
                    self.bound(value, level);
                }
            }
            Value::Array(values) => {
                for value in values {
                    self.bound(value, list);
                }
            }
            _ => {}
        }
    }
}

/// A 32-bit unsigned term of a rate, above zero, in canonical decimal (no leading zero).
const RATE_TERM: &str = "(?:[1-9][0-9]{0,8}|[1-3][0-9]{9}|4[01][0-9]{8}|42[0-8][0-9]{7}|429[0-3][0-9]{6}|4294[0-8][0-9]{5}|42949[0-5][0-9]{4}|429496[0-6][0-9]{3}|4294967[01][0-9]{2}|42949672[0-8][0-9]|429496729[0-5])";

/// The pattern of a key of the engine (`NameKey`): a lowercase letter, then lowercase letters,
/// digits and `_`, as many as a key holds.
fn name_key_pattern() -> String {
    format!(
        "^[a-z][a-z0-9_]{{0,{}}}$",
        t3dd_base::NAME_KEY_MAX_BYTES - 1
    )
}

/// The form a file gives the values whose schema the writer of the commands keeps loose: a
/// rate is a whole number or the text of a fraction of two terms above zero; the name of a
/// color space and a name key are keys of the engine. What stays unsaid: a fraction whose
/// period is under a nanosecond (more than 10⁹ images per second), which the validation
/// refuses.
fn refine(schema: &mut Value, scalar: ScalarKind) {
    /// The kind of a rate, as the writer of the commands marks it.
    const RATE_KIND: &str = t3dd_reflect::ValueKind::Rate.label();
    let Value::Object(map) = schema else {
        if let Value::Array(items) = schema {
            for item in items {
                refine(item, scalar);
            }
        }
        return;
    };
    if scalar == ScalarKind::Rate
        && map.get(VALUE_KIND_MARK).and_then(Value::as_str) == Some(RATE_KIND)
    {
        let mut rate = json!({
            "anyOf": [
                {"type": "integer", "minimum": 1, "maximum": t3dd_base::Rate::WHOLE_MAX},
                {"type": "string", "pattern": format!("^{RATE_TERM}(?:/{RATE_TERM})?$")}
            ],
            VALUE_KIND_MARK: RATE_KIND
        });
        keep_texts(schema, &mut rate);
        *schema = rate;
        return;
    }
    if scalar == ScalarKind::ColorSpace
        && let Some(named) = map
            .get_mut("properties")
            .and_then(|properties| properties.get_mut("named"))
            .and_then(Value::as_object_mut)
    {
        named.insert("pattern".to_owned(), Value::from(name_key_pattern()));
    }
    if scalar == ScalarKind::NameKey && map.get("type").and_then(Value::as_str) == Some("string") {
        map.insert("pattern".to_owned(), Value::from(name_key_pattern()));
    }
    for value in map.values_mut() {
        refine(value, scalar);
    }
}

/// The schema of the field at `path` of the set `set`, from the schema of the set.
fn field_schema(
    set_schema: &Value,
    registry: &SettingsRegistry,
    set: usize,
    path: &[u32],
) -> Option<Value> {
    let mut desc = registry.sets.get(set)?.reference.type_desc();
    let mut schema = set_schema;
    for &rank in path {
        let field = desc.fields.get(usize::try_from(rank).ok()?)?;
        schema = schema.get("properties")?.get(field.name)?;
        desc = field.type_desc();
    }
    let mut schema = schema.clone();
    if let Value::Object(map) = &mut schema {
        map.remove("$schema");
    }
    Some(schema)
}

/// The annotations of the settings on the schema of `key`.
fn annotate(
    map: &mut Map<String, Value>,
    registry: &SettingsRegistry,
    key: SettingKey,
    decl: &'static SettingDecl,
    default: Option<&Value>,
) {
    let index = registry.decl_index();
    let default = match decl.default {
        DefaultRule::Derived { .. } => Value::from(AUTO),
        DefaultRule::Fixed | DefaultRule::ByHost | DefaultRule::Built { .. } => {
            default.cloned().unwrap_or(Value::Null)
        }
    };
    map.insert(schema_words::DEFAULT.to_owned(), default);
    if let DefaultRule::Derived { reads, .. } = decl.default {
        map.insert(schema_words::DEFAULT_READS.to_owned(), json!(reads));
    }
    // Why the default is what it is, for a person, and the kind of its origin, for a tool:
    // never a path of a document of work, which the project of the author has not. A key
    // whose module gives its default says the constant that gives it, whose documentation
    // says why: the reason of the declaration is not that of this value.
    let (origin, kind) = match index.key_default(key) {
        Some(given) => (String::from(given.text), key_default_kind(given.text)),
        None => (origin_phrase(decl.origin), origin_kind(decl.origin)),
    };
    map.insert(schema_words::DEFAULT_ORIGIN.to_owned(), Value::from(origin));
    map.insert(
        schema_words::DEFAULT_ORIGIN_KIND.to_owned(),
        Value::from(kind),
    );
    map.insert(
        schema_words::MACHINE.to_owned(),
        Value::from(match decl.machine {
            MachineRule::None => "none",
            MachineRule::Unstated => "derived",
        }),
    );
    let sources: Vec<&str> = decl.sources.members().map(Source::as_str).collect();
    map.insert(schema_words::SOURCES.to_owned(), json!(sources));
    map.insert(
        schema_words::WRITER.to_owned(),
        Value::from(match decl.writer {
            Writer::Author => "author",
            Writer::Player => "player",
        }),
    );
    map.insert(
        schema_words::SCOPE.to_owned(),
        Value::from(decl.scope.as_str()),
    );
    map.insert(
        schema_words::TAKES_EFFECT.to_owned(),
        takes_effect(decl.takes_effect),
    );
    let group = registry
        .info(key)
        .map_or(GroupName::None, |info| info.group);
    map.insert(
        schema_words::GROUP.to_owned(),
        Value::from(match group {
            GroupName::None => "none",
            GroupName::Named(group) => group,
        }),
    );
    if let Some(module) = index.module(key) {
        map.insert(schema_words::MODULE.to_owned(), Value::from(module.0));
    }
    if decl.simulation {
        map.insert(schema_words::SIMULATION.to_owned(), Value::from(true));
    }
    if decl.admin {
        map.insert(schema_words::ADMIN.to_owned(), Value::from(true));
    }
    if !decl.rebuilds.is_empty() {
        map.insert(schema_words::REBUILDS.to_owned(), json!(decl.rebuilds));
    }
    if let Some(limit) = registry.decl_index().fact_limit(key) {
        let sides: Map<String, Value> = [(LIMIT_MIN, limit.min), (LIMIT_MAX, limit.max)]
            .into_iter()
            .filter_map(|(side, fact)| Some((side.to_owned(), Value::from(fact?))))
            .collect();
        map.insert(schema_words::FACT_LIMIT.to_owned(), Value::Object(sides));
    }
    if let Some(since) = decl.since {
        map.insert(schema_words::SINCE.to_owned(), Value::from(since));
    }
    if !decl.renamed_from.is_empty() {
        map.insert(
            schema_words::RENAMED_FROM.to_owned(),
            json!(decl.renamed_from),
        );
    }
    if let Some(deprecated) = decl.deprecated {
        map.insert(
            schema_words::DEPRECATED.to_owned(),
            json!({"replaced_by": deprecated.replaced_by, "removed_in": deprecated.removed_in}),
        );
    }
    match decl.only_in {
        OnlyIn::All => {}
        OnlyIn::Development => {
            map.insert(schema_words::ONLY_IN.to_owned(), Value::from("development"));
        }
        OnlyIn::Test => {
            map.insert(schema_words::ONLY_IN.to_owned(), Value::from("test"));
        }
    }
    if let Some(selects) = decl.selects {
        map.insert(
            schema_words::SELECTS.to_owned(),
            match selects {
                Selects::Group(group) => json!({"group": group}),
                Selects::Free(name) => json!({"free": name}),
            },
        );
    }
}

/// The kind of the origin of the default a module gives a key: a constant of that module.
const KEY_DEFAULT_ORIGIN_KIND: &str = "constant";

/// The kind of the origin of a default a module gives a key from its manifest.
const MANIFEST_ORIGIN_KIND: &str = "manifest";

/// Fixed (format): how the text of a default given by the manifest of a module begins
/// (`manifest: initial-state`): no constant gives it. The one place of that beginning: a
/// module that gives a key a default from its manifest builds its text on it.
pub const MANIFEST_ORIGIN_PREFIX: &str = "manifest:";

/// Whether the default of a key whose text is `text` is given by the manifest of its module,
/// and so by no constant.
pub(crate) fn given_by_manifest(text: &str) -> bool {
    text.starts_with(MANIFEST_ORIGIN_PREFIX)
}

/// The kind of the origin of the default of a key whose text is `text`: the manifest of its
/// module, or one of its constants.
fn key_default_kind(text: &str) -> &'static str {
    if given_by_manifest(text) {
        MANIFEST_ORIGIN_KIND
    } else {
        KEY_DEFAULT_ORIGIN_KIND
    }
}

/// The kind of the origin of a default, as a declaration writes it.
fn origin_kind(origin: DefaultOrigin) -> &'static str {
    match origin {
        DefaultOrigin::Measure(_) => "measure",
        DefaultOrigin::Trillion3d(_) => "trillion3d",
        DefaultOrigin::Standard(_) => "standard",
        DefaultOrigin::Fact(_) => "fact",
        DefaultOrigin::Reasoning(_) => "reasoning",
        DefaultOrigin::ToMeasure(_) => "to_measure",
    }
}

/// Fixed (format): the words of the schema of the settings, written here and read back by the
/// manual, the answers and the tools that read the schema: the keys `x-t3dd-*` of a setting and
/// of the document, and the words of the moment a value takes effect
/// (`"next_boundary"`, `{"reload": …, "reason": …}`, `{"build": …}`).
pub(crate) mod schema_words {
    /// The key of the unit of a value (kept from the form the schema of the commands writes).
    pub const UNIT: &str = "x-t3dd-unit";

    /// The key of the setting that caps a text or a list: the bound written beside it is the
    /// most this setting can be raised to; the registry refuses what is past its value in force.
    pub const CAPPED_BY: &str = "x-t3dd-capped-by";

    /// The key of the format of the document.
    pub const FORMAT: &str = "x-t3dd-format";

    /// The key of the settings of each domain.
    pub const DOMAINS: &str = "x-t3dd-domains";

    /// The key of the list of the selectors of profiles.
    pub const SELECTORS: &str = "x-t3dd-selectors";

    /// The key of the default of a setting.
    pub const DEFAULT: &str = "x-t3dd-default";

    /// The key of what a derived default reads.
    pub const DEFAULT_READS: &str = "x-t3dd-default-reads";

    /// The key of why this default.
    pub const DEFAULT_ORIGIN: &str = "x-t3dd-default-origin";

    /// The key of the kind of the origin of the default.
    pub const DEFAULT_ORIGIN_KIND: &str = "x-t3dd-default-origin-kind";

    /// The key of the rule of the machine side of a setting.
    pub const MACHINE: &str = "x-t3dd-machine";

    /// The key of the sources a setting takes a value from.
    pub const SOURCES: &str = "x-t3dd-sources";

    /// The key of who writes a setting.
    pub const WRITER: &str = "x-t3dd-writer";

    /// The key of the scope of a setting.
    pub const SCOPE: &str = "x-t3dd-scope";

    /// The key of the moment a new value takes effect.
    pub const TAKES_EFFECT: &str = "x-t3dd-takes-effect";

    /// The key of the group of a setting.
    pub const GROUP: &str = "x-t3dd-group";

    /// The key of the module of a setting.
    pub const MODULE: &str = "x-t3dd-module";

    /// The key of a setting of the simulation.
    pub const SIMULATION: &str = "x-t3dd-simulation";

    /// The key of a setting marked `admin`.
    pub const ADMIN: &str = "x-t3dd-admin";

    /// The key of what a new value redoes.
    pub const REBUILDS: &str = "x-t3dd-rebuilds";

    /// The key of the facts of the machine that limit a setting, by side: the bounds beside it
    /// are the declared ones, and a value within them may be past what one machine allows.
    pub const FACT_LIMIT: &str = "x-t3dd-fact-limit";

    /// The key of the version a setting came in.
    pub const SINCE: &str = "x-t3dd-since";

    /// The key of the former names of a setting.
    pub const RENAMED_FROM: &str = "x-t3dd-renamed-from";

    /// The key of a setting on its way out.
    pub const DEPRECATED: &str = "x-t3dd-deprecated";

    /// The key of the only build a setting is in.
    pub const ONLY_IN: &str = "x-t3dd-only-in";

    /// The key of what a selector of profiles selects.
    pub const SELECTS: &str = "x-t3dd-selects";

    /// The word of a value that takes effect at the next step.
    pub const NEXT_BOUNDARY: &str = "next_boundary";
    /// The key that names what reloads for a value to take effect.
    pub const RELOAD: &str = "reload";
    /// The key that says why a value takes effect at a reload.
    pub const REASON: &str = "reason";
    /// The key that says why a value is fixed by the build.
    pub const BUILD: &str = "build";
    /// What reloads: the scene.
    pub const RELOAD_SCENE: &str = "scene";
    /// What reloads: the module.
    pub const RELOAD_MODULE: &str = "module";
    /// What reloads: the host.
    pub const RELOAD_HOST: &str = "host";
    /// What opens the name of a resource that reloads: `resource(<name>)`.
    pub const RESOURCE_OPEN: &str = "resource(";
    /// What closes the name of a resource that reloads.
    pub const RESOURCE_CLOSE: char = ')';
}

/// The word of the schema that names what reloads: `scene`, `module`, `host`, or the bare name
/// of a resource (which the schema writes `resource(<name>)`, and the answers `resource <name>`).
pub(crate) const fn reload_word(target: ReloadTarget) -> &'static str {
    match target {
        ReloadTarget::Resource(name) => name,
        ReloadTarget::Scene => schema_words::RELOAD_SCENE,
        ReloadTarget::Module => schema_words::RELOAD_MODULE,
        ReloadTarget::Host => schema_words::RELOAD_HOST,
    }
}

/// The moment a value takes effect, as the schema says it.
fn takes_effect(effect: TakesEffect) -> Value {
    match effect {
        TakesEffect::NextBoundary => Value::from(schema_words::NEXT_BOUNDARY),
        TakesEffect::Reload { target, reason } => {
            let target = match target {
                ReloadTarget::Resource(name) => {
                    format!(
                        "{}{name}{}",
                        schema_words::RESOURCE_OPEN,
                        schema_words::RESOURCE_CLOSE
                    )
                }
                other => String::from(reload_word(other)),
            };
            json!({schema_words::RELOAD: target, schema_words::REASON: reason})
        }
        TakesEffect::Build { reason } => json!({schema_words::BUILD: reason}),
    }
}

/// The tables of profiles each selector reads, and the list of the selectors: a profile of a
/// group sets settings of its group, a free profile any setting.
fn profile_schemas(
    registry: &SettingsRegistry,
    selectors: &[(SettingKey, Selects)],
    defs: &mut Map<String, Value>,
) -> (Map<String, Value>, Vec<Value>) {
    let index = registry.decl_index();
    let mut tables = Map::new();
    let mut list = Vec::new();
    for &(selector, selects) in selectors {
        let selector_name = index.name(selector);
        let mut members = Map::new();
        // The names of profiles are keys of the engine: their grammar and their length.
        let profile_name = json!({"type": "string", "pattern": name_key_pattern()});
        members.insert("extends".to_owned(), profile_name.clone());
        members.insert(
            "after".to_owned(),
            json!({"type": "array", "items": profile_name}),
        );
        for key in (0..registry.len()).filter_map(crate::registry::key_at) {
            let Some(info) = registry.info(key) else {
                continue;
            };
            // A profile lies in a file of the project: a setting it sets takes a value from
            // the project. A setting marked `admin` takes no value from a profile.
            let member = info.decl.selects.is_none()
                && !info.decl.admin
                && info.decl.sources.contains(Source::Project)
                && match selects {
                    Selects::Group(group) => info.group == GroupName::Named(group),
                    Selects::Free(_) => true,
                };
            if member {
                let name = index.name(key);
                let mut entry = entry_of(info.decl, name);
                // A file of the author writes the empty value of an optional setting as an
                // empty table, TOML having no null.
                if info.kind.shape == Shape::Optional && entry.get("$ref").is_some() {
                    entry = json!({"anyOf": [entry, {"type": "object", "maxProperties": 0}]});
                }
                members.insert(name.to_owned(), entry);
            }
        }
        let profile_def = format!("profile:{selector_name}");
        defs.insert(
            profile_def.clone(),
            json!({"type": "object", "properties": members, "additionalProperties": false}),
        );
        let table = json!({
            "type": "object",
            "additionalProperties": {"$ref": format!("#/$defs/{}", pointer_escaped(&profile_def))}
        });
        let short = match selects {
            Selects::Group(name) | Selects::Free(name) => name,
        };
        tables.insert(selector_name.to_owned(), table.clone());
        tables.insert(short.to_owned(), table);
        list.push(match selects {
            Selects::Group(group) => json!({"name": selector_name, "group": group}),
            Selects::Free(name) => json!({"name": selector_name, "free": name}),
        });
    }
    (tables, list)
}

/// `name` as a token of a JSON Pointer (RFC 6901): `~` and `/` escaped.
fn pointer_escaped(name: &str) -> String {
    name.replace('~', "~0").replace('/', "~1")
}

/// Fixed (text): the abbreviations of English that a word always follows, so that their full
/// stop never ends a sentence; one of single letters (`e.g.`, `i.e.`) is told by its form.
const ABBREVIATIONS: &[&str] = &["vs", "cf", "approx", "resp"];
/// Fixed (text): the abbreviation that may end a sentence: a capital after it begins the next.
const AND_OTHERS: &str = "etc";

/// The first sentence of a documentation: up to its first full stop followed by the end, or
/// by a space and anything (a capital, a digit, code, a lowercase word) that does not follow an
/// abbreviation (`e.g.`; `etc.` before anything but a capital); or the whole text without one,
/// its spaces folded.
pub(crate) fn first_sentence(doc: &str) -> String {
    let doc = doc.trim();
    let mut end = doc.len();
    for (at, _) in doc.match_indices('.') {
        let rest = &doc[at + 1..];
        let spaced = rest.starts_with(char::is_whitespace);
        // The word the stop ends, from the last space before it.
        let word = doc[..at]
            .rsplit(char::is_whitespace)
            .next()
            .unwrap_or_default()
            .trim_start_matches(|c: char| !c.is_alphanumeric());
        // Letters each with its stop, `e.g`: a version (`1.5`) or a file name is a word.
        let lettered = word.contains('.')
            && word.split('.').all(|part| {
                let mut letters = part.chars();
                letters.next().is_some_and(char::is_alphabetic) && letters.next().is_none()
            });
        let abbreviation = lettered
            || ABBREVIATIONS
                .iter()
                .any(|known| word.eq_ignore_ascii_case(known))
            || (word.eq_ignore_ascii_case(AND_OTHERS)
                && !rest.trim_start().starts_with(char::is_uppercase));
        if rest.is_empty() || (spaced && !abbreviation) {
            end = at + 1;
            break;
        }
    }
    doc[..end].split_whitespace().collect::<Vec<_>>().join(" ")
}

// ----- the page of the manual --------------------------------------------------------------

/// Fixed (text): what the manual says under a setting marked `admin`, drawn from the mark,
/// never copied by hand into a description.
const ADMIN_SENTENCE: &str = " Writing it needs the scope admin; without it, a person confirms \
                              each change at the moment it is asked.";

/// The reference of the settings in the manual (`docs/help/en/settings/settings.md`), in Markdown, drawn
/// from the full schema of `catalog`: one section per domain, one row per setting.
pub fn settings_manual(catalog: &SettingsCatalog) -> String {
    let Ok(document) = serde_json::from_slice::<Value>(&catalog.schema().full) else {
        return String::new();
    };
    let empty = Map::new();
    let defs = document
        .get("$defs")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let domains = document
        .get(schema_words::DOMAINS)
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let mut names: Vec<&String> = domains.keys().collect();
    names.sort();
    let mut out = String::new();
    for domain in names {
        out.push_str(&format!("### `{domain}`\n\n"));
        out.push_str(
            "| Setting | Type | Default | Unit | Scope | Sources | Writer | Takes effect |\n",
        );
        out.push_str("|---|---|---|---|---|---|---|---|\n");
        let mut settings: Vec<&str> = domains
            .get(domain)
            .and_then(|entry| entry.get("settings"))
            .and_then(Value::as_array)
            .map(|settings| settings.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        settings.sort_unstable();
        let mut notes = String::new();
        for name in settings {
            let Some(schema) = defs.get(name) else {
                continue;
            };
            let plain = plain_schema(schema);
            let field = |key: &str| schema.get(key).or_else(|| plain.get(key));
            let text = |key: &str| field(key).and_then(Value::as_str).unwrap_or("—");
            let effect = field(schema_words::TAKES_EFFECT);
            // A setting of the build is in no file: it has no source a person writes.
            let built = effect
                .and_then(|effect| effect.get(schema_words::BUILD))
                .is_some();
            out.push_str(&format!(
                "| `{name}` | {} | {} | {} | {} | {} | {} | {} |\n",
                type_text(plain),
                match field(schema_words::DEFAULT).and_then(Value::as_str) {
                    Some(AUTO) => format!(
                        "rule on {}",
                        list_text(field(schema_words::DEFAULT_READS), "`")
                    ),
                    _ => code(field(schema_words::DEFAULT)),
                },
                unit_text(text(schema_words::UNIT)),
                text(schema_words::SCOPE),
                if built {
                    String::from("build only")
                } else {
                    list_text(field(schema_words::SOURCES), "")
                },
                text(schema_words::WRITER),
                effect_text(effect),
            ));
            let description = field("description")
                .and_then(Value::as_str)
                .unwrap_or("No description.");
            let marked = field(schema_words::ADMIN).and_then(Value::as_bool) == Some(true);
            notes.push_str(&format!(
                "- `{name}`: {}{} Why this default: {}{}\n",
                description.split_whitespace().collect::<Vec<_>>().join(" "),
                fact_limit_sentence(field(schema_words::FACT_LIMIT)),
                text(schema_words::DEFAULT_ORIGIN),
                if marked { ADMIN_SENTENCE } else { "" }
            ));
        }
        out.push('\n');
        out.push_str(&notes);
        out.push('\n');
    }
    out
}

/// What the manual says of the facts that limit a setting; nothing for one without.
fn fact_limit_sentence(limit: Option<&Value>) -> String {
    let fact = |side: &str| limit.and_then(|limit| limit.get(side)?.as_str());
    let mut text = String::new();
    for (side, words) in [(LIMIT_MIN, "At least"), (LIMIT_MAX, "At most")] {
        if let Some(fact) = fact(side) {
            text.push_str(&format!(" {words} the fact `{fact}` of the machine."));
        }
    }
    text
}

/// The schema of a setting without the `anyOf` that admits `"auto"`.
fn plain_schema(schema: &Value) -> &Value {
    if !is_auto_choice(schema) {
        return schema;
    }
    schema
        .get("anyOf")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .unwrap_or(schema)
}

/// Whether the second choice of an `anyOf` is the `"auto"` of a derived default.
fn is_auto_choice(schema: &Value) -> bool {
    schema
        .get("anyOf")
        .and_then(Value::as_array)
        .and_then(|choices| choices.get(1))
        .and_then(|choice| choice.get("const"))
        .and_then(Value::as_str)
        == Some(AUTO)
}

/// The type of a setting, for a person.
fn type_text(schema: &Value) -> String {
    if let Some(choices) = schema.get("enum").and_then(Value::as_array) {
        let names: Vec<String> = choices.iter().map(|choice| code(Some(choice))).collect();
        return format!("one of {}", names.join(", "));
    }
    let kind = schema
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("value");
    let bounds = match (schema.get("minimum"), schema.get("maximum")) {
        (Some(min), Some(max)) => format!(" {min} to {max}"),
        _ => String::new(),
    };
    let length = match (schema.get("minLength"), schema.get("maxLength")) {
        (Some(min), Some(max)) => format!(", {min} to {max} characters"),
        _ => String::new(),
    };
    let capped = match schema.get(schema_words::CAPPED_BY).and_then(Value::as_str) {
        Some(setting) => format!(", at most `{setting}`"),
        None => String::new(),
    };
    match kind {
        "array" => format!(
            "list of {}{capped}",
            schema
                .get("items")
                .map_or_else(|| String::from("values"), type_text)
        ),
        "string"
            if schema
                .get("pattern")
                .and_then(Value::as_str)
                .is_some_and(|pattern| pattern == name_key_pattern()) =>
        {
            String::from(NAME_KEY_TEXT)
        }
        "string" => format!("text{length}{capped}"),
        other => format!("{other}{bounds}"),
    }
}

/// A value written as code, `—` when there is none.
fn code(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::from("—"),
        Some(value) => format!("`{value}`"),
    }
}

/// A unit, for a person: a count says what it counts; no unit is a dash.
fn unit_text(unit: &str) -> &str {
    match unit
        .strip_prefix("count(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        Some(counted) => counted,
        None if unit == "none" => "—",
        None => unit,
    }
}

/// Why a default is what it is, for a person, from the origin the declaration gives: the one
/// text the schema and the manual give. A default still to be measured, or taken from the web
/// engine, says so without naming the work behind it; a measure says what was measured; the
/// other origins are an explanation already. Never a path of a document of work, which a
/// person has not: a part in brackets that names one goes, and a text left with one gives way
/// to a sentence of its kind.
fn origin_phrase(origin: DefaultOrigin) -> String {
    let sentence = |text: &str| {
        if text.ends_with('.') {
            String::from(text)
        } else {
            format!("{text}.")
        }
    };
    let said = |text: &str, otherwise: &str| {
        without_work(text).map_or_else(|| String::from(otherwise), |text| sentence(&text))
    };
    match origin {
        DefaultOrigin::ToMeasure(_) => String::from("a first choice, to be measured."),
        DefaultOrigin::Measure(text) => match without_work(text) {
            Some(what) => format!("measured, {}", sentence(&what)),
            None => String::from("the value the benchmarks of the engine found best."),
        },
        DefaultOrigin::Trillion3d(_) => {
            String::from("the value the browser version of the engine runs with.")
        }
        DefaultOrigin::Fact(text) => match text.split_once(": ") {
            Some((fact, why)) => match without_work(why) {
                Some(why) => format!("it follows the machine (`{fact}`): {}", sentence(&why)),
                None => format!("it follows the machine (`{fact}`)."),
            },
            None => format!("it follows the machine (`{}`).", text.trim()),
        },
        DefaultOrigin::Standard(text) => said(text, "a standard value."),
        DefaultOrigin::Reasoning(text) => said(text, "a reasoned choice."),
    }
}

/// `text` without its parts in brackets that name a document of work, trimmed; `None` when
/// nothing is left, or when what is left still names one.
fn without_work(text: &str) -> Option<String> {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('(') {
        let Some(close) = rest[open..].find(')').map(|close| open + close) else {
            break;
        };
        kept.push_str(&rest[..open]);
        if !names_work(&rest[open..=close]) {
            kept.push_str(&rest[open..=close]);
        }
        rest = &rest[close + 1..];
    }
    kept.push_str(rest);
    let kept = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    (!kept.is_empty() && !names_work(&kept)).then_some(kept)
}

/// Whether `text` names a document of work: a path of the repository (under `docs/` or
/// `bench/`) or of a file (its last segment has an extension of letters). A web address, a
/// ratio (`1/2.2`) or a word that only begins as a folder does (`docstring/x`) is none.
fn names_work(text: &str) -> bool {
    text.split_whitespace().any(|word| {
        let word = word.trim_matches(|letter: char| !letter.is_alphanumeric());
        if !word.contains('/') || word.contains("://") {
            return false;
        }
        let in_repository = matches!(word.split('/').next(), Some("docs" | "bench"));
        let file = word
            .rsplit('/')
            .next()
            .and_then(|last| last.rsplit_once('.'))
            .is_some_and(|(stem, extension)| {
                !stem.is_empty()
                    && !extension.is_empty()
                    && extension.chars().all(|letter| letter.is_ascii_alphabetic())
            });
        in_repository || file
    })
}

/// A list of texts, comma separated, each between two `mark`: a backtick for names as code,
/// nothing for words.
fn list_text(value: Option<&Value>, mark: &str) -> String {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(|item| format!("{mark}{item}{mark}"))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_else(|| String::from("—"))
}

/// The moment a value takes effect, for a person.
fn effect_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(moment)) if moment == schema_words::NEXT_BOUNDARY => {
            String::from(NEXT_STEP_TEXT)
        }
        Some(Value::Object(effect)) => match (
            effect.get(schema_words::RELOAD),
            effect.get(schema_words::BUILD),
        ) {
            (Some(target), _) => match target.as_str().unwrap_or_default() {
                schema_words::RELOAD_HOST => String::from(RESTART_TEXT),
                word @ (schema_words::RELOAD_SCENE | schema_words::RELOAD_MODULE) => {
                    reload_effect_text(word)
                }
                other => match other
                    .strip_prefix(schema_words::RESOURCE_OPEN)
                    .and_then(|rest| rest.strip_suffix(schema_words::RESOURCE_CLOSE))
                {
                    Some(resource) => reload_effect_text(resource),
                    None => format!("{RELOAD_OF}{other}"),
                },
            },
            (_, Some(_)) => String::from(BUILD_TEXT),
            _ => String::from("—"),
        },
        _ => String::from("—"),
    }
}

#[cfg(test)]
mod tests {
    use super::{Cap, Caps, effect_text, first_sentence, names_work, schema_words, takes_effect};
    use crate::decl::{ReloadTarget, TakesEffect};
    use serde_json::{Value, json};

    #[test]
    fn a_document_of_work_is_a_path_not_an_address_nor_a_ratio() {
        for (text, work) in [
            ("see docs/specs/reglages.md", true),
            ("bench/settings", true),
            ("src/registry/engine.rs", true),
            ("https://example.org/page.html", false),
            ("a gamma of 1/2.2", false),
            ("docstring/x", false),
            ("a measure, no path", false),
        ] {
            assert_eq!(names_work(text), work, "{text}");
        }
    }

    #[test]
    fn the_first_sentence_ends_where_a_sentence_ends() {
        for (doc, first) in [
            ("One. Two.", "One."),
            ("One. `code` goes on.", "One."),
            ("One. 3 goes on.", "One."),
            ("One. then lowercase.", "One."),
            (
                "A path, e.g. Vulkan, then. More.",
                "A path, e.g. Vulkan, then.",
            ),
            (
                "Cats, dogs, etc. and more. End.",
                "Cats, dogs, etc. and more.",
            ),
            ("A ratio of 1.5 here. Next.", "A ratio of 1.5 here."),
            ("A ratio of 1.5. Next.", "A ratio of 1.5."),
            ("Reads settings.toml. Next.", "Reads settings.toml."),
            ("Cats, dogs, etc. The end.", "Cats, dogs, etc."),
            ("No stop at all", "No stop at all"),
        ] {
            assert_eq!(first_sentence(doc), first, "{doc}");
        }
    }

    /// A cap of lists under the length of a vector leaves the vector whole: only a list is
    /// capped, as the registry caps only a list.
    #[test]
    fn the_cap_of_lists_leaves_a_vector_whole() {
        let cap = |setting, least, most| {
            Some(Cap {
                setting,
                least,
                most,
            })
        };
        let caps = Caps {
            text: cap("texts", 4, 16),
            items: cap("lists", 1, 2),
        };
        let capped = |mut schema: Value, list: bool| -> Value {
            caps.bound(&mut schema, list);
            schema
        };
        let vector =
            json!({"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3});
        assert_eq!(capped(vector.clone(), false), vector);
        let list = capped(
            json!({"type": "array", "items": {"type": "array", "minItems": 3, "maxItems": 3}}),
            true,
        );
        assert_eq!(list["maxItems"], json!(2));
        assert_eq!(list[schema_words::CAPPED_BY], json!("lists"));
        assert_eq!(list["items"]["maxItems"], json!(3));
        assert_eq!(list["items"].get(schema_words::CAPPED_BY), None);
        let texts = capped(
            json!({"type": "array", "items": {"type": "string", "maxLength": 8}}),
            true,
        );
        assert_eq!(
            texts["items"]["maxLength"],
            json!(8),
            "the tighter bound holds"
        );
        assert_eq!(texts["items"][schema_words::CAPPED_BY], json!("texts"));
        let text = capped(json!({"type": "string", "maxLength": 64}), false);
        assert_eq!(text["maxLength"], json!(16));
        // A bound no value of the cap is under: the cap never refuses what it admits.
        let short = capped(json!({"type": "string", "maxLength": 4}), false);
        assert_eq!(short, json!({"type": "string", "maxLength": 4}));
    }

    /// The manual, built from the schema, and the answers, built from the declaration, say the
    /// same words for each moment a value takes effect.
    #[test]
    fn the_manual_says_each_effect_as_the_answers_do() {
        let reason = "a test";
        let effects = [
            TakesEffect::NextBoundary,
            TakesEffect::Reload {
                target: ReloadTarget::Resource("worker_pool"),
                reason,
            },
            TakesEffect::Reload {
                target: ReloadTarget::Scene,
                reason,
            },
            TakesEffect::Reload {
                target: ReloadTarget::Module,
                reason,
            },
            TakesEffect::Reload {
                target: ReloadTarget::Host,
                reason,
            },
            TakesEffect::Build { reason },
        ];
        for effect in effects {
            assert_eq!(
                effect_text(Some(&takes_effect(effect))),
                crate::commands::answer::effect_text(effect),
                "{effect:?}"
            );
        }
    }
}
