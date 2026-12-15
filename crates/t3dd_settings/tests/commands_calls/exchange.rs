//! The commands that move values between the registry and files, and compare them: an export
//! written, imported back, compared; each synthetic machine frozen in a job.

use serde_json::json;
use t3dd_base::test_support::Outcome;
use t3dd_command::{Status, StoragePath, StorageRoot};
use t3dd_settings::commands::forms::{
    CheckResult, DiffResult, ExportResult, GetResult, ImportResult,
};
use t3dd_settings::commands::forms::{FactList, FactsResult, FileList, FileWritten};
#[cfg(feature = "author-files")]
use t3dd_settings::commands::forms::{MachineCheck, SettingState};
use t3dd_settings::fact_names;
#[cfg(feature = "author-files")]
use t3dd_settings::synthetic_machines;
use t3dd_settings::{FactSet, FactValue, SettingsEntry};

use t3dd_base::NS_PER_MS;

use crate::host::{Host, Start, queued, value};
use t3dd_settings::commands::commands::{
    ClearCommand, CoverageCheckCommand, DiffCommand, ExportCommand, FactClearCommand,
    FactListCommand, FactSimulateCommand, FileListCommand, FileMigrateCommand, FileReloadCommand,
    GetCommand, ImportCommand, MachineCheckCommand, ProfileCheckCommand, SetCommand,
    UserSaveCommand, UserSetCommand,
};

#[test]
fn export_import_and_diff_go_round() -> Outcome {
    let mut host = Host::new(Start::default());
    let set = host.run(SetCommand::NAME, r#"{"name":"calls.count","value":"21"}"#);
    assert_eq!(set.status, Status::Done, "{set:?}");
    // Answered at S2 without a path.
    let values = host.run(ExportCommand::NAME, r#"{"include":"explicit"}"#);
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
        ExportCommand::NAME,
        r#"{"path":"project:exports/settings.json","include":"explicit"}"#,
    );
    assert_eq!(written.status, Status::Done, "{written:?}");
    let path = StoragePath::new(StorageRoot::Project, "exports/settings.json").ok_or("a path")?;
    let text = host.file(&path).ok_or("the export")?;
    assert!(text.contains("\"calls.count\": 21"), "{text}");
    // The session cleared, then the export imported back.
    let cleared = host.run(ClearCommand::NAME, r#"{"all":true}"#);
    assert_eq!(cleared.status, Status::Done);
    let imported = host.run(
        ImportCommand::NAME,
        r#"{"path":"project:exports/settings.json"}"#,
    );
    assert_eq!(imported.status, Status::Done, "{imported:?}");
    let result = imported
        .result_as::<ImportResult>()
        .ok_or("what was posed")?;
    assert!(result.refused.is_empty(), "{result:?}");
    assert_eq!(value(&mut host, "calls.count")?, "21");
    // The file and the effective values agree on every value the file holds.
    let diff = host.run(
        DiffCommand::NAME,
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
        DiffCommand::NAME,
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

#[cfg(feature = "author-files")]
#[test]
fn machine_check_freezes_each_machine() -> Outcome {
    let mut host = Host::new(Start::default());
    let envelope = host.run(MachineCheckCommand::NAME, r#"{"prefix":"calls."}"#);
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
        // Frozen without an error: the host has no file to refuse anything.
        assert!(machine.errors.is_empty(), "{machine:?}");
    }
    Ok(())
}

#[cfg(not(feature = "author-files"))]
#[test]
fn machine_check_needs_the_files_of_the_author() {
    // Without the option of the checks of the author, a shipped game has no table of the
    // synthetic machines: the command, declared in every build, says so.
    let mut host = Host::new(Start::default());
    let check = host.run(MachineCheckCommand::NAME, "{}");
    assert_eq!(
        check.error_code(),
        Some(t3dd_settings::codes::AUTHOR_FILES_ABSENT),
        "{check:?}"
    );
}

/// The common state of `name` among `states`.
#[cfg(feature = "author-files")]
fn common<'s>(states: &'s [SettingState], name: &str) -> Option<&'s SettingState> {
    states
        .iter()
        .find(|state| state.name == name && state.target.is_empty())
}

#[cfg(feature = "author-files")]
#[test]
fn get_with_facts_previews_what_machine_check_gives() -> Outcome {
    let mut host = Host::new(Start::default());
    // Without facts, answered at S2 from the registry, without a job.
    let get = host.run(GetCommand::NAME, r#"{"names":["calls.workers"]}"#);
    let before = get.result_as::<GetResult>().ok_or("a state")?.clone();
    assert_eq!(host.spawned(GetCommand::NAME), 0);
    // The facts of the largest synthetic machine, given as on the command line, by the text
    // `Display` shows; its levels of cores are left out: that text is not the form `--fact`
    // reads for them (an array of objects, which `setting.fact.list` gives), and no setting
    // here reads them.
    let machine = synthetic_machines()
        .into_iter()
        .max_by_key(
            |machine| match machine.facts.get(fact_names::CPU_ALLOWED_UNITS) {
                FactValue::Unsigned(units) => *units,
                _ => 0,
            },
        )
        .ok_or("a machine")?;
    let facts: Vec<_> = machine
        .facts
        .iter()
        .filter(|(_, value)| !matches!(value, FactValue::Levels(_)))
        .map(|(name, value)| json!({"name": name, "value": value.to_string()}))
        .collect();
    let preview = host.run(
        GetCommand::NAME,
        &json!({"prefix": "calls.", "facts": facts}).to_string(),
    );
    assert_eq!(preview.status, Status::Done, "{preview:?}");
    assert_eq!(host.spawned(GetCommand::NAME), 1, "a preview runs in a job");
    let previewed = preview.result_as::<GetResult>().ok_or("the preview")?;
    // What `setting.machine.check` gives for the same machine, value by value.
    let check = host.run(
        MachineCheckCommand::NAME,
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
    let get = host.run(GetCommand::NAME, r#"{"names":["calls.workers"]}"#);
    assert_eq!(get.result_as::<GetResult>().ok_or("a state")?, &before);
    assert!(matches!(
        host.lent
            .0
            .registry()
            .facts()
            .get(fact_names::CPU_ALLOWED_UNITS),
        FactValue::Absent
    ));
    Ok(())
}

#[test]
fn profile_check_compiles_in_a_job() -> Outcome {
    let mut host = Host::new(Start::default());
    let call = queued(host.call(ProfileCheckCommand::NAME, "{}"));
    // At S2 the call is prepared: a job is started, nothing is compiled nor answered.
    host.lot();
    assert_eq!(host.spawned(ProfileCheckCommand::NAME), 1);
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

#[test]
fn coverage_answers_for_the_facts_of_the_moment() -> Outcome {
    // Computed at each call, at node S2 (`docs/design/reglages.md`, amendment 19, point 48
    // (a)): a machine simulated whose units make the rule of `calls.workers` pass its bounds,
    // and the coverage says it at once.
    let mut host = Host::new(Start::default());
    let lacks = |host: &mut Host| -> Result<Vec<String>, String> {
        let check = host.run(CoverageCheckCommand::NAME, "{}");
        let result = check
            .result_as::<t3dd_settings::commands::forms::CoverageResult>()
            .ok_or_else(|| format!("{check:?}"))?;
        Ok(result
            .incomplete
            .iter()
            .filter(|row| row.name == "calls.workers")
            .flat_map(|row| row.lacks.iter().cloned())
            .collect())
    };
    assert_eq!(lacks(&mut host)?, Vec::<String>::new());
    assert_eq!(
        host.spawned(CoverageCheckCommand::NAME),
        0,
        "answered at S2"
    );
    let simulate = host.run(
        FactSimulateCommand::NAME,
        r#"{"facts":[{"name":"cpu.allowed_units","value":"4000"}]}"#,
    );
    assert_eq!(simulate.status, Status::Done, "{simulate:?}");
    assert_eq!(
        lacks(&mut host)?,
        ["a derived default within its bounds on this machine"]
    );
    Ok(())
}

/// The value of the fact `name` the registry runs.
fn fact(host: &mut Host, name: &str) -> FactValue {
    host.lent.0.registry().facts().get(name).clone()
}

#[test]
fn a_simulated_topology_gives_its_levels() -> Outcome {
    // `cpu.levels`, an array of levels, simulates the cores of another machine.
    let mut host = Host::new(Start::default());
    let simulate = host.run(
        FactSimulateCommand::NAME,
        r#"{"facts":[{"name":"cpu.levels","value":"[{\"name\": \"big\", \"available\": 3, \"max\": 4, \"l1d_bytes\": 65536, \"l2_bytes\": 4194304, \"cores_per_l2\": 2}]"}]}"#,
    );
    assert_eq!(simulate.status, Status::Done, "{simulate:?}");
    let FactValue::Levels(levels) = fact(&mut host, fact_names::CPU_LEVELS) else {
        return Err("the levels are simulated".into());
    };
    // Every field read, each of its own value: two fields taken one for the other show.
    let simulated: Vec<(&str, u32, u32, u64, u64, u32)> = levels
        .iter()
        .map(|level| {
            (
                level.name.as_str(),
                level.available,
                level.max,
                level.l1d_bytes,
                level.l2_bytes,
                level.cores_per_l2,
            )
        })
        .collect();
    assert_eq!(simulated, [("big", 3, 4, 65_536, 4_194_304, 2)]);
    Ok(())
}

#[test]
fn a_simulated_fact_stays_until_cleared() -> Outcome {
    let mut host = Host::new(Start::default());
    let simulate = host.run(
        FactSimulateCommand::NAME,
        r#"{"facts":[{"name":"cpu.allowed_units","value":"2"}]}"#,
    );
    assert_eq!(simulate.status, Status::Done, "{simulate:?}");
    // Meanwhile the provider pushes the value of the machine: the simulation stays.
    let pushed = FactSet::new().with(fact_names::CPU_ALLOWED_UNITS, FactValue::Unsigned(12));
    if host.lent.0.push(SettingsEntry::Facts(pushed)).is_err() {
        return Err("the facts are taken".into());
    }
    host.settle();
    assert_eq!(
        fact(&mut host, fact_names::CPU_ALLOWED_UNITS),
        FactValue::Unsigned(2)
    );
    let list = host.run(FactListCommand::NAME, "{}");
    let list = list.result_as::<FactList>().ok_or("the facts")?;
    assert!(
        list.facts
            .iter()
            .any(|row| row.name == fact_names::CPU_ALLOWED_UNITS && row.simulated),
        "{list:?}"
    );
    // Given back: the value the provider pushed, not the one before the simulation.
    let clear = host.run(FactClearCommand::NAME, "{}");
    assert_eq!(clear.status, Status::Done, "{clear:?}");
    // Units given back wait `setting.fact_settle_ms` before they apply.
    let settle_ms = host.lent.0.registry().registry_settings().fact_settle_ms;
    host.now = host.now.saturating_add(t3dd_base::NanoDuration(
        u64::from(settle_ms) * NS_PER_MS + 1,
    ));
    host.settle();
    assert_eq!(
        fact(&mut host, fact_names::CPU_ALLOWED_UNITS),
        FactValue::Unsigned(12)
    );
    // Nothing simulated: giving back changes nothing.
    let again = host.run(FactClearCommand::NAME, "{}");
    assert_eq!(again.status, Status::Unchanged, "{again:?}");
    Ok(())
}

#[test]
fn an_unknown_fact_is_not_kept_simulated() -> Outcome {
    let mut host = Host::new(Start::default());
    let simulate = host.run(
        FactSimulateCommand::NAME,
        r#"{"facts":[{"name":"nope","value":"1"}]}"#,
    );
    let result = simulate.result_as::<FactsResult>().ok_or("the facts")?;
    assert_eq!(result.unknown, ["nope"], "{result:?}");
    assert_eq!(simulate.status, Status::Unchanged, "{simulate:?}");
    assert!(host.lent.0.simulated_facts().is_empty());
    Ok(())
}

#[test]
fn get_pages_a_prefix() -> Outcome {
    let mut host = Host::new(Start::default());
    // A name given is not repeated by the prefix; the prefix goes a page at a time.
    let first = host.run(
        GetCommand::NAME,
        r#"{"names":["calls.count"],"prefix":"calls.","limit":2}"#,
    );
    let first = first.result_as::<GetResult>().ok_or("a page")?;
    let names = |page: &GetResult| {
        let mut names: Vec<String> = page.states.iter().map(|state| state.name.clone()).collect();
        names.dedup();
        names
    };
    let named = names(first);
    assert_eq!(named.len(), 3, "{named:?}");
    assert_eq!(
        named.iter().filter(|name| *name == "calls.count").count(),
        1
    );
    let next = first.next.clone().ok_or("a next page")?;
    let second = host.run(
        GetCommand::NAME,
        &json!({"prefix": "calls.", "limit": 2, "cursor": next}).to_string(),
    );
    let second = second.result_as::<GetResult>().ok_or("a page")?;
    let more = names(second);
    // The settings under the prefix, in the order of their names, in one page.
    let whole = host.run(GetCommand::NAME, r#"{"prefix":"calls."}"#);
    let whole = whole.result_as::<GetResult>().ok_or("a page")?;
    assert!(whole.next.is_none(), "{whole:?}");
    let all = names(whole);
    // The second page goes on from the last name of the first, the name given left out.
    let last = named.last().ok_or("a name")?;
    let after = all
        .iter()
        .position(|name| name == last)
        .ok_or("the last name")?;
    let expected: Vec<&String> = all[after + 1..]
        .iter()
        .filter(|name| *name != "calls.count")
        .take(more.len())
        .collect();
    assert!(!more.is_empty());
    assert_eq!(more.iter().collect::<Vec<_>>(), expected, "{all:?}");
    assert!(!more.iter().any(|name| name == "calls.count"), "{more:?}");
    Ok(())
}

#[test]
fn file_list_names_the_file_of_the_player() -> Outcome {
    let mut host = Host::new(Start {
        user_place: true,
        ..Start::default()
    });
    let set = host.run(
        UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"6"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let save = host.run(UserSaveCommand::NAME, "{}");
    assert_eq!(save.status, Status::Done, "{save:?}");
    // Written, never read again: its write names it, with the hash of what it wrote.
    let list = host.run(FileListCommand::NAME, "{}");
    let list = list.result_as::<FileList>().ok_or("the files")?;
    assert!(
        list.files
            .iter()
            .any(|row| row.source == "user" && row.path == "user:player/settings.json"),
        "{list:?}"
    );
    Ok(())
}

#[test]
fn an_import_counts_each_refusal_once() -> Outcome {
    let mut host = Host::new(Start::default());
    // One value posed, one its reading refuses (no number), one out of its bounds.
    let path = StoragePath::new(StorageRoot::User, "player/import.json").ok_or("a path")?;
    let text = "{\"format\":\"t3dd.settings.v1\",\"values\":{\"calls.title\":\"ok\",\"calls.steps\":\"x\",\"calls.count\":900}}";
    host.storage
        .write(&path, text.as_bytes())
        .map_err(|_| "the file is written")?;
    let refused = |import: &ImportResult| {
        let mut names: Vec<String> = import
            .refused
            .iter()
            .map(|entry| entry.name.clone())
            .collect();
        names.sort();
        names
    };
    let import = host.run(ImportCommand::NAME, r#"{"path":"user:player/import.json"}"#);
    let import = import.result_as::<ImportResult>().ok_or("what was posed")?;
    assert_eq!(import.posed, 1, "{import:?}");
    assert_eq!(
        refused(import),
        ["calls.count", "calls.steps"],
        "{import:?}"
    );
    // The same file again: nothing changes, nothing is posed, each refusal said once again.
    let again = host.run(ImportCommand::NAME, r#"{"path":"user:player/import.json"}"#);
    let again = again.result_as::<ImportResult>().ok_or("what was posed")?;
    assert_eq!(again.posed, 0, "{again:?}");
    assert_eq!(refused(again), ["calls.count", "calls.steps"], "{again:?}");
    Ok(())
}

#[test]
fn a_setting_written_twice_is_named_by_its_refusal() -> Outcome {
    let mut host = Host::new(Start::default());
    let path = StoragePath::new(StorageRoot::User, "player/import.json").ok_or("a path")?;
    let text = "{\"format\":\"t3dd.settings.v1\",\"values\":{\"calls.count\":5,\"calls.count\":6}}";
    host.storage
        .write(&path, text.as_bytes())
        .map_err(|_| "the file is written")?;
    let import = host.run(ImportCommand::NAME, r#"{"path":"user:player/import.json"}"#);
    let import = import.result_as::<ImportResult>().ok_or("what was posed")?;
    let names: Vec<&str> = import
        .refused
        .iter()
        .map(|entry| entry.name.as_str())
        .collect();
    assert_eq!(names, ["calls.count"], "{import:?}");
    Ok(())
}

#[test]
fn an_import_counts_what_its_swap_poses() -> Outcome {
    let mut host = Host::new(Start::default());
    // A value the swap of a file checks by its own rules, which a write by a command checks
    // otherwise: a name of a profile for the selector.
    let path = StoragePath::new(StorageRoot::User, "player/import.json").ok_or("a path")?;
    let text =
        "{\"format\":\"t3dd.settings.v1\",\"values\":{\"calls.tier\":\"nope\",\"calls.count\":7}}";
    host.storage
        .write(&path, text.as_bytes())
        .map_err(|_| "the file is written")?;
    let import = host.run(ImportCommand::NAME, r#"{"path":"user:player/import.json"}"#);
    let import = import
        .result_as::<ImportResult>()
        .ok_or("what was posed")?
        .clone();
    // What it says posed is what the session now gives, and what it refused is not there.
    let get = host.run(
        GetCommand::NAME,
        r#"{"names":["calls.tier","calls.count"]}"#,
    );
    let get = get.result_as::<GetResult>().ok_or("the states")?;
    let from_session = get
        .states
        .iter()
        .filter(|state| state.position == "session")
        .count();
    assert_eq!(
        usize::try_from(import.posed)?,
        from_session,
        "{import:?} {get:?}"
    );
    assert_eq!(import.refused.len() + from_session, 2, "{import:?}");
    Ok(())
}

#[test]
fn a_file_of_the_player_read_again_unchanged_swaps_nothing() -> Outcome {
    let mut host = Host::new(Start {
        user_place: true,
        ..Start::default()
    });
    let set = host.run(
        UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"6"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let save = host.run(UserSaveCommand::NAME, "{}");
    assert_eq!(save.status, Status::Done, "{save:?}");
    let reload = host.run(FileReloadCommand::NAME, "{}");
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    let reload = reload.result_as::<FileWritten>().ok_or("the files")?;
    assert_eq!(reload.changed, 0, "{reload:?}");
    Ok(())
}

#[test]
fn a_reading_of_the_player_file_drops_what_was_not_written() -> Outcome {
    let mut host = Host::new(Start {
        user_place: true,
        ..Start::default()
    });
    let set = host.run(
        UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"6"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let save = host.run(UserSaveCommand::NAME, "{}");
    assert_eq!(save.status, Status::Done, "{save:?}");
    // A change not written yet: the file still says 6.
    let later = host.run(
        UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"7"}"#,
    );
    assert_eq!(later.status, Status::Done, "{later:?}");
    let reload = host.run(FileReloadCommand::NAME, "{}");
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    // Read again, the registry holds what the file says.
    assert_eq!(value(&mut host, "calls.count")?, "6");
    Ok(())
}

#[test]
fn a_reading_drops_a_change_of_a_player_file_not_yet_made() -> Outcome {
    // A first start: no file of the player yet.
    let mut host = Host::new(Start {
        user_place: true,
        ..Start::default()
    });
    let set = host.run(
        UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"7"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    // Read again before the write: the file says nothing, the change goes, and with it the
    // write that was due.
    let reload = host.run(FileReloadCommand::NAME, "{}");
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    assert_eq!(value(&mut host, "calls.count")?, "4");
    assert!(
        host.lent.0.user_saves().is_empty(),
        "{:?}",
        host.lent.0.user_saves()
    );
    Ok(())
}

#[test]
fn a_player_file_of_any_name_is_read_as_json() -> Outcome {
    let mut host = Host::new(Start {
        user_place: true,
        user_file: Some("player/prefs.cfg"),
        ..Start::default()
    });
    let set = host.run(
        UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"6"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let save = host.run(UserSaveCommand::NAME, "{}");
    assert_eq!(save.status, Status::Done, "{save:?}");
    // Changed by hand on the disk: read again, as JSON, whatever its name.
    let path = StoragePath::new(StorageRoot::User, "player/prefs.cfg").ok_or("a path")?;
    host.storage
        .write(
            &path,
            b"{\"format\":\"t3dd.settings.v1\",\"values\":{\"calls.count\":9}}",
        )
        .map_err(|_| "the file is written")?;
    let reload = host.run(FileReloadCommand::NAME, "{}");
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    assert_eq!(value(&mut host, "calls.count")?, "9");
    let migrate = host.run(
        FileMigrateCommand::NAME,
        r#"{"path":"user:player/prefs.cfg"}"#,
    );
    assert_eq!(migrate.status, Status::Done, "{migrate:?}");
    assert_eq!(value(&mut host, "calls.count")?, "9");
    // Listed as what it is.
    let list = host.run(FileListCommand::NAME, "{}");
    let list = list.result_as::<FileList>().ok_or("the files")?;
    assert!(
        list.files
            .iter()
            .any(|row| row.path == "user:player/prefs.cfg"
                && row.format == t3dd_base::JSON_EXTENSION_NAME),
        "{list:?}"
    );
    Ok(())
}

#[cfg(not(feature = "author-files"))]
#[test]
fn a_player_file_named_as_an_author_file_is_read_in_a_build_without_them() -> Outcome {
    let mut host = Host::new(Start {
        user_place: true,
        user_file: Some("player/settings.toml"),
        ..Start::default()
    });
    let set = host.run(
        UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"6"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let save = host.run(UserSaveCommand::NAME, "{}");
    assert_eq!(save.status, Status::Done, "{save:?}");
    // Changed by hand on the disk: read again, as JSON.
    let path = StoragePath::new(StorageRoot::User, "player/settings.toml").ok_or("a path")?;
    host.storage
        .write(
            &path,
            b"{\"format\":\"t3dd.settings.v1\",\"values\":{\"calls.count\":9}}",
        )
        .map_err(|_| "the file is written")?;
    let reload = host.run(FileReloadCommand::NAME, "{}");
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    assert_eq!(value(&mut host, "calls.count")?, "9");
    Ok(())
}

#[test]
fn a_change_made_while_the_player_file_is_read_stays() -> Outcome {
    let mut host = Host::new(Start {
        user_place: true,
        ..Start::default()
    });
    let first = host.run(
        UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"7"}"#,
    );
    assert_eq!(first.status, Status::Done, "{first:?}");
    // The reading prepared with that change due, then a change of another setting before its
    // end is applied.
    let reload = with_a_change_during(&mut host, FileReloadCommand::NAME, "{}");
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    assert!(
        reload
            .warnings
            .codes()
            .contains(&t3dd_settings::codes::warnings::CHANGED_DURING_READ),
        "{reload:?}"
    );
    // The most recent change wins: nothing is dropped, the write stays due.
    assert_eq!(value(&mut host, "calls.detail")?, "6");
    assert_eq!(value(&mut host, "calls.count")?, "7");
    assert!(!host.lent.0.user_saves().is_empty());
    Ok(())
}

/// A host whose player's file is written, then changed by hand to `calls.count: 5`: nothing
/// is due, the registry holds what it wrote.
fn player_file_changed_by_hand() -> Outcome<Host> {
    let mut host = Host::new(Start {
        user_place: true,
        ..Start::default()
    });
    let set = host.run(
        UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"6"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let save = host.run(UserSaveCommand::NAME, "{}");
    assert_eq!(save.status, Status::Done, "{save:?}");
    let path = StoragePath::new(StorageRoot::User, "player/settings.json").ok_or("a path")?;
    host.storage
        .write(
            &path,
            b"{\"format\":\"t3dd.settings.v1\",\"values\":{\"calls.count\":5}}",
        )
        .map_err(|_| "the file is written")?;
    assert!(host.lent.0.user_saves().is_empty());
    Ok(host)
}

/// `name` called with `args`, prepared; then `setting.user.set` of `calls.detail` to 6 before
/// its end is applied; every call answered. Gives the answer of the first.
fn with_a_change_during(host: &mut Host, name: &str, args: &str) -> t3dd_command::Envelope {
    let first = queued(host.call(name, args));
    host.lot();
    let change = queued(host.call(
        UserSetCommand::NAME,
        r#"{"name":"calls.detail","value":"6"}"#,
    ));
    host.lot();
    host.settle();
    assert_eq!(host.answer(change).status, Status::Done);
    host.answer(first)
}

#[test]
fn a_change_made_while_a_player_file_with_nothing_due_is_read_stays() -> Outcome {
    let mut host = player_file_changed_by_hand()?;
    let reload = with_a_change_during(&mut host, FileReloadCommand::NAME, "{}");
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    assert!(
        reload
            .warnings
            .codes()
            .contains(&t3dd_settings::codes::warnings::CHANGED_DURING_READ),
        "{reload:?}"
    );
    // The most recent change wins: the file is not taken in.
    assert_eq!(value(&mut host, "calls.detail")?, "6");
    assert_eq!(value(&mut host, "calls.count")?, "6");
    assert!(!host.lent.0.user_saves().is_empty());
    Ok(())
}

#[test]
fn a_change_made_while_a_player_file_with_nothing_due_is_migrated_stays() -> Outcome {
    let mut host = player_file_changed_by_hand()?;
    let migrate = with_a_change_during(
        &mut host,
        FileMigrateCommand::NAME,
        r#"{"path":"user:player/settings.json"}"#,
    );
    assert_eq!(migrate.status, Status::Done, "{migrate:?}");
    let codes = migrate.warnings.codes();
    assert!(
        codes.contains(&t3dd_settings::codes::warnings::CHANGED_DURING_READ),
        "{migrate:?}"
    );
    // Not taken in: neither is its change on the disk, the value of the file (5) is not run.
    assert!(
        !codes.contains(&t3dd_settings::codes::warnings::FILE_CHANGED_ON_DISK),
        "{migrate:?}"
    );
    assert_eq!(value(&mut host, "calls.detail")?, "6");
    assert_eq!(value(&mut host, "calls.count")?, "6");
    assert!(!host.lent.0.user_saves().is_empty());
    Ok(())
}

#[test]
fn a_migration_dropped_for_a_change_during_it_says_it_once() -> Outcome {
    let mut host = player_file_changed_by_hand()?;
    // A write due as well: the file is migrated whole, against nothing.
    let due = host.run(
        UserSetCommand::NAME,
        r#"{"name":"calls.quality","value":"3"}"#,
    );
    assert_eq!(due.status, Status::Done, "{due:?}");
    let migrate = with_a_change_during(
        &mut host,
        FileMigrateCommand::NAME,
        r#"{"path":"user:player/settings.json"}"#,
    );
    assert_eq!(migrate.status, Status::Done, "{migrate:?}");
    let codes = migrate.warnings.codes();
    // Not taken in: neither is its change on the disk.
    assert!(
        codes.contains(&t3dd_settings::codes::warnings::CHANGED_DURING_READ),
        "{migrate:?}"
    );
    assert!(
        !codes.contains(&t3dd_settings::codes::warnings::FILE_CHANGED_ON_DISK),
        "{migrate:?}"
    );
    let report = migrate
        .result_as::<t3dd_settings::commands::forms::MigrateResult>()
        .ok_or("the report")?;
    assert_eq!(report.file.changed, 0, "{report:?}");
    assert_eq!(value(&mut host, "calls.quality")?, "3");
    assert_eq!(value(&mut host, "calls.detail")?, "6");
    assert!(!host.lent.0.user_saves().is_empty());
    Ok(())
}

#[test]
fn a_name_given_is_not_repeated_by_its_prefix() -> Outcome {
    let mut host = Host::new(Start::default());
    host.main_world_born();
    let get = host.run(
        GetCommand::NAME,
        r#"{"names":["calls.steps@0"],"prefix":"calls.steps"}"#,
    );
    let get = get.result_as::<GetResult>().ok_or("the states")?;
    // Every row of the setting, its common value included, each once: those the setting named
    // alone gives.
    let whole = host.run(GetCommand::NAME, r#"{"names":["calls.steps"]}"#);
    let whole = whole.result_as::<GetResult>().ok_or("the states")?;
    let targets = |page: &GetResult| {
        let mut targets: Vec<String> = page
            .states
            .iter()
            .filter(|state| state.name == "calls.steps")
            .map(|state| state.target.clone())
            .collect();
        targets.sort();
        targets
    };
    assert!(targets(whole).len() > 1, "{whole:?}");
    assert_eq!(targets(get), targets(whole), "{get:?}");
    Ok(())
}

#[cfg(not(feature = "author-files"))]
#[test]
fn a_build_without_author_files_refuses_one_before_any_job() {
    let mut host = Host::new(Start::default());
    let migrate = host.run(
        FileMigrateCommand::NAME,
        &crate::host::path_args(&crate::host::project_file_text()),
    );
    assert_eq!(
        migrate.error_code(),
        Some(t3dd_settings::codes::AUTHOR_FILES_ABSENT),
        "{migrate:?}"
    );
    // Refused at its preparation: no job ran for it.
    assert_eq!(host.spawned(FileMigrateCommand::NAME), 0);
}

#[test]
fn a_listed_fact_reads_back() -> Outcome {
    // Each fact the list gives, replayed by `--fact name=value`, gives the same fact back
    // (`docs/design/reglages.md`, amendment 19, points 55 (b) and 56 (d)): two levels of cores
    // with all their keys, a text that looks like a number, a real, a boolean, a count. A fact
    // absent is not held by the registry, so not listed; its text is tested by its writer.
    let mut host = Host::new(Start::default());
    let simulate = host.run(
        FactSimulateCommand::NAME,
        r#"{"facts":[
            {"name":"cpu.levels","value":"[{\"name\": \"big\", \"available\": 3, \"max\": 4, \"l1d_bytes\": 65536, \"l2_bytes\": 4194304, \"cores_per_l2\": 2}, {\"name\": \"little\", \"available\": 4, \"max\": 6, \"l1d_bytes\": 32768, \"l2_bytes\": 2097152, \"cores_per_l2\": 3}]"},
            {"name":"os","value":"\"8\""},
            {"name":"cpu.quota","value":"1.0"},
            {"name":"power.low_power_mode","value":"true"},
            {"name":"cpu.allowed_units","value":"6"}
        ]}"#,
    );
    assert_eq!(simulate.status, Status::Done, "{simulate:?}");
    let list = host.run(FactListCommand::NAME, "{}");
    let list = list.result_as::<FactList>().ok_or("the facts")?;
    let arguments: Vec<String> = list
        .facts
        .iter()
        .map(|row| format!("--fact={}={}", row.name, row.value))
        .collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let registry = host.lent.0.registry();
    let read = t3dd_settings::file::read_command_line(
        &arguments,
        registry.decl_index(),
        registry.registry_settings(),
    );
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    let held: Vec<(&str, &FactValue)> = registry.facts().iter().collect();
    for name in [
        fact_names::CPU_LEVELS,
        fact_names::OS,
        fact_names::CPU_QUOTA,
        fact_names::POWER_LOW_POWER_MODE,
        fact_names::CPU_ALLOWED_UNITS,
    ] {
        assert!(
            held.iter().any(|(held, _)| *held == name),
            "{name}: {held:?}"
        );
    }
    let read_back: Vec<(&str, &FactValue)> = read
        .facts
        .iter()
        .map(|(name, value)| (&**name, value))
        .collect();
    assert_eq!(read_back, held);
    Ok(())
}
