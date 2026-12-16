//! The commands that write the files of the author, in three times (`docs/design/reglages.md`,
//! amendment 16, point 8): prepared at S2 with the compiler of the profiles, written by a job,
//! applied at S2.

use t3dd_base::test_support::Outcome;
use t3dd_command::Status;
use t3dd_settings::codes;
use t3dd_settings::commands::forms::FileWritten;

use crate::host::{Host, Start, project_path, queued, value};
use t3dd_settings::PROJECT_FILE;
use t3dd_settings::commands::commands::ProjectSetCommand;

/// The project file the tests start from.
const PROJECT: &str =
    "format = \"t3dd.settings.v1\"\n\n# The count of the project.\n[values]\n\"calls.count\" = 7\n";

#[test]
fn project_set_edits_the_file_and_applies_it() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(PROJECT),
        ..Start::default()
    });
    let envelope = host.run(
        ProjectSetCommand::NAME,
        r#"{"name":"calls.count","value":"9"}"#,
    );
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    let written = envelope.result_as::<FileWritten>().ok_or("the files")?;
    assert_eq!(written.files, [crate::host::project_file_text()]);
    let text = host.file(&project_path(PROJECT_FILE)).ok_or("the file")?;
    // The form of the file kept: its comment, its line.
    assert!(text.contains("# The count of the project."), "{text}");
    assert!(text.contains("\"calls.count\" = 9"), "{text}");
    assert_eq!(value(&mut host, "calls.count")?, "9");
    compiler_is_home(&mut host, "the compiler is back")
}

/// Whether the compiler of the profiles is in the service, left where it was; `why` otherwise.
fn compiler_is_home(host: &mut Host, why: &'static str) -> Outcome {
    let service = &mut host.lent.0;
    let compiler = service.take_compiler().ok_or(why)?;
    service.give_back_compiler(compiler);
    Ok(())
}

#[test]
fn author_file_command_waits_for_the_compiler() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(PROJECT),
        ..Start::default()
    });
    let first = queued(host.call(
        ProjectSetCommand::NAME,
        r#"{"name":"calls.count","value":"11"}"#,
    ));
    let second = queued(host.call(
        ProjectSetCommand::NAME,
        r#"{"name":"calls.title","value":"second"}"#,
    ));
    // One batch: the first takes the compiler and starts its job; the second waits, without a
    // job of its own.
    host.lot();
    assert_eq!(host.spawned(ProjectSetCommand::NAME), 1);
    assert!(host.lent.0.take_compiler().is_none(), "the compiler is out");
    host.settle();
    assert_eq!(host.spawned(ProjectSetCommand::NAME), 2);
    assert_eq!(host.answer(first).status, Status::Done);
    assert_eq!(host.answer(second).status, Status::Done);
    // Both edits are in the file: the second read the file the first wrote.
    let text = host.file(&project_path(PROJECT_FILE)).ok_or("the file")?;
    assert!(text.contains("\"calls.count\" = 11"), "{text}");
    assert!(text.contains("\"calls.title\" = \"second\""), "{text}");
    assert_eq!(value(&mut host, "calls.title")?, "\"second\"");
    Ok(())
}

#[test]
fn failed_author_file_job_gives_the_compiler_back() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(PROJECT),
        ..Start::default()
    });
    // The file on the disk became one of a newer engine: never written over.
    host.put(
        &project_path(PROJECT_FILE),
        "format = \"t3dd.settings.v99\"\n",
    );
    let envelope = host.run(
        ProjectSetCommand::NAME,
        r#"{"name":"calls.count","value":"9"}"#,
    );
    assert_eq!(envelope.status, Status::Failed, "{envelope:?}");
    assert_eq!(envelope.error_code(), Some(codes::FILE_VERSION_TOO_NEW));
    compiler_is_home(&mut host, "the end applied gave the compiler back")?;
    assert_eq!(value(&mut host, "calls.count")?, "7");
    Ok(())
}

#[test]
fn pose_refused_after_write_says_so() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(PROJECT),
        ..Start::default()
    });
    // Prepared (checked) while texts of 4 096 bytes are admitted; its job not run yet.
    let write = queued(host.call(
        ProjectSetCommand::NAME,
        r#"{"name":"calls.title","value":"a title of the project longer than sixteen bytes"}"#,
    ));
    host.lot();
    // Before the end is applied, the cap of the texts falls under it: the project file read
    // again with a cap, as a reload from outside the commands brings it.
    let capped = "format = \"t3dd.settings.v1\"\n\n[values]\n\"setting.max_text_bytes\" = 16\n";
    let origin = t3dd_settings::FileOrigin {
        layer: t3dd_settings::FileLayer::Project,
        path: project_path(PROJECT_FILE).to_text().into_boxed_str(),
        content: t3dd_collections::ContentHash::of(capped.as_bytes()),
    };
    let index = host.lent.0.registry().decl_index().clone();
    let parsed = t3dd_settings::file::parse_settings_file(
        capped,
        origin,
        &index,
        &t3dd_settings::RegistrySettings::default(),
    );
    // Prepared against the source the registry holds: the project as it was read.
    let held = t3dd_settings::file::parse_settings_file(
        PROJECT,
        t3dd_settings::FileOrigin {
            layer: t3dd_settings::FileLayer::Project,
            path: project_path(PROJECT_FILE).to_text().into_boxed_str(),
            content: t3dd_collections::ContentHash::of(PROJECT.as_bytes()),
        },
        &index,
        &t3dd_settings::RegistrySettings::default(),
    );
    let held = t3dd_settings::prepare_source(&t3dd_settings::SourceSnapshot::default(), held);
    let prepared = t3dd_settings::prepare_source(&held.snapshot, parsed);
    if host
        .lent
        .0
        .push(t3dd_settings::SettingsEntry::SwapSource(Box::new(prepared)))
        .is_err()
    {
        panic!("the reload is taken");
    }
    // The cap applies at the close of this pass; the job writes the file after it, and its end
    // applied finds the value refused.
    host.lot();
    host.settle();
    let envelope = host.answer(write);
    assert_eq!(
        envelope.error_code(),
        Some(codes::WRITTEN_NOT_APPLIED),
        "{envelope:?}"
    );
    // The line stays in the file, the registry runs the former value.
    let text = host.file(&project_path(PROJECT_FILE)).ok_or("the file")?;
    assert!(text.contains("longer than sixteen bytes"), "{text}");
    assert_eq!(value(&mut host, "calls.title")?, "\"calls\"");
    Ok(())
}

#[test]
fn file_changed_on_disk_is_taken_in() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(PROJECT),
        ..Start::default()
    });
    // Changed by hand, never read again.
    let by_hand = "format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.count\" = 7\n\"calls.title\" = \"by hand\"\n";
    host.put(&project_path(PROJECT_FILE), by_hand);
    let envelope = host.run(
        ProjectSetCommand::NAME,
        r#"{"name":"calls.count","value":"8"}"#,
    );
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    assert!(
        envelope
            .warnings
            .codes()
            .contains(&codes::warnings::FILE_CHANGED_ON_DISK),
        "{envelope:?}"
    );
    // The change made by hand is taken in with the call's.
    assert_eq!(value(&mut host, "calls.title")?, "\"by hand\"");
    assert_eq!(value(&mut host, "calls.count")?, "8");
    Ok(())
}

#[test]
fn dry_run_of_a_file_command_writes_nothing() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(PROJECT),
        ..Start::default()
    });
    let before = host.storage.snapshot();
    let envelope = host.run_dry(
        ProjectSetCommand::NAME,
        r#"{"name":"calls.count","value":"9"}"#,
    );
    assert!(envelope.dry_run, "{envelope:?}");
    assert_ne!(envelope.status, Status::Failed, "{envelope:?}");
    assert_eq!(host.storage.snapshot(), before, "no file touched");
    assert_eq!(value(&mut host, "calls.count")?, "7");
    compiler_is_home(&mut host, "the compiler stayed")?;
    // A value the registry refuses is refused by the dry run too.
    let refused = host.run_dry(
        ProjectSetCommand::NAME,
        r#"{"name":"calls.count","value":"900"}"#,
    );
    assert_eq!(
        refused.error_code(),
        Some(codes::OUT_OF_RANGE),
        "{refused:?}"
    );
    Ok(())
}
