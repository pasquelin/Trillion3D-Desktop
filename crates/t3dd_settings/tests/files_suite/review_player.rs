//! What the first review of the lot found in the file of the player, the command line and
//! the storage (`docs/design/reglages.md`, amendment 14): an error refuses the wrong entry,
//! never the whole file, and nothing is lost without being said.

use t3dd_command::{MemoryStorage, StorageCalls, StoragePath, StorageRoot};
use t3dd_settings::file::{
    FileLimits, KeptReason, migrate_player_file, read_command_line, set_aside_unreadable,
    write_player_file,
};
use t3dd_settings::{EntryValue, SettingValue, SourceSnapshot, codes, prepare_source};

use crate::common::{errors_at, index, own, player};

#[test]
fn a_deep_object_outside_the_values_does_not_lose_the_file() {
    let index = index();
    // `meta`, an object the engine does not know and an entry of an absent module, each
    // deeper than any setting of the project.
    let text = r#"{
  "format": "t3dd.settings.v1",
  "meta": {"editor": {"window": {"size": [1, 2]}}},
  "values": {
    "water.waves": {"a": {"b": {"c": [1]}}},
    "shadow.cascades": 3
  },
  "later": {"x": {"y": {"z": {}}}}
}
"#;
    let (parsed, kept) = player(text, &index);
    assert_eq!(parsed.values.len(), 1, "{:?}", parsed.errors);
    assert_eq!(kept.entries().len(), 1);
    // A file of a newer engine deeper than this one reads stays known as newer.
    let newer = "{\"format\": \"t3dd.settings.v9\", \"values\": {\"x.y\": [[[[[[[[[[1]]]]]]]]]]}}";
    let (parsed, kept) = player(newer, &index);
    assert!(kept.is_too_new(), "{:?}", parsed.errors);
    assert_eq!(parsed.errors[0].code, codes::FILE_VERSION_TOO_NEW);
}

#[test]
fn a_number_out_of_range_refuses_its_entry_only() {
    let index = index();
    let text = r#"{
  "format": "t3dd.settings.v1",
  "values": {
    "shadow.distance": 1e400,
    "shadow.cascades": 100000000000000000000,
    "shadow.atlas_size": -9223372036854775809,
    "shadow.label": "kept"
  }
}
"#;
    let (parsed, kept) = player(text, &index);
    assert_eq!(
        errors_at(&parsed.errors),
        [
            (String::from("setting.out_of_range"), 4, 24),
            (String::from("setting.out_of_range"), 5, 24),
            (String::from("setting.out_of_range"), 6, 26),
        ]
    );
    assert_eq!(parsed.values.len(), 1);
    let texts: Vec<&str> = kept.entries().iter().map(|entry| &*entry.text).collect();
    assert_eq!(
        texts,
        ["1e400", "100000000000000000000", "-9223372036854775809"]
    );
    // Written back as they were.
    let prepared = prepare_source(&SourceSnapshot::default(), parsed);
    let mut written = String::new();
    if let Err(error) = write_player_file(&index, &prepared.snapshot, &kept, &mut written) {
        panic!("the file is written: {error}");
    }
    assert!(written.contains("\"shadow.distance\": 1e400"), "{written}");
}

#[test]
fn a_key_or_an_object_written_twice_is_kept_and_said() {
    let index = index();
    let text = r#"{
  "format": "t3dd.settings.v1",
  "values": {
    "shadow.cascades": 3,
    "shadow.cascades": 5
  },
  "values": {
    "shadow.distance": 80.0
  }
}
"#;
    let (parsed, kept) = player(text, &index);
    assert_eq!(
        errors_at(&parsed.errors),
        [
            (String::from("setting.file_invalid"), 5, 5),
            (String::from("setting.file_invalid"), 7, 3),
        ]
    );
    assert_eq!(parsed.values.len(), 1);
    assert_eq!(kept.entries().len(), 1);
    assert_eq!(
        kept.entries()[0].reason,
        KeptReason::Refused(codes::FILE_INVALID)
    );
    let prepared = prepare_source(&SourceSnapshot::default(), parsed);
    let mut written = String::new();
    if let Err(error) = write_player_file(&index, &prepared.snapshot, &kept, &mut written) {
        panic!("the file is written: {error}");
    }
    assert!(written.contains("\"shadow.cascades\": 5"), "{written}");
    assert!(written.contains("\"shadow.distance\": 80.0"), "{written}");
    // The migration reports what it drops of the second object.
    let Ok((_, report)) = migrate_player_file(text, &index, &FileLimits::default()) else {
        panic!("the file migrates");
    };
    let dropped: Vec<&str> = report.dropped.iter().map(|entry| &*entry.name).collect();
    assert!(dropped.contains(&"shadow.distance"), "{dropped:?}");
}

#[test]
fn a_byte_order_mark_keeps_the_places_right() {
    let index = index();
    let text =
        "\u{feff}{\"format\": \"t3dd.settings.v1\", \"values\": {\"shadow.cascades\": \"3\"}}";
    let (parsed, _) = player(text, &index);
    // The value at the 62nd character, the mark not counted.
    assert_eq!(
        errors_at(&parsed.errors),
        [(String::from("setting.wrong_type"), 1, 62)]
    );
    let Ok((written, _)) = migrate_player_file(text, &index, &FileLimits::default()) else {
        panic!("the file migrates");
    };
    assert!(written.starts_with('{'), "{written:?}");
}

#[test]
fn a_refusal_by_source_says_where_the_setting_comes_from() {
    let index = index();
    let text = "{\"format\": \"t3dd.settings.v1\", \"values\": {\"setting.max_text_bytes\": 100, \"shadow.compiled\": true}}";
    let (parsed, _) = player(text, &index);
    assert_eq!(parsed.errors.len(), 2);
    // A setting of the project: from where it comes.
    let message = &parsed.errors[0].message;
    assert_eq!(parsed.errors[0].code, codes::SOURCE_NOT_ALLOWED);
    assert!(message.contains("setting.max_text_bytes"), "{message}");
    assert!(
        message.contains("user") && message.contains("project"),
        "{message}"
    );
    // A setting of the build: why, and how it changes.
    let message = &parsed.errors[1].message;
    assert_eq!(parsed.errors[1].code, codes::BUILD_TIME);
    assert!(message.contains("shadow.compiled"), "{message}");
    assert!(message.contains("configuration of the build"), "{message}");
}

#[test]
fn a_file_set_aside_twice_keeps_both_copies() {
    let storage = MemoryStorage::new();
    let Some(file) = StoragePath::new(StorageRoot::User, "settings.json") else {
        panic!("a path");
    };
    let mut asides = Vec::new();
    for bytes in [b"first".as_slice(), b"second".as_slice()] {
        if let Err(error) = storage.write(&file, bytes) {
            panic!("the file is written: {error:?}");
        }
        let aside = set_aside_unreadable(
            &mut StorageCalls::immediate(&storage),
            &file,
            ".unreadable",
            "2026-11-24",
        );
        let Ok(aside) = aside else {
            panic!("the file is set aside: {aside:?}");
        };
        asides.push(aside);
    }
    assert_ne!(asides[0], asides[1]);
    assert_eq!(storage.read(&asides[0]).ok(), Some(b"first".to_vec()));
    assert_eq!(storage.read(&asides[1]).ok(), Some(b"second".to_vec()));
}

#[test]
fn a_value_per_track_keeps_its_address() {
    let index = index();
    let read = read_command_line(&["--set", "shadow.cascades@main=2"], &index, &own());
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    assert_eq!(&*read.settings[0].target, "shadow.cascades@main");
    assert_eq!(
        read.settings[0].value,
        EntryValue::Value(SettingValue::Unsigned(2))
    );
}
