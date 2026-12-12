//! The files of settings read at the start (docs/design/reglages.md §3.11 and §3.20):
//! `settings/project.toml`,
//! `settings/platforms/*.toml` and `settings/profiles/*.toml` of the folder of the project, the
//! file of the player, the files of `--settings-file`, the file for all the projects of the
//! person on a host of development (shown « Global », `setting.all_projects_file`, read after the
//! files of the session, ranked by its layer at the freeze, docs/design/reglages.md amendments
//! 26 and 49) and the file of `setting.facts_override`. Every file goes through the storage of the host, by a logical path,
//! with the limits of the files; nothing of the facade touches the file system itself. What cannot
//! be read is said after the freeze, which knows `setting.strict_files`.

use std::path::{Component, Path, PathBuf};

use t3dd_collections::ContentHash;
use t3dd_command::{NativeFiles, StorageBackend, StorageCalls, StoragePath, StorageRoot};
use t3dd_settings::file::{
    FileLimits, SettingsFileArgument, SettingsFileError, SettingsFileFormat, UserFilePlace,
    origin_of, parse_player_file, parse_settings_file, read_settings_text, set_aside_unreadable,
    stamp_of_today,
};
use t3dd_settings::{
    DeclIndex, FileError, FileLayer, FileOrigin, FilePosition, Lookup, ParsedSettingsFile,
    RegistrySettings, SettingKey, codes,
};

use super::arguments::PROJECT_SETTING;
use super::error::{self, EngineError};

/// The file of the project.
const PROJECT_FILE: &str = "settings/project.toml";
/// The folder of the files of the platforms.
const PLATFORMS: &str = "settings/platforms";
/// The folder of the files of the profiles of the project.
const PROFILES: &str = "settings/profiles";
/// The extension of a file of the author.
const AUTHOR_EXTENSION: &str = ".toml";

/// The storage of a host: the one choice of the backend of its files, made here. The same
/// choice serves the files read before the freeze and the registry of commands after it, each
/// with the roots known at its time.
pub fn host_storage(roots: Vec<(StorageRoot, PathBuf)>) -> Box<dyn StorageBackend> {
    Box::new(NativeFiles::new(roots))
}

/// `path` made absolute on the working folder `working` and normalized by its text alone: `.`
/// left out, `..` taken back, nothing read on the disk (a link is not followed).
pub fn absolute_in(working: &Path, path: &Path) -> PathBuf {
    let mut absolute = PathBuf::new();
    for part in working.join(path).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                // At the root, `..` stays at the root, as the systems read it.
                let _up = absolute.pop();
            }
            other => absolute.push(other),
        }
    }
    absolute
}

/// A path the launch gives for a file of the session (`--settings-file`,
/// `setting.facts_override`), as a logical path: a logical path as it is written
/// (`project:settings/a.toml`), else a path of the working folder of the process, the root
/// `local`: relative (`./a.toml` or `a.toml`), or absolute inside it, the two compared once made
/// absolute and normalized by their text. A path out of the working folder has no place in the
/// storage, and is refused.
pub fn session_path(given: &str, working: &Path) -> Option<StoragePath> {
    if let Some(logical) = StoragePath::parse(given) {
        return Some(logical);
    }
    let path = absolute_in(working, Path::new(given));
    let relative = path
        .strip_prefix(absolute_in(working, Path::new("")))
        .ok()?;
    let parts: Vec<&str> = relative
        .components()
        .map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect::<Option<_>>()?;
    StoragePath::new(StorageRoot::Local, &parts.join("/"))
}

/// Why a file of the session is refused: the working folder its path is compared to.
pub fn out_of_the_session(working: &Path) -> String {
    format!(
        "a file of the session is a logical path, or a path inside the working folder `{}`",
        working.display()
    )
}

/// Sets the file of the player at `place` aside, through `storage`, under its name followed by
/// `suffix` (`setting.unreadable_user_file_suffix`) and the date of today: never read again,
/// never removed. Says the new name, or why the file stays, on the standard error and in the
/// journal.
pub fn set_aside_player_file(storage: &dyn StorageBackend, place: &UserFilePlace, suffix: &str) {
    let mut calls = StorageCalls::immediate(storage);
    let file = place.file();
    match set_aside_unreadable(&mut calls, file, suffix, &stamp_of_today()) {
        Ok(aside) => {
            eprintln!("warning: {file}: set aside as {aside}, never read again");
            t3dd_journal::journal!(
                warn,
                "engine",
                "the file of the player cannot be read: set aside as {}, never read again",
                aside.to_text()
            );
        }
        Err(refused) => {
            eprintln!("warning: {file}: cannot be set aside: {refused}");
            t3dd_journal::journal!(
                warn,
                "engine",
                "the file of the player cannot be read, nor set aside: {}: {}",
                file.to_text(),
                refused.to_string()
            );
        }
    }
}

/// What the start read: the files parsed, and those it could not read, with why.
#[derive(Default)]
pub struct FilesRead {
    /// The files parsed, in the order read.
    pub parsed: Vec<ParsedSettingsFile>,
    /// The files not read: the source each feeds when it is known (none for a folder that
    /// cannot be listed, a name that is no file of a source), their path and why.
    pub unreadable: Vec<(Option<FileLayer>, String, String)>,
    /// Whether the file of the player is no file of settings (too big, not UTF-8): it is set
    /// aside once the registry is frozen, which knows the suffix of its new name.
    pub player_unreadable: bool,
}

/// What a reading of the files takes: the storage, the index of the names, the settings of the
/// registry, the limits of a file.
pub struct Reader<'a> {
    /// The storage of the host.
    pub storage: &'a dyn StorageBackend,
    /// The working folder of the process: the root `local`.
    pub working: &'a Path,
    /// The names of the settings.
    pub index: &'a DeclIndex,
    /// The settings of the registry itself.
    pub own: &'a RegistrySettings,
    /// The limits of a file.
    pub limits: FileLimits,
}

impl Reader<'_> {
    /// Reads the file of `layer` at `path`, author's or player's: nothing when it does not
    /// exist.
    fn read(
        &self,
        layer: FileLayer,
        path: &StoragePath,
        format: SettingsFileFormat,
        out: &mut FilesRead,
    ) {
        let mut calls = StorageCalls::immediate(self.storage);
        match read_settings_text(&mut calls, path, &self.limits) {
            Ok(None) => {}
            Ok(Some(text)) => {
                let origin = origin_of(layer, path, &text);
                let parsed = match format {
                    SettingsFileFormat::Toml => {
                        parse_settings_file(&text.text, origin, self.index, self.own)
                    }
                    SettingsFileFormat::Json => {
                        parse_player_file(&text.text, origin, self.index, self.own, &self.limits).0
                    }
                };
                out.parsed.push(parsed);
            }
            // The file for all the projects, not read at all, is handed to the registry all the
            // same: its row says it cannot be read, and why (docs/design/reglages.md,
            // amendment 49).
            Err(refused) if layer == FileLayer::AllProjects => {
                let origin = FileOrigin {
                    layer,
                    path: path.to_text().into_boxed_str(),
                    content: ContentHash::of(&[]),
                };
                let error = FileError::of_entry(
                    refused.code(),
                    FilePosition { line: 1, column: 1 },
                    refused.to_string().into_boxed_str(),
                    None,
                );
                out.parsed
                    .push(ParsedSettingsFile::refused_whole(origin, error));
            }
            Err(refused) => {
                out.player_unreadable |=
                    layer == FileLayer::User && matches!(refused, SettingsFileError::Invalid(_));
                out.unreadable
                    .push((Some(layer), path.to_text(), refused.to_string()));
            }
        }
    }

    /// The text of the file at `path`, whole: what a file of given facts holds. `None` when it
    /// does not exist.
    ///
    /// # Errors
    ///
    /// `engine.fact_invalid`, the file not read.
    pub fn text(&self, path: &StoragePath) -> Result<Option<String>, EngineError> {
        let mut calls = StorageCalls::immediate(self.storage);
        read_settings_text(&mut calls, path, &self.limits)
            .map(|read| read.map(|text| text.text))
            .map_err(|refused| error::fact(format!("{path}: {refused}")))
    }

    /// Checks, through the storage, that the folder of the project exists and is a folder that
    /// can be read, before any file of it is read.
    ///
    /// # Errors
    ///
    /// `engine.project_unreadable`, the folder named.
    pub fn check_project(&self, project: &Path) -> Result<(), EngineError> {
        let named = project.display().to_string();
        match StorageCalls::immediate(self.storage).root_exists(StorageRoot::Project) {
            Ok(true) => Ok(()),
            Ok(false) => Err(error::project(&named, "it does not exist")),
            Err(refused) => Err(error::project(&named, &refused.cause)),
        }
    }

    /// The files of the author in the folder `folder` of the project, by the order of their
    /// names: the order is the same at each start.
    fn author_files(
        &self,
        folder: &str,
        layer_of: &dyn Fn(&str) -> Option<FileLayer>,
        refused: &str,
        out: &mut FilesRead,
    ) {
        let Some(path) = StoragePath::new(StorageRoot::Project, folder) else {
            return;
        };
        let mut names = match StorageCalls::immediate(self.storage).list(&path) {
            Ok(names) => names,
            Err(refused) => {
                out.unreadable.push((None, path.to_text(), refused.cause));
                return;
            }
        };
        names.sort();
        for name in names {
            let Some(stem) = name.strip_suffix(AUTHOR_EXTENSION) else {
                continue;
            };
            let (Some(layer), Some(file)) = (layer_of(stem), path.join(&name)) else {
                out.unreadable
                    .push((None, format!("{folder}/{name}"), refused.to_owned()));
                continue;
            };
            self.read(layer, &file, SettingsFileFormat::Toml, out);
        }
    }

    /// The files of the project: its file, those of its platforms, those of its profiles.
    pub fn project_files(&self, out: &mut FilesRead) {
        if let Some(path) = StoragePath::new(StorageRoot::Project, PROJECT_FILE) {
            self.read(FileLayer::Project, &path, SettingsFileFormat::Toml, out);
        }
        self.author_files(
            PLATFORMS,
            &|name| t3dd_base::NameKey::new(name).ok().map(FileLayer::Platform),
            "the name of the file is not the name of a platform",
            out,
        );
        self.author_files(
            PROFILES,
            &|_| Some(FileLayer::ProjectProfiles),
            "the name of the file is not a name the storage reads",
            out,
        );
    }

    /// The file for all the projects of the person, at `path` under the root `user`, read on a
    /// host that has that source, after the files of the session: the freeze ranks it by its
    /// layer. A file that is not there gives nothing; one that cannot be read at all is handed to
    /// the registry refused whole; its faults are said, never a stop.
    pub fn all_projects_file(&self, path: &StoragePath, out: &mut FilesRead) {
        self.read(FileLayer::AllProjects, path, SettingsFileFormat::Toml, out);
    }

    /// The file of the player, at `place`, under the root `user`.
    pub fn player_file(&self, place: &UserFilePlace, out: &mut FilesRead) {
        self.read(FileLayer::User, place.file(), SettingsFileFormat::Json, out);
    }

    /// The files `--settings-file` names, into the session, in the order of the arguments. A
    /// line of `engine.project_dir` is refused there by its name, as a source the setting does
    /// not admit: the folder of the project comes from the command line only, read before any
    /// file.
    pub fn session_files(&self, files: &[SettingsFileArgument], out: &mut FilesRead) {
        let first = out.parsed.len();
        for file in files {
            match session_path(&file.path, self.working) {
                Some(path) => self.read(FileLayer::Session, &path, file.format, out),
                None => out.unreadable.push((
                    Some(FileLayer::Session),
                    file.path.to_string(),
                    out_of_the_session(self.working),
                )),
            }
        }
        if let Lookup::Found { key, .. } = self.index.lookup(PROJECT_SETTING) {
            for parsed in &mut out.parsed[first..] {
                refuse_lines_of(parsed, key, PROJECT_SETTING);
            }
        }
    }
}

/// Moves the lines of the setting `key`, named `name`, out of `parsed`: each is an error of the
/// file, a source the setting does not admit, at its place.
fn refuse_lines_of(parsed: &mut ParsedSettingsFile, key: SettingKey, name: &str) {
    let errors = &mut parsed.errors;
    parsed.values.retain(|entry| {
        let admitted = entry.key != key;
        if !admitted {
            errors.push(FileError::of_entry(
                codes::SOURCE_NOT_ALLOWED,
                entry.at,
                Box::from(name),
                Some(key),
            ));
        }
        admitted
    });
}
