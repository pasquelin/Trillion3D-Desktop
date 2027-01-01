//! The files of settings on the storage (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.11, §3.19; DEC-215):
//! every file is read through `StorageBackend`, by a logical path, never an absolute path of
//! the system; every write goes through the one way of `t3dd_command::persist`
//! (`PersistCtx::replace_file` in a command), which keeps the former version. This module
//! gives the places of the files of the user, reads a file as text, checks that a file did
//! not change since it was read, and sets an unreadable file aside.
//!
//! Shared or local (DEC-145): the files of the project are shared; the file of the user is
//! local, outside the project, one per project for a host of development, so that a setting
//! tried on one project does not leak onto another.

use t3dd_base::JSON_EXTENSION;
use t3dd_collections::{ContentHash, FastSet};
use t3dd_command::{StorageCalls, StorageError, StoragePath, StorageReads, StorageRoot};

use crate::address::UserProfileId;
use crate::codes;
use crate::file::{BYTE_ORDER_MARK, FileLimits, LineIndex, SettingsFileError, newer_format_in};
use crate::source::{FileError, FileLayer, FileOrigin, ParsedSettingsFile};

/// The name of the file of the user: JSON (`prep-reglages-formats`, rule 2).
pub const PLAYER_FILE_NAME: &str = t3dd_base::joined_text!("settings", JSON_EXTENSION);

/// The folder of the files of the user profiles, next to the file of the user.
pub const USER_PROFILES_FOLDER: &str = "users";

/// Where the files of the user lie: the file of the user, and next to it the folder of the
/// files of its profiles.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UserFilePlace {
    file: StoragePath,
}

impl UserFilePlace {
    /// A host of development (editor, tool, game launched by the tool): one file per
    /// project, under `dev_dir` (`setting.dev_user_dir`) in the storage of the user, never
    /// in the project. `project` is the identity of the project, one segment of a path.
    pub fn development(dev_dir: &str, project: &str) -> Option<Self> {
        if project.is_empty() || project.contains('/') {
            return None;
        }
        let relative = format!("{}/{project}/{PLAYER_FILE_NAME}", dev_dir.trim_matches('/'));
        StoragePath::new(StorageRoot::User, &relative).map(|file| Self { file })
    }

    /// The file named by `setting.user_file`.
    pub fn at(file: StoragePath) -> Self {
        Self { file }
    }

    /// The file of the user.
    pub fn file(&self) -> &StoragePath {
        &self.file
    }

    /// The file of the user profile `profile`: `users/<profile>.json` next to the file of
    /// the user.
    pub fn profile_file(&self, profile: UserProfileId) -> Option<StoragePath> {
        let name = format!(
            "{USER_PROFILES_FOLDER}/{}{JSON_EXTENSION}",
            profile.0.as_str()
        );
        self.file.sibling(&name)
    }
}

/// A file read as text, with the hash of its content: what a later write checks against.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SettingsText {
    /// The text.
    pub text: String,
    /// The hash of its bytes.
    pub content: ContentHash,
}

/// Reads the file `path` as text; `None` when it does not exist. Off the frame: a background
/// task, or the start of the host. A file past `limits.max_bytes` is refused from its first
/// bytes, never read whole, before its hash and its UTF-8; a file of a newer engine stays known as such
/// (`SettingsFileError::VersionTooNew`), so that it is never set aside nor written over.
pub fn read_settings_text(
    storage: &mut StorageReads<'_>,
    path: &StoragePath,
    limits: &FileLimits,
) -> Result<Option<SettingsText>, SettingsFileError> {
    // A bounded read (`001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md`, point 13): a file past the limit is known as such from its
    // first bytes, never read whole. A byte-order mark is not counted by the limit: it may
    // come on top, so that a file just at the limit is still read to its end.
    let bytes =
        match storage.read_at_most(path, limits.max_bytes.saturating_add(BYTE_ORDER_MARK.len())) {
            Ok(bytes) => bytes,
            Err(error) if error.not_found => return Ok(None),
            Err(error) => return Err(SettingsFileError::Storage(error)),
        };
    limits.check_size(&bytes)?;
    let content = ContentHash::of(&bytes);
    match String::from_utf8(bytes) {
        Ok(text) => Ok(Some(SettingsText { text, content })),
        Err(error) if newer_format_in(error.as_bytes()) => Err(SettingsFileError::VersionTooNew),
        Err(error) => {
            // The place of the first wrong byte, from the valid text before it: no copy.
            let valid = error.utf8_error().valid_up_to();
            let before = error
                .as_bytes()
                .get(..valid)
                .and_then(|bytes| core::str::from_utf8(bytes).ok())
                .unwrap_or_default();
            let lines = LineIndex::new(before);
            let span = t3dd_reflect::TextSpan {
                start: valid,
                end: valid,
            };
            Err(SettingsFileError::Invalid(lines.error(
                codes::FILE_INVALID,
                span,
                "the file is not UTF-8 text",
            )))
        }
    }
}

/// The origin of a file of `layer` read at `path`.
pub fn origin_of(layer: FileLayer, path: &StoragePath, read: &SettingsText) -> FileOrigin {
    FileOrigin {
        layer,
        path: path.to_text().into_boxed_str(),
        content: read.content,
    }
}

/// The file of `layer` at `path` that could not be read at all, refused whole with `refused`: the
/// one writing of it, for the start and for a reading again by command
/// (`001-socle-du-moteur-et-reglages/227-reglages-decision-049-la-source-global-telle-que-le-lot-lecrit.md`). Its hash is no hash of a text read.
pub fn unread_file(
    layer: FileLayer,
    path: &StoragePath,
    refused: SettingsFileError,
) -> ParsedSettingsFile {
    let origin = FileOrigin {
        layer,
        path: path.to_text().into_boxed_str(),
        content: ContentHash::of(&[]),
    };
    let error = match refused {
        SettingsFileError::Invalid(inner) => inner,
        other => FileError::at_start(other.code(), other.to_string()),
    };
    ParsedSettingsFile::refused_whole(origin, error)
}

/// Checks that the file `path` still holds what was read (`read`, `None` for a file that did
/// not exist); otherwise answers `command.conflict`, so that the caller does not write over a
/// change it has not seen.
///
/// What it guarantees: at the moment of its own reading, the content was the one read before.
/// What it does not: nothing holds the file after that. A change another program makes between
/// this check and the write of the caller is not seen, and that write replaces it. Call it
/// right before the write, and write with `t3dd_command::persist::replace_files` with its copies kept:
/// the copy is the version replaced, whose hash says whether it was the one read. The commands
/// `setting.*` that edit a file judge their write that way, after it, and put the other text
/// back.
///
/// No system gives a replacement on the condition of a content: a rename, an exchange of two
/// names (`renameat2` on Linux) or `ReplaceFileW` (Windows) compares nothing, and a lock
/// (`flock`) is advisory: a text editor does not take it.
pub fn check_unchanged(
    storage: &mut StorageReads<'_>,
    path: &StoragePath,
    read: Option<ContentHash>,
) -> Result<(), SettingsFileError> {
    let now = match storage.read(path) {
        Ok(bytes) => Some(ContentHash::of(&bytes)),
        Err(error) if error.not_found => None,
        Err(error) => return Err(SettingsFileError::Storage(error)),
    };
    if now == read {
        Ok(())
    } else {
        Err(SettingsFileError::Conflict {
            path: path.to_text().into_boxed_str(),
        })
    }
}

/// The date of today, `2026-11-24`: the stamp of a file set aside (`set_aside_unreadable`).
pub fn stamp_of_today() -> String {
    let mut text = [0_u8; t3dd_base::UTC_TIME_TEXT_BYTES];
    t3dd_base::UtcClock::now().write_text(&mut text);
    String::from_utf8_lossy(&text[..t3dd_base::DATE_TEXT_BYTES]).into_owned()
}

/// Sets the unreadable file `path` aside, under its name followed by `suffix`
/// (`setting.unreadable_user_file_suffix`) and `stamp` (the date, given by the caller:
/// `stamp_of_today`):
/// never read again, never removed; the host then starts on the other sources. A copy set
/// aside before under the same name is never written over: a counter follows the stamp
/// (`.1`, `.2`…), and a name another process takes meanwhile stops it with
/// `command.conflict`. A suffix or a stamp with `:` or `/` is no name of a file: give the date
/// alone, `2026-11-24`; the copy stays next to the file, never in another folder.
pub fn set_aside_unreadable(
    storage: &mut StorageCalls<'_>,
    path: &StoragePath,
    suffix: &str,
    stamp: &str,
) -> Result<StoragePath, SettingsFileError> {
    let aside = aside_name(storage, path, suffix, stamp)?;
    let taken = storage.set_aside(path, &aside);
    aside_or_conflict(aside, taken)
}

/// The free name the unreadable file `path` is set aside under ([`set_aside_unreadable`]).
pub(crate) fn aside_name(
    storage: &mut StorageReads<'_>,
    path: &StoragePath,
    suffix: &str,
    stamp: &str,
) -> Result<StoragePath, SettingsFileError> {
    if let Some(part) = [suffix, stamp]
        .into_iter()
        .find(|part| part.contains([':', '/']))
    {
        return Err(SettingsFileError::Invalid(FileError::unplaced(
            codes::FILE_INVALID,
            format!("{part}: a suffix or a stamp of a copy holds neither `:` nor `/`"),
        )));
    }
    let base = format!("{}{suffix}.{stamp}", path.file_name());
    // The names the folder holds, listed once: the first free name follows from them, so the
    // search ends whatever the storage answers (at most one name more than the folder holds).
    let taken: FastSet<String> = storage
        .list(&path.folder())
        .map_err(SettingsFileError::Storage)?
        .into_iter()
        .collect();
    let mut name = base.clone();
    let mut counter: u64 = 0;
    while taken.contains(&name) {
        counter += 1;
        name = format!("{base}.{counter}");
    }
    path.sibling(&name).ok_or_else(|| {
        SettingsFileError::Invalid(FileError::unplaced(
            codes::FILE_INVALID,
            format!("{name}: not the name of a file"),
        ))
    })
}

/// `aside`, the name a file took, once `set` says it did. A copy set aside before under this name is
/// never written over: another process that set the same file aside since the listing took it, and
/// this one stops, as a write over a changed file does.
pub(crate) fn aside_or_conflict(
    aside: StoragePath,
    set: Result<bool, StorageError>,
) -> Result<StoragePath, SettingsFileError> {
    if set.map_err(SettingsFileError::Storage)? {
        Ok(aside)
    } else {
        Err(SettingsFileError::Conflict {
            path: aside.to_text().into_boxed_str(),
        })
    }
}
