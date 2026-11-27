//! The files of settings read at the start (docs/design/core.md amendment 25 point 2 (3);
//! reglages.md §3.11): `settings/project.toml`, `settings/platforms/*.toml` and
//! `settings/profiles/*.toml` of the folder of the project, the file of the player, and the
//! files of `--settings-file`. Each is read through the storage, by a logical path, with the
//! limits of the files; what cannot be read is said after the freeze, which knows
//! `setting.strict_files`.

use std::path::{Path, PathBuf};

use t3dd_command::{NativeFiles, StorageCalls, StoragePath, StorageRoot};
use t3dd_settings::file::{
    FileLimits, SettingsFileArgument, SettingsFileFormat, UserFilePlace, origin_of,
    parse_player_file, parse_settings_file, read_settings_text,
};
use t3dd_settings::{DeclIndex, FileLayer, ParsedSettingsFile, RegistrySettings};

/// The file of the project.
const PROJECT_FILE: &str = "settings/project.toml";
/// The folder of the files of the platforms.
const PLATFORMS: &str = "settings/platforms";
/// The folder of the files of the profiles of the project.
const PROFILES: &str = "settings/profiles";
/// The extension of a file of the author.
const AUTHOR_EXTENSION: &str = ".toml";

/// What the start read: the files parsed, and those it could not read, with why.
#[derive(Default)]
pub struct FilesRead {
    /// The files parsed, in the order read.
    pub parsed: Vec<ParsedSettingsFile>,
    /// The files not read: their path and why.
    pub unreadable: Vec<(String, String)>,
}

/// What a reading of the files takes: the index of the names, the settings of the registry,
/// the limits of a file.
pub struct Reader<'a> {
    /// The names of the settings.
    pub index: &'a DeclIndex,
    /// The settings of the registry itself.
    pub own: &'a RegistrySettings,
    /// The limits of a file.
    pub limits: FileLimits,
}

impl Reader<'_> {
    /// Reads the file of `layer` at `path` of `storage`, author's or player's: nothing when it
    /// does not exist.
    fn read(
        &self,
        storage: &NativeFiles,
        layer: FileLayer,
        path: &StoragePath,
        format: SettingsFileFormat,
        out: &mut FilesRead,
    ) {
        let mut calls = StorageCalls::immediate(storage);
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
            Err(refused) => out.unreadable.push((path.to_text(), refused.to_string())),
        }
    }

    /// The files of the author in the folder `folder` of the project, by the order of their
    /// names: the order is the same at each start.
    fn author_files(
        &self,
        storage: &NativeFiles,
        folder: &str,
        layer_of: &dyn Fn(&str) -> Option<FileLayer>,
        out: &mut FilesRead,
    ) {
        let Some(path) = StoragePath::new(StorageRoot::Project, folder) else {
            return;
        };
        let mut calls = StorageCalls::immediate(storage);
        let mut names = match calls.list(&path) {
            Ok(names) => names,
            Err(refused) => {
                out.unreadable.push((path.to_text(), refused.cause));
                return;
            }
        };
        names.sort();
        for name in names {
            let Some(stem) = name.strip_suffix(AUTHOR_EXTENSION) else {
                continue;
            };
            let (Some(layer), Some(file)) = (layer_of(stem), path.sibling_in(&name)) else {
                out.unreadable.push((
                    format!("{folder}/{name}"),
                    String::from("the name of the file is not the name of a platform"),
                ));
                continue;
            };
            self.read(storage, layer, &file, SettingsFileFormat::Toml, out);
        }
    }

    /// The files of the project in `project`: its file, those of its platforms, those of its
    /// profiles.
    pub fn project_files(&self, project: &Path, out: &mut FilesRead) {
        let storage = NativeFiles::new(vec![(StorageRoot::Project, project.to_path_buf())]);
        if let Some(path) = StoragePath::new(StorageRoot::Project, PROJECT_FILE) {
            self.read(
                &storage,
                FileLayer::Project,
                &path,
                SettingsFileFormat::Toml,
                out,
            );
        }
        self.author_files(
            &storage,
            PLATFORMS,
            &|name| t3dd_base::NameKey::new(name).ok().map(FileLayer::Platform),
            out,
        );
        self.author_files(
            &storage,
            PROFILES,
            &|_| Some(FileLayer::ProjectProfiles),
            out,
        );
    }

    /// The file of the player, at `place` in the folder of configuration of the user `root`;
    /// nothing where the system gives no such folder.
    pub fn player_file(&self, root: Option<&Path>, place: &UserFilePlace, out: &mut FilesRead) {
        let Some(root) = root else {
            return;
        };
        let storage = NativeFiles::new(vec![(StorageRoot::User, root.to_path_buf())]);
        self.read(
            &storage,
            FileLayer::User,
            place.file(),
            SettingsFileFormat::Json,
            out,
        );
    }

    /// The files `--settings-file` names, into the session, in the order of the arguments.
    pub fn session_files(&self, files: &[SettingsFileArgument], out: &mut FilesRead) {
        for file in files {
            let given = PathBuf::from(&*file.path);
            let (Some(folder), Some(name)) = (
                given.parent().map(Path::to_path_buf),
                given.file_name().and_then(|name| name.to_str()),
            ) else {
                out.unreadable.push((
                    file.path.to_string(),
                    String::from("not the path of a file"),
                ));
                continue;
            };
            let storage = NativeFiles::new(vec![(StorageRoot::Local, folder)]);
            match StoragePath::new(StorageRoot::Local, name) {
                Some(path) => self.read(&storage, FileLayer::Session, &path, file.format, out),
                None => out.unreadable.push((
                    file.path.to_string(),
                    String::from("not the name of a file"),
                )),
            }
        }
    }
}

/// The path `name` in the folder `folder`.
trait SiblingIn {
    /// The path of `name` in this folder.
    fn sibling_in(&self, name: &str) -> Option<StoragePath>;
}

impl SiblingIn for StoragePath {
    fn sibling_in(&self, name: &str) -> Option<StoragePath> {
        StoragePath::new(self.root, &format!("{}/{name}", self.relative))
    }
}
