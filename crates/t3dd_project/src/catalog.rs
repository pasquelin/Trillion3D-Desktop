//! The catalogue of the engine's modules, `t3dd.modules.v2`: drawn from the manifests of
//! every crate of kind `module` of the engine's repository, versioned, shipped with the
//! tool (docs/design/core.md §3.6). It holds what the tools and the module window show of
//! each module, and the part a game's generated list needs (names, domains, hosts). It also
//! says where the crates the generated list names live, so that a new project can depend
//! on them.

use std::path::Path;

use t3dd_base::{EngineError, HostKind, MessageTemplate};
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, TableLike, value};

use crate::build_mark::DESCRIPTIONS_OPTION;
use crate::codes;
use crate::error::{fail, text};
use crate::only_in::OnlyIn;
use crate::programs::{MetadataRequest, RustTools};
use crate::writer::ProjectWriter;

/// The format of the catalogue, written in its `format` key.
pub const CATALOG_FORMAT: &str = "t3dd.modules.v2";

/// Fixed (format): the format before the state at the launch was asked of every module.
const OLD_CATALOG_FORMAT: &str = "t3dd.modules.v1";

/// Fixed (format): the name of the command that writes the catalogue again, as the head of a
/// written catalogue, the hint of a refusal and the refusal of an old catalogue name it.
const EXPORT_NAME: &str = "project.module.export_catalog";

/// Fixed (format): the two states a module may take at the launch, as a manifest writes them.
const STATE_ON: &str = "on";
const STATE_OFF: &str = "off";

/// Fixed (structure): the crates of the engine that a game names besides its modules: the
/// facade that starts the engine, the contract of the modules and the foundation types that
/// the generated list writes, and the crate that installs the global allocator. It is what
/// the generated list and the main file of a new project name.
pub const ENGINE_CRATES: [&str; 4] = ["t3dd_alloc", "t3dd_base", "t3dd_engine", "t3dd_module"];

/// The kind of crate that is a module (`[package.metadata.t3dd] kind`).
const MODULE_KIND: &str = "module";

/// The value of `switch-scope` that asks the `admin` scope to switch a module.
const ADMIN_SCOPE: &str = "admin";

/// The keys of the catalogue and of a module's manifest.
pub(crate) mod key {
    pub const FORMAT: &str = "format";
    pub const EDITION: &str = "edition";
    pub const DESCRIPTIONS_OPTION: &str = "descriptions-option";
    pub const FEATURES: &str = "features";
    pub const ENGINE_CRATE: &str = "engine-crate";
    pub const MODULE: &str = "module";
    pub const NAME: &str = "name";
    pub const CRATE: &str = "crate";
    pub const PATH: &str = "path";
    pub const VERSION: &str = "version";
    pub const DESCRIPTION: &str = "description";
    pub const CHANTIER: &str = "chantier";
    pub const HOSTS: &str = "hosts";
    pub const PLATFORMS: &str = "platforms";
    pub const EXTRA_DOMAINS: &str = "extra-domains";
    pub const REQUIRES: &str = "requires";
    pub const PROVIDES: &str = "provides";
    pub const NEEDS: &str = "needs";
    pub const INITIAL_STATE: &str = "initial-state";
    pub const DEVELOPMENT: &str = "development";
    pub const SHIPPED: &str = "shipped";
    pub const ACTIVE_BY_DEFAULT: &str = "active-by-default";
    pub const DEFAULT_ONLY_IN: &str = "default-only-in";
    pub const SWITCH_SCOPE: &str = "switch-scope";
    pub const RELOADABLE: &str = "reloadable";
    pub const KIND: &str = "kind";
    pub const METADATA: &str = "metadata";
    pub const PROJECT_TABLE: &str = "t3dd";
    /// Only in the module table of a game: the path, in the game's crate, of the `static`
    /// that implements `ModuleDefinition` (docs/design/core.md, amendment 49, point 4).
    pub const DEFINITION: &str = "definition";
}

/// Fixed (format): how a refusal of the module table of a game's manifest names that table.
pub(crate) const GAME_MODULE_TABLE: &str = "[package.metadata.t3dd.module]";

/// A crate of the engine that a game names, and where it lives in the engine's repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineCrate {
    /// The name of the crate.
    pub name: String,
    /// Its directory, relative to the root of the engine's repository, with `/`.
    pub path: String,
    /// Whether it offers the option that puts the explanations of the commands in a build
    /// (`descriptions`), which the feature `t3dd-test` of a game turns on.
    pub offers_descriptions: bool,
}

/// One module of the catalogue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogModule {
    /// Its stable name, which is also the domain of its commands.
    pub name: String,
    /// The crate that carries it.
    pub crate_name: String,
    /// The directory of the crate, relative to the root of the engine's repository.
    pub path: String,
    /// The version of the crate.
    pub version: String,
    /// What it does: the description of its manifest.
    pub description: String,
    /// The work package that delivers it (the key `chantier` of its manifest).
    pub work_package: String,
    /// The hosts it may live in.
    pub hosts: Vec<HostKind>,
    /// The systems it runs on (`cfg(target_os)` names); every system when empty.
    pub platforms: Vec<String>,
    /// The other domains of commands it owns.
    pub extra_domains: Vec<String>,
    /// The modules it needs, by name.
    pub requires: Vec<String>,
    /// The types a scene may name from it.
    pub provides: Vec<String>,
    /// The facts without which it is blocked.
    pub needs: Vec<String>,
    /// Whether it is on at the launch, by the profile of the launch.
    pub initial_state: CatalogInitialState,
    /// Whether a new project takes it.
    pub active_by_default: bool,
    /// The mark it takes when a project takes it without saying one.
    pub default_only_in: OnlyIn,
    /// Whether switching it on or off asks the `admin` scope.
    pub switch_needs_admin: bool,
    /// Whether its code may be reloaded on a workstation.
    pub reloadable: bool,
    /// Whether its crate offers the option that puts the explanations of the commands in a
    /// build (`descriptions`), which the feature `t3dd-test` of a game turns on.
    pub offers_descriptions: bool,
}

/// Whether a module is switched on at the launch, in development and in a shipped game: the
/// key `initial-state` of its manifest, which every module gives: it has no default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CatalogInitialState {
    /// On in development (and in a host without a window).
    pub development: bool,
    /// On in a shipped game.
    pub shipped: bool,
}

impl CatalogModule {
    /// The domains of commands it owns: its name, then its other domains.
    pub fn domains(&self) -> impl Iterator<Item = &str> {
        core::iter::once(self.name.as_str()).chain(self.extra_domains.iter().map(String::as_str))
    }

    /// Whether it may live in `host` on the system `platform`.
    pub fn fits(&self, host: HostKind, platform: &str) -> bool {
        self.hosts.contains(&host)
            && (self.platforms.is_empty() || self.platforms.iter().any(|known| known == platform))
    }

    /// The text that its load fingerprint's catalogue part is drawn from: every field that
    /// a module's interface with the host depends on.
    pub(crate) fn interface_text(&self) -> String {
        let mut text = format!("{}\n{}\n{}\n", self.name, self.crate_name, self.version);
        push_line(&mut text, host_strs(&self.hosts));
        for texts in [
            &self.platforms,
            &self.extra_domains,
            &self.requires,
            &self.provides,
            &self.needs,
        ] {
            push_line(&mut text, strs(texts));
        }
        text.push_str(if self.reloadable { "true\n" } else { "false\n" });
        text
    }
}

/// The catalogue of the engine's modules: made only through [`ModuleCatalog::parse`] or
/// [`export_catalog`], which check it whole and keep its lists in the order of their names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleCatalog {
    /// The edition of Rust the engine is written in, which a new game takes: the one of its
    /// manifest (`[workspace.package] edition`), which the crates a game names inherit.
    pub(crate) edition: String,
    /// The crates a game names besides its modules, in the order of their names.
    pub(crate) engine_crates: Vec<EngineCrate>,
    /// The modules, in the order of their names.
    pub(crate) modules: Vec<CatalogModule>,
}

static INVALID_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the catalogue of modules is not valid at {place}: {reason}",
    &["place", "reason"],
    Some("export it again from the engine's repository"),
    Some(EXPORT_NAME),
);

/// The catalogue is not valid at `place`.
pub(crate) fn invalid(place: &str, reason: &str) -> EngineError {
    fail(
        codes::CATALOG_INVALID,
        &INVALID_TEMPLATE,
        vec![("place", text(place)), ("reason", text(reason))],
    )
}

static UNKNOWN_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "no module {module} in the catalogue of the engine",
    &["module"],
    Some("list the modules of the engine"),
    Some("project.module.list"),
);

impl ModuleCatalog {
    /// A catalogue without anything yet, filled by a reader, then checked by `settle`.
    fn empty() -> Self {
        Self {
            edition: String::new(),
            engine_crates: Vec::new(),
            modules: Vec::new(),
        }
    }

    /// The edition of Rust the engine is written in, which a new game takes.
    pub fn edition(&self) -> &str {
        &self.edition
    }

    /// Whether the crate `crate_name` of the engine, a module's or one every game names,
    /// offers the option that puts the explanations of the commands in a build.
    pub fn offers_descriptions(&self, crate_name: &str) -> bool {
        self.engine_crate(crate_name)
            .map(|known| known.offers_descriptions)
            .or_else(|| {
                self.module_of_crate(crate_name)
                    .map(|module| module.offers_descriptions)
            })
            .unwrap_or(false)
    }

    /// The modules, in the order of their names.
    pub fn modules(&self) -> &[CatalogModule] {
        &self.modules
    }

    /// The crates a game names besides its modules, in the order of their names.
    pub fn engine_crates(&self) -> &[EngineCrate] {
        &self.engine_crates
    }

    /// The module named `name`.
    pub fn module(&self, name: &str) -> Option<&CatalogModule> {
        self.modules
            .binary_search_by(|module| module.name.as_str().cmp(name))
            .ok()
            .and_then(|at| self.modules.get(at))
    }

    /// The module named `name`, or the error that says it is unknown.
    pub fn known(&self, name: &str) -> Result<&CatalogModule, EngineError> {
        self.module(name).ok_or_else(|| {
            fail(
                codes::MODULE_UNKNOWN,
                &UNKNOWN_TEMPLATE,
                vec![("module", text(name))],
            )
        })
    }

    /// The module carried by the crate `crate_name`.
    pub fn module_of_crate(&self, crate_name: &str) -> Option<&CatalogModule> {
        self.modules
            .iter()
            .find(|module| module.crate_name == crate_name)
    }

    /// The crate of the engine named `name`.
    pub fn engine_crate(&self, name: &str) -> Option<&EngineCrate> {
        self.engine_crates
            .binary_search_by(|known| known.name.as_str().cmp(name))
            .ok()
            .and_then(|at| self.engine_crates.get(at))
    }

    /// This catalogue with the module a game declares in its own manifest among its modules,
    /// in the order of their names: what the generated list, `project.module.check` and
    /// `project.module.check_presence` read, so that they see it as any module. The reading
    /// of the game's manifest already refused a name taken and a requirement unknown, so the
    /// catalogue holds together. A copy, not a view: every reader takes a catalogue and its
    /// modules as one slice in the order of their names (the start order, the marks, the
    /// list of the window, the directory written); the copy, a few dozen entries, is made
    /// once per command, which reads the game's manifest from the disk anyway.
    pub(crate) fn with_game_module(&self, module: &CatalogModule) -> Self {
        let mut extended = self.clone();
        let at = extended
            .modules
            .partition_point(|known| known.name < module.name);
        extended.modules.insert(at, module.clone());
        extended
    }

    /// The first module `module` requires that this catalogue does not hold.
    pub(crate) fn unknown_requirement<'m>(&self, module: &'m CatalogModule) -> Option<&'m str> {
        module
            .requires
            .iter()
            .map(String::as_str)
            .find(|required| self.module(required).is_none())
    }

    /// Reads a catalogue written by [`ModuleCatalog::to_text`].
    pub fn parse(written: &str) -> Result<Self, EngineError> {
        let document: DocumentMut = written
            .parse()
            .map_err(|error: toml_edit::TomlError| invalid("its text", error.message()))?;
        match document.get(key::FORMAT).and_then(Item::as_str) {
            Some(CATALOG_FORMAT) => {}
            Some(OLD_CATALOG_FORMAT) => {
                return Err(invalid(
                    key::FORMAT,
                    &format!(
                        "format `{OLD_CATALOG_FORMAT}`, written before every module said its state at the launch: write it again with `t3dd {EXPORT_NAME}`"
                    ),
                ));
            }
            Some(other) => {
                return Err(invalid(
                    key::FORMAT,
                    &format!("format `{other}`, expected `{CATALOG_FORMAT}`"),
                ));
            }
            None => return Err(invalid(key::FORMAT, "no format")),
        }
        let mut catalog = ModuleCatalog::empty();
        catalog.edition = match document.get(key::EDITION) {
            Some(item) => item
                .as_str()
                .ok_or_else(|| invalid(key::EDITION, "not a text"))?
                .to_owned(),
            None => String::new(),
        };
        for table in tables(&document, key::ENGINE_CRATE)? {
            let fields = TomlFields {
                table,
                manifest: None,
            };
            catalog.engine_crates.push(EngineCrate {
                name: fields.required(key::ENGINE_CRATE, key::NAME)?,
                path: fields.required(key::ENGINE_CRATE, key::PATH)?,
                offers_descriptions: fields.flag(key::DESCRIPTIONS_OPTION)?.unwrap_or(false),
            });
        }
        for table in tables(&document, key::MODULE)? {
            let fields = TomlFields {
                table,
                manifest: None,
            };
            let place = fields.place();
            let identity = Identity {
                crate_name: fields.required(&place, key::CRATE)?,
                path: fields.required(&place, key::PATH)?,
                version: fields.required(&place, key::VERSION)?,
                description: fields.text(key::DESCRIPTION)?.unwrap_or_default(),
                work_package: fields.text(key::CHANTIER)?.unwrap_or_default(),
                offers_descriptions: fields.flag(key::DESCRIPTIONS_OPTION)?.unwrap_or(false),
            };
            catalog.modules.push(read_module(&fields, identity)?);
        }
        catalog.settle()?;
        Ok(catalog)
    }

    /// Reads the catalogue from the description Cargo prints of the engine's workspace,
    /// without its dependencies.
    pub(crate) fn from_metadata(description: &serde_json::Value) -> Result<Self, EngineError> {
        let root = description
            .get("workspace_root")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| invalid("the description of the engine", "no workspace root"))?;
        let packages = description
            .get("packages")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| invalid("the description of the engine", "no packages"))?;
        let mut catalog = ModuleCatalog::empty();
        for package in packages {
            let name = json_text(package, key::NAME)?;
            let manifest = json_text(package, "manifest_path")?;
            let directory = Path::new(&manifest)
                .parent()
                .ok_or_else(|| invalid(&name, "a manifest without a directory"))?;
            let relative = directory
                .strip_prefix(root)
                .map_err(|_| invalid(&name, "a member outside the workspace"))?;
            let path = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<String>>()
                .join("/");
            let offers_descriptions = package
                .get(key::FEATURES)
                .and_then(|features| features.get(DESCRIPTIONS_OPTION))
                .is_some();
            if ENGINE_CRATES.contains(&name.as_str()) {
                // The edition the engine is written in: the one its crates inherit from its
                // manifest, the same for each crate a game names.
                let edition = json_text(package, key::EDITION)?;
                if catalog.edition.is_empty() {
                    catalog.edition = edition;
                } else if catalog.edition != edition {
                    return Err(invalid(
                        &name,
                        &format!(
                            "its edition {edition} is not {}, the one of the other crates a \
                             game names",
                            catalog.edition
                        ),
                    ));
                }
                catalog.engine_crates.push(EngineCrate {
                    name: name.clone(),
                    path: path.clone(),
                    offers_descriptions,
                });
            }
            let Some(project) = package
                .get(key::METADATA)
                .and_then(|metadata| metadata.get(key::PROJECT_TABLE))
            else {
                continue;
            };
            if project.get(key::KIND).and_then(serde_json::Value::as_str) != Some(MODULE_KIND) {
                continue;
            }
            let table = project
                .get(key::MODULE)
                .ok_or_else(|| invalid(&name, "a module crate without a module table"))?;
            let identity = Identity {
                crate_name: name.clone(),
                path,
                version: json_text(package, key::VERSION)?,
                description: json_text_or_empty(package, key::DESCRIPTION),
                work_package: json_text_or_empty(project, key::CHANTIER),
                offers_descriptions,
            };
            catalog.modules.push(read_module(
                &JsonFields {
                    object: table,
                    place: &name,
                },
                identity,
            )?);
        }
        catalog.settle()?;
        Ok(catalog)
    }

    /// Puts the lists in the order of their names and checks the catalogue whole: every
    /// crate a game names is there, no module name twice, and every module a module requires
    /// in the catalogue.
    fn settle(&mut self) -> Result<(), EngineError> {
        self.modules
            .sort_by(|left, right| left.name.cmp(&right.name));
        self.engine_crates
            .sort_by(|left, right| left.name.cmp(&right.name));
        for wanted in ENGINE_CRATES {
            if self.engine_crate(wanted).is_none() {
                return Err(invalid(
                    wanted,
                    "a crate every game names is not in the catalogue",
                ));
            }
        }
        if self.edition.is_empty() {
            return Err(invalid(
                key::EDITION,
                "the edition of Rust the engine is written in is not said",
            ));
        }
        // In the order of their names, two modules of one name are neighbours.
        for (left, right) in self.modules.iter().zip(self.modules.iter().skip(1)) {
            if left.name == right.name {
                return Err(invalid(
                    &format!("module {}", left.name),
                    "two crates carry the same module",
                ));
            }
        }
        for module in &self.modules {
            if let Some(missing) = self.unknown_requirement(module) {
                return Err(invalid(
                    &format!("module {}", module.name),
                    &format!("it requires \"{missing}\", which no crate carries"),
                ));
            }
        }
        crate::order::check_no_cycle(self)?;
        Ok(())
    }

    /// The text of the catalogue, in a fixed order: the same catalogue always gives the
    /// same bytes.
    pub fn to_text(&self) -> String {
        let mut document = DocumentMut::new();
        document.insert(key::FORMAT, value(CATALOG_FORMAT));
        document.insert(key::EDITION, value(self.edition.as_str()));
        let mut crates = ArrayOfTables::new();
        for engine_crate in &self.engine_crates {
            let mut table = Table::new();
            table.insert(key::NAME, value(engine_crate.name.as_str()));
            table.insert(key::PATH, value(engine_crate.path.as_str()));
            if engine_crate.offers_descriptions {
                table.insert(key::DESCRIPTIONS_OPTION, value(true));
            }
            crates.push(table);
        }
        document.insert(key::ENGINE_CRATE, Item::ArrayOfTables(crates));
        let mut modules = ArrayOfTables::new();
        for module in &self.modules {
            let mut table = Table::new();
            table.insert(key::NAME, value(module.name.as_str()));
            table.insert(key::CRATE, value(module.crate_name.as_str()));
            table.insert(key::PATH, value(module.path.as_str()));
            table.insert(key::VERSION, value(module.version.as_str()));
            table.insert(key::DESCRIPTION, value(module.description.as_str()));
            table.insert(key::CHANTIER, value(module.work_package.as_str()));
            table.insert(key::HOSTS, list(host_strs(&module.hosts)));
            table.insert(key::PLATFORMS, list(strs(&module.platforms)));
            table.insert(key::EXTRA_DOMAINS, list(strs(&module.extra_domains)));
            table.insert(key::REQUIRES, list(strs(&module.requires)));
            table.insert(key::PROVIDES, list(strs(&module.provides)));
            table.insert(key::NEEDS, list(strs(&module.needs)));
            let mut states = toml_edit::InlineTable::new();
            for (profile, on) in [
                (key::DEVELOPMENT, module.initial_state.development),
                (key::SHIPPED, module.initial_state.shipped),
            ] {
                states.insert(profile, state_text(on).into());
            }
            table.insert(
                key::INITIAL_STATE,
                Item::Value(toml_edit::Value::InlineTable(states)),
            );
            table.insert(key::ACTIVE_BY_DEFAULT, value(module.active_by_default));
            table.insert(key::DEFAULT_ONLY_IN, value(module.default_only_in.as_str()));
            if module.switch_needs_admin {
                table.insert(key::SWITCH_SCOPE, value(ADMIN_SCOPE));
            }
            table.insert(key::RELOADABLE, value(module.reloadable));
            if module.offers_descriptions {
                table.insert(key::DESCRIPTIONS_OPTION, value(true));
            }
            modules.push(table);
        }
        document.insert(key::MODULE, Item::ArrayOfTables(modules));
        // The comment at the head of a written catalogue, then the catalogue.
        format!(
            "# The catalogue of the engine's modules, written by `t3dd {EXPORT_NAME}`\n# from the manifests of the engine's crates. Do not edit: export it again.\n{document}"
        )
    }
}

/// A list of texts, as a value of the catalogue.
fn list<'t>(texts: impl Iterator<Item = &'t str>) -> Item {
    value(texts.collect::<Array>())
}

/// The texts of `list`, borrowed.
pub(crate) fn strs(list: &[String]) -> impl Iterator<Item = &str> {
    list.iter().map(String::as_str)
}

/// The text forms of `hosts`.
fn host_strs(hosts: &[HostKind]) -> impl Iterator<Item = &'static str> {
    hosts.iter().map(|host| host.as_str())
}

/// Appends `parts` to `text`, `,` between them, then an end of line: the one writing of a line
/// of a hashed text, for the catalogue and for the graph of the packages.
pub(crate) fn push_line<'t>(text: &mut String, parts: impl Iterator<Item = &'t str>) {
    for (at, part) in parts.enumerate() {
        if at > 0 {
            text.push(',');
        }
        text.push_str(part);
    }
    text.push('\n');
}

/// The tables of the array `name` of the document; none when absent.
fn tables<'a>(document: &'a DocumentMut, name: &str) -> Result<Vec<&'a Table>, EngineError> {
    match document.get(name) {
        None => Ok(Vec::new()),
        Some(item) => item
            .as_array_of_tables()
            .map(|array| array.iter().collect())
            .ok_or_else(|| invalid(name, "not an array of tables")),
    }
}

/// What a module's entry says, besides its module table.
pub(crate) struct Identity {
    pub crate_name: String,
    pub path: String,
    pub version: String,
    pub description: String,
    pub work_package: String,
    pub offers_descriptions: bool,
}

/// Whether `name` can name a module: one segment of a name of the engine,
/// `[a-z][a-z0-9_]*` (`t3dd_base::is_name_segment`), as it is written into the Rust of a
/// game's generated list, without `__`, which the generated list keeps to tell the entries of
/// one module apart.
pub(crate) fn is_listed_module_name(name: &str) -> bool {
    t3dd_base::is_name_segment(name) && !name.contains("__")
}

/// Whether `name` can name a package of Cargo: ASCII letters, digits, `-` and `_`, not
/// starting with a digit.
pub(crate) fn is_package_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(|first: char| first.is_ascii_digit())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// The values of a module table, from the catalogue or from a manifest.
trait Fields {
    /// Where the values are, for an error.
    fn place(&self) -> String;
    /// The text at `key`; none when absent.
    fn text(&self, key: &str) -> Result<Option<String>, EngineError>;
    /// The texts at `key`; empty when absent.
    fn texts(&self, key: &str) -> Result<Vec<String>, EngineError>;
    /// The flag at `key`; none when absent.
    fn flag(&self, key: &str) -> Result<Option<bool>, EngineError>;
    /// The text at `field` of the table at `key`; none when either is absent.
    fn entry(&self, key: &str, field: &str) -> Result<Option<String>, EngineError>;
    /// The refusal of these values for `reason`.
    fn refused(&self, reason: &str) -> EngineError;
}

/// The text of a state at the launch.
fn state_text(on: bool) -> &'static str {
    if on { STATE_ON } else { STATE_OFF }
}

/// The state at the launch of the module of `fields`, from its `initial-state`: refused when
/// it lacks, or when a profile says neither `on` nor `off`.
fn read_initial_state(fields: &dyn Fields) -> Result<CatalogInitialState, EngineError> {
    let state = |profile: &str| -> Result<bool, EngineError> {
        match fields.entry(key::INITIAL_STATE, profile)?.as_deref() {
            Some(STATE_ON) => Ok(true),
            Some(STATE_OFF) => Ok(false),
            Some(other) => Err(fields.refused(&format!(
                "`{}.{profile}` is `{other}`, not `{STATE_ON}` or `{STATE_OFF}`",
                key::INITIAL_STATE
            ))),
            None => Err(fields.refused(&format!("no `{}.{profile}`", key::INITIAL_STATE))),
        }
    };
    Ok(CatalogInitialState {
        development: state(key::DEVELOPMENT)?,
        shipped: state(key::SHIPPED)?,
    })
}

/// Reads a module from its table.
fn read_module(fields: &dyn Fields, identity: Identity) -> Result<CatalogModule, EngineError> {
    let name = fields
        .text(key::NAME)?
        .ok_or_else(|| fields.refused("a module without a name"))?;
    if !is_listed_module_name(&name) {
        return Err(fields.refused(&format!(
            "the name \"{name}\" is not lower snake case ([a-z][a-z0-9_]*, without \"__\")"
        )));
    }
    if !is_package_name(&identity.crate_name) {
        return Err(fields.refused(&format!("\"{}\" cannot name a crate", identity.crate_name)));
    }
    let mut hosts = Vec::new();
    for host in fields.texts(key::HOSTS)? {
        let host = HostKind::parse(&host)
            .map_err(|_| fields.refused(&format!("unknown host `{host}`")))?;
        if !hosts.contains(&host) {
            hosts.push(host);
        }
    }
    hosts.sort_by_key(|host| HostKind::ALL.iter().position(|known| known == host));
    let default_only_in = match fields.text(key::DEFAULT_ONLY_IN)? {
        Some(mark) => OnlyIn::parse(&mark).map_err(|_| {
            fields.refused(&format!(
                "`{}` is `{mark}`, not `all`, `test` or `development`",
                key::DEFAULT_ONLY_IN
            ))
        })?,
        None => OnlyIn::All,
    };
    let switch_needs_admin = match fields.text(key::SWITCH_SCOPE)? {
        None => false,
        Some(scope) if scope == ADMIN_SCOPE => true,
        Some(other) => {
            return Err(fields.refused(&format!(
                "`{}` is `{other}`, expected `{ADMIN_SCOPE}`",
                key::SWITCH_SCOPE
            )));
        }
    };
    let sorted = |key: &str| -> Result<Vec<String>, EngineError> {
        let mut texts = fields.texts(key)?;
        texts.sort();
        texts.dedup();
        Ok(texts)
    };
    let mut extra_domains = sorted(key::EXTRA_DOMAINS)?;
    // Its own name is its domain already.
    extra_domains.retain(|domain| *domain != name);
    if let Some(domain) = extra_domains
        .iter()
        .find(|domain| !t3dd_base::is_name_segment(domain))
    {
        return Err(fields.refused(&format!(
            "the domain \"{domain}\" is not lower snake case ([a-z][a-z0-9_]*)"
        )));
    }
    Ok(CatalogModule {
        name,
        crate_name: identity.crate_name,
        path: identity.path,
        version: identity.version,
        description: identity.description,
        work_package: identity.work_package,
        hosts,
        platforms: sorted(key::PLATFORMS)?,
        extra_domains,
        // A required name that is not a module's is refused when the catalogue is settled,
        // and by the reading of a game's manifest for the module of the game.
        requires: sorted(key::REQUIRES)?,
        provides: sorted(key::PROVIDES)?,
        needs: sorted(key::NEEDS)?,
        initial_state: read_initial_state(fields)?,
        active_by_default: fields.flag(key::ACTIVE_BY_DEFAULT)?.unwrap_or(false),
        default_only_in,
        switch_needs_admin,
        reloadable: fields.flag(key::RELOADABLE)?.unwrap_or(false),
        offers_descriptions: identity.offers_descriptions,
    })
}

/// Reads the module a game declares in its own manifest at `manifest`, from its module table
/// `table`, by the reader of the modules of the engine (docs/design/core.md, amendment 49,
/// point 4); gives it with its definition, the path of its `static` in the game's crate. A
/// refusal is one of the manifest of the game, which the author mends there.
pub(crate) fn read_game_module(
    table: &dyn TableLike,
    manifest: &Path,
    identity: Identity,
) -> Result<(CatalogModule, String), EngineError> {
    let fields = TomlFields {
        table,
        manifest: Some(manifest),
    };
    // A key no module table has is a mistake of the author: said, never skipped.
    if let Some((unknown, _)) = table
        .iter()
        .find(|(name, _)| !GAME_MODULE_KEYS.contains(name))
    {
        return Err(fields.refused(&format!("unknown key `{unknown}`")));
    }
    let module = read_module(&fields, identity)?;
    let definition = fields.text(key::DEFINITION)?.ok_or_else(|| {
        fields.refused(&format!(
            "a module of the game without `{}`",
            key::DEFINITION
        ))
    })?;
    if !is_item_path(&definition) {
        return Err(fields.refused(&format!(
            "`{}` is \"{definition}\", not a path of Rust from the root of the game's crate: names separated by `::`, written without `crate::`, none of them a word Rust keeps (`crate`, `self`, `fn`, …)",
            key::DEFINITION
        )));
    }
    Ok((module, definition))
}

/// Fixed (format): the keys the module table of a game's manifest may hold: those of the module
/// table of a crate of the engine, and its definition; without the two that say how a
/// project takes a module of the engine (`active-by-default`, `default-only-in`), since the
/// game's own module is never taken: it is in every output of the game.
const GAME_MODULE_KEYS: [&str; 11] = [
    key::NAME,
    key::EXTRA_DOMAINS,
    key::HOSTS,
    key::PLATFORMS,
    key::REQUIRES,
    key::INITIAL_STATE,
    key::SWITCH_SCOPE,
    key::PROVIDES,
    key::NEEDS,
    key::RELOADABLE,
    key::DEFINITION,
];

/// Fixed (format): what separates the names of a path of Rust.
pub(crate) const PATH_SEPARATOR: &str = "::";

/// Fixed (format): the words Rust keeps, which no name of an item takes: its strict keywords
/// (`crate`, `self`, `super` and `Self` among them, which the generated list could not write
/// after `crate::`), those reserved for later, and `_`
/// (https://doc.rust-lang.org/reference/keywords.html, edition 2024).
const RESERVED_WORDS: &[&str] = &[
    "_", "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
    "extern", "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod",
    "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait",
    "true", "type", "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final",
    "macro", "override", "priv", "typeof", "unsized", "virtual", "yield", "try",
];

/// Whether `path` is a path of Rust relative to the root of a crate: names
/// (`[A-Za-z_][A-Za-z0-9_]*`, never a word Rust keeps) separated by `::`. The generated list
/// writes it into the game's code after `crate::`.
fn is_item_path(path: &str) -> bool {
    path.split(PATH_SEPARATOR).all(|name| {
        !RESERVED_WORDS.contains(&name)
            && name.starts_with(|first: char| first.is_ascii_alphabetic() || first == '_')
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    })
}

/// A module table: an entry of the catalogue, or the module table of a game's manifest.
struct TomlFields<'a> {
    table: &'a dyn TableLike,
    /// The manifest of the game the table is read from; none for the catalogue.
    manifest: Option<&'a Path>,
}

impl TomlFields<'_> {
    /// The text at `key`, which must be there.
    fn required(&self, place: &str, key: &str) -> Result<String, EngineError> {
        self.text(key)?
            .ok_or_else(|| invalid(place, &format!("no `{key}`")))
    }
}

impl Fields for TomlFields<'_> {
    fn place(&self) -> String {
        match self.table.get(key::NAME).and_then(Item::as_str) {
            Some(name) => format!("module {name}"),
            None => String::from("a module"),
        }
    }

    fn text(&self, key: &str) -> Result<Option<String>, EngineError> {
        let found = self
            .table
            .get(key)
            .map(|item| item.as_str().map(str::to_owned));
        converted(self, key, found, "a text")
    }

    fn texts(&self, key: &str) -> Result<Vec<String>, EngineError> {
        let found = self.table.get(key).map(|item| {
            item.as_array()
                .and_then(|array| owned_texts(array.iter().map(toml_edit::Value::as_str)))
        });
        converted(self, key, found, "a list of texts").map(Option::unwrap_or_default)
    }

    fn flag(&self, key: &str) -> Result<Option<bool>, EngineError> {
        let found = self.table.get(key).map(Item::as_bool);
        converted(self, key, found, "a boolean")
    }

    fn entry(&self, key: &str, field: &str) -> Result<Option<String>, EngineError> {
        let Some(item) = self.table.get(key) else {
            return Ok(None);
        };
        let Some(table) = item.as_table_like() else {
            return Err(self.refused(&format!("`{key}` is not a table")));
        };
        let found = table
            .get(field)
            .map(|found| found.as_str().map(str::to_owned));
        converted(self, format_args!("{key}.{field}"), found, "a text")
    }

    fn refused(&self, reason: &str) -> EngineError {
        match self.manifest {
            Some(at) => {
                crate::game_manifest::invalid(at, &format!("{GAME_MODULE_TABLE}: {reason}"))
            }
            None => invalid(&self.place(), reason),
        }
    }
}

/// The module table of a manifest, as Cargo prints it.
struct JsonFields<'a> {
    object: &'a serde_json::Value,
    place: &'a str,
}

impl JsonFields<'_> {
    /// The value of `key`; none when absent or `null`.
    fn given(&self, key: &str) -> Option<&serde_json::Value> {
        given(self.object, key)
    }
}

/// The value of `key` in `object`; none when absent or `null`.
fn given<'v>(object: &'v serde_json::Value, key: &str) -> Option<&'v serde_json::Value> {
    object.get(key).filter(|value| !value.is_null())
}

/// A field `key` of `fields` read as `what`: `found` is none when the field is absent (or
/// `null`, for the JSON reader), and holds none when it is there but of another kind, refused
/// by `fields`. The key and the place are only written out for a refusal.
fn converted<T>(
    fields: &dyn Fields,
    key: impl std::fmt::Display,
    found: Option<Option<T>>,
    what: &str,
) -> Result<Option<T>, EngineError> {
    match found {
        None => Ok(None),
        Some(Some(value)) => Ok(Some(value)),
        Some(None) => Err(fields.refused(&format!("`{key}` is not {what}"))),
    }
}

/// The texts of `items`, when every item is a text.
fn owned_texts<'v>(items: impl Iterator<Item = Option<&'v str>>) -> Option<Vec<String>> {
    items.map(|item| item.map(str::to_owned)).collect()
}

impl Fields for JsonFields<'_> {
    fn place(&self) -> String {
        format!("crate {}", self.place)
    }

    fn text(&self, key: &str) -> Result<Option<String>, EngineError> {
        let found = self
            .given(key)
            .map(|value| value.as_str().map(str::to_owned));
        converted(self, key, found, "a text")
    }

    fn texts(&self, key: &str) -> Result<Vec<String>, EngineError> {
        let found = self.given(key).map(|value| {
            value
                .as_array()
                .and_then(|array| owned_texts(array.iter().map(serde_json::Value::as_str)))
        });
        converted(self, key, found, "a list of texts").map(Option::unwrap_or_default)
    }

    fn flag(&self, key: &str) -> Result<Option<bool>, EngineError> {
        let found = self.given(key).map(serde_json::Value::as_bool);
        converted(self, key, found, "a boolean")
    }

    fn entry(&self, key: &str, field: &str) -> Result<Option<String>, EngineError> {
        match self.given(key) {
            None => Ok(None),
            Some(table @ serde_json::Value::Object(_)) => {
                let found = given(table, field).map(|found| found.as_str().map(str::to_owned));
                converted(self, format_args!("{key}.{field}"), found, "a text")
            }
            Some(_) => Err(self.refused(&format!("`{key}` is not a table"))),
        }
    }

    fn refused(&self, reason: &str) -> EngineError {
        invalid(&self.place(), reason)
    }
}

/// The text at `key` of a package of Cargo's description.
fn json_text(package: &serde_json::Value, key: &str) -> Result<String, EngineError> {
    package
        .get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| {
            invalid(
                "the description of the engine",
                &format!("a package without `{key}`"),
            )
        })
}

/// The text at `key` of an object of Cargo's description; empty when absent.
fn json_text_or_empty(object: &serde_json::Value, key: &str) -> String {
    object
        .get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// What `project.module.export_catalog` did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportReport {
    /// The catalogue written.
    pub catalog: ModuleCatalog,
    /// The file written.
    pub written: std::path::PathBuf,
}

/// `project.module.export_catalog`: draws the catalogue from the manifests of the engine's
/// repository at `engine_root` and writes it to `output`, through `writer`.
pub fn export_catalog(
    engine_root: &Path,
    output: &Path,
    tools: &RustTools,
    writer: &mut dyn ProjectWriter,
) -> Result<ExportReport, EngineError> {
    let description = tools.metadata(
        &engine_root.join(crate::game_manifest::MANIFEST_FILE),
        MetadataRequest {
            no_deps: true,
            ..MetadataRequest::default()
        },
    )?;
    let catalog = ModuleCatalog::from_metadata(&description)?;
    writer.replace_file(output, catalog.to_text().as_bytes())?;
    Ok(ExportReport {
        catalog,
        written: output.to_path_buf(),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A catalogue of a few modules, for the tests of this crate.
    pub(crate) fn sample() -> ModuleCatalog {
        let module = |name: &str, requires: &[&str], only_in: OnlyIn, active: bool| CatalogModule {
            name: name.to_owned(),
            crate_name: format!("t3dd_{name}"),
            path: format!("crates/t3dd_{name}"),
            version: String::from("0.0.0"),
            description: format!("The {name}."),
            work_package: String::from("P1"),
            hosts: vec![HostKind::Game, HostKind::Editor],
            platforms: Vec::new(),
            extra_domains: Vec::new(),
            requires: requires
                .iter()
                .map(|required| (*required).to_owned())
                .collect(),
            provides: Vec::new(),
            needs: Vec::new(),
            initial_state: CatalogInitialState {
                development: true,
                shipped: true,
            },
            active_by_default: active,
            default_only_in: only_in,
            switch_needs_admin: false,
            reloadable: false,
            offers_descriptions: false,
        };
        let mut catalog = ModuleCatalog {
            edition: String::from("2024"),
            engine_crates: ENGINE_CRATES
                .iter()
                .map(|name| EngineCrate {
                    name: (*name).to_owned(),
                    path: format!("crates/{name}"),
                    offers_descriptions: *name == "t3dd_engine",
                })
                .collect(),
            modules: vec![
                module("scene", &[], OnlyIn::All, true),
                module("link", &[], OnlyIn::Test, true),
                module("renderer", &[], OnlyIn::All, true),
                module("sky", &["renderer"], OnlyIn::All, false),
                module("inspector", &["sky"], OnlyIn::Development, false),
            ],
        };
        if let Some(link) = catalog
            .modules
            .iter_mut()
            .find(|module| module.name == "link")
        {
            link.switch_needs_admin = true;
            link.hosts = HostKind::ALL.to_vec();
            link.offers_descriptions = true;
        }
        catalog
            .modules
            .sort_by(|left, right| left.name.cmp(&right.name));
        catalog
    }

    #[test]
    fn catalog_text_roundtrip() -> Result<(), EngineError> {
        let catalog = sample();
        let written = catalog.to_text();
        assert!(written.contains("format = \"t3dd.modules.v2\""));
        assert!(written.contains("switch-scope = \"admin\""));
        assert!(written.contains("edition = \"2024\""));
        assert_eq!(written.matches("descriptions-option = true").count(), 2);
        let read = ModuleCatalog::parse(&written)?;
        assert_eq!(read, catalog);
        assert_eq!(read.to_text(), written);
        assert!(read.offers_descriptions("t3dd_engine") && read.offers_descriptions("t3dd_link"));
        assert!(!read.offers_descriptions("t3dd_base") && !read.offers_descriptions("t3dd_sky"));
        // A catalogue that does not say the edition of the engine cannot make a game.
        let without = written.replace("edition = \"2024\"\n", "");
        assert!(
            ModuleCatalog::parse(&without)
                .err()
                .is_some_and(|error| error.to_string().contains("edition"))
        );
        Ok(())
    }

    /// The state at the launch of the module of the tests that refuse a catalogue.
    const SKY_INITIAL_STATE: &str = "initial-state = { development = \"on\", shipped = \"off\" }\n";

    /// A catalogue written before the state at the launch was asked is refused, and the
    /// refusal gives the command that writes it again.
    #[test]
    fn an_old_catalog_names_its_regeneration() {
        let refused = ModuleCatalog::parse("format = \"t3dd.modules.v1\"").err();
        let Some(error) = refused else {
            panic!("an old catalogue was read");
        };
        assert_eq!(error.code, codes::CATALOG_INVALID);
        assert!(
            error
                .to_string()
                .contains("t3dd project.module.export_catalog"),
            "{error}"
        );
    }

    /// A module whose manifest lacks its state at the launch is refused, the key named; the
    /// state written comes back as it was read.
    #[test]
    fn module_without_initial_state_refused() {
        let mut catalog = sample();
        let Some(first) = catalog.modules.first_mut() else {
            panic!("the sample has modules");
        };
        first.initial_state = CatalogInitialState {
            development: true,
            shipped: false,
        };
        let written = catalog.to_text();
        let read = match ModuleCatalog::parse(&written) {
            Ok(read) => read,
            Err(error) => panic!("{error}"),
        };
        assert_eq!(
            read.modules.first().map(|module| module.initial_state),
            Some(CatalogInitialState {
                development: true,
                shipped: false,
            })
        );
        let lacking = written.replacen(SKY_INITIAL_STATE, "", 1);
        let reason = ModuleCatalog::parse(&lacking)
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(
            reason.contains("no `initial-state.development`"),
            "{reason}"
        );
    }

    #[test]
    fn catalog_refuses_what_it_cannot_hold() {
        let refused = |written: &str| ModuleCatalog::parse(written).map_err(|error| error.code);
        assert_eq!(
            refused("format = \"t3dd.modules.v9\""),
            Err(codes::CATALOG_INVALID)
        );
        assert_eq!(refused("[[module]]"), Err(codes::CATALOG_INVALID));
        let unknown_host = "format = \"t3dd.modules.v2\"\n[[module]]\nname = \"sky\"\ncrate = \"t3dd_sky\"\npath = \"crates/t3dd_sky\"\nversion = \"0.0.0\"\nhosts = [\"client\"]\n";
        assert_eq!(refused(unknown_host), Err(codes::CATALOG_INVALID));
        // With the crates every game names, so that each case below is refused for its own
        // reason.
        let engine: String = ENGINE_CRATES
            .iter()
            .map(|name| format!("[[engine-crate]]\nname = \"{name}\"\npath = \"crates/{name}\"\n"))
            .collect();
        let without_state = |table: &str| {
            format!(
                "format = \"t3dd.modules.v2\"\nedition = \"2024\"\n{engine}[[module]]\ncrate = \"t3dd_sky\"\npath = \"crates/t3dd_sky\"\nversion = \"0.0.0\"\n{table}"
            )
        };
        let module = |table: &str| without_state(&format!("{table}{SKY_INITIAL_STATE}"));
        let reason = |written: &str| {
            ModuleCatalog::parse(written)
                .err()
                .map(|error| error.to_string())
                .unwrap_or_default()
        };
        assert!(ModuleCatalog::parse(&module("name = \"sky\"\n")).is_ok());
        // Every module says its state at the launch, for each profile.
        assert!(
            reason(&without_state("name = \"sky\"\n")).contains("no `initial-state.development`")
        );
        assert!(
            reason(&module("name = \"sky\"\n").replace("shipped = \"off\"", "shipped = \"maybe\""))
                .contains("`initial-state.shipped` is `maybe`")
        );
        assert!(
            reason(&module("name = \"sky\"\nrequires = [\"gpu\"]\n"))
                .contains("\"gpu\", which no crate carries")
        );
        assert!(reason(&module("name = \"Sky-1\"\n")).contains("not lower snake case"));
        assert!(reason(&module("name = \"sky\"\nextra-domains = [\"a.b\"]\n")).contains("\"a.b\""));
        // A module that requires itself is a cycle, named.
        let itself = reason(&module("name = \"sky\"\nrequires = [\"sky\"]\n"));
        assert!(
            itself.contains("sky") && itself.contains("cycle"),
            "{itself}"
        );
    }

    #[test]
    fn own_name_and_twice_named_domains_are_dropped() -> Result<(), EngineError> {
        let mut catalog = sample();
        let sky = catalog
            .modules
            .iter_mut()
            .find(|module| module.name == "sky")
            .ok_or_else(|| invalid("sky", "the sample has a sky"))?;
        sky.extra_domains = vec![String::from("sky"), String::from("weather")];
        let read = ModuleCatalog::parse(&catalog.to_text().replace(
            "extra-domains = [\"sky\", \"weather\"]",
            "extra-domains = [\"weather\", \"sky\", \"weather\"]",
        ))?;
        assert_eq!(
            read.module("sky")
                .map(|module| module.extra_domains.clone()),
            Some(vec![String::from("weather")])
        );
        Ok(())
    }
}
