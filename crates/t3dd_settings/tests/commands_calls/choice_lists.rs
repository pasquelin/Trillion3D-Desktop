//! A list of choices, a list of known color spaces and a choice that may be absent, written by
//! the commands by name (`docs/design/reglages.md` §3.3, amendment 25): `setting.set` writes
//! them and reads them back, refuses a name that is no choice at its item, and an export of
//! them imports back. A file of the project read again that raises the cap of every list keeps
//! its long list.

use serde_json::json;
use t3dd_command::{Envelope, Status, StoragePath, StorageRoot};
use t3dd_settings::codes;
use t3dd_settings::commands::forms::{ExportResult, GetResult, ImportResult};

use crate::host::{Host, Outcome, Start};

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
        "setting.set",
        &json!({ "name": name, "value": value }).to_string(),
    )
}

/// The value and the position of `name`, as `setting.get` reads them back.
fn state(host: &mut Host, name: &str) -> Result<(String, String), String> {
    let envelope = host.run("setting.get", &json!({ "names": [name] }).to_string());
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
    let exported = host.run("setting.export", r#"{"include":"explicit"}"#);
    let values: Vec<_> = exported
        .result_as::<ExportResult>()
        .ok_or("the values")?
        .values
        .iter()
        .filter(|value| value.name.starts_with("pick."))
        .map(|value| json!({ "name": value.name, "value": value.value }))
        .collect();
    assert_eq!(values.len(), 3, "{values:?}");
    let cleared = host.run("setting.clear", r#"{"all":true}"#);
    assert_eq!(cleared.status, Status::Done, "{cleared:?}");
    assert_eq!(state(&mut host, CHOICES)?.0, "[]");
    let imported = host.run("setting.import", &json!({ "values": values }).to_string());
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
        "setting.export",
        r#"{"path":"project:exports/choices.json","include":"explicit"}"#,
    );
    assert_eq!(written.status, Status::Done, "{written:?}");
    let path = StoragePath::new(StorageRoot::Project, "exports/choices.json").ok_or("a path")?;
    let text = host.file(&path).ok_or("the export")?;
    assert!(text.contains("\"pick.choices\""), "{text}");
    let cleared = host.run("setting.clear", r#"{"all":true}"#);
    assert_eq!(cleared.status, Status::Done, "{cleared:?}");
    let imported = host.run(
        "setting.import",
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
    use crate::host::{PROJECT_FILE, project_path};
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
    let check = host.run("setting.file.check", &json!({ "path": file }).to_string());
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
        "setting.diff",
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
    let check = host.run("setting.file.check", &json!({ "path": file }).to_string());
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
    use crate::host::{PROJECT_FILE, project_path, value};

    // Frozen with the cap by default.
    let mut host = Host::new(Start {
        project: Some("format = \"t3dd.settings.v1\"\n"),
        choices: true,
        ..Start::default()
    });
    assert_eq!(value(&mut host, "setting.max_list_items")?, "1024");
    // The file of the project, written again outside the commands, raises the cap after a
    // list longer than the cap in force: read again, the list stays.
    host.put(&project_path(PROJECT_FILE), &raising_project(1_500, 2_048));
    let reload = host.run("setting.file.reload", "{}");
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    assert_eq!(value(&mut host, "setting.max_list_items")?, "2048");
    let notes = value(&mut host, NOTES)?;
    assert_eq!(notes.matches("\"n\"").count(), 1_500, "{notes}");
    Ok(())
}
