//! Reading the file of the player, in JSON, and the command line (`docs/design/reglages.md`
//! §3.11, §3.12, §14 lot L3); and no text, of either syntax, makes a reader panic.

use crate::common::{Draws, errors_at, index, origin, own, setting};
use t3dd_base::Rate;
use t3dd_settings::file::{
    KeptReason, SettingsFileFormat, parse_player_file, read_command_line, settings_file_format,
    write_player_file,
};
use t3dd_settings::{EntryValue, FileLayer, SettingValue, SourceSnapshot, codes, prepare_source};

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

#[test]
fn player_file_reads_every_form() {
    let index = index();
    let (parsed, kept) = parse_player_file(
        PLAYER,
        origin(FileLayer::User, "user:settings.json", PLAYER),
        &index,
        &own(),
    );
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(parsed.values.len(), 10);
    assert!(kept.entries().is_empty());
    assert_eq!(kept.meta(), Some("{\"game_version\": \"1.2.0\"}"));
    let refresh = setting(&index, "shadow.refresh_rate");
    assert!(
        parsed
            .values
            .iter()
            .any(|entry| entry.key == refresh
                && entry.value == EntryValue::Value(SettingValue::Empty))
    );
}

#[test]
fn player_file_error_has_line_and_column() {
    let index = index();
    let broken = "{\n  \"format\": \"t3dd.settings.v1\",\n  \"values\": {\n    \"shadow.cascades\": 3,\n  }\n}\n";
    let (parsed, _) = parse_player_file(
        broken,
        origin(FileLayer::User, "user:settings.json", broken),
        &index,
        &own(),
    );
    // The trailing comma: the key expected on line 5, column 3.
    assert_eq!(
        errors_at(&parsed.errors),
        [(String::from("setting.file_invalid"), 5, 3)]
    );
    assert!(parsed.values.is_empty());
    let wrong = "{\n  \"format\": \"t3dd.settings.v1\",\n  \"values\": {\n    \"shadow.cascades\": \"3\",\n    \"shadow.distance\": 2,\n    \"shadow.label\": 3,\n    \"shadow.cascdes\": 1\n  }\n}\n";
    let (parsed, _) = parse_player_file(
        wrong,
        origin(FileLayer::User, "user:settings.json", wrong),
        &index,
        &own(),
    );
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
    let (parsed, _) = parse_player_file(
        text,
        origin(FileLayer::User, "user:settings.json", text),
        &index,
        &own(),
    );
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
    // The deepest form a setting of these sets holds reads.
    let (parsed, _) = parse_player_file(
        PLAYER,
        origin(FileLayer::User, "user:settings.json", PLAYER),
        &index,
        &own(),
    );
    assert!(parsed.errors.is_empty());
    // Past it, whatever the text, the reader stops at the first bracket too deep.
    for depth in [8, 64, 100_000] {
        let text = format!(
            "{{\"format\": \"t3dd.settings.v1\", \"values\": {{\"shadow.tint\": {}{}}}}}",
            "[".repeat(depth),
            "]".repeat(depth)
        );
        let (parsed, _) = parse_player_file(
            &text,
            origin(FileLayer::User, "user:settings.json", &text),
            &index,
            &own(),
        );
        assert_eq!(parsed.errors.len(), 1, "{depth}");
        assert_eq!(parsed.errors[0].code, codes::FILE_INVALID);
        let first_bracket = u32::try_from(text.find('[').unwrap_or_default()).unwrap_or(0) + 1;
        let column = parsed.errors[0].at.column;
        assert!(
            column > first_bracket && column < first_bracket + 6,
            "{column}"
        );
        assert!(parsed.values.is_empty());
    }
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
    let refused: Vec<_> = read
        .errors
        .iter()
        .map(|error| (error.code.to_string(), error.argument))
        .collect();
    assert_eq!(
        refused,
        [
            (String::from("setting.out_of_range"), 9),
            (String::from("setting.wrong_type"), 11),
            (String::from("setting.unknown"), 16),
            (String::from("setting.file_invalid"), 18),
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
    let (parsed, kept) = parse_player_file(
        text,
        origin(FileLayer::User, "user:settings.json", text),
        &index,
        &own(),
    );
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
                KeptReason::Refused(codes::SOURCE_NOT_ALLOWED)
            ),
        ]
    );
    // Written again from what was applied: every entry kept as it was written, the former
    // name kept, the order of the registry.
    let prepared = prepare_source(&SourceSnapshot::default(), parsed);
    let mut written = String::new();
    if let Err(error) = write_player_file(&index, &prepared.snapshot, &kept, &mut written) {
        panic!("the file is written: {error}");
    }
    let expected = r#"{
  "format": "t3dd.settings.v1",
  "meta": {"game_version": "1.0.0"},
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
    let mut snapshot = prepared.snapshot.clone();
    let distance = setting(&index, "shadow.distance");
    snapshot.values.push((
        distance,
        t3dd_settings::SourceEntry {
            value: EntryValue::Value(SettingValue::Float(150.0)),
            origin: t3dd_settings::ValueOrigin::Code,
        },
    ));
    snapshot.values.sort_by_key(|(key, _)| *key);
    let mut rewritten = String::new();
    if let Err(error) = write_player_file(&index, &snapshot, &kept, &mut rewritten) {
        panic!("the file is written: {error}");
    }
    assert!(rewritten.contains("\"shadow.distance\": 150.0"));
    assert!(!rewritten.contains("99999"));
    assert!(rewritten.contains("\"water.level\": {\"deep\": true}"));
    // What was written reads back the same.
    let (again, _) = parse_player_file(
        &rewritten,
        origin(FileLayer::User, "user:settings.json", &rewritten),
        &index,
        &own(),
    );
    assert_eq!(again.values.len(), 4);
}

#[test]
fn player_file_of_a_newer_engine_is_never_written() {
    let index = index();
    let text = "{\"format\": \"t3dd.settings.v9\", \"values\": {\"shadow.cascades\": 3}}";
    let (parsed, kept) = parse_player_file(
        text,
        origin(FileLayer::User, "user:settings.json", text),
        &index,
        &own(),
    );
    assert!(parsed.values.is_empty());
    assert!(kept.is_too_new());
    let mut out = String::new();
    let refused = write_player_file(&index, &SourceSnapshot::default(), &kept, &mut out);
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(codes::FILE_VERSION_TOO_NEW)
    );
}

/// Mutations of `valid`: letters removed, doubled, swapped for others.
fn mutations(valid: &str, draws: &mut Draws, count: usize) -> Vec<String> {
    const LETTERS: &[char] = &[
        '{', '}', '[', ']', '"', ',', ':', '=', '\\', '\n', 'e', '-', '0', '.', 'é', '\u{0}',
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

/// Bytes drawn at random, read as text where they are UTF-8.
fn noise(draws: &mut Draws, count: usize) -> Vec<String> {
    (0..count)
        .map(|_| {
            let length = draws.below(64);
            let bytes: Vec<u8> = (0..length)
                .map(|_| u8::try_from(draws.below(128)).unwrap_or(b'?'))
                .collect();
            String::from_utf8_lossy(&bytes).into_owned()
        })
        .collect()
}

#[test]
fn parse_never_panics() {
    let index = index();
    let own = own();
    let mut draws = Draws::new(0x5eed_f11e);
    let mut texts = mutations(PLAYER, &mut draws, 1_500);
    #[cfg(feature = "author-files")]
    texts.extend(mutations(crate::author_read::PROJECT, &mut draws, 1_500));
    texts.extend(noise(&mut draws, 500));
    for text in &texts {
        let lines = u32::try_from(text.lines().count()).unwrap_or(u32::MAX) + 1;
        #[cfg(feature = "author-files")]
        {
            let author = t3dd_settings::file::parse_settings_file(
                text,
                origin(FileLayer::Project, "settings/project.toml", text),
                &index,
                &own,
            );
            for error in &author.errors {
                assert!(error.at.line <= lines, "{text:?}: {error:?}");
            }
        }
        let (player, kept) = parse_player_file(
            text,
            origin(FileLayer::User, "user:settings.json", text),
            &index,
            &own,
        );
        // Every error has a place within the text.
        for error in &player.errors {
            assert!(error.at.line <= lines, "{text:?}: {error:?}");
        }
        // What was read writes, and reads back.
        let prepared = prepare_source(&SourceSnapshot::default(), player);
        let mut written = String::new();
        if write_player_file(&index, &prepared.snapshot, &kept, &mut written).is_ok() {
            let _ = parse_player_file(
                &written,
                origin(FileLayer::User, "user:settings.json", &written),
                &index,
                &own,
            );
        }
    }
}
