//! Reading the files of the author, in TOML (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.11): every form
//! of a value, one error per wrong entry with its line and column, unknown names, platforms.

use crate::common::{effective, errors_at, index, origin, own, platform, project, registry};
use t3dd_base::test_support::name_key;
use t3dd_base::{ColorSpace, Rate};
use t3dd_settings::file::parse_settings_file;
use t3dd_settings::test_support::setting_key;
use t3dd_settings::{
    Address, ConditionTest, EntryValue, FactValue, FileCondition, FileLayer, FileLimit,
    FilePosition, SettingValue, codes,
};

/// A file of the project that sets every form a setting takes.
pub const PROJECT: &str = r#"format = "t3dd.settings.v1"
# The shadows of the demo.

[values]
"shadow.atlas_size" = "auto"
"shadow.cascades" = 3            # three are enough
"shadow.distance" = 120.5
"shadow.edge_filter" = "contact"
"shadow.refresh_rate" = "24000/1001"
"shadow.splits" = [0.25, 0.5]
"shadow.label" = "main atlas"
"shadow.tint" = [0.25, 0.5, 1.0]
"shadow.tint_space" = { named = "studio_log" }
"shadow.bias.spot" = 7

[select]
"render.shadow_level" = "small"

[profiles.shadow_budget.small]
"shadow.cascades" = 2
"shadow.distance" = 60.0
"shadow.bias.sun" = 5

[profiles.shadow_budget.medium]
"shadow.cascades" = 4
"#;

#[test]
fn author_file_reads_every_form() {
    let index = index();
    let parsed = project(PROJECT, &index);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(parsed.values.len(), 11);
    assert_eq!(parsed.profiles.len(), 2);
    let atlas = setting_key(&index, "shadow.atlas_size");
    assert!(
        parsed
            .values
            .iter()
            .any(|entry| entry.key == atlas && entry.value == EntryValue::Auto)
    );
    let cascades = parsed
        .values
        .iter()
        .find(|entry| entry.key == setting_key(&index, "shadow.cascades"));
    assert_eq!(
        cascades.map(|entry| entry.at),
        Some(FilePosition { line: 6, column: 1 })
    );
    let registry = registry(vec![parsed]);
    let common = Address::Common;
    // The profile chosen in the same source lies under its values: the value written wins.
    assert_eq!(
        effective(&registry, "shadow.cascades", common),
        SettingValue::Unsigned(3)
    );
    assert_eq!(
        effective(&registry, "shadow.distance", common),
        SettingValue::Float(120.5)
    );
    assert_eq!(
        effective(&registry, "shadow.refresh_rate", common),
        SettingValue::Rate(Rate::new_const(24000, 1001))
    );
    assert_eq!(
        effective(&registry, "shadow.edge_filter", common),
        SettingValue::Choice(2)
    );
    assert_eq!(
        effective(&registry, "shadow.label", common),
        SettingValue::Text(Box::from("main atlas"))
    );
    assert_eq!(
        effective(&registry, "shadow.tint", common),
        SettingValue::Vector([0.25, 0.5, 1.0, 0.0])
    );
    assert_eq!(
        effective(&registry, "shadow.bias.spot", common),
        SettingValue::Unsigned(7)
    );
    assert_eq!(
        effective(&registry, "shadow.splits", common),
        SettingValue::List(Box::new([
            SettingValue::Float(0.25),
            SettingValue::Float(0.5)
        ]))
    );
    // The profile chosen gives what `[values]` does not set.
    assert_eq!(
        effective(&registry, "shadow.bias.sun", common),
        SettingValue::Unsigned(5)
    );
    assert_eq!(
        effective(&registry, "shadow.tint_space", common),
        t3dd_settings::SettingType::to_value(&ColorSpace::Named(name_key("studio_log")))
    );
}

#[test]
fn reader_error_has_line_and_column() {
    let text = r#"format = "t3dd.settings.v1"
[values]
"shadow.cascades" = "abc"
"shadow.distance" = true
"shadow.label" = 3
"shadow.splits" = [0.5, 2.0]
"shadow.edge_filter" = "On"
"shadow.refresh_rate" = 2.5
"shadow.atlas_size" = 1024
"#;
    let index = index();
    let parsed = project(text, &index);
    // One error per wrong entry, each at its value; the file read to its end.
    assert_eq!(
        errors_at(&parsed.errors),
        [
            (String::from("setting.wrong_type"), 3, 21),
            (String::from("setting.wrong_type"), 4, 21),
            (String::from("setting.wrong_type"), 5, 18),
            (String::from("setting.out_of_range"), 6, 25),
            (String::from("setting.not_in_choices"), 7, 24),
            (String::from("setting.wrong_type"), 8, 25),
        ]
    );
    for error in &parsed.errors {
        assert!(!error.message.is_empty());
    }
    let range = parsed
        .errors
        .iter()
        .find(|error| error.code == codes::OUT_OF_RANGE)
        .map(|error| error.message.to_string());
    assert!(
        range
            .as_ref()
            .is_some_and(|message| message.contains("admitted: 0..=1")),
        "{range:?}"
    );
    assert_eq!(parsed.values.len(), 1);
    // A text that is not TOML: one error, at its place.
    let broken = "format = \"t3dd.settings.v1\"\n[values\n";
    let parsed = project(broken, &index);
    assert_eq!(parsed.errors.len(), 1);
    assert_eq!(parsed.errors[0].code, codes::FILE_INVALID);
    assert_eq!(parsed.errors[0].at.line, 2);
}

#[test]
fn unknown_name_in_file_reported_with_line() {
    let text = r#"format = "t3dd.settings.v1"
[values]
"shadow.cascdes" = 2
"water.level" = 3
"shadow.distance" = 80.0
"#;
    let index = index();
    let parsed = project(text, &index);
    assert_eq!(
        errors_at(&parsed.errors),
        [(String::from("setting.unknown"), 3, 1)]
    );
    assert!(parsed.errors[0].message.contains("shadow.cascades"));
    // The domain of a module the project does not take: kept, not applied.
    assert_eq!(parsed.kept.len(), 1);
    assert_eq!(&*parsed.kept[0].name, "water.level");
    assert_eq!(parsed.kept[0].at, FilePosition { line: 4, column: 1 });
    assert_eq!(parsed.values.len(), 1);
    // A file of a newer engine is not read.
    let newer = "format = \"t3dd.settings.v2\"\n[values]\n\"shadow.cascades\" = 2\n";
    let parsed = project(newer, &index);
    assert!(parsed.values.is_empty());
    assert_eq!(parsed.errors[0].code, codes::FILE_VERSION_TOO_NEW);
    // A section the layer does not hold.
    let session = "format = \"t3dd.settings.v1\"\n[platforms]\norder = []\n";
    let parsed = parse_settings_file(
        session,
        origin(FileLayer::Session, "session.toml", session),
        &index,
        &own(),
    );
    assert_eq!(
        errors_at(&parsed.errors),
        [(String::from("setting.file_invalid"), 2, 2)]
    );
}

#[test]
fn platform_file_reads_conditions_and_limits() {
    let text = r#"format = "t3dd.settings.v1"

[match]
os = "macos"
"memory.allowed_bytes" = { max = 17179869184 }

[values]
"shadow.cascades" = 3

[limits]
"shadow.atlas_size" = { max = 4096 }
"shadow.cascades" = { min = 2, max = 9 }
"#;
    let index = index();
    let parsed = platform(text, &index);
    assert_eq!(
        parsed.conditions,
        [
            FileCondition {
                fact: Box::from(t3dd_settings::fact_names::OS),
                test: ConditionTest::Equals(FactValue::Text(Box::from("macos"))),
                at: FilePosition { line: 4, column: 1 },
            },
            FileCondition {
                fact: Box::from(t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES),
                test: ConditionTest::Within {
                    min: None,
                    max: Some(17_179_869_184.0),
                },
                at: FilePosition { line: 5, column: 1 },
            },
        ]
    );
    // A limit beyond the bounds of its setting is refused at its place, and whole: never half
    // applied.
    assert_eq!(
        parsed.limits,
        [FileLimit {
            key: setting_key(&index, "shadow.atlas_size"),
            min: None,
            max: Some(SettingValue::Unsigned(4096)),
            at: FilePosition {
                line: 11,
                column: 1
            },
        }]
    );
    assert_eq!(
        errors_at(&parsed.errors),
        [(String::from("setting.out_of_range"), 12, 38)]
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
fn an_author_file_refuses_by_build_then_by_source() {
    let index = index();
    // The same refusals for both files: by the build on line 4, by the source on line 5.
    let expected = [
        (String::from("setting.build_time"), 4, 1),
        (String::from("setting.source_not_allowed"), 5, 1),
    ];
    // The project: a setting of the build, and one of the player only.
    let text = "format = \"t3dd.settings.v1\"\n\n[values]\n\"shadow.compiled\" = true\n\"ui_access.text_scale\" = 2.0\n\"shadow.cascades\" = 3\n";
    let parsed = project(text, &index);
    assert_eq!(errors_at(&parsed.errors), &expected);
    assert_eq!(
        &*parsed.errors[0].message,
        "`shadow.compiled` is fixed by the build (a test of a setting of the build): it changes through the configuration of the build, never in a file"
    );
    assert_eq!(
        &*parsed.errors[1].message,
        "`ui_access.text_scale` takes no value from the project: it comes from user, session"
    );
    assert_eq!(parsed.values.len(), 1);
    // A `--settings-file x.toml`, of the session.
    let text = "format = \"t3dd.settings.v1\"\n\n[values]\n\"shadow.compiled\" = true\n\"shadow.label\" = \"x\"\n\"ui_access.text_scale\" = 2.0\n";
    let parsed = parse_settings_file(
        text,
        origin(FileLayer::Session, "x.toml", text),
        &index,
        &own(),
    );
    assert_eq!(errors_at(&parsed.errors), &expected);
    assert_eq!(
        &*parsed.errors[1].message,
        "`shadow.label` takes no value from the session: it comes from all_projects, project, user"
    );
    assert_eq!(parsed.values.len(), 1);
}

#[test]
fn an_integer_fact_is_within_two_to_the_53_on_both_sides() {
    let index = index();
    let text = "format = \"t3dd.settings.v1\"\n\n[match]\n\"cpu.a\" = 9007199254740992\n\"cpu.b\" = -9007199254740992\n\"cpu.c\" = 9007199254740993\n\"cpu.d\" = -9007199254740993\n\"cpu.e\" = -3\n";
    let parsed = platform(text, &index);
    assert_eq!(
        errors_at(&parsed.errors),
        [
            (String::from("setting.out_of_range"), 6, 11),
            (String::from("setting.out_of_range"), 7, 11),
        ]
    );
    let tests: Vec<(&str, ConditionTest)> = parsed
        .conditions
        .iter()
        .map(|condition| (&*condition.fact, condition.test.clone()))
        .collect();
    assert_eq!(
        tests,
        [
            ("cpu.a", ConditionTest::Equals(FactValue::Unsigned(1 << 53))),
            (
                "cpu.b",
                ConditionTest::Equals(FactValue::Float(-9_007_199_254_740_992.0))
            ),
            ("cpu.e", ConditionTest::Equals(FactValue::Float(-3.0))),
        ]
    );
    // The same bounds on the command line.
    let read = t3dd_settings::file::read_command_line(
        &[
            "--fact",
            "cpu.a=9007199254740992",
            "--fact",
            "cpu.b=-9007199254740992",
            "--fact",
            "cpu.c=9007199254740993",
            "--fact",
            "cpu.d=-9007199254740993",
        ],
        &index,
        &own(),
    );
    assert_eq!(
        read.facts,
        [
            (Box::from("cpu.a"), FactValue::Unsigned(1 << 53)),
            (
                Box::from("cpu.b"),
                FactValue::Float(-9_007_199_254_740_992.0)
            ),
        ]
    );
    let refused: Vec<_> = read
        .errors
        .iter()
        .map(|error| (error.code, error.argument))
        .collect();
    assert_eq!(
        refused,
        [(codes::OUT_OF_RANGE, 4), (codes::OUT_OF_RANGE, 6)]
    );
}

#[test]
fn an_author_file_of_a_newer_engine_stays_newer_unread() {
    let index = index();
    // A syntax this engine does not read, from a newer one.
    let text = "format = \"t3dd.settings.v9\"\n[values\n";
    let parsed = project(text, &index);
    assert_eq!(parsed.errors.len(), 1);
    assert_eq!(parsed.errors[0].code, codes::FILE_VERSION_TOO_NEW);
    let edited = t3dd_settings::file::edit_settings_file(text, &[], &index);
    assert_eq!(
        edited,
        Err(t3dd_settings::file::SettingsFileError::VersionTooNew)
    );
    // A byte-order mark is no column of the first line.
    let parsed = project("\u{feff}format = 3\n", &index);
    assert_eq!(
        errors_at(&parsed.errors),
        [(String::from("setting.file_invalid"), 1, 10)]
    );
}
