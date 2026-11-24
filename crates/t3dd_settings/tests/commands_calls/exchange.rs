//! The commands that move values between the registry and files, and compare them: an export
//! written, imported back, compared; each synthetic machine frozen in a job.

use t3dd_command::{Status, StoragePath, StorageRoot};
use t3dd_settings::commands::forms::{
    DiffResult, ExportResult, GetResult, ImportResult, MachineCheck,
};

use crate::host::{Host, Outcome, Start};

#[test]
fn export_import_and_diff_go_round() -> Outcome {
    let mut host = Host::new(Start::default());
    let set = host.run("setting.set", r#"{"name":"calls.count","value":"21"}"#);
    assert_eq!(set.status, Status::Done, "{set:?}");
    // Answered at S2 without a path.
    let values = host.run("setting.export", r#"{"include":"explicit"}"#);
    let exported = values.result_as::<ExportResult>().ok_or("the values")?;
    assert!(
        exported
            .values
            .iter()
            .any(|value| value.name == "calls.count" && value.value == "21"),
        "{exported:?}"
    );
    // Written by a job with one, in the form of the player's file.
    let written = host.run(
        "setting.export",
        r#"{"path":"project:exports/settings.json","include":"explicit"}"#,
    );
    assert_eq!(written.status, Status::Done, "{written:?}");
    let path = StoragePath::new(StorageRoot::Project, "exports/settings.json").ok_or("a path")?;
    let text = host.file(&path).ok_or("the export")?;
    assert!(text.contains("\"calls.count\": 21"), "{text}");
    // The session cleared, then the export imported back.
    let cleared = host.run("setting.clear", r#"{"all":true}"#);
    assert_eq!(cleared.status, Status::Done);
    let imported = host.run(
        "setting.import",
        r#"{"path":"project:exports/settings.json"}"#,
    );
    assert_eq!(imported.status, Status::Done, "{imported:?}");
    let result = imported
        .result_as::<ImportResult>()
        .ok_or("what was posed")?;
    assert!(result.refused.is_empty(), "{result:?}");
    let get = host.run("setting.get", r#"{"names":["calls.count"]}"#);
    assert_eq!(
        get.result_as::<GetResult>().ok_or("a state")?.states[0].value,
        "21"
    );
    // The file and the effective values agree on every value the file holds.
    let diff = host.run(
        "setting.diff",
        r#"{"a":{"file":"project:exports/settings.json"},"b":{"source":"session"}}"#,
    );
    let differences = diff.result_as::<DiffResult>().ok_or("the differences")?;
    assert!(
        !differences
            .differences
            .iter()
            .any(|difference| difference.name == "calls.count"),
        "{differences:?}"
    );
    // Two sources compared at S2: the session differs from the defaults on the count.
    let diff = host.run(
        "setting.diff",
        r#"{"a":{"source":"default"},"b":{"source":"effective"}}"#,
    );
    let differences = diff.result_as::<DiffResult>().ok_or("the differences")?;
    assert!(
        differences.differences.iter().any(|difference| {
            difference.name == "calls.count"
                && difference.a.as_deref() == Some("4")
                && difference.b.as_deref() == Some("21")
        }),
        "{differences:?}"
    );
    Ok(())
}

#[test]
fn machine_check_freezes_each_machine() -> Outcome {
    let mut host = Host::new(Start::default());
    let envelope = host.run("setting.machine.check", r#"{"prefix":"calls."}"#);
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    let check = envelope.result_as::<MachineCheck>().ok_or("the machines")?;
    assert_eq!(
        check.machines.len(),
        t3dd_settings::synthetic_machines().len()
    );
    for machine in &check.machines {
        assert!(
            machine
                .values
                .iter()
                .any(|value| value.name == "calls.count"),
            "{machine:?}"
        );
        assert!(
            machine
                .errors
                .iter()
                .all(|error| !error.message.contains("freeze")),
            "{machine:?}"
        );
    }
    Ok(())
}
