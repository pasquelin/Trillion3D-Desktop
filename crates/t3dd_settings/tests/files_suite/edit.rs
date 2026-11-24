//! Editing, creating and merging the files of the author (`docs/design/reglages.md` §3.11; §14
//! lot L3, second pass): the comments and the order of the author kept, one line per change,
//! TOML 1.0 written, three versions merged by name of setting.

use crate::common::{SCHEMA, index, key, origin, own, project, setting};
use t3dd_base::Rate;
use t3dd_settings::file::{
    FileEdit, FileSection, edit_settings_file, merge_conflicts, merge3, new_settings_file,
    parse_settings_file, schema_directive,
};
use t3dd_settings::{ConditionTest, EntryValue, FactValue, FileLayer, SettingValue};

/// A file of the project as an author writes it.
const AUTHOR: &str = r#"# The settings of the demo.
format = "t3dd.settings.v1"

[values]
# Few cascades: the scene is small.
"shadow.cascades" = 3   # tuned on the demo
"shadow.cascade_count" = 2
"shadow.distance" = 120.0

[profiles.shadow_budget.small]   # the weakest machines
"shadow.cascades" = 2
"#;

/// The lines of `after` that differ from those of `before`, when both have the same count.
fn changed_lines(before: &str, after: &str) -> Vec<String> {
    assert_eq!(before.lines().count(), after.lines().count(), "{after}");
    before
        .lines()
        .zip(after.lines())
        .filter(|(a, b)| a != b)
        .map(|(_, b)| String::from(b))
        .collect()
}

#[test]
fn edit_keeps_comments_and_order() {
    let index = index();
    let cascades = setting(&index, "shadow.cascades");
    let distance = setting(&index, "shadow.distance");
    let edited = edit_settings_file(
        AUTHOR,
        &[FileEdit::Set {
            section: FileSection::Values,
            key: distance,
            value: EntryValue::Value(SettingValue::Float(80.5)),
        }],
        &index,
    );
    let Ok(edited) = edited else {
        panic!("the file is edited: {edited:?}");
    };
    // One line changed, at its place; every comment kept.
    assert_eq!(
        changed_lines(AUTHOR, &edited),
        ["\"shadow.distance\" = 80.5"]
    );
    // A value of each kind, each on its own line.
    for (name, value, line) in [
        (
            "shadow.edge_filter",
            SettingValue::Choice(0),
            "\"shadow.edge_filter\" = \"hard\"",
        ),
        (
            "shadow.refresh_rate",
            SettingValue::Rate(Rate::new_const(30, 1)),
            "\"shadow.refresh_rate\" = \"30\"",
        ),
        (
            "shadow.refresh_rate",
            SettingValue::Empty,
            "\"shadow.refresh_rate\" = {}",
        ),
        (
            "shadow.splits",
            SettingValue::List(Box::new([SettingValue::Float(0.5)])),
            "\"shadow.splits\" = [0.5]",
        ),
        (
            "shadow.label",
            SettingValue::Text(Box::from("a \"b\"")),
            "\"shadow.label\" = \"a \\\"b\\\"\"",
        ),
    ] {
        let edits = [FileEdit::Set {
            section: FileSection::Values,
            key: setting(&index, name),
            value: EntryValue::Value(value),
        }];
        let Ok(edited) = edit_settings_file(AUTHOR, &edits, &index) else {
            panic!("{name} is written");
        };
        // One line added; every line of the author there, in its order, comments included.
        let lines: Vec<&str> = edited.lines().collect();
        assert_eq!(lines.len(), AUTHOR.lines().count() + 1, "{edited}");
        assert!(lines.contains(&line), "{edited}");
        let others: Vec<&str> = lines.into_iter().filter(|text| *text != line).collect();
        assert_eq!(others, AUTHOR.lines().collect::<Vec<_>>(), "{edited}");
    }
    // An entry under a former name is set in place, under that name.
    let Ok(renamed) = edit_settings_file(
        "format = \"t3dd.settings.v1\"\n[values]\n\"shadow.cascade_count\" = 2 # old\n",
        &[FileEdit::Set {
            section: FileSection::Values,
            key: cascades,
            value: EntryValue::Value(SettingValue::Unsigned(5)),
        }],
        &index,
    ) else {
        panic!("the file is edited");
    };
    assert_eq!(
        renamed,
        "format = \"t3dd.settings.v1\"\n[values]\n\"shadow.cascade_count\" = 5 # old\n"
    );
    // Removed, under every name; the rest as it was.
    let Ok(removed) = edit_settings_file(
        AUTHOR,
        &[FileEdit::Remove {
            section: FileSection::Values,
            key: cascades,
        }],
        &index,
    ) else {
        panic!("the file is edited");
    };
    // The lines of the setting go, with the comment written above them; nothing else moves.
    assert_eq!(
        removed,
        r#"# The settings of the demo.
format = "t3dd.settings.v1"

[values]
"shadow.distance" = 120.0

[profiles.shadow_budget.small]   # the weakest machines
"shadow.cascades" = 2
"#
    );
    // A profile, a limit, a condition and the order of the platforms.
    let small = key("small");
    let Ok(more) = edit_settings_file(
        AUTHOR,
        &[
            FileEdit::Set {
                section: FileSection::Profile {
                    selector: Box::from("shadow_budget"),
                    name: key("tiny"),
                },
                key: cascades,
                value: EntryValue::Value(SettingValue::Unsigned(1)),
            },
            FileEdit::SetProfileLinks {
                selector: Box::from("shadow_budget"),
                name: key("tiny"),
                extends: Some(small),
                after: Vec::new(),
            },
            FileEdit::SetOrder { order: vec![small] },
        ],
        &index,
    ) else {
        panic!("the file is edited");
    };
    assert!(more.starts_with(AUTHOR.trim_end()), "{more}");
    assert!(
        more.contains(
            "[profiles.shadow_budget.tiny]\n\"shadow.cascades\" = 1\nextends = \"small\"\n"
        )
    );
    let parsed = project(&more, &index);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(parsed.profiles.len(), 2);
    assert_eq!(parsed.platform_order, Some(vec![small]));
}

/// A platform file as an author writes it.
const PLATFORM: &str = r#"format = "t3dd.settings.v1"

[match]
os = "macos"   # the laptops

[limits]
# The atlas of the small machines.
"shadow.atlas_size" = { max = 4096 }
"#;

#[test]
fn edit_keeps_the_form_of_limits_and_conditions() {
    let index = index();
    let atlas = setting(&index, "shadow.atlas_size");
    let edits = [
        FileEdit::SetLimit {
            key: atlas,
            min: Some(SettingValue::Unsigned(512)),
            max: Some(SettingValue::Unsigned(2048)),
        },
        FileEdit::SetCondition {
            fact: Box::from("os"),
            test: ConditionTest::Equals(FactValue::Text(Box::from("linux"))),
        },
        FileEdit::SetLimit {
            key: setting(&index, "shadow.cascades"),
            min: None,
            max: Some(SettingValue::Unsigned(2)),
        },
    ];
    let edited = edit_settings_file(PLATFORM, &edits, &index);
    let Ok(edited) = edited else {
        panic!("the file is edited: {edited:?}");
    };
    assert_eq!(
        edited,
        r#"format = "t3dd.settings.v1"

[match]
os = "linux"   # the laptops

[limits]
# The atlas of the small machines.
"shadow.atlas_size" = { min = 512, max = 2048 }
"shadow.cascades" = { max = 2 }
"#
    );
    let parsed = parse_settings_file(
        &edited,
        origin(FileLayer::Platform(key("small")), "small.toml", &edited),
        &index,
        &own(),
    );
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(parsed.limits.len(), 2);
}

#[test]
fn author_file_written_is_toml_1_0() {
    let index = index();
    let directive = schema_directive("settings/platforms/small.toml", SCHEMA);
    let control = SettingValue::Text(Box::from("tab\tescape\u{1b}bell\u{7}é"));
    let edits = [
        FileEdit::Set {
            section: FileSection::Values,
            key: setting(&index, "shadow.label"),
            value: EntryValue::Value(control),
        },
        FileEdit::Set {
            section: FileSection::Values,
            key: setting(&index, "shadow.cascades"),
            value: EntryValue::Value(SettingValue::Unsigned(2)),
        },
        FileEdit::Set {
            section: FileSection::Values,
            key: setting(&index, "shadow.tint"),
            value: EntryValue::Value(SettingValue::Vector([0.1, 0.2, 0.3, 0.0])),
        },
        FileEdit::Set {
            section: FileSection::Values,
            key: setting(&index, "shadow.tint_space"),
            value: EntryValue::Value(t3dd_settings::SettingType::to_value(
                &t3dd_base::ColorSpace::Named(key("studio_log")),
            )),
        },
        FileEdit::Set {
            section: FileSection::Values,
            key: setting(&index, "shadow.refresh_rate"),
            value: EntryValue::Value(SettingValue::Empty),
        },
        FileEdit::SetLimit {
            key: setting(&index, "shadow.atlas_size"),
            min: None,
            max: Some(SettingValue::Unsigned(4096)),
        },
        FileEdit::SetCondition {
            fact: Box::from("memory.allowed_bytes"),
            test: ConditionTest::Within {
                min: None,
                max: Some(17_179_869_184.0),
            },
        },
        FileEdit::SetCondition {
            fact: Box::from("os"),
            test: ConditionTest::Equals(FactValue::Text(Box::from("macos"))),
        },
        // A key outside ASCII, which TOML 1.0 never leaves bare.
        FileEdit::SetCondition {
            fact: Box::from("écran.hdr"),
            test: ConditionTest::Equals(FactValue::Bool(true)),
        },
    ];
    let written = new_settings_file(Some(&directive), &edits, &index);
    let Ok(written) = written else {
        panic!("the file is written: {written:?}");
    };
    // The directive first, then the format.
    assert!(
        written.starts_with(
            "#:schema ../../.t3dd/schema/settings.schema.json\nformat = \"t3dd.settings.v1\"\n"
        ),
        "{written}"
    );
    // Nothing of TOML 1.1: no escape `\e` nor `\x`, no inline table on several lines nor with
    // a trailing comma, no key outside ASCII left bare.
    assert!(
        !written.contains("\\e") && !written.contains("\\x"),
        "{written}"
    );
    assert!(
        written.contains("\\u001B") && written.contains("\\u0007"),
        "{written}"
    );
    let mut depth = 0_i32;
    let mut in_string = false;
    let mut escaped = false;
    let mut previous = ' ';
    for letter in written.chars() {
        if in_string {
            match (escaped, letter) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => in_string = false,
                _ => {}
            }
            continue;
        }
        match letter {
            '"' => in_string = true,
            '{' => depth += 1,
            '}' => {
                assert!(previous != ',', "a trailing comma: {written}");
                depth -= 1;
            }
            '\n' => assert_eq!(depth, 0, "an inline table over two lines: {written}"),
            _ => {}
        }
        if !letter.is_whitespace() {
            previous = letter;
        }
    }
    // A key outside ASCII is quoted (TOML 1.1 would admit it bare).
    for line in written.lines() {
        let key = line.split('=').next().unwrap_or_default().trim();
        assert!(key.is_ascii() || key.starts_with('"'), "{line}");
    }
    assert!(written.contains("\"écran.hdr\" = true"), "{written}");
    // The entries of a section sorted by name; what is written reads back without error.
    let values: Vec<&str> = written
        .lines()
        .skip_while(|line| *line != "[values]")
        .skip(1)
        .take_while(|line| !line.is_empty() && !line.starts_with('['))
        .collect();
    let mut sorted = values.clone();
    sorted.sort_unstable();
    assert_eq!(values, sorted);
    let parsed = parse_settings_file(
        &written,
        origin(
            FileLayer::Platform(key("small")),
            "settings/platforms/small.toml",
            &written,
        ),
        &index,
        &own(),
    );
    assert!(parsed.errors.is_empty(), "{:?}\n{written}", parsed.errors);
    assert_eq!(parsed.values.len(), 5);
    assert_eq!(parsed.limits.len(), 1);
    assert_eq!(parsed.conditions.len(), 3);
    let label = parsed
        .values
        .iter()
        .find(|entry| entry.key == setting(&index, "shadow.label"))
        .map(|entry| entry.value.clone());
    assert_eq!(
        label,
        Some(EntryValue::Value(SettingValue::Text(Box::from(
            "tab\tescape\u{1b}bell\u{7}é"
        ))))
    );
    let tint = parsed
        .values
        .iter()
        .find(|entry| entry.key == setting(&index, "shadow.tint"))
        .map(|entry| entry.value.clone());
    assert_eq!(
        tint,
        Some(EntryValue::Value(SettingValue::Vector([
            0.1, 0.2, 0.3, 0.0
        ])))
    );
    // Without the directive, when `setting.schema_directive` is off.
    let Ok(bare) = new_settings_file(None, &[], &index) else {
        panic!("an empty file is written");
    };
    assert_eq!(bare, "format = \"t3dd.settings.v1\"\n");
}

/// The common version of the merges.
const BASE: &str = r#"format = "t3dd.settings.v1"

[values]
"shadow.cascades" = 3
"shadow.distance" = 120.0
"shadow.label" = "atlas"
"#;

#[test]
fn settings_merge3_disjoint_keys_clean() {
    // Two neighbor lines changed by two authors: a conflict for git, none here.
    let ours = BASE.replace("\"shadow.cascades\" = 3", "\"shadow.cascades\" = 4");
    let theirs = BASE.replace("\"shadow.distance\" = 120.0", "\"shadow.distance\" = 90.0")
        + "\n[select]\n\"render.shadow_level\" = \"small\"\n";
    let merged = merge3(BASE, &ours, &theirs);
    let Ok(merged) = merged else {
        panic!("the files merge: {merged:?}");
    };
    assert!(merged.conflicts.is_empty());
    assert!(merged.text.contains("\"shadow.cascades\" = 4"));
    assert!(merged.text.contains("\"shadow.distance\" = 90.0"));
    assert!(
        merged
            .text
            .contains("[select]\n\"render.shadow_level\" = \"small\"")
    );
    assert!(!merged.text.contains("merge_conflict"));
    // A removal on their side passes; the same change on both sides is no conflict.
    let ours = BASE.replace("\"shadow.cascades\" = 3", "\"shadow.cascades\" = 0x4");
    let theirs = BASE
        .replace("\"shadow.label\" = \"atlas\"\n", "")
        .replace("\"shadow.cascades\" = 3", "\"shadow.cascades\" = 4");
    let Ok(merged) = merge3(BASE, &ours, &theirs) else {
        panic!("the files merge");
    };
    assert!(merged.conflicts.is_empty());
    assert!(!merged.text.contains("shadow.label"));
    assert!(merged.text.contains("\"shadow.cascades\" = 0x4"));
}

#[test]
fn settings_merge3_same_key_listed() {
    let ours = BASE.replace("\"shadow.cascades\" = 3", "\"shadow.cascades\" = 4");
    let theirs = BASE.replace("\"shadow.cascades\" = 3", "\"shadow.cascades\" = 6");
    let Ok(merged) = merge3(BASE, &ours, &theirs) else {
        panic!("the files merge");
    };
    assert_eq!(merged.conflicts.len(), 1);
    let conflict = &merged.conflicts[0];
    assert_eq!(&*conflict.section, "values");
    assert_eq!(&*conflict.name, "shadow.cascades");
    assert_eq!(conflict.base.as_deref(), Some("3"));
    assert_eq!(conflict.ours.as_deref(), Some("4"));
    assert_eq!(conflict.theirs.as_deref(), Some("6"));
    // Ours stays; the conflict is kept in the file, which stays valid and readable.
    assert!(merged.text.contains("\"shadow.cascades\" = 4"));
    let index = index();
    let parsed = project(&merged.text, &index);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let Ok(kept) = merge_conflicts(&merged.text) else {
        panic!("the conflicts are listed");
    };
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].theirs.as_deref(), Some("6"));
    // Setting the name in cause settles the conflict and removes its entry.
    let Ok(settled) = edit_settings_file(
        &merged.text,
        &[FileEdit::Set {
            section: FileSection::Values,
            key: setting(&index, "shadow.cascades"),
            value: EntryValue::Value(SettingValue::Unsigned(6)),
        }],
        &index,
    ) else {
        panic!("the file is edited");
    };
    assert!(!settled.contains("merge_conflict"), "{settled}");
    assert_eq!(merge_conflicts(&settled).map(|kept| kept.len()), Ok(0));
    // A removal against a change is a conflict too, the value absent on one side.
    let theirs = BASE.replace("\"shadow.cascades\" = 3\n", "");
    let Ok(merged) = merge3(BASE, &ours, &theirs) else {
        panic!("the files merge");
    };
    assert_eq!(merged.conflicts.len(), 1);
    assert_eq!(merged.conflicts[0].theirs, None);
}

#[test]
fn settings_merge3_keeps_comments() {
    let ours = AUTHOR.replace("\"shadow.distance\" = 120.0", "\"shadow.distance\" = 100.0");
    let theirs = AUTHOR.replace(
        "\"shadow.cascades\" = 3   # tuned on the demo",
        "\"shadow.cascades\" = 5",
    ) + "\n[profiles.shadow_budget.large]\n\"shadow.cascades\" = 8\n";
    let Ok(merged) = merge3(AUTHOR, &ours, &theirs) else {
        panic!("the files merge");
    };
    assert!(merged.conflicts.is_empty());
    // Our comments, our order, their value at its place with our comment.
    assert_eq!(
        changed_lines(
            &ours,
            merged
                .text
                .lines()
                .take(ours.lines().count())
                .collect::<Vec<_>>()
                .join("\n")
                .as_str()
        ),
        ["\"shadow.cascades\" = 5   # tuned on the demo"]
    );
    assert!(merged.text.starts_with("# The settings of the demo.\n"));
    assert!(
        merged
            .text
            .contains("# Few cascades: the scene is small.\n")
    );
    assert!(
        merged
            .text
            .contains("[profiles.shadow_budget.small]   # the weakest machines")
    );
    assert!(
        merged
            .text
            .contains("[profiles.shadow_budget.large]\n\"shadow.cascades\" = 8")
    );
    // A profile they removed, that we left as it was, goes.
    let theirs = AUTHOR.replace(
        "[profiles.shadow_budget.small]   # the weakest machines\n\"shadow.cascades\" = 2\n",
        "",
    );
    let Ok(merged) = merge3(AUTHOR, &ours, &theirs) else {
        panic!("the files merge");
    };
    assert!(
        !merged.text.contains("shadow_budget.small"),
        "{}",
        merged.text
    );
    // A text that is not TOML names its version and its place.
    let refused = merge3(AUTHOR, &ours, "[values\n").map_err(|error| error.to_string());
    assert!(refused.is_err_and(|message| message.contains("theirs") && message.contains("line 1")));
}
