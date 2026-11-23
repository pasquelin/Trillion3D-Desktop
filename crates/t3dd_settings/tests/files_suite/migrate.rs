//! Migrating a file (`setting.file.migrate`): renamed, kept, dropped, with the value of each
//! line dropped (EX-23, `AUT-F27`).

use t3dd_settings::file::{DroppedEntry, RenamedEntry, migrate_player_file, parse_player_file};
use t3dd_settings::{FileLayer, codes};

use crate::common::{index, origin, own};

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
    let migrated = migrate_player_file(text, &index);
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
    let (parsed, kept) = parse_player_file(
        &written,
        origin(FileLayer::User, "user:settings.json", &written),
        &index,
        &own(),
    );
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(parsed.values.len(), 3);
    assert_eq!(kept.entries().len(), 1);
    // The current name and a former one of the same setting: the first kept, the other
    // dropped with its value.
    let twice = "{\"format\": \"t3dd.settings.v1\", \"values\": {\"shadow.cascades\": 2, \"shadow.cascade_count\": 5}}";
    let Ok((_, report)) = migrate_player_file(twice, &index) else {
        panic!("the file migrates");
    };
    assert_eq!(report.dropped.len(), 1);
    assert_eq!(&*report.dropped[0].value, "5");
    // A file of a newer engine is never written by this one.
    let newer = "{\"format\": \"t3dd.settings.v2\", \"values\": {}}";
    assert_eq!(
        migrate_player_file(newer, &index).map_err(|error| error.code()),
        Err(codes::FILE_VERSION_TOO_NEW)
    );
}

#[cfg(feature = "author-files")]
#[test]
fn author_file_migration_renames_in_place() {
    use t3dd_settings::file::{migrate_settings_file, parse_settings_file};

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
    let migrated = migrate_settings_file(text, &index);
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
    let parsed = parse_settings_file(
        &written,
        origin(FileLayer::Project, "settings/project.toml", &written),
        &index,
        &own(),
    );
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
}
