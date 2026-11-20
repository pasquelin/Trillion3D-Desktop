//! The manifest of a game: its dependencies on the crates of modules are its choice of
//! modules, with no second list (docs/design/core.md §3.6). A module marked `test` or
//! `development` is an optional dependency turned on by the game's feature of that mark
//! (§3.2). The manifest is edited in place: what this crate does not touch keeps its text
//! and its comments. The dependencies are kept in the order of their names, one per line,
//! so that two branches that each add a module merge without a conflict (§3.15).

use std::path::{Path, PathBuf};

use t3dd_base::{EngineError, MessageTemplate};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, TableLike, Value, value};

use crate::catalog::ModuleCatalog;
use crate::codes;
use crate::error::{fail, io_failed, path, text};
use crate::only_in::{DEPENDENCY_PREFIX, DEVELOPMENT_FEATURE, OnlyIn, TEST_FEATURE};

/// The file of a package's manifest.
pub const MANIFEST_FILE: &str = "Cargo.toml";

/// The tables and keys of a manifest this crate reads and writes.
const PACKAGE: &str = "package";
const NAME: &str = "name";
const VERSION: &str = "version";
const EDITION: &str = "edition";
const DEPENDENCIES: &str = "dependencies";
const FEATURES: &str = "features";
const OPTIONAL: &str = "optional";
const PATH: &str = "path";
const RENAMED_PACKAGE: &str = "package";

/// The version a new game starts at, as Cargo gives a new package.
const NEW_GAME_VERSION: &str = "0.1.0";

/// The edition of Rust a new game is written in: the engine's.
const GAME_EDITION: &str = "2024";

/// A module the game takes, with its mark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TakenModule {
    /// The module.
    pub name: String,
    /// The key of its dependency in the manifest.
    pub key: String,
    /// Its mark.
    pub only_in: OnlyIn,
}

/// The manifest of a game, read and edited in place.
#[derive(Clone, Debug)]
pub(crate) struct GameManifest {
    path: PathBuf,
    document: DocumentMut,
}

static INVALID_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the manifest {path} cannot be read: {reason}",
    &["path", "reason"],
    None,
    None,
);

impl GameManifest {
    /// Reads the manifest of the game whose root is `root`.
    pub fn read(root: &Path) -> Result<Self, EngineError> {
        let at = root.join(MANIFEST_FILE);
        let written =
            std::fs::read_to_string(&at).map_err(|error| io_failed("read", &at, &error))?;
        Self::from_text(at, &written)
    }

    /// Reads a manifest from its text.
    pub fn from_text(at: PathBuf, written: &str) -> Result<Self, EngineError> {
        let document: DocumentMut = written
            .parse()
            .map_err(|error: toml_edit::TomlError| invalid(&at, error.message()))?;
        let manifest = Self { path: at, document };
        for table in [DEPENDENCIES, FEATURES] {
            if manifest
                .document
                .get(table)
                .is_some_and(|item| !item.is_table_like())
            {
                return Err(invalid(
                    &manifest.path,
                    &format!("`{table}` is not a table"),
                ));
            }
        }
        Ok(manifest)
    }

    /// The manifest of a new game named `name`, with no dependency yet.
    pub fn new_game(at: PathBuf, name: &str) -> Self {
        let mut document = DocumentMut::new();
        let mut package = Table::new();
        package.insert(NAME, value(name));
        package.insert(VERSION, value(NEW_GAME_VERSION));
        package.insert(EDITION, value(GAME_EDITION));
        document.insert(PACKAGE, Item::Table(package));
        document.insert(DEPENDENCIES, Item::Table(Table::new()));
        let mut features = Table::new();
        features.insert(
            DEVELOPMENT_FEATURE,
            value(std::iter::once(TEST_FEATURE).collect::<Array>()),
        );
        features.insert(TEST_FEATURE, value(Array::new()));
        document.insert(FEATURES, Item::Table(features));
        Self { path: at, document }
    }

    /// Where the manifest is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The text of the manifest.
    pub fn to_text(&self) -> String {
        self.document.to_string()
    }

    /// The modules the game takes, with their marks, in the order of their names. A
    /// dependency turned on by another feature of the game than the two of the marks is not
    /// a module the game takes with a mark: the generated list still finds it in the graph.
    pub fn taken(&self, catalog: &ModuleCatalog) -> Vec<TakenModule> {
        let Some(dependencies) = self
            .document
            .get(DEPENDENCIES)
            .and_then(Item::as_table_like)
        else {
            return Vec::new();
        };
        let mut taken = Vec::new();
        for (key, item) in dependencies.iter() {
            let crate_name = item
                .get(RENAMED_PACKAGE)
                .and_then(Item::as_str)
                .unwrap_or(key);
            let Some(module) = catalog.module_of_crate(crate_name) else {
                continue;
            };
            let optional = item.get(OPTIONAL).and_then(Item::as_bool).unwrap_or(false);
            let only_in = if !optional {
                OnlyIn::All
            } else if self.feature_turns_on(TEST_FEATURE, key) {
                OnlyIn::Test
            } else if self.feature_turns_on(DEVELOPMENT_FEATURE, key) {
                OnlyIn::Development
            } else {
                continue;
            };
            taken.push(TakenModule {
                name: module.name.clone(),
                key: key.to_owned(),
                only_in,
            });
        }
        taken.sort_by(|left, right| left.name.cmp(&right.name));
        taken
    }

    /// Whether the feature `feature` of the game turns on its dependency `key`.
    fn feature_turns_on(&self, feature: &str, key: &str) -> bool {
        self.feature_entries(feature)
            .iter()
            .any(|entry| entry.strip_prefix(DEPENDENCY_PREFIX).unwrap_or(entry) == key)
    }

    /// The entries of the feature `feature`; none when the game has no such feature.
    fn feature_entries(&self, feature: &str) -> Vec<String> {
        self.document
            .get(FEATURES)
            .and_then(|features| features.get(feature))
            .and_then(Item::as_array)
            .map(|array| {
                array
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The table `name` (the dependencies or the features), created if absent.
    fn table_mut(&mut self, name: &str) -> Result<&mut dyn TableLike, EngineError> {
        let at = &self.path;
        self.document
            .entry(name)
            .or_insert_with(|| Item::Table(Table::new()))
            .as_table_like_mut()
            .ok_or_else(|| invalid(at, &format!("`{name}` is not a table")))
    }

    /// Adds a dependency on the crate `key` at `dependency_path`, kept in the outputs of
    /// `mark`; the dependencies stay in the order of their names.
    pub fn add_dependency(
        &mut self,
        key: &str,
        dependency_path: &str,
        mark: OnlyIn,
    ) -> Result<(), EngineError> {
        let mut entry = InlineTable::new();
        entry.insert(PATH, Value::from(dependency_path));
        if mark != OnlyIn::All {
            entry.insert(OPTIONAL, Value::from(true));
        }
        let dependencies = self.table_mut(DEPENDENCIES)?;
        dependencies.insert(key, Item::Value(Value::InlineTable(entry)));
        dependencies.sort_values();
        self.mark_in_features(key, mark)
    }

    /// Gives the taken dependency `key` the mark `mark`.
    pub fn set_mark(&mut self, key: &str, mark: OnlyIn) -> Result<(), EngineError> {
        if let Some(entry) = self
            .table_mut(DEPENDENCIES)?
            .get_mut(key)
            .and_then(Item::as_table_like_mut)
        {
            if mark == OnlyIn::All {
                entry.remove(OPTIONAL);
            } else {
                entry.insert(OPTIONAL, value(true));
            }
        }
        self.mark_in_features(key, mark)
    }

    /// Puts the dependency `key` in the feature of `mark` only.
    fn mark_in_features(&mut self, key: &str, mark: OnlyIn) -> Result<(), EngineError> {
        self.ensure_output_features()?;
        for feature in [TEST_FEATURE, DEVELOPMENT_FEATURE] {
            self.edit_feature(feature, |entries| {
                entries
                    .retain(|entry| entry.strip_prefix(DEPENDENCY_PREFIX).unwrap_or(entry) != key);
            })?;
        }
        if let Some(feature) = mark.feature() {
            let entry = format!("{DEPENDENCY_PREFIX}{key}");
            self.edit_feature(feature, |entries| entries.push(entry))?;
        }
        Ok(())
    }

    /// Removes the dependency `key`, and every entry of a feature that names it; gives the
    /// features that named it, in the order of their names.
    pub fn remove_dependency(&mut self, key: &str) -> Result<Vec<String>, EngineError> {
        self.table_mut(DEPENDENCIES)?.remove(key);
        let names_it = |entry: &str| {
            let entry = entry.strip_prefix(DEPENDENCY_PREFIX).unwrap_or(entry);
            let named = entry.split_once('/').map_or(entry, |(named, _)| named);
            named.strip_suffix('?').unwrap_or(named) == key
        };
        let mut features: Vec<String> = self
            .table_mut(FEATURES)?
            .iter()
            .filter(|(_, item)| {
                item.as_array()
                    .is_some_and(|array| array.iter().filter_map(Value::as_str).any(&names_it))
            })
            .map(|(name, _)| name.to_owned())
            .collect();
        features.sort();
        for feature in &features {
            self.edit_feature(feature, |entries| entries.retain(|entry| !names_it(entry)))?;
        }
        Ok(features)
    }

    /// Makes sure the game has its two features, the development one turning on the test
    /// one: the outputs are built by naming them.
    pub fn ensure_output_features(&mut self) -> Result<(), EngineError> {
        for feature in [DEVELOPMENT_FEATURE, TEST_FEATURE] {
            let features = self.table_mut(FEATURES)?;
            if !features.get(feature).is_some_and(Item::is_array) {
                features.insert(feature, value(Array::new()));
            }
        }
        self.edit_feature(DEVELOPMENT_FEATURE, |entries| {
            if !entries.iter().any(|entry| entry == TEST_FEATURE) {
                entries.push(TEST_FEATURE.to_owned());
            }
        })
    }

    /// Edits the entries of `feature`, then writes them back in a fixed order: the test
    /// feature first, then the others by name.
    fn edit_feature(
        &mut self,
        feature: &str,
        edit: impl FnOnce(&mut Vec<String>),
    ) -> Result<(), EngineError> {
        let features = self.table_mut(FEATURES)?;
        let mut entries: Vec<String> = features
            .get(feature)
            .and_then(Item::as_array)
            .map(|array| {
                array
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        edit(&mut entries);
        entries.sort_by(|left, right| {
            (left != TEST_FEATURE, left.as_str()).cmp(&(right != TEST_FEATURE, right.as_str()))
        });
        entries.dedup();
        features.insert(
            feature,
            value(entries.iter().map(String::as_str).collect::<Array>()),
        );
        Ok(())
    }
}

/// The manifest at `at` cannot be read.
fn invalid(at: &Path, reason: &str) -> EngineError {
    fail(
        codes::MANIFEST_INVALID,
        &INVALID_TEMPLATE,
        vec![("path", path(at)), ("reason", text(reason))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::tests::sample;

    fn manifest(written: &str) -> Result<GameManifest, EngineError> {
        GameManifest::from_text(PathBuf::from("game/Cargo.toml"), written)
    }

    #[test]
    fn marks_are_read_from_optional_dependencies_and_features() -> Result<(), EngineError> {
        let game = manifest(
            "[package]\nname = \"game\"\n\n[dependencies]\n# the scene\nt3dd_scene = { path = \"../e/crates/t3dd_scene\" }\nt3dd_link = { path = \"../e/crates/t3dd_link\", optional = true }\nt3dd_inspector = { path = \"../e/crates/t3dd_inspector\", optional = true }\nserde = \"1\"\n\n[features]\nt3dd-development = [\"t3dd-test\", \"dep:t3dd_inspector\"]\nt3dd-test = [\"dep:t3dd_link\"]\n",
        )?;
        let taken: Vec<(String, OnlyIn)> = game
            .taken(&sample())
            .into_iter()
            .map(|module| (module.name, module.only_in))
            .collect();
        assert_eq!(
            taken,
            [
                (String::from("inspector"), OnlyIn::Development),
                (String::from("link"), OnlyIn::Test),
                (String::from("scene"), OnlyIn::All),
            ]
        );
        Ok(())
    }

    #[test]
    fn module_manifest_lines_sorted() -> Result<(), EngineError> {
        let mut game =
            manifest("[package]\nname = \"game\" # the game\n\n[dependencies]\nserde = \"1\"\n")?;
        game.add_dependency("t3dd_sky", "../e/crates/t3dd_sky", OnlyIn::All)?;
        game.add_dependency("t3dd_link", "../e/crates/t3dd_link", OnlyIn::Test)?;
        game.add_dependency("t3dd_scene", "../e/crates/t3dd_scene", OnlyIn::All)?;
        game.add_dependency(
            "t3dd_inspector",
            "../e/crates/t3dd_inspector",
            OnlyIn::Development,
        )?;
        game.add_dependency("t3dd_renderer", "../e/crates/t3dd_renderer", OnlyIn::All)?;
        assert_eq!(game.remove_dependency("t3dd_sky")?, Vec::<String>::new());
        game.add_dependency("t3dd_sky", "../e/crates/t3dd_sky", OnlyIn::All)?;
        assert_eq!(game.remove_dependency("t3dd_link")?, [TEST_FEATURE]);
        game.add_dependency("t3dd_link", "../e/crates/t3dd_link", OnlyIn::Test)?;
        assert_eq!(
            game.to_text(),
            "[package]\nname = \"game\" # the game\n\n[dependencies]\nserde = \"1\"\n\
             t3dd_inspector = { path = \"../e/crates/t3dd_inspector\", optional = true }\n\
             t3dd_link = { path = \"../e/crates/t3dd_link\", optional = true }\n\
             t3dd_renderer = { path = \"../e/crates/t3dd_renderer\" }\n\
             t3dd_scene = { path = \"../e/crates/t3dd_scene\" }\n\
             t3dd_sky = { path = \"../e/crates/t3dd_sky\" }\n\n\
             [features]\nt3dd-development = [\"t3dd-test\", \"dep:t3dd_inspector\"]\n\
             t3dd-test = [\"dep:t3dd_link\"]\n"
        );
        Ok(())
    }

    #[test]
    fn set_mark_moves_a_module_between_outputs() -> Result<(), EngineError> {
        let mut game = GameManifest::new_game(PathBuf::from("game/Cargo.toml"), "game");
        game.add_dependency("t3dd_link", "../e/crates/t3dd_link", OnlyIn::Test)?;
        game.set_mark("t3dd_link", OnlyIn::Development)?;
        let catalog = sample();
        assert_eq!(game.taken(&catalog)[0].only_in, OnlyIn::Development);
        game.set_mark("t3dd_link", OnlyIn::All)?;
        assert_eq!(game.taken(&catalog)[0].only_in, OnlyIn::All);
        assert!(
            game.to_text()
                .contains("t3dd_link = { path = \"../e/crates/t3dd_link\" }")
        );
        assert!(game.to_text().contains("t3dd-test = []"));
        Ok(())
    }

    #[test]
    fn removal_says_which_features_named_the_module() -> Result<(), EngineError> {
        let mut game = manifest(
            "[package]\nname = \"game\"\n[dependencies]\nt3dd_net = { path = \"n\", optional = true }\n[features]\nt3dd-development = [\"t3dd-test\"]\nt3dd-test = [\"dep:t3dd_net\"]\nmultiplayer = [\"t3dd_net?/rollback\", \"other\"]\nother = []\n",
        )?;
        assert_eq!(
            game.remove_dependency("t3dd_net")?,
            ["multiplayer", "t3dd-test"]
        );
        assert!(game.to_text().contains("multiplayer = [\"other\"]"));
        assert_eq!(
            manifest("dependencies = 3")
                .map_err(|error| error.code)
                .err(),
            Some(codes::MANIFEST_INVALID)
        );
        Ok(())
    }
}
