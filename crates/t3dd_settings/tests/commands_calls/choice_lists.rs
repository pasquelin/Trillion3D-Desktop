//! A list of choices, a list of known color spaces and a choice that may be absent, written by
//! the commands by name (`docs/design/reglages.md` §3.3, amendment 25): `setting.set` writes
//! them and reads them back, refuses a name that is no choice at its item, and an export of
//! them imports back. A file of the project read again that raises the cap of every list keeps
//! its long list.

use serde_json::json;
#[cfg(feature = "author-files")]
use t3dd_base::TrackId;
use t3dd_base::test_support::Outcome;
use t3dd_command::{Envelope, Status, StoragePath, StorageRoot};
use t3dd_settings::codes;
use t3dd_settings::commands::forms::{ExportResult, GetResult, ImportResult};

use crate::host::{Host, Start};

/// The list of choices.
const CHOICES: &str = "pick.choices";
/// The list of known color spaces.
const SPACES: &str = "pick.spaces";
/// The choice that may be absent.
const FIRST: &str = "pick.first";
/// A list of texts without a length of its own.
#[cfg(feature = "author-files")]
const NOTES: &str = "pick.notes";

/// A host that declares the lists of choices.
fn host() -> Host {
    Host::new(Start {
        choices: true,
        ..Start::default()
    })
}

/// `setting.set` of `name` to `value`, written as on the command line.
fn set(host: &mut Host, name: &str, value: &str) -> Envelope {
    host.run(
        t3dd_settings::commands::commands::SetCommand::NAME,
        &json!({ "name": name, "value": value }).to_string(),
    )
}

/// The value and the position of `name`, as `setting.get` reads them back.
fn state(host: &mut Host, name: &str) -> Result<(String, String), String> {
    let envelope = host.run(
        t3dd_settings::commands::commands::GetCommand::NAME,
        &json!({ "names": [name] }).to_string(),
    );
    let read = envelope
        .result_as::<GetResult>()
        .ok_or(format!("the states: {envelope:?}"))?;
    read.states
        .iter()
        .find(|state| state.name == name)
        .map(|state| (state.value.clone(), state.position.clone()))
        .ok_or(format!("the state of {name}: {read:?}"))
}

/// The pair `value` given by the session.
fn from_session(value: &str) -> (String, String) {
    (String::from(value), String::from("session"))
}

#[test]
fn a_list_of_choices_is_written_by_setting_set_and_read_back() -> Outcome {
    let mut host = host();
    let written = set(&mut host, CHOICES, r#"["beta","gamma"]"#);
    assert_eq!(written.status, Status::Done, "{written:?}");
    assert_eq!(
        state(&mut host, CHOICES)?,
        from_session(r#"["beta", "gamma"]"#)
    );
    // Emptied, then one choice again.
    let written = set(&mut host, CHOICES, "[]");
    assert_eq!(written.status, Status::Done, "{written:?}");
    assert_eq!(state(&mut host, CHOICES)?, from_session("[]"));
    let written = set(&mut host, CHOICES, r#"["alpha"]"#);
    assert_eq!(written.status, Status::Done, "{written:?}");
    assert_eq!(state(&mut host, CHOICES)?, from_session(r#"["alpha"]"#));
    // A list of known color spaces, by their names.
    let written = set(&mut host, SPACES, r#"["srgb","acescg"]"#);
    assert_eq!(written.status, Status::Done, "{written:?}");
    assert_eq!(
        state(&mut host, SPACES)?,
        from_session(r#"["srgb", "acescg"]"#)
    );
    Ok(())
}

#[test]
fn an_unknown_choice_in_a_list_is_refused_by_its_name() -> Outcome {
    let mut host = host();
    let written = set(&mut host, CHOICES, r#"["alpha"]"#);
    assert_eq!(written.status, Status::Done, "{written:?}");
    let refused = set(&mut host, CHOICES, r#"["beta","nope"]"#);
    assert_eq!(
        refused.error_code(),
        Some(codes::NOT_IN_CHOICES),
        "{refused:?}"
    );
    // The message names the item, as the refusal of a choice alone does.
    let message = refused.error.as_ref().map(ToString::to_string);
    assert!(
        message
            .as_deref()
            .is_some_and(|message| message.contains("/1")),
        "{message:?}"
    );
    // The value before stays.
    assert_eq!(state(&mut host, CHOICES)?, from_session(r#"["alpha"]"#));
    Ok(())
}

#[test]
fn an_empty_optional_choice_takes_a_name_by_setting_set() -> Outcome {
    let mut host = host();
    assert_eq!(state(&mut host, FIRST)?.0, "null");
    let written = set(&mut host, FIRST, "\"beta\"");
    assert_eq!(written.status, Status::Done, "{written:?}");
    assert_eq!(state(&mut host, FIRST)?, from_session("\"beta\""));
    // A full one changes its choice.
    let written = set(&mut host, FIRST, "\"gamma\"");
    assert_eq!(written.status, Status::Done, "{written:?}");
    assert_eq!(state(&mut host, FIRST)?, from_session("\"gamma\""));
    Ok(())
}

#[test]
fn a_list_of_choices_exports_and_imports_back() -> Outcome {
    let mut host = host();
    for (name, value) in [
        (CHOICES, r#"["gamma","alpha"]"#),
        (SPACES, r#"["acescg"]"#),
        (FIRST, "\"alpha\""),
    ] {
        let written = set(&mut host, name, value);
        assert_eq!(written.status, Status::Done, "{written:?}");
    }
    let before = [
        state(&mut host, CHOICES)?,
        state(&mut host, SPACES)?,
        state(&mut host, FIRST)?,
    ];
    // The values the export gives, imported back after a clear.
    let exported = host.run(
        t3dd_settings::commands::commands::ExportCommand::NAME,
        r#"{"include":"explicit"}"#,
    );
    let values: Vec<_> = exported
        .result_as::<ExportResult>()
        .ok_or("the values")?
        .values
        .iter()
        .filter(|value| value.name.starts_with("pick."))
        .map(|value| json!({ "name": value.name, "value": value.value }))
        .collect();
    assert_eq!(values.len(), 3, "{values:?}");
    let cleared = host.run(
        t3dd_settings::commands::commands::ClearCommand::NAME,
        r#"{"all":true}"#,
    );
    assert_eq!(cleared.status, Status::Done, "{cleared:?}");
    assert_eq!(state(&mut host, CHOICES)?.0, "[]");
    let imported = host.run(
        t3dd_settings::commands::commands::ImportCommand::NAME,
        &json!({ "values": values }).to_string(),
    );
    assert_eq!(imported.status, Status::Done, "{imported:?}");
    let result = imported
        .result_as::<ImportResult>()
        .ok_or("what was posed")?;
    assert!(result.refused.is_empty(), "{result:?}");
    let after = [
        state(&mut host, CHOICES)?,
        state(&mut host, SPACES)?,
        state(&mut host, FIRST)?,
    ];
    assert_eq!(after, before);
    // The same through a file the export writes, in the form of the player's file.
    let written = host.run(
        t3dd_settings::commands::commands::ExportCommand::NAME,
        r#"{"path":"project:exports/choices.json","include":"explicit"}"#,
    );
    assert_eq!(written.status, Status::Done, "{written:?}");
    let path = StoragePath::new(StorageRoot::Project, "exports/choices.json").ok_or("a path")?;
    let text = host.file(&path).ok_or("the export")?;
    assert!(text.contains("\"pick.choices\""), "{text}");
    let cleared = host.run(
        t3dd_settings::commands::commands::ClearCommand::NAME,
        r#"{"all":true}"#,
    );
    assert_eq!(cleared.status, Status::Done, "{cleared:?}");
    let imported = host.run(
        t3dd_settings::commands::commands::ImportCommand::NAME,
        r#"{"path":"project:exports/choices.json"}"#,
    );
    assert_eq!(imported.status, Status::Done, "{imported:?}");
    let result = imported
        .result_as::<ImportResult>()
        .ok_or("what was posed")?;
    assert!(result.refused.is_empty(), "{result:?}");
    let again = [
        state(&mut host, CHOICES)?,
        state(&mut host, SPACES)?,
        state(&mut host, FIRST)?,
    ];
    assert_eq!(again, before);
    Ok(())
}

/// The file of the project that raises the cap of every list to `cap`, after a list of
/// `count` notes.
#[cfg(feature = "author-files")]
fn raising_project(count: usize, cap: u32) -> String {
    format!(
        "format = \"t3dd.settings.v1\"\n\n[values]\n\"pick.notes\" = [{}]\n\"setting.max_list_items\" = {cap}\n",
        vec!["\"n\""; count].join(", ")
    )
}

#[cfg(feature = "author-files")]
#[test]
fn file_check_reports_a_list_past_the_cap_it_would_have() -> Outcome {
    use crate::host::project_path;
    use t3dd_settings::PROJECT_FILE;
    use t3dd_settings::commands::forms::{CheckResult, DiffResult};

    let mut host = Host::new(Start {
        project: Some("format = \"t3dd.settings.v1\"\n"),
        choices: true,
        ..Start::default()
    });
    // A file of the project without an entry of the cap, read at the most the cap admits, holds
    // a list past the cap it would have: the default.
    let text = format!(
        "format = \"t3dd.settings.v1\"\n\n[values]\n\"pick.notes\" = [{}]\n",
        vec!["\"n\""; 1_500].join(", ")
    );
    host.put(&project_path(PROJECT_FILE), &text);
    let file = format!("project:{PROJECT_FILE}");
    let check = host.run(
        t3dd_settings::commands::commands::FileCheckCommand::NAME,
        &json!({ "path": file }).to_string(),
    );
    let findings = &check
        .result_as::<CheckResult>()
        .ok_or(format!("the findings: {check:?}"))?
        .findings;
    let found: Vec<_> = findings
        .iter()
        .map(|finding| (finding.code.as_str(), finding.line))
        .collect();
    assert_eq!(found, [("setting.list_too_long", 4)], "{findings:?}");
    assert!(
        findings[0]
            .message
            .contains("a list past 1024 items (setting.max_list_items)"),
        "{findings:?}"
    );
    // Compared, the list is an entry refused under the same code, in no side.
    let diff = host.run(
        t3dd_settings::commands::commands::DiffCommand::NAME,
        &json!({ "a": { "file": file }, "b": { "source": "session" } }).to_string(),
    );
    let diff = diff
        .result_as::<DiffResult>()
        .ok_or(format!("the differences: {diff:?}"))?;
    let refused: Vec<_> = diff
        .refused
        .iter()
        .map(|entry| (entry.name.as_str(), entry.code.as_str()))
        .collect();
    assert_eq!(refused, [(NOTES, "setting.list_too_long")]);
    assert!(
        diff.differences
            .iter()
            .all(|difference| difference.name != NOTES),
        "{:?}",
        diff.differences
    );
    // A file of the project that raises the cap is judged at the cap it brings: nothing found.
    host.put(&project_path(PROJECT_FILE), &raising_project(1_500, 2_048));
    let check = host.run(
        t3dd_settings::commands::commands::FileCheckCommand::NAME,
        &json!({ "path": file }).to_string(),
    );
    let findings = &check
        .result_as::<CheckResult>()
        .ok_or(format!("the findings: {check:?}"))?
        .findings;
    assert!(findings.is_empty(), "{findings:?}");
    Ok(())
}

#[cfg(feature = "author-files")]
#[test]
fn a_reload_of_a_project_file_that_raises_the_cap_keeps_its_long_list() -> Outcome {
    use crate::host::{project_path, value};
    use t3dd_settings::PROJECT_FILE;

    // Frozen with the cap by default.
    let mut host = Host::new(Start {
        project: Some("format = \"t3dd.settings.v1\"\n"),
        choices: true,
        ..Start::default()
    });
    assert_eq!(
        value(
            &mut host,
            t3dd_settings::RegistrySettings::MAX_LIST_ITEMS_NAME
        )?,
        "1024"
    );
    // The file of the project, written again outside the commands, raises the cap after a
    // list longer than the cap in force: read again, the list stays.
    host.put(&project_path(PROJECT_FILE), &raising_project(1_500, 2_048));
    let reload = host.run(
        t3dd_settings::commands::commands::FileReloadCommand::NAME,
        "{}",
    );
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    assert_eq!(
        value(
            &mut host,
            t3dd_settings::RegistrySettings::MAX_LIST_ITEMS_NAME
        )?,
        "2048"
    );
    let notes = value(&mut host, NOTES)?;
    assert_eq!(notes.matches("\"n\"").count(), 1_500, "{notes}");
    Ok(())
}

/// The marks of each world, a list a scene gives.
#[cfg(feature = "author-files")]
const MARKS: &str = "pick.marks";

/// The file of the player.
#[cfg(feature = "author-files")]
const PLAYER_FILE: &str = "user:player/settings.json";

/// The file of the project that sets the cap of every list to `cap`, and nothing else.
#[cfg(feature = "author-files")]
fn capping_project(cap: u32) -> String {
    format!("format = \"t3dd.settings.v1\"\n\n[values]\n\"setting.max_list_items\" = {cap}\n")
}

/// The file of the player that gives `pick.notes` a list of `count` notes.
#[cfg(feature = "author-files")]
fn player_with_notes(count: usize) -> String {
    format!(
        "{{\"format\":\"t3dd.settings.v1\",\"values\":{{\"pick.notes\":{}}}}}",
        t3dd_settings::test_support::notes_json(count)
    )
}

/// The file of the project that raises the cap of every list to 2 048.
#[cfg(feature = "author-files")]
const PROJECT_AT_2048: &str =
    "format = \"t3dd.settings.v1\"\n\n[values]\n\"setting.max_list_items\" = 2048\n";

/// A host frozen with the file of the project `project`, its player's file published.
#[cfg(feature = "author-files")]
fn capped_host(project: &'static str) -> Host {
    Host::new(Start {
        project: Some(project),
        choices: true,
        user_place: true,
        ..Start::default()
    })
}

/// Writes the file of the player with a list of `count` notes and reads it again.
#[cfg(feature = "author-files")]
fn load_player_notes(host: &mut Host, count: usize) -> Outcome {
    let path = StoragePath::parse(PLAYER_FILE).ok_or("a path")?;
    host.put(&path, &player_with_notes(count));
    let reload = host.run(
        t3dd_settings::commands::commands::FileReloadCommand::NAME,
        &json!({ "path": PLAYER_FILE }).to_string(),
    );
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    Ok(())
}

/// How many notes `name` holds now.
#[cfg(feature = "author-files")]
fn count_of(host: &mut Host, name: &str) -> Outcome<usize> {
    Ok(crate::host::value(host, name)?.matches("\"n\"").count())
}

/// The refusals an answer of a write of files carries, by setting and code, each with its
/// message.
#[cfg(feature = "author-files")]
fn refusals(envelope: &Envelope) -> Vec<(String, String, String)> {
    envelope
        .result_as::<t3dd_settings::commands::forms::FileWritten>()
        .map(|written| {
            written
                .refused
                .iter()
                .map(|entry| {
                    (
                        entry.name.clone(),
                        entry.code.clone(),
                        entry.message.clone(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(feature = "author-files")]
#[test]
fn a_reload_that_lowers_the_cap_refuses_the_longer_lists_of_every_layer() -> Outcome {
    use crate::host::{project_path, queued};
    use t3dd_settings::PROJECT_FILE;
    use t3dd_settings::{FileLayer, FileOrigin, SourceSnapshot, prepare_source};

    let mut host = capped_host(PROJECT_AT_2048);
    load_player_notes(&mut host, 800)?;
    assert_eq!(count_of(&mut host, NOTES)?, 800);
    // A world born before the reload, its scene holding a list of 800 marks.
    let scene_path = "project:scenes/main.toml";
    let scene = format!(
        "format = \"t3dd.settings.v1\"\n\n[values]\n\"pick.marks\" = {}\n",
        t3dd_settings::test_support::notes_json(800)
    );
    let registry = host.lent.0.registry_mut();
    let index = registry.decl_index().clone();
    let parsed = t3dd_settings::file::parse_settings_file(
        &scene,
        FileOrigin {
            layer: FileLayer::Scene(TrackId::MAIN),
            path: Box::from(scene_path),
            content: t3dd_collections::ContentHash::of(scene.as_bytes()),
        },
        &index,
        &t3dd_settings::RegistrySettings::reading_at_launch(),
    );
    let _copies = registry.track_born(
        TrackId::MAIN,
        None,
        Some(prepare_source(&SourceSnapshot::default(), parsed)),
    );
    let world_marks = format!("{MARKS}@0");
    assert_eq!(count_of(&mut host, &world_marks)?, 800);
    // The file of the project lowers the cap to 512 and is read again; in the same pass, after
    // it, the session is given a list of 800.
    host.put(&project_path(PROJECT_FILE), &capping_project(512));
    let reload = queued(host.call(
        t3dd_settings::commands::commands::FileReloadCommand::NAME,
        &json!({ "path": format!("project:{PROJECT_FILE}") }).to_string(),
    ));
    host.lot();
    host.run_jobs();
    let after = queued(
        host.call(
            t3dd_settings::commands::commands::SetCommand::NAME,
            &json!({ "name": NOTES, "value": t3dd_settings::test_support::notes_json(800) })
                .to_string(),
        ),
    );
    host.lot();
    host.settle();
    let reload = host.answer(reload);
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    let refused = refusals(&reload);
    let said = |name: &str, file: &str| {
        refused.iter().any(|(held, code, message)| {
            held == name && code == "setting.list_too_long" && message.contains(file)
        })
    };
    assert!(said(NOTES, PLAYER_FILE), "{refused:?}");
    assert!(said(MARKS, scene_path), "{refused:?}");
    // The session's list, after the swap in the same pass, is judged at the cap it brought.
    let after = host.answer(after);
    assert_eq!(after.error_code(), Some(codes::LIST_TOO_LONG), "{after:?}");
    // Each setting falls to its next source, as a launch with the same files would give.
    assert_eq!(
        state(&mut host, NOTES)?,
        (String::from("[]"), String::from("default"))
    );
    assert_eq!(count_of(&mut host, &world_marks)?, 0);
    assert_eq!(
        crate::host::value(
            &mut host,
            t3dd_settings::RegistrySettings::MAX_LIST_ITEMS_NAME
        )?,
        "512"
    );
    Ok(())
}

/// Writes the file of the project `text` and reads it again, alone.
#[cfg(feature = "author-files")]
fn reload_project(host: &mut Host, text: &str) -> Outcome {
    use crate::host::project_path;
    use t3dd_settings::PROJECT_FILE;
    host.put(&project_path(PROJECT_FILE), text);
    let reload = host.run(
        t3dd_settings::commands::commands::FileReloadCommand::NAME,
        &json!({ "path": format!("project:{PROJECT_FILE}") }).to_string(),
    );
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    Ok(())
}

#[cfg(feature = "author-files")]
#[test]
fn a_raised_cap_brings_a_refused_list_back_at_its_next_loading() -> Outcome {
    // At the cap by default, the file of the player gives a list of 1 500: refused.
    let mut host = capped_host("format = \"t3dd.settings.v1\"\n");
    load_player_notes(&mut host, 1_500)?;
    assert_eq!(count_of(&mut host, NOTES)?, 0);
    // The project alone raises the cap: a list refused does not come back by itself.
    reload_project(&mut host, PROJECT_AT_2048)?;
    assert_eq!(
        crate::host::value(
            &mut host,
            t3dd_settings::RegistrySettings::MAX_LIST_ITEMS_NAME
        )?,
        "2048"
    );
    assert_eq!(count_of(&mut host, NOTES)?, 0);
    // Its file read again, unchanged, is its next loading: the list is kept, as a launch with
    // the same files would keep it.
    let reload = host.run(
        t3dd_settings::commands::commands::FileReloadCommand::NAME,
        &json!({ "path": PLAYER_FILE }).to_string(),
    );
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    assert!(refusals(&reload).is_empty(), "{reload:?}");
    assert_eq!(count_of(&mut host, NOTES)?, 1_500);
    Ok(())
}

#[cfg(feature = "author-files")]
#[test]
fn a_players_list_refused_for_the_cap_survives_the_next_save() -> Outcome {
    let mut host = capped_host(PROJECT_AT_2048);
    load_player_notes(&mut host, 800)?;
    // The project lowers the cap: the list of the player is refused.
    reload_project(&mut host, &capping_project(512))?;
    assert_eq!(count_of(&mut host, NOTES)?, 0);
    let path = StoragePath::parse(PLAYER_FILE).ok_or("a path")?;
    let saved_holds_the_list = |host: &mut Host, count: &str| -> Outcome {
        let set = host.run(
            t3dd_settings::commands::commands::UserSetCommand::NAME,
            &json!({ "name": "calls.count", "value": count }).to_string(),
        );
        assert_eq!(set.status, Status::Done, "{set:?}");
        let save = host.run(
            t3dd_settings::commands::commands::UserSaveCommand::NAME,
            "{}",
        );
        assert_eq!(save.status, Status::Done, "{save:?}");
        let text = host.file(&path).ok_or("the file of the player")?;
        assert!(
            text.contains(&format!("\"calls.count\": {count}")),
            "{text}"
        );
        assert_eq!(text.matches("\"n\"").count(), 800, "{text}");
        Ok(())
    };
    // Another setting written and the file saved: the list is copied back.
    saved_holds_the_list(&mut host, "3")?;
    // The cap raised by the project alone: the list would read without a refusal, and is
    // copied back all the same.
    reload_project(&mut host, PROJECT_AT_2048)?;
    assert_eq!(count_of(&mut host, NOTES)?, 0);
    saved_holds_the_list(&mut host, "4")?;
    // A list past the cap the registry never read (the file written by hand meanwhile): the
    // reading of the write, at the cap in force, refuses it and copies it back.
    let mut host = capped_host(PROJECT_AT_512);
    host.put(&path, &player_with_notes(800));
    saved_holds_the_list(&mut host, "5")?;
    Ok(())
}

/// The file of the project that lowers the cap of every list to 512.
#[cfg(feature = "author-files")]
const PROJECT_AT_512: &str =
    "format = \"t3dd.settings.v1\"\n\n[values]\n\"setting.max_list_items\" = 512\n";

#[cfg(feature = "author-files")]
#[test]
fn a_reload_of_every_file_that_raises_the_cap_keeps_the_players_list() -> Outcome {
    use crate::host::project_path;
    use t3dd_settings::PROJECT_FILE;

    // Frozen at the cap by default; the file of the project raises it, and the file of the
    // player gives a list longer than the cap in force.
    let mut host = capped_host("format = \"t3dd.settings.v1\"\n");
    host.put(&project_path(PROJECT_FILE), PROJECT_AT_2048);
    let path = StoragePath::parse(PLAYER_FILE).ok_or("a path")?;
    host.put(&path, &player_with_notes(1_500));
    // One reload of every file keeps the list, as a launch with the same files would.
    let reload = host.run(
        t3dd_settings::commands::commands::FileReloadCommand::NAME,
        "{}",
    );
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    assert!(refusals(&reload).is_empty(), "{reload:?}");
    assert_eq!(
        crate::host::value(
            &mut host,
            t3dd_settings::RegistrySettings::MAX_LIST_ITEMS_NAME
        )?,
        "2048"
    );
    assert_eq!(count_of(&mut host, NOTES)?, 1_500);
    Ok(())
}

#[cfg(feature = "author-files")]
#[test]
fn a_lowered_cap_names_the_last_file_that_imported_a_list() -> Outcome {
    use crate::host::project_path;
    use t3dd_settings::PROJECT_FILE;

    // Two files imported in turn give the session a list of 800 notes, the second after the
    // first: the path of each moves into the table of the files of the lists of the session.
    let mut host = capped_host(PROJECT_AT_2048);
    let imports = ["project:exports/first.json", "project:exports/second.json"];
    for import in imports {
        let path = StoragePath::parse(import).ok_or("a path")?;
        host.put(&path, &player_with_notes(800));
        let imported = host.run(
            t3dd_settings::commands::commands::ImportCommand::NAME,
            &json!({ "path": import }).to_string(),
        );
        assert_eq!(imported.status, Status::Done, "{imported:?}");
    }
    assert_eq!(count_of(&mut host, NOTES)?, 800);
    // The project lowers the cap: the list of the session is refused in the file it came from
    // last, and in no other.
    host.put(&project_path(PROJECT_FILE), &capping_project(512));
    let reload = host.run(
        t3dd_settings::commands::commands::FileReloadCommand::NAME,
        &json!({ "path": format!("project:{PROJECT_FILE}") }).to_string(),
    );
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    let refused = refusals(&reload);
    assert!(
        refused.iter().any(|(name, code, message)| {
            name == NOTES && code == "setting.list_too_long" && message.contains(imports[1])
        }),
        "{refused:?}"
    );
    assert!(
        refused
            .iter()
            .all(|(_, _, message)| !message.contains(imports[0])),
        "{refused:?}"
    );
    assert_eq!(count_of(&mut host, NOTES)?, 0);
    Ok(())
}

/// The file of the project that raises the cap of every list to 4 096.
#[cfg(feature = "author-files")]
const PROJECT_AT_4096: &str =
    "format = \"t3dd.settings.v1\"\n\n[values]\n\"setting.max_list_items\" = 4096\n";

#[cfg(feature = "author-files")]
#[test]
fn the_cap_a_reload_brings_is_the_entry_of_the_arriving_project() -> Outcome {
    // A file of the project at 4 096 that holds a list of 2 000.
    let mut host = capped_host(PROJECT_AT_4096);
    reload_project(&mut host, &raising_project(2_000, 4_096))?;
    assert_eq!(count_of(&mut host, NOTES)?, 2_000);
    // It loses its entry of the cap: read again, it brings the default, and its list is
    // refused at it, as a launch with the same file would refuse it.
    let text = format!(
        "format = \"t3dd.settings.v1\"\n\n[values]\n\"pick.notes\" = {}\n",
        t3dd_settings::test_support::notes_json(2_000)
    );
    reload_project(&mut host, &text)?;
    assert_eq!(
        crate::host::value(
            &mut host,
            t3dd_settings::RegistrySettings::MAX_LIST_ITEMS_NAME
        )?,
        "1024"
    );
    assert_eq!(count_of(&mut host, NOTES)?, 0);
    Ok(())
}
