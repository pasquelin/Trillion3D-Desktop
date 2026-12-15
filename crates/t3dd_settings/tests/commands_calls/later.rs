//! A job whose storage answers later (`docs/design/reglages.md`, amendment 18, point 2): each
//! step runs again from its start until its reads are answered, and finds its work whole; a
//! read that answers later is never a line of its answer.

#[cfg(feature = "author-files")]
use serde_json::json;
use t3dd_base::test_support::Outcome;
use t3dd_command::{Status, StoragePath, StorageRoot};
use t3dd_settings::commands::forms::{CheckResult, DiffResult, ImportResult, UserSaved};
#[cfg(feature = "author-files")]
use t3dd_settings::commands::forms::{GetResult, MachineCheck};

use crate::host::{Host, Start, value};

/// A file of the player with one value, written in the storage of the host.
fn export_file(host: &Host) -> Outcome<StoragePath> {
    let path = StoragePath::new(StorageRoot::User, "player/export.json").ok_or("a path")?;
    let text = "{\"format\":\"t3dd.settings.v1\",\"values\":{\"calls.count\":21}}";
    if host.storage.write(&path, text.as_bytes()).is_err() {
        return Err("the file is written".into());
    }
    Ok(path)
}

#[test]
fn diff_with_a_file_answers_once_read() -> Outcome {
    let mut host = Host::new(Start::default());
    export_file(&host)?;
    let diff = host.run_later(
        t3dd_settings::commands::commands::DiffCommand::NAME,
        r#"{"a":{"file":"user:player/export.json"},"b":{"source":"default"}}"#,
    );
    assert_eq!(diff.status, Status::Done, "{diff:?}");
    let diff = diff.result_as::<DiffResult>().ok_or("the differences")?;
    assert!(
        diff.differences
            .iter()
            .any(|difference| difference.name == "calls.count"),
        "{diff:?}"
    );
    Ok(())
}

/// A host with a project file, the one file a check of a machine reads.
#[cfg(feature = "author-files")]
fn with_project() -> Host {
    Host::new(Start {
        project: Some("format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.count\" = 7\n"),
        ..Start::default()
    })
}

#[cfg(feature = "author-files")]
#[test]
fn machine_check_freezes_once_read() -> Outcome {
    let mut host = with_project();
    let check = host.run_later(
        t3dd_settings::commands::commands::MachineCheckCommand::NAME,
        r#"{"prefix":"calls."}"#,
    );
    assert_eq!(check.status, Status::Done, "{check:?}");
    let check = check.result_as::<MachineCheck>().ok_or("the machines")?;
    assert_eq!(
        check.machines.len(),
        t3dd_settings::synthetic_machines().len()
    );
    assert!(check.machines.iter().all(|row| !row.values.is_empty()));
    Ok(())
}

#[cfg(feature = "author-files")]
#[test]
fn preview_freezes_once_read() -> Outcome {
    let mut host = with_project();
    let facts = json!({"prefix": "calls.", "facts": [{"name": t3dd_settings::fact_names::CPU_ALLOWED_UNITS, "value": "16"}]});
    let preview = host.run_later(
        t3dd_settings::commands::commands::GetCommand::NAME,
        &facts.to_string(),
    );
    assert_eq!(preview.status, Status::Done, "{preview:?}");
    let states = &preview
        .result_as::<GetResult>()
        .ok_or("the preview")?
        .states;
    assert!(
        states
            .iter()
            .any(|state| state.name == "calls.workers" && state.value == "8"),
        "{states:?}"
    );
    Ok(())
}

#[test]
fn file_check_never_reports_a_read_that_waits() -> Outcome {
    let mut host = Host::new(Start::default());
    export_file(&host)?;
    let check = host.run_later(
        t3dd_settings::commands::commands::FileCheckCommand::NAME,
        r#"{"path":"user:player/export.json"}"#,
    );
    assert_eq!(check.status, Status::Done, "{check:?}");
    let findings = &check
        .result_as::<CheckResult>()
        .ok_or("the findings")?
        .findings;
    assert!(findings.is_empty(), "{findings:?}");
    Ok(())
}

#[test]
fn import_poses_once_read() -> Outcome {
    let mut host = Host::new(Start::default());
    export_file(&host)?;
    let import = host.run_later(
        t3dd_settings::commands::commands::ImportCommand::NAME,
        r#"{"path":"user:player/export.json"}"#,
    );
    assert_eq!(import.status, Status::Done, "{import:?}");
    let import = import.result_as::<ImportResult>().ok_or("what was posed")?;
    assert_eq!(import.posed, 1, "{import:?}");
    assert!(import.refused.is_empty(), "{import:?}");
    assert_eq!(value(&mut host, "calls.count")?, "21");
    Ok(())
}

#[test]
fn user_save_writes_once_read() -> Outcome {
    let mut host = Host::new(Start {
        user_place: true,
        ..Start::default()
    });
    let set = host.run(
        t3dd_settings::commands::commands::UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"6"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let save = host.run_later(
        t3dd_settings::commands::commands::UserSaveCommand::NAME,
        "{}",
    );
    assert_eq!(save.status, Status::Done, "{save:?}");
    assert!(save.result_as::<UserSaved>().ok_or("the answer")?.written);
    let path = StoragePath::new(StorageRoot::User, "player/settings.json").ok_or("a path")?;
    let text = host.file(&path).ok_or("the player's file")?;
    assert!(text.contains("\"calls.count\": 6"), "{text}");
    Ok(())
}

#[cfg(feature = "author-files")]
#[test]
fn author_file_is_written_once_read() -> Outcome {
    use crate::host::project_path;
    use t3dd_settings::PROJECT_FILE;
    let mut host = with_project();
    let set = host.run_later(
        t3dd_settings::commands::commands::ProjectSetCommand::NAME,
        r#"{"name":"calls.count","value":"9"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let text = host.file(&project_path(PROJECT_FILE)).ok_or("the file")?;
    assert!(text.contains("\"calls.count\" = 9"), "{text}");
    assert_eq!(value(&mut host, "calls.count")?, "9");
    Ok(())
}
