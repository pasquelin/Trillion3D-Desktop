//! Every way the workspace can break a rule of the crate graph, each with a stable
//! identifier and structured fields, for a program that reads the report.

use std::fmt;
use std::path::PathBuf;

use conformity_check::crate_map::CRATE_TABLE;
use serde_json::Value;

use crate::document;
use crate::workspace::{DependencyKind, MANIFEST, PROJECT_METADATA_TABLE};

use super::games::MACRO_SUPPORT_CRATE;
use super::modules::{FACT_LEAST_SEGMENTS, FACT_LONGEST_NAME, FACT_SEPARATOR, MARKS};
use super::read::{ENGINE_DIRECTORY, LAYER_MAP};
use super::test_options::TEST_OPTION_LIST;
use super::test_support::TEST_SUPPORT;
use crate::words::LOCK_FILE;

/// The name the report gives the owner of a domain of the foundation or of the tools.
pub const FOUNDATION_OWNER: &str = "the foundation";

/// One way the workspace breaks a rule of the crate graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    /// A crate of the engine has no line in the table of crates.
    MissingFromTable {
        /// The crate.
        name: String,
    },
    /// A line of the table names a crate that is not in the engine directory.
    MissingFromWorkspace {
        /// The name in the table.
        name: String,
    },
    /// The manifest of a crate does not declare the layer the table gives it.
    ManifestDisagrees {
        /// The crate.
        name: String,
        /// Its layer in the table.
        table: u32,
        /// The layer its manifest declares, if any.
        manifest: Option<u32>,
    },
    /// The map does not show a crate in the layer the table gives it.
    MapDisagrees {
        /// The crate.
        name: String,
        /// Its layer in the table.
        table: u32,
        /// The layer under which the map lists it, if it does.
        map: Option<u32>,
    },
    /// The manifest of a crate declares a layer that is not a layer number.
    MalformedLayer {
        /// The crate.
        name: String,
        /// What its manifest writes, as JSON.
        written: String,
    },
    /// The map lists a crate the table does not know.
    MapNamesUnknownCrate {
        /// The name in the map.
        name: String,
    },
    /// A crate depends on a crate of a higher layer.
    UpwardDependency {
        /// The crate that declares the dependency.
        from: String,
        /// Its layer.
        from_layer: u32,
        /// The crate depended on.
        to: String,
        /// Its layer, higher.
        to_layer: u32,
        /// How the dependency is used.
        kind: DependencyKind,
    },
    /// A crate of the engine depends on a member that lives outside the engine.
    EngineDependsOnTooling {
        /// The crate of the engine.
        from: String,
        /// The member outside the engine.
        to: String,
        /// How the dependency is used.
        kind: DependencyKind,
    },
    /// A member depends on a path where no member of the workspace lives.
    PathOutsideWorkspace {
        /// The member that declares the dependency.
        from: String,
        /// The path it declares, relative to the workspace root when it lies under it.
        path: PathBuf,
        /// How the dependency is used.
        kind: DependencyKind,
    },
    /// The lock file lists a package taken from a path that is not a member.
    PathPackageOutsideWorkspace {
        /// The name of the package.
        name: String,
        /// Its version.
        version: String,
    },
    /// Crates depend on one another in a circle.
    Cycle {
        /// The crates of the circle, each depending on the next, the last on the first.
        path: Vec<String>,
    },
    /// A value of the project tables of a manifest has another type than its key takes.
    MalformedMetadata {
        /// The crate.
        name: String,
        /// The key, from `[package.metadata.t3dd]`.
        key: String,
        /// What the manifest writes, as JSON.
        written: String,
    },
    /// A crate of the foundation depends on a module, directly or through other members.
    SocleDependsOnModule {
        /// The crate of the foundation.
        name: String,
        /// The module it reaches.
        module: String,
    },
    /// A module requires a module it does not depend on.
    RequiresNotADependency {
        /// The crate of the module that requires.
        name: String,
        /// The module required, by its module name.
        module: String,
    },
    /// A module requires a module no crate of the workspace declares.
    RequiresUnknownModule {
        /// The crate of the module that requires.
        name: String,
        /// The module required, by its module name.
        module: String,
    },
    /// A module takes a domain reserved for another module (`RESERVED_DOMAINS` of the command
    /// registry).
    DomainReserved {
        /// The crate of the module that takes it.
        name: String,
        /// The domain.
        domain: String,
        /// The module it is reserved for.
        owner: String,
    },
    /// A domain of commands is owned more than once.
    DomainOwnedTwice {
        /// The domain.
        domain: String,
        /// Its owners: crates of modules, or the foundation.
        owners: Vec<String>,
    },
    /// A crate declares as public a dependency it does not have.
    PublicDepNotADependency {
        /// The crate.
        name: String,
        /// The dependency it declares public.
        dependency: String,
    },
    /// A crate of the workspace has a build script that no design justifies.
    BuildScriptUnjustified {
        /// The crate.
        name: String,
    },
    /// A reference to a section of a design names a file or a section that does not exist.
    JustificationNotFound {
        /// The crate.
        name: String,
        /// The key that holds the reference.
        key: String,
        /// The reference, `<design>#<section>`, when one is given.
        reference: Option<String>,
    },
    /// A crate of the tools is in the graph of a game.
    ToolInGame {
        /// The game, as the setting names it.
        game: String,
        /// The crate of the tools.
        name: String,
    },
    /// A module whose only host is the editor is in the graph of a game.
    EditorModuleInGame {
        /// The game.
        game: String,
        /// The crate of the module.
        name: String,
    },
    /// A module that does not name the server host is in a program built for it.
    ModuleNotOnServer {
        /// The program.
        game: String,
        /// The crate of the module.
        name: String,
    },
    /// A crate of the visual effects is in a program built for the server host.
    EffectsOnServer {
        /// The program.
        game: String,
        /// The crate of the effects.
        name: String,
    },
    /// A game reaches the helpers of the crates of macros by a path that goes through no crate
    /// of procedural macros: they would be built into its program.
    MacroSupportInGame {
        /// The game.
        game: String,
        /// The crates from the game to the helpers, both included.
        path: Vec<String>,
    },
    /// A module requires a module that a game keeps in fewer outputs than itself.
    OnlyInWidens {
        /// The game.
        game: String,
        /// The module that requires, by its module name.
        module: String,
        /// The mark the game gives it.
        mark: String,
        /// The module required, by its module name.
        required: String,
        /// The mark the game gives the module required.
        required_mark: String,
    },
    /// A module declares a mark at its taking that is not a mark.
    DefaultOnlyInInvalid {
        /// The crate of the module.
        name: String,
        /// What it writes.
        written: String,
    },
    /// A module declares, among the facts it needs, a name that is not a fact's.
    NeedsNotAFact {
        /// The crate of the module.
        name: String,
        /// What it writes.
        fact: String,
    },
    /// A crate of a game mechanic has no module table.
    MechanicWithoutModule {
        /// The crate.
        name: String,
    },
    /// A mark ties to a platform a feature the crate does not have.
    PlatformFeatureUnknown {
        /// The crate.
        name: String,
        /// The feature named.
        feature: String,
    },
    /// A mark ties a feature to a platform that is not one of the project.
    PlatformUnknown {
        /// The crate.
        name: String,
        /// The feature.
        feature: String,
        /// The platform named.
        platform: String,
    },
    /// A feature turns on a feature tied to some platforms without being tied to them.
    PlatformFeatureLeaks {
        /// The crate of the feature.
        name: String,
        /// The feature that turns the other on.
        feature: String,
        /// The feature tied to platforms, `<crate>/<feature>`.
        activates: String,
        /// The platforms that one is tied to.
        platforms: Vec<String>,
    },
    /// A dependency declared for more platforms than a feature tied to some platforms that
    /// the declaration turns on.
    PlatformDependencyLeaks {
        /// The crate that declares the dependency.
        name: String,
        /// The dependency, as the crate calls it.
        dependency: String,
        /// The feature tied to platforms, `<crate>/<feature>`.
        activates: String,
        /// The platforms that one is tied to.
        platforms: Vec<String>,
    },
    /// A member depends on a crate the maintainer refuses.
    RefusedDependency {
        /// The member.
        name: String,
        /// The crate refused.
        dependency: String,
        /// How the member uses it.
        kind: DependencyKind,
    },
    /// A member other than the maths crate depends on a maths crate reserved to it.
    ReservedDependency {
        /// The member.
        name: String,
        /// The crate reserved.
        dependency: String,
        /// The only crate that may depend on it.
        owner: String,
    },
    /// An entry of `[workspace.dependencies]` is cited by no design.
    WorkspaceDependencyUncited {
        /// The entry.
        dependency: String,
    },
    /// A configuration file of Cargo replaces crates through its `paths` key.
    CargoPathsOverride {
        /// The file, as found from the workspace root.
        file: String,
    },
    /// A file pins a compiler where the project allows none.
    SecondToolchainFile {
        /// The file, relative to the root of the repository.
        file: String,
    },
    /// A source of a member turns on a feature of a nightly compiler.
    UnstableFeatureAttribute {
        /// The member.
        name: String,
        /// The file, relative to the root of the repository.
        file: String,
        /// The line, counted from one.
        line: usize,
    },
    /// A declaration that is not of `[dev-dependencies]` turns on an option of the tests of its
    /// dependency (`tools/hors-livre.tsv`), with no exception of the list for it.
    TestOptionOutsideTests {
        /// The member that declares the dependency.
        from: String,
        /// The dependency whose option it turns on.
        to: String,
        /// The option.
        option: String,
    },
    /// A feature of a member that is not an option of the tests turns on one: of a dependency
    /// (`dep/option`, `dep?/option`), or its own (`option`).
    TestOptionByFeature {
        /// The member.
        package: String,
        /// Its feature that turns the option on.
        feature: String,
        /// The option, as the feature writes it.
        option: String,
    },
    /// A line of the list of what stays out of a shipped build names nothing of the workspace.
    TestListUnknown {
        /// The line, its kind and its name.
        entry: String,
    },
    /// A source of a shipped crate places a module under a barrier of the tests, and the list of
    /// what stays out of a shipped build does not name it.
    TestModuleUnlisted {
        /// The member.
        package: String,
        /// The source file that declares the module, relative to the root of the workspace.
        file: String,
        /// The module.
        module: String,
    },
    /// A source of a shipped crate writes a module under a barrier of the tests within its own
    /// file (`mod name { … }`): no file of a module of aids holds it.
    TestModuleInline {
        /// The member.
        package: String,
        /// The source file that writes the module, relative to the root of the workspace.
        file: String,
        /// The module.
        module: String,
    },
    /// A source of a shipped crate places a module under a barrier of the tests in a file a
    /// `#[path = "…"]` names: the name of that file may be another than the module's, so no
    /// module of aids of the list would tell it.
    TestModulePath {
        /// The member.
        package: String,
        /// The source file that declares the module, relative to the root of the workspace.
        file: String,
        /// The module.
        module: String,
    },
    /// A link under the `src/` of a shipped crate: never followed, its files could not be told.
    TestSourceLink {
        /// The member.
        package: String,
        /// The link, relative to the root of the workspace.
        file: String,
    },
    /// The option `test-support` of a member turns on a dependency or a feature.
    TestSupportTurnsOn {
        /// The member.
        package: String,
        /// What the option turns on, as written.
        turned_on: Vec<String>,
    },
}

impl Violation {
    /// A stable identifier of the kind of violation, for a program that reads the result.
    pub fn identifier(&self) -> &'static str {
        match self {
            Self::MissingFromTable { .. } => "missing-from-table",
            Self::MissingFromWorkspace { .. } => "missing-from-workspace",
            Self::ManifestDisagrees { .. } => "manifest-disagrees",
            Self::MapDisagrees { .. } => "map-disagrees",
            Self::MalformedLayer { .. } => "malformed-layer",
            Self::MapNamesUnknownCrate { .. } => "map-names-unknown-crate",
            Self::UpwardDependency { .. } => "upward-dependency",
            Self::EngineDependsOnTooling { .. } => "engine-depends-on-tooling",
            Self::PathOutsideWorkspace { .. } => "path-outside-workspace",
            Self::PathPackageOutsideWorkspace { .. } => "path-package-outside-workspace",
            Self::Cycle { .. } => "cycle",
            Self::MalformedMetadata { .. } => "malformed-metadata",
            Self::SocleDependsOnModule { .. } => "socle-depends-on-module",
            Self::RequiresNotADependency { .. } => "requires-not-a-dependency",
            Self::RequiresUnknownModule { .. } => "requires-unknown-module",
            Self::DomainOwnedTwice { .. } => "domain-owned-twice",
            Self::DomainReserved { .. } => "domain-reserved",
            Self::PublicDepNotADependency { .. } => "public-dep-not-a-dependency",
            Self::BuildScriptUnjustified { .. } => "build-script-unjustified",
            Self::JustificationNotFound { .. } => "justification-not-found",
            Self::ToolInGame { .. } => "tool-in-game",
            Self::EditorModuleInGame { .. } => "editor-module-in-game",
            Self::ModuleNotOnServer { .. } => "module-not-on-server",
            Self::EffectsOnServer { .. } => "effects-on-server",
            Self::MacroSupportInGame { .. } => "macro-support-in-game",
            Self::OnlyInWidens { .. } => "only-in-widens",
            Self::DefaultOnlyInInvalid { .. } => "default-only-in-invalid",
            Self::NeedsNotAFact { .. } => "needs-not-a-fact",
            Self::MechanicWithoutModule { .. } => "mechanic-without-module",
            Self::PlatformFeatureUnknown { .. } => "platform-feature-unknown",
            Self::PlatformUnknown { .. } => "platform-unknown",
            Self::PlatformFeatureLeaks { .. } => "platform-feature-leaks",
            Self::PlatformDependencyLeaks { .. } => "platform-dependency-leaks",
            Self::RefusedDependency { .. } => "refused-dependency",
            Self::ReservedDependency { .. } => "reserved-dependency",
            Self::WorkspaceDependencyUncited { .. } => "workspace-dependency-uncited",
            Self::CargoPathsOverride { .. } => "cargo-paths-override",
            Self::SecondToolchainFile { .. } => "second-toolchain-file",
            Self::UnstableFeatureAttribute { .. } => "unstable-feature-attribute",
            Self::TestOptionOutsideTests { .. } => "test-option-outside-tests",
            Self::TestOptionByFeature { .. } => "test-option-by-feature",
            Self::TestListUnknown { .. } => "test-list-unknown",
            Self::TestModuleUnlisted { .. } => "test-module-unlisted",
            Self::TestModuleInline { .. } => "test-module-inline",
            Self::TestModulePath { .. } => "test-module-path",
            Self::TestSourceLink { .. } => "test-source-link",
            Self::TestSupportTurnsOn { .. } => "test-support-turns-on",
        }
    }

    /// The fields of the violation, for a program that reads the result: the crate, the
    /// dependency, the key, the file… as they apply.
    pub fn fields(&self) -> Value {
        fn text(value: &str) -> Value {
            document::string(value)
        }
        fn layer(value: u32) -> Value {
            Value::from(value)
        }
        let fields: Vec<(&str, Value)> = match self {
            Self::MissingFromTable { name }
            | Self::MissingFromWorkspace { name }
            | Self::MapNamesUnknownCrate { name }
            | Self::BuildScriptUnjustified { name }
            | Self::MechanicWithoutModule { name } => vec![("crate", text(name))],
            Self::ManifestDisagrees {
                name,
                table,
                manifest,
            } => vec![
                ("crate", text(name)),
                ("table_layer", layer(*table)),
                ("manifest_layer", manifest.map_or(Value::Null, layer)),
            ],
            Self::MapDisagrees { name, table, map } => vec![
                ("crate", text(name)),
                ("table_layer", layer(*table)),
                ("map_layer", map.map_or(Value::Null, layer)),
            ],
            Self::MalformedLayer { name, written } => {
                vec![("crate", text(name)), ("written", text(written))]
            }
            Self::UpwardDependency {
                from,
                from_layer,
                to,
                to_layer,
                kind,
            } => vec![
                ("crate", text(from)),
                ("layer", layer(*from_layer)),
                ("dependency", text(to)),
                ("dependency_layer", layer(*to_layer)),
                ("dependency_kind", text(kind.label())),
            ],
            Self::EngineDependsOnTooling { from, to, kind } => vec![
                ("crate", text(from)),
                ("dependency", text(to)),
                ("dependency_kind", text(kind.label())),
            ],
            Self::PathOutsideWorkspace { from, path, kind } => vec![
                ("crate", text(from)),
                ("path", document::string(path.display().to_string())),
                ("dependency_kind", text(kind.label())),
            ],
            Self::PathPackageOutsideWorkspace { name, version } => vec![
                ("dependency", text(name)),
                ("version", text(version)),
                ("file", text(LOCK_FILE)),
            ],
            Self::Cycle { path } => {
                vec![("crates", document::strings(path.iter().map(String::as_str)))]
            }
            Self::MalformedMetadata { name, key, written } => vec![
                ("crate", text(name)),
                ("key", text(key)),
                ("written", text(written)),
            ],
            Self::SocleDependsOnModule { name, module } => {
                vec![("crate", text(name)), ("module", text(module))]
            }
            Self::RequiresNotADependency { name, module }
            | Self::RequiresUnknownModule { name, module } => vec![
                ("crate", text(name)),
                ("key", text("module.requires")),
                ("module", text(module)),
            ],
            Self::DomainReserved {
                name,
                domain,
                owner,
            } => vec![
                ("crate", text(name)),
                ("domain", text(domain)),
                ("owner", text(owner)),
            ],
            Self::DomainOwnedTwice { domain, owners } => vec![
                ("domain", text(domain)),
                (
                    "owners",
                    document::strings(owners.iter().map(String::as_str)),
                ),
            ],
            Self::PublicDepNotADependency { name, dependency } => vec![
                ("crate", text(name)),
                ("key", text("public-deps")),
                ("dependency", text(dependency)),
            ],
            Self::JustificationNotFound {
                name,
                key,
                reference,
            } => vec![
                ("crate", text(name)),
                ("key", text(key)),
                ("reference", document::optional_string(reference.as_deref())),
            ],
            Self::ToolInGame { game, name }
            | Self::EditorModuleInGame { game, name }
            | Self::ModuleNotOnServer { game, name }
            | Self::EffectsOnServer { game, name } => {
                vec![("game", text(game)), ("crate", text(name))]
            }
            Self::MacroSupportInGame { game, path } => vec![
                ("game", text(game)),
                ("crates", document::strings(path.iter().map(String::as_str))),
            ],
            Self::OnlyInWidens {
                game,
                module,
                mark,
                required,
                required_mark,
            } => vec![
                ("game", text(game)),
                ("module", text(module)),
                ("mark", text(mark)),
                ("required", text(required)),
                ("required_mark", text(required_mark)),
            ],
            Self::DefaultOnlyInInvalid { name, written } => vec![
                ("crate", text(name)),
                ("key", text("module.default-only-in")),
                ("written", text(written)),
            ],
            Self::NeedsNotAFact { name, fact } => vec![
                ("crate", text(name)),
                ("key", text("module.needs")),
                ("written", text(fact)),
            ],
            Self::PlatformFeatureUnknown { name, feature } => {
                vec![("crate", text(name)), ("feature", text(feature))]
            }
            Self::PlatformUnknown {
                name,
                feature,
                platform,
            } => vec![
                ("crate", text(name)),
                ("feature", text(feature)),
                ("platform", text(platform)),
            ],
            Self::PlatformFeatureLeaks {
                name,
                feature,
                activates,
                platforms,
            } => vec![
                ("crate", text(name)),
                ("feature", text(feature)),
                ("activates", text(activates)),
                (
                    "platforms",
                    document::strings(platforms.iter().map(String::as_str)),
                ),
            ],
            Self::PlatformDependencyLeaks {
                name,
                dependency,
                activates,
                platforms,
            } => vec![
                ("crate", text(name)),
                ("dependency", text(dependency)),
                ("activates", text(activates)),
                (
                    "platforms",
                    document::strings(platforms.iter().map(String::as_str)),
                ),
            ],
            Self::RefusedDependency {
                name,
                dependency,
                kind,
            } => vec![
                ("crate", text(name)),
                ("dependency", text(dependency)),
                ("dependency_kind", text(kind.label())),
            ],
            Self::ReservedDependency {
                name,
                dependency,
                owner,
            } => vec![
                ("crate", text(name)),
                ("dependency", text(dependency)),
                ("owner", text(owner)),
            ],
            Self::WorkspaceDependencyUncited { dependency } => {
                vec![("dependency", text(dependency)), ("file", text(MANIFEST))]
            }
            Self::CargoPathsOverride { file } | Self::SecondToolchainFile { file } => {
                vec![("file", text(file))]
            }
            Self::UnstableFeatureAttribute { name, file, line } => vec![
                ("crate", text(name)),
                ("file", text(file)),
                ("line", document::count(*line)),
            ],
            Self::TestOptionOutsideTests { from, to, option } => vec![
                ("crate", text(from)),
                ("dependency", text(to)),
                ("option", text(option)),
            ],
            Self::TestOptionByFeature {
                package,
                feature,
                option,
            } => vec![
                ("crate", text(package)),
                ("feature", text(feature)),
                ("option", text(option)),
            ],
            Self::TestListUnknown { entry } => vec![("entry", text(entry))],
            Self::TestModuleUnlisted {
                package,
                file,
                module,
            }
            | Self::TestModuleInline {
                package,
                file,
                module,
            }
            | Self::TestModulePath {
                package,
                file,
                module,
            } => vec![
                ("crate", text(package)),
                ("file", text(file)),
                ("module", text(module)),
            ],
            Self::TestSourceLink { package, file } => {
                vec![("crate", text(package)), ("file", text(file))]
            }
            Self::TestSupportTurnsOn { package, turned_on } => vec![
                ("crate", text(package)),
                (
                    "turned_on",
                    document::strings(turned_on.iter().map(String::as_str)),
                ),
            ],
        };
        document::object(fields)
    }
}

impl fmt::Display for Violation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingFromTable { name } => {
                write!(
                    formatter,
                    "`{name}` is in `{ENGINE_DIRECTORY}/` but not in `{CRATE_TABLE}`"
                )
            }
            Self::MissingFromWorkspace { name } => write!(
                formatter,
                "`{CRATE_TABLE}` lists `{name}`, which is not a crate of `{ENGINE_DIRECTORY}/`"
            ),
            Self::ManifestDisagrees {
                name,
                table,
                manifest,
            } => {
                write!(
                    formatter,
                    "`{CRATE_TABLE}` puts `{name}` in layer {table}, its manifest "
                )?;
                match manifest {
                    Some(layer) => write!(formatter, "declares layer {layer}"),
                    None => write!(formatter, "declares no layer"),
                }
            }
            Self::MapDisagrees { name, table, map } => {
                write!(
                    formatter,
                    "`{CRATE_TABLE}` puts `{name}` in layer {table}, `{LAYER_MAP}` "
                )?;
                match map {
                    Some(layer) => write!(formatter, "lists it in layer {layer}")?,
                    None => write!(formatter, "does not list it")?,
                }
                write!(formatter, ": regenerate the map from the table")
            }
            Self::MalformedLayer { name, written } => write!(
                formatter,
                "the manifest of `{name}` declares the layer {written}, which is not a layer \
                 number"
            ),
            Self::MapNamesUnknownCrate { name } => write!(
                formatter,
                "`{LAYER_MAP}` lists `{name}`, which `{CRATE_TABLE}` does not: regenerate the \
                 map from the table"
            ),
            Self::UpwardDependency {
                from,
                from_layer,
                to,
                to_layer,
                kind,
            } => write!(
                formatter,
                "`{from}` (layer {from_layer}) depends on `{to}` (layer {to_layer}), a higher \
                 layer ({} dependency)",
                kind.label()
            ),
            Self::EngineDependsOnTooling { from, to, kind } => write!(
                formatter,
                "`{from}`, a crate of the engine, depends on `{to}`, which lives outside \
                 `{ENGINE_DIRECTORY}/` ({} dependency)",
                kind.label()
            ),
            Self::PathOutsideWorkspace { from, path, kind } => write!(
                formatter,
                "`{from}` depends on the path `{}`, where no member of the workspace lives \
                 ({} dependency): make it a member, or take the crate from a registry",
                path.display(),
                kind.label()
            ),
            Self::PathPackageOutsideWorkspace { name, version } => write!(
                formatter,
                "`{LOCK_FILE}` lists `{name}` {version}, taken from a path outside the \
                 workspace by a dependency, a `[patch]` or a `[replace]`: make it a member, or \
                 take the crate from a registry"
            ),
            Self::Cycle { path } => {
                write!(formatter, "dependency cycle: ")?;
                for name in path {
                    write!(formatter, "`{name}` -> ")?;
                }
                match path.first() {
                    Some(first) => write!(formatter, "`{first}`"),
                    None => Ok(()),
                }
            }
            Self::MalformedMetadata { name, key, written } if key == PROJECT_METADATA_TABLE => {
                write!(
                    formatter,
                    "the manifest of `{name}` writes {written} for `{key}` of \
                     `[package.metadata]`, which takes a table"
                )
            }
            Self::MalformedMetadata { name, key, written } => write!(
                formatter,
                "the manifest of `{name}` writes {written} for `{key}` of \
                 `[package.metadata.{PROJECT_METADATA_TABLE}]`, which takes another type"
            ),
            Self::SocleDependsOnModule { name, module } => write!(
                formatter,
                "`{name}`, a crate of the foundation, depends on the module `{module}`: the \
                 foundation never depends on a module"
            ),
            Self::RequiresNotADependency { name, module } => write!(
                formatter,
                "`{name}` requires the module `{module}` without depending on its crate: add \
                 the dependency, or remove it from `requires`"
            ),
            Self::RequiresUnknownModule { name, module } => write!(
                formatter,
                "`{name}` requires the module `{module}`, which no crate of the workspace \
                 declares"
            ),
            Self::DomainReserved {
                name,
                domain,
                owner,
            } => write!(
                formatter,
                "`{name}` takes the domain `{domain}`, reserved for the module `{owner}`"
            ),
            Self::DomainOwnedTwice { domain, owners } => write!(
                formatter,
                "the domain `{domain}` is owned by {}: a domain has one owner",
                owners
                    .iter()
                    .map(|owner| format!("`{owner}`"))
                    .collect::<Vec<_>>()
                    .join(" and ")
            ),
            Self::PublicDepNotADependency { name, dependency } => write!(
                formatter,
                "`{name}` declares `{dependency}` in `public-deps`, but does not depend on it"
            ),
            Self::BuildScriptUnjustified { name } => write!(
                formatter,
                "`{name}` has a build script and no `build-script = \"<design>#<section>\"` in \
                 `[package.metadata.t3dd]` that names the section of a design justifying it"
            ),
            Self::JustificationNotFound {
                name,
                key,
                reference,
            } => match reference {
                Some(reference) => write!(
                    formatter,
                    "`{key}` of `{name}` refers to `{reference}`, a file or a section that does \
                     not exist: write `<design>#<section>`, the design relative to the root and \
                     the section as its heading starts"
                ),
                None => write!(
                    formatter,
                    "`{key}` of `{name}` refers to no section of a design: write \
                     `<design>#<section>`"
                ),
            },
            Self::ToolInGame { game, name } => write!(
                formatter,
                "`{name}`, a crate of the tools, is in the graph of the game `{game}`"
            ),
            Self::EditorModuleInGame { game, name } => write!(
                formatter,
                "`{name}`, a module of the editor only, is in the graph of the game `{game}`"
            ),
            Self::ModuleNotOnServer { game, name } => write!(
                formatter,
                "`{name}` is in `{game}`, a program built for the server host, and its \
                 `hosts` do not name the server"
            ),
            Self::EffectsOnServer { game, name } => write!(
                formatter,
                "`{name}`, a crate of the visual effects, is in `{game}`, a program built for \
                 the server host"
            ),
            Self::MacroSupportInGame { game, path } => write!(
                formatter,
                "the game `{game}` reaches `{MACRO_SUPPORT_CRATE}` by {}, a path that goes \
                 through no crate of procedural macros: only those take it, so that it is built \
                 for the machine that compiles and never in a program",
                path.iter()
                    .map(|name| format!("`{name}`"))
                    .collect::<Vec<_>>()
                    .join(" -> ")
            ),
            Self::OnlyInWidens {
                game,
                module,
                mark,
                required,
                required_mark,
            } => write!(
                formatter,
                "in `{game}`, the module `{module}` is kept in the `{mark}` outputs and \
                 requires `{required}`, kept only in the `{required_mark}` ones"
            ),
            Self::DefaultOnlyInInvalid { name, written } => write!(
                formatter,
                "`{name}` writes `{written}` for `default-only-in`: choose among {}",
                MARKS.map(|mark| format!("`{mark}`")).join(", ")
            ),
            Self::NeedsNotAFact { name, fact } => write!(
                formatter,
                "`{name}` needs `{fact}`, which is not the name of a fact: at least \
                 {FACT_LEAST_SEGMENTS} segments joined by `{FACT_SEPARATOR}`, a domain then a \
                 name, of lowercase letters, digits and `_`, {FACT_LONGEST_NAME} characters at \
                 most"
            ),
            Self::MechanicWithoutModule { name } => write!(
                formatter,
                "`{name}`, the crate of a game mechanic, has no \
                 `[package.metadata.t3dd.module]`: each mechanic is a module"
            ),
            Self::PlatformFeatureUnknown { name, feature } => write!(
                formatter,
                "`{name}` ties to platforms the feature `{feature}`, which it does not have"
            ),
            Self::PlatformUnknown {
                name,
                feature,
                platform,
            } => write!(
                formatter,
                "`{name}` ties its feature `{feature}` to `{platform}`, which is not a platform \
                 of the project"
            ),
            Self::PlatformFeatureLeaks {
                name,
                feature,
                activates,
                platforms,
            } => write!(
                formatter,
                "the feature `{feature}` of `{name}` turns on `{activates}`, tied to {}, \
                 without being tied to those platforms or fewer itself",
                platforms.join(", ")
            ),
            Self::PlatformDependencyLeaks {
                name,
                dependency,
                activates,
                platforms,
            } => write!(
                formatter,
                "`{name}` declares its dependency `{dependency}` for more platforms than \
                 `{activates}`, which it turns on and which is tied to {}: declare it under \
                 `[target.'cfg(…)'.dependencies]` for those platforms or fewer",
                platforms.join(", ")
            ),
            Self::RefusedDependency {
                name,
                dependency,
                kind,
            } => write!(
                formatter,
                "`{name}` depends on `{dependency}` ({} dependency), a crate the maintainer \
                 refuses",
                kind.label()
            ),
            Self::ReservedDependency {
                name,
                dependency,
                owner,
            } => write!(
                formatter,
                "`{name}` depends on `{dependency}`, which only `{owner}` may use: go through \
                 `{owner}`"
            ),
            Self::WorkspaceDependencyUncited { dependency } => write!(
                formatter,
                "`{dependency}` of `[workspace.dependencies]` is cited by no design, nor by the \
                 stack table of a work package whose designs are not validated: remove it, or \
                 have a design cite it"
            ),
            Self::CargoPathsOverride { file } => write!(
                formatter,
                "`{file}` replaces crates through the `paths` key, which escapes the checks of \
                 the workspace: remove the key"
            ),
            Self::SecondToolchainFile { file } => write!(
                formatter,
                "`{file}` pins a compiler: the project pins one, at its root"
            ),
            Self::UnstableFeatureAttribute { name, file, line } => write!(
                formatter,
                "{file}:{line}: `{name}` turns on a feature of a nightly compiler: the \
                 workspace builds with the stable one"
            ),
            Self::TestOptionOutsideTests { from, to, option } => write!(
                formatter,
                "`{from}` turns on `{option}` of `{to}`, an option of the tests, outside \
                 `[dev-dependencies]`: only a declaration of `[dev-dependencies]` asks it, so \
                 that no build shipped holds the tests; an exception wanted in a build shipped \
                 is written in `{TEST_OPTION_LIST}`"
            ),
            Self::TestOptionByFeature {
                package,
                feature,
                option,
            } => write!(
                formatter,
                "the feature `{feature}` of `{package}` turns on `{option}`, an option of the \
                 tests: only a declaration of `[dev-dependencies]`, or another option of the \
                 tests, asks it, never a feature, `default` among them"
            ),
            Self::TestListUnknown { entry } => write!(
                formatter,
                "`{TEST_OPTION_LIST}` names `{entry}`, which nothing of the workspace is: no \
                 member declares the option, the crate that asks no longer turns the option on \
                 outside the tests, no source file under the `src/` of a member bears the name of \
                 the module, or no member bears the name; remove the line or correct it"
            ),
            Self::TestModuleUnlisted {
                package,
                file,
                module,
            } => write!(
                formatter,
                "`{file}` of `{package}` places the module `{module}` under a condition true only \
                 with an option of the tests, and `{TEST_OPTION_LIST}` does not name it: name it \
                 there as a module of aids (kind `module`, name `{package}/{module}`, or \
                 `*/{module}` for every crate), so that no shipped program compiles its files"
            ),
            Self::TestModuleInline {
                package,
                file,
                module,
            } => write!(
                formatter,
                "`{file}` of `{package}` writes the module `{module}` within itself, under a \
                 condition true only with an option of the tests: no file of a module of aids \
                 holds it, so no check can tell it in a shipped program; move it to a file of its \
                 own and name it in `{TEST_OPTION_LIST}`"
            ),
            Self::TestModulePath {
                package,
                file,
                module,
            } => write!(
                formatter,
                "`{file}` of `{package}` places the module `{module}` under a condition true only \
                 with an option of the tests, in a file a `#[path]` names: that file may bear \
                 another name than the module, so no module of aids of `{TEST_OPTION_LIST}` would \
                 tell it in a shipped program; remove the `#[path]` so that the file bears the \
                 name of the module, and name it in the list"
            ),
            Self::TestSourceLink { package, file } => write!(
                formatter,
                "`{file}` under the sources of `{package}` is a link: the check of the modules of \
                 aids never follows a link, which could lead out of the repository or around in \
                 a loop, so the files it reaches could not be told; replace it with the files \
                 themselves"
            ),
            Self::TestSupportTurnsOn { package, turned_on } => write!(
                formatter,
                "the option `{TEST_SUPPORT}` of `{package}` turns on {}: it is declared \
                 `{TEST_SUPPORT} = []` and turns on nothing",
                turned_on
                    .iter()
                    .map(|entry| format!("`{entry}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The messages that state a rule read it in the constants of the rule.
    #[test]
    fn the_messages_state_the_rules_of_their_constants() {
        let invalid = Violation::DefaultOnlyInInvalid {
            name: "t3dd_sky".to_owned(),
            written: "sometimes".to_owned(),
        }
        .to_string();
        for mark in MARKS {
            assert!(invalid.contains(&format!("`{mark}`")), "{invalid}");
        }
        let not_a_fact = Violation::NeedsNotAFact {
            name: "t3dd_sky".to_owned(),
            fact: "GPU".to_owned(),
        }
        .to_string();
        assert!(
            not_a_fact.contains(&format!("{FACT_LONGEST_NAME} characters at most")),
            "{not_a_fact}"
        );
        assert!(
            not_a_fact.contains(&format!("at least {FACT_LEAST_SEGMENTS} segments")),
            "{not_a_fact}"
        );
        let not_a_table = Violation::MalformedMetadata {
            name: "t3dd_sky".to_owned(),
            key: PROJECT_METADATA_TABLE.to_owned(),
            written: "\"module\"".to_owned(),
        }
        .to_string();
        assert!(not_a_table.contains("takes a table"), "{not_a_table}");
    }

    /// One identifier, one form of fields: the leak through a feature and the leak through
    /// a declaration have each their own.
    #[test]
    fn each_leak_has_its_identifier() {
        let platforms = vec!["macos".to_owned()];
        let feature = Violation::PlatformFeatureLeaks {
            name: "app".to_owned(),
            feature: "render".to_owned(),
            activates: "gpu/metal".to_owned(),
            platforms: platforms.clone(),
        };
        let declaration = Violation::PlatformDependencyLeaks {
            name: "app".to_owned(),
            dependency: "gpu".to_owned(),
            activates: "gpu/metal".to_owned(),
            platforms,
        };
        assert_eq!(feature.identifier(), "platform-feature-leaks");
        assert_eq!(declaration.identifier(), "platform-dependency-leaks");
        assert!(feature.fields().get("feature").is_some());
        assert!(declaration.fields().get("dependency").is_some());
    }
}
