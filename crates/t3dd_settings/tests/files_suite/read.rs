//! Reading the file of the player, in JSON, and the command line (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md`
//! §3.11, §3.12, §14 lot L3); and no text, of either syntax, makes a reader panic.

use crate::common::{
    Draws, GAME_VERSION, NEWER_DEEP, bytes, effective, errors_at, index, own, player,
    player_within, registry, shallow, snapshot, written_again,
};
use t3dd_base::test_support::name_key;
use t3dd_base::{ColorSpace, Rate};
use t3dd_settings::file::{
    FileLimits, KeptEntries, KeptReason, SettingsFileError, SettingsFileFormat,
    migrate_player_file, read_command_line, settings_file_format, write_player_file,
};
use t3dd_settings::test_support::interned;
use t3dd_settings::{
    Address, EntryValue, SettingType, SettingValue, SourceSnapshot, codes, prepare_source,
};

/// A valid file of the player.
const PLAYER: &str = r#"{
  "format": "t3dd.settings.v1",
  "meta": {"game_version": "1.2.0"},
  "values": {
    "shadow.cascades": 3,
    "shadow.distance": 80.5,
    "shadow.edge_filter": "hard",
    "shadow.refresh_rate": null,
    "shadow.splits": [0.5],
    "shadow.label": "ünïcode \"quoted\"",
    "shadow.tint": [1.0, 0.5, 0.25],
    "shadow.tint_space": {"named": "studio_log"},
    "shadow.bias.sun": 9
  },
  "select": {
    "render.shadow_level": "small"
  }
}
"#;

/// The arguments of the command line `read` refused: the code of each and its rank.
fn refused_arguments(read: &t3dd_settings::file::CommandLineRead) -> Vec<(String, u32)> {
    read.errors
        .iter()
        .map(|error| (error.code.to_string(), error.argument))
        .collect()
}

#[test]
fn player_file_reads_every_form() {
    let index = index();
    let (parsed, kept) = player(PLAYER, &index);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(parsed.values.len(), 10);
    assert!(kept.entries().is_empty());
    assert_eq!(
        kept.meta(),
        [(Box::from("game_version"), Box::from("\"1.2.0\""))]
    );
    // Each value, as the registry runs it.
    let registry = registry(vec![parsed]);
    let common = Address::Common;
    for (name, value) in [
        ("shadow.cascades", SettingValue::Unsigned(3)),
        ("shadow.distance", SettingValue::Float(80.5)),
        ("shadow.edge_filter", SettingValue::Choice(0)),
        ("shadow.refresh_rate", SettingValue::Empty),
        (
            "shadow.splits",
            SettingValue::List(Box::new([SettingValue::Float(0.5)])),
        ),
        (
            "shadow.label",
            SettingValue::Text(Box::from("ünïcode \"quoted\"")),
        ),
        ("shadow.tint", SettingValue::Vector([1.0, 0.5, 0.25, 0.0])),
        (
            "shadow.tint_space",
            SettingType::to_value(&ColorSpace::Named(name_key("studio_log"))),
        ),
        ("shadow.bias.sun", SettingValue::Unsigned(9)),
        ("render.shadow_level", SettingValue::Name(interned("small"))),
    ] {
        assert_eq!(effective(&registry, name, common), value, "{name}");
    }
}

#[test]
fn player_file_error_has_line_and_column() {
    let index = index();
    let broken = "{\n  \"format\": \"t3dd.settings.v1\",\n  \"values\": {\n    \"shadow.cascades\": 3,\n  }\n}\n";
    let (parsed, _) = player(broken, &index);
    // The trailing comma: the key expected on line 5, column 3.
    assert_eq!(
        errors_at(&parsed.errors),
        [(String::from("setting.file_invalid"), 5, 3)]
    );
    assert!(parsed.values.is_empty());
    let wrong = "{\n  \"format\": \"t3dd.settings.v1\",\n  \"values\": {\n    \"shadow.cascades\": \"3\",\n    \"shadow.distance\": 2,\n    \"shadow.label\": 3,\n    \"shadow.cascdes\": 1\n  }\n}\n";
    let (parsed, _) = player(wrong, &index);
    assert_eq!(
        errors_at(&parsed.errors),
        [
            (String::from("setting.wrong_type"), 4, 24),
            (String::from("setting.wrong_type"), 6, 21),
            (String::from("setting.unknown"), 7, 5),
        ]
    );
    // An integer a float holds exactly is a float.
    assert_eq!(parsed.values.len(), 1);
}

#[test]
fn player_file_duplicate_key_refused() {
    let index = index();
    let text = "{\n  \"format\": \"t3dd.settings.v1\",\n  \"values\": {\n    \"shadow.cascades\": 3,\n    \"shadow.cascades\": 5\n  }\n}\n";
    let (parsed, _) = player(text, &index);
    assert_eq!(
        errors_at(&parsed.errors),
        [(String::from("setting.file_invalid"), 5, 5)]
    );
    assert_eq!(parsed.values.len(), 1);
    assert_eq!(
        parsed.values[0].value,
        EntryValue::Value(SettingValue::Unsigned(3))
    );
}

#[test]
fn player_file_depth_within_schema() {
    let index = index();
    // The file itself and `values` are two levels: four lists reach a limit of six.
    let limits = FileLimits {
        max_depth: 6,
        ..FileLimits::default()
    };
    let nested = |depth: usize| {
        format!(
            "{{\"format\": \"t3dd.settings.v1\", \"values\": {{\"shadow.tint\": {}1{}, \"shadow.cascades\": 2}}}}",
            "[".repeat(depth),
            "]".repeat(depth)
        )
    };
    // At the limit, the file reads: the value deeper than its setting is refused by the
    // reflection, alone, and kept; the rest applies.
    let text = nested(4);
    let (parsed, kept) = player_within(&text, &index, &limits);
    assert!(!parsed.errors.is_empty());
    assert!(
        parsed
            .errors
            .iter()
            .all(|error| error.code != codes::FILE_INVALID && error.at.line == 1),
        "{:?}",
        parsed.errors
    );
    assert_eq!(parsed.errors[0].code, codes::WRONG_TYPE);
    assert_eq!(parsed.values.len(), 1);
    assert_eq!(kept.entries().len(), 1);
    // One level past it, the reader stops at the bracket of too many.
    let text = nested(5);
    let (parsed, _) = player_within(&text, &index, &limits);
    let first_bracket = u32::try_from(text.find('[').unwrap_or_default()).unwrap_or(0) + 1;
    assert_eq!(
        errors_at(&parsed.errors),
        [(String::from("setting.file_invalid"), 1, first_bracket + 4)]
    );
    assert!(parsed.values.is_empty());
    // Whatever the text, with the limits by default: one error, no stack past them.
    let text = nested(100_000);
    let (parsed, _) = player(&text, &index);
    assert_eq!(parsed.errors.len(), 1);
    assert_eq!(parsed.errors[0].code, codes::FILE_INVALID);
    // A file past its size is refused before it is read.
    let small = FileLimits {
        max_bytes: 16,
        ..FileLimits::default()
    };
    let (parsed, _) = player_within(&nested(1), &index, &small);
    assert_eq!(parsed.errors.len(), 1);
    assert!(
        parsed.errors[0]
            .message
            .contains(t3dd_settings::commands::FileSettings::FILE_MAX_BYTES_NAME)
    );
}

#[test]
fn player_file_unknown_extension_refused() {
    let index = index();
    for path in ["user.yaml", "user", "user.txt"] {
        let refused = settings_file_format(path, 1).map_err(|error| error.code);
        assert_eq!(refused, Err(codes::FILE_FORMAT_UNKNOWN), "{path}");
    }
    assert_eq!(
        settings_file_format("user.JSON", 1),
        Ok(SettingsFileFormat::Json)
    );
    let read = read_command_line(
        &[
            "game",
            "--settings-file",
            "a.yaml",
            "--settings-file=b.json",
        ],
        &index,
        &own(),
    );
    assert_eq!(read.files.len(), 1);
    assert_eq!(read.errors.len(), 1);
    assert_eq!(read.errors[0].code, codes::FILE_FORMAT_UNKNOWN);
    assert_eq!(read.errors[0].argument, 1);
}

#[test]
fn command_line_reads_values_facts_and_files() {
    let index = index();
    let read = read_command_line(
        &[
            "--set",
            "shadow.cascades=3",
            "--set=shadow.label=hello world",
            "--set",
            "shadow.label=\"3\"",
            "--set",
            "shadow.refresh_rate=24000/1001",
            "--set",
            "shadow.atlas_size=auto",
            "--set",
            "shadow.cascades=12",
            "--set",
            "shadow.cascades=many",
            "--fact",
            "cpu.available_total=8",
            "--other",
            "--set",
            "shadow.casades=1",
            "--set",
        ],
        &index,
        &own(),
    );
    let values: Vec<_> = read
        .settings
        .iter()
        .map(|setting| {
            (
                setting.target.to_string(),
                setting.value.clone(),
                setting.argument,
            )
        })
        .collect();
    assert_eq!(
        values,
        [
            (
                String::from("shadow.cascades"),
                EntryValue::Value(SettingValue::Unsigned(3)),
                0
            ),
            (
                String::from("shadow.label"),
                EntryValue::Value(SettingValue::Text(Box::from("hello world"))),
                2
            ),
            (
                String::from("shadow.label"),
                EntryValue::Value(SettingValue::Text(Box::from("3"))),
                3
            ),
            (
                String::from("shadow.refresh_rate"),
                EntryValue::Value(SettingValue::Rate(Rate::new_const(24000, 1001))),
                5
            ),
            (String::from("shadow.atlas_size"), EntryValue::Auto, 7),
        ]
    );
    let refused = refused_arguments(&read);
    assert_eq!(
        refused,
        [
            (String::from("setting.out_of_range"), 9),
            (String::from("setting.wrong_type"), 11),
            (String::from("setting.unknown"), 16),
            (String::from("setting.argument_invalid"), 18),
        ]
    );
    assert!(read.errors[0].message.contains("1..=8"));
    assert!(read.errors[2].message.contains("shadow.cascades"));
    assert_eq!(read.facts.len(), 1);
}

#[test]
fn player_file_keeps_unapplied_entries() {
    let index = index();
    let text = r#"{
  "format": "t3dd.settings.v1",
  "meta": {"game_version": "1.0.0"},
  "values": {
    "shadow.cascade_count": 3,
    "shadow.removed_long_ago": [1,  2],
    "water.level": {"deep": true},
    "shadow.distance": 99999.0,
    "shadow.compiled": true,
    "shadow.label": "kept"
  },
  "select": {
    "render.shadow_level": "small"
  }
}
"#;
    let (parsed, kept) = player(text, &index);
    let reasons: Vec<_> = kept
        .entries()
        .iter()
        .map(|entry| (entry.name.to_string(), entry.reason))
        .collect();
    assert_eq!(
        reasons,
        [
            (String::from("shadow.removed_long_ago"), KeptReason::Unknown),
            (String::from("water.level"), KeptReason::ModuleAbsent),
            (
                String::from("shadow.distance"),
                KeptReason::Refused(codes::OUT_OF_RANGE)
            ),
            (
                String::from("shadow.compiled"),
                KeptReason::Refused(codes::BUILD_TIME)
            ),
        ]
    );
    // Written again from what was applied: every entry kept as it was written, the former
    // name kept, the order of the registry.
    let (prepared, written) = written_again(&index, parsed, &kept);
    let expected = r#"{
  "format": "t3dd.settings.v1",
  "meta": {
    "format_version": 1,
    "game_version": "1.2.0"
  },
  "values": {
    "shadow.cascade_count": 3,
    "shadow.label": "kept",
    "shadow.removed_long_ago": [1,  2],
    "water.level": {"deep": true},
    "shadow.distance": 99999.0,
    "shadow.compiled": true
  },
  "select": {
    "render.shadow_level": "small"
  }
}
"#;
    assert_eq!(written, expected);
    // The player then chooses a distance: the refused value is replaced.
    let snapshot = snapshot(
        prepared.snapshot.clone(),
        &index,
        &[("shadow.distance", SettingValue::Float(150.0))],
    );
    let mut rewritten = String::new();
    if let Err(error) = write_player_file(&index, &snapshot, &kept, GAME_VERSION, &mut rewritten) {
        panic!("the file is written: {error}");
    }
    assert!(rewritten.contains("\"shadow.distance\": 150.0"));
    assert!(!rewritten.contains("99999"));
    assert!(rewritten.contains("\"water.level\": {\"deep\": true}"));
    // What was written reads back the same.
    let (again, _) = player(&rewritten, &index);
    assert_eq!(again.values.len(), 4);
}

#[test]
fn player_file_of_a_newer_engine_is_never_written() {
    let index = index();
    let text = "{\"format\": \"t3dd.settings.v9\", \"values\": {\"shadow.cascades\": 3}}";
    let (parsed, kept) = player(text, &index);
    assert!(parsed.values.is_empty());
    assert!(kept.is_too_new());
    let mut out = String::new();
    let refused = write_player_file(
        &index,
        &SourceSnapshot::default(),
        &kept,
        GAME_VERSION,
        &mut out,
    );
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(codes::FILE_VERSION_TOO_NEW)
    );
}

/// Mutations of `valid`: letters removed, doubled, swapped for others.
fn mutations(valid: &str, draws: &mut Draws, count: usize) -> Vec<String> {
    const LETTERS: &[char] = &[
        '{', '}', '[', ']', '"', ',', ':', '=', '\\', '\n', 'e', '-', '0', '.', 'é', '€', '😀',
        '\u{0}', '\u{feff}',
    ];
    let letters: Vec<char> = valid.chars().collect();
    (0..count)
        .map(|_| {
            let mut changed = letters.clone();
            for _ in 0..=draws.below(4) {
                let at = draws.below(changed.len());
                match draws.below(3) {
                    0 => {
                        changed.remove(at.min(changed.len().saturating_sub(1)));
                    }
                    1 => changed.insert(at, LETTERS[draws.below(LETTERS.len())]),
                    _ => {
                        if let Some(letter) = changed.get_mut(at) {
                            *letter = LETTERS[draws.below(LETTERS.len())];
                        }
                    }
                }
            }
            changed.into_iter().collect()
        })
        .collect()
}

/// Bytes drawn at random, any of the 256, read as text where they are UTF-8: what is not
/// becomes the replacement character, of three bytes.
fn noise(draws: &mut Draws, count: usize) -> Vec<String> {
    (0..count)
        .map(|_| {
            let length = draws.below(64);
            let bytes: Vec<u8> = (0..length)
                .map(|_| u8::try_from(draws.below(256)).unwrap_or(b'?'))
                .collect();
            String::from_utf8_lossy(&bytes).into_owned()
        })
        .collect()
}

#[test]
fn parse_never_panics() {
    let index = index();
    let mut draws = Draws::new(0x5eed_f11e);
    let mut texts = mutations(PLAYER, &mut draws, 1_500);
    #[cfg(feature = "author-files")]
    texts.extend(mutations(crate::author_read::PROJECT, &mut draws, 1_500));
    texts.extend(noise(&mut draws, 500));
    for text in &texts {
        let lines = t3dd_base::saturated_u32(text.lines().count()) + 1;
        #[cfg(feature = "author-files")]
        {
            let author = crate::common::project(text, &index);
            for error in &author.errors {
                assert!(error.at.line <= lines, "{text:?}: {error:?}");
            }
        }
        let (parsed, kept) = player(text, &index);
        // Every error has a place within the text.
        for error in &parsed.errors {
            assert!(error.at.line <= lines, "{text:?}: {error:?}");
        }
        // What was read writes, and reads back: every value applied is applied again.
        let prepared = prepare_source(&SourceSnapshot::default(), parsed);
        let mut written = String::new();
        if write_player_file(
            &index,
            &prepared.snapshot,
            &kept,
            GAME_VERSION,
            &mut written,
        )
        .is_ok()
        {
            let (again, kept_again) = player(&written, &index);
            // What was kept is kept again, as it was, and `meta` with it.
            let entries = |kept: &KeptEntries| {
                let mut entries: Vec<_> = kept
                    .entries()
                    .iter()
                    .map(|entry| (entry.name.clone(), entry.text.clone(), entry.reason))
                    .collect();
                entries.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
                entries
            };
            assert_eq!(entries(&kept_again), entries(&kept), "{text:?}\n{written}");
            // The members of `meta` the engine does not write itself.
            let meta = |kept: &KeptEntries| {
                kept.meta()
                    .iter()
                    .filter(|(name, _)| !matches!(&**name, "format_version" | "game_version"))
                    .cloned()
                    .collect::<Vec<_>>()
            };
            assert_eq!(meta(&kept_again), meta(&kept), "{text:?}\n{written}");
            let again = prepare_source(&SourceSnapshot::default(), again);
            // The values, their places in the new text aside.
            let values = |snapshot: &SourceSnapshot| {
                snapshot
                    .values
                    .iter()
                    .map(|(key, entry)| (*key, entry.value.clone()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                values(&again.snapshot),
                values(&prepared.snapshot),
                "{text:?}\n{written}"
            );
        }
    }
}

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
    // A file of a newer engine, deep but within the limits: its format refuses it. Past the
    // limits, see `review2_player`.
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
    let (_, written) = written_again(&index, parsed, &kept);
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
    let (_, written) = written_again(&index, parsed, &kept);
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
    assert_eq!(
        &**message,
        "`setting.max_text_bytes` takes no value from the user: it comes from project"
    );
    // A setting of the build: why, and how it changes.
    let message = &parsed.errors[1].message;
    assert_eq!(parsed.errors[1].code, codes::BUILD_TIME);
    assert!(message.contains("shadow.compiled"), "{message}");
    assert!(message.contains("configuration of the build"), "{message}");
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

/// A file of a newer engine this one cannot parse.
const NEWER_UNREADABLE: &str = "{\"format\": \"t3dd.settings.v9\", \"values\": {,}}";

/// A file of this engine, unreadable, that names a newer format below its root only.
const NESTED_NEWER: &str = "{\"format\": \"t3dd.settings.v1\", \"meta\": {\"format\": \"t3dd.settings.v9\"}, \"values\": {,}}";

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

#[test]
fn the_file_of_the_player_writes_its_meta() {
    let index = index();
    // A file the engine makes: the version of the format and that of the game.
    let (parsed, kept) = player("{\"format\": \"t3dd.settings.v1\"}", &index);
    let (_, written) = written_again(&index, parsed, &kept);
    assert!(
        written.contains(
            "\"meta\": {\n    \"format_version\": 1,\n    \"game_version\": \"1.2.0\"\n  }"
        ),
        "{written}"
    );
    // A file of an older game: its version brought up, the other members kept.
    let text = "{\"format\": \"t3dd.settings.v1\", \"meta\": {\"game_version\": \"1.0.0\", \"editor\": {\"x\": 1}}}";
    let (parsed, kept) = player(text, &index);
    let (_, written) = written_again(&index, parsed, &kept);
    assert!(
        written.contains(
            "\"meta\": {\n    \"format_version\": 1,\n    \"game_version\": \"1.2.0\",\n    \"editor\": {\"x\": 1}\n  }"
        ),
        "{written}"
    );
    assert!(!written.contains("1.0.0"), "{written}");
}

#[test]
fn what_the_file_of_the_player_cannot_apply_is_never_lost() {
    let index = index();
    // A `values` that is no object: said, and written back as it was.
    let text = "{\"format\": \"t3dd.settings.v1\", \"values\": 3, \"select\": {}}";
    let (parsed, kept) = player(text, &index);
    assert_eq!(parsed.errors[0].code, codes::FILE_INVALID);
    let (_, written) = written_again(&index, parsed, &kept);
    assert!(written.contains("\"values\": 3"), "{written}");
    // A name an older build did not know, kept; the player then sets it: written once.
    let older = crate::common::index_without_access();
    let text = "{\"format\": \"t3dd.settings.v1\", \"values\": {\"ui_access.text_scale\": 1.5}}";
    let (_, kept) = t3dd_settings::file::parse_player_file(
        text,
        crate::common::origin(t3dd_settings::FileLayer::User, "user:settings.json", text),
        &older,
        &own(),
        &FileLimits::default(),
    );
    assert_eq!(kept.entries()[0].reason, KeptReason::Unknown);
    let source = snapshot(
        SourceSnapshot::default(),
        &index,
        &[("ui_access.text_scale", SettingValue::Float(2.0))],
    );
    let mut written = String::new();
    if let Err(error) = write_player_file(&index, &source, &kept, GAME_VERSION, &mut written) {
        panic!("the file is written: {error}");
    }
    assert_eq!(
        written.matches("ui_access.text_scale").count(),
        1,
        "{written}"
    );
    assert!(
        written.contains("\"ui_access.text_scale\": 2.0"),
        "{written}"
    );
    // A float that is not finite: JSON has no form for it, the file is not written.
    for number in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
        let source = snapshot(
            SourceSnapshot::default(),
            &index,
            &[("shadow.distance", SettingValue::Float(number))],
        );
        let mut written = String::new();
        let refused = write_player_file(
            &index,
            &source,
            &KeptEntries::default(),
            GAME_VERSION,
            &mut written,
        );
        assert_eq!(
            refused,
            Err(SettingsFileError::Value {
                name: Box::from("shadow.distance")
            }),
            "{number}: {written}"
        );
    }
}

#[test]
fn a_wrong_argument_has_its_own_code() {
    let index = index();
    let read = read_command_line(
        &[
            "--set",
            "shadow.cascades",
            "--set",
            "water.level=3",
            "--set",
            "shadow.label=\u{feff}abc",
            "--set",
            "shadow.cascades=\u{feff}3",
            "--fact",
        ],
        &index,
        &own(),
    );
    let refused = refused_arguments(&read);
    assert_eq!(
        refused,
        [
            (String::from("setting.argument_invalid"), 0),
            (String::from("command.module_absent"), 2),
            (String::from("setting.argument_invalid"), 4),
            (String::from("setting.argument_invalid"), 6),
            (String::from("setting.argument_invalid"), 8),
        ]
    );
    assert!(read.errors[2].message.contains("byte-order mark"));
    assert!(read.settings.is_empty());
}
