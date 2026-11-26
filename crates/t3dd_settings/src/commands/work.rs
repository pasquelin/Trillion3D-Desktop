//! The work of the commands that make or read a file of settings without the registry: what
//! `setting.schema.generate`, `setting.file.merge` and `setting.file.migrate` do in their
//! background jobs (`docs/design/reglages.md` §3.11, §9; amendment 16, point 15). Ordinary
//! functions over the storage of `t3dd_command`, never the registry of commands: the jobs of
//! the commands write what they give through `PersistCtx::replace_files`, the one way a
//! command writes a file.

use t3dd_collections::ContentHash;
use t3dd_command::{StorageCalls, StoragePath, StorageRoot};

use crate::codes;
use crate::commands::catalog::SettingsCatalog;
use crate::file::{
    FileLimits, MigrationReport, SettingsFileError, SettingsFileFormat, migrate_player_file,
    read_settings_text, settings_file_format,
};
#[cfg(feature = "author-files")]
use crate::file::{MergeConflict, merge3, migrate_settings_file};
use crate::index::DeclIndex;
use crate::source::{FileError, FilePosition};

/// Where `setting.schema.generate` writes the schema when the call names no path, in the
/// project: the place the directive `#:schema` of every file the engine creates points to,
/// relative to the file. A name of format: the files already written point there.
pub const SCHEMA_PATH: &str = ".t3dd/schema/settings.schema.json";

/// The schema to write: where, its bytes, its fingerprint.
#[derive(Clone, Debug)]
pub struct SchemaFile<'c> {
    /// The path in the project.
    pub path: StoragePath,
    /// The full form of the schema of the catalogue.
    pub bytes: &'c [u8],
    /// Its fingerprint.
    pub fingerprint: ContentHash,
}

/// The schema of `catalog` to write at `path` in the project (`SCHEMA_PATH` when none).
pub fn schema_file<'c>(
    catalog: &'c SettingsCatalog,
    path: Option<&str>,
) -> Result<SchemaFile<'c>, SettingsFileError> {
    let path = path.unwrap_or(SCHEMA_PATH);
    let path = StoragePath::new(StorageRoot::Project, path).ok_or_else(|| {
        invalid(
            codes::FILE_INVALID,
            format!("{path}: not a path in the project"),
        )
    })?;
    let schema = catalog.schema();
    Ok(SchemaFile {
        path,
        bytes: &schema.full,
        fingerprint: schema.fingerprint,
    })
}

/// A merge of three versions of a file of the author.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileMerge {
    /// The file merged, the conflicts kept in its table `[[merge_conflict]]`.
    pub text: String,
    /// The conflicts: name, base, ours, theirs.
    #[cfg(feature = "author-files")]
    pub conflicts: Vec<MergeConflict>,
    /// The hash of our version as read: what the write checks it still is.
    pub ours_content: ContentHash,
}

/// Merges the three versions `base`, `ours` and `theirs` of a file of the author, key by key
/// (`file::merge3`); each read within `limits`. A build without the files of the author
/// answers `setting.author_files_absent`.
pub fn merge_files(
    storage: &mut StorageCalls<'_>,
    [base, ours, theirs]: [&StoragePath; 3],
    limits: &FileLimits,
) -> Result<FileMerge, SettingsFileError> {
    #[cfg(feature = "author-files")]
    {
        let base = read_existing(storage, base, limits)?;
        let ours = read_existing(storage, ours, limits)?;
        let theirs = read_existing(storage, theirs, limits)?;
        let merged = merge3(&base.text, &ours.text, &theirs.text)?;
        Ok(FileMerge {
            text: merged.text,
            conflicts: merged.conflicts,
            ours_content: ours.content,
        })
    }
    #[cfg(not(feature = "author-files"))]
    {
        let _ = (storage, base, ours, theirs, limits);
        Err(author_files_absent())
    }
}

/// A file migrated: its new text and what the migration did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileMigration {
    /// The text to write.
    pub text: String,
    /// The entries kept, renamed and dropped, each dropped one with its value.
    pub report: MigrationReport,
    /// The hash of the file as read: what the write checks it still is.
    pub content: ContentHash,
}

/// Migrates the file `path`, by its extension: a file of the player (`.json`) in every build,
/// a file of the author (`.toml`) when the build reads them. Read within `limits`.
pub fn migrate_file(
    storage: &mut StorageCalls<'_>,
    path: &StoragePath,
    index: &DeclIndex,
    limits: &FileLimits,
) -> Result<FileMigration, SettingsFileError> {
    let format = settings_file_format(&path.to_text(), 0)
        .map_err(|error| invalid(error.code, String::from(error.message)))?;
    let read = read_existing(storage, path, limits)?;
    let (text, report) = match format {
        SettingsFileFormat::Json => migrate_player_file(&read.text, index, limits)?,
        SettingsFileFormat::Toml => migrate_author(&read.text, index)?,
    };
    Ok(FileMigration {
        text,
        report,
        content: read.content,
    })
}

/// Migrates a file of the author; refused by a build without them.
fn migrate_author(
    text: &str,
    index: &DeclIndex,
) -> Result<(String, MigrationReport), SettingsFileError> {
    #[cfg(feature = "author-files")]
    {
        migrate_settings_file(text, index)
    }
    #[cfg(not(feature = "author-files"))]
    {
        let _ = (text, index);
        Err(author_files_absent())
    }
}

/// Reads `path`, which must exist.
fn read_existing(
    storage: &mut StorageCalls<'_>,
    path: &StoragePath,
    limits: &FileLimits,
) -> Result<crate::file::SettingsText, SettingsFileError> {
    read_settings_text(storage, path, limits)?.ok_or_else(|| {
        invalid(
            codes::FILE_INVALID,
            format!("{}: no such file", path.to_text()),
        )
    })
}

/// The refusal of a build without the files of the author.
#[cfg(not(feature = "author-files"))]
fn author_files_absent() -> SettingsFileError {
    invalid(
        codes::AUTHOR_FILES_ABSENT,
        String::from(
            "this build reads no author file (setting.author_files = false); the player file is the only settings file",
        ),
    )
}

/// A refusal of the file, at its start.
fn invalid(code: t3dd_base::ErrorCode, message: String) -> SettingsFileError {
    SettingsFileError::Invalid(FileError {
        code,
        at: FilePosition { line: 1, column: 1 },
        message: message.into_boxed_str(),
        key: None,
    })
}
