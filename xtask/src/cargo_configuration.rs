//! The configuration of Cargo: the files it merges for a command started at a root, and the
//! value it takes for a key, read the way Cargo reads them (the chapter « Configuration » of
//! the Cargo Book): the values of `--config` first, the last given winning, then the variables
//! `CARGO_<KEY>`, then the files, the nearest first, each before the files it includes.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use conformity_check::toml_document::{Document, Value};

use crate::error::{Error, Result};
use crate::words::action;

/// Directory, in the workspace root and in each directory above it, where Cargo looks
/// for configuration. In the home directory, it is also the default home of Cargo.
pub const CARGO_CONFIGURATION_DIRECTORY: &str = ".cargo";

/// The names Cargo accepts for a configuration file, the one it takes first: when a directory
/// holds both, Cargo reads the file without the extension, and only that one.
const CARGO_CONFIGURATION_FILES: &[&str] = &["config", "config.toml"];

/// Variable that names the home of Cargo, where its user-wide configuration lives.
pub const CARGO_HOME_VARIABLE: &str = "CARGO_HOME";

/// What starts the variable of Cargo that gives the value of a key of its configuration.
const KEY_VARIABLE_PREFIX: &str = "CARGO";

/// The key of a configuration file that names the files it includes.
const INCLUDE_KEY: &str = "include";

/// The key of an included file written as a table, which names it.
const INCLUDED_PATH_KEY: &str = "path";

/// Where a configuration file of Cargo lies, for a build started at a root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CargoConfigurationPlace {
    /// In the configuration directory of the root (`0`), or of the directory that many
    /// levels above it.
    Above(usize),
    /// In the home of Cargo.
    CargoHome,
}

/// A configuration file Cargo merges for a build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CargoConfigurationFile {
    /// The file.
    pub path: PathBuf,
    /// Its name in its directory: `config` or `config.toml`; for a file one of them includes,
    /// its path as the including file writes it.
    pub name: String,
    /// Where it lies, or where the file that includes it does.
    pub place: CargoConfigurationPlace,
}

/// The home of Cargo: the directory its variable names, or the configuration directory
/// of the home directory.
pub fn cargo_home() -> Option<PathBuf> {
    env::var_os(CARGO_HOME_VARIABLE)
        .map(PathBuf::from)
        .or_else(|| env::home_dir().as_deref().map(default_cargo_home))
}

/// Where Cargo makes its home when its variable is not set: the configuration directory
/// of the home directory `home`.
pub fn default_cargo_home(home: &Path) -> PathBuf {
    home.join(CARGO_CONFIGURATION_DIRECTORY)
}

/// The configuration files Cargo merges for a build started at `root`, as Cargo finds
/// them, the one that wins first: those of `root` and of every directory above it, nearest
/// first, then the one of `cargo_home`, the home of Cargo, each followed by the files it
/// includes. A home that is itself one of those directories, by any name of it, is listed once,
/// in its place, as the home. A relative home is relative to `root`, where the build runs.
pub fn cargo_configuration_files(
    root: &Path,
    cargo_home: Option<&Path>,
) -> Vec<CargoConfigurationFile> {
    let resolved = |path: PathBuf| fs::canonicalize(&path).unwrap_or(path);
    let cargo_home = cargo_home.map(|home| root.join(home));
    let resolved_home = cargo_home.clone().map(resolved);
    let mut found = Vec::new();
    let mut list = |directory: &Path, place| {
        if let Some(name) = CARGO_CONFIGURATION_FILES
            .iter()
            .find(|name| directory.join(name).is_file())
        {
            let file = CargoConfigurationFile {
                path: directory.join(name),
                name: (*name).to_owned(),
                place,
            };
            push_with_included(file, &mut found);
        }
    };
    let mut home_is_above = false;
    for (depth, directory) in root.ancestors().enumerate() {
        let directory = directory.join(CARGO_CONFIGURATION_DIRECTORY);
        if resolved_home
            .as_ref()
            .is_some_and(|home| resolved(directory.clone()) == *home)
        {
            home_is_above = true;
            list(&directory, CargoConfigurationPlace::CargoHome);
        } else {
            list(&directory, CargoConfigurationPlace::Above(depth));
        }
    }
    if let Some(home) = cargo_home.filter(|_| !home_is_above) {
        list(&home, CargoConfigurationPlace::CargoHome);
    }
    found
}

/// Adds `file` to `found`, then the files it includes, the one that wins first: the last one it
/// names. A file that does not read includes nothing here: Cargo refuses it itself. A file
/// already found is not added again, so that files that include one another end.
fn push_with_included(file: CargoConfigurationFile, found: &mut Vec<CargoConfigurationFile>) {
    if found.iter().any(|known| known.path == file.path) {
        return;
    }
    let folder = file.path.parent().unwrap_or(Path::new("")).to_path_buf();
    let place = file.place;
    let included = read_document(&file.path)
        .map(|document| included_by(&document))
        .unwrap_or_default();
    let parent = Path::new(&file.name).parent().map(Path::to_path_buf);
    found.push(file);
    for written in included.into_iter().rev() {
        let path = folder.join(&written);
        if path.is_file() {
            let name = parent.as_deref().unwrap_or(Path::new("")).join(&written);
            push_with_included(
                CargoConfigurationFile {
                    path,
                    name: name.display().to_string(),
                    place,
                },
                found,
            );
        }
    }
}

/// The files the configuration `document` includes, as it writes them, in its order: each a
/// path, or a table that gives it.
fn included_by(document: &Document) -> Vec<String> {
    let items = match document.value(&[INCLUDE_KEY]) {
        Some(Value::List(items)) => items.as_slice(),
        _ => return Vec::new(),
    };
    items
        .iter()
        .filter_map(|item| match item {
            Value::Table(entries) => entries
                .iter()
                .find(|entry| entry.path == [INCLUDED_PATH_KEY])
                .and_then(|entry| entry.value.as_text()),
            other => other.as_text(),
        })
        .map(str::to_owned)
        .collect()
}

/// The configuration file `path`, read as TOML, as Cargo reads it.
pub fn read_document(path: &Path) -> Result<Document> {
    let text = fs::read_to_string(path).map_err(Error::io(action::READ, path))?;
    Document::read(&text).map_err(|error| Error::Failed {
        message: format!(
            "cannot read the configuration of Cargo `{}`: {error}",
            path.display()
        ),
    })
}

/// A configuration document, with the folder its relative paths start from.
#[derive(Debug)]
struct Source {
    document: Document,
    base: PathBuf,
}

/// The configuration Cargo takes for a command started at a root.
#[derive(Debug)]
pub struct CargoConfiguration {
    /// The root, where the paths of the variables start from.
    root: PathBuf,
    /// The values of `--config`, the one that wins first.
    given: Vec<Source>,
    /// The files, the one that wins first.
    files: Vec<Source>,
}

/// The value of a key, with the folder a relative path starts from.
#[derive(Debug, PartialEq, Eq)]
pub struct Configured {
    /// The value, as text.
    pub text: String,
    base: PathBuf,
}

impl Configured {
    /// The program the value names, as Cargo runs it: a name alone is looked for on the path, a
    /// relative path starts from where the value is written.
    fn program(self) -> OsString {
        if self.text.contains(['/', '\\']) {
            self.base.join(self.text).into_os_string()
        } else {
            self.text.into()
        }
    }
}

impl CargoConfiguration {
    /// The configuration of a command started at `root`, the home of Cargo being `cargo_home`,
    /// given the values `given` of `--config`, in their order. A value that is neither a file
    /// nor TOML is left for Cargo to refuse; a file that does not read is an error, as for Cargo.
    pub fn read(root: &Path, cargo_home: Option<&Path>, given: &[&str]) -> Result<Self> {
        // The relative paths of a file start from the folder above its own.
        let of_file = |path: &Path| -> Result<Source> {
            Ok(Source {
                document: read_document(path)?,
                base: path
                    .parent()
                    .and_then(Path::parent)
                    .unwrap_or(root)
                    .to_path_buf(),
            })
        };
        let mut sources = Vec::new();
        for value in given.iter().rev() {
            let path = root.join(value);
            if path.is_file() {
                let mut files = Vec::new();
                push_with_included(
                    CargoConfigurationFile {
                        path,
                        name: (*value).to_owned(),
                        place: CargoConfigurationPlace::Above(0),
                    },
                    &mut files,
                );
                for file in files {
                    sources.push(of_file(&file.path)?);
                }
            } else if let Ok(document) = Document::read(value) {
                sources.push(Source {
                    document,
                    base: root.to_path_buf(),
                });
            }
        }
        Ok(Self {
            root: root.to_path_buf(),
            given: sources,
            files: cargo_configuration_files(root, cargo_home)
                .iter()
                .map(|file| of_file(&file.path))
                .collect::<Result<_>>()?,
        })
    }

    /// The value `--config` gives the key `key`.
    pub fn given(&self, key: &[&str]) -> Option<Configured> {
        Self::first(&self.given, key)
    }

    /// The value Cargo takes for the key `key`: that of `--config`, else that of its variable
    /// (`CARGO_` and the key, in capitals), which `variable` gives, else that of the files.
    pub fn value(
        &self,
        key: &[&str],
        variable: &dyn Fn(&str) -> Option<String>,
    ) -> Option<Configured> {
        self.given(key)
            .or_else(|| {
                let name = [KEY_VARIABLE_PREFIX]
                    .iter()
                    .chain(key)
                    .map(|part| part.to_ascii_uppercase().replace('-', "_"))
                    .collect::<Vec<_>>()
                    .join("_");
                self.of_variable(&name, variable)
            })
            .or_else(|| Self::first(&self.files, key))
    }

    /// The program Cargo takes for a tool: the one the variable `name` of the tool gives, read
    /// before any configuration, else the one of the key `key` ([`Self::value`]).
    pub fn program(
        &self,
        name: &str,
        key: &[&str],
        variable: &dyn Fn(&str) -> Option<String>,
    ) -> Option<OsString> {
        self.of_variable(name, variable)
            .or_else(|| self.value(key, variable))
            .map(Configured::program)
    }

    /// The value of the variable `name`, its paths starting from the root.
    fn of_variable(
        &self,
        name: &str,
        variable: &dyn Fn(&str) -> Option<String>,
    ) -> Option<Configured> {
        variable(name).map(|text| Configured {
            text,
            base: self.root.clone(),
        })
    }

    /// The value the first of `sources` that has one gives the key `key`.
    fn first(sources: &[Source], key: &[&str]) -> Option<Configured> {
        sources.iter().find_map(|source| {
            let text = match source.document.value(key)? {
                Value::Text(text) => text.clone(),
                Value::Boolean(value) => value.to_string(),
                _ => return None,
            };
            Some(Configured {
                text,
                base: source.base.clone(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TemporaryDirectory;

    /// The files found for the root `root` of `directory`, from that directory.
    fn listed(directory: &TemporaryDirectory, root: &str, home: Option<&Path>) -> Vec<String> {
        cargo_configuration_files(&directory.path().join(root), home)
            .into_iter()
            .filter_map(|file| {
                file.path
                    .strip_prefix(directory.path())
                    .ok()
                    .map(crate::math_api::joined)
            })
            .collect()
    }

    /// A directory that holds both names gives the file without the extension alone, the one
    /// Cargo reads.
    #[test]
    fn one_file_of_a_directory_is_read() {
        let directory = TemporaryDirectory::create("configuration-both");
        directory.write("w/.cargo/config.toml", "");
        directory.write("w/.cargo/config", "");
        directory.write(".cargo/config.toml", "");
        assert_eq!(
            listed(&directory, "w", None),
            ["w/.cargo/config", ".cargo/config.toml"]
        );
    }

    /// A home of Cargo above the root is listed once, whatever path names it: relative to the
    /// root, or through a link.
    #[test]
    fn the_home_is_listed_once_by_any_name() -> Result<()> {
        let directory = TemporaryDirectory::create("configuration-home");
        directory.write("w/x", "");
        directory.write(".cargo/config.toml", "");
        let relative = Path::new("..").join(CARGO_CONFIGURATION_DIRECTORY);
        assert_eq!(
            listed(&directory, "w", Some(&relative)),
            [".cargo/config.toml"]
        );
        #[cfg(unix)]
        {
            let link = directory.path().join("link");
            std::os::unix::fs::symlink(directory.path().join(".cargo"), &link)
                .map_err(Error::io(action::LINK, &link))?;
            assert_eq!(listed(&directory, "w", Some(&link)), [".cargo/config.toml"]);
        }
        Ok(())
    }

    /// An included file comes after the one that includes it, the last included first; files that
    /// include one another end.
    #[test]
    fn the_included_files_are_listed() {
        let directory = TemporaryDirectory::create("configuration-include");
        directory.write(
            ".cargo/config.toml",
            "include = [\"a.toml\", { path = \"more/b.toml\", optional = true }, \
             { path = \"absent.toml\", optional = true }]\n",
        );
        directory.write(".cargo/a.toml", "");
        directory.write(".cargo/more/b.toml", "include = [\"c.toml\"]\n");
        directory.write(".cargo/more/c.toml", "include = [\"c.toml\"]\n");
        assert_eq!(
            listed(&directory, "", None),
            [
                ".cargo/config.toml",
                ".cargo/more/b.toml",
                ".cargo/more/c.toml",
                ".cargo/a.toml"
            ]
        );
    }

    /// Each place wins over the next one: `--config`, the last given first, the variable, the
    /// files, the nearest first, an including file before what it includes.
    #[test]
    fn a_key_takes_the_value_cargo_takes() -> Result<()> {
        let directory = TemporaryDirectory::create("configuration-value");
        directory.write(
            "w/.cargo/config.toml",
            "include = [\"i.toml\"]\n[build]\nrustc = \"near\"\n",
        );
        directory.write(
            "w/.cargo/i.toml",
            "build = { rustc = \"included\", jobs = 2 }\nterm.quiet = true\n",
        );
        directory.write(
            ".cargo/config.toml",
            "build.rustc-wrapper = \"tools/far\"\n",
        );
        directory.write("w/given/c.toml", "build.rustc = \"bin/given\"\n");
        let root = directory.path().join("w");
        let none = |_: &str| None;
        let text = |configuration: &CargoConfiguration, key: &[&str]| {
            configuration.value(key, &none).map(|value| value.text)
        };
        let files = CargoConfiguration::read(&root, None, &[])?;
        assert_eq!(text(&files, &["build", "rustc"]).as_deref(), Some("near"));
        assert_eq!(text(&files, &["term", "quiet"]).as_deref(), Some("true"));
        assert_eq!(text(&files, &["build", "target"]), None);
        // A relative path starts above the folder of its file.
        assert_eq!(
            files.program("RUSTC_WRAPPER", &["build", "rustc-wrapper"], &none),
            Some(directory.path().join("tools/far").into_os_string())
        );
        let set = |name: &str| (name == "CARGO_BUILD_RUSTC").then(|| "variable".to_owned());
        assert_eq!(
            files.value(&["build", "rustc"], &set).map(|v| v.text),
            Some("variable".to_owned())
        );
        let given = CargoConfiguration::read(
            &root,
            None,
            &[
                "given/c.toml",
                "build.jobs=1",
                "build.rustc-wrapper='w'",
                "build.rustc-wrapper='last'",
            ],
        )?;
        assert_eq!(
            text(&given, &["build", "rustc-wrapper"]).as_deref(),
            Some("last")
        );
        assert_eq!(
            given.program("RUSTC", &["build", "rustc"], &set),
            Some(root.join("bin/given").into_os_string())
        );
        // The variable of the tool itself wins over all.
        let tool = |name: &str| (name == "RUSTC").then(|| "tool".to_owned());
        assert_eq!(
            given.program("RUSTC", &["build", "rustc"], &tool),
            Some(OsString::from("tool"))
        );
        Ok(())
    }
}
