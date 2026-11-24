//! The catalogue of the settings, frozen once (`docs/design/reglages.md` §3.14; amendment 16,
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

use serde_json::{Map, Value, json};
use t3dd_collections::ContentHash;
use t3dd_command::{SCHEMA_DIALECT, SchemaStyle, schema_of};

use crate::decl::{
    DefaultOrigin, DefaultRule, GroupName, MachineRule, OnlyIn, ReloadTarget, Selects, SettingDecl,
    Source, TakesEffect, Writer,
};
use crate::file::{FORMAT, KeptEntries, write_player_file};
use crate::index::{DeclIndex, SettingKey};
use crate::registry::SettingsRegistry;
use crate::registry::kind::{ScalarKind, Shape};
use crate::source::{EntryValue, SourceEntry, SourceSnapshot, ValueOrigin};
use crate::value::SettingValue;

/// The value of a derived default in a file: the rule at this position.
const AUTO: &str = "auto";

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
    builds: u32,
}

impl SettingsCatalog {
    /// The catalogue of `registry`, frozen: once, on the thread of the facade.
    pub fn freeze(registry: &SettingsRegistry) -> Self {
        let defaults = default_values(registry);
        let full = schema_document(registry, &defaults, true);
        let index = schema_document(registry, &defaults, false);
        let full = to_bytes(&full);
        Self {
            index: registry.decl_index().clone(),
            schema: SchemaBytes {
                fingerprint: ContentHash::of(&full),
                index: to_bytes(&index),
                full,
            },
            builds: 1,
        }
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
        let value = registry
            .info(key)
            .map_or(SettingValue::Empty, |info| info.declared.clone());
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
        for section in ["values", "select"] {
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
            schema = schema.get("items").cloned().unwrap_or_else(|| json!({}));
        }
        refine(&mut schema, info.kind.scalar);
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
        let reference = json!({"$ref": format!("#/$defs/{}", pointer_escaped(name))});
        // A setting of the build is read, never written in a file.
        let entry = match decl.takes_effect {
            TakesEffect::Build { .. } => json!({
                "not": {},
                "description": "Fixed by the build: changed through the configuration of the build, never in a file."
            }),
            _ => reference.clone(),
        };
        let numeric = info.kind.shape == Shape::One
            && matches!(
                info.kind.scalar,
                ScalarKind::Int { .. } | ScalarKind::Float { .. }
            );
        if numeric {
            limits.insert(
                name.to_owned(),
                json!({
                    "type": "object",
                    "properties": {"min": reference.clone(), "max": reference.clone()},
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
            "values": {"type": "object", "properties": values, "additionalProperties": false},
            "select": {"type": "object", "properties": select, "additionalProperties": false},
            "profiles": {"type": "object", "properties": profiles, "additionalProperties": false},
            "platforms": {
                "type": "object",
                "properties": {"order": {"type": "array", "items": {"type": "string"}}},
                "additionalProperties": false
            },
            "match": {"type": "object"},
            "limits": {"type": "object", "properties": limits, "additionalProperties": false},
            "meta": {"type": "object"},
            "merge_conflict": {"type": "array", "items": {"type": "object"}}
        },
        "required": ["format"],
        "additionalProperties": false,
        "x-t3dd-format": FORMAT,
        "x-t3dd-domains": domains,
        "x-t3dd-selectors": selector_list,
        "$defs": defs
    })
}

/// The most images per second a rate holds: one per nanosecond, the rule of `Rate`.
const RATE_WHOLE_MAX: u64 = 1_000_000_000;

/// A 32-bit unsigned term of a rate, above zero, in canonical decimal (no leading zero).
const RATE_TERM: &str = "(?:[1-9][0-9]{0,8}|[1-3][0-9]{9}|4[01][0-9]{8}|42[0-8][0-9]{7}|429[0-3][0-9]{6}|4294[0-8][0-9]{5}|42949[0-5][0-9]{4}|429496[0-6][0-9]{3}|4294967[01][0-9]{2}|42949672[0-8][0-9]|429496729[0-5])";

/// The form a file gives the values whose schema the writer of the commands keeps loose: a
/// rate is a whole number or the text of a fraction of two terms above zero; the name of a
/// color space is a key of the engine. What stays unsaid: a fraction whose period is under a
/// nanosecond (more than 10⁹ images per second), which the validation refuses.
fn refine(schema: &mut Value, scalar: ScalarKind) {
    let Value::Object(map) = schema else {
        if let Value::Array(items) = schema {
            for item in items {
                refine(item, scalar);
            }
        }
        return;
    };
    if scalar == ScalarKind::Rate && map.get("x-t3dd-kind").and_then(Value::as_str) == Some("rate")
    {
        *schema = json!({
            "anyOf": [
                {"type": "integer", "minimum": 1, "maximum": RATE_WHOLE_MAX},
                {"type": "string", "pattern": format!("^{RATE_TERM}(?:/{RATE_TERM})?$")}
            ],
            "x-t3dd-kind": "rate"
        });
        return;
    }
    if scalar == ScalarKind::ColorSpace
        && let Some(named) = map
            .get_mut("properties")
            .and_then(|properties| properties.get_mut("named"))
            .and_then(Value::as_object_mut)
    {
        named.insert(
            "pattern".to_owned(),
            Value::from(format!(
                "^[a-z][a-z0-9_]{{0,{}}}$",
                t3dd_base::NAME_KEY_MAX_BYTES - 1
            )),
        );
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
        DefaultRule::Fixed | DefaultRule::ByHost => default.cloned().unwrap_or(Value::Null),
    };
    map.insert("x-t3dd-default".to_owned(), default);
    if let DefaultRule::Derived { reads, .. } = decl.default {
        map.insert("x-t3dd-default-reads".to_owned(), json!(reads));
    }
    map.insert(
        "x-t3dd-default-origin".to_owned(),
        Value::from(origin_text(decl.origin)),
    );
    map.insert(
        "x-t3dd-machine".to_owned(),
        Value::from(match decl.machine {
            MachineRule::None => "none",
            MachineRule::Unstated => "derived",
        }),
    );
    let sources: Vec<&str> = Source::ALL
        .iter()
        .filter(|source| decl.sources.contains(**source))
        .map(|source| source.as_str())
        .collect();
    map.insert("x-t3dd-sources".to_owned(), json!(sources));
    map.insert(
        "x-t3dd-writer".to_owned(),
        Value::from(match decl.writer {
            Writer::Author => "author",
            Writer::Player => "player",
        }),
    );
    map.insert("x-t3dd-scope".to_owned(), Value::from(decl.scope.as_str()));
    map.insert(
        "x-t3dd-takes-effect".to_owned(),
        takes_effect(decl.takes_effect),
    );
    let group = registry
        .info(key)
        .map_or(GroupName::None, |info| info.group);
    map.insert(
        "x-t3dd-group".to_owned(),
        Value::from(match group {
            GroupName::None => "none",
            GroupName::Named(group) => group,
        }),
    );
    if let Some(module) = index.module(key) {
        map.insert("x-t3dd-module".to_owned(), Value::from(module.0));
    }
    if decl.simulation {
        map.insert("x-t3dd-simulation".to_owned(), Value::from(true));
    }
    if !decl.rebuilds.is_empty() {
        map.insert("x-t3dd-rebuilds".to_owned(), json!(decl.rebuilds));
    }
    if let Some(since) = decl.since {
        map.insert("x-t3dd-since".to_owned(), Value::from(since));
    }
    if !decl.renamed_from.is_empty() {
        map.insert("x-t3dd-renamed-from".to_owned(), json!(decl.renamed_from));
    }
    if let Some(deprecated) = decl.deprecated {
        map.insert(
            "x-t3dd-deprecated".to_owned(),
            json!({"replaced_by": deprecated.replaced_by, "removed_in": deprecated.removed_in}),
        );
    }
    match decl.only_in {
        OnlyIn::All => {}
        OnlyIn::Development => {
            map.insert("x-t3dd-only-in".to_owned(), Value::from("development"));
        }
        OnlyIn::Test => {
            map.insert("x-t3dd-only-in".to_owned(), Value::from("test"));
        }
    }
    if let Some(selects) = decl.selects {
        map.insert(
            "x-t3dd-selects".to_owned(),
            match selects {
                Selects::Group(group) => json!({"group": group}),
                Selects::Free(name) => json!({"free": name}),
            },
        );
    }
}

/// The text of the origin of a default, as a declaration writes it.
fn origin_text(origin: DefaultOrigin) -> String {
    let (kind, text) = match origin {
        DefaultOrigin::Measure(text) => ("measure", text),
        DefaultOrigin::Trillion3d(text) => ("trillion3d", text),
        DefaultOrigin::Standard(text) => ("standard", text),
        DefaultOrigin::Fact(text) => ("fact", text),
        DefaultOrigin::Reasoning(text) => ("reasoning", text),
        DefaultOrigin::ToMeasure(text) => ("to_measure", text),
    };
    format!("{kind}: {text}")
}

/// The moment a value takes effect, as the schema says it.
fn takes_effect(effect: TakesEffect) -> Value {
    match effect {
        TakesEffect::NextBoundary => Value::from("next_boundary"),
        TakesEffect::Reload { target, reason } => {
            let target = match target {
                ReloadTarget::Resource(name) => format!("resource({name})"),
                ReloadTarget::Scene => String::from("scene"),
                ReloadTarget::Module => String::from("module"),
                ReloadTarget::Host => String::from("host"),
            };
            json!({"reload": target, "reason": reason})
        }
        TakesEffect::Build { reason } => json!({"build": reason}),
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
        members.insert("extends".to_owned(), json!({"type": "string"}));
        members.insert(
            "after".to_owned(),
            json!({"type": "array", "items": {"type": "string"}}),
        );
        for key in (0..registry.len()).filter_map(crate::registry::key_at) {
            let Some(info) = registry.info(key) else {
                continue;
            };
            let member = info.decl.selects.is_none()
                && match selects {
                    Selects::Group(group) => info.group == GroupName::Named(group),
                    Selects::Free(_) => true,
                };
            if member {
                let name = index.name(key);
                members.insert(
                    name.to_owned(),
                    json!({"$ref": format!("#/$defs/{}", pointer_escaped(name))}),
                );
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

/// The first sentence of a documentation: up to its first full stop followed by a space or
/// the end, or its first line.
fn first_sentence(doc: &str) -> String {
    let doc = doc.trim();
    let line = doc.lines().next().unwrap_or_default();
    let mut end = doc.len();
    for (at, _) in doc.match_indices('.') {
        let next = doc[at + 1..].chars().next();
        if next.is_none_or(char::is_whitespace) {
            end = at + 1;
            break;
        }
    }
    let sentence = doc[..end].split_whitespace().collect::<Vec<_>>().join(" ");
    if sentence.is_empty() {
        line.to_owned()
    } else {
        sentence
    }
}

// ----- the page of the manual --------------------------------------------------------------

/// The reference of the settings in the manual (`docs/manual/settings.md`), in Markdown, drawn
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
        .get("x-t3dd-domains")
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
            out.push_str(&format!(
                "| `{name}` | {} | {} | {} | {} | {} | {} | {} |\n",
                type_text(plain),
                match field("x-t3dd-default").and_then(Value::as_str) {
                    Some(AUTO) => format!("rule on {}", list_text(field("x-t3dd-default-reads"))),
                    _ => code(field("x-t3dd-default")),
                },
                text("x-t3dd-unit"),
                text("x-t3dd-scope"),
                list_text(field("x-t3dd-sources")),
                text("x-t3dd-writer"),
                effect_text(field("x-t3dd-takes-effect")),
            ));
            let description = field("description")
                .and_then(Value::as_str)
                .unwrap_or("No description.");
            notes.push_str(&format!(
                "- `{name}`: {} Default from {}.\n",
                description.split_whitespace().collect::<Vec<_>>().join(" "),
                text("x-t3dd-default-origin")
            ));
        }
        out.push('\n');
        out.push_str(&notes);
        out.push('\n');
    }
    out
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
    match kind {
        "array" => format!(
            "list of {}",
            schema
                .get("items")
                .map_or_else(|| String::from("values"), type_text)
        ),
        "string" => format!("text{length}"),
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

/// A list of texts, comma separated.
fn list_text(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_else(|| String::from("—"))
}

/// The moment a value takes effect, for a person.
fn effect_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(moment)) if moment == "next_boundary" => String::from("next step"),
        Some(Value::Object(effect)) => match (effect.get("reload"), effect.get("build")) {
            (Some(target), _) => format!("reload of {}", target.as_str().unwrap_or("?")),
            (_, Some(_)) => String::from("build"),
            _ => String::from("—"),
        },
        _ => String::from("—"),
    }
}
