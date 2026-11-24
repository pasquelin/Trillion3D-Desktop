//! What the first review of the lot found in the files of the author
//! (`docs/design/reglages.md`, amendment 14): the merge loses nothing and keeps the forms,
//! the bounds are strict, every edit settles its conflicts, the migration repairs what it
//! can and says it, the floats that are not finite are written by hand.

use t3dd_settings::file::{
    FileEdit, FileSection, edit_settings_file, merge_conflicts, merge3, migrate_settings_file,
};
use t3dd_settings::{ConditionTest, EntryValue, FactValue, SettingValue, codes};

use crate::common::{errors_at, index, key, name, platform, project, setting};

/// The common version of the merges of profiles.
const PROFILES_BASE: &str = r#"format = "t3dd.settings.v1"

[profiles.shadow_budget.small]
"shadow.cascades" = 2
"#;

#[test]
fn merge_keeps_our_profiles_when_they_remove_theirs() {
    // They remove the last profile of the selector; we add one: ours stays.
    let ours = format!("{PROFILES_BASE}\n[profiles.shadow_budget.high]\n\"shadow.cascades\" = 8\n");
    let theirs = "format = \"t3dd.settings.v1\"\n";
    let merged = merge3(PROFILES_BASE, &ours, theirs);
    let Ok(merged) = merged else {
        panic!("the files merge: {merged:?}");
    };
    assert!(
        merged
            .text
            .contains("[profiles.shadow_budget.high]\n\"shadow.cascades\" = 8"),
        "{}",
        merged.text
    );
    assert!(
        !merged.text.contains("shadow_budget.small"),
        "{}",
        merged.text
    );
    // A profile we changed is not removed with theirs: the change is a conflict.
    let ours = PROFILES_BASE.replace("= 2", "= 3");
    let Ok(merged) = merge3(PROFILES_BASE, &ours, theirs) else {
        panic!("the files merge");
    };
    assert!(
        merged.text.contains("\"shadow.cascades\" = 3"),
        "{}",
        merged.text
    );
    assert_eq!(merged.conflicts.len(), 1);
}

/// A version with a list of tables, the form the reader takes for a list of structures.
const TABLES_BASE: &str = r#"format = "t3dd.settings.v1"

[values]
"shadow.cascades" = 3

[[values."shadow.layers"]]
width = 1
"#;

#[test]
fn merge_keeps_a_list_of_tables_and_sees_through_comments() {
    // Theirs changes the list; ours does not: the list stays a list of tables.
    let theirs = TABLES_BASE.replace("width = 1", "width = 2");
    let Ok(merged) = merge3(TABLES_BASE, TABLES_BASE, &theirs) else {
        panic!("the files merge");
    };
    assert!(merged.conflicts.is_empty());
    assert!(
        merged
            .text
            .contains("[[values.\"shadow.layers\"]]\nwidth = 2"),
        "{}",
        merged.text
    );
    // A comment we add in the list, a value they change elsewhere: no conflict.
    let ours = TABLES_BASE.replace("width = 1", "width = 1 # tuned");
    let theirs = TABLES_BASE.replace("\"shadow.cascades\" = 3", "\"shadow.cascades\" = 4");
    let Ok(merged) = merge3(TABLES_BASE, &ours, &theirs) else {
        panic!("the files merge");
    };
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    assert!(merged.text.contains("width = 1 # tuned"));
    assert!(merged.text.contains("\"shadow.cascades\" = 4"));
}

#[test]
fn merge_refuses_a_file_of_a_newer_engine() {
    let newer = "format = \"t3dd.settings.v2\"\n[values]\n\"shadow.cascades\" = 3\n";
    let older = "format = \"t3dd.settings.v1\"\n[values]\n\"shadow.cascades\" = 3\n";
    for (base, ours, theirs) in [
        (older, older, newer),
        (older, newer, older),
        (newer, older, older),
    ] {
        assert_eq!(
            merge3(base, ours, theirs).map_err(|error| error.code()),
            Err(codes::FILE_VERSION_TOO_NEW)
        );
    }
}

/// A file that keeps one conflict on `shadow.cascades`.
const IN_CONFLICT: &str = r#"format = "t3dd.settings.v1"

[values]
"shadow.cascades" = 4

[[merge_conflict]]
section = "values"
name = "shadow.cascades"
base = "3"
ours = "4"
theirs = "6"
"#;

#[test]
fn merge_drops_a_conflict_they_settled_and_keeps_one_per_place() {
    // They settled the conflict (it is gone from theirs): it does not come back.
    let theirs = "format = \"t3dd.settings.v1\"\n\n[values]\n\"shadow.cascades\" = 4\n";
    let Ok(merged) = merge3(IN_CONFLICT, IN_CONFLICT, theirs) else {
        panic!("the files merge");
    };
    assert!(!merged.text.contains("merge_conflict"), "{}", merged.text);
    // A new conflict on the same place replaces the one kept: one entry per place.
    let ours = IN_CONFLICT.replace("\"shadow.cascades\" = 4", "\"shadow.cascades\" = 5");
    let theirs = IN_CONFLICT.replace("\"shadow.cascades\" = 4", "\"shadow.cascades\" = 7");
    let Ok(merged) = merge3(IN_CONFLICT, &ours, &theirs) else {
        panic!("the files merge");
    };
    assert_eq!(
        merged.text.matches("[[merge_conflict]]").count(),
        1,
        "{}",
        merged.text
    );
    let Ok(kept) = merge_conflicts(&merged.text) else {
        panic!("the conflicts are listed");
    };
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].theirs.as_deref(), Some("7"));
    // The same conflict written another way is one conflict: compared by its fields, not
    // by its text, though the common version holds none.
    let spaced = IN_CONFLICT.replace(
        "name = \"shadow.cascades\"",
        "name   =   \"shadow.cascades\"",
    );
    let without = "format = \"t3dd.settings.v1\"\n\n[values]\n\"shadow.cascades\" = 4\n";
    let Ok(merged) = merge3(without, IN_CONFLICT, &spaced) else {
        panic!("the files merge");
    };
    assert_eq!(
        merged.text.matches("[[merge_conflict]]").count(),
        1,
        "{}",
        merged.text
    );
}

#[test]
fn bounds_with_an_unknown_key_or_auto_are_refused() {
    let index = index();
    let text = r#"format = "t3dd.settings.v1"

[match]
"memory.allowed_bytes" = { minimum = 8 }

[limits]
"shadow.atlas_size" = { max = "auto" }
"shadow.cascades" = { min = 2, max = 9 }
"shadow.distance" = { min = 2.0, most = 9.0 }
"#;
    let parsed = platform(text, &index);
    assert_eq!(
        errors_at(&parsed.errors),
        [
            (String::from("setting.file_invalid"), 4, 28),
            (String::from("setting.file_invalid"), 7, 31),
            (String::from("setting.out_of_range"), 8, 38),
            (String::from("setting.file_invalid"), 9, 34),
        ]
    );
    // A condition or a limit with a refused bound is refused whole: never half applied.
    assert!(parsed.conditions.is_empty(), "{:?}", parsed.conditions);
    assert!(parsed.limits.is_empty(), "{:?}", parsed.limits);
}

#[test]
fn every_edit_settles_its_conflicts() {
    let index = index();
    let cascades = setting(&index, "shadow.cascades");
    let level = setting(&index, "render.shadow_level");
    let conflict = |section: &str, name: &str| {
        format!(
            "\n[[merge_conflict]]\nsection = \"{section}\"\nname = \"{name}\"\nours = \"1\"\ntheirs = \"2\"\n"
        )
    };
    let base = "format = \"t3dd.settings.v1\"\n\n[values]\n\"shadow.cascades\" = 4\n\n[profiles.shadow_budget.small]\n\"shadow.cascades\" = 2\n";
    let budget = || Box::from("shadow_budget");
    let cases = [
        // `setting.project.clear` is a removal.
        (
            "values",
            "shadow.cascades",
            FileEdit::Remove {
                section: FileSection::Values,
                key: cascades,
            },
        ),
        (
            "select",
            "render.shadow_level",
            FileEdit::Set {
                section: FileSection::Select,
                key: level,
                value: EntryValue::Value(SettingValue::Name(name("small"))),
            },
        ),
        (
            "select",
            "render.shadow_level",
            FileEdit::Remove {
                section: FileSection::Select,
                key: level,
            },
        ),
        (
            "profiles.shadow_budget.small",
            "shadow.cascades",
            FileEdit::Set {
                section: FileSection::Profile {
                    selector: budget(),
                    name: key("small"),
                },
                key: cascades,
                value: EntryValue::Value(SettingValue::Unsigned(2)),
            },
        ),
        (
            "limits",
            "shadow.cascades",
            FileEdit::SetLimit {
                key: cascades,
                min: None,
                max: Some(SettingValue::Unsigned(6)),
            },
        ),
        (
            "limits",
            "shadow.cascades",
            FileEdit::RemoveLimit { key: cascades },
        ),
        (
            "match",
            "os",
            FileEdit::SetCondition {
                fact: Box::from("os"),
                test: ConditionTest::Equals(FactValue::Text(Box::from("linux"))),
            },
        ),
        (
            "match",
            "os",
            FileEdit::RemoveCondition {
                fact: Box::from("os"),
            },
        ),
        (
            "platforms",
            "order",
            FileEdit::SetOrder {
                order: vec![key("small")],
            },
        ),
        (
            "profiles.shadow_budget.small",
            "extends",
            FileEdit::SetProfileLinks {
                selector: budget(),
                name: key("small"),
                extends: Some(key("medium")),
                after: Vec::new(),
            },
        ),
        (
            "profiles.shadow_budget.small",
            "shadow.cascades",
            FileEdit::RemoveProfile {
                selector: budget(),
                name: key("small"),
            },
        ),
        // A conflict on the profile itself, under the selector: kept when one side did not
        // hold the profile as a table, or by an earlier merge.
        (
            "profiles.shadow_budget",
            "small",
            FileEdit::RemoveProfile {
                selector: budget(),
                name: key("small"),
            },
        ),
    ];
    for (section, name, edit) in cases {
        // A conflict elsewhere, which no edit here touches, stays.
        let text = format!(
            "{base}{}{}",
            conflict(section, name),
            conflict("values", "shadow.label")
        );
        let edited = edit_settings_file(&text, &[edit], &index);
        let Ok(edited) = edited else {
            panic!("{section}: the file is edited: {edited:?}");
        };
        let Ok(kept) = merge_conflicts(&edited) else {
            panic!("{section}: the conflicts are listed: {edited}");
        };
        let kept: Vec<(&str, &str)> = kept
            .iter()
            .map(|conflict| (&*conflict.section, &*conflict.name))
            .collect();
        assert_eq!(kept, [("values", "shadow.label")], "{section}: {edited}");
    }
}

#[test]
fn migration_adds_the_format_and_renames_a_selector_table() {
    let index = index();
    let text = r#"[values]
"shadow.cascades" = 2

[profiles."render.shadow_tier".small]
"shadow.cascades" = 1
"#;
    let migrated = migrate_settings_file(text, &index);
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
    let parsed = project(&written, &index);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(parsed.profiles.len(), 1);
}

#[test]
fn a_selector_and_a_value_each_in_its_section() {
    let index = index();
    let text = r#"format = "t3dd.settings.v1"

[values]
"render.shadow_level" = "small"

[select]
"shadow.cascades" = 2
"#;
    let parsed = project(text, &index);
    assert_eq!(
        errors_at(&parsed.errors),
        [
            (String::from("setting.file_invalid"), 4, 1),
            (String::from("setting.file_invalid"), 7, 1),
        ]
    );
    assert!(parsed.errors[0].message.contains("[select]"));
    assert!(parsed.errors[1].message.contains("[values]"));
    assert!(parsed.values.is_empty());
}

#[test]
fn an_inline_section_is_named_in_the_refusal() {
    let index = index();
    let text = "format = \"t3dd.settings.v1\"\nvalues = { \"shadow.cascades\" = 2 }\n";
    let refused = edit_settings_file(
        text,
        &[FileEdit::Set {
            section: FileSection::Values,
            key: setting(&index, "shadow.distance"),
            value: EntryValue::Value(SettingValue::Float(2.0)),
        }],
        &index,
    );
    let message = refused.map_err(|error| error.to_string());
    assert!(
        message
            .as_ref()
            .is_err_and(|message| message.contains("inline") && message.contains("values")),
        "{message:?}"
    );
}

#[test]
fn floats_that_are_not_finite_are_written_by_hand() {
    let index = index();
    let edited = edit_settings_file(
        "format = \"t3dd.settings.v1\"\n",
        &[FileEdit::SetCondition {
            fact: Box::from("memory.allowed_bytes"),
            test: ConditionTest::Within {
                min: Some(f64::NEG_INFINITY),
                max: Some(f64::INFINITY),
            },
        }],
        &index,
    );
    let Ok(edited) = edited else {
        panic!("the file is edited: {edited:?}");
    };
    assert!(
        edited.contains("\"memory.allowed_bytes\" = { min = -inf, max = inf }"),
        "{edited}"
    );
    // At the merge, `inf` changed to `nan` on their side passes.
    let base = "format = \"t3dd.settings.v1\"\n[match]\n\"cpu.ratio\" = { max = inf }\n";
    let theirs = base.replace("inf", "nan");
    let Ok(merged) = merge3(base, base, &theirs) else {
        panic!("the files merge");
    };
    assert!(merged.text.contains("{ max = nan }"), "{}", merged.text);
}
