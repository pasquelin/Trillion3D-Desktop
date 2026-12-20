//! A job whose storage answers later (`001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`, point 2): each
//! step runs again from its start until its reads are answered, and finds its work whole; a
//! read that answers later is never a line of its answer.

#[cfg(feature = "author-files")]
use serde_json::json;
use t3dd_base::test_support::Outcome;
use t3dd_command::{Status, StoragePath, StorageRoot};
use t3dd_settings::commands::commands::{
    DiffCommand, FileCheckCommand, ImportCommand, UserSaveCommand,
};
#[cfg(feature = "author-files")]
use t3dd_settings::commands::commands::{GetCommand, MachineCheckCommand, ProjectSetCommand};
use t3dd_settings::commands::forms::{CheckResult, DiffResult, ImportResult, UserSaved};
#[cfg(feature = "author-files")]
use t3dd_settings::commands::forms::{GetResult, MachineCheck};

use crate::host::{Host, Start, value};
#[cfg(feature = "author-files")]
use crate::plain_hosts::project_host;
#[cfg(feature = "author-files")]
use crate::surface::PROJECT;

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
        DiffCommand::NAME,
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

#[cfg(feature = "author-files")]
#[test]
fn machine_check_freezes_once_read() -> Outcome {
    let mut host = project_host(PROJECT);
    let check = host.run_later(MachineCheckCommand::NAME, r#"{"prefix":"calls."}"#);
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
    let mut host = project_host(PROJECT);
    let facts = json!({"prefix": "calls.", "facts": [{"name": t3dd_settings::fact_names::CPU_ALLOWED_UNITS, "value": "16"}]});
    let preview = host.run_later(GetCommand::NAME, &facts.to_string());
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
        FileCheckCommand::NAME,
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
    let import = host.run_later(ImportCommand::NAME, r#"{"path":"user:player/export.json"}"#);
    assert_eq!(import.status, Status::Done, "{import:?}");
    let import = import.result_as::<ImportResult>().ok_or("what was posed")?;
    assert_eq!(import.posed, 1, "{import:?}");
    assert!(import.refused.is_empty(), "{import:?}");
    assert_eq!(value(&mut host, "calls.count")?, "21");
    Ok(())
}

#[test]
fn user_save_writes_once_read() -> Outcome {
    let mut host = crate::exchange::six_for_the_player(None);
    let save = host.run_later(UserSaveCommand::NAME, "{}");
    assert_eq!(save.status, Status::Done, "{save:?}");
    assert!(save.result_as::<UserSaved>().ok_or("the answer")?.written);
    let path = StoragePath::new(StorageRoot::User, "player/settings.json").ok_or("a path")?;
    let text = host.file(&path).ok_or("the player's file")?;
    assert!(text.contains("\"calls.count\": 6"), "{text}");
    Ok(())
}

#[test]
fn user_save_leaves_a_newer_file_that_is_not_utf8_and_retries_nothing() -> Outcome {
    let mut host = crate::exchange::six_for_the_player(None);
    let path = StoragePath::new(StorageRoot::User, "player/settings.json").ok_or("a path")?;
    // A file of a newer engine, with a byte that is not UTF-8.
    let bytes = b"{\"format\":\"t3dd.settings.v9\",\"values\":{\"x.y\":\"\xff\"}}";
    host.storage
        .write(&path, bytes)
        .map_err(|_| "the file is written")?;
    let save = host.run_later(UserSaveCommand::NAME, "{}");
    assert_eq!(save.status, Status::Done, "{save:?}");
    assert!(!save.result_as::<UserSaved>().ok_or("the answer")?.written);
    assert_eq!(host.storage.read(&path).ok(), Some(bytes.to_vec()));
    // Nothing due again: no retry without end.
    assert!(host.lent.0.user_saves().is_empty());
    Ok(())
}

#[cfg(feature = "author-files")]
#[test]
fn author_file_is_written_once_read() -> Outcome {
    use crate::host::project_path;
    use t3dd_settings::PROJECT_FILE;
    let mut host = project_host(PROJECT);
    let set = host.run_later(
        ProjectSetCommand::NAME,
        r#"{"name":"calls.count","value":"9"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let text = host.file(&project_path(PROJECT_FILE)).ok_or("the file")?;
    assert!(text.contains("\"calls.count\" = 9"), "{text}");
    assert_eq!(value(&mut host, "calls.count")?, "9");
    Ok(())
}

/// Another program writes the file of the project at each moment between the start of a command
/// and the copy its write keeps: either the command edits that text, or it answers
/// `command.conflict` and leaves that text in place. Fault seen failing: the write went over the
/// text of the other program, and answered `Done`.
#[cfg(feature = "author-files")]
#[test]
fn a_text_written_by_another_program_meanwhile_is_never_lost() {
    use t3dd_command::CallTicket;

    const BY_HAND: &str = "format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.count\" = 7\n";
    let path = crate::host::project_path(t3dd_settings::PROJECT_FILE);
    let (mut edited, mut refused) = (0, 0);
    for rounds in 0.. {
        let mut host = Host::new(Start::default());
        let first = host.run(
            ProjectSetCommand::NAME,
            r#"{"name":"calls.count","value":"3"}"#,
        );
        assert_eq!(first.status, Status::Done, "{first:?}");
        let copies = host.kept_copies();
        host.storage.answer_later(true);
        let ticket = host.call(
            ProjectSetCommand::NAME,
            r#"{"name":"calls.title","value":"\"new\""}"#,
        );
        let CallTicket::Queued(invocation) = ticket else {
            panic!("a write of a file is never answered at once");
        };
        for _ in 0..rounds {
            host.lot();
            host.storage.release();
            host.commands.service_storage();
            host.run_jobs();
        }
        if host.kept_copies() > copies {
            break;
        }
        host.put(&path, BY_HAND);
        host.settle();
        let answer = host.answer(invocation);
        let text = host.file(&path).unwrap_or_default();
        if answer.status == Status::Done {
            edited += 1;
            assert!(
                text.contains("\"calls.count\" = 7") && text.contains("calls.title"),
                "{rounds}: {text}"
            );
        } else {
            refused += 1;
            assert_eq!(
                answer.error.as_ref().map(|error| error.code()),
                Some(t3dd_command::codes::CONFLICT),
                "{rounds}: {answer:?}"
            );
            assert_eq!(text, BY_HAND, "{rounds}");
        }
    }
    assert!(
        edited > 0 && refused > 0,
        "{edited} edited, {refused} refused"
    );
}

/// A merge written into one of its three versions, which another program writes while it is
/// merged: the text of that program is merged, or stays in place under `command.conflict`. Faults
/// seen failing: the merge went over it and answered `Done`, into ours, then into the base and
/// into theirs.
#[cfg(feature = "author-files")]
#[test]
fn a_merge_into_one_of_its_versions_never_loses_a_text_written_meanwhile() {
    use t3dd_command::CallTicket;
    use t3dd_settings::commands::commands::FileMergeCommand;

    let count = |count: u32| {
        format!("format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.count\" = {count}\n")
    };
    // The versions, the one written, and what its text holds once the text by hand is merged:
    // in ours or theirs alone it wins; a base that differs from both is a conflict kept.
    for (out, theirs, merged_holds) in [
        ("base", 5, "merge_conflict"),
        ("ours", 3, "\"calls.count\" = 7"),
        ("theirs", 3, "\"calls.count\" = 7"),
    ] {
        let target = crate::host::project_path(&format!("settings/{out}.toml"));
        let args = json!({
            "base": "project:settings/base.toml",
            "ours": "project:settings/ours.toml",
            "theirs": "project:settings/theirs.toml",
            "out": format!("project:settings/{out}.toml"),
        })
        .to_string();
        let (mut merged, mut refused) = (0, 0);
        for rounds in 0.. {
            let mut host = Host::new(Start::default());
            for (name, text) in [
                ("base", count(3)),
                ("ours", count(3)),
                ("theirs", count(theirs)),
            ] {
                host.put(
                    &crate::host::project_path(&format!("settings/{name}.toml")),
                    &text,
                );
            }
            let copies = host.kept_copies();
            host.storage.answer_later(true);
            let CallTicket::Queued(invocation) = host.call(FileMergeCommand::NAME, &args) else {
                panic!("a merge is never answered at once");
            };
            for _ in 0..rounds {
                host.lot();
                host.storage.release();
                host.commands.service_storage();
                host.run_jobs();
            }
            if host.kept_copies() > copies {
                break;
            }
            host.put(&target, &count(7));
            host.settle();
            let answer = host.answer(invocation);
            let text = host.file(&target).unwrap_or_default();
            if answer.status == Status::Done {
                merged += 1;
                assert!(text.contains(merged_holds), "{out}, {rounds}: {text}");
            } else {
                refused += 1;
                assert_eq!(
                    answer.error.as_ref().map(|error| error.code()),
                    Some(t3dd_command::codes::CONFLICT),
                    "{out}, {rounds}: {answer:?}"
                );
                assert_eq!(text, count(7), "{out}, {rounds}");
            }
        }
        assert!(
            merged > 0 && refused > 0,
            "{out}: {merged} merged, {refused} refused"
        );
    }
}
