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
            .any(|entry| entry.strip_prefix(DEPENDENCY_PREFIX).unwrap_or(entry) == key)
    }

    /// The entries of the feature `feature`; none when the game has no such feature.
    fn feature_entries(&self, feature: &str) -> impl Iterator<Item = &str> {
        self.document
            .get(FEATURES)
            .and_then(|features| features.get(feature))
            .and_then(Item::as_array)
            .into_iter()
            .flat_map(|array| array.iter().filter_map(Value::as_str))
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

    /// The key the game's manifest gives its dependency on the crate `crate_name`, whether
    /// under its own name or renamed; none when the game does not depend on it.
    pub fn dependency_key(&self, crate_name: &str) -> Option<String> {
        let dependencies = self.document.get(DEPENDENCIES)?.as_table_like()?;
        dependencies.iter().find_map(|(key, item)| {
            let named = item
                .get(RENAMED_PACKAGE)
                .and_then(Item::as_str)
                .unwrap_or(key);
            (named == crate_name).then(|| key.to_owned())
        })
    }

    /// Takes the crate `crate_name`, kept in the outputs of `mark`; gives the key of its
    /// dependency. A dependency on it already there, under any key, keeps its entry (its
    /// version, path, features): only whether it is optional and the features of the marks
    /// change. A new one is `{ path = … }`, among the dependencies in the order of their
    /// names.
    pub fn add_dependency(
        &mut self,
        crate_name: &str,
        dependency_path: &str,
        mark: OnlyIn,
    ) -> Result<String, EngineError> {
        if let Some(key) = self.dependency_key(crate_name) {
            self.set_mark(&key, mark)?;
            return Ok(key);
        }
        let mut entry = InlineTable::new();
        entry.insert(PATH, Value::from(dependency_path));
        if mark != OnlyIn::All {
            entry.insert(OPTIONAL, Value::from(true));
        }
        let dependencies = self.table_mut(DEPENDENCIES)?;
        dependencies.insert(crate_name, Item::Value(Value::InlineTable(entry)));
        dependencies.sort_values();
        self.mark_in_features(crate_name, mark)?;
        Ok(crate_name.to_owned())
    }

    /// Gives the taken dependency `key` the mark `mark`. Kept in every output, it is no
    /// longer optional: what the features said of it as an optional dependency is said of
    /// it as a plain one (`key?/feature` becomes `key/feature`, `dep:key` goes).
    pub fn set_mark(&mut self, key: &str, mark: OnlyIn) -> Result<(), EngineError> {
        let optional = mark != OnlyIn::All;
        if let Some(entry) = self.table_mut(DEPENDENCIES)?.get_mut(key) {
            set_optional(entry, optional);
        }
        self.mark_in_features(key, mark)?;
        if !optional {
            let weak = format!("{key}?/");
            let turned_on = format!("{DEPENDENCY_PREFIX}{key}");
            for feature in self.feature_names() {
                self.edit_feature(&feature, |entries| {
                    entries.retain(|entry| entry.as_str() != Some(turned_on.as_str()));
                    for entry in entries.iter_mut() {
                        if let Some(rest) = entry.as_str().and_then(|text| text.strip_prefix(&weak))
                        {
                            let plain = format!("{key}/{rest}");
                            let decor = entry.decor().clone();
                            *entry = Value::from(plain);
                            *entry.decor_mut() = decor;
                        }
                    }
                })?;
            }
        }
        Ok(())
    }

    /// The names of the features the game declares.
    fn feature_names(&self) -> Vec<String> {
        self.document
            .get(FEATURES)
            .and_then(Item::as_table_like)
            .map(|features| features.iter().map(|(name, _)| name.to_owned()).collect())
            .unwrap_or_default()
    }

    /// Puts the dependency `key` in the feature of `mark` only.
    fn mark_in_features(&mut self, key: &str, mark: OnlyIn) -> Result<(), EngineError> {
        self.ensure_output_features()?;
        let turned_on = format!("{DEPENDENCY_PREFIX}{key}");
        for feature in [TEST_FEATURE, DEVELOPMENT_FEATURE] {
            let wanted = mark.feature() == Some(feature);
            self.edit_feature(feature, |entries| {
                entries.retain(|entry| {
                    let named = entry
                        .as_str()
                        .map(|text| text.strip_prefix(DEPENDENCY_PREFIX).unwrap_or(text));
                    named != Some(key) || (wanted && entry.as_str() == Some(turned_on.as_str()))
                });
                if wanted
                    && !entries
                        .iter()
                        .any(|entry| entry.as_str() == Some(turned_on.as_str()))
                {
                    insert_in_order(entries, &turned_on);
                }
            })?;
        }
        Ok(())
    }

    /// Removes the dependency `key`, and every entry of a feature that names it; gives the
    /// features that named it, in the order of their names. A game without features is left
    /// without them.
    pub fn remove_dependency(&mut self, key: &str) -> Result<Vec<String>, EngineError> {
        self.table_mut(DEPENDENCIES)?.remove(key);
        let names_it = |entry: &str| {
            let entry = entry.strip_prefix(DEPENDENCY_PREFIX).unwrap_or(entry);
            let named = entry.split_once('/').map_or(entry, |(named, _)| named);
            named.strip_suffix('?').unwrap_or(named) == key
        };
        let mut features: Vec<String> = Vec::new();
        for feature in self.feature_names() {
            if self.feature_entries(&feature).any(names_it) {
                self.edit_feature(&feature, |entries| {
                    entries.retain(|entry| !entry.as_str().is_some_and(names_it));
                })?;
                features.push(feature);
            }
        }
        features.sort();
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
            if !entries
                .iter()
                .any(|entry| entry.as_str() == Some(TEST_FEATURE))
            {
                entries.insert_formatted(0, Value::from(TEST_FEATURE));
            }
        })
    }

    /// Edits the list of the feature `feature` in place: what this crate does not touch
    /// keeps its order and its comments. A list that changed and holds a dependency is
    /// written one entry per line, with a comma after the last, so that two branches that
    /// each add one merge without a conflict. Nothing is written when nothing changed.
    fn edit_feature(
        &mut self,
        feature: &str,
        edit: impl FnOnce(&mut Array),
    ) -> Result<(), EngineError> {
        let at = &self.path;
        let Some(features) = self.document.get_mut(FEATURES) else {
            return Ok(());
        };
        let Some(array) = features
            .as_table_like_mut()
            .ok_or_else(|| invalid(at, &format!("`{FEATURES}` is not a table")))?
            .get_mut(feature)
            .and_then(Item::as_array_mut)
        else {
            return Ok(());
        };
        let before = array.clone();
        edit(array);
        let same = before.len() == array.len()
            && before
                .iter()
                .zip(array.iter())
                .all(|(old, new)| old.as_str() == new.as_str());
        if same {
            *array = before;
            return Ok(());
        }
        lay_out(array);
        Ok(())
    }
}

/// The text before each entry of a list written one entry per line.
const LIST_ENTRY_PREFIX: &str = "\n    ";

/// The text after the last entry of a list written one entry per line.
const LIST_END: &str = "\n";

/// Lays `array` out one entry per line, with a comma after the last, once it names a
/// dependency; an empty one is `[]`. An entry that has its own line keeps its comments.
fn lay_out(array: &mut Array) {
    let multiline = array
        .trailing()
        .as_str()
        .is_some_and(|end| end.contains('\n'))
        || array.iter().any(|entry| {
            entry
                .decor()
                .prefix()
                .and_then(|prefix| prefix.as_str())
                .is_some_and(|prefix| prefix.contains('\n'))
        });
    if array.is_empty() {
        array.set_trailing("");
        array.set_trailing_comma(false);
        return;
    }
    let names_dependency = array.iter().any(|entry| {
        entry
            .as_str()
            .is_some_and(|text| text.starts_with(DEPENDENCY_PREFIX) || text.contains('/'))
    });
    if !names_dependency {
        // A list on one line stays on one line, written again around what is left.
        if !multiline {
            array.fmt();
        }
        return;
    }
    for entry in array.iter_mut() {
        let on_its_line = entry
            .decor()
            .prefix()
            .and_then(|prefix| prefix.as_str())
            .is_some_and(|prefix| prefix.contains('\n'));
        if !on_its_line {
            entry.decor_mut().set_prefix(LIST_ENTRY_PREFIX);
        }
    }
    let ends_on_its_line = array
        .trailing()
        .as_str()
        .is_some_and(|end| end.contains('\n'));
    if !ends_on_its_line {
        array.set_trailing(LIST_END);
    }
    array.set_trailing_comma(true);
}

/// Inserts `entry` into `array` before the first entry that comes after it by name, the
/// test feature always first: the place two branches give the same entry is the same.
fn insert_in_order(array: &mut Array, entry: &str) {
    let at = array
        .iter()
        .position(|known| {
            known
                .as_str()
                .is_some_and(|known| known != TEST_FEATURE && known > entry)
        })
        .unwrap_or(array.len());
    let mut value = Value::from(entry);
    value.decor_mut().set_prefix(LIST_ENTRY_PREFIX);
    array.insert_formatted(at, value);
}

/// Makes the dependency `entry` optional or not. A dependency written as a bare version
/// (`x = "0.1"`) becomes a table to be optional.
fn set_optional(entry: &mut Item, optional: bool) {
    if let Some(version) = entry.as_str().map(str::to_owned) {
        if optional {
            let mut table = InlineTable::new();
            table.insert(VERSION, Value::from(version));
            table.insert(OPTIONAL, Value::from(true));
            let decor = entry.as_value().map(|value| value.decor().clone());
            let mut replaced = Value::InlineTable(table);
            if let Some(decor) = decor {
                *replaced.decor_mut() = decor;
            }
            *entry = Item::Value(replaced);
        }
        return;
    }
    if let Some(table) = entry.as_table_like_mut() {
        if optional {
            table.insert(OPTIONAL, value(true));
        } else if table.remove(OPTIONAL).is_some() {
            table.fmt();
        }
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
        game.add_dependency("t3dd_audio", "../e/crates/t3dd_audio", OnlyIn::Test)?;
        assert_eq!(
            game.to_text(),
            "[package]\nname = \"game\" # the game\n\n[dependencies]\nserde = \"1\"\n\
             t3dd_audio = { path = \"../e/crates/t3dd_audio\", optional = true }\n\
             t3dd_inspector = { path = \"../e/crates/t3dd_inspector\", optional = true }\n\
             t3dd_link = { path = \"../e/crates/t3dd_link\", optional = true }\n\
             t3dd_renderer = { path = \"../e/crates/t3dd_renderer\" }\n\
             t3dd_scene = { path = \"../e/crates/t3dd_scene\" }\n\
             t3dd_sky = { path = \"../e/crates/t3dd_sky\" }\n\n\
             [features]\nt3dd-development = [\n    \"t3dd-test\",\n    \"dep:t3dd_inspector\",\n]\n\
             t3dd-test = [\n    \"dep:t3dd_audio\",\n    \"dep:t3dd_link\",\n]\n"
        );
        Ok(())
    }

    #[test]
    fn two_branches_adding_a_module_each_touch_other_lines() -> Result<(), EngineError> {
        let base = "[package]\nname = \"game\"\n\n[dependencies]\n\n[features]\nt3dd-development = [\"t3dd-test\"]\nt3dd-test = [\n    \"dep:t3dd_link\",\n]\n";
        let mut left = manifest(base)?;
        left.add_dependency("t3dd_audio", "a", OnlyIn::Test)?;
        let mut right = manifest(base)?;
        right.add_dependency("t3dd_ui", "u", OnlyIn::Test)?;
        let lines = |game: &GameManifest| -> Vec<String> {
            game.to_text().lines().map(str::to_owned).collect()
        };
        // Each branch adds whole lines and changes none of the base's.
        for branch in [lines(&left), lines(&right)] {
            for line in base.lines() {
                assert!(branch.iter().any(|known| known == line), "{line} changed");
            }
        }
        assert!(lines(&left).contains(&String::from("    \"dep:t3dd_audio\",")));
        assert!(lines(&right).contains(&String::from("    \"dep:t3dd_ui\",")));
        // A change that changes nothing writes nothing.
        let mut same = manifest(base)?;
        same.add_dependency("t3dd_link", "l", OnlyIn::Test)?;
        assert_eq!(
            same.to_text(),
            base.replace(
                "[dependencies]\n",
                "[dependencies]\nt3dd_link = { path = \"l\", optional = true }\n"
            )
        );
        Ok(())
    }

    #[test]
    fn comments_and_order_of_the_features_are_kept() -> Result<(), EngineError> {
        let mut game = manifest(
            "[package]\nname = \"game\"\n\n[dependencies]\nt3dd_net = { path = \"n\", optional = true }\n\n[features]\nt3dd-development = [\"t3dd-test\"] # tools\nt3dd-test = [\n    # the network, for the tests\n    \"dep:t3dd_net\",\n    \"zz\",\n    \"aa\",\n] # shipped in test\nzz = []\naa = []\n",
        )?;
        game.add_dependency("t3dd_link", "l", OnlyIn::Test)?;
        let text = game.to_text();
        assert!(
            text.contains("t3dd-development = [\"t3dd-test\"] # tools"),
            "{text}"
        );
        assert!(
            text.contains("    # the network, for the tests\n    \"dep:t3dd_net\",\n"),
            "{text}"
        );
        assert!(text.contains("] # shipped in test"), "{text}");
        let order: Vec<&str> = text
            .lines()
            .filter_map(|line| line.trim().strip_suffix(','))
            .collect();
        assert_eq!(
            order,
            ["\"dep:t3dd_link\"", "\"dep:t3dd_net\"", "\"zz\"", "\"aa\""]
        );
        Ok(())
    }

    #[test]
    fn an_existing_dependency_keeps_its_entry() -> Result<(), EngineError> {
        let mut game = manifest(
            "[package]\nname = \"game\"\n\n[dependencies]\nscene = { package = \"t3dd_scene\", path = \"s\", features = [\"fast\"] }\nt3dd_net = \"0.1\"\n\n[features]\nt3dd-development = [\"t3dd-test\"]\nt3dd-test = []\n",
        )?;
        assert_eq!(
            game.add_dependency("t3dd_scene", "elsewhere", OnlyIn::Test)?,
            "scene"
        );
        let text = game.to_text();
        let scene = text
            .lines()
            .find(|line| line.starts_with("scene = "))
            .unwrap_or_default();
        for kept in [
            "package = \"t3dd_scene\"",
            "path = \"s\"",
            "features = [\"fast\"]",
            "optional = true",
        ] {
            assert!(scene.contains(kept), "{kept}: {text}");
        }
        assert!(game.to_text().contains("\"dep:scene\""));
        // A bare version is made a table to be optional.
        game.add_dependency("t3dd_net", "n", OnlyIn::Test)?;
        assert!(
            game.to_text()
                .contains("t3dd_net = { version = \"0.1\", optional = true }"),
            "{}",
            game.to_text()
        );
        let taken: Vec<(String, OnlyIn)> = game
            .taken(&sample())
            .into_iter()
            .map(|module| (module.key, module.only_in))
            .collect();
        assert_eq!(taken, [(String::from("scene"), OnlyIn::Test)]);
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
    fn a_module_kept_everywhere_is_named_as_a_plain_dependency() -> Result<(), EngineError> {
        let mut game = manifest(
            "[package]\nname = \"game\"\n[dependencies]\nt3dd_net = { path = \"n\", optional = true }\n[features]\nt3dd-development = [\"t3dd-test\"]\nt3dd-test = [\"dep:t3dd_net\"]\nmultiplayer = [\"t3dd_net?/rollback\", \"dep:t3dd_net\", \"other\"]\nother = []\n",
        )?;
        game.set_mark("t3dd_net", OnlyIn::All)?;
        let text = game.to_text();
        assert!(text.contains("t3dd_net = { path = \"n\" }"), "{text}");
        assert!(text.contains("\"t3dd_net/rollback\""), "{text}");
        assert!(
            !text.contains("dep:t3dd_net") && !text.contains("t3dd_net?/"),
            "{text}"
        );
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
        // Without features, none are made.
        let mut bare =
            manifest("[package]\nname = \"game\"\n[dependencies]\nt3dd_sky = { path = \"s\" }\n")?;
        assert!(bare.remove_dependency("t3dd_sky")?.is_empty());
        assert!(!bare.to_text().contains("[features]"));
        assert_eq!(
            manifest("dependencies = 3")
                .map_err(|error| error.code)
                .err(),
            Some(codes::MANIFEST_INVALID)
        );
        Ok(())
    }
}
