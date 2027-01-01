//! The schema of the settings (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.14; `001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md`, point 11): built
//! once, it says what the validation does; the page of the manual is drawn from it; every file
//! of settings shipped validates against it; a setting of development is absent from a
//! production.

use std::sync::atomic::{AtomicUsize, Ordering};
use t3dd_settings::PROJECT_FILE;

use serde_json::{Value, json};
use t3dd_base::test_support::name_key;
use t3dd_base::{ColorSpace, HostKind, HostProfile, ModuleName, NameKey, Rate};
use t3dd_collections::ContentHash;
use t3dd_math::Vec3;
use t3dd_reflect::Reflect;
use t3dd_settings::commands::{SETTING_MODULE, SettingsCatalog, declare_sets};
use t3dd_settings::file::{FORMAT, FileLimits, parse_player_file};
use t3dd_settings::test_support::{freeze, setting_key};
use t3dd_settings::{
    FactView, FileLayer, FileOrigin, KeyedSetting, Lookup, ParsedSettingsFile, RegistrySettings,
    SettingChoice, SettingKey, SettingList, SettingTarget, SettingValue, Settings, SettingsBuilder,
    SettingsRegistry, Source, SourceSnapshot, WriteRequest, prepare_source,
};

/// How a test edge is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug, SettingChoice, Reflect)]
#[reflect(name = "probe.edge")]
pub enum Edge {
    /// Hard.
    Hard,
    /// Soft.
    Soft,
}

/// Half the cores, at least one.
fn half_cores(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(
        view.unsigned("cpu.available_cores")
            .map_or(1, |cores| (cores / 2).max(1)),
    )
}

/// Every form a setting takes, to draw values from its schema.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "probe.settings", version = 1, default)]
#[settings(domain = "probe", group = "probe_level")]
pub struct ProbeSettings {
    /// A switch.
    #[setting(default = true, machine = none, origin = "reasoning: a test",
              sources = "project, user, session", writer = player)]
    pub enabled: bool,

    /// A count.
    #[reflect(range(1..=64), unit = "count(items)")]
    #[setting(default = 8, machine = none, origin = "reasoning: see docs/regles/10-tout-reglable.md",
              sources = "project, session", writer = author)]
    pub count: u32,

    /// A signed offset, e.g. a lag of the start. It moves every step.
    #[reflect(range(-10..=10), unit = "none")]
    #[setting(default = 0, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub offset: i32,

    /// A distance.
    #[reflect(range(0.5..=100.0), unit = "m")]
    #[setting(default = 10.0, machine = none, origin = "trillion3d: docs/regles/11-trillion3d.md",
              sources = "project, session", writer = author)]
    pub distance: f32,

    /// The edge.
    #[setting(default = Edge::Soft, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub edge: Edge,

    /// A label.
    #[reflect(length(1..=16), pattern = "^[a-z]+$")]
    #[setting(default = String::from("main"), machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub label: String,

    /// A rate, or every image.
    #[reflect(unit = "Hz")]
    #[setting(default = None, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub rate: Option<Rate>,

    /// A pace, always given.
    #[reflect(unit = "Hz")]
    #[setting(default = Rate::whole(60), machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub pace: Rate,

    /// A tint.
    #[reflect(range(0.0..=1.0), unit = "none")]
    #[setting(default = Vec3::new(0.5, 0.5, 0.5), machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub tint: Vec3,

    /// A space of colour.
    #[setting(default = ColorSpace::KNOWN[0], machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub space: ColorSpace,

    /// Steps.
    #[reflect(range(1..=9), length(0..=4), unit = "count(steps)")]
    #[setting(default = SettingList::of(&[1_u32, 2]), machine = none,
              origin = "reasoning: a test", sources = "project, session", writer = author)]
    pub steps: SettingList<u32>,

    /// A level per kind.
    #[reflect(range(0..=5), unit = "none")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author, keys = "probe_kinds")]
    pub level: KeyedSetting<u8>,

    /// Workers, a rule on the machine.
    #[reflect(range(1..=256), unit = "count(threads)")]
    #[setting(default = derived(half_cores, reads = ["cpu.available_cores"]),
              origin = "fact: cpu.available_cores", sources = "project, session", writer = author)]
    pub workers: u32,

    /// A free profile of the probe.
    #[setting(default = false, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author, selects = free("probe_extra"))]
    pub extra: bool,

    /// A switch fixed by the build: no file sets it.
    #[setting(default = false, machine = none, origin = "reasoning: a test", writer = author,
              takes_effect = build(value = true, reason = "a test of the build"))]
    pub fixed: bool,

    /// A note, for the tools only.
    #[reflect(length(1..=32))]
    #[setting(default = String::from("tools"), machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author, only_in = development)]
    pub note: String,

    /// The stage that leads, a name key.
    #[setting(default = LEAD_STAGE, machine = none, origin = "reasoning: a test",
              sources = "project, user, session", writer = player)]
    pub stage: NameKey,

    /// A motto, or none: an optional text, where `auto` is a text like another.
    #[reflect(length(5..=9))]
    #[setting(default = None, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub motto: Option<String>,

    /// An allowance, at most what a fact of the machine gives.
    #[reflect(range(1..=4_096), unit = "bytes")]
    #[setting(default = 16, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author,
              fact_limit(max = "memory.allowed_bytes"))]
    pub allowance: u64,
}

/// What the machine of the probe gives its allowance, within its declared range.
const ALLOWED: u64 = 100;

/// The stage that leads when nothing chooses.
const LEAD_STAGE: NameKey = match NameKey::new("main") {
    Ok(key) => key,
    Err(_) => panic!("main is a key"),
};

/// The keys of `probe_kinds`.
fn probe_kinds() -> [NameKey; 2] {
    ["sun", "spot"].map(name_key)
}

/// A registry of `profile` with the present declarations and, with `probe`, the probe set.
fn registry(profile: HostProfile, probe: bool) -> SettingsRegistry {
    registry_knowing(&[], profile, probe)
}

/// A module the engine knows that the registries of the tests do not hold.
static ABSENT_FRAME: &[t3dd_base::KnownModule] = &[t3dd_base::KnownModule {
    name: ModuleName("frame"),
    extra_domains: &[],
    hosts: t3dd_base::HostSet::ALL,
}];

/// The same registry, knowing the modules of `directory`, present or not.
fn registry_knowing(
    directory: &'static [t3dd_base::KnownModule],
    profile: HostProfile,
    probe: bool,
) -> SettingsRegistry {
    freeze(builder_knowing(directory, profile, probe))
}

/// The builder of that registry.
fn builder_knowing(
    directory: &'static [t3dd_base::KnownModule],
    profile: HostProfile,
    probe: bool,
) -> SettingsBuilder {
    let mut builder = SettingsBuilder::new(directory, HostKind::Game, profile);
    builder.declare_keys(
        "probe_kinds",
        &probe_kinds().map(t3dd_settings::DeclaredKey::from),
    );
    if let Err(error) = declare_sets(&mut builder) {
        panic!("the sets of the files are taken: {error}");
    }
    if probe && let Err(error) = builder.add_set(ModuleName("probe"), ProbeSettings::DECL) {
        panic!("the probe set is taken: {error}");
    }
    if probe {
        builder.add_facts(t3dd_settings::test_support::memory_facts(ALLOWED));
    }
    builder
}

/// The registry of `schema_matches_validation` whose caps are raised to the most `schema` says
/// of each.
fn registry_of_the_most(probe: bool, schema: &Value) -> SettingsRegistry {
    let values: serde_json::Map<String, Value> = [
        RegistrySettings::MAX_TEXT_BYTES_NAME,
        RegistrySettings::MAX_LIST_ITEMS_NAME,
    ]
    .into_iter()
    .map(|name| (name.to_owned(), schema["$defs"][name]["maximum"].clone()))
    .collect();
    let known = registry(HostProfile::Development, probe);
    let (file, _) = parse_player_file(
        &json!({"format": FORMAT, "values": values}).to_string(),
        probe_origin(FileLayer::Project),
        known.decl_index(),
        known.registry_settings(),
        &FileLimits::default(),
    );
    assert!(file.errors.is_empty(), "{:?}", file.errors);
    let mut builder = builder_knowing(&[], HostProfile::Development, probe);
    builder.add_source_file(file);
    let raised = freeze(builder);
    let own = raised.registry_settings();
    assert_eq!(
        [json!(own.max_text_bytes), json!(own.max_list_items)],
        [
            values[RegistrySettings::MAX_TEXT_BYTES_NAME].clone(),
            values[RegistrySettings::MAX_LIST_ITEMS_NAME].clone()
        ],
        "the caps are raised"
    );
    raised
}

/// The full schema of `catalog`, parsed.
fn schema(catalog: &SettingsCatalog) -> Value {
    match serde_json::from_slice(&catalog.schema().full) {
        Ok(schema) => schema,
        Err(error) => panic!("the schema is JSON: {error}"),
    }
}

/// Where a sample is written in a file of settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    /// `values`, or `select` for a selector.
    Values,
    /// The free profile of the probe.
    Profile,
    /// The least value of a limit of a platform file.
    Limit,
}

/// A file of settings that sets `name` to `value` at `place`, in JSON.
fn file_of(name: &str, value: &Value, selector: bool, place: Place) -> Value {
    match place {
        Place::Values => {
            let section = if selector { "select" } else { "values" };
            json!({"format": FORMAT, section: {name: value}})
        }
        Place::Profile => {
            json!({"format": FORMAT, "profiles": {"probe_extra": {"probe_extra": {name: value}}}})
        }
        Place::Limit => json!({"format": FORMAT, "limits": {name: {"min": value}}}),
    }
}

/// The value as TOML writes it, for the scalars, lists and tables a sample holds; `None` for
/// what TOML has no form of here (a null).
fn toml_text(value: &Value) -> Option<String> {
    Some(match value {
        Value::Null => return None,
        Value::Bool(_) | Value::Number(_) | Value::String(_) => value.to_string(),
        Value::Array(items) => {
            let items: Option<Vec<String>> = items.iter().map(toml_text).collect();
            format!("[{}]", items?.join(", "))
        }
        Value::Object(fields) => {
            let fields: Option<Vec<String>> = fields
                .iter()
                .map(|(key, value)| {
                    Some(format!(
                        "{} = {}",
                        Value::from(key.as_str()),
                        toml_text(value)?
                    ))
                })
                .collect();
            format!("{{ {} }}", fields?.join(", "))
        }
    })
}

/// The origin of a file of the tests of `layer`, named `probe`, of no content.
fn probe_origin(layer: FileLayer) -> FileOrigin {
    FileOrigin {
        layer,
        path: Box::from("probe"),
        content: ContentHash::of(b""),
    }
}

/// The file of the player that gives `value` to `name` (under `select` when `selector`), in
/// JSON, read at `layer` by `registry`.
fn player_file_of(
    registry: &SettingsRegistry,
    name: &str,
    value: &Value,
    selector: bool,
    layer: FileLayer,
) -> ParsedSettingsFile {
    let text = file_of(name, value, selector, Place::Values).to_string();
    parse_player_file(
        &text,
        probe_origin(layer),
        registry.decl_index(),
        registry.registry_settings(),
        &FileLimits::default(),
    )
    .0
}

/// The one refusal of a reading.
#[track_caller]
fn one_refusal<E: core::fmt::Debug>(errors: &[E]) -> &E {
    let [error] = errors else {
        panic!("one refusal: {errors:?}");
    };
    error
}

/// What the validation of the registry says of `value` for `name` at `place`. In `values`:
/// read as a file of a source the setting admits (the session or the user, in JSON; the
/// project, in TOML), then, for the session and the user, tried as a write (`try_write`): the
/// one function of every path. In a profile: read in a file of the project, then compiled. In
/// a limit: read in a platform file. `None` when the value has no form in that file.
fn validation_accepts(
    (registry, compiler): (&SettingsRegistry, &mut t3dd_settings::ProfileCompiler),
    name: &str,
    value: &Value,
    place: Place,
) -> Option<bool> {
    let index = registry.decl_index();
    let Lookup::Found { key, .. } = index.lookup(name) else {
        return None;
    };
    let decl = index.decl(key)?;
    let selector = decl.selects.is_some();
    let quoted = Value::from(name);
    match place {
        Place::Profile => {
            // Read in a file of the project, then compiled as the task that reads the files
            // compiles it: the checks of a value of a profile.
            let text = format!(
                "format = \"{FORMAT}\"\n\n[profiles.probe_extra.probe_extra]\n{quoted} = {}\n",
                toml_text(value)?
            );
            let parsed = project_file(&text, probe_origin(FileLayer::Project), registry)?;
            if !parsed.errors.is_empty()
                || parsed
                    .profiles
                    .first()
                    .is_none_or(|profile| profile.values.len() != 1)
            {
                return Some(false);
            }
            let mut prepared = prepare_source(&SourceSnapshot::default(), parsed);
            compiler.compile(&mut prepared, registry.registry_settings());
            return Some(
                prepared
                    .shape
                    .as_ref()
                    .is_some_and(|shape| shape.notes().is_empty()),
            );
        }
        Place::Limit => {
            let parsed = limits_file(registry, &[(name, toml_text(value)?)])?;
            return Some(parsed.errors.is_empty() && parsed.limits.len() == 1);
        }
        Place::Values => {}
    }
    let source = [Source::Session, Source::User, Source::Project]
        .into_iter()
        .find(|source| decl.sources.contains(*source))?;
    let parsed = if source == Source::Project {
        let text = format!(
            "format = \"{FORMAT}\"\n\n[{}]\n{quoted} = {}\n",
            if selector { "select" } else { "values" },
            toml_text(value)?
        );
        project_file(&text, probe_origin(FileLayer::Project), registry)?
    } else {
        let layer = if source == Source::User {
            FileLayer::User
        } else {
            FileLayer::Session
        };
        player_file_of(registry, name, value, selector, layer)
    };
    if !parsed.errors.is_empty() {
        return Some(false);
    }
    let [entry] = parsed.values.as_slice() else {
        // An empty optional value is no entry of a file of the player: the setting is empty.
        return Some(value.is_null());
    };
    if source == Source::Project {
        return Some(true);
    }
    let request = WriteRequest {
        target: SettingTarget::Name(Box::from(name)),
        value: entry.value.clone(),
        source,
        dry_run: true,
    };
    // A limit of this device is no rule of the value: the schema holds on every machine.
    Some(match registry.try_write(&request) {
        Ok(_) | Err(t3dd_settings::Refusal::BeyondDeviceLimit { .. }) => true,
        Err(_) => false,
    })
}

/// A platform file whose `[limits]` give each `(name, least value)` of `limits`, read; `None` in
/// a build without the files of the author.
fn limits_file(
    registry: &SettingsRegistry,
    limits: &[(&str, String)],
) -> Option<t3dd_settings::ParsedSettingsFile> {
    let mut text = format!("format = \"{FORMAT}\"\n\n[limits]\n");
    for (name, least) in limits {
        text.push_str(&format!("{} = {{ min = {least} }}\n", Value::from(*name)));
    }
    let platform = name_key("probe");
    project_file(
        &text,
        FileOrigin {
            layer: FileLayer::Platform(platform),
            path: Box::from("settings/platforms/probe.toml"),
            content: ContentHash::of(text.as_bytes()),
        },
        registry,
    )
}

/// A file of the author read, when this build reads the files of the author.
#[cfg(feature = "author-files")]
fn project_file(
    text: &str,
    origin: FileOrigin,
    registry: &SettingsRegistry,
) -> Option<t3dd_settings::ParsedSettingsFile> {
    Some(t3dd_settings::file::parse_settings_file(
        text,
        origin,
        registry.decl_index(),
        registry.registry_settings(),
    ))
}

/// Without the files of the author, what only a file of the author holds is not compared.
#[cfg(not(feature = "author-files"))]
fn project_file(
    _text: &str,
    _origin: FileOrigin,
    _registry: &SettingsRegistry,
) -> Option<t3dd_settings::ParsedSettingsFile> {
    None
}

/// The caps of every text and list of the registry (`setting.max_text_bytes`,
/// `setting.max_list_items`).
#[derive(Clone, Copy)]
struct Caps {
    text: usize,
    list: usize,
}

impl Caps {
    /// Whether `value` holds a text or a list past these caps.
    fn refuse(self, value: &Value) -> bool {
        match value {
            Value::String(text) => text.len() > self.text,
            Value::Array(items) => {
                items.len() > self.list || items.iter().any(|item| self.refuse(item))
            }
            _ => false,
        }
    }
}

/// Whether `schema` names the setting of a cap, at any level.
fn names_a_cap(schema: &Value) -> bool {
    match schema {
        Value::Object(map) => map.contains_key("x-t3dd-capped-by") || map.values().any(names_a_cap),
        Value::Array(values) => values.iter().any(names_a_cap),
        _ => false,
    }
}

/// Values drawn from `schema`: inside and outside its bounds, of its kind and of others, past
/// the caps of the registry too.
fn samples(schema: &Value, caps: Caps, out: &mut Vec<Value>) {
    out.extend([
        json!(null),
        json!(true),
        json!("word"),
        json!(1.5),
        json!(-3),
        json!(7),
        json!([]),
        json!({}),
    ]);
    draw(schema, caps, out);
}

/// The values a schema names: its bounds and their neighbours, its choices, its forms.
fn draw(schema: &Value, caps: Caps, out: &mut Vec<Value>) {
    for key in ["anyOf", "oneOf"] {
        if let Some(choices) = schema.get(key).and_then(Value::as_array) {
            for choice in choices {
                draw(choice, caps, out);
            }
        }
    }
    if let Some(constant) = schema.get("const") {
        out.push(constant.clone());
    }
    if let Some(choices) = schema.get("enum").and_then(Value::as_array) {
        out.extend(choices.iter().cloned());
        out.push(json!("nope"));
    }
    let number = |key: &str| schema.get(key).and_then(Value::as_f64);
    match schema.get("type").and_then(Value::as_str) {
        Some("integer") => {
            let min = schema.get("minimum").and_then(Value::as_i64).unwrap_or(-5);
            let max = schema.get("maximum").and_then(Value::as_i64).unwrap_or(5);
            for at in [
                min,
                max,
                min.saturating_sub(1),
                max.saturating_add(1),
                min / 2 + max / 2,
            ] {
                out.push(json!(at));
            }
        }
        Some("number") => {
            let min = number("minimum").unwrap_or(-5.0);
            let max = number("maximum").unwrap_or(5.0);
            for at in [min, max, min - 1.0, max + 1.0, (min + max) / 2.0 + 0.25] {
                out.push(json!(at));
            }
        }
        Some("string") => {
            let max = schema.get("maxLength").and_then(Value::as_u64).unwrap_or(8);
            let long = "a".repeat(usize::try_from(max + 1).unwrap_or(9).min(64));
            for text in [
                "",
                "a",
                "abc",
                "ABC",
                "a/b",
                "24000/1001",
                "120",
                "0/1",
                "studio_log",
            ] {
                out.push(json!(text));
            }
            out.push(json!(long));
            // At the cap of the registry, and past it.
            out.push(json!("a".repeat(caps.text)));
            out.push(json!("a".repeat(caps.text + 1)));
        }
        Some("array") => {
            let mut items = Vec::new();
            if let Some(item) = schema.get("items") {
                draw(item, caps, &mut items);
            }
            let count = schema
                .get("minItems")
                .and_then(Value::as_u64)
                .and_then(|count| usize::try_from(count).ok())
                .unwrap_or(1)
                .max(1);
            let over = schema
                .get("maxItems")
                .and_then(Value::as_u64)
                .and_then(|count| usize::try_from(count).ok())
                // The most a cap can be raised to makes a list of a million items: past the cap
                // in force is drawn below, past the most is the test of the bounds.
                .filter(|_| schema.get("x-t3dd-capped-by").is_none())
                .map_or(count + 1, |max| max + 1);
            for item in items.iter().take(6) {
                out.push(Value::Array(vec![item.clone(); count]));
                out.push(Value::Array(vec![item.clone(); over]));
            }
            // At the cap of the registry, and past it.
            if let Some(item) = items.first() {
                out.push(Value::Array(vec![item.clone(); caps.list]));
                out.push(Value::Array(vec![item.clone(); caps.list + 1]));
            }
            out.push(json!([]));
        }
        Some("object") => {
            if let Some(properties) = schema.get("properties").and_then(Value::as_object) {
                for (name, property) in properties {
                    let mut values = Vec::new();
                    draw(property, caps, &mut values);
                    for value in values.into_iter().take(6) {
                        out.push(json!({name: value}));
                    }
                    for key in ["Bad Key", "x", "a_b"] {
                        out.push(json!({name: key}));
                    }
                }
            }
            out.push(json!({"other": 1}));
        }
        _ => {}
    }
}

#[test]
fn schema_matches_validation() {
    for probe in [false, true] {
        let registry = registry(HostProfile::Development, probe);
        let own = registry.registry_settings();
        let caps = Caps {
            text: usize::try_from(own.max_text_bytes).unwrap_or(usize::MAX),
            list: usize::try_from(own.max_list_items).unwrap_or(usize::MAX),
        };
        let catalog = SettingsCatalog::freeze(&registry);
        let schema = schema(&catalog);
        let validator = match jsonschema::validator_for(&schema) {
            Ok(validator) => validator,
            Err(error) => panic!("the schema is a schema: {error}"),
        };
        let Some(defs) = schema.get("$defs").and_then(Value::as_object) else {
            panic!("the schema has its definitions");
        };
        // Every setting of the registry, never the list the schema gives: a setting the schema
        // forgot is compared all the same. The free profile of the probe sets any setting of
        // the project; every setting is tried in a limit, which only a number takes.
        let index = registry.decl_index();
        let mut compiler = registry.profile_compiler();
        let raised = registry_of_the_most(probe, &schema);
        let mut raised_compiler = raised.profile_compiler();
        let mut wrong = Vec::new();
        let mut compared = [0_usize; 3];
        let mut capped = 0_usize;
        let mut members = 0_usize;
        for key in (0..index.len()).filter_map(|at| u32::try_from(at).ok().map(SettingKey)) {
            let Some(decl) = index.decl(key) else {
                continue;
            };
            let name = index.name(key);
            let Some(setting) = defs.get(name) else {
                wrong.push(format!("{name}: no definition in the schema"));
                continue;
            };
            let selector = decl.selects.is_some();
            let member = !selector && decl.sources.contains(Source::Project);
            members += usize::from(member);
            let mut values = Vec::new();
            samples(setting, caps, &mut values);
            let places = [
                (Place::Values, true),
                (Place::Profile, probe && member),
                (Place::Limit, true),
            ];
            for (rank, (place, there)) in places.into_iter().enumerate() {
                if !there {
                    continue;
                }
                for value in &values {
                    let Some(validated) =
                        validation_accepts((&registry, &mut compiler), name, value, place)
                    else {
                        continue;
                    };
                    compared[rank] += 1;
                    let said = validator.is_valid(&file_of(name, value, selector, place));
                    // What the cap in force refuses and the same registry admits once its caps
                    // are raised: the schema admits it and names the cap. Nothing else differs.
                    if said
                        && !validated
                        && caps.refuse(value)
                        && validation_accepts((&raised, &mut raised_compiler), name, value, place)
                            == Some(true)
                    {
                        assert!(names_a_cap(setting), "{name} says no cap");
                        capped += 1;
                        continue;
                    }
                    if said != validated {
                        wrong.push(format!(
                            "{place:?} {name} = {}: schema {said}, validation {validated}",
                            shortened(value)
                        ));
                    }
                }
            }
        }
        assert!(members > 0);
        assert!(capped > 0, "no value past a cap was compared");
        assert_eq!(probe, defs.contains_key("profile:probe.extra"));
        // A limit a fact gives belongs to the device: the schema and the files admit the whole
        // declared range, compared above, where a write on this machine is refused.
        if probe {
            let past = registry.try_write(&WriteRequest {
                target: SettingTarget::Name(Box::from(ProbeSettings::ALLOWANCE_NAME)),
                value: t3dd_settings::EntryValue::Value(SettingValue::Unsigned(ALLOWED + 1)),
                source: Source::Session,
                dry_run: true,
            });
            assert!(
                matches!(past, Err(t3dd_settings::Refusal::BeyondDeviceLimit { .. })),
                "{past:?}"
            );
            assert_eq!(defs[ProbeSettings::ALLOWANCE_NAME]["maximum"], 4_096);
        }
        assert!(compared[0] > 100, "{compared:?} values compared");
        if probe && cfg!(feature = "author-files") {
            assert!(
                compared[1] > 50 && compared[2] > 50,
                "{compared:?} values compared"
            );
        }
        assert!(wrong.is_empty(), "the schema lies:\n{}", wrong.join("\n"));
    }
}

/// A sample as a message shows it: a long one cut.
fn shortened(value: &Value) -> String {
    let text = value.to_string();
    if text.len() > 80 {
        format!("{}… ({} bytes)", &text[..60], text.len())
    } else {
        text
    }
}

#[test]
fn schema_builds_once() {
    let registry = registry(HostProfile::Development, true);
    let catalog = SettingsCatalog::freeze(&registry);
    let first = catalog.schema().full.as_ptr();
    for _ in 0..3 {
        assert_eq!(catalog.schema().full.as_ptr(), first);
    }
    assert_eq!(catalog.schema_builds(), 1);
    // The same declarations, the same schema, the same fingerprint; the index is the smaller
    // form, with the same settings.
    let again = SettingsCatalog::freeze(&registry);
    assert_eq!(again.schema().fingerprint, catalog.schema().fingerprint);
    assert!(catalog.schema().index.len() < catalog.schema().full.len());
    let index: Value = match serde_json::from_slice(&catalog.schema().index) {
        Ok(index) => index,
        Err(error) => panic!("the index is JSON: {error}"),
    };
    assert_eq!(
        index["$defs"].as_object().map(|defs| defs.len()),
        schema(&catalog)["$defs"].as_object().map(|defs| defs.len())
    );
    assert_eq!(catalog.index().len(), registry.len());
}

/// The root of the repository.
fn repository() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The manual describes the build by default, which reads the files of the author: the
/// default of `setting.author_files` is that of the build.
#[cfg(feature = "author-files")]
#[test]
fn manual_matches_schema() {
    // The marks around the reference the manual draws from the schema.
    const MANUAL_BEGIN: &str =
        "<!-- BEGIN GENERATED: settings reference, from the schema; do not edit -->\n";
    const MANUAL_END: &str = "<!-- END GENERATED: settings reference -->\n";
    let catalog = SettingsCatalog::freeze(&registry(HostProfile::Development, false));
    let generated = t3dd_settings::commands::settings_manual(&catalog);
    let path = repository().join("docs/help/en/settings/settings.md");
    let page = match std::fs::read_to_string(&path) {
        Ok(page) => page,
        Err(error) => panic!("{}: {error}", path.display()),
    };
    let (Some(begin), Some(end)) = (page.find(MANUAL_BEGIN), page.find(MANUAL_END)) else {
        panic!(
            "{} holds the marks of the generated reference",
            path.display()
        );
    };
    // Only the author's files carry the line of the schema: the player's file is JSON.
    let guide = page[..begin]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        guide.contains("an author's file (TOML) the engine writes starts with a comment"),
        "the manual says which files name their schema"
    );
    let written = &page[begin + MANUAL_BEGIN.len()..end];
    if written != generated && std::env::var_os("T3DD_REGENERATE_MANUAL").is_some() {
        let page = format!(
            "{}{MANUAL_BEGIN}{generated}{}",
            &page[..begin],
            &page[end..]
        );
        if let Err(error) = std::fs::write(&path, page) {
            panic!("{}: {error}", path.display());
        }
        return;
    }
    assert!(
        written == generated,
        "the reference of {} is not that of the schema: regenerate it with \
         `T3DD_REGENERATE_MANUAL=1 cargo test -p t3dd_settings --test commands_schema \
         manual_matches_schema`",
        path.display()
    );
}

/// A file of the author as JSON, for the validator.
#[cfg(feature = "author-files")]
fn toml_as_json(text: &str) -> Option<Value> {
    fn value_json(value: &toml_edit::Value) -> Value {
        match value {
            toml_edit::Value::String(text) => Value::from(text.value().as_str()),
            toml_edit::Value::Integer(number) => Value::from(*number.value()),
            toml_edit::Value::Float(number) => json!(*number.value()),
            toml_edit::Value::Boolean(flag) => Value::from(*flag.value()),
            toml_edit::Value::Datetime(date) => Value::from(date.value().to_string()),
            toml_edit::Value::Array(items) => Value::Array(items.iter().map(value_json).collect()),
            toml_edit::Value::InlineTable(table) => Value::Object(
                table
                    .iter()
                    .map(|(key, item)| (key.to_owned(), value_json(item)))
                    .collect(),
            ),
        }
    }
    fn item_json(item: &toml_edit::Item) -> Value {
        match item {
            toml_edit::Item::None => Value::Null,
            toml_edit::Item::Value(inner) => value_json(inner),
            toml_edit::Item::Table(table) => Value::Object(
                table
                    .iter()
                    .map(|(key, inner)| (key.to_owned(), item_json(inner)))
                    .collect(),
            ),
            toml_edit::Item::ArrayOfTables(tables) => Value::Array(
                tables
                    .iter()
                    .map(|table| {
                        Value::Object(
                            table
                                .iter()
                                .map(|(key, inner)| (key.to_owned(), item_json(inner)))
                                .collect(),
                        )
                    })
                    .collect(),
            ),
        }
    }
    text.parse::<toml_edit::DocumentMut>()
        .ok()
        .map(|document| item_json(document.as_item()))
}

/// The files of settings of the repository, read: those git follows under a folder
/// `settings/` (the files of a project), `.toml` or `.json`, whose root names the format. A
/// file there that cannot be read, or that is no TOML or JSON, fails the test, named. A file of
/// a project is checked against the schema of this registry: a name of a module this registry
/// does not hold is taken out, and said; the project's own schema checks it.
fn shipped_files(
    folder: &std::path::Path,
    index: &t3dd_settings::DeclIndex,
    out: &mut Vec<(String, Value)>,
) {
    let listed = std::process::Command::new("git")
        .arg("-C")
        .arg(folder)
        .args([
            "ls-files",
            "-z",
            "--",
            ":(glob)**/settings/**/*.toml",
            ":(glob)**/settings/**/*.json",
        ])
        .output();
    let listed = match listed {
        Ok(listed) if listed.status.success() => listed.stdout,
        Ok(listed) => panic!("git ls-files: {}", String::from_utf8_lossy(&listed.stderr)),
        Err(error) => panic!("git ls-files: {error}"),
    };
    for path in listed
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
    {
        let path = folder.join(String::from_utf8_lossy(path).as_ref());
        let shown = path.display().to_string();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => panic!("{shown}: a file of settings that cannot be read: {error}"),
        };
        let json = path
            .extension()
            .is_some_and(|extension| extension == t3dd_base::JSON_EXTENSION_NAME);
        let document = if json {
            match serde_json::from_str::<Value>(&text) {
                Ok(document) => document,
                Err(error) => panic!("{shown}: no JSON: {error}"),
            }
        } else if cfg!(feature = "author-files") {
            match shipped_author_file(&text) {
                Some(document) => document,
                None => panic!("{shown}: no TOML"),
            }
        } else {
            // Without the files of the author, a TOML file is not read.
            continue;
        };
        if document.get("format") != Some(&json!(FORMAT)) {
            continue;
        }
        out.push((shown.clone(), known_names_only(document, index, &shown)));
    }
}

/// `document` without the names `index` does not know, each said on the error output.
fn known_names_only(mut document: Value, index: &t3dd_settings::DeclIndex, shown: &str) -> Value {
    // Only a module absent from this registry is left aside: a name unknown to a domain the
    // registry holds is a fault of the file, named.
    let keep = |table: &mut serde_json::Map<String, Value>| {
        table.retain(|name, _| match index.lookup(name) {
            Lookup::Found { .. } => true,
            Lookup::ModuleAbsent(module) => {
                eprintln!(
                    "{shown}: `{name}` left aside: the module `{}` is not in this registry",
                    module.0
                );
                false
            }
            Lookup::Unknown => panic!("{shown}: `{name}` is no setting"),
        });
    };
    for section in ["values", "select", "limits"] {
        if let Some(Value::Object(table)) = document.get_mut(section) {
            keep(table);
        }
    }
    if let Some(Value::Object(selectors)) = document.get_mut("profiles") {
        for profiles in selectors.values_mut() {
            if let Value::Object(profiles) = profiles {
                for profile in profiles.values_mut() {
                    if let Value::Object(profile) = profile {
                        let extends = profile.remove("extends");
                        let after = profile.remove("after");
                        keep(profile);
                        if let Some(extends) = extends {
                            profile.insert(String::from("extends"), extends);
                        }
                        if let Some(after) = after {
                            profile.insert(String::from("after"), after);
                        }
                    }
                }
            }
        }
    }
    document
}

/// A new file of the author the engine writes, with its directive: a value of each form,
/// `auto`, a limit and a condition.
#[cfg(feature = "author-files")]
fn written_author_file(index: &t3dd_settings::DeclIndex) -> Option<(String, Value)> {
    use t3dd_settings::file::{FileEdit, FileSection, new_settings_file};
    use t3dd_settings::{ConditionTest, EntryValue, FactValue};

    let values = [
        ("probe.count", SettingValue::Unsigned(12)),
        ("probe.distance", SettingValue::Float(2.5)),
        ("probe.label", SettingValue::Text(Box::from("main"))),
        (
            "probe.steps",
            SettingValue::List(Box::from([SettingValue::Unsigned(3)])),
        ),
        ("probe.level.sun", SettingValue::Unsigned(4)),
        (
            t3dd_settings::commands::FileSettings::STRICT_FILES_NAME,
            SettingValue::Bool(true),
        ),
    ];
    let mut edits: Vec<FileEdit> = values
        .iter()
        .map(|(name, value)| FileEdit::Set {
            section: FileSection::Values,
            key: setting_key(index, name),
            value: EntryValue::Value(value.clone()),
        })
        .collect();
    edits.push(FileEdit::Set {
        section: FileSection::Values,
        key: setting_key(index, "probe.workers"),
        value: EntryValue::Auto,
    });
    edits.push(FileEdit::SetLimit {
        key: setting_key(index, "probe.count"),
        min: Some(SettingValue::Unsigned(2)),
        max: Some(SettingValue::Unsigned(32)),
    });
    edits.push(FileEdit::SetCondition {
        fact: Box::from(t3dd_settings::fact_names::OS),
        test: ConditionTest::Equals(FactValue::Text(Box::from("linux"))),
    });
    let author =
        match new_settings_file(Some("../.t3dd/schema/settings.schema.json"), &edits, index) {
            Ok(text) => text,
            Err(error) => panic!("the file is written: {error}"),
        };
    assert!(author.starts_with("#:schema "));
    match toml_as_json(&author) {
        Some(document) => Some(("a new file of the author".to_owned(), document)),
        None => panic!("the file of the author written is TOML:\n{author}"),
    }
}

/// Without the files of the author, none is written.
#[cfg(not(feature = "author-files"))]
fn written_author_file(_index: &t3dd_settings::DeclIndex) -> Option<(String, Value)> {
    None
}

/// A file of the author shipped, as JSON; `None` in a build without them.
#[cfg(feature = "author-files")]
fn shipped_author_file(text: &str) -> Option<Value> {
    toml_as_json(text)
}

/// Without the files of the author, a shipped one is not read.
#[cfg(not(feature = "author-files"))]
fn shipped_author_file(_text: &str) -> Option<Value> {
    None
}

#[test]
fn schema_file_validates_all_shipped_files() {
    use t3dd_settings::file::write_player_file;
    use t3dd_settings::{EntryValue, SourceEntry, SourceSnapshot, ValueOrigin};

    // The registry knows the modules of the engine it does not hold, so that a shipped file of a
    // project that names one of their settings has it left aside, not taken for a typo.
    let registry = registry_knowing(ABSENT_FRAME, HostProfile::Development, true);
    let catalog = SettingsCatalog::freeze(&registry);
    let schema = schema(&catalog);
    let validator = match jsonschema::validator_for(&schema) {
        Ok(validator) => validator,
        Err(error) => panic!("the schema is a schema: {error}"),
    };
    let index = registry.decl_index();
    // The files the engine writes: a file of the author, a file of the player.
    let mut written: Vec<(String, Value)> = written_author_file(index).into_iter().collect();
    let mut entries: Vec<_> = [
        ("probe.enabled", SettingValue::Bool(false)),
        ("probe.count", SettingValue::Unsigned(9)),
    ]
    .iter()
    .map(|(name, value)| {
        (
            setting_key(index, name),
            SourceEntry {
                value: EntryValue::Value(value.clone()),
                origin: ValueOrigin::Code,
            },
        )
    })
    .collect();
    entries.sort_by_key(|(key, _)| *key);
    let snapshot = SourceSnapshot {
        values: entries,
        ..SourceSnapshot::default()
    };
    let mut player = String::new();
    if let Err(error) = write_player_file(
        index,
        &snapshot,
        &t3dd_settings::file::KeptEntries::default(),
        "1.0",
        &mut player,
    ) {
        panic!("the file of the player is written: {error}");
    }
    match serde_json::from_str(&player) {
        Ok(document) => written.push(("a file of the player".to_owned(), document)),
        Err(error) => panic!("the file of the player is JSON: {error}"),
    }
    // Every file of settings the repository ships.
    shipped_files(&repository(), registry.decl_index(), &mut written);
    for (what, document) in &written {
        let errors: Vec<String> = validator
            .iter_errors(document)
            .map(|error| error.to_string())
            .collect();
        assert!(errors.is_empty(), "{what} does not validate: {errors:?}");
    }
    // And the schema refuses what the reader refuses: a name unknown, a value out of bounds.
    assert!(!validator.is_valid(&json!({"format": FORMAT, "values": {"probe.cuont": 1}})));
    assert!(!validator.is_valid(&json!({"format": FORMAT, "values": {"probe.count": 100}})));
}

#[test]
fn development_settings_absent_from_production() {
    let note = "probe.note";
    let development = registry(HostProfile::Development, true);
    assert!(matches!(
        development.decl_index().lookup(note),
        Lookup::Found { .. }
    ));
    let catalog = SettingsCatalog::freeze(&development);
    assert!(schema(&catalog)["$defs"].get(note).is_some());
    let shipped = registry(HostProfile::ShippedGame, true);
    assert!(matches!(shipped.decl_index().lookup(note), Lookup::Unknown));
    let shipped = schema(&SettingsCatalog::freeze(&shipped));
    assert!(shipped["$defs"].get(note).is_none());
    assert!(
        shipped["properties"]["values"]["properties"]
            .get(note)
            .is_none()
    );
    // The other settings of the set are there.
    assert!(shipped["$defs"].get("probe.count").is_some());
}

#[test]
fn two_setting_sets_pass_the_domain_check() {
    let registry = registry(HostProfile::Development, false);
    let index = registry.decl_index();
    // The set of the registry itself and the two sets of the files and the profiles: domain
    // `setting`, and `setting.user`, taken by the module `setting` at the freeze.
    for name in [
        t3dd_settings::RegistrySettings::MAX_TEXT_BYTES_NAME,
        t3dd_settings::commands::FileSettings::FILE_MAX_DEPTH_NAME,
        t3dd_settings::commands::FileSettings::USER_SAVE_DELAY_MS_NAME,
        t3dd_settings::commands::UserSettings::FOLLOW_PLATFORM_NAME,
    ] {
        let Lookup::Found { key, .. } = index.lookup(name) else {
            panic!("{name} is declared");
        };
        assert_eq!(index.module(key), Some(SETTING_MODULE));
    }
    // Declared twice, a set is refused for its names, never taken twice.
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    assert!(declare_sets(&mut builder).is_ok());
    assert!(declare_sets(&mut builder).is_err());
}

#[test]
fn schema_file_writes_the_catalogue() {
    use t3dd_settings::commands::{FileSettings, schema_file};

    let catalog = SettingsCatalog::freeze(&registry(HostProfile::Development, false));
    // At the path of `setting.schema_path` by default.
    let default_path = FileSettings::default().schema_path;
    let Ok(file) = schema_file(&catalog, &default_path) else {
        panic!("the schema has a place in the project");
    };
    assert_eq!(&*file.path.relative, default_path);
    assert_eq!(file.path.root, t3dd_command::StorageRoot::Project);
    assert_eq!(file.bytes, &*catalog.schema().full);
    assert_eq!(file.fingerprint, catalog.schema().fingerprint);
    let Ok(elsewhere) = schema_file(&catalog, "tools/settings.schema.json") else {
        panic!("a path of the project is taken");
    };
    assert_eq!(elsewhere.path.relative, "tools/settings.schema.json");
    // A path out of the project is an argument refused, as by every command that takes one.
    let Err(outside) = schema_file(&catalog, "../outside.json") else {
        panic!("a path out of the project is refused");
    };
    assert_eq!(
        (outside.code().to_string(), outside.to_string()),
        (
            t3dd_command::codes::INVALID_ARGUMENTS.to_string(),
            String::from("../outside.json: not a path in the project")
        )
    );
}

#[test]
fn every_setting_of_the_schema_has_its_texts() {
    let catalog = SettingsCatalog::freeze(&registry(HostProfile::Development, true));
    let schema = schema(&catalog);
    let Some(defs) = schema.get("$defs").and_then(Value::as_object) else {
        panic!("the schema has its definitions");
    };
    let mut missing = Vec::new();
    for (name, setting) in defs {
        if name.starts_with("profile:") {
            continue;
        }
        let description = setting.get("description").and_then(Value::as_str);
        if description.is_none_or(|text| text.trim().is_empty()) {
            missing.push(format!("{name}: no description"));
        }
        // A number, a rate, a setting per key of numbers: its unit, on the setting.
        let inner = setting
            .get("anyOf")
            .and_then(Value::as_array)
            .and_then(|choices| choices.first())
            .filter(|_| setting.get("x-t3dd-default") == Some(&json!("auto")))
            .unwrap_or(setting);
        // A number alone, optional (`anyOf [number, null]`) or in a list, or a rate.
        let numeric_type = |schema: &Value| {
            matches!(
                schema.get("type").and_then(Value::as_str),
                Some("integer" | "number")
            ) || schema.get("x-t3dd-kind").and_then(Value::as_str) == Some("rate")
        };
        let numeric = numeric_type(inner)
            || inner
                .get("anyOf")
                .and_then(Value::as_array)
                .is_some_and(|choices| choices.iter().any(numeric_type))
            || inner.get("items").is_some_and(numeric_type);
        let unit = setting
            .get("x-t3dd-unit")
            .or_else(|| inner.get("x-t3dd-unit"));
        if numeric && unit.is_none() {
            missing.push(format!("{name}: no unit"));
        }
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));
    // A rate and a setting per key keep theirs.
    assert_eq!(defs["probe.rate"]["x-t3dd-unit"], json!("Hz"));
    assert_eq!(defs["probe.pace"]["x-t3dd-unit"], json!("Hz"));
    assert_eq!(
        defs["probe.pace"]["description"],
        json!("A pace, always given.")
    );
    assert_eq!(defs["probe.level.sun"]["x-t3dd-unit"], json!("none"));
    assert_eq!(
        defs["probe.level.sun"]["description"],
        json!("A level per kind.")
    );
}

#[test]
fn short_description_keeps_its_abbreviations() {
    let catalog = SettingsCatalog::freeze(&registry(HostProfile::Development, true));
    let index: Value = match serde_json::from_slice(&catalog.schema().index) {
        Ok(index) => index,
        Err(error) => panic!("the index is JSON: {error}"),
    };
    assert_eq!(
        index["$defs"]["probe.offset"]["description"],
        json!("A signed offset, e.g. a lag of the start.")
    );
    assert_eq!(
        schema(&catalog)["$defs"]["probe.offset"]["description"],
        json!("A signed offset, e.g. a lag of the start. It moves every step.")
    );
}

#[test]
fn schema_has_its_domains_and_selectors() {
    let catalog = SettingsCatalog::freeze(&registry(HostProfile::Development, true));
    let schema = schema(&catalog);
    let probe = &schema["x-t3dd-domains"]["probe"];
    assert_eq!(probe["groups"], json!(["probe_level"]));
    assert!(
        probe["settings"]
            .as_array()
            .is_some_and(|settings| settings.contains(&json!("probe.count")))
    );
    assert_eq!(
        schema["x-t3dd-domains"]["setting.user"]["settings"],
        json!([t3dd_settings::commands::UserSettings::FOLLOW_PLATFORM_NAME])
    );
    assert_eq!(
        schema["x-t3dd-selectors"],
        json!([{"name": "probe.extra", "free": "probe_extra"}])
    );
    // What each profile writes is read at S2, never frozen in the schema.
    assert!(
        schema["$defs"]["profile:probe.extra"]
            .get("x-t3dd-profiles")
            .is_none()
    );
    assert!(schema.get("x-t3dd-profiles").is_none());
}

/// A value per key out of its bounds in `[limits]` is refused at the reading, at its place,
/// as the schema refuses it; the key after it is read as it is, and a limit on a setting that
/// is not a number is refused.
#[cfg(feature = "author-files")]
#[test]
fn limit_of_a_key_is_bounded_at_the_reading() {
    let registry = registry(HostProfile::Development, true);
    let Some(parsed) = limits_file(
        &registry,
        &[
            ("probe.level.sun", String::from("7")),
            ("probe.level.spot", String::from("2")),
            ("probe.enabled", String::from("true")),
        ],
    ) else {
        panic!("this build reads the files of the author");
    };
    let refused: Vec<(t3dd_base::ErrorCode, u32)> = parsed
        .errors
        .iter()
        .map(|error| (error.code, error.at.line))
        .collect();
    assert_eq!(
        refused,
        [
            (t3dd_settings::codes::OUT_OF_RANGE, 4),
            (t3dd_settings::codes::WRONG_TYPE, 6)
        ]
    );
    let index = registry.decl_index();
    let kept: Vec<&str> = parsed
        .limits
        .iter()
        .map(|limit| index.name(limit.key))
        .collect();
    assert_eq!(kept, ["probe.level.spot"]);
}

/// In the file of the player too, a value per key refused leaves the keys after it read.
#[test]
fn key_refused_keeps_the_keys_after_it() {
    let registry = registry(HostProfile::Development, true);
    let text = json!({
        "format": FORMAT,
        "values": {"probe.level.sun": 9, "probe.level.spot": 3}
    })
    .to_string();
    let (parsed, _) = parse_player_file(
        &text,
        FileOrigin {
            layer: FileLayer::Session,
            path: Box::from("session.json"),
            content: ContentHash::of(text.as_bytes()),
        },
        registry.decl_index(),
        registry.registry_settings(),
        &FileLimits::default(),
    );
    assert_eq!(parsed.errors.len(), 1, "{:?}", parsed.errors);
    let index = registry.decl_index();
    let kept: Vec<(&str, &t3dd_settings::EntryValue)> = parsed
        .values
        .iter()
        .map(|entry| (index.name(entry.key), &entry.value))
        .collect();
    assert_eq!(
        kept,
        [(
            "probe.level.spot",
            &t3dd_settings::EntryValue::Value(SettingValue::Unsigned(3))
        )]
    );
}

#[test]
fn a_name_key_goes_round_and_refuses_what_is_no_key() {
    // Its default is a constant, read as the constant of the declaration.
    assert_eq!(ProbeSettings::STAGE_DEFAULT, LEAD_STAGE);
    let registry = registry(HostProfile::Development, true);
    let index = registry.decl_index();
    let side = name_key("side_b");
    // By a file of the player, in JSON: a text, read back as the key, kept in place.
    let parsed = player_file_of(
        &registry,
        "probe.stage",
        &json!("side_b"),
        false,
        FileLayer::User,
    );
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let [entry] = parsed.values.as_slice() else {
        panic!("one value: {:?}", parsed.values);
    };
    assert_eq!(
        entry.value,
        t3dd_settings::EntryValue::Value(t3dd_settings::SettingType::to_value(&side))
    );
    // By a file of the author, in TOML, the same.
    let text = format!("format = \"{FORMAT}\"\n\n[values]\n\"probe.stage\" = \"side_b\"\n");
    if let Some(parsed) = project_file(&text, probe_origin(FileLayer::Project), &registry) {
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        assert_eq!(parsed.values.len(), 1);
        assert_eq!(parsed.values[0].value, entry.value);
    }
    // A text too long for a key, or not of its form: refused as of a wrong type, the answer
    // saying the form of a key.
    let long = "a".repeat(t3dd_base::NAME_KEY_MAX_BYTES + 1);
    for wrong in [long.as_str(), "Side", "side-b", "2side", ""] {
        let parsed = player_file_of(
            &registry,
            "probe.stage",
            &json!(wrong),
            false,
            FileLayer::User,
        );
        let [error] = parsed.errors.as_slice() else {
            panic!("{wrong:?}: one refusal: {:?}", parsed.errors);
        };
        assert_eq!(error.code, t3dd_settings::codes::WRONG_TYPE, "{wrong:?}");
        assert!(
            error.message.contains("a name key"),
            "{wrong:?}: {}",
            error.message
        );
    }
    // Written as on the command line, as a command writes it: the same refusal.
    let read = t3dd_settings::file::read_command_line(
        &["--set=probe.stage=Side"],
        index,
        registry.registry_settings(),
    );
    let error = one_refusal(&read.errors);
    assert_eq!(error.code, t3dd_settings::codes::WRONG_TYPE);
    assert!(error.message.contains("a name key"), "{}", error.message);
    // The schema and the manual know it as a key.
    let catalog = SettingsCatalog::freeze(&registry);
    let page = t3dd_settings::commands::settings_manual(&catalog);
    assert!(page.contains("| `probe.stage` | name key |"), "{page}");
}

#[test]
fn auto_refused_for_an_optional_text_is_a_text_refused() {
    // For an optional text, `auto` is a text: refused here for its length, the refusal says nothing
    // of an empty value
    // (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    // point 48 (d)).
    let registry = registry(HostProfile::Development, true);
    let parsed = player_file_of(
        &registry,
        "probe.motto",
        &json!("auto"),
        false,
        FileLayer::Session,
    );
    let error = one_refusal(&parsed.errors);
    // The refusal of its length: `auto` is shorter than the motto admits.
    assert_eq!(error.code, t3dd_settings::codes::OUT_OF_RANGE, "{error:?}");
    assert!(
        error.message.contains("shorter than the field admits"),
        "{}",
        error.message
    );
    assert!(!error.message.contains("empty value"), "{}", error.message);
}

/// The calls of the rule of `counted.value`.
static COUNTED_RULES: AtomicUsize = AtomicUsize::new(0);

/// A rule that counts its calls.
fn counted_rule(_view: &FactView<'_>) -> SettingValue {
    COUNTED_RULES.fetch_add(1, Ordering::Relaxed);
    SettingValue::Unsigned(1)
}

/// A setting whose rule counts what reads it: what the coverage of the declarations would
/// derive again.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "counted.settings", version = 1, default)]
#[settings(domain = "counted", group = none)]
pub struct CountedSettings {
    /// A rule that counts.
    #[reflect(range(0..=8), unit = "none")]
    #[setting(default = derived(counted_rule, reads = [t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES]),
              origin = "fact: memory.allowed_bytes", sources = "project, session",
              writer = author)]
    pub value: u32,
}

#[test]
fn no_host_computes_the_coverage_at_its_start() {
    // A server, the CI, a bench (a host without a screen): its catalogue and its search are
    // frozen without the coverage of the declarations, which `setting.coverage.check` computes when
    // called
    // (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    // point 48 (a)).
    for profile in HostProfile::ALL {
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, profile);
        if let Err(error) = declare_sets(&mut builder) {
            panic!("the sets of the files are taken: {error}");
        }
        if let Err(error) = builder.add_set(ModuleName("counted"), CountedSettings::DECL) {
            panic!("the counted set is taken: {error}");
        }
        let registry = freeze(builder);
        let before = COUNTED_RULES.load(Ordering::Relaxed);
        let catalog = SettingsCatalog::freeze(&registry);
        let _search = t3dd_settings::commands::SettingsSearch::freeze(
            &registry,
            &catalog,
            &t3dd_command::settings::SearchSettings::default(),
        );
        assert_eq!(
            COUNTED_RULES.load(Ordering::Relaxed),
            before,
            "{}",
            profile.as_str()
        );
    }
}

#[test]
fn auto_refused_for_an_optional_setting_says_the_empty_value() {
    // `probe.rate` is optional, its default no rule: `auto` is refused, and the refusal says
    // how its empty value is written, in a file of the author and in JSON.
    let registry = registry(HostProfile::Development, true);
    let hint = "its empty value is written `{}` in a file of the author, `null` in JSON";
    let parsed = player_file_of(
        &registry,
        "probe.rate",
        &json!("auto"),
        false,
        FileLayer::Session,
    );
    let error = one_refusal(&parsed.errors);
    assert!(error.message.contains(hint), "{}", error.message);
    let text = format!("format = \"{FORMAT}\"\n\n[values]\n\"probe.rate\" = \"auto\"\n");
    if let Some(parsed) = project_file(&text, probe_origin(FileLayer::Project), &registry) {
        let error = one_refusal(&parsed.errors);
        assert!(error.message.contains(hint), "{}", error.message);
    }
    // A setting that is not optional says nothing of an empty value.
    let read = t3dd_settings::file::read_command_line(
        &["--set=probe.pace=auto"],
        registry.decl_index(),
        registry.registry_settings(),
    );
    let error = one_refusal(&read.errors);
    assert!(!error.message.contains(hint), "{}", error.message);
}

/// The page of the manual names no document of work: a default taken from the web engine, or
/// measured, says so in words a person reads.
#[test]
fn manual_names_no_document_of_work() {
    let catalog = SettingsCatalog::freeze(&registry(HostProfile::Development, true));
    let page = t3dd_settings::commands::settings_manual(&catalog);
    assert!(
        !page.contains("docs/") && !page.contains("bench/"),
        "a path in the manual:\n{page}"
    );
    // Nor does the schema, written into the project of the author.
    let full = String::from_utf8_lossy(&catalog.schema().full);
    assert!(
        !full.contains("docs/") && !full.contains("bench/"),
        "a path in the schema"
    );
    assert!(page.contains(
        "`probe.distance`: A distance. Why this default: the value the browser version of the \
         engine runs with."
    ));
    // A reason that names a document of work gives way to a sentence for a person.
    assert!(
        page.contains("`probe.count`: A count. Why this default: a reasoned choice."),
        "{page}"
    );
}

/// A file of a project names settings of its own modules: those of a module this registry does
/// not hold are left aside, the others checked.
#[test]
fn shipped_file_is_checked_on_the_names_of_this_registry() {
    let registry = registry_knowing(ABSENT_FRAME, HostProfile::Development, true);
    let document = json!({
        "format": FORMAT,
        "values": {"frame.output.rate_hz": 60, "probe.count": 12},
        "profiles": {"probe_extra": {"probe_extra": {"frame.output.rate_hz": 30, "extends": "base"}}}
    });
    let kept = known_names_only(document, registry.decl_index(), PROJECT_FILE);
    assert_eq!(
        kept,
        json!({
            "format": FORMAT,
            "values": {"probe.count": 12},
            "profiles": {"probe_extra": {"probe_extra": {"extends": "base"}}}
        })
    );
}

/// A name a domain of the registry does not know is a fault of the file: the test fails, and
/// names it.
#[test]
#[should_panic(expected = "settings/project.toml: `setting.strict_file` is no setting")]
fn shipped_file_with_a_typo_fails() {
    let registry = registry_knowing(ABSENT_FRAME, HostProfile::Development, true);
    let document = json!({"format": FORMAT, "values": {"setting.strict_file": true}});
    let _ = known_names_only(document, registry.decl_index(), PROJECT_FILE);
}

#[test]
fn the_names_of_profiles_and_platforms_say_their_grammar_and_length() {
    let registry = registry(HostProfile::Development, true);
    let schema = schema(&SettingsCatalog::freeze(&registry));
    let validator = match jsonschema::validator_for(&schema) {
        Ok(validator) => validator,
        Err(error) => panic!("the schema is a schema: {error}"),
    };
    let long = "a".repeat(t3dd_base::NAME_KEY_MAX_BYTES + 1);
    let fits = "a".repeat(t3dd_base::NAME_KEY_MAX_BYTES);
    let order =
        |name: &str| json!({"format": t3dd_settings::file::FORMAT, "platforms": {"order": [name]}});
    assert!(validator.is_valid(&order(&fits)));
    assert!(!validator.is_valid(&order(&long)));
    assert!(!validator.is_valid(&order("Big")));
}
