//! The settings of the documents that the merged lots read (docs/design/scene.md §9,
//! amendment 19 points 1 to 4): the catalog, the composition, the keys of source, the index,
//! the comparison, the layout in shards, the compaction, and the window of ancestors of a
//! lookup, a build setting. Each is declared once, here, its default and its bounds in its
//! attributes: `CatalogLimits`, `ResolveLimits`, `DocumentLimits` and `DiffWindow` are made
//! from these sets, never from a number of their own.
//!
//! A name of setting is the domain of its set followed by the name of its field: one set per
//! domain, gathered in `SceneDocumentSettings`.

use t3dd_reflect::Reflect;
use t3dd_settings::{CombinationError, SettingList, SettingSetDecl, SettingSetValue, Settings};

use crate::format::syntax::write::{SHARD_COUNT_MAX, SHARD_COUNT_MIN, is_shard_count};
use crate::settings::build::{build_count, refusal_bytes};

/// The key of the build setting of the window of ancestors, as its error names it.
const ANCESTOR_WINDOW_KEY: &str = "scene.query.ancestor_window";

/// Setting bound (scene.query.ancestor_window): the fewest ancestors a window holds.
pub const QUERY_ANCESTOR_WINDOW_LEAST: u32 = 1;

/// Setting bound (scene.query.ancestor_window): the most ancestors a window holds, the length
/// of an array on the stack of a lookup.
pub const QUERY_ANCESTOR_WINDOW_MOST: u32 = 4_096;

/// Setting default (scene.query.ancestor_window): 64 ancestors, unless the configuration of
/// Cargo of the project gives `T3DD_SCENE_QUERY_ANCESTOR_WINDOW`; a value that is not a whole
/// number from `QUERY_ANCESTOR_WINDOW_LEAST` to `QUERY_ANCESTOR_WINDOW_MOST` stops the build,
/// with its bounds. The value this build was compiled with.
pub const QUERY_ANCESTOR_WINDOW: u32 = build_count::<{ refusal_bytes(ANCESTOR_WINDOW_KEY) }>(
    ANCESTOR_WINDOW_KEY,
    option_env!("T3DD_SCENE_QUERY_ANCESTOR_WINDOW"),
    64,
    (QUERY_ANCESTOR_WINDOW_LEAST, QUERY_ANCESTOR_WINDOW_MOST),
);

/// The settings of the domain `scene.documents`: the catalog of the open documents and the
/// compaction of their buffers.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "scene.documents_settings", version = 1, default)]
#[settings(domain = "scene.documents", group = none)]
pub struct SceneDocumentsSettings {
    /// The documents the catalog reserves room for when the module is switched on, the
    /// sources of the compositions included; past it, the table doubles, which is said, never
    /// a failure.
    #[reflect(range(16..=1_048_576), unit = "count(documents)")]
    #[setting(default = 1_024, machine = none,
              origin = "reasoning: an entry of the order of 64 bytes, so 64 KiB; a level instantiates its sources by the hundreds, and past the room the table doubles",
              sources = "project", writer = author,
              takes_effect = reload(module, reason = "the room of the catalog is reserved when the module is switched on"))]
    pub capacity: u32,

    /// The most documents open at once: a bound of safety against an opening without end,
    /// not a capacity; an opening past it is refused (`scene.too_many_documents`).
    #[reflect(range(1_024..=16_777_216), unit = "count(documents)")]
    #[setting(default = 65_536, machine = none,
              origin = "reasoning: a bound of safety, which no known scene approaches",
              sources = "project", writer = author)]
    pub limit: u32,

    /// When a buffer of a document is built again after a change: when its dead room times
    /// this factor passes its whole length. At 2, when the dead room passes the live room, so
    /// that the memory of a document stays at most twice its content and a compaction costs
    /// at most what it gives back; at 1, never after a change, only before a saving.
    #[reflect(range(1..=64), unit = "ratio")]
    #[setting(default = 2, machine = none,
              origin = "reasoning: the rule of a growing array, the other way round (amendment 13 point 7)",
              sources = "project, session", writer = author)]
    pub compact_dead_factor: u32,
}

/// The settings of the domain `scene.composition`: the resolution of the instances.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "scene.composition_settings", version = 1, default)]
#[settings(domain = "scene.composition", group = none)]
pub struct SceneCompositionSettings {
    /// The deepest nesting of instances: a bound of safety against a faulty resolution (a
    /// chain that grows without being a cycle), not a capacity.
    #[reflect(range(1..=1_024), unit = "count(levels)")]
    #[setting(default = 32, machine = none,
              origin = "to_measure: bench/scene-document B3, the depth of the scenes of the example",
              sources = "project", writer = author,
              takes_effect = reload(scene, reason = "the depth of the compositions is checked when a document is opened"))]
    pub max_depth: u32,

    /// How many texts of overrides that no resolution uses any more the decoded values keep
    /// per text used, before they are compacted.
    #[reflect(range(1..=16), unit = "ratio")]
    #[setting(default = 1, machine = none,
              origin = "reasoning: keeps the decoded values under twice what serves, without a compaction at each change (amendment 16 point 2)",
              sources = "project", writer = author)]
    pub decoded_keep_ratio: u32,
}

/// The settings of the domain `scene.source_key`: the keys of source an object holds.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "scene.source_key_settings", version = 1, default)]
#[settings(domain = "scene.source_key", group = none)]
pub struct SceneSourceKeySettings {
    /// The longest key of source an object holds: a longer one is kept and said. A bound that
    /// protects the size of a block, not a capacity.
    #[reflect(range(16..=4_096), unit = "bytes")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: a key of an exchange format holds a few tens of characters",
              sources = "project", writer = author,
              takes_effect = reload(scene, reason = "a key of source is checked when a document is read"))]
    pub max_bytes: u32,
}

/// The settings of the domain `scene.index`: the documents of the project.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "scene.index_settings", version = 1, default)]
#[settings(domain = "scene.index", group = none)]
pub struct SceneIndexSettings {
    /// The folders of the project whose scene files the index lists.
    #[setting(default = SettingList::of(&[String::from("scenes")]), machine = none,
              origin = "reasoning: the folder of the scenes of a new project",
              sources = "project", writer = author)]
    pub roots: SettingList<String>,
}

impl SceneIndexSettings {
    /// The folders the index lists, in their order.
    pub fn root_paths(&self) -> Vec<&str> {
        self.roots
            .values()
            .iter()
            .filter_map(|value| match value {
                t3dd_settings::SettingValue::Text(text) => Some(&**text),
                _ => None,
            })
            .collect()
    }
}

/// The settings of the domain `scene.diff`: the comparison of two documents.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "scene.diff_settings", version = 1, default)]
#[settings(domain = "scene.diff", group = none)]
pub struct SceneDiffSettings {
    /// The most entries a comparison gives at once: a readable answer; past it, a count and a
    /// cursor.
    #[reflect(range(10..=10_000_000), unit = "count(entries)")]
    #[setting(default = 10_000, machine = none,
              origin = "reasoning: a readable answer",
              sources = "session", writer = author)]
    pub max_entries: u64,
}

/// The settings of the domain `scene.file`: the layout of a document in files.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "scene.file_settings", version = 1, default)]
#[settings(domain = "scene.file", group = none, check = file_settings_valid)]
pub struct SceneFileSettings {
    /// The shards a document laid out in shards is written into, a power of two; its bounds
    /// are those the format admits. Taken by the command that lays a document out.
    #[reflect(range(SHARD_COUNT_MIN..=SHARD_COUNT_MAX), unit = "count(shards)")]
    #[setting(default = 256, machine = none,
              origin = "measure: bench/resultats/P1/prep-scene-formats.json (Q-SC7: 602.6 MB for a million objects, so about 2.4 MB a shard)",
              sources = "project", writer = author)]
    pub default_shard_count: u32,
}

/// A count of shards is a power of two: the format reads no other.
fn file_settings_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let count = set
        .read(SceneFileSettings::DEFAULT_SHARD_COUNT.field)
        .as_unsigned()
        .and_then(|count| u32::try_from(count).ok());
    if count.is_some_and(|count| !is_shard_count(count)) {
        return Err(CombinationError {
            settings: &["scene.file.default_shard_count"],
            reason: "a document is laid out in a power of two of shards",
        });
    }
    Ok(())
}

/// The settings of the domain `scene.query`: the lookups of a document.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "scene.query_settings", version = 1, default)]
#[settings(domain = "scene.query", group = none)]
pub struct SceneQuerySettings {
    /// The ancestors a readable path is written from at a time, held on the stack: a deeper
    /// object takes one walk up per window. The path is the same whatever the window; only
    /// the count of walks changes.
    #[reflect(range(QUERY_ANCESTOR_WINDOW_LEAST..=QUERY_ANCESTOR_WINDOW_MOST), unit = "count(ancestors)")]
    #[setting(default = QUERY_ANCESTOR_WINDOW, machine = none,
              origin = "reasoning: a path deeper than 64 objects is rare; the window costs 256 bytes of stack",
              writer = author,
              takes_effect = build(reason = "the window is the length of an array on the stack of a lookup"))]
    pub ancestor_window: u32,
}

/// Every setting of the documents that the merged lots read: one set per domain. The module
/// (lot scene-L7) inscribes `SETS` and passes the values the registry resolved.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SceneDocumentSettings {
    /// `scene.documents.*`.
    pub documents: SceneDocumentsSettings,
    /// `scene.composition.*`.
    pub composition: SceneCompositionSettings,
    /// `scene.source_key.*`.
    pub source_key: SceneSourceKeySettings,
    /// `scene.index.*`.
    pub index: SceneIndexSettings,
    /// `scene.diff.*`.
    pub diff: SceneDiffSettings,
    /// `scene.file.*`.
    pub file: SceneFileSettings,
    /// `scene.query.*`.
    pub query: SceneQuerySettings,
}

impl SceneDocumentSettings {
    /// The declarations of the sets, in the order of the fields.
    pub const SETS: &'static [&'static SettingSetDecl] = &[
        SceneDocumentsSettings::DECL,
        SceneCompositionSettings::DECL,
        SceneSourceKeySettings::DECL,
        SceneIndexSettings::DECL,
        SceneDiffSettings::DECL,
        SceneFileSettings::DECL,
        SceneQuerySettings::DECL,
    ];
}

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, HostProfile, ModuleName, StableId};
    use t3dd_collections::ContentHash;
    use t3dd_settings::{
        Address, EntryValue, FileLayer, FileOrigin, FilePosition, Lookup, ParsedSettingsFile,
        SettingValue, SettingsBuilder, SettingsError, SettingsRegistry,
    };

    use super::*;
    use crate::compose::{CatalogLimits, ComposeError, DocumentCatalog, ResolveLimits};
    use crate::diff::{DiffWindow, SceneDiff};
    use crate::document::{DocumentKey, DocumentLimits};
    use crate::format::syntax::{SourceTree, SyntaxReader, TreeWriter};
    use crate::index::{DocumentFiles, DocumentIndex};

    type Outcome = Result<(), Box<dyn std::error::Error>>;

    /// A registry of the sets of the scene, the project file giving `values`.
    fn registry(values: &[(&str, SettingValue)]) -> Result<SettingsRegistry, SettingsError> {
        let mut builder = SettingsBuilder::new(&[], HostKind::Tool, HostProfile::Development);
        for set in SceneDocumentSettings::SETS {
            builder.add_set(ModuleName("scene"), set)?;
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
        builder.freeze().map(|(registry, _)| registry)
    }

    /// The effective common value of `name`.
    fn value(registry: &SettingsRegistry, name: &str) -> Option<SettingValue> {
        let Lookup::Found { key, .. } = registry.decl_index().lookup(name) else {
            return None;
        };
        registry.effective(key, Address::Common).cloned()
    }

    #[test]
    fn defaults_are_those_the_merged_lots_ran_with() {
        // The values the lots wrote before their settings were declared: nothing changes.
        assert_eq!(
            CatalogLimits::default(),
            CatalogLimits {
                capacity: 1_024,
                limit: 65_536
            }
        );
        assert_eq!(
            ResolveLimits::default(),
            ResolveLimits {
                max_depth: 32,
                decoded_keep_ratio: 1
            }
        );
        assert_eq!(
            DocumentLimits::default(),
            DocumentLimits {
                source_key_max_bytes: 256
            }
        );
        assert_eq!(DiffWindow::default().skip, 0);
        assert_eq!(DiffWindow::default().limit.get(), 10_000);
        let settings = SceneDocumentSettings::default();
        assert_eq!(settings.documents.compact_dead_factor, 2);
        assert_eq!(settings.file.default_shard_count, 256);
        assert_eq!(settings.index.root_paths(), ["scenes"]);
        if option_env!("T3DD_SCENE_QUERY_ANCESTOR_WINDOW").is_none() {
            assert_eq!(QUERY_ANCESTOR_WINDOW, 64);
        }
        assert_eq!(settings.query.ancestor_window, QUERY_ANCESTOR_WINDOW);
    }

    #[test]
    fn every_set_freezes_and_resolves_to_its_defaults() -> Outcome {
        let registry = registry(&[])?;
        let defaults = SceneDocumentSettings::default();
        let expected = [
            ("scene.documents.capacity", defaults.documents.capacity),
            ("scene.documents.limit", defaults.documents.limit),
            (
                "scene.documents.compact_dead_factor",
                defaults.documents.compact_dead_factor,
            ),
            (
                "scene.composition.max_depth",
                defaults.composition.max_depth,
            ),
            (
                "scene.composition.decoded_keep_ratio",
                defaults.composition.decoded_keep_ratio,
            ),
            ("scene.source_key.max_bytes", defaults.source_key.max_bytes),
            (
                "scene.file.default_shard_count",
                defaults.file.default_shard_count,
            ),
            ("scene.query.ancestor_window", QUERY_ANCESTOR_WINDOW),
        ];
        for (name, default) in expected {
            assert_eq!(
                value(&registry, name),
                Some(SettingValue::Unsigned(u64::from(default))),
                "{name}"
            );
        }
        assert_eq!(
            value(&registry, "scene.diff.max_entries"),
            Some(SettingValue::Unsigned(defaults.diff.max_entries))
        );
        assert!(value(&registry, "scene.index.roots").is_some());
        // The key the build names in its refusal is the name the derivation gives.
        assert_eq!(
            SceneQuerySettings::ANCESTOR_WINDOW
                .decl()
                .map(|setting| setting.name),
            Some(ANCESTOR_WINDOW_KEY)
        );
        Ok(())
    }

    #[test]
    fn shard_counts_admitted_are_those_the_format_writes() {
        let tree = SourceTree::new();
        let mut writer = TreeWriter::default();
        for count in [1_u32, 2, 3, 4, 48, 64, 256, 65_536, 131_072] {
            // Its bounds, which a file meets at the freeze; then the check of the set, which a
            // write meets.
            let given = SettingValue::Unsigned(u64::from(count));
            let within = registry(&[("scene.file.default_shard_count", given.clone())])
                .ok()
                .and_then(|registry| value(&registry, "scene.file.default_shard_count"))
                == Some(given);
            let set = SceneFileSettings {
                default_shard_count: count,
            };
            let admitted = within && file_settings_valid(&set).is_ok();
            let mut outs = vec![String::new(); count as usize];
            let written = writer.write_shards(&tree, &mut outs).is_ok();
            assert_eq!(admitted, written, "{count} shards");
        }
    }

    #[test]
    fn the_catalog_follows_its_settings() -> Outcome {
        let mut settings = SceneDocumentSettings::default();
        settings.documents.capacity = 16;
        settings.documents.limit = 2;
        let mut catalog = DocumentCatalog::new(CatalogLimits::from_settings(&settings));
        assert_eq!(catalog.capacity(), 16);
        let key = |rank: u64| DocumentKey(StableId::from_parts(1, rank));
        catalog.open(key(1))?;
        catalog.open(key(2))?;
        assert_eq!(
            catalog.open(key(3)),
            Err(ComposeError::TooManyDocuments { count: 2, limit: 2 })
        );
        let defaults = DocumentCatalog::new(CatalogLimits::default());
        assert_eq!(defaults.capacity(), 1_024);
        Ok(())
    }

    #[test]
    fn the_limits_follow_their_settings() {
        let mut settings = SceneDocumentSettings::default();
        settings.composition.max_depth = 3;
        settings.composition.decoded_keep_ratio = 7;
        settings.source_key.max_bytes = 16;
        assert_eq!(
            ResolveLimits::from_settings(&settings),
            ResolveLimits {
                max_depth: 3,
                decoded_keep_ratio: 7
            }
        );
        assert_eq!(
            DocumentLimits::from_settings(&settings),
            DocumentLimits {
                source_key_max_bytes: 16
            }
        );
    }

    #[test]
    fn the_diff_window_follows_its_setting() -> Outcome {
        let mut reader = SyntaxReader::new();
        let mut before = SourceTree::new();
        reader.read("format = \"t3dd.scene.v1\"\n", &mut before)?;
        let mut after = SourceTree::new();
        reader.read(
            "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"0000000000000001-0000000000000001\"\norder = \"a0\"\n\n[[object]]\nid = \"0000000000000001-0000000000000002\"\norder = \"a1\"\n",
            &mut after,
        )?;
        let mut settings = SceneDocumentSettings::default();
        settings.diff.max_entries = 1;
        let window = DiffWindow::from_settings(&settings);
        let mut given = 0;
        let report = SceneDiff::new().diff(&before, &after, window, &mut |_| given += 1);
        assert_eq!((report.total, report.given, given), (2, 1, 1));
        assert_eq!(report.next(window), Some(1));
        let all = SceneDiff::new().diff(&before, &after, DiffWindow::default(), &mut |_| {});
        assert_eq!((all.total, all.given), (2, 2));
        Ok(())
    }

    /// The files of a project: each path with its text.
    struct Files(Vec<(&'static str, &'static str)>);

    impl DocumentFiles for Files {
        fn list(&mut self, root: &str, found: &mut dyn FnMut(&str)) {
            for (path, _) in &self.0 {
                if path
                    .strip_prefix(root)
                    .is_some_and(|rest| rest.starts_with('/'))
                {
                    found(path);
                }
            }
        }

        fn read_head(&mut self, path: &str, out: &mut String) -> bool {
            out.clear();
            match self.0.iter().find(|(held, _)| *held == path) {
                Some((_, text)) => {
                    out.push_str(text);
                    true
                }
                None => false,
            }
        }
    }

    #[test]
    fn the_index_lists_the_roots_of_its_setting() {
        let mut files = Files(vec![
            (
                "scenes/a.scene.toml",
                "format = \"t3dd.scene.v1\"\nid = \"0000000000000002-0000000000000001\"\n",
            ),
            (
                "levels/b.scene.toml",
                "format = \"t3dd.scene.v1\"\nid = \"0000000000000002-0000000000000002\"\n",
            ),
        ]);
        let mut index = DocumentIndex::new();
        let defaults = SceneDocumentSettings::default();
        assert_eq!(
            index.build(&defaults.index.root_paths(), &mut files).files,
            1
        );
        let mut settings = SceneDocumentSettings::default();
        settings.index.roots = SettingList::of(&[String::from("scenes"), String::from("levels")]);
        assert_eq!(
            index.build(&settings.index.root_paths(), &mut files).files,
            2
        );
    }
}
