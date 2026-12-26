//! The files of settings read at the start (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md §3.11 and §3.20):
//! `settings/project.toml`,
//! `settings/platforms/*.toml` and `settings/profiles/*.toml` of the folder of the project, the
//! file of the player, the files of `--settings-file`, the file for all the projects of the
//! person on a host of development (shown « Global », `setting.all_projects_file`, read after the
//! files of the session, ranked by its layer at the freeze, docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md amendments
//! 26 and 49) and the file of `setting.facts_override`. Every file goes through the storage of the host, by a logical path,
//! with the limits of the files; nothing of the facade touches the file system itself. What cannot
//! be read is said after the freeze, which knows `setting.strict_files`.

use std::path::{Component, Path, PathBuf};

use t3dd_command::persist::root_as_resolved;
use t3dd_command::{NativeFiles, StorageBackend, StorageCalls, StoragePath, StorageRoot};
use t3dd_settings::file::{
    FileLimits, SettingsFileArgument, SettingsFileError, SettingsFileFormat, UserFilePlace,
    origin_of, parse_player_file, parse_settings_file, read_settings_text, set_aside_unreadable,
    stamp_of_today, unread_file,
};
use t3dd_settings::{
    AUTHOR_EXTENSION, DeclIndex, FileError, FileLayer, Lookup, PLATFORMS_FOLDER, PROFILES_FOLDER,
    PROJECT_FILE, ParsedSettingsFile, RegistrySettings, SettingKey, codes,
};

use super::Refused;
use super::error::{self, EngineError};
use crate::settings::foundation::EngineSettings;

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
/// absolute and normalized by their text, under one writing of their disk (`one_disk`). A path
/// out of the working folder has no place in the storage, and is refused.
pub fn session_path(given: &str, working: &Path) -> Option<StoragePath> {
    if let Some(logical) = StoragePath::parse(given) {
        return Some(logical);
    }
    let path = absolute_in(working, Path::new(given));
    // `C:a.toml` of Windows starts from the current folder of its disk, which is not known here.
    if !path.has_root() {
        return None;
    }
    let path = one_disk(&path);
    let relative = path
        .strip_prefix(one_disk(&absolute_in(working, Path::new(""))))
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

/// `path`, absolute, its disk or its share in the form the system gives a resolved path
/// (`root_as_resolved`): Windows writes one disk `C:` or `\\?\C:`, and one share `\\server\share`
/// or `\\?\UNC\server\share`. To compare two paths by their text; the same path on the other
/// systems.
fn one_disk(path: &Path) -> PathBuf {
    path.components()
        .map(|part| match part {
            Component::Prefix(prefix) => root_as_resolved(prefix),
            other => PathBuf::from(other.as_os_str()),
        })
        .collect()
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
            t3dd_base::say_error!("warning: {file}: set aside as {aside}, never read again");
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the file of the player cannot be read: set aside as {}, never read again",
                aside.to_text()
            );
        }
        Err(refused) => {
            t3dd_base::say_error!("warning: {file}: cannot be set aside: {refused}");
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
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
    /// The files not read, and the folders of the project not listed.
    pub unreadable: Vec<Refused>,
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
            // same: its row says it cannot be read, and why (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/227-reglages-decision-049-la-source-global-telle-que-le-lot-lecrit.md,
            // amendment 49).
            Err(refused) if layer == FileLayer::AllProjects => {
                out.parsed.push(unread_file(layer, path, refused));
            }
            Err(refused) => {
                out.player_unreadable |=
                    layer == FileLayer::User && matches!(refused, SettingsFileError::Invalid(_));
                out.unreadable
                    .push(Refused::unread(layer, path.to_text(), &refused));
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
                let mut folder = Refused::whole(None, path.to_text(), refused.cause);
                // Every file it holds is missed, a file of the project each.
                folder.hides_files = true;
                out.unreadable.push(folder);
                return;
            }
        };
        names.sort();
        for name in names {
            let Some(stem) = name.strip_suffix(AUTHOR_EXTENSION) else {
                continue;
            };
            let (Some(layer), Some(file)) = (layer_of(stem), path.join(&name)) else {
                let path = format!("{folder}/{name}");
                out.unreadable
                    .push(Refused::whole(None, path, refused.to_owned()));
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
            PLATFORMS_FOLDER,
            &|name| t3dd_base::NameKey::new(name).ok().map(FileLayer::Platform),
            "the name of the file is not the name of a platform",
            out,
        );
        self.author_files(
            PROFILES_FOLDER,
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
                None => out.unreadable.push(Refused::whole(
                    Some(FileLayer::Session),
                    file.path.to_string(),
                    out_of_the_session(self.working),
                )),
            }
        }
        if let Lookup::Found { key, .. } = self.index.lookup(EngineSettings::PROJECT_DIR_NAME) {
            for parsed in &mut out.parsed[first..] {
                refuse_lines_of(parsed, key, EngineSettings::PROJECT_DIR_NAME);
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

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::session_path;

    /// The logical path of `given`, read from the working folder `working`.
    fn session(given: &str, working: &str) -> Option<String> {
        session_path(given, Path::new(working)).map(|path| path.to_text())
    }

    #[test]
    #[cfg(not(windows))]
    fn a_path_of_the_working_folder_is_local_and_no_other() {
        let local = Some(String::from("local:b/c.toml"));
        for given in ["b/c.toml", "./d/../b/c.toml", "/a/b/c.toml"] {
            assert_eq!(session(given, "/a"), local, "{given}");
        }
        for given in ["../b/c.toml", "/ab/c.toml", "/b/c.toml"] {
            assert_eq!(session(given, "/a"), None, "{given}");
        }
    }

    /// A disk, and a share, are one under their two writings, on either side of the comparison;
    /// another disk, another share or another folder stays out.
    #[test]
    #[cfg(windows)]
    fn the_two_writings_of_a_disk_are_one() {
        let local = Some(String::from("local:b/c.toml"));
        let disk = [r"C:\a", r"\\?\C:\a"];
        let share = [r"\\server\share\a", r"\\?\UNC\server\share\a"];
        for writings in [disk, share] {
            for working in writings {
                for folder in writings {
                    let inside = format!(r"{folder}\b\c.toml");
                    assert_eq!(session(&inside, working), local, "{inside} from {working}");
                    let beside = format!(r"{folder}b\c.toml");
                    assert_eq!(session(&beside, working), None, "{beside} from {working}");
                }
            }
        }
        for outside in [
            r"\\?\D:\a\b\c.toml",
            r"\\?\UNC\server\other\a\b\c.toml",
            r"\\?\C:\b\c.toml",
            // Another device, a way up, and a name that holds one (`/` separates nothing there).
            r"\\.\C:\a\b\c.toml",
            r"\\?\C:\a\..\b\c.toml",
            r"\\?\C:\a\b/../../b/c.toml",
            // From the current folder of the disk, never told as a path from its root.
            r"C:a\b\c.toml",
            r"C:..\a\b\c.toml",
        ] {
            for working in disk.into_iter().chain(share) {
                assert_eq!(session(outside, working), None, "{outside} from {working}");
            }
        }
    }
}
