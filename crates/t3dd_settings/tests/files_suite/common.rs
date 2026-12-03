//! What the tests of the files share: sets of settings of every admitted form, declared by the
//! derivation, and a registry built on them.

use t3dd_base::{
    ColorSpace, HostKind, HostProfile, HostSet, KnownModule, ModuleName, NameKey, Rate,
};
use t3dd_collections::{ContentHash, NameId, intern};
use t3dd_math::Vec3;
use t3dd_reflect::Reflect;
use t3dd_settings::file::{FileLimits, KeptEntries, parse_player_file, write_player_file};
use t3dd_settings::{
    Address, DeclIndex, EntryValue, FactView, FileError, FileLayer, FileOrigin, KeyedSetting,
    Lookup, ParsedSettingsFile, PreparedSource, RegistrySettings, SettingChoice, SettingKey,
    SettingList, SettingValue, Settings, SettingsBuilder, SettingsRegistry, SourceEntry,
    SourceSnapshot, ValueOrigin, prepare_source,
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

/// Shadow settings: every admitted form.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shadow.settings", version = 1, default)]
#[settings(domain = "shadow", group = "shadow_budget")]
pub struct ShadowSettings {
    /// Edge length of the shadow atlas: a rule on the memory the process may use.
    #[reflect(range(256..=16384), unit = "px")]
    #[setting(default = derived(atlas_edge_rule, reads = ["memory.allowed_bytes"]),
              origin = "fact: memory.allowed_bytes", sources = "project, platform, user, session",
              writer = player)]
    pub atlas_size: u32,

    /// Cascades of the directional light.
    #[reflect(range(1..=8), unit = "count(cascades)")]
    #[setting(default = 4, machine = none, origin = "reasoning: a visual choice",
              sources = "project, platform, user, session", writer = player,
              renamed_from = ["shadow.cascade_count"])]
    pub cascades: u8,

    /// How far the light goes.
    #[reflect(range(1.0..=10000.0), unit = "m")]
    #[setting(default = 250.0, machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player)]
    pub distance: f32,

    /// The filter of the edges.
    #[setting(default = EdgeFilter::SoftFiltered, machine = none,
              origin = "reasoning: soft edges read best", sources = "project, user, session",
              writer = player)]
    pub edge_filter: EdgeFilter,

    /// The rate the atlas refreshes at, or none for every image.
    #[reflect(unit = "Hz")]
    #[setting(default = None, machine = none, origin = "reasoning: every image by default",
              sources = "project, user, session", writer = player)]
    pub refresh_rate: Option<Rate>,

    /// The splits of the cascades, in parts of the far plane.
    #[reflect(range(0.0..=1.0), length(0..=8), unit = "ratio")]
    #[setting(default = SettingList::of(&[0.1_f32, 0.3, 0.6]), machine = none,
              origin = "reasoning: a common split", sources = "project, user", writer = player)]
    pub splits: SettingList<f32>,

    /// The label of the atlas in the tools.
    #[reflect(length(1..=32))]
    #[setting(default = String::from("atlas"), machine = none, origin = "reasoning: a name",
              sources = "project, user", writer = player)]
    pub label: String,

    /// The tint of the shadow, in linear values.
    #[reflect(range(0.0..=1.0), unit = "none")]
    #[setting(default = Vec3::new(0.0, 0.0, 0.0), machine = none, origin = "reasoning: black",
              sources = "project, user", writer = player)]
    pub tint: Vec3,

    /// The space the tint is written in.
    #[setting(default = ColorSpace::KNOWN[0], machine = none,
              origin = "reasoning: the first known space", sources = "project, user",
              writer = player)]
    pub tint_space: ColorSpace,

    /// The bias of each light kind.
    #[reflect(range(0..=16), unit = "none")]
    #[setting(default = 3, machine = none, origin = "reasoning: a test",
              sources = "project, user", writer = player, keys = "light_kinds")]
    pub bias: KeyedSetting<u8>,

    /// A setting the build fixes: no file sets it, it has no source.
    #[setting(default = false, machine = none, origin = "reasoning: a test", writer = author,
              takes_effect = build(reason = "a test of a setting of the build"))]
    pub compiled: bool,
}

/// The profile of shadows chosen when nothing chooses.
fn medium() -> NameId {
    name("medium")
}

/// The choices of profiles.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render.level_settings", version = 1, default)]
#[settings(domain = "render", group = none)]
pub struct LevelSettings {
    /// The profile of the shadows.
    #[setting(default = medium(), machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player,
              selects = group("shadow_budget"), renamed_from = ["render.shadow_tier"])]
    pub shadow_level: NameId,
}

/// What a person tunes for themselves.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ui_access.settings", version = 1, default)]
#[settings(domain = "ui_access", group = none)]
pub struct AccessSettings {
    /// The scale of the texts of the interface.
    #[reflect(range(0.5..=4.0), unit = "ratio")]
    #[setting(default = 1.0, machine = none, origin = "reasoning: the size the interface is drawn at",
              scope = user, sources = "user, session", writer = player)]
    pub text_scale: f32,
}

/// A choice without a starting value, as the scopes of the link are.
#[derive(Clone, Copy, PartialEq, Eq, Debug, SettingChoice, Reflect)]
#[reflect(name = "pick.choice")]
pub enum PickChoice {
    /// The first.
    Alpha,
    /// The second.
    Beta,
    /// The third.
    Gamma,
}

/// Lists of choices and of texts, which every file writes by name.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "pick.settings", version = 1, default)]
#[settings(domain = "pick", group = none)]
pub struct PickSettings {
    /// The choices taken, in order.
    #[reflect(length(0..=8))]
    #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
              sources = "project, user, session", writer = player)]
    pub choices: SettingList<PickChoice>,

    /// Known color spaces, by their names.
    #[reflect(length(0..=8))]
    #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
              sources = "project, user, session", writer = player)]
    pub spaces: SettingList<ColorSpace>,

    /// Notes, a list without a length of its own: `setting.max_list_items` bounds it alone.
    #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
              sources = "project, user, session", writer = player)]
    pub notes: SettingList<String>,

    /// Weights, numbers without a length of their own: each item has its bounds.
    #[reflect(range(0..=9), unit = "count(items)")]
    #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
              sources = "project, user, session", writer = player)]
    pub weights: SettingList<u32>,
}

/// A builder of the three sets and of the lists of choices.
pub fn builder_with_choices() -> SettingsBuilder {
    let mut builder = builder();
    if let Err(error) = builder.add_set(ModuleName("pick"), PickSettings::DECL) {
        panic!("the set {} is taken: {error}", PickSettings::DECL.type_name);
    }
    builder
}

/// The index of the three sets and of the lists of choices.
pub fn index_with_choices() -> DeclIndex {
    builder_with_choices().decl_index().clone()
}

/// The modules a project may take: `water` is known, never taken here.
pub static DIRECTORY: &[KnownModule] = &[KnownModule {
    name: ModuleName("water"),
    extra_domains: &[],
    hosts: HostSet::of(&HostKind::ALL),
}];

/// Where `setting.schema.generate` writes the schema by default, relative to the project.
#[cfg(feature = "author-files")]
pub const SCHEMA: &str = ".t3dd/schema/settings.schema.json";

/// The interned name `text`.
pub fn name(text: &str) -> NameId {
    match intern(text) {
        Ok(id) => id,
        Err(error) => panic!("the name {text} interns: {error:?}"),
    }
}

/// The key `text`.
pub fn key(text: &str) -> NameKey {
    match NameKey::new(text) {
        Ok(key) => key,
        Err(error) => panic!("{text} is a key: {error:?}"),
    }
}

/// A builder of a development host with the three sets.
pub fn builder() -> SettingsBuilder {
    let mut builder = SettingsBuilder::new(DIRECTORY, HostKind::Game, HostProfile::Development);
    builder.declare_keys("light_kinds", &[key("sun").into(), key("spot").into()]);
    for (module, set) in [
        ("shadow", ShadowSettings::DECL),
        ("render", LevelSettings::DECL),
        ("ui_access", AccessSettings::DECL),
    ] {
        if let Err(error) = builder.add_set(ModuleName(module), set) {
            panic!("the set {} is taken: {error}", set.type_name);
        }
    }
    builder
}

/// The index of the three sets.
pub fn index() -> DeclIndex {
    builder().decl_index().clone()
}

/// The index of the sets of `shadow` and `render`, without `ui_access`: what an older build
/// knew.
pub fn index_without_access() -> DeclIndex {
    let mut builder = SettingsBuilder::new(DIRECTORY, HostKind::Game, HostProfile::Development);
    builder.declare_keys("light_kinds", &[key("sun").into(), key("spot").into()]);
    for (module, set) in [
        ("shadow", ShadowSettings::DECL),
        ("render", LevelSettings::DECL),
    ] {
        if let Err(error) = builder.add_set(ModuleName(module), set) {
            panic!("the set {} is taken: {error}", set.type_name);
        }
    }
    builder.decl_index().clone()
}

/// The registry frozen with `files`.
pub fn registry(files: Vec<ParsedSettingsFile>) -> SettingsRegistry {
    let mut builder = builder();
    for file in files {
        builder.add_source_file(file);
    }
    match builder.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the registry freezes: {error}"),
    }
}

/// The registry's own settings, as they are by default.
pub fn own() -> RegistrySettings {
    RegistrySettings::default()
}

/// The origin of a file of `layer` at `path`, holding `text`.
pub fn origin(layer: FileLayer, path: &str, text: &str) -> FileOrigin {
    FileOrigin {
        layer,
        path: Box::from(path),
        content: ContentHash::of(text.as_bytes()),
    }
}

/// The version of the game the tests write the file of the player for.
pub const GAME_VERSION: &str = "1.2.0";

/// The file of the player `text`, read as the file of the user.
pub fn player(text: &str, index: &DeclIndex) -> (ParsedSettingsFile, KeptEntries) {
    player_within(text, index, &FileLimits::default())
}

/// The file of the player `text`, read as the file of the user within `limits`.
pub fn player_within(
    text: &str,
    index: &DeclIndex,
    limits: &FileLimits,
) -> (ParsedSettingsFile, KeptEntries) {
    parse_player_file(
        text,
        origin(FileLayer::User, "user:settings.json", text),
        index,
        &own(),
        limits,
    )
}

/// What `parsed` applies, from an empty source, and the file of the player written again
/// from it with `kept`.
pub fn written_again(
    index: &DeclIndex,
    parsed: ParsedSettingsFile,
    kept: &KeptEntries,
) -> (PreparedSource, String) {
    let prepared = prepare_source(&SourceSnapshot::default(), parsed);
    let mut written = String::new();
    if let Err(error) =
        write_player_file(index, &prepared.snapshot, kept, GAME_VERSION, &mut written)
    {
        panic!("the file is written: {error}");
    }
    (prepared, written)
}

/// The file of the author `text`, read as a file of `layer` at `path`.
#[cfg(feature = "author-files")]
fn author(layer: FileLayer, path: &str, text: &str, index: &DeclIndex) -> ParsedSettingsFile {
    t3dd_settings::file::parse_settings_file(text, origin(layer, path, text), index, &own())
}

/// The file of the author `text`, read as the file of the project.
#[cfg(feature = "author-files")]
pub fn project(text: &str, index: &DeclIndex) -> ParsedSettingsFile {
    author(FileLayer::Project, "settings/project.toml", text, index)
}

/// The file of the author `text`, read as the file of the platform `small`.
#[cfg(feature = "author-files")]
pub fn platform(text: &str, index: &DeclIndex) -> ParsedSettingsFile {
    author(
        FileLayer::Platform(key("small")),
        "settings/platforms/small.toml",
        text,
        index,
    )
}

/// The key of the setting `name`.
pub fn setting(index: &DeclIndex, name: &str) -> SettingKey {
    match index.lookup(name) {
        Lookup::Found { key, .. } => key,
        other => panic!("{name} is declared: {other:?}"),
    }
}

/// The effective value of `name` at `address`.
pub fn effective(registry: &SettingsRegistry, name: &str, address: Address) -> SettingValue {
    let key = setting(registry.decl_index(), name);
    match registry.effective(key, address) {
        Some(value) => value.clone(),
        None => panic!("{name} has a value"),
    }
}

/// A small generator of numbers, the same on every machine: the inputs of `parse_never_panics`.
pub struct Draws(u64);

impl Draws {
    /// The generator seeded by `seed`.
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    /// The next number (xorshift64).
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// A number below `bound`.
    pub fn below(&mut self, bound: usize) -> usize {
        let bound = u64::try_from(bound.max(1)).unwrap_or(u64::MAX);
        usize::try_from(self.next() % bound).unwrap_or(0)
    }
}

/// `snapshot` with `values` set, each by name: what a source holds once a command wrote them.
pub fn snapshot(
    mut snapshot: SourceSnapshot,
    index: &DeclIndex,
    values: &[(&str, SettingValue)],
) -> SourceSnapshot {
    for (name, value) in values {
        let key = setting(index, name);
        snapshot.values.retain(|(held, _)| *held != key);
        snapshot.values.push((
            key,
            SourceEntry {
                value: EntryValue::Value(value.clone()),
                origin: ValueOrigin::Code,
            },
        ));
    }
    snapshot.values.sort_by_key(|(key, _)| *key);
    snapshot
}

/// The code, line and column of each error.
pub fn errors_at(errors: &[FileError]) -> Vec<(String, u32, u32)> {
    errors
        .iter()
        .map(|error| (error.code.to_string(), error.at.line, error.at.column))
        .collect()
}

/// A file of a newer engine, deeper than four levels.
pub const NEWER_DEEP: &str =
    "{\"format\": \"t3dd.settings.v9\", \"values\": {\"x.y\": [[[[[[[[[[1]]]]]]]]]]}}";

/// Limits of `max_bytes` bytes, the depth by default.
pub fn bytes(max_bytes: usize) -> FileLimits {
    FileLimits {
        max_bytes,
        ..FileLimits::default()
    }
}

/// Limits of four levels, the size by default.
pub fn shallow() -> FileLimits {
    FileLimits {
        max_depth: 4,
        ..FileLimits::default()
    }
}
