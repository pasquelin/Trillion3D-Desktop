//! What the manifest of a package declares for this project, read from the description
//! Cargo prints: the table `[package.metadata.t3dd]`, its module table, its marks of
//! features tied to a platform, and the dependencies and features Cargo resolved.
//!
//! A value of the wrong type is kept, as it is written, so that the check can name the
//! crate and the key that write it; it never stops the reading of the other packages.

use std::path::{Path, PathBuf};

use crate::error::Result;
use crate::workspace::{
    self, DependencyKind, METADATA, PROJECT_METADATA_TABLE, Workspace, written,
};
use serde_json::Value;

/// Key of the project table that says what the crate is: [`KIND_SOCLE`], [`KIND_MODULE`]
/// or [`KIND_TOOL`].
const KIND_KEY: &str = "kind";

/// Kind of a crate of the foundation, always present in a program (`core.md` §3.2).
pub const KIND_SOCLE: &str = "socle";

/// Kind of a crate that a project chooses, a module (`core.md` §3.6).
pub const KIND_MODULE: &str = "module";

/// Kind of a crate of the tools, never in a program a host runs (`core.md` §3.2).
pub const KIND_TOOL: &str = "tool";

/// Key of the project table that lists the dependencies the crate's interface shows.
const PUBLIC_DEPS_KEY: &str = "public-deps";

/// Key of the project table that justifies a build script: `<design>#<section>`.
pub const BUILD_SCRIPT_KEY: &str = "build-script";

/// Key of the project table that marks a crate the web target compiles.
const WEB_TARGET_KEY: &str = "web-target";

/// Sub-table of the project table that makes the crate a module.
const MODULE_TABLE: &str = "module";

/// Keys of the module table.
const MODULE_NAME_KEY: &str = "name";
const EXTRA_DOMAINS_KEY: &str = "extra-domains";
const HOSTS_KEY: &str = "hosts";
const REQUIRES_KEY: &str = "requires";
const DEFAULT_ONLY_IN_KEY: &str = "default-only-in";
const NEEDS_KEY: &str = "needs";

/// Sub-table of the project table that ties features to platforms (DEC-117).
pub const PLATFORM_FEATURES_TABLE: &str = "platform-features";

/// Keys of the mark of one feature.
const PLATFORMS_KEY: &str = "platforms";
const DESIGN_KEY: &str = "design";

/// Kind Cargo gives the target of a build script.
const BUILD_SCRIPT_TARGET: &str = "custom-build";

/// A value of the project tables whose type is not the one the key takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Malformed {
    /// The key, from the project table: `module.hosts`.
    pub key: String,
    /// What the manifest writes, as JSON.
    pub written: String,
}

/// The module table of a crate.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Module {
    /// Its stable name, which is also the domain of its commands.
    pub name: Option<String>,
    /// The other domains it owns.
    pub extra_domains: Vec<String>,
    /// The hosts it may exist in.
    pub hosts: Vec<String>,
    /// The modules it needs, by name.
    pub requires: Vec<String>,
    /// The mark it takes when a project takes it, when it declares one.
    pub default_only_in: Option<String>,
    /// The facts without which it is blocked.
    pub needs: Vec<String>,
}

impl Module {
    /// The domains the module owns: its name, then its other domains.
    pub fn domains(&self) -> impl Iterator<Item = &str> {
        self.name
            .iter()
            .chain(&self.extra_domains)
            .map(String::as_str)
    }

    /// Whether the module names `host` among its hosts.
    pub fn is_hosted_on(&self, host: &str) -> bool {
        self.hosts.iter().any(|named| named == host)
    }
}

/// The mark of a feature tied to some platforms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformFeature {
    /// The feature.
    pub feature: String,
    /// The platforms it is tied to.
    pub platforms: Vec<String>,
    /// The section of a design that justifies it, `<design>#<section>`, when given.
    pub design: Option<String>,
}

/// A dependency a package declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    /// The name of the package depended on.
    pub name: String,
    /// The name the package gives it, when it renames it.
    pub rename: Option<String>,
    /// How the package uses it.
    pub kind: DependencyKind,
    /// Whether a feature must turn it on.
    pub optional: bool,
    /// The features of the dependency the declaration turns on.
    pub features: Vec<String>,
    /// Whether the declaration turns on the default features of the dependency.
    pub default_features: bool,
    /// The platform the declaration is for, as the manifest writes it: a `cfg(…)`
    /// expression or a target; `None` for every platform.
    pub target: Option<String>,
}

impl Dependency {
    /// The name the package's features and code call it by.
    pub fn local_name(&self) -> &str {
        self.rename.as_deref().unwrap_or(&self.name)
    }

    /// A declaration of the tests, of `kind` on `name`, that turns on `features`, for every
    /// platform, neither optional nor renamed, with the default features.
    #[cfg(test)]
    pub fn of_test(name: &str, kind: DependencyKind, features: &[&str]) -> Self {
        Self {
            name: name.to_owned(),
            rename: None,
            kind,
            optional: false,
            features: features
                .iter()
                .map(|feature| (*feature).to_owned())
                .collect(),
            default_features: true,
            target: None,
        }
    }
}

/// A package, with what its manifest declares for this project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// Its name.
    pub name: String,
    /// Its manifest.
    pub manifest: PathBuf,
    /// What it is, when it says.
    pub kind: Option<String>,
    /// The dependencies its interface shows.
    pub public_deps: Vec<String>,
    /// The justification of its build script, when given.
    pub build_script: Option<String>,
    /// Whether the web target compiles it.
    pub web_target: bool,
    /// Its module table, when it is a module.
    pub module: Option<Module>,
    /// Its features tied to platforms.
    pub platform_features: Vec<PlatformFeature>,
    /// Its dependencies, as Cargo resolved their names.
    pub dependencies: Vec<Dependency>,
    /// Its features, each with what it turns on, in the order Cargo gives.
    pub features: Vec<(String, Vec<String>)>,
    /// Whether it has a build script.
    pub has_build_script: bool,
    /// The file each of its targets starts from, its build script included.
    pub target_roots: Vec<PathBuf>,
    /// The values of its project tables whose type is not the expected one.
    pub malformed: Vec<Malformed>,
}

/// The folders of the members of a workspace, relative to its root, deepest first: a file
/// belongs to the deepest member whose folder holds it ([`MemberFolders::member_of`]).
pub struct MemberFolders<'a>(Vec<(PathBuf, &'a str)>);

impl<'a> MemberFolders<'a> {
    /// The folders of `members`, relative to `root`; a member outside it holds no file of it.
    pub fn of(root: &Path, members: &'a [Package]) -> Self {
        let mut folders: Vec<(PathBuf, &str)> = members
            .iter()
            .filter_map(|member| {
                let folder = member.manifest.parent()?.strip_prefix(root).ok()?;
                Some((folder.to_path_buf(), member.name.as_str()))
            })
            .collect();
        folders.sort_by_key(|(folder, _)| std::cmp::Reverse(folder.components().count()));
        Self(folders)
    }

    /// The name of the member that holds `file`, relative to the root: the deepest one.
    pub fn member_of(&self, file: &Path) -> Option<&'a str> {
        self.0
            .iter()
            .find(|(folder, _)| file.starts_with(folder))
            .map(|&(_, name)| name)
    }
}

impl Package {
    /// A member of the tests named `name`, whose manifest lies in `folder`, under `root`, with no
    /// feature and no dependency ([`Package::of_test`]).
    #[cfg(test)]
    pub fn member_of_test(root: &Path, folder: &str, name: &str) -> Self {
        Self::of_test(
            name,
            root.join(folder).join(crate::workspace::MANIFEST),
            &[],
            Vec::new(),
        )
    }

    /// A package of the tests named `name`, its manifest at `manifest`, with `features` (each
    /// with what it turns on) and `dependencies`, and nothing else its manifest could declare.
    #[cfg(test)]
    pub fn of_test(
        name: &str,
        manifest: PathBuf,
        features: &[(&str, &[&str])],
        dependencies: Vec<Dependency>,
    ) -> Self {
        Self {
            name: name.to_owned(),
            manifest,
            kind: None,
            public_deps: Vec::new(),
            build_script: None,
            web_target: false,
            module: None,
            platform_features: Vec::new(),
            dependencies,
            features: features
                .iter()
                .map(|(feature, turned_on)| {
                    let turned_on = turned_on.iter().map(|entry| (*entry).to_owned()).collect();
                    ((*feature).to_owned(), turned_on)
                })
                .collect(),
            has_build_script: false,
            target_roots: Vec::new(),
            malformed: Vec::new(),
        }
    }

    /// Whether the package declares the kind `kind`.
    pub fn is_kind(&self, kind: &str) -> bool {
        self.kind.as_deref() == Some(kind)
    }

    /// The features `feature` turns on, when the package has it.
    pub fn feature(&self, feature: &str) -> Option<&[String]> {
        self.features
            .iter()
            .find(|(name, _)| name == feature)
            .map(|(_, enabled)| enabled.as_slice())
    }

    /// The dependency the package calls `local_name`.
    pub fn dependency(&self, local_name: &str) -> Option<&Dependency> {
        self.dependencies
            .iter()
            .find(|dependency| dependency.local_name() == local_name)
    }
}

/// The workspace that contains `directory` and its members, with what their manifests
/// declare: one description asked from Cargo, read once.
pub fn read_workspace(directory: &Path) -> Result<(Workspace, Vec<Package>)> {
    let document = METADATA.parse(&workspace::description(directory)?)?;
    Ok((
        Workspace::from_document(&document)?,
        read_packages(&document)?,
    ))
}

/// Reads every package of the description Cargo printed, in the order of their names:
/// what the checks report then does not depend on the order Cargo lists them in.
pub fn read_packages(document: &Value) -> Result<Vec<Package>> {
    let mut packages = METADATA
        .array(document, "packages")?
        .iter()
        .map(read_package)
        .collect::<Result<Vec<Package>>>()?;
    packages.sort_unstable_by(|left, right| left.name.cmp(&right.name));
    Ok(packages)
}

/// Reads one package of the description.
pub fn read_package(package: &Value) -> Result<Package> {
    let mut malformed = Vec::new();
    let mut fields = Fields {
        malformed: &mut malformed,
    };
    // The project table, when it is one: any other value is kept as written, and the
    // crate declares nothing.
    let project = match package
        .get("metadata")
        .and_then(|metadata| metadata.get(PROJECT_METADATA_TABLE))
    {
        Some(table @ Value::Object(_)) => Some(table),
        Some(other) => {
            fields.refuse("", PROJECT_METADATA_TABLE, other);
            None
        }
        None => None,
    };
    let kind = fields.text(project, "", KIND_KEY);
    let public_deps = fields.texts(project, "", PUBLIC_DEPS_KEY);
    let build_script = fields.text(project, "", BUILD_SCRIPT_KEY);
    let web_target = fields.flag(project, "", WEB_TARGET_KEY);
    let module = fields.module(project);
    let platform_features = fields.platform_features(project);

    let targets = METADATA.array(package, "targets")?;
    let target_roots = targets
        .iter()
        .map(|target| METADATA.string(target, "src_path").map(PathBuf::from))
        .collect::<Result<Vec<PathBuf>>>()?;
    let has_build_script = targets.iter().any(|target| {
        target
            .get("kind")
            .and_then(Value::as_array)
            .is_some_and(|kinds| {
                kinds
                    .iter()
                    .any(|kind| kind.as_str() == Some(BUILD_SCRIPT_TARGET))
            })
    });
    let features = match package.get("features") {
        Some(Value::Object(features)) => features
            .iter()
            .map(|(name, enabled)| {
                let enabled: Vec<String> = enabled
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
                (name.clone(), enabled)
            })
            .collect(),
        _ => Vec::new(),
    };
    Ok(Package {
        name: METADATA.string(package, "name")?.to_owned(),
        manifest: PathBuf::from(METADATA.string(package, "manifest_path")?),
        kind,
        public_deps,
        build_script,
        web_target,
        module,
        platform_features,
        dependencies: METADATA
            .array(package, "dependencies")?
            .iter()
            .map(read_dependency)
            .collect::<Result<_>>()?,
        features,
        has_build_script,
        target_roots,
        malformed,
    })
}

fn read_dependency(dependency: &Value) -> Result<Dependency> {
    let kind = DependencyKind::from_metadata(dependency)?;
    Ok(Dependency {
        name: METADATA.string(dependency, "name")?.to_owned(),
        rename: dependency
            .get("rename")
            .and_then(Value::as_str)
            .map(str::to_owned),
        kind,
        optional: matches!(dependency.get("optional"), Some(Value::Bool(true))),
        features: dependency
            .get("features")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        // Cargo writes it for every dependency; absent, it takes the default of Cargo.
        default_features: !matches!(
            dependency.get("uses_default_features"),
            Some(Value::Bool(false))
        ),
        target: dependency
            .get("target")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

/// Reads the values of the project tables, and keeps those of the wrong type.
struct Fields<'a> {
    malformed: &'a mut Vec<Malformed>,
}

impl Fields<'_> {
    fn refuse(&mut self, prefix: &str, key: &str, value: &Value) {
        self.malformed.push(Malformed {
            key: format!("{prefix}{key}"),
            written: written(value),
        });
    }

    /// The text at `key` of `table`; `None` when absent or of another type.
    fn text(&mut self, table: Option<&Value>, prefix: &str, key: &str) -> Option<String> {
        let value = table?.get(key)?;
        match value.as_str() {
            Some(text) => Some(text.to_owned()),
            None => {
                self.refuse(prefix, key, value);
                None
            }
        }
    }

    /// The texts at `key` of `table`; empty when absent or of another type.
    fn texts(&mut self, table: Option<&Value>, prefix: &str, key: &str) -> Vec<String> {
        let Some(value) = table.and_then(|table| table.get(key)) else {
            return Vec::new();
        };
        let texts = value.as_array().and_then(|elements| {
            elements
                .iter()
                .map(|element| element.as_str().map(str::to_owned))
                .collect::<Option<Vec<String>>>()
        });
        texts.unwrap_or_else(|| {
            self.refuse(prefix, key, value);
            Vec::new()
        })
    }

    /// The flag at `key` of `table`; false when absent or of another type.
    fn flag(&mut self, table: Option<&Value>, prefix: &str, key: &str) -> bool {
        match table.and_then(|table| table.get(key)) {
            None => false,
            Some(Value::Bool(flag)) => *flag,
            Some(other) => {
                self.refuse(prefix, key, other);
                false
            }
        }
    }

    /// The module table, when the crate has one.
    fn module(&mut self, project: Option<&Value>) -> Option<Module> {
        let table = project?.get(MODULE_TABLE)?;
        if !matches!(table, Value::Object(_)) {
            self.refuse("", MODULE_TABLE, table);
            return None;
        }
        let table = Some(table);
        let prefix = format!("{MODULE_TABLE}.");
        Some(Module {
            name: self.text(table, &prefix, MODULE_NAME_KEY),
            extra_domains: self.texts(table, &prefix, EXTRA_DOMAINS_KEY),
            hosts: self.texts(table, &prefix, HOSTS_KEY),
            requires: self.texts(table, &prefix, REQUIRES_KEY),
            default_only_in: self.text(table, &prefix, DEFAULT_ONLY_IN_KEY),
            needs: self.texts(table, &prefix, NEEDS_KEY),
        })
    }

    /// The marks of the features tied to platforms.
    fn platform_features(&mut self, project: Option<&Value>) -> Vec<PlatformFeature> {
        let Some(table) = project.and_then(|project| project.get(PLATFORM_FEATURES_TABLE)) else {
            return Vec::new();
        };
        let Value::Object(marks) = table else {
            self.refuse("", PLATFORM_FEATURES_TABLE, table);
            return Vec::new();
        };
        let mut read = Vec::with_capacity(marks.len());
        let table_prefix = format!("{PLATFORM_FEATURES_TABLE}.");
        for (feature, mark) in marks {
            if !matches!(mark, Value::Object(_)) {
                self.refuse(&table_prefix, feature, mark);
                continue;
            }
            let prefix = format!("{table_prefix}{feature}.");
            read.push(PlatformFeature {
                feature: feature.clone(),
                platforms: self.texts(Some(mark), &prefix, PLATFORMS_KEY),
                design: self.text(Some(mark), &prefix, DESIGN_KEY),
            });
        }
        read
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACKAGE: &str = r#"{
        "name": "t3dd_sky",
        "id": "path+file:///w/crates/t3dd_sky#0.0.0",
        "manifest_path": "/w/crates/t3dd_sky/Cargo.toml",
        "dependencies": [
            {"name": "t3dd_math", "rename": null, "kind": null, "path": "/w/crates/t3dd_math",
             "optional": false},
            {"name": "glam", "rename": "maths", "kind": "dev", "optional": true},
            {"name": "cc", "kind": "build", "optional": false}
        ],
        "targets": [
            {"name": "t3dd_sky", "kind": ["lib"], "src_path": "/w/crates/t3dd_sky/src/lib.rs"},
            {"name": "build-script-build", "kind": ["custom-build"],
             "src_path": "/w/crates/t3dd_sky/build.rs"}
        ],
        "features": {"default": [], "metal": ["maths/simd", "dep:maths"]},
        "metadata": {"t3dd": {
            "kind": "module",
            "public-deps": ["t3dd_math"],
            "build-script": "docs/design/sky.md#3.2",
            "web-target": true,
            "module": {
                "name": "sky", "extra-domains": ["weather"], "hosts": ["game", "editor"],
                "requires": ["renderer"], "default-only-in": "all", "needs": ["gpu.compute"]
            },
            "platform-features": {
                "metal": {"platforms": ["macos"], "design": "docs/design/sky.md#4"}
            }
        }}
    }"#;

    #[test]
    fn reads_every_key_of_the_project_tables() -> Result<()> {
        let package = read_package(&METADATA.parse(PACKAGE)?)?;
        assert_eq!(package.name, "t3dd_sky");
        assert!(package.is_kind(KIND_MODULE));
        assert_eq!(package.public_deps, ["t3dd_math"]);
        assert_eq!(
            package.build_script.as_deref(),
            Some("docs/design/sky.md#3.2")
        );
        assert!(package.web_target && package.has_build_script);
        let module = package.module.clone().unwrap_or_default();
        assert_eq!(module.domains().collect::<Vec<_>>(), ["sky", "weather"]);
        assert!(module.is_hosted_on("editor") && !module.is_hosted_on("server"));
        assert_eq!(module.requires, ["renderer"]);
        assert_eq!(module.default_only_in.as_deref(), Some("all"));
        assert_eq!(module.needs, ["gpu.compute"]);
        assert_eq!(
            package.platform_features,
            [PlatformFeature {
                feature: "metal".to_owned(),
                platforms: vec!["macos".to_owned()],
                design: Some("docs/design/sky.md#4".to_owned()),
            }]
        );
        let metal = ["maths/simd".to_owned(), "dep:maths".to_owned()];
        assert_eq!(package.feature("metal"), Some(&metal[..]));
        let maths = package.dependency("maths");
        assert_eq!(
            maths.map(|dependency| (dependency.name.as_str(), dependency.optional)),
            Some(("glam", true))
        );
        let kinds: Vec<DependencyKind> = package
            .dependencies
            .iter()
            .map(|dependency| dependency.kind)
            .collect();
        assert_eq!(
            kinds,
            [
                DependencyKind::Normal,
                DependencyKind::Development,
                DependencyKind::Build
            ]
        );
        assert!(package.malformed.is_empty());
        Ok(())
    }

    #[test]
    fn keeps_each_value_of_the_wrong_type_with_its_key() -> Result<()> {
        let odd = PACKAGE
            .replace(r#""kind": "module""#, r#""kind": 3"#)
            .replace(r#""hosts": ["game", "editor"]"#, r#""hosts": "game""#)
            .replace(r#""web-target": true"#, r#""web-target": "yes""#)
            .replace(r#""platforms": ["macos"]"#, r#""platforms": [1]"#);
        let package = read_package(&METADATA.parse(&odd)?)?;
        let keys: Vec<&str> = package
            .malformed
            .iter()
            .map(|malformed| malformed.key.as_str())
            .collect();
        assert_eq!(
            keys,
            [
                "kind",
                "web-target",
                "module.hosts",
                "platform-features.metal.platforms"
            ]
        );
        assert_eq!(package.malformed[0].written, "3");
        assert!(package.kind.is_none() && !package.web_target);
        Ok(())
    }

    #[test]
    fn a_package_without_project_tables_declares_nothing() -> Result<()> {
        let bare = r#"{"name": "serde", "id": "registry+x#serde@1.0.0",
                       "manifest_path": "/r/serde/Cargo.toml", "dependencies": [],
                       "targets": [], "features": {}, "metadata": null}"#;
        let package = read_package(&METADATA.parse(bare)?)?;
        assert!(package.kind.is_none() && package.module.is_none());
        assert!(package.platform_features.is_empty() && package.malformed.is_empty());
        Ok(())
    }

    /// `[package.metadata] t3dd = "module"`: a project table that is no table is kept as
    /// written, and the crate declares nothing.
    #[test]
    fn a_project_table_that_is_no_table_is_kept_as_written() -> Result<()> {
        let odd = r#"{"name": "t3dd_sky", "id": "path+file:///w/sky#0.0.0",
                      "manifest_path": "/w/sky/Cargo.toml", "dependencies": [],
                      "targets": [], "features": {}, "metadata": {"t3dd": "module"}}"#;
        let package = read_package(&METADATA.parse(odd)?)?;
        assert_eq!(
            package.malformed,
            [Malformed {
                key: PROJECT_METADATA_TABLE.to_owned(),
                written: "\"module\"".to_owned(),
            }]
        );
        assert!(package.kind.is_none() && package.module.is_none());
        Ok(())
    }
}
