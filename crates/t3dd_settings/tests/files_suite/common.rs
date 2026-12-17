//! What the tests of the files share: sets of settings of every admitted form, declared by the
//! derivation, and a registry built on them.

pub use t3dd_base::test_support::Draws;

use crate::edge_filter::EdgeFilter;
use crate::pick_choice::PickChoice;
use t3dd_base::test_support::name_key;
use t3dd_base::{ColorSpace, HostKind, HostProfile, HostSet, KnownModule, ModuleName, Rate};
use t3dd_collections::{ContentHash, NameId};
use t3dd_math::Vec3;
use t3dd_reflect::Reflect;
#[cfg(feature = "author-files")]
use t3dd_settings::PROJECT_FILE;
use t3dd_settings::file::{FileLimits, KeptEntries, parse_player_file, write_player_file};
use t3dd_settings::test_support::{atlas_edge_rule, interned, setting_key};
use t3dd_settings::{
    Address, DeclIndex, EntryValue, FileError, FileLayer, FileOrigin, KeyedSetting,
    ParsedSettingsFile, PreparedSource, RegistrySettings, SettingList, SettingValue, Settings,
    SettingsBuilder, SettingsRegistry, SourceEntry, SourceSnapshot, ValueOrigin, prepare_source,
};

/// Shadow settings: every admitted form.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shadow.settings", version = 1, default)]
#[settings(domain = "shadow", group = "shadow_budget")]
pub struct ShadowSettings {
    /// Edge length of the shadow atlas: a rule on the memory the process may use.
    #[reflect(range(256..=16384), unit = "px")]
    #[setting(default = derived(atlas_edge_rule, reads = [t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES]),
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
    interned("medium")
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
    hosts: HostSet::ALL,
}];

/// Where `setting.schema.generate` writes the schema by default, relative to the project.
#[cfg(feature = "author-files")]
pub const SCHEMA: &str = ".t3dd/schema/settings.schema.json";

/// A builder of a development host with the three sets.
pub fn builder() -> SettingsBuilder {
    builder_of(&[
        ("shadow", ShadowSettings::DECL),
        ("render", LevelSettings::DECL),
        ("ui_access", AccessSettings::DECL),
    ])
}

/// A builder of a development host, with the kinds of lights, and `sets` by their module.
fn builder_of(sets: &[(&'static str, &'static t3dd_settings::SettingSetDecl)]) -> SettingsBuilder {
    let mut builder = SettingsBuilder::new(DIRECTORY, HostKind::Game, HostProfile::Development);
    builder.declare_keys(
        "light_kinds",
        &[name_key("sun").into(), name_key("spot").into()],
    );
    for &(module, set) in sets {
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
    builder_of(&[
        ("shadow", ShadowSettings::DECL),
        ("render", LevelSettings::DECL),
    ])
    .decl_index()
    .clone()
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
    author(FileLayer::Project, PROJECT_FILE, text, index)
}

/// The file of the author `text`, read as the file of the platform `small`.
#[cfg(feature = "author-files")]
pub fn platform(text: &str, index: &DeclIndex) -> ParsedSettingsFile {
    author(
        FileLayer::Platform(name_key("small")),
        "settings/platforms/small.toml",
        text,
        index,
    )
}

/// The effective value of `name` at `address`.
pub fn effective(registry: &SettingsRegistry, name: &str, address: Address) -> SettingValue {
    let key = setting_key(registry.decl_index(), name);
    match registry.effective(key, address) {
        Some(value) => value.clone(),
        None => panic!("{name} has a value"),
    }
}

/// `snapshot` with `values` set, each by name: what a source holds once a command wrote them.
pub fn snapshot(
    mut snapshot: SourceSnapshot,
    index: &DeclIndex,
    values: &[(&str, SettingValue)],
) -> SourceSnapshot {
    for (name, value) in values {
        let key = setting_key(index, name);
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

/// The lines of `before` that `after` no longer has, and the lines `after` has that `before` did
/// not, the lines both keep matched in their order (a longest common subsequence of lines).
#[cfg(feature = "author-files")]
pub fn changed_lines(before: &str, after: &str) -> (Vec<String>, Vec<String>) {
    let (old, new): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    // kept[i][j]: the longest run of lines kept in common by old[i..] and new[j..].
    let mut kept = vec![vec![0_usize; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            kept[i][j] = if old[i] == new[j] {
                kept[i + 1][j + 1] + 1
            } else {
                kept[i + 1][j].max(kept[i][j + 1])
            };
        }
    }
    let (mut gone, mut came) = (Vec::new(), Vec::new());
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            i += 1;
            j += 1;
        } else if j < new.len() && (i == old.len() || kept[i][j + 1] >= kept[i + 1][j]) {
            came.push(String::from(new[j]));
            j += 1;
        } else {
            gone.push(String::from(old[i]));
            i += 1;
        }
    }
    (gone, came)
}

/// The file of the author `text` with `edits` made, which the edit must accept.
#[cfg(feature = "author-files")]
#[track_caller]
pub fn edited_file(
    text: &str,
    edits: &[t3dd_settings::file::FileEdit],
    index: &DeclIndex,
) -> String {
    edited_file_of("the file", text, edits, index)
}

/// `edited_file`, its refusal naming `what` was edited: the case of a loop.
#[cfg(feature = "author-files")]
#[track_caller]
pub fn edited_file_of(
    what: &str,
    text: &str,
    edits: &[t3dd_settings::file::FileEdit],
    index: &DeclIndex,
) -> String {
    match t3dd_settings::file::edit_settings_file(text, edits, index) {
        Ok(edited) => edited,
        Err(error) => panic!("{what} is edited: {error:?}"),
    }
}

/// The merge of the three versions of a file of the author, which must merge.
#[cfg(feature = "author-files")]
#[track_caller]
pub fn merged_files(base: &str, ours: &str, theirs: &str) -> t3dd_settings::file::MergeOutcome {
    match t3dd_settings::file::merge3(base, ours, theirs) {
        Ok(merged) => merged,
        Err(error) => panic!("the files merge: {error:?}"),
    }
}

/// Asserts that the merged `text` keeps one conflict.
#[cfg(feature = "author-files")]
#[track_caller]
pub fn assert_one_conflict(text: &str) {
    assert_eq!(text.matches("[[merge_conflict]]").count(), 1, "{text}");
}
