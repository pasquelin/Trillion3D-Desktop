//! Migrating a file (`setting.file.migrate`): renamed, kept, dropped, with the value of each
//! line dropped (EX-23, `AUT-F27`).

use t3dd_settings::file::{
    DroppedEntry, FileLimits, RenamedEntry, SettingsFileError, migrate_player_file,
};
use t3dd_settings::{FilePosition, codes};

use crate::common::{index, player, shallow};

#[test]
fn user_file_migration_reports_kept_renamed_dropped() {
    let index = index();
    let text = r#"{
  "format": "t3dd.settings.v1",
  "meta": {"game_version": "1.0.0"},
  "values": {
    "shadow.cascade_count": 3,
    "shadow.removed_long_ago": [1,  2],
    "water.level": {"deep": true},
    "shadow.label": "mine"
  },
  "select": {
    "render.shadow_level": "small"
  }
}
"#;
    let migrated = migrate_player_file(text, &index, &FileLimits::default());
    let Ok((written, report)) = migrated else {
        panic!("the file migrates: {migrated:?}");
    };
    let kept: Vec<&str> = report.kept.iter().map(|name| &**name).collect();
    assert_eq!(kept, ["water.level", "shadow.label", "render.shadow_level"]);
    assert_eq!(
        report.renamed,
        [RenamedEntry {
            from: Box::from("shadow.cascade_count"),
            to: Box::from("shadow.cascades"),
        }]
    );
    assert_eq!(
        report.dropped,
        [DroppedEntry {
            name: Box::from("shadow.removed_long_ago"),
            value: Box::from("[1,  2]"),
        }]
    );
    let expected = r#"{
  "format": "t3dd.settings.v1",
  "meta": {"game_version": "1.0.0"},
  "values": {
    "shadow.cascades": 3,
    "water.level": {"deep": true},
    "shadow.label": "mine"
  },
  "select": {
    "render.shadow_level": "small"
  }
}
"#;
    assert_eq!(written, expected);
    let (parsed, kept) = player(&written, &index);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(parsed.values.len(), 3);
    assert_eq!(kept.entries().len(), 1);
    // The current name and a former one of the same setting: the first kept, the other
    // dropped with its value.
    let twice = "{\"format\": \"t3dd.settings.v1\", \"values\": {\"shadow.cascades\": 2, \"shadow.cascade_count\": 5}}";
    let Ok((_, report)) = migrate_player_file(twice, &index, &FileLimits::default()) else {
        panic!("the file migrates");
    };
    assert_eq!(report.dropped.len(), 1);
    assert_eq!(&*report.dropped[0].value, "5");
    // A file of a newer engine is never written by this one.
    let newer = "{\"format\": \"t3dd.settings.v2\", \"values\": {}}";
    assert_eq!(
        migrate_player_file(newer, &index, &FileLimits::default()).map_err(|error| error.code()),
        Err(codes::FILE_VERSION_TOO_NEW)
    );
}

#[cfg(feature = "author-files")]
#[test]
fn author_file_migration_renames_in_place() {
    let index = index();
    let text = r#"format = "t3dd.settings.v1"
# Shadows.
[values]
"shadow.distance" = 80.0
# The count of cascades.
"shadow.cascade_count" = 2   # tuned
"shadow.removed_long_ago" = true
"water.level" = 3

[profiles.shadow_budget.small]
extends = "medium"
"shadow.cascade_count" = 1
"#;
    let migrated = t3dd_settings::file::migrate_settings_file(text, &index);
    let Ok((written, report)) = migrated else {
        panic!("the file migrates: {migrated:?}");
    };
    let expected = r#"format = "t3dd.settings.v1"
# Shadows.
[values]
"shadow.distance" = 80.0
# The count of cascades.
"shadow.cascades" = 2   # tuned
"water.level" = 3

[profiles.shadow_budget.small]
extends = "medium"
"shadow.cascades" = 1
"#;
    assert_eq!(written, expected);
    assert_eq!(report.renamed.len(), 2);
    assert_eq!(report.dropped.len(), 1);
    assert_eq!(&*report.dropped[0].value, "true");
    let parsed = crate::common::project(&written, &index);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
}

#[cfg(feature = "author-files")]
#[test]
fn migration_adds_the_format_and_renames_a_selector_table() {
    let index = index();
    let text = r#"[values]
"shadow.cascades" = 2

[profiles."render.shadow_tier".small]
"shadow.cascades" = 1
"#;
    let migrated = t3dd_settings::file::migrate_settings_file(text, &index);
    let Ok((written, report)) = migrated else {
        panic!("the file migrates: {migrated:?}");
    };
    assert!(
        written.starts_with("format = \"t3dd.settings.v1\"\n"),
        "{written}"
    );
    assert!(
        written.contains("[profiles.\"render.shadow_level\".small]"),
        "{written}"
    );
    assert!(
        report.renamed.iter().any(
            |entry| &*entry.from == "render.shadow_tier" && &*entry.to == "render.shadow_level"
        ),
        "{report:?}"
    );
    let parsed = crate::common::project(&written, &index);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(parsed.profiles.len(), 1);
}

#[cfg(feature = "author-files")]
#[test]
fn migration_never_drops_a_profile_of_a_renamed_selector() {
    let index = index();
    let former = "[profiles.\"render.shadow_tier\".high]\n\"shadow.cascades\" = 8\n";
    let current = "[profiles.\"render.shadow_level\".low]\n\"shadow.cascades\" = 1\n";
    for text in [
        format!("format = \"t3dd.settings.v1\"\n\n{former}\n{current}"),
        format!("format = \"t3dd.settings.v1\"\n\n{current}\n{former}"),
    ] {
        let migrated = t3dd_settings::file::migrate_settings_file(&text, &index);
        let Ok((written, report)) = migrated else {
            panic!("the file migrates: {migrated:?}");
        };
        let parsed = crate::common::project(&written, &index);
        assert!(parsed.errors.is_empty(), "{:?}\n{written}", parsed.errors);
        assert_eq!(parsed.profiles.len(), 2, "{written}");
        // The former name stays, and the report says why.
        assert!(written.contains("\"render.shadow_tier\""), "{written}");
        assert!(report.renamed.is_empty(), "{report:?}");
        assert_eq!(
            report
                .left_unrenamed
                .iter()
                .map(|entry| (&*entry.from, &*entry.to))
                .collect::<Vec<_>>(),
            [("render.shadow_tier", "render.shadow_level")]
        );
    }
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

#[cfg(feature = "author-files")]
#[test]
fn a_format_table_of_an_old_file_is_reported_when_it_goes() {
    let index = index();
    let text = "[format]\nname = \"old\"\n\n[values]\n\"shadow.cascades\" = 2\n";
    let migrated = t3dd_settings::file::migrate_settings_file(text, &index);
    let Ok((written, report)) = migrated else {
        panic!("the file migrates: {migrated:?}");
    };
    assert!(
        written.starts_with("format = \"t3dd.settings.v1\""),
        "{written}"
    );
    assert_eq!(report.dropped.len(), 1, "{report:?}");
    assert_eq!(&*report.dropped[0].name, "format");
    assert!(report.dropped[0].value.contains("old"), "{report:?}");
}
