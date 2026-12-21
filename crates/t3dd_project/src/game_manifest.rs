//! The manifest of a game: its dependencies on the crates of modules are its choice of
//! modules, with no second list (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/005-core-t3dd-journal-le-journal-du-moteu.md §3.6). A module marked `test` or
//! `development` is an optional dependency turned on by the game's feature of that mark
//! (§3.2). The manifest is edited in place: what this crate does not touch keeps its text
//! and its comments. The dependencies are kept in the order of their names, one per line,
//! so that two branches that each add a module merge without a conflict (§3.15).

use std::path::{Path, PathBuf};

use t3dd_base::{EngineError, MessageTemplate};
use t3dd_command::grammar;
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, TableLike, Value, value};

use crate::build_mark::DESCRIPTIONS_OPTION;
use crate::catalog::{
    CatalogModule, GAME_MODULE_TABLE, Identity, ModuleCatalog, key, read_game_module,
};
use crate::codes;
use crate::error::{fail, io_failed, path, text};
use crate::generate::is_game_option;
use crate::graph::DeclaredDependency;
use crate::only_in::{DEPENDENCY_PREFIX, DEVELOPMENT_FEATURE, OnlyIn, TEST_FEATURE};

/// The file of a package's manifest.
pub const MANIFEST_FILE: &str = "Cargo.toml";

/// The file where Cargo writes the versions it resolved, beside the manifest of a package
/// that is its own workspace.
pub(crate) const LOCK_FILE: &str = "Cargo.lock";

/// The tables and keys of a manifest this crate reads and writes.
const PACKAGE: &str = "package";
const EDITION: &str = "edition";
const DEPENDENCIES: &str = "dependencies";
const TARGET: &str = "target";
const FEATURES: &str = "features";
const OPTIONAL: &str = "optional";
const PATH: &str = "path";
const RENAMED_PACKAGE: &str = "package";

/// The version a new game starts at, as Cargo gives a new package.
const NEW_GAME_VERSION: &str = "0.1.0";

/// What a feature list writes between a dependency and one of its features, to turn the
/// feature on only when the dependency is: the form an optional dependency takes, so that a
/// feature never turns on a module its mark leaves out.
const WEAK_FEATURE_SEPARATOR: &str = "?/";

/// What a feature list writes between a dependency and one of its features.
const FEATURE_SEPARATOR: &str = "/";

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

/// The module a game declares in its own manifest (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`,
/// point 4): its code declares the game's types, systems and commands through it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GameModule {
    /// The module, read as a module of the engine is.
    pub module: CatalogModule,
    /// The path of its `static` in the game's crate, from the root of that crate.
    pub definition: String,
}

/// The manifest of a game, read and edited in place.
#[derive(Clone, Debug)]
pub(crate) struct GameManifest {
    path: PathBuf,
    document: DocumentMut,
}

static NAME_TAKEN_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the module {name} of the game takes the name of a module of the engine",
    &["name"],
    Some(
        "give the module of the game another name, `[package.metadata.t3dd.module] name` in its manifest",
    ),
    Some("project.module.list"),
);

static DOMAIN_TAKEN_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the module {name} of the game takes, by its `{key}`, the domain of commands {domain}, which {owner} owns",
    &["name", "domain", "owner", "key"],
    Some(
        "give the module of the game another domain: `[package.metadata.t3dd.module] {key}` in its manifest",
    ),
    Some("project.module.list"),
);

/// Who owns the domain of commands `domain` besides the module of a game: the foundation,
/// the tool `t3dd`, the tooling, the module of the engine it is reserved for, or the module of
/// `catalog` whose name or `extra-domains` it is; none when no one does. The domains of the
/// grammar of the commands are read there, their one source.
fn domain_owner(domain: &str, catalog: &ModuleCatalog) -> Option<String> {
    if grammar::CORE_DOMAINS.contains(&domain) {
        return Some(String::from("the foundation of the engine"));
    }
    if grammar::TOOL_DOMAINS.contains(&domain) {
        return Some(String::from("the tool t3dd"));
    }
    if domain == grammar::DEV_DOMAIN {
        return Some(String::from("the tooling of the engine's repository"));
    }
    if let Some(owner) = grammar::reserved_owner(domain) {
        return Some(format!(
            "the module {owner} of the engine, for which it is reserved"
        ));
    }
    catalog
        .modules()
        .iter()
        .find(|module| module.domains().any(|owned| owned == domain))
        .map(|module| format!("the module {} of the engine", module.name))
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

    /// The manifest of a new game named `name`, written in the edition of Rust `edition`
    /// (the engine's), with no dependency yet.
    pub fn new_game(at: PathBuf, name: &str, edition: &str) -> Self {
        let mut document = DocumentMut::new();
        let mut package = Table::new();
        package.insert(key::NAME, value(name));
        package.insert(key::VERSION, value(NEW_GAME_VERSION));
        package.insert(EDITION, value(edition));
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

    /// Whether `name` may be the name of the module the game declares in its own manifest,
    /// read as it is written, without the checks of [`GameManifest::game_module`]: the name
    /// written there, or any name when none can be read from a table that is wrong.
    pub fn may_name_game_module(&self, name: &str) -> bool {
        let written = self
            .document
            .get(PACKAGE)
            .and_then(|package| package.get(key::METADATA))
            .and_then(|metadata| metadata.get(key::PROJECT_TABLE))
            .and_then(|project| project.get(key::MODULE))
            .and_then(|module| module.get(key::NAME))
            .and_then(Item::as_str);
        written.is_none_or(|written| written == name)
    }

    /// The module the game declares in its own manifest, in `[package.metadata.t3dd.module]`,
    /// with the table of a module of the engine and its `definition`; none when it declares
    /// none. Refused, `project.module_name_taken`, when its name is the name of a module of
    /// `catalog`; refused as a manifest that cannot be read when the table is not in the form
    /// of a module's, or when it requires a module the catalogue does not hold.
    pub fn game_module(&self, catalog: &ModuleCatalog) -> Result<Option<GameModule>, EngineError> {
        let at = &self.path;
        // Each table on the way, `package`, `package.metadata`, `package.metadata.t3dd` and
        // the module's, is a table when it is there: any other value is refused, never skipped.
        let steps = [PACKAGE, key::METADATA, key::PROJECT_TABLE, key::MODULE];
        let mut table: &dyn TableLike = self.document.as_table();
        let mut package = table;
        for (depth, step) in steps.into_iter().enumerate() {
            let Some(item) = table.get(step) else {
                return Ok(None);
            };
            table = item.as_table_like().ok_or_else(|| {
                invalid(
                    at,
                    &format!("`{}` is not a table", steps[..=depth].join(".")),
                )
            })?;
            if depth == 0 {
                package = table;
            }
        }
        let written = |name: &str| package.get(name).and_then(Item::as_str);
        let crate_name =
            written(key::NAME).ok_or_else(|| invalid(at, "a package without a name"))?;
        // A version or a description the workspace gives (`version.workspace = true`) is not
        // read here: the module of the game is then read without it.
        let identity = Identity {
            crate_name: crate_name.to_owned(),
            path: String::new(),
            version: written(key::VERSION).unwrap_or_default().to_owned(),
            description: written(key::DESCRIPTION).unwrap_or_default().to_owned(),
            work_package: String::new(),
            offers_descriptions: false,
        };
        let (module, definition) = read_game_module(table, at, identity)?;
        if catalog.module(&module.name).is_some() {
            return Err(fail(
                codes::MODULE_NAME_TAKEN,
                &NAME_TAKEN_TEMPLATE,
                vec![("name", text(module.name.as_str()))],
            ));
        }
        // Each domain of its commands, its name then its `extra-domains`, is one no one else
        // owns: not one of the foundation, of the tool or of the tooling, not one reserved for
        // a module of the engine, not one a module of the catalogue owns.
        for (domain, key) in core::iter::once((module.name.as_str(), key::NAME)).chain(
            module
                .extra_domains
                .iter()
                .map(|domain| (domain.as_str(), key::EXTRA_DOMAINS)),
        ) {
            if let Some(owner) = domain_owner(domain, catalog) {
                return Err(fail(
                    codes::MODULE_DOMAIN_TAKEN,
                    &DOMAIN_TAKEN_TEMPLATE,
                    vec![
                        ("name", text(module.name.as_str())),
                        ("domain", text(domain)),
                        ("owner", text(owner)),
                        ("key", text(key)),
                    ],
                ));
            }
        }
        if let Some(missing) = catalog.unknown_requirement(&module) {
            return Err(invalid(
                at,
                &format!(
                    "{GAME_MODULE_TABLE}: it requires \"{missing}\", which no module of the engine is"
                ),
            ));
        }
        Ok(Some(GameModule { module, definition }))
    }

    /// The modules the game takes ([`GameManifest::taken`]), with `game`, the module it
    /// declares in its own manifest, kept in every output: what the commands that change
    /// the modules and the list of the window read, so that they see it as any module. In
    /// the order of their names.
    pub fn taken_with(
        &self,
        catalog: &ModuleCatalog,
        game: Option<&GameModule>,
    ) -> Vec<TakenModule> {
        let mut taken = self.taken(catalog);
        if let Some(game) = game {
            let at = taken.partition_point(|kept| kept.name < game.module.name);
            taken.insert(
                at,
                TakenModule {
                    name: game.module.name.clone(),
                    key: game.module.crate_name.clone(),
                    only_in: OnlyIn::All,
                },
            );
        }
        taken
    }

    /// Whether an option of the game, a feature other than those of the outputs, turns on
    /// its dependency `key`: `dep:key`, `key` or `key/feature`, never `key?/feature`, which
    /// only follows it.
    pub fn option_turns_on(&self, key: &str) -> bool {
        self.feature_names()
            .iter()
            .filter(|feature| is_game_option(feature))
            .any(|feature| {
                self.feature_entries(feature)
                    .map(feature_entry_dependency)
                    .any(|(named, weak)| named == key && !weak)
            })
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
        let entry = Value::InlineTable(entry);
        let at = &self.path;
        let dependencies = self
            .document
            .entry(DEPENDENCIES)
            .or_insert_with(|| Item::Table(Table::new()));
        // The key already names another package: refused before anything changes.
        if let Some(other) = dependencies.get(crate_name) {
            let package = other
                .get(RENAMED_PACKAGE)
                .and_then(Item::as_str)
                .unwrap_or(crate_name);
            return Err(fail(
                codes::MANIFEST_CONFLICT,
                &KEY_TAKEN_TEMPLATE,
                vec![("key", text(crate_name)), ("package", text(package))],
            ));
        }
        match dependencies {
            Item::Table(table) => insert_in_name_order(table, crate_name, Item::Value(entry)),
            // `dependencies = { … }` on one line: the new entry goes at its end.
            Item::Value(Value::InlineTable(table)) => {
                table.insert(crate_name, entry);
            }
            _ => return Err(invalid(at, &format!("`{DEPENDENCIES}` is not a table"))),
        }
        self.mark_in_features(crate_name, mark)?;
        Ok(crate_name.to_owned())
    }

    /// Gives the taken dependency `key` the mark `mark`. Kept in every output, it is no
    /// longer optional: what the features said of it as an optional dependency is said of
    /// it as a plain one (`key?/feature` becomes `key/feature`, `dep:key` goes).
    pub fn set_mark(&mut self, key: &str, mark: OnlyIn) -> Result<(), EngineError> {
        let optional = mark != OnlyIn::All;
        let turned_on = format!("{DEPENDENCY_PREFIX}{key}");
        // A feature of the dependency's name stands for the optional dependency; a plain
        // one cannot share its name with a feature. One that only turns it on goes; one
        // that does more is refused, before anything changes.
        let same_name_feature = !optional && self.has_feature(key);
        if same_name_feature
            && let Some(other) = self.feature_entries(key).find(|entry| *entry != turned_on)
        {
            return Err(fail(
                codes::MANIFEST_CONFLICT,
                &FEATURE_OF_DEPENDENCY_TEMPLATE,
                vec![("key", text(key)), ("entry", text(other))],
            ));
        }
        if let Some(entry) = self.table_mut(DEPENDENCIES)?.get_mut(key) {
            set_optional(entry, optional);
        }
        if same_name_feature {
            self.table_mut(FEATURES)?.remove(key);
        }
        self.mark_in_features(key, mark)?;
        if !optional {
            let weak = format!("{key}{WEAK_FEATURE_SEPARATOR}");
            // A bare `key` names the dependency only when no feature has that name: a plain
            // dependency has no feature of its own, so the entry goes.
            let bare_names_it = !self.has_feature(key);
            for feature in self.feature_names() {
                self.edit_feature(&feature, |entries| {
                    entries.retain(|entry| {
                        entry.as_str() != Some(turned_on.as_str())
                            && !(bare_names_it && entry.as_str() == Some(key))
                    });
                    for entry in entries.iter_mut() {
                        if let Some(rest) = entry.as_str().and_then(|text| text.strip_prefix(&weak))
                        {
                            let plain = format!("{key}{FEATURE_SEPARATOR}{rest}");
                            replace_text(entry, &plain);
                        }
                    }
                })?;
            }
        }
        Ok(())
    }

    /// Whether the game declares a feature named `name`.
    fn has_feature(&self, name: &str) -> bool {
        self.document
            .get(FEATURES)
            .and_then(Item::as_table_like)
            .is_some_and(|features| features.contains_key(name))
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
        // Once `dep:key` is written, Cargo gives the optional dependency no feature of its
        // own: a bare `key` that named it is written `dep:key` too.
        if mark != OnlyIn::All && !self.has_feature(key) {
            for feature in self.feature_names() {
                self.edit_feature(&feature, |entries| {
                    for entry in entries.iter_mut() {
                        if entry.as_str() == Some(key) {
                            replace_text(entry, &turned_on);
                        }
                    }
                })?;
            }
        }
        Ok(())
    }

    /// Removes the dependency `key`, and every entry of a feature that names it; gives the
    /// features that named it, in the order of their names. A game without features is left
    /// without them.
    pub fn remove_dependency(&mut self, key: &str) -> Result<Vec<String>, EngineError> {
        self.table_mut(DEPENDENCIES)?.remove(key);
        let names_it = |entry: &str| feature_entry_dependency(entry).0 == key;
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

    /// The dependencies of the game's own code as its manifest writes them: those of
    /// `[dependencies]`, then those of each `[target.<platform>.dependencies]`. A dependency
    /// that takes its entry from the workspace (`workspace = true`) is named by its key, the
    /// package the workspace gives it unread: Cargo's description of the game, which
    /// `project.module.generate` reads, names it.
    fn declared_dependencies(&self) -> Vec<DeclaredDependency> {
        let mut declared = Vec::new();
        let mut read = |table: &dyn TableLike| {
            for (key, item) in table.iter() {
                declared.push(DeclaredDependency {
                    key: key.to_owned(),
                    package: item
                        .get(RENAMED_PACKAGE)
                        .and_then(Item::as_str)
                        .unwrap_or(key)
                        .to_owned(),
                    optional: item.get(OPTIONAL).and_then(Item::as_bool).unwrap_or(false),
                });
            }
        };
        if let Some(table) = self
            .document
            .get(DEPENDENCIES)
            .and_then(Item::as_table_like)
        {
            read(table);
        }
        if let Some(targets) = self.document.get(TARGET).and_then(Item::as_table_like) {
            for (_, platform) in targets.iter() {
                if let Some(table) = platform.get(DEPENDENCIES).and_then(Item::as_table_like) {
                    read(table);
                }
            }
        }
        declared
    }

    /// Makes the feature `t3dd-test` turn on the option `descriptions` of each dependency of
    /// the game that offers it, as `catalog` says (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/003-core-architecture.md §3.2, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`,
    /// point 16): `key/descriptions` for a dependency kept in every output,
    /// `key?/descriptions` for an optional one, which the feature then never turns on: a
    /// module keeps the outputs of its mark. The other form, which a change of mark leaves,
    /// goes. A dependency the workspace renames (`workspace = true`) is left to
    /// `project.module.generate`, which the commands that edit the manifest all call: it reads
    /// its package from Cargo's description of the game (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`,
    /// point 39 (a)).
    pub fn turn_on_descriptions(&mut self, catalog: &ModuleCatalog) -> Result<(), EngineError> {
        let entries = descriptions_wanted(&self.declared_dependencies(), catalog);
        self.write_descriptions(&entries)
    }

    /// Writes each of `entries` in the feature `t3dd-test`, and takes the other form of each
    /// out of it; nothing when there is none.
    pub fn write_descriptions(&mut self, entries: &[DescriptionsEntry]) -> Result<(), EngineError> {
        if entries.is_empty() {
            return Ok(());
        }
        self.ensure_output_features()?;
        for entry in entries {
            self.edit_feature(TEST_FEATURE, |written| {
                written.retain(|known| known.as_str() != Some(entry.other.as_str()));
                if !written
                    .iter()
                    .any(|known| known.as_str() == Some(entry.wanted.as_str()))
                {
                    insert_in_order(written, &entry.wanted);
                }
            })?;
        }
        Ok(())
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

/// An entry of the feature `t3dd-test` that turns on the option `descriptions` of a
/// dependency.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DescriptionsEntry {
    /// The entry, in the form the dependency asks: `key?/descriptions` for an optional one,
    /// `key/descriptions` otherwise.
    pub wanted: String,
    /// The other form, which the feature must not hold.
    pub other: String,
}

/// The entries of the feature `t3dd-test` that turn on the option `descriptions` of each of
/// `dependencies` that `catalog` says offers it, each once, in their order: the one rule
/// that the edits of the manifest, `project.module.check` and `project.module.generate`
/// follow (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, point 38 (b)).
pub(crate) fn descriptions_wanted(
    dependencies: &[DeclaredDependency],
    catalog: &ModuleCatalog,
) -> Vec<DescriptionsEntry> {
    let mut entries: Vec<DescriptionsEntry> = Vec::new();
    for dependency in dependencies {
        if !catalog.offers_descriptions(&dependency.package) {
            continue;
        }
        let key = &dependency.key;
        let plain = format!("{key}{FEATURE_SEPARATOR}{DESCRIPTIONS_OPTION}");
        let weak = format!("{key}{WEAK_FEATURE_SEPARATOR}{DESCRIPTIONS_OPTION}");
        let (wanted, other) = if dependency.optional {
            (weak, plain)
        } else {
            (plain, weak)
        };
        // A dependency written twice (in `[dependencies]` and for a platform) is one entry,
        // the form of the first.
        if !entries
            .iter()
            .any(|known| known.wanted == wanted || known.other == wanted)
        {
            entries.push(DescriptionsEntry { wanted, other });
        }
    }
    entries
}

/// The dependency an entry of a feature names (`dep:key`, `key`, `key/feature` or
/// `key?/feature`), and whether it only follows it (`key?/feature`), never turning it on. An
/// entry that names a feature of the game reads as a dependency of that name, which none has.
fn feature_entry_dependency(entry: &str) -> (&str, bool) {
    let entry = entry.strip_prefix(DEPENDENCY_PREFIX).unwrap_or(entry);
    let named = entry.split_once('/').map_or(entry, |(named, _)| named);
    match named.strip_suffix('?') {
        Some(named) => (named, true),
        None => (named, false),
    }
}

/// The text before each entry of a list written one entry per line.
const LIST_ENTRY_PREFIX: &str = "\n    ";

/// The text after the last entry of a list written one entry per line.
const LIST_END: &str = "\n";

/// Lays `array` out one entry per line, with a comma after the last, once it names a
/// dependency; an empty one is `[]`. An entry that has its own line keeps its comments.
fn lay_out(array: &mut Array) {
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
        if !ends_on_its_line(array) && !array.iter().any(starts_on_its_line) {
            array.fmt();
        }
        return;
    }
    for entry in array.iter_mut() {
        if !starts_on_its_line(entry) {
            entry.decor_mut().set_prefix(LIST_ENTRY_PREFIX);
        }
    }
    if !ends_on_its_line(array) {
        array.set_trailing(LIST_END);
    }
    array.set_trailing_comma(true);
}

/// Whether `entry` of a list starts a line of its own.
fn starts_on_its_line(entry: &Value) -> bool {
    entry
        .decor()
        .prefix()
        .and_then(|prefix| prefix.as_str())
        .is_some_and(|prefix| prefix.contains('\n'))
}

/// Whether the closing bracket of `array` is on a line of its own.
fn ends_on_its_line(array: &Array) -> bool {
    array
        .trailing()
        .as_str()
        .is_some_and(|end| end.contains('\n'))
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
            table.insert(key::VERSION, Value::from(version));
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
    let removed = match entry.as_table_like_mut() {
        Some(table) if optional => {
            table.insert(OPTIONAL, value(true));
            false
        }
        Some(table) => table.remove(OPTIONAL).is_some(),
        None => false,
    };
    // A table on one line is spaced again around what is left; a table of its own
    // (`[dependencies.x]`) keeps its lines and their comments.
    if removed && let Some(inline) = entry.as_inline_table_mut() {
        inline.fmt();
    }
}

/// Gives the entry `entry` of a list the text `text`, keeping its comments and spaces.
fn replace_text(entry: &mut Value, text: &str) {
    let decor = entry.decor().clone();
    *entry = Value::from(text);
    *entry.decor_mut() = decor;
}

/// Inserts `item` under `key` before the first key of `table` that comes after it by name,
/// without touching the others: their order, chosen by the project, and their comments stay.
fn insert_in_name_order(table: &mut Table, key: &str, item: Item) {
    let after: Vec<String> = table
        .iter()
        .map(|(known, _)| known)
        .skip_while(|known| *known <= key)
        .map(str::to_owned)
        .collect();
    let moved: Vec<(toml_edit::Key, Item)> = after
        .iter()
        .filter_map(|known| table.remove_entry(known))
        .collect();
    table.insert(key, item);
    for (known, item) in moved {
        table.insert_formatted(&known, item);
    }
}

static KEY_TAKEN_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the game's dependency {key} already names the package {package}: the crate {key} cannot be added under that key",
    &["key", "package"],
    Some("rename that dependency of the game"),
    None,
);

static FEATURE_OF_DEPENDENCY_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the feature {key} of the game turns on {entry} besides the dependency {key}: kept in every output, the dependency cannot share its name with a feature",
    &["key", "entry"],
    Some("rename the feature, then give the module its mark again"),
    Some("project.module.set"),
);

/// The manifest at `at` cannot be read.
pub(crate) fn invalid(at: &Path, reason: &str) -> EngineError {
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

    /// The text of `refused`, checked to be a refusal of code `code`; empty when nothing was
    /// refused.
    #[track_caller]
    fn refused_text(refused: Option<EngineError>, code: t3dd_base::ErrorCode) -> String {
        assert_eq!(refused.as_ref().map(|error| error.code), Some(code));
        refused.map(|error| error.to_string()).unwrap_or_default()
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
        let mut game = GameManifest::new_game(PathBuf::from("game/Cargo.toml"), "game", "2024");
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
    fn a_new_game_takes_the_edition_it_is_given() {
        let game = GameManifest::new_game(PathBuf::from("game/Cargo.toml"), "game", "2021");
        assert!(game.to_text().contains("edition = \"2021\""));
    }

    #[test]
    fn the_test_feature_turns_on_the_descriptions_of_what_offers_them() -> Result<(), EngineError> {
        // In the sample, the facade and the link offer the option; the base does not.
        let catalog = sample();
        let mut game = GameManifest::new_game(PathBuf::from("game/Cargo.toml"), "game", "2024");
        game.add_dependency("t3dd_engine", "../e/crates/t3dd_engine", OnlyIn::All)?;
        game.add_dependency("t3dd_base", "../e/crates/t3dd_base", OnlyIn::All)?;
        game.add_dependency("t3dd_link", "../e/crates/t3dd_link", OnlyIn::Test)?;
        game.turn_on_descriptions(&catalog)?;
        let test_entries = |game: &GameManifest| -> Vec<String> {
            game.feature_entries(TEST_FEATURE)
                .map(str::to_owned)
                .collect()
        };
        // A module of a narrower mark never comes in through its option.
        assert_eq!(
            test_entries(&game),
            [
                "dep:t3dd_link",
                "t3dd_engine/descriptions",
                "t3dd_link?/descriptions"
            ]
        );
        // Twice changes nothing.
        let once = game.to_text();
        game.turn_on_descriptions(&catalog)?;
        assert_eq!(game.to_text(), once);
        // Kept everywhere, the module is named plainly; marked again, weakly.
        game.set_mark("t3dd_link", OnlyIn::All)?;
        game.turn_on_descriptions(&catalog)?;
        assert_eq!(
            test_entries(&game),
            ["t3dd_engine/descriptions", "t3dd_link/descriptions"]
        );
        game.set_mark("t3dd_link", OnlyIn::Development)?;
        game.turn_on_descriptions(&catalog)?;
        assert_eq!(
            test_entries(&game),
            ["t3dd_engine/descriptions", "t3dd_link?/descriptions"]
        );
        // Removed, nothing of it stays.
        game.remove_dependency("t3dd_link")?;
        game.turn_on_descriptions(&catalog)?;
        assert_eq!(test_entries(&game), ["t3dd_engine/descriptions"]);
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

    #[test]
    fn a_bare_name_of_an_optional_dependency_follows_its_mark() -> Result<(), EngineError> {
        // Kept everywhere: the bare name, the feature of the optional dependency, goes.
        let mut game = manifest(
            "[package]\nname = \"game\"\n[dependencies]\nt3dd_net = { path = \"n\", optional = true }\n[features]\nt3dd-development = [\"t3dd-test\"]\nt3dd-test = [\"t3dd_net\"]\nonline = [\"t3dd_net\", \"other\"]\nother = []\n",
        )?;
        game.set_mark("t3dd_net", OnlyIn::All)?;
        let text = game.to_text();
        assert!(text.contains("online = [\"other\"]"), "{text}");
        assert!(!text.contains("\"t3dd_net\""), "{text}");
        // Given a mark: `dep:` is written, and the bare name with it.
        let mut game = manifest(
            "[package]\nname = \"game\"\n[dependencies]\nt3dd_net = { path = \"n\", optional = true }\n[features]\nonline = [\"t3dd_net\"]\n",
        )?;
        game.set_mark("t3dd_net", OnlyIn::Test)?;
        let text = game.to_text();
        assert!(text.contains("\"dep:t3dd_net\",\n]"), "{text}");
        assert!(
            text.contains("online = [\n    \"dep:t3dd_net\",\n]"),
            "{text}"
        );
        assert!(!text.contains("\"t3dd_net\""), "{text}");
        Ok(())
    }

    #[test]
    fn a_dependency_table_of_its_own_keeps_its_comments() -> Result<(), EngineError> {
        let mut game = manifest(
            "[package]\nname = \"game\"\n\n[dependencies.t3dd_net]\n# the network\npath = \"n\" # beside\noptional = true\n\n[features]\nt3dd-development = [\"t3dd-test\"]\nt3dd-test = [\"dep:t3dd_net\"]\n",
        )?;
        game.set_mark("t3dd_net", OnlyIn::All)?;
        let text = game.to_text();
        assert!(
            text.contains("[dependencies.t3dd_net]\n# the network\npath = \"n\" # beside\n"),
            "{text}"
        );
        assert!(!text.contains("optional"), "{text}");
        Ok(())
    }

    #[test]
    fn a_new_dependency_leaves_the_order_of_the_others() -> Result<(), EngineError> {
        let mut game = manifest(
            "[package]\nname = \"game\"\n\n[dependencies]\nzeta = \"1\" # last by name, first by choice\nalpha = \"2\"\n",
        )?;
        game.add_dependency("t3dd_sky", "s", OnlyIn::All)?;
        let text = game.to_text();
        assert!(
            text.contains(
                "[dependencies]\nt3dd_sky = { path = \"s\" }\nzeta = \"1\" # last by name, first by choice\nalpha = \"2\"\n"
            ),
            "{text}"
        );
        Ok(())
    }

    #[test]
    fn a_feature_of_the_dependency_name_follows_it_to_every_output() -> Result<(), EngineError> {
        // A feature that only turns the dependency on goes with its being optional.
        let mut game = manifest(
            "[package]\nname = \"game\"\n[dependencies]\nt3dd_net = { path = \"n\", optional = true }\n[features]\nt3dd-development = [\"t3dd-test\"]\nt3dd-test = [\"dep:t3dd_net\"]\nt3dd_net = [\"dep:t3dd_net\"]\nonline = [\"t3dd_net\"]\n",
        )?;
        game.set_mark("t3dd_net", OnlyIn::All)?;
        let text = game.to_text();
        assert!(!text.contains("t3dd_net = ["), "{text}");
        assert!(text.contains("online = []"), "{text}");
        // One that turns on more is refused, and nothing changes.
        let written = "[package]\nname = \"game\"\n[dependencies]\nt3dd_net = { path = \"n\", optional = true }\n[features]\nt3dd-development = [\"t3dd-test\"]\nt3dd-test = [\"dep:t3dd_net\"]\nt3dd_net = [\"dep:t3dd_net\", \"t3dd_net/rollback\"]\n";
        let mut game = manifest(written)?;
        let refused = game.set_mark("t3dd_net", OnlyIn::All).err();
        assert!(
            refused
                .as_ref()
                .is_some_and(|error| error.code == codes::MANIFEST_CONFLICT
                    && error.to_string().contains("t3dd_net/rollback")),
            "{refused:?}"
        );
        assert_eq!(game.to_text(), written);
        Ok(())
    }

    #[test]
    fn the_module_of_a_game_is_read_as_a_module_of_the_engine() -> Result<(), EngineError> {
        let catalog = sample();
        let with = |table: &str| {
            manifest(&format!(
                "[package]\nname = \"rally\"\nversion = \"0.2.0\"\n\n[package.metadata.t3dd.module]\n{table}"
            ))
            .and_then(|game| game.game_module(&catalog))
        };
        let whole = "name = \"demo\"\nhosts = [\"game\"]\nrequires = [\"scene\"]\ninitial-state = { development = \"on\", shipped = \"off\" }\ndefinition = \"world_demo::MODULE\"\n";
        let read = with(whole)?.ok_or_else(|| invalid(Path::new("game"), "no module read"))?;
        assert_eq!(read.definition, "world_demo::MODULE");
        assert_eq!(read.module.name, "demo");
        assert_eq!(read.module.crate_name, "rally");
        assert_eq!(read.module.version, "0.2.0");
        assert_eq!(read.module.requires, ["scene"]);
        assert!(read.module.initial_state.development && !read.module.initial_state.shipped);
        // No table: no module of the game.
        assert!(
            manifest("[package]\nname = \"rally\"\n")?
                .game_module(&catalog)?
                .is_none()
        );
        // Each refusal is one of the manifest of the game, which names the table.
        for (table, said) in [
            (
                whole.replace("definition = \"world_demo::MODULE\"\n", ""),
                "without `definition`",
            ),
            (
                whole.replace("world_demo::MODULE", "world_demo::MODULE; evil()"),
                "not a path of Rust",
            ),
            (
                whole.replace("\"game\"]", "\"client\"]"),
                "unknown host `client`",
            ),
            (
                whole.replace("shipped = \"off\"", "shipped = \"maybe\""),
                "`initial-state.shipped` is `maybe`",
            ),
            (
                whole.replace("[\"scene\"]", "[\"weather\"]"),
                "it requires \"weather\"",
            ),
            // `crate::` would be written twice; a keyword of a path is no name of an item.
            (
                whole.replace("\"world_demo::MODULE\"", "\"crate::world_demo::MODULE\""),
                "written without `crate::`",
            ),
            (
                whole.replace("\"world_demo::MODULE\"", "\"world_demo::self::MODULE\""),
                "written without `crate::`",
            ),
            // Every word Rust keeps, strict or kept for later.
            (
                whole.replace("\"world_demo::MODULE\"", "\"fn::MODULE\""),
                "none of them a word Rust keeps",
            ),
            (
                whole.replace("\"world_demo::MODULE\"", "\"world_demo::yield\""),
                "none of them a word Rust keeps",
            ),
            // A key the table does not have, those of the taking of an engine module included.
            (
                format!("{whole}reloadble = true\n"),
                "unknown key `reloadble`",
            ),
            (
                format!("{whole}active-by-default = true\n"),
                "unknown key `active-by-default`",
            ),
        ] {
            let text = refused_text(with(&table).err(), codes::MANIFEST_INVALID);
            assert!(
                text.contains(said) && text.contains(GAME_MODULE_TABLE),
                "{text}"
            );
        }
        // An entry on the way to the table that is not a table is refused, never skipped.
        for (written, place) in [
            (
                "[package]\nname = \"rally\"\nmetadata = 3\n",
                "`package.metadata`",
            ),
            (
                "[package]\nname = \"rally\"\n[package.metadata]\nt3dd = \"module\"\n",
                "`package.metadata.t3dd`",
            ),
        ] {
            let text = refused_text(
                manifest(written)?.game_module(&catalog).err(),
                codes::MANIFEST_INVALID,
            );
            assert!(text.contains(&format!("{place} is not a table")), "{text}");
        }
        // A domain of commands someone else owns, by the name or the `extra-domains`, the key
        // named: the foundation, the tool, the tooling, a domain reserved for a module of the
        // engine, a module of the catalogue.
        for (table, key, owner) in [
            (
                whole.replace("\"demo\"", "\"entity\""),
                "name",
                "the foundation",
            ),
            (
                whole.replace("\"demo\"", "\"project\""),
                "name",
                "the tool t3dd",
            ),
            (whole.replace("\"demo\"", "\"dev\""), "name", "the tooling"),
            (
                whole.replace("\"demo\"", "\"render\""),
                "name",
                "the module render of the engine, for which it is reserved",
            ),
            (
                format!("{whole}extra-domains = [\"world\"]\n"),
                "extra-domains",
                "the foundation",
            ),
            (
                format!("{whole}extra-domains = [\"scene\"]\n"),
                "extra-domains",
                "the module scene of the engine",
            ),
        ] {
            let text = refused_text(with(&table).err(), codes::MODULE_DOMAIN_TAKEN);
            assert!(
                text.contains(&format!("by its `{key}`")) && text.contains(owner),
                "{text}"
            );
        }
        // The name of a module of the engine is taken.
        let taken = with(&whole.replace("\"demo\"", "\"sky\"")).err();
        assert_eq!(
            taken.map(|error| error.code),
            Some(codes::MODULE_NAME_TAKEN)
        );
        Ok(())
    }

    #[test]
    fn a_key_naming_another_package_is_refused() -> Result<(), EngineError> {
        let written = "[package]\nname = \"game\"\n[dependencies]\nt3dd_sky = { package = \"weather\", path = \"w\" }\n";
        let mut game = manifest(written)?;
        let refused = game.add_dependency("t3dd_sky", "s", OnlyIn::Test).err();
        assert!(
            refused
                .as_ref()
                .is_some_and(|error| error.code == codes::MANIFEST_CONFLICT
                    && error.to_string().contains("weather")),
            "{refused:?}"
        );
        assert_eq!(game.to_text(), written, "nothing changed");
        Ok(())
    }
}
