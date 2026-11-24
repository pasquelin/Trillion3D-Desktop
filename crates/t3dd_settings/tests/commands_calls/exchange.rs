//! The commands that move values between the registry and files, and compare them: an export
//! written, imported back, compared; each synthetic machine frozen in a job.

use serde_json::json;
use t3dd_command::{Status, StoragePath, StorageRoot};
use t3dd_settings::commands::forms::{
    CheckResult, DiffResult, ExportResult, GetResult, ImportResult, MachineCheck, SettingState,
};
use t3dd_settings::{FactValue, synthetic_machines};

use crate::host::{Host, Outcome, Start, queued};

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

/// The common state of `name` among `states`.
fn common<'s>(states: &'s [SettingState], name: &str) -> Option<&'s SettingState> {
    states
        .iter()
        .find(|state| state.name == name && state.target.is_empty())
}

#[test]
fn get_with_facts_previews_what_machine_check_gives() -> Outcome {
    let mut host = Host::new(Start::default());
    // Without facts, answered at S2 from the registry, without a job.
    let get = host.run("setting.get", r#"{"names":["calls.workers"]}"#);
    let before = get.result_as::<GetResult>().ok_or("a state")?.clone();
    assert_eq!(host.spawned("setting.get"), 0);
    // The facts of the largest synthetic machine, given as on the command line; its levels of
    // cores are not a fact the command line writes, and no setting here reads them.
    let machine = synthetic_machines()
        .into_iter()
        .max_by_key(|machine| match machine.facts.get("cpu.allowed_units") {
            FactValue::Unsigned(units) => *units,
            _ => 0,
        })
        .ok_or("a machine")?;
    let facts: Vec<_> = machine
        .facts
        .iter()
        .filter(|(_, value)| !matches!(value, FactValue::Levels(_)))
        .map(|(name, value)| json!({"name": name, "value": value.to_string()}))
        .collect();
    let preview = host.run(
        "setting.get",
        &json!({"prefix": "calls.", "facts": facts}).to_string(),
    );
    assert_eq!(preview.status, Status::Done, "{preview:?}");
    assert_eq!(host.spawned("setting.get"), 1, "a preview runs in a job");
    let previewed = preview.result_as::<GetResult>().ok_or("the preview")?;
    // What `setting.machine.check` gives for the same machine, value by value.
    let check = host.run(
        "setting.machine.check",
        &json!({"machines": [machine.name], "prefix": "calls."}).to_string(),
    );
    let check = check.result_as::<MachineCheck>().ok_or("the machine")?;
    let [row] = check.machines.as_slice() else {
        return Err("one machine".into());
    };
    assert!(!row.values.is_empty());
    for value in &row.values {
        let state = common(&previewed.states, &value.name).ok_or("a state per value")?;
        assert_eq!(state.value, value.value, "{}", value.name);
        assert_eq!(
            Some(&state.position),
            value.position.as_ref(),
            "{}",
            value.name
        );
    }
    // The rule read the facts given, not the machine's.
    let workers = common(&previewed.states, "calls.workers").ok_or("the workers")?;
    assert_ne!(workers.value, before.states[0].value);
    // Nothing changed: the registry, its facts and its values are as they were.
    let get = host.run("setting.get", r#"{"names":["calls.workers"]}"#);
    assert_eq!(get.result_as::<GetResult>().ok_or("a state")?, &before);
    assert!(matches!(
        host.lent
            .service()
            .registry()
            .facts()
            .get("cpu.allowed_units"),
        FactValue::Absent
    ));
    Ok(())
}

#[test]
fn profile_check_compiles_in_a_job() -> Outcome {
    let mut host = Host::new(Start::default());
    let call = queued(host.call("setting.profile.check", "{}"));
    // At S2 the call is prepared: a job is started, nothing is compiled nor answered.
    host.lot();
    assert_eq!(host.spawned("setting.profile.check"), 1);
    assert!(
        host.answers
            .iter()
            .all(|envelope| envelope.invocation != call || envelope.status == Status::Pending),
        "{:?}",
        host.answers
    );
    // The job compiles and answers.
    host.settle();
    let envelope = host.answer(call);
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    let check = envelope.result_as::<CheckResult>().ok_or("the findings")?;
    assert!(check.findings.is_empty(), "{check:?}");
    Ok(())
}
