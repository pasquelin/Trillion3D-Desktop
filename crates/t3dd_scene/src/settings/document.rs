//! The settings of the documents that the merged lots read
//! (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/009-surface-de-commande.md §9,
//! `001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`
//! points 1 to 4 and 8): the catalog, the composition, the keys of source, the index, the
//! comparison, the compaction, and the window of ancestors of a lookup, a build setting. Each is
//! declared once, here, its default and its bounds in its attributes: `CatalogLimits`,
//! `ResolveLimits`, `DocumentLimits` and `DiffWindow` are made from these sets, never from a number
//! of their own. The count of shards of a layout is declared with its reader, by the lot scene-L6.
//!
//! A name of setting is the domain of its set followed by the name of its field: one set per
//! domain, gathered in `SceneDocumentSettings`.

use core::ops::RangeInclusive;

use t3dd_base::{BuildSetting, ErrorCode, HasErrorCode, build_setting};
use t3dd_reflect::Reflect;
use t3dd_settings::{SettingList, SettingRef, SettingSetDecl, Settings};

/// Setting bound (scene.query.ancestor_window): the fewest ancestors a window holds; below,
/// it would spare a few tens of bytes of stack, and a deep path would cost its depth squared.
pub const QUERY_ANCESTOR_WINDOW_LEAST: u64 = 16;

/// Setting bound (scene.query.ancestor_window): the most ancestors a window holds, the length
/// of an array on the stack of a lookup.
pub const QUERY_ANCESTOR_WINDOW_MOST: u64 = 4_096;

/// Setting default (scene.query.ancestor_window): the ancestors a window holds when the build
/// says nothing.
pub const QUERY_ANCESTOR_WINDOW_DEFAULT: u64 = 64;

/// The build setting `scene.query.ancestor_window`, read once, at compile time.
const QUERY_ANCESTOR_WINDOW_SETTING: BuildSetting = build_setting!(
    "scene.query.ancestor_window",
    "T3DD_SCENE_QUERY_ANCESTOR_WINDOW",
    QUERY_ANCESTOR_WINDOW_DEFAULT,
    QUERY_ANCESTOR_WINDOW_LEAST,
    QUERY_ANCESTOR_WINDOW_MOST
);

/// The window this build was compiled with: the build setting `scene.query.ancestor_window`,
/// a length, read as a `usize` (a most value past it would stop the compilation).
pub const QUERY_ANCESTOR_WINDOW: usize = QUERY_ANCESTOR_WINDOW_SETTING.value_usize();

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
              origin = "to_measure: bench/scene-document B3; an entry of the order of 64 bytes, so 64 KiB; a level instantiates its sources by the hundreds, and past the room the table doubles",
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

    /// When a buffer of a document is built again after a change: when it has dead room and its
    /// whole room passes this factor times its live room, so that a document stays at most this
    /// factor times its content. At 2, when the dead room passes the live room, and a compaction
    /// costs at most what it gives back; at 1, as soon as a buffer has dead room.
    #[reflect(range(1..=64), unit = "ratio")]
    #[setting(default = 2, machine = none,
              origin = "reasoning: the rule of a growing array, the other way round (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md A13.7)",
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
              origin = "to_measure: bench/scene-document B3; each level costs one entry of the stack of a resolution; the depth of the scenes of the example is read by the bench, and the bound revised if they come within a factor of four",
              sources = "project", writer = author,
              takes_effect = reload(scene, reason = "the depth of the compositions is checked when a document is opened"))]
    pub max_depth: u32,

    /// How many texts of overrides that no resolution uses any more the decoded values keep
    /// per text used, before they are compacted.
    #[reflect(range(1..=16), unit = "ratio")]
    #[setting(default = 1, machine = none,
              origin = "reasoning: keeps the decoded values under twice what serves, without a compaction at each change (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md A16.2)",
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
        self.roots.texts()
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

/// The settings of the domain `scene.query`: the lookups of a document.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "scene.query_settings", version = 1, default)]
#[settings(domain = "scene.query", group = none)]
pub struct SceneQuerySettings {
    /// The ancestors a readable path is written from at a time, held on the stack. A path that
    /// fits the window takes one walk up from its object; past it, each further window takes
    /// one more, so the cost grows as the depth squared over twice the window. The path is the
    /// same whatever the window. The window takes on the stack the size of one ancestor, the
    /// index of a record, times the window this build was compiled with.
    #[reflect(range(QUERY_ANCESTOR_WINDOW_LEAST..=QUERY_ANCESTOR_WINDOW_MOST), unit = "count(ancestors)")]
    #[setting(default = QUERY_ANCESTOR_WINDOW_DEFAULT, machine = none,
              origin = "reasoning: the hierarchy of a scene nearly always holds in 64 levels, so one walk up per path written, for four bytes of stack per ancestor",
              writer = author,
              takes_effect = build(value = QUERY_ANCESTOR_WINDOW_SETTING.value(),
                                   reason = "the window is the length of an array on the stack of a lookup"))]
    pub ancestor_window: u64,
}

/// A value of a setting of the scene given out of its range to a constructor open to the code
/// without the registry
/// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`
/// points 8 (f) and 10 (d);
/// `001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`
/// point 14): refused with the range its declaration gives, never taken in silence.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SettingOutOfRange {
    /// The setting, as its declaration names it.
    pub setting: &'static str,
    /// The value given.
    pub value: u64,
    /// The least value the declaration admits.
    pub least: u64,
    /// The most.
    pub most: u64,
}

impl SettingOutOfRange {
    /// Refuses `value` of `setting` out of `range`, the range its declaration gives.
    ///
    /// # Errors
    ///
    /// The refusal, with the range.
    pub(crate) fn check<T: Copy + PartialOrd + Into<u64>>(
        setting: SettingRef,
        value: T,
        range: &RangeInclusive<T>,
    ) -> Result<(), Self> {
        if range.contains(&value) {
            return Ok(());
        }
        Err(Self {
            setting: setting.name(),
            value: value.into(),
            least: (*range.start()).into(),
            most: (*range.end()).into(),
        })
    }
}

impl HasErrorCode for SettingOutOfRange {
    fn code(&self) -> ErrorCode {
        t3dd_settings::codes::OUT_OF_RANGE
    }
}

impl core::fmt::Display for SettingOutOfRange {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        t3dd_base::write_code_head(f, self.code())?;
        write!(
            f,
            "{} is {}, out of its range {} to {}; give a value within the range",
            self.setting, self.value, self.least, self.most
        )
    }
}

impl std::error::Error for SettingOutOfRange {}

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
        SceneQuerySettings::DECL,
    ];
}

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, StableId};
    use t3dd_reflect::{NumericRange, Reflected, TypeDesc};
    use t3dd_settings::test_support::{common_value as value, registry_of_sets};
    use t3dd_settings::{FactSet, SettingValue, SettingsError, SettingsRegistry};

    use super::*;
    use crate::compose::{CatalogLimits, ComposeError, DocumentCatalog, ResolveLimits};
    use crate::diff::{DiffWindow, SceneDiff};
    use crate::document::{DocumentKey, DocumentLimits};
    use crate::format::syntax::{SourceTree, SyntaxReader};
    use crate::index::DocumentIndex;
    use crate::test_support::MemoryFiles;

    use t3dd_base::test_support::Outcome;

    /// A registry of the sets of the scene, the project file giving `values`.
    fn registry(values: &[(&str, SettingValue)]) -> Result<SettingsRegistry, SettingsError> {
        let sets: Vec<_> = SceneDocumentSettings::SETS
            .iter()
            .map(|set| ("scene", *set))
            .collect();
        registry_of_sets(HostKind::Tool, &sets, FactSet::new(), Some(values))
    }

    #[test]
    fn defaults_are_those_the_merged_lots_ran_with() -> Outcome {
        // The values the lots wrote before their settings were declared: nothing changes.
        assert_eq!(CatalogLimits::default(), CatalogLimits::new(1_024, 65_536)?);
        assert_eq!(ResolveLimits::default(), ResolveLimits::new(32, 1)?);
        assert_eq!(DocumentLimits::default(), DocumentLimits::new(256)?);
        assert_eq!(DiffWindow::default().skip(), 0);
        assert_eq!(DiffWindow::default().limit().get(), 10_000);
        let settings = SceneDocumentSettings::default();
        assert_eq!(settings.documents.compact_dead_factor, 2);
        assert_eq!(settings.index.root_paths(), ["scenes"]);
        assert_eq!(QUERY_ANCESTOR_WINDOW_DEFAULT, 64);
        assert_eq!(
            settings.query.ancestor_window,
            QUERY_ANCESTOR_WINDOW_SETTING.value()
        );
        // The window the walk of the ancestors reads is the value the build gave the setting.
        assert_eq!(
            u64::try_from(QUERY_ANCESTOR_WINDOW),
            Ok(QUERY_ANCESTOR_WINDOW_SETTING.value())
        );
        Ok(())
    }

    #[test]
    fn every_set_freezes_and_resolves_to_its_defaults() -> Outcome {
        let registry = registry(&[])?;
        let defaults = SceneDocumentSettings::default();
        let expected = [
            (
                SceneDocumentsSettings::CAPACITY_NAME,
                defaults.documents.capacity,
            ),
            (SceneDocumentsSettings::LIMIT_NAME, defaults.documents.limit),
            (
                SceneDocumentsSettings::COMPACT_DEAD_FACTOR_NAME,
                defaults.documents.compact_dead_factor,
            ),
            (
                SceneCompositionSettings::MAX_DEPTH_NAME,
                defaults.composition.max_depth,
            ),
            (
                SceneCompositionSettings::DECODED_KEEP_RATIO_NAME,
                defaults.composition.decoded_keep_ratio,
            ),
            (
                SceneSourceKeySettings::MAX_BYTES_NAME,
                defaults.source_key.max_bytes,
            ),
        ];
        for (name, default) in expected {
            assert_eq!(
                value(&registry, name),
                Some(SettingValue::Unsigned(u64::from(default))),
                "{name}"
            );
        }
        assert_eq!(
            value(&registry, SceneDiffSettings::MAX_ENTRIES_NAME),
            Some(SettingValue::Unsigned(defaults.diff.max_entries))
        );
        assert_eq!(
            value(&registry, SceneQuerySettings::ANCESTOR_WINDOW_NAME),
            Some(SettingValue::Unsigned(
                QUERY_ANCESTOR_WINDOW_SETTING.value()
            ))
        );
        assert!(value(&registry, SceneIndexSettings::ROOTS_NAME).is_some());
        // The key the build names in its refusal is the name the derivation gives.
        assert_eq!(
            SceneQuerySettings::ANCESTOR_WINDOW
                .decl()
                .map(|setting| setting.name),
            Some(QUERY_ANCESTOR_WINDOW_SETTING.key())
        );
        Ok(())
    }

    /// The least value the declaration of the field `field` of `desc` admits.
    fn least(desc: &TypeDesc, field: &str) -> Result<u64, &'static str> {
        match desc
            .fields
            .iter()
            .find(|declared| declared.name == field)
            .and_then(|declared| declared.range)
        {
            Some(NumericRange::Unsigned { min, .. }) => Ok(min),
            _ => Err("a field of unsigned bounds"),
        }
    }

    #[test]
    fn the_catalog_follows_its_settings() -> Outcome {
        // The least values the declarations admit, and one more for the room.
        let desc = SceneDocumentsSettings::TYPE_DESC;
        let capacity = u32::try_from(least(desc, "capacity")? + 1)?;
        let limit = u32::try_from(least(desc, "limit")?)?;
        let mut settings = SceneDocumentSettings::default();
        settings.documents.capacity = capacity;
        settings.documents.limit = limit;
        let mut catalog = DocumentCatalog::new(CatalogLimits::from_settings(&settings))?;
        assert_eq!(catalog.capacity(), capacity);
        let key = |rank: u32| DocumentKey(StableId::from_parts(1, u64::from(rank)));
        for rank in 0..limit {
            catalog.open(key(rank))?;
        }
        assert_eq!(
            catalog.open(key(limit)),
            Err(ComposeError::TooManyDocuments {
                count: limit,
                limit
            })
        );
        let defaults = DocumentCatalog::new(CatalogLimits::default())?;
        assert_eq!(defaults.capacity(), 1_024);
        Ok(())
    }

    /// Each constructor open to the code without the registry refuses a value out of the
    /// range of its setting, with that range; the setters too, the value before kept.
    #[test]
    fn limits_out_of_range_are_refused() -> Outcome {
        let refused = |result: Result<(), SettingOutOfRange>, setting: &str| {
            assert_eq!(result.err().map(|error| error.setting), Some(setting));
        };
        refused(
            CatalogLimits::new(15, 65_536).map(|_| ()),
            SceneDocumentsSettings::CAPACITY_NAME,
        );
        refused(
            CatalogLimits::new(1_024, 1_023).map(|_| ()),
            SceneDocumentsSettings::LIMIT_NAME,
        );
        refused(
            ResolveLimits::new(0, 1).map(|_| ()),
            SceneCompositionSettings::MAX_DEPTH_NAME,
        );
        refused(
            ResolveLimits::new(32, 17).map(|_| ()),
            SceneCompositionSettings::DECODED_KEEP_RATIO_NAME,
        );
        refused(
            DocumentLimits::new(15).map(|_| ()),
            SceneSourceKeySettings::MAX_BYTES_NAME,
        );
        refused(DiffWindow::new(0, 0).map(|_| ()), crate::diff::PAGE_LIMIT);
        let mut catalog = DocumentCatalog::new(CatalogLimits::default())?;
        refused(catalog.set_limit(1), SceneDocumentsSettings::LIMIT_NAME);
        let mut document = crate::document::Document::new();
        refused(
            document.set_compact_dead_factor(65),
            SceneDocumentsSettings::COMPACT_DEAD_FACTOR_NAME,
        );
        let error = ResolveLimits::new(0, 1).err().ok_or("refused")?;
        assert_eq!(error.code(), t3dd_settings::codes::OUT_OF_RANGE);
        assert_eq!((error.least, error.most), (1, 1_024));
        Ok(())
    }

    #[test]
    fn the_limits_follow_their_settings() -> Outcome {
        let mut settings = SceneDocumentSettings::default();
        settings.composition.max_depth = 3;
        settings.composition.decoded_keep_ratio = 7;
        settings.source_key.max_bytes = 16;
        assert_eq!(
            ResolveLimits::from_settings(&settings),
            ResolveLimits::new(3, 7)?
        );
        assert_eq!(
            DocumentLimits::from_settings(&settings),
            DocumentLimits::new(16)?
        );
        Ok(())
    }

    #[test]
    fn the_diff_window_follows_its_setting() -> Outcome {
        let mut reader = SyntaxReader::new();
        let mut before = SourceTree::new();
        reader.read("format = \"t3dd.scene.v1\"\n", &mut before)?;
        // The least page the declaration admits, and one object more than it.
        let max_entries = least(SceneDiffSettings::TYPE_DESC, "max_entries")?;
        let added = max_entries + 1;
        let mut text = String::from("format = \"t3dd.scene.v1\"\n");
        for rank in 0..added {
            text.push_str(&format!(
                "\n[[object]]\nid = \"0000000000000001-{:016x}\"\norder = \"a0\"\n",
                rank + 1
            ));
        }
        let mut after = SourceTree::new();
        reader.read(&text, &mut after)?;
        let mut settings = SceneDocumentSettings::default();
        settings.diff.max_entries = max_entries;
        let window = DiffWindow::from_settings(&settings);
        let mut given = 0;
        let report = SceneDiff::new().diff(&before, &after, window, &mut |_| given += 1);
        assert_eq!(
            (report.total, report.given, given),
            (added, max_entries, max_entries)
        );
        assert_eq!(report.next(window), Some(max_entries));
        let all = SceneDiff::new().diff(&before, &after, DiffWindow::default(), &mut |_| {});
        assert_eq!((all.total, all.given), (added, added));
        Ok(())
    }

    #[test]
    fn the_index_lists_the_roots_of_its_setting() {
        let mut files = MemoryFiles::new(&[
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
