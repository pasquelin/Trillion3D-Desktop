//! The derivations `Settings` and `SettingChoice`, compiled against the registry: a set
//! declared by the derivation is taken, frozen, read, written and published like a set
//! written by hand; its default is the one written in its attribute.

use t3dd_base::{ColorSpace, HostKind, HostProfile, ModuleName, NameKey, Rate, TrackId};
use t3dd_collections::ContentHash;
use t3dd_math::Vec3;
use t3dd_reflect::{Reflect, Reflected};
use t3dd_settings::{
    Address, BoundTexts, DefaultContext, DefaultRule, EntryValue, FactSet, FactValue, FactView,
    FieldIndex, FileLayer, FileOrigin, FilePosition, GroupName, KeyedSetting, Lookup, MachineRule,
    OnlyIn, ParsedSettingsFile, Scope, SettingChoice, SettingList, SettingSetValue, SettingType,
    SettingValue, Settings, SettingsBuilder, SettingsRegistry, Source, Writer,
};

/// What a shadow looks like at its edge.
#[derive(Clone, Copy, PartialEq, Eq, Debug, SettingChoice, Reflect)]
#[reflect(name = "shadow.edge_filter")]
pub enum EdgeFilter {
    /// Hard edges.
    Hard,
    /// Soft edges, filtered.
    SoftFiltered,
    /// Edges that widen with the distance to the occluder.
    Contact,
}

/// The edge of the atlas: one pixel per mebibyte the process may use; 2048 when the machine
/// does not say.
fn atlas_edge_rule(view: &FactView<'_>) -> SettingValue {
    const MIB: u64 = 1 << 20;
    SettingValue::Unsigned(
        view.unsigned("memory.allowed_bytes")
            .map_or(2_048, |bytes| (bytes / MIB).clamp(256, 16_384)),
    )
}

/// Shadow settings, every form a declaration takes.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shadow.settings", version = 1, default)]
#[settings(domain = "shadow", group = "shadow_budget")]
pub struct ShadowSettings {
    /// Edge length of the shadow atlas: a rule on the memory the process may use.
    #[reflect(range(256..=16384), unit = "px")]
    #[setting(default = derived(atlas_edge_rule, reads = ["memory.allowed_bytes"]),
              origin = "fact: memory.allowed_bytes", sources = "project, platform, user, session",
              writer = player,
              takes_effect = reload(module, reason = "the atlas is allocated when the module starts"))]
    pub atlas_size: u32,

    /// Cascades of the directional light, per world.
    #[reflect(range(1..=8), unit = "count(cascades)")]
    #[setting(default = 4, machine = none,
              origin = "reasoning: a visual choice, not a capacity",
              scope = track, sources = "project, platform, scene, user, session", writer = player)]
    pub cascades: u8,

    /// How far the light goes, by host.
    #[reflect(range(1.0..=10000.0), unit = "m")]
    #[setting(default = by_host(development = 250.0, shipped = 120.0), machine = none,
              origin = "reasoning: a tool sees farther than a player needs",
              sources = "project, session", writer = author, group = none)]
    pub distance: f32,

    /// The filter of the edges.
    #[setting(default = EdgeFilter::SoftFiltered, machine = none,
              origin = "reasoning: soft edges read best", sources = "project, user", writer = player)]
    pub edge_filter: EdgeFilter,

    /// The rate the atlas refreshes at, or none for every image.
    #[reflect(unit = "Hz")]
    #[setting(default = None, machine = none, origin = "reasoning: every image by default",
              sources = "project, session", writer = author)]
    pub refresh_rate: Option<Rate>,

    /// The splits of the cascades, in parts of the far plane.
    #[reflect(range(0.0..=1.0), length(0..=8), unit = "ratio")]
    #[setting(default = SettingList::of(&[0.1_f32, 0.3, 0.6]), machine = none,
              origin = "reasoning: a common split", sources = "project", writer = author)]
    pub splits: SettingList<f32>,

    /// The label of the atlas in the tools.
    #[reflect(length(1..=32))]
    #[setting(default = String::from("atlas"), machine = none, origin = "reasoning: a name",
              sources = "project", writer = author, only_in = development)]
    pub label: String,

    /// The tint of the shadow, in linear values.
    #[reflect(range(0.0..=1.0), unit = "none")]
    #[setting(default = Vec3::new(0.0, 0.0, 0.0), machine = none, origin = "reasoning: black",
              sources = "project", writer = author)]
    pub tint: Vec3,

    /// The space the tint is written in.
    #[setting(default = ColorSpace::KNOWN[0], machine = none,
              origin = "reasoning: the first known space", sources = "project", writer = author)]
    pub tint_space: ColorSpace,

    /// The bias of each light kind.
    #[reflect(range(0..=16), unit = "none")]
    #[setting(default = by_host(development = 3, shipped = 2), machine = none,
              origin = "reasoning: a test", sources = "project, session", writer = author,
              keys = "light_kinds", renamed_from = ["shadow.former_bias.*"])]
    pub bias: KeyedSetting<u8>,

    /// Whether the light's step changes the world.
    #[setting(default = false, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene", writer = author, simulation)]
    pub steps_world: bool,
}

/// The keys of `light_kinds`.
fn light_kinds() -> [NameKey; 2] {
    ["sun", "spot"].map(|text| match NameKey::new(text) {
        Ok(key) => key,
        Err(error) => panic!("{text} is a key: {error:?}"),
    })
}

/// A registry of `profile` with the shadow settings, and `facts`.
fn registry(profile: HostProfile, facts: FactSet) -> SettingsRegistry {
    registry_of(("shadow", ShadowSettings::DECL), profile, facts)
}

/// A registry of `profile` with the derived set `set` of `module`, and `facts`.
fn registry_of(
    (module, set): (&'static str, &'static t3dd_settings::SettingSetDecl),
    profile: HostProfile,
    facts: FactSet,
) -> SettingsRegistry {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, profile);
    builder.declare_keys(
        "light_kinds",
        &light_kinds().map(t3dd_settings::DeclaredKey::from),
    );
    if let Err(error) = builder.add_set(ModuleName(module), set) {
        panic!("the derived set is taken: {error}");
    }
    builder.add_facts(facts);
    match builder.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the registry freezes: {error}"),
    }
}

/// A registry of a development host with the shadow settings and a project file that sets
/// `values`, each by the name written.
fn registry_with_file(values: &[(&str, SettingValue)]) -> SettingsRegistry {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    builder.declare_keys(
        "light_kinds",
        &light_kinds().map(t3dd_settings::DeclaredKey::from),
    );
    if let Err(error) = builder.add_set(ModuleName("shadow"), ShadowSettings::DECL) {
        panic!("the derived set is taken: {error}");
    }
    let path = "settings/project.toml";
    let mut parsed = ParsedSettingsFile::new(FileOrigin {
        layer: FileLayer::Project,
        path: Box::from(path),
        content: ContentHash::of(path.as_bytes()),
    });
    for (line, (name, value)) in (1..).zip(values) {
        parsed.push_value(
            builder.decl_index(),
            name,
            EntryValue::Value(value.clone()),
            FilePosition { line, column: 1 },
        );
    }
    builder.add_source_file(parsed);
    match builder.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the registry freezes: {error}"),
    }
}

/// The effective common value of `name`.
fn value(registry: &SettingsRegistry, name: &str) -> SettingValue {
    let Lookup::Found { key, .. } = registry.decl_index().lookup(name) else {
        panic!("{name} is declared");
    };
    match registry.effective(key, Address::Common) {
        Some(value) => value.clone(),
        None => panic!("{name} has a value"),
    }
}

#[test]
fn derived_declaration_reads_as_written() {
    let decl = ShadowSettings::DECL;
    assert_eq!(decl.domain, "shadow");
    assert_eq!(decl.type_name, "shadow.settings");
    assert_eq!(decl.group, GroupName::Named("shadow_budget"));
    assert_eq!(decl.settings.len(), 11);
    let atlas = &decl.settings[0];
    assert_eq!(atlas.name, "shadow.atlas_size");
    assert_eq!(atlas.path, [0]);
    assert!(matches!(
        atlas.default,
        DefaultRule::Derived {
            reads: ["memory.allowed_bytes"],
            ..
        }
    ));
    assert_eq!(atlas.machine, MachineRule::Unstated);
    assert_eq!(atlas.writer, Writer::Player);
    assert!(atlas.sources.contains(Source::User) && !atlas.sources.contains(Source::Scene));
    let cascades = ShadowSettings::CASCADES.decl().map(|setting| setting.name);
    assert_eq!(cascades, Some("shadow.cascades"));
    assert_eq!(decl.settings[1].scope, Scope::Track);
    assert_eq!(decl.group_of(FieldIndex(2)), GroupName::None);
    assert_eq!(decl.settings[6].only_in, OnlyIn::Development);
    assert_eq!(decl.settings[9].name, "shadow.bias.*");
    assert_eq!(decl.settings[9].keys, Some("light_kinds"));
    assert!(decl.settings[10].simulation);
    // The constants of the fields point at the one static.
    assert!(core::ptr::eq(
        ShadowSettings::TINT.set,
        ShadowSettings::DECL
    ));
    assert_eq!(ShadowSettings::TINT.field, FieldIndex(7));
    // The reflection takes the `Default` the derivation writes.
    assert!(ShadowSettings::starting().is_some());
    assert!(ShadowSettings::TYPE_DESC.default_value.is_some());
}

/// The greatest bias of a light kind, named by a bound of another type than the field: the
/// constant of the bounds reads it.
const MOST_BIAS: u8 = 16;

/// The longest name of a glow, named by a bound of a length.
const MOST_LABEL_BYTES: u32 = 24;

/// A set whose defaults and bounds the code reads outside the registry.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "glow.settings", version = 1, default)]
#[settings(domain = "glow", group = none)]
pub struct GlowSettings {
    /// The passes of the glow.
    #[reflect(range(1..=8), unit = "count(passes)")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test",
              sources = "project", writer = author)]
    pub passes: u32,

    /// The strength of the glow, bounded by integers written for a float.
    #[reflect(range(0..=2), unit = "ratio")]
    #[setting(default = 1.0 / 2.0, machine = none, origin = "reasoning: a test",
              sources = "project", writer = author)]
    pub strength: f32,

    /// The bias of each light kind, its greatest bound named.
    #[reflect(range(-1..=MOST_BIAS), unit = "none")]
    #[setting(default = MOST_BIAS as i16, machine = none, origin = "reasoning: a test",
              sources = "project", writer = author, keys = "light_kinds")]
    pub bias: KeyedSetting<i16>,

    /// The passes of the glow per light, or none: as many as the glow.
    #[reflect(range(1..=8), unit = "count(passes)")]
    #[setting(default = Some(2), machine = none, origin = "reasoning: a test",
              sources = "project", writer = author)]
    pub light_passes: Option<u8>,

    /// The name of the glow: a default a constant may not hold.
    #[reflect(length(1..=MOST_LABEL_BYTES))]
    #[setting(default = String::from("glow"), machine = none, origin = "reasoning: a test",
              sources = "project", writer = author)]
    pub label: String,
}

/// Bounds at the end of their type and an optional default of an operator: constants that
/// compiled before the checks of the derivation, and still do (`docs/design/reglages.md`,
/// amendment 19, point 48 (b)).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "tilt.settings", version = 1, default)]
#[settings(domain = "tilt", group = none)]
pub struct TiltSettings {
    /// The whole width of a byte.
    #[reflect(range(-128..=127), unit = "none")]
    #[setting(default = 0, machine = none, origin = "reasoning: a test",
              sources = "project", writer = author)]
    pub tilt: i8,
    /// A lean, or none.
    #[reflect(range(-8..=8), unit = "none")]
    #[setting(default = Some(-4), machine = none, origin = "reasoning: a test",
              sources = "project", writer = author)]
    pub lean: Option<i16>,
}

/// Bounds written with the suffix of their type: numbers, as the reflection reads them.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "suffix.settings", version = 1, default)]
#[settings(domain = "suffix", group = none)]
pub struct SuffixSettings {
    /// A count.
    #[reflect(range(0u64..=8u64), unit = "none")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test",
              sources = "project", writer = author)]
    pub count: u32,
    /// A scale.
    #[reflect(range(0.5f64..=2.0f64), unit = "ratio")]
    #[setting(default = 1.0, machine = none, origin = "reasoning: a test",
              sources = "project", writer = author)]
    pub scale: f32,
    /// A label.
    #[reflect(length(0u64..=8u64))]
    #[setting(default = String::new(), machine = none, origin = "reasoning: a test",
              sources = "project", writer = author)]
    pub label: String,
}

#[test]
fn a_bound_written_with_its_suffix_compiles_as_a_number() {
    // `docs/design/reglages.md`, amendment 19, point 55 (c).
    assert_eq!(SuffixSettings::COUNT_RANGE, 0..=8);
    assert_eq!(SuffixSettings::SCALE_RANGE, 0.5..=2.0);
    assert_eq!(SuffixSettings::LABEL_LENGTH, 0..=8);
}

#[test]
fn constants_at_the_end_of_their_type_and_of_an_optional_operator_stay() {
    assert_eq!(TiltSettings::TILT_RANGE, i8::MIN..=i8::MAX);
    assert_eq!(TiltSettings::LEAN_DEFAULT, Some(-4));
}

#[test]
fn constants_hold_the_defaults_and_bounds_as_declared() {
    // The defaults and the bounds read outside the registry, never copied.
    assert_eq!(GlowSettings::PASSES_DEFAULT, 4);
    assert_eq!(GlowSettings::PASSES_RANGE, 1..=8);
    // The bounds of a length: of a text, a number or a named constant; of a list.
    assert_eq!(GlowSettings::LABEL_LENGTH, 1..=MOST_LABEL_BYTES);
    assert_eq!(ShadowSettings::LABEL_LENGTH, 1..=32);
    assert_eq!(ShadowSettings::SPLITS_LENGTH, 0..=8);
    assert_eq!(ShadowSettings::SPLITS_RANGE, 0.0..=1.0);
    let label = GlowSettings::TYPE_DESC
        .fields
        .iter()
        .find(|field| field.name == "label")
        .and_then(|field| field.length);
    assert_eq!(
        label.map(|length| length.min..=length.max),
        Some(GlowSettings::LABEL_LENGTH)
    );
    assert_eq!(GlowSettings::STRENGTH_DEFAULT, 0.5);
    assert_eq!(GlowSettings::STRENGTH_RANGE, 0.0..=2.0);
    assert_eq!(GlowSettings::BIAS_DEFAULT, 16);
    assert_eq!(GlowSettings::BIAS_RANGE, -1..=16);
    assert_eq!(GlowSettings::LIGHT_PASSES_DEFAULT, Some(2));
    assert_eq!(GlowSettings::LIGHT_PASSES_RANGE, 1..=8);
    assert_eq!(ShadowSettings::CASCADES_RANGE, 1..=8);
    assert_eq!(
        ShadowSettings::EDGE_FILTER_DEFAULT,
        EdgeFilter::SoftFiltered
    );
    assert_eq!(ShadowSettings::TINT_SPACE_DEFAULT, ColorSpace::KNOWN[0]);
    // They are those the registry checks and starts from.
    let set = GlowSettings::default();
    assert_eq!(set.passes, GlowSettings::PASSES_DEFAULT);
    assert_eq!(*set.bias.default_value(), GlowSettings::BIAS_DEFAULT);
    let Some(range) = GlowSettings::TYPE_DESC.fields[0].range else {
        panic!("the passes are bounded");
    };
    assert_eq!(
        range,
        t3dd_reflect::NumericRange::Unsigned {
            min: u64::from(*GlowSettings::PASSES_RANGE.start()),
            max: u64::from(*GlowSettings::PASSES_RANGE.end()),
        }
    );
}

#[test]
fn declaration_keeps_the_texts_of_its_expressions() {
    let texts = GlowSettings::DECL_TEXTS;
    assert_eq!(texts.len(), GlowSettings::DECL.settings.len());
    assert_eq!(texts[0].default, ["4"]);
    assert_eq!(
        texts[0].range,
        Some(BoundTexts {
            least: "1",
            greatest: "8"
        })
    );
    assert_eq!(texts[0].length, None);
    assert_eq!(texts[1].default, ["1.0/2.0"]);
    assert_eq!(
        texts[2].range,
        Some(BoundTexts {
            least: "-1",
            greatest: "MOST_BIAS"
        })
    );
    assert_eq!(texts[2].default, ["MOST_BIAS as i16"]);
    assert_eq!(texts[3].default, ["Some(2)"]);
    assert_eq!(texts[4].default, ["String::from(\"glow\")"]);
    assert_eq!(
        texts[4].length,
        Some(BoundTexts {
            least: "1",
            greatest: "MOST_LABEL_BYTES"
        })
    );
    // A default by host keeps both values, a derived one none.
    let shadow = ShadowSettings::DECL_TEXTS;
    assert_eq!(shadow[2].default, ["250.0", "120.0"]);
    assert!(shadow[0].default.is_empty());
    // The registry reaches them through the set: the texts of the declaration themselves, one
    // static, never a copy.
    assert!(core::ptr::eq(
        GlowSettings::default().texts(),
        GlowSettings::DECL_TEXTS
    ));
}

#[test]
fn the_coverage_names_a_constant_taken_in_an_expression() {
    // `MOST_BIAS as i16` names `MOST_BIAS` for its default, and `MOST_LABEL_BYTES` bounds the
    // label: the coverage lists both, for the join of the check of the values in code.
    let registry = registry_of(
        ("glow", GlowSettings::DECL),
        HostProfile::Development,
        FactSet::new(),
    );
    let coverage = t3dd_settings::commands::SettingsSearch::coverage_of(&registry);
    for named in [
        "glow.bias.* (default) <- MOST_BIAS",
        "glow.bias.* (bound) <- MOST_BIAS",
        "glow.label (bound) <- MOST_LABEL_BYTES",
    ] {
        assert!(
            coverage.named_constants.iter().any(|row| row == named),
            "{named}: {:?}",
            coverage.named_constants
        );
    }
}

#[test]
fn default_exists_once() {
    // The default the registry starts from is the `Default` of the set, for the host.
    let development = ShadowSettings::default();
    assert_eq!(development.cascades, 4);
    assert_eq!(development.distance, 250.0);
    assert_eq!(development.edge_filter, EdgeFilter::SoftFiltered);
    assert_eq!(development.refresh_rate, None);
    assert_eq!(development.label, "atlas");
    assert_eq!(*development.bias.default_value(), 3);
    // A derived default starts as its rule on a machine that tells nothing.
    assert_eq!(development.atlas_size, 2_048);
    let shipped = (ShadowSettings::DECL.new_default)(&DefaultContext {
        host: HostKind::Game,
        profile: HostProfile::ShippedGame,
    });
    assert_eq!(shipped.read(FieldIndex(2)), SettingValue::Float(120.0));
    assert_eq!(
        shipped.read_keyed(FieldIndex(9), 0),
        SettingValue::Unsigned(2)
    );
    // The registry resolves to it, per host, and the rule follows the facts.
    let facts = FactSet::new().with("memory.allowed_bytes", FactValue::Unsigned(4_096 << 20));
    let development_registry = registry(HostProfile::Development, facts);
    assert_eq!(
        value(&development_registry, "shadow.cascades"),
        SettingValue::Unsigned(4)
    );
    assert_eq!(
        value(&development_registry, "shadow.distance"),
        SettingValue::Float(250.0)
    );
    assert_eq!(
        value(&development_registry, "shadow.atlas_size"),
        SettingValue::Unsigned(4_096)
    );
    assert_eq!(
        value(&development_registry, "shadow.bias.spot"),
        SettingValue::Unsigned(3)
    );
    // A shipped game's registry, on a machine that tells nothing.
    let shipped_registry = registry(HostProfile::ShippedGame, FactSet::new());
    assert_eq!(
        value(&shipped_registry, "shadow.distance"),
        SettingValue::Float(120.0)
    );
    assert_eq!(
        value(&shipped_registry, "shadow.bias.sun"),
        SettingValue::Unsigned(2)
    );
}

#[test]
fn derived_set_reads_writes_and_swaps_by_rank() {
    let mut set = ShadowSettings::default();
    assert_eq!(set.read(FieldIndex(3)), SettingValue::Choice(1));
    assert!(set.write(FieldIndex(3), &SettingValue::Choice(2)).is_ok());
    assert_eq!(set.edge_filter, EdgeFilter::Contact);
    assert!(set.write(FieldIndex(3), &SettingValue::Choice(3)).is_err());
    assert!(set.write(FieldIndex(1), &SettingValue::Float(1.0)).is_err());
    assert_eq!(set.cascades, 4);
    let mut label = SettingValue::Text("lit".into());
    assert!(set.swap(FieldIndex(6), &mut label).is_ok());
    assert_eq!(
        (set.label.as_str(), label),
        ("lit", SettingValue::Text("atlas".into()))
    );
    assert!(
        set.write_keyed(FieldIndex(9), 1, &SettingValue::Unsigned(7))
            .is_ok()
    );
    assert_eq!(set.read_keyed(FieldIndex(9), 1), SettingValue::Unsigned(7));
    assert_eq!(set.read(FieldIndex(9)), SettingValue::Empty);
    assert!(
        set.write(FieldIndex(9), &SettingValue::Unsigned(1))
            .is_err()
    );
    assert_eq!(set.read(FieldIndex(11)), SettingValue::Empty);
    let copy = set.clone_set();
    assert_eq!(copy.read(FieldIndex(6)), SettingValue::Text("lit".into()));
    assert!(core::ptr::eq(copy.decl(), ShadowSettings::DECL));
    assert_eq!(
        EdgeFilter::from_value(&EdgeFilter::Hard.to_value()),
        Ok(EdgeFilter::Hard)
    );
    assert_eq!(
        EdgeFilter::TYPE_DESC
            .variants
            .iter()
            .map(|variant| variant.name)
            .collect::<Vec<_>>(),
        ["hard", "soft_filtered", "contact"]
    );
}

#[test]
fn derived_set_applies_a_value_without_allocation() {
    // What step 1c does through the derived code: swap a scalar, a text and a list, write a
    // key of a setting per key already sized; counted on this thread.
    let mut set = ShadowSettings::default();
    assert!(
        set.write_keyed(FieldIndex(9), 1, &SettingValue::Unsigned(5))
            .is_ok()
    );
    let mut scalar = SettingValue::Unsigned(6);
    let mut text = SettingValue::Text("lit".into());
    let mut list = SettingValue::List(Box::new([SettingValue::Float(0.5)]));
    let key = SettingValue::Unsigned(9);
    let mut results = [Ok(()); 4];
    let counted = allocation_counter::measure(|| {
        results = [
            set.swap(FieldIndex(1), &mut scalar),
            set.swap(FieldIndex(6), &mut text),
            set.swap(FieldIndex(5), &mut list),
            set.write_keyed(FieldIndex(9), 1, &key),
        ];
    });
    let frees = i64::try_from(counted.count_total).unwrap_or(i64::MAX) - counted.count_current;
    assert_eq!(results, [Ok(()); 4]);
    assert_eq!((counted.count_total, frees), (0, 0), "allocations, frees");
    assert_eq!((set.cascades, set.label.as_str()), (6, "lit"));
    assert_eq!(set.read_keyed(FieldIndex(9), 1), SettingValue::Unsigned(9));
}

#[test]
fn derived_set_is_published_per_world() {
    let mut registry = registry(HostProfile::Development, FactSet::new());
    let world = registry.track_born(TrackId::from_raw(0), None, None);
    let Some(copy) = world.get(ShadowSettings::DECL) else {
        panic!("a copy of the shadow settings");
    };
    assert_eq!(copy.read(FieldIndex(1)), SettingValue::Unsigned(4));
    assert!(registry.current(ShadowSettings::DECL, None).is_some());
}

#[test]
fn keyed_former_name_reaches_its_key() {
    // A file still written with the former name of a setting per key: each key reads its
    // own former name (`shadow.former_bias.<key>`), through the freeze.
    let registry = registry_with_file(&[("shadow.former_bias.spot", SettingValue::Unsigned(9))]);
    assert_eq!(
        value(&registry, "shadow.bias.spot"),
        SettingValue::Unsigned(9)
    );
    assert_eq!(
        value(&registry, "shadow.bias.sun"),
        SettingValue::Unsigned(3)
    );
    assert!(matches!(
        registry.decl_index().lookup("shadow.former_bias.sun"),
        Lookup::Found { renamed: true, .. }
    ));
}

/// A set made only of a setting per key: its read, write and swap by rank have no field to
/// reach.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "journal.settings", version = 1, default)]
#[settings(domain = "journal", group = none)]
pub struct JournalSettings {
    /// The level of each channel.
    #[reflect(range(0..=5), unit = "none")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author, keys = "journal_channels")]
    pub level: KeyedSetting<u8>,
}

#[test]
fn set_of_one_setting_per_key_derives() {
    let channels = ["render", "audio"].map(|text| match NameKey::new(text) {
        Ok(key) => key,
        Err(error) => panic!("{text} is a key: {error:?}"),
    });
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    builder.declare_keys(
        "journal_channels",
        &channels.map(t3dd_settings::DeclaredKey::from),
    );
    if let Err(error) = builder.add_set(ModuleName("journal"), JournalSettings::DECL) {
        panic!("the derived set is taken: {error}");
    }
    let registry = match builder.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the registry freezes: {error}"),
    };
    assert_eq!(
        value(&registry, "journal.level.audio"),
        SettingValue::Unsigned(2)
    );
    let mut set = JournalSettings::default();
    // By rank, there is no field: nothing to read, nothing to write or swap.
    assert_eq!(set.read(FieldIndex(0)), SettingValue::Empty);
    assert!(
        set.write(FieldIndex(0), &SettingValue::Unsigned(1))
            .is_err()
    );
    let mut swapped = SettingValue::Unsigned(1);
    assert!(set.swap(FieldIndex(0), &mut swapped).is_err());
    assert_eq!(swapped, SettingValue::Unsigned(1));
    // By key, the setting reads and writes; past the setting, nothing.
    assert_eq!(set.read_keyed(FieldIndex(0), 1), SettingValue::Unsigned(2));
    assert!(
        set.write_keyed(FieldIndex(0), 1, &SettingValue::Unsigned(4))
            .is_ok()
    );
    assert_eq!(set.read_keyed(FieldIndex(0), 1), SettingValue::Unsigned(4));
    assert_eq!(set.read_keyed(FieldIndex(1), 0), SettingValue::Empty);
    assert!(
        set.write_keyed(FieldIndex(1), 0, &SettingValue::Unsigned(4))
            .is_err()
    );
}
