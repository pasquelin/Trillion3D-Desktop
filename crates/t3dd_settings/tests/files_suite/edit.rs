//! Editing, creating and merging the files of the author (`docs/design/reglages.md` §3.11; §14
//! lot L3, second pass): the comments and the order of the author kept, one line per change,
//! TOML 1.0 written, three versions merged by name of setting.

use crate::common::{SCHEMA, changed_lines, index, platform, project};
use t3dd_base::Rate;
use t3dd_base::test_support::name_key;
use t3dd_settings::file::{
    FileEdit, FileSection, edit_settings_file, merge_conflicts, merge3, new_settings_file,
    schema_directive,
};
use t3dd_settings::test_support::{interned, setting_key};
use t3dd_settings::{ConditionTest, EntryValue, FactValue, SettingValue};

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

#[test]
fn edit_keeps_comments_and_order() {
    let index = index();
    let cascades = setting_key(&index, "shadow.cascades");
    let distance = setting_key(&index, "shadow.distance");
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
        (
            vec![String::from("\"shadow.distance\" = 120.0")],
            vec![String::from("\"shadow.distance\" = 80.5")]
        )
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
            key: setting_key(&index, name),
            value: EntryValue::Value(value),
        }];
        let Ok(edited) = edit_settings_file(AUTHOR, &edits, &index) else {
            panic!("{name} is written");
        };
        // One line added, in `[values]` after its last entry; every line of the author there,
        // in its order, comments included.
        let lines: Vec<&str> = edited.lines().collect();
        assert_eq!(lines.len(), AUTHOR.lines().count() + 1, "{edited}");
        let at = lines.iter().position(|text| *text == line);
        let last = lines
            .iter()
            .position(|text| *text == "\"shadow.distance\" = 120.0");
        assert_eq!(at, last.map(|last| last + 1), "{edited}");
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
    // A profile, its links and the order of the platforms.
    let small = name_key("small");
    let Ok(more) = edit_settings_file(
        AUTHOR,
        &[
            FileEdit::Set {
                section: FileSection::Profile {
                    selector: setting_key(&index, "render.shadow_level"),
                    name: name_key("tiny"),
                },
                key: cascades,
                value: EntryValue::Value(SettingValue::Unsigned(1)),
            },
            FileEdit::SetProfileLinks {
                selector: setting_key(&index, "render.shadow_level"),
                name: name_key("tiny"),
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
    let atlas = setting_key(&index, "shadow.atlas_size");
    let edits = [
        FileEdit::SetLimit {
            key: atlas,
            min: Some(SettingValue::Unsigned(512)),
            max: Some(SettingValue::Unsigned(2048)),
        },
        FileEdit::SetCondition {
            fact: Box::from(t3dd_settings::fact_names::OS),
            test: ConditionTest::Equals(FactValue::Text(Box::from("linux"))),
        },
        FileEdit::SetLimit {
            key: setting_key(&index, "shadow.cascades"),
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
    let parsed = platform(&edited, &index);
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
            key: setting_key(&index, "shadow.label"),
            value: EntryValue::Value(control),
        },
        FileEdit::Set {
            section: FileSection::Values,
            key: setting_key(&index, "shadow.cascades"),
            value: EntryValue::Value(SettingValue::Unsigned(2)),
        },
        FileEdit::Set {
            section: FileSection::Values,
            key: setting_key(&index, "shadow.tint"),
            value: EntryValue::Value(SettingValue::Vector([0.1, 0.2, 0.3, 0.0])),
        },
        FileEdit::Set {
            section: FileSection::Values,
            key: setting_key(&index, "shadow.tint_space"),
            value: EntryValue::Value(t3dd_settings::SettingType::to_value(
                &t3dd_base::ColorSpace::Named(name_key("studio_log")),
            )),
        },
        FileEdit::Set {
            section: FileSection::Values,
            key: setting_key(&index, "shadow.refresh_rate"),
            value: EntryValue::Value(SettingValue::Empty),
        },
        FileEdit::SetLimit {
            key: setting_key(&index, "shadow.atlas_size"),
            min: None,
            max: Some(SettingValue::Unsigned(4096)),
        },
        FileEdit::SetCondition {
            fact: Box::from(t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES),
            test: ConditionTest::Within {
                min: None,
                max: Some(17_179_869_184.0),
            },
        },
        FileEdit::SetCondition {
            fact: Box::from(t3dd_settings::fact_names::OS),
            test: ConditionTest::Equals(FactValue::Text(Box::from("macos"))),
        },
        // A key outside ASCII, which TOML 1.0 never leaves bare; no dot, which alone would
        // quote it.
        FileEdit::SetCondition {
            fact: Box::from("écran"),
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
    assert!(written.contains("\"écran\" = true"), "{written}");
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
    // Read back as the file of a platform: no error of syntax, the conditions and the limit
    // read; the values a platform does not give are refused by their source.
    let parsed = platform(&written, &index);
    assert!(
        parsed
            .errors
            .iter()
            .all(|error| error.code == t3dd_settings::codes::SOURCE_NOT_ALLOWED),
        "{:?}\n{written}",
        parsed.errors
    );
    assert_eq!(parsed.values.len() + parsed.errors.len(), 5);
    assert_eq!(parsed.limits.len(), 1);
    assert_eq!(parsed.conditions.len(), 3);
    // The values, read as the project's, which gives them all; its sections of a platform
    // refused by name.
    let parsed = project(&written, &index);
    assert!(
        parsed
            .errors
            .iter()
            .all(|error| error.code == t3dd_settings::codes::FILE_INVALID),
        "{:?}\n{written}",
        parsed.errors
    );
    assert_eq!(parsed.values.len(), 5);
    let label = parsed
        .values
        .iter()
        .find(|entry| entry.key == setting_key(&index, "shadow.label"))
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
        .find(|entry| entry.key == setting_key(&index, "shadow.tint"))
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
            key: setting_key(&index, "shadow.cascades"),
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
        (
            vec![String::from(
                "\"shadow.cascades\" = 3   # tuned on the demo"
            )],
            vec![String::from(
                "\"shadow.cascades\" = 5   # tuned on the demo"
            )]
        )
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

#[test]
fn every_edit_settles_its_conflicts() {
    let index = index();
    let cascades = setting_key(&index, "shadow.cascades");
    let level = setting_key(&index, "render.shadow_level");
    let conflict = |section: &str, name: &str| {
        format!(
            "\n[[merge_conflict]]\nsection = \"{section}\"\nname = \"{name}\"\nours = \"1\"\ntheirs = \"2\"\n"
        )
    };
    let base = "format = \"t3dd.settings.v1\"\n\n[values]\n\"shadow.cascades\" = 4\n\n[profiles.shadow_budget.small]\n\"shadow.cascades\" = 2\n";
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
                value: EntryValue::Value(SettingValue::Name(interned("small"))),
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
                    selector: level,
                    name: name_key("small"),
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
            t3dd_settings::fact_names::OS,
            FileEdit::SetCondition {
                fact: Box::from(t3dd_settings::fact_names::OS),
                test: ConditionTest::Equals(FactValue::Text(Box::from("linux"))),
            },
        ),
        (
            "match",
            t3dd_settings::fact_names::OS,
            FileEdit::RemoveCondition {
                fact: Box::from(t3dd_settings::fact_names::OS),
            },
        ),
        (
            "platforms",
            "order",
            FileEdit::SetOrder {
                order: vec![name_key("small")],
            },
        ),
        (
            "profiles.shadow_budget.small",
            "extends",
            FileEdit::SetProfileLinks {
                selector: level,
                name: name_key("small"),
                extends: Some(name_key("medium")),
                after: Vec::new(),
            },
        ),
        (
            "profiles.shadow_budget.small",
            "shadow.cascades",
            FileEdit::RemoveProfile {
                selector: level,
                name: name_key("small"),
            },
        ),
        // A conflict on the profile itself, under the selector: kept when one side did not
        // hold the profile as a table, or by an earlier merge.
        (
            "profiles.shadow_budget",
            "small",
            FileEdit::RemoveProfile {
                selector: level,
                name: name_key("small"),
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
fn an_inline_section_is_named_in_the_refusal() {
    let index = index();
    let text = "format = \"t3dd.settings.v1\"\nvalues = { \"shadow.cascades\" = 2 }\n";
    let refused = edit_settings_file(
        text,
        &[FileEdit::Set {
            section: FileSection::Values,
            key: setting_key(&index, "shadow.distance"),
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
            fact: Box::from(t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES),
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

#[test]
fn removing_an_inline_profile_settles_its_conflict() {
    let index = index();
    let text = r#"format = "t3dd.settings.v1"

[profiles.shadow_budget]
high = { "shadow.cascades" = 8 }

[[merge_conflict]]
section = "profiles.shadow_budget"
name = "high"
ours = "{}"
theirs = "{}"
"#;
    let edited = edit_settings_file(
        text,
        &[FileEdit::RemoveProfile {
            selector: setting_key(&index, "render.shadow_level"),
            name: name_key("high"),
        }],
        &index,
    );
    let Ok(edited) = edited else {
        panic!("the file is edited: {edited:?}");
    };
    assert!(!edited.contains("merge_conflict"), "{edited}");
    assert!(!edited.contains("high"), "{edited}");
}

/// A profile no table holds any more: its removal settles the conflicts a merge kept on it
/// under every name of its selector, the name of the setting and a former one included
/// (`docs/design/reglages.md`, amendment 48, review round 1). Fault seen failing: only the
/// conflicts under the name of the group settled.
#[test]
fn removing_a_profile_no_table_holds_settles_its_conflicts_under_every_name() {
    let index = index();
    let text = r#"format = "t3dd.settings.v1"

[[merge_conflict]]
section = "profiles.render.shadow_level"
name = "high"
ours = "{}"
theirs = "{}"

[[merge_conflict]]
section = "profiles.render.shadow_tier.high"
name = "shadow.cascades"
ours = "1"
theirs = "2"
"#;
    let edited = edit_settings_file(
        text,
        &[FileEdit::RemoveProfile {
            selector: setting_key(&index, "render.shadow_level"),
            name: name_key("high"),
        }],
        &index,
    );
    let Ok(edited) = edited else {
        panic!("the file is edited: {edited:?}");
    };
    assert!(!edited.contains("merge_conflict"), "{edited}");
}

/// A profile a table holds under the name of its group: its removal settles the conflicts kept
/// on it under the other names of its selector too (`docs/design/reglages.md`, amendment 48,
/// review round 2). Fault seen failing: only the conflicts under the table held settled.
#[test]
fn removing_a_held_profile_settles_its_conflicts_under_every_name() {
    let index = index();
    let text = r#"format = "t3dd.settings.v1"

[profiles.shadow_budget.high]
"shadow.cascades" = 8

[[merge_conflict]]
section = "profiles.render.shadow_level.high"
name = "shadow.cascades"
ours = "1"
theirs = "2"
"#;
    let edited = edit_settings_file(
        text,
        &[FileEdit::RemoveProfile {
            selector: setting_key(&index, "render.shadow_level"),
            name: name_key("high"),
        }],
        &index,
    );
    let Ok(edited) = edited else {
        panic!("the file is edited: {edited:?}");
    };
    assert!(!edited.contains("merge_conflict"), "{edited}");
    assert!(!edited.contains("high"), "{edited}");
}

/// A profile written as an array of tables is refused by an edit, and the refusal says an array
/// of tables, not a table inline (`docs/design/reglages.md`, amendment 48, conformity). Fault
/// seen failing: the message of an inline table.
#[test]
fn an_array_of_tables_is_named_in_the_refusal() {
    let index = index();
    let text = "format = \"t3dd.settings.v1\"\n\n[[profiles.shadow_budget.small]]\n\"shadow.cascades\" = 2\n";
    let refused = edit_settings_file(
        text,
        &[FileEdit::Set {
            section: FileSection::Profile {
                selector: setting_key(&index, "render.shadow_level"),
                name: name_key("small"),
            },
            key: setting_key(&index, "shadow.cascades"),
            value: EntryValue::Value(SettingValue::Unsigned(3)),
        }],
        &index,
    )
    .map_err(|error| error.to_string());
    assert!(
        refused
            .as_ref()
            .is_err_and(|message| message.contains("written as an array of tables")),
        "{refused:?}"
    );
}
