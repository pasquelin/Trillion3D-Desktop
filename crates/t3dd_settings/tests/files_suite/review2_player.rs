//! What the second review of the lot found in the file of the player: a file of a newer engine
//! stays known as such on every path that cannot read it, by the format of its root only; the
//! size of a file is bounded to the byte; a value of the command line nests no deeper than a
//! setting.

use t3dd_command::{MemoryStorage, StorageCalls, StoragePath, StorageRoot};
use t3dd_settings::file::{
    FileLimits, SettingsFileError, migrate_player_file, read_command_line, read_settings_text,
};
use t3dd_settings::{EntryValue, FilePosition, SettingValue, codes};

use crate::common::{index, own, player, player_within};

/// A file of a newer engine, deeper than four levels.
const NEWER_DEEP: &str =
    "{\"format\": \"t3dd.settings.v9\", \"values\": {\"x.y\": [[[[[[[[[[1]]]]]]]]]]}}";

/// A file of a newer engine this one cannot parse.
const NEWER_UNREADABLE: &str = "{\"format\": \"t3dd.settings.v9\", \"values\": {,}}";

/// A file of this engine, unreadable, that names a newer format below its root only.
const NESTED_NEWER: &str = "{\"format\": \"t3dd.settings.v1\", \"meta\": {\"format\": \"t3dd.settings.v9\"}, \"values\": {,}}";

/// Limits of `max_bytes` bytes, the depth by default.
fn bytes(max_bytes: usize) -> FileLimits {
    FileLimits {
        max_bytes,
        ..FileLimits::default()
    }
}

/// Limits of four levels, the size by default.
fn shallow() -> FileLimits {
    FileLimits {
        max_depth: 4,
        ..FileLimits::default()
    }
}

#[test]
fn a_newer_file_stays_newer_on_every_path_that_cannot_read_it() {
    let index = index();
    for (text, limits) in [
        (NEWER_DEEP, shallow()),
        (NEWER_UNREADABLE, FileLimits::default()),
        (NEWER_DEEP, bytes(NEWER_DEEP.len() - 1)),
    ] {
        let (parsed, kept) = player_within(text, &index, &limits);
        assert!(kept.is_too_new(), "{text}: {:?}", parsed.errors);
        assert_eq!(parsed.errors[0].code, codes::FILE_VERSION_TOO_NEW, "{text}");
        assert_eq!(
            migrate_player_file(text, &index, &limits),
            Err(SettingsFileError::VersionTooNew),
            "{text}"
        );
    }
    // A newer format below the root is not the format of the file.
    let (parsed, kept) = player(NESTED_NEWER, &index);
    assert!(!kept.is_too_new(), "{:?}", parsed.errors);
    assert_eq!(parsed.errors[0].code, codes::FILE_INVALID);
    let migrated = migrate_player_file(NESTED_NEWER, &index, &FileLimits::default());
    assert!(
        matches!(&migrated, Err(SettingsFileError::Invalid(error)) if error.code == codes::FILE_INVALID),
        "{migrated:?}"
    );
    // Nor in a file this engine reads: it migrates.
    let readable = NESTED_NEWER.replace("{,}", "{}");
    let migrated = migrate_player_file(&readable, &index, &FileLimits::default());
    assert!(migrated.is_ok(), "{migrated:?}");
}

#[test]
fn the_size_of_a_file_is_bounded_to_the_byte() {
    let index = index();
    let text = "{\"format\": \"t3dd.settings.v1\", \"values\": {\"shadow.cascades\": 3}}";
    let exact = bytes(text.len());
    let short = bytes(text.len() - 1);
    // The player's file.
    let (parsed, _) = player_within(text, &index, &exact);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(parsed.values.len(), 1);
    let (parsed, kept) = player_within(text, &index, &short);
    assert_eq!(parsed.errors[0].code, codes::FILE_INVALID);
    assert!(!kept.is_too_new());
    // The migration.
    assert!(migrate_player_file(text, &index, &exact).is_ok());
    assert!(matches!(
        migrate_player_file(text, &index, &short),
        Err(SettingsFileError::Invalid(error)) if error.code == codes::FILE_INVALID
    ));
    // The storage, before the hash and the UTF-8.
    let storage = MemoryStorage::new();
    let Some(path) = StoragePath::new(StorageRoot::User, "settings.json") else {
        panic!("a path");
    };
    let write = |bytes: &[u8]| {
        if let Err(error) = storage.write(&path, bytes) {
            panic!("the file is written: {error:?}");
        }
    };
    let read = |limits: &FileLimits| {
        read_settings_text(&mut StorageCalls::immediate(&storage), &path, limits)
    };
    write(text.as_bytes());
    assert!(matches!(read(&exact), Ok(Some(read)) if read.text == text));
    assert!(matches!(
        read(&short),
        Err(SettingsFileError::Invalid(error)) if error.code == codes::FILE_INVALID
    ));
    // A byte-order mark is not counted, on any path: `max_bytes` of content are read.
    let marked = format!("\u{feff}{text}");
    write(marked.as_bytes());
    assert!(matches!(read(&exact), Ok(Some(read)) if read.text == marked));
    let (parsed, _) = player_within(&marked, &index, &exact);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert!(migrate_player_file(&marked, &index, &exact).is_ok());
    assert!(read(&short).is_err());
    // A newer file past the size, or not UTF-8, stays known as newer.
    write(NEWER_DEEP.as_bytes());
    assert_eq!(
        read(&bytes(NEWER_DEEP.len() - 1)),
        Err(SettingsFileError::VersionTooNew)
    );
    write(b"{\"format\": \"t3dd.settings.v9\", \"values\": {\"x\": \"\xff\"}}");
    assert_eq!(
        read(&FileLimits::default()),
        Err(SettingsFileError::VersionTooNew)
    );
}

#[test]
fn a_migration_past_the_limits_is_refused() {
    let index = index();
    let deep = "{\"format\": \"t3dd.settings.v1\", \"meta\": [[[[[1]]]]]}";
    let refused = migrate_player_file(deep, &index, &shallow());
    assert!(
        matches!(&refused, Err(SettingsFileError::Invalid(error)) if error.code == codes::FILE_INVALID),
        "{refused:?}"
    );
    assert!(migrate_player_file(deep, &index, &FileLimits::default()).is_ok());
}

#[test]
fn a_byte_order_mark_is_not_counted_in_a_migration_error() {
    let index = index();
    // The `,` that opens the object is the 43rd character after the mark.
    let text = "\u{feff}{\"format\": \"t3dd.settings.v1\", \"values\": {,}}";
    let refused = migrate_player_file(text, &index, &FileLimits::default());
    let Err(SettingsFileError::Invalid(error)) = refused else {
        panic!("the migration is refused: {refused:?}");
    };
    assert_eq!(
        error.at,
        FilePosition {
            line: 1,
            column: 43
        }
    );
}

#[test]
fn a_value_of_the_command_line_nests_no_deeper_than_a_setting() {
    let index = index();
    // The deepest setting of the tests is a list of numbers, or a vector.
    assert_eq!(index.max_value_depth(), 1);
    let read = read_command_line(&["--set", "shadow.tint=[0.1, 0.2, 0.3]"], &index, &own());
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    // Within the depth, a list is read as a list: a text refuses it.
    let read = read_command_line(&["--set", "shadow.label=[\"a\"]"], &index, &own());
    assert_eq!(read.errors.len(), 1, "{:?}", read.settings);
    // Deeper, it is never parsed: what is not read as JSON is a text, taken as written.
    let read = read_command_line(&["--set", "shadow.label=[[\"a\"]]"], &index, &own());
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    assert_eq!(
        read.settings[0].value,
        EntryValue::Value(SettingValue::Text(Box::from("[[\"a\"]]")))
    );
}
