//! The source for all the projects of the person (shown « Global », `all_projects`), through
//! its commands (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, points 4, 5, 7, 8 and 12): under the
//! project, which wins; its file outside every project, edited keeping its form; read by a host
//! of development alone, every command that aims at it elsewhere answering
//! `setting.all_projects_absent`, nothing written, read nor swapped.

use crate::host::Host;
#[cfg(not(feature = "author-files"))]
use crate::host::Start;
use serde_json::json;
use t3dd_base::test_support::Outcome;
#[cfg(not(feature = "author-files"))]
use t3dd_settings::codes;
use t3dd_settings::commands::commands::{
    AllProjectsClearCommand, AllProjectsSetCommand, SaveCommand,
};

/// Calls `name` and checks it is refused with `code`; its message.
fn refused_with(
    host: &mut Host,
    name: &str,
    args: &str,
    code: t3dd_base::ErrorCode,
) -> Outcome<String> {
    let answer = host.run(name, args);
    if answer.error_code() != Some(code) {
        return Err(format!("{name} {args}: {code} expected: {answer:?}").into());
    }
    Ok(answer
        .error
        .as_ref()
        .map(ToString::to_string)
        .unwrap_or_default())
}

/// The calls that write the source for all the projects, each with its arguments.
fn all_projects_writes() -> [(&'static str, serde_json::Value); 3] {
    [
        (
            AllProjectsSetCommand::NAME,
            json!({"name": "calls.count", "value": "5"}),
        ),
        (
            AllProjectsClearCommand::NAME,
            json!({"names": ["calls.count"]}),
        ),
        (
            SaveCommand::NAME,
            json!({"names": ["calls.count"], "to": "all_projects"}),
        ),
    ]
}

/// A build without the files of the author says so first, before any word of the source for
/// all the projects: a shipped game, always built so, answers that.
#[cfg(not(feature = "author-files"))]
#[test]
fn all_projects_commands_say_author_files_absent_first() -> Outcome {
    let mut host = Host::new(Start {
        config_folder: true,
        user_place: true,
        ..Start::default()
    });
    for (name, args) in all_projects_writes() {
        refused_with(
            &mut host,
            name,
            &args.to_string(),
            codes::AUTHOR_FILES_ABSENT,
        )?;
    }
    Ok(())
}

/// The source for all the projects in a build that reads the files of the author.
#[cfg(feature = "author-files")]
mod with_files {
    use super::refused_with;
    use serde_json::json;
    use t3dd_base::HostProfile;
    use t3dd_command::{
        AuthorKind, CallOrigin, CallSource, CallTicket, Envelope, Grants, Status, StoragePath,
    };
    use t3dd_settings::codes;
    use t3dd_settings::commands::commands::{
        AllProjectsClearCommand, AllProjectsSetCommand, DiffCommand, ExportCommand,
        FileCheckCommand, FileListCommand, FileMigrateCommand, FileReloadCommand, ImportCommand,
        ListCommand, ProfileRemoveCommand, ProjectClearCommand, SaveCommand, SetCommand,
        SourceListCommand,
    };
    use t3dd_settings::commands::forms::{
        CheckResult, DiffResult, ExportResult, FileList, FileState, FileWritten, ListResult,
        ProvenanceResult,
    };

    use crate::host::{Host, Start, all_projects_path, value};
    use crate::plain_hosts::player_host;
    use crate::surface::PROJECT;
    use t3dd_base::test_support::Outcome;
    use t3dd_settings::Lookup;

    /// The file for all the projects of the tests: a comment of the person, two values and a choice
    /// of a profile, each on its line.
    const GLOBAL: &str = "format = \"t3dd.settings.v1\"\n\n# My choices, for every project.\n[values]\n\"calls.count\" = 9\n\"calls.title\" = \"mine\"\n";

    /// A host of development with the file for all the projects `global` and the project
    /// `project`, each when given; the folder of configuration given either way.
    fn host_with(global: Option<&'static str>, project: Option<&'static str>) -> Host {
        Host::new(Start {
            project,
            config_folder: true,
            all_projects: global,
            user_place: true,
            ..Start::default()
        })
    }

    /// A headless host (the CI, a bench, a server), its file for all the projects on the disk.
    fn headless() -> Host {
        Host::new(Start {
            profile: Some(HostProfile::Headless),
            config_folder: true,
            all_projects: Some(GLOBAL),
            user_place: true,
            ..Start::default()
        })
    }

    /// The text of the file for all the projects, or why there is none.
    fn global_text(host: &Host) -> Outcome<String> {
        host.file(&all_projects_path())
            .ok_or_else(|| "the file for all the projects".into())
    }

    /// The rows of `setting.file.list`.
    fn file_rows(host: &mut Host) -> Outcome<Vec<t3dd_settings::commands::forms::FileRow>> {
        let listed = host.run(FileListCommand::NAME, "{}");
        Ok(listed
            .result_as::<FileList>()
            .ok_or("a list")?
            .files
            .clone())
    }

    /// A write of the file for all the projects under a value of the project is kept in the file,
    /// and answers `setting.masked` naming the project, which its dry run says first; the project
    /// cleared, the value for all the projects shows. Faults seen failing: the warning absent (the
    /// position of the file for all the projects ranked over the project); the value thrown away.
    #[test]
    fn a_project_value_beats_the_all_projects_one() -> Outcome {
        let mut host = host_with(None, Some(PROJECT));
        let args = json!({"name": "calls.count", "value": "9"}).to_string();
        let plan = crate::surface::plan_changes(&host.run_dry(AllProjectsSetCommand::NAME, &args));
        assert!(
            plan.iter()
                .any(|line| line.starts_with("masked by the project")),
            "{plan:?}"
        );
        let written = host.run(AllProjectsSetCommand::NAME, &args);
        assert_eq!(written.status, Status::Done, "{written:?}");
        assert!(
            written.warnings.codes().contains(&codes::warnings::MASKED),
            "{written:?}"
        );
        assert!(global_text(&host)?.contains("\"calls.count\" = 9"));
        assert_eq!(value(&mut host, "calls.count")?, "7");
        let cleared = host.run(ProjectClearCommand::NAME, r#"{"names":["calls.count"]}"#);
        assert_eq!(cleared.status, Status::Done, "{cleared:?}");
        assert_eq!(value(&mut host, "calls.count")?, "9");
        Ok(())
    }

    /// A command that names the file for all the projects by its path on a headless host answers
    /// `setting.all_projects_absent` and reads nothing: its value never enters, by a reading of
    /// every file either. Fault seen failing: the path read as a file of the session, its value
    /// swapped in.
    #[test]
    fn a_command_by_path_on_the_all_projects_file_outside_development_says_absent() -> Outcome {
        let mut host = headless();
        let path = json!({"path": all_projects_path().to_text()}).to_string();
        for name in [
            FileReloadCommand::NAME,
            FileCheckCommand::NAME,
            FileMigrateCommand::NAME,
        ] {
            let message = refused_with(&mut host, name, &path, codes::ALL_PROJECTS_ABSENT)?;
            assert!(message.contains("headless"), "{name}: {message}");
        }
        let every = host.run(FileReloadCommand::NAME, "{}");
        assert_eq!(every.status, Status::Done, "{every:?}");
        assert_eq!(value(&mut host, "calls.count")?, "4");
        assert_eq!(global_text(&host)?, GLOBAL, "nothing written");
        Ok(())
    }

    /// The file for all the projects named under another case, on a headless host whose disk
    /// ignores the case: every command that reads or migrates a file by its path answers
    /// `setting.all_projects_absent`, its storage answering at once or later. Where the disk
    /// tells the cases apart, it is another file. Fault seen failing: the migration and the check
    /// answered `Done`, the reading again « no file the registry reads ».
    #[test]
    fn the_all_projects_file_under_another_case_is_refused_where_it_is_absent() -> Outcome {
        let known = all_projects_path();
        let other = StoragePath::new(
            known.root,
            &known.relative.to_uppercase().replace(".TOML", ".toml"),
        )
        .ok_or("a path")?;
        assert_ne!(other, known);
        let path = json!({"path": other.to_text()});
        let calls = [
            (FileReloadCommand::NAME, path.clone()),
            (FileCheckCommand::NAME, path.clone()),
            (FileMigrateCommand::NAME, path.clone()),
            (ImportCommand::NAME, path),
            (
                DiffCommand::NAME,
                json!({"a": {"file": other.to_text()}, "b": {"source": "default"}}),
            ),
        ];
        for (name, args) in calls {
            for later in [false, true] {
                let mut host = headless();
                // The same text under both spellings, as a disk that ignores the case gives it.
                host.put(&other, GLOBAL);
                let apart = host.run(name, &args.to_string());
                assert_ne!(
                    apart.error_code(),
                    Some(codes::ALL_PROJECTS_ABSENT),
                    "{name}: {apart:?}"
                );
                let mut host = headless();
                host.put(&other, GLOBAL);
                host.storage.ignore_case(true);
                let refused = if later {
                    host.run_later(name, &args.to_string())
                } else {
                    host.run(name, &args.to_string())
                };
                assert_eq!(
                    refused.error_code(),
                    Some(codes::ALL_PROJECTS_ABSENT),
                    "{name}: {refused:?}"
                );
                assert_eq!(value(&mut host, "calls.count")?, "4", "{name}");
                assert_eq!(global_text(&host)?, GLOBAL, "{name}: nothing written");
            }
        }
        Ok(())
    }

    /// A setting of the simulation never comes from the file for all the projects: its write there
    /// answers `setting.source_not_allowed`, and a line of it in that file is refused at its place
    /// and kept. Fault seen failing: the rule of the derivation adding `all_projects` to it.
    #[test]
    fn simulation_setting_refuses_all_projects() -> Outcome {
        const WITH_SIM: &str = "format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.count\" = 9\n\"sim.gravity\" = false\n";
        let mut host = Host::new(Start {
            config_folder: true,
            all_projects: Some(WITH_SIM),
            simulated: true,
            ..Start::default()
        });
        refused_with(
            &mut host,
            AllProjectsSetCommand::NAME,
            &json!({"name": "sim.gravity", "value": "false"}).to_string(),
            codes::SOURCE_NOT_ALLOWED,
        )?;
        let row = global_row(&mut host)?;
        assert!(
            row.errors
                .iter()
                .any(|error| error.starts_with("line 5, column 1: setting.source_not_allowed")),
            "{row:?}"
        );
        // Another write keeps the refused line where it is.
        let written = host.run(
            AllProjectsSetCommand::NAME,
            &json!({"name": "calls.count", "value": "3"}).to_string(),
        );
        assert_eq!(written.status, Status::Done, "{written:?}");
        assert!(global_text(&host)?.contains("\"sim.gravity\" = false"));
        Ok(())
    }

    /// Changing a value of the file for all the projects changes one line: the comment, the order
    /// and the other values stay, and the version before is kept. Fault seen failing: the file
    /// written again from the values alone.
    #[test]
    fn all_projects_file_keeps_comments() -> Outcome {
        let mut host = host_with(Some(GLOBAL), None);
        let kept = host.kept_copies();
        set_calls_count(&mut host);
        let text = global_text(&host)?;
        let before: Vec<&str> = GLOBAL.lines().collect();
        let after: Vec<&str> = text.lines().collect();
        assert_eq!(before.len(), after.len(), "{text}");
        let changed: Vec<_> = before.iter().zip(&after).filter(|(a, b)| a != b).collect();
        assert_eq!(changed, [(&"\"calls.count\" = 9", &"\"calls.count\" = 5")]);
        assert_eq!(host.kept_copies(), kept + 1, "the version before kept");
        assert!(!text.contains("#:schema"), "no schema named");
        Ok(())
    }

    /// A file for all the projects changed by hand since it was read is never written over: the
    /// write goes on the text on the disk, the change of the person stays, and the answer says the
    /// file changed on the disk. Fault seen failing: the edit made on the text the registry held.
    #[test]
    fn all_projects_file_changed_on_disk_is_not_written_over() -> Outcome {
        let mut host = host_with(Some(GLOBAL), None);
        let by_hand = GLOBAL.replace("\"mine\"", "\"by hand\"");
        host.put(&all_projects_path(), &by_hand);
        let written = set_calls_count(&mut host);
        assert!(
            written
                .warnings
                .codes()
                .contains(&codes::warnings::FILE_CHANGED_ON_DISK),
            "{written:?}"
        );
        let text = global_text(&host)?;
        assert!(text.contains("\"calls.title\" = \"by hand\""), "{text}");
        assert!(text.contains("\"calls.count\" = 5"), "{text}");
        assert_eq!(value(&mut host, "calls.title")?, "\"by hand\"");
        Ok(())
    }

    /// The file for all the projects holds values and choices of profiles only: a section of
    /// profiles or of limits is refused at its place, with why, never applied, and kept in the
    /// file. Fault seen failing: a section of profiles taken as the project's.
    #[test]
    fn all_projects_file_holds_values_and_choices_only() -> Outcome {
        const SHAPED: &str = "format = \"t3dd.settings.v1\"\n\n[select]\n\"calls.tier\" = \"top\"\n\n[profiles.calls_tier.top]\n\"calls.quality\" = 6\n\n[limits]\n\"calls.quality\" = { max = 4 }\n";
        let mut host = host_with(Some(SHAPED), None);
        let check = host.run(
            FileCheckCommand::NAME,
            &json!({"path": all_projects_path().to_text()}).to_string(),
        );
        let findings = &check.result_as::<CheckResult>().ok_or("findings")?.findings;
        let shapes: Vec<(u32, &str)> = findings
            .iter()
            .filter(|finding| {
                finding
                    .message
                    .contains("the all-projects file holds values and choices of profiles only")
            })
            .map(|finding| (finding.line, finding.message.as_str()))
            .collect();
        assert_eq!(shapes.len(), 2, "{findings:?}");
        assert_eq!(shapes[0].0, 6, "{shapes:?}");
        assert_eq!(shapes[1].0, 9, "{shapes:?}");
        // The profile is none of the project's: the choice of it is refused, the quality stays.
        assert_eq!(value(&mut host, "calls.quality")?, "2");
        set_calls_count(&mut host);
        let text = global_text(&host)?;
        assert!(text.contains("[profiles.calls_tier.top]") && text.contains("[limits]"));
        Ok(())
    }

    /// An empty `setting.all_projects_file` (a system without a folder of configuration) means
    /// no such source: a write answers `setting.all_projects_absent`, writes nothing at the root
    /// of the storage of the user, and the list of the files has no row of it. Fault seen
    /// failing: the empty path read as the root of the storage of the user.
    #[test]
    fn an_empty_all_projects_file_setting_means_no_source() -> Outcome {
        let mut host = player_host();
        refused_with(
            &mut host,
            AllProjectsSetCommand::NAME,
            &json!({"name": "calls.count", "value": "5"}).to_string(),
            codes::ALL_PROJECTS_ABSENT,
        )?;
        assert!(
            host.storage
                .snapshot()
                .keys()
                .all(|path| path.root != t3dd_command::StorageRoot::User),
            "nothing written for the person"
        );
        assert!(
            file_rows(&mut host)?
                .iter()
                .all(|row| row.source != "all_projects")
        );
        Ok(())
    }

    /// Every command that aims at the source for all the projects where there is none answers
    /// `setting.all_projects_absent`, its message saying the one reason (the profile of the host,
    /// or the empty setting): nothing written,
    /// the values of a save left in the session. Faults seen failing: a write to the default path,
    /// never read back; a list or a comparison answered empty in silence.
    #[test]
    fn all_projects_commands_say_absent_where_there_is_no_source() -> Outcome {
        for (mut host, reason) in [
            (headless(), "its profile is headless, not development"),
            (player_host(), "setting.all_projects_file is empty"),
        ] {
            let set = host.run(SetCommand::NAME, r#"{"name":"calls.count","value":"6"}"#);
            assert_eq!(set.status, Status::Done, "{set:?}");
            let before = host.storage.snapshot().len();
            for (name, args) in super::all_projects_writes().into_iter().chain([
                (
                    DiffCommand::NAME,
                    json!({"a": {"source": "all_projects"}, "b": {"source": "project"}}),
                ),
                (ListCommand::NAME, json!({"winning_source": "all_projects"})),
            ]) {
                let message = refused_with(
                    &mut host,
                    name,
                    &args.to_string(),
                    codes::ALL_PROJECTS_ABSENT,
                )?;
                assert!(message.ends_with(reason), "{name}: {message}");
            }
            assert_eq!(host.storage.snapshot().len(), before, "nothing written");
            assert_eq!(
                value(&mut host, "calls.count")?,
                "6",
                "the session keeps it"
            );
        }
        Ok(())
    }

    /// An agent granted every class but `admin`.
    fn agent() -> CallSource {
        CallSource::new(
            20,
            CallOrigin::Link,
            Grants::NONE.grant_all(),
            (AuthorKind::Agent, 20),
            false,
        )
    }

    /// The two writes of the file for all the projects check the settings marked `admin` they
    /// name: without the scope `admin`, each waits for a person, its class granted or not. Fault
    /// seen failing: the two commands left out of the gate, the write made.
    #[test]
    fn an_all_projects_write_of_a_marked_setting_waits_for_a_person() -> Outcome {
        let mut host = Host::new(Start {
            marked: true,
            config_folder: true,
            user_place: true,
            ..Start::default()
        });
        let mut caller = agent();
        for (name, args) in [
            (
                AllProjectsSetCommand::NAME,
                json!({"name": "gate.folder", "value": "\"elsewhere\""}),
            ),
            (
                AllProjectsClearCommand::NAME,
                json!({"names": ["gate.folder"]}),
            ),
        ] {
            let envelope: Envelope = match host.call_from(&mut caller, name, &args.to_string()) {
                CallTicket::Ready(envelope) => *envelope,
                CallTicket::Queued(_) => {
                    host.settle();
                    return Err(format!("{name}: run without a person").into());
                }
            };
            assert_eq!(
                envelope.error_code(),
                Some(t3dd_command::codes::NEEDS_CONFIRMATION),
                "{name}: {envelope:?}"
            );
        }
        assert!(host.file(&all_projects_path()).is_none(), "nothing written");
        Ok(())
    }

    /// The provenance of a value of the file for all the projects names its source, its file, by
    /// its logical path, and its line. Fault seen failing: the provenance saying `project`, or no
    /// line.
    #[test]
    fn source_list_names_the_all_projects_file_and_line() -> Outcome {
        let mut host = host_with(Some(GLOBAL), None);
        let listed = host.run(SourceListCommand::NAME, r#"{"name":"calls.count"}"#);
        let rows = &listed
            .result_as::<ProvenanceResult>()
            .ok_or("a provenance")?
            .rows;
        let row = rows.first().ok_or("a row")?;
        let candidate = row.candidates.first().ok_or("a candidate")?;
        assert_eq!(
            candidate.position,
            format!("all_projects, {}", all_projects_path().to_text())
        );
        assert_eq!(candidate.origin, "line 5, column 1");
        assert!(!candidate.masked);
        Ok(())
    }

    /// `setting.list {winning_source: all_projects}` keeps the settings whose effective value comes
    /// from that file, and no other: a setting where it is only a candidate the project masks is
    /// left out. Fault seen failing: the filter keeping every setting the file names.
    #[test]
    fn setting_list_keeps_only_the_winning_source_asked() -> Outcome {
        let mut host = host_with(Some(GLOBAL), Some(PROJECT));
        let listed = host.run(
            ListCommand::NAME,
            &json!({"winning_source": "all_projects", "prefix": "calls."}).to_string(),
        );
        let rows = &listed.result_as::<ListResult>().ok_or("a list")?.rows;
        let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, ["calls.title"], "{listed:?}");
        let unknown = host.run(ListCommand::NAME, r#"{"winning_source":"nowhere"}"#);
        assert_eq!(
            unknown.error_code(),
            Some(t3dd_command::codes::INVALID_ARGUMENTS),
            "{unknown:?}"
        );
        Ok(())
    }

    /// `setting.save {to: all_projects}` writes the file once, keeps the version before, and moves
    /// the values out of the session without changing the value in force. Faults seen failing: the
    /// values written to the project; the values left in the session.
    #[test]
    fn save_to_all_projects_writes_the_file_once_and_leaves_the_session() -> Outcome {
        let mut host = host_with(Some(GLOBAL), None);
        let set = host.run(SetCommand::NAME, r#"{"name":"calls.count","value":"6"}"#);
        assert_eq!(set.status, Status::Done, "{set:?}");
        let kept = host.kept_copies();
        let saved = host.run(
            SaveCommand::NAME,
            r#"{"names":["calls.count"],"to":"all_projects"}"#,
        );
        assert_eq!(saved.status, Status::Done, "{saved:?}");
        assert_eq!(
            saved.result_as::<FileWritten>().ok_or("written")?.files,
            [all_projects_path().to_text()]
        );
        assert_eq!(host.kept_copies(), kept + 1);
        assert!(global_text(&host)?.contains("\"calls.count\" = 6"));
        assert!(
            host.file(&crate::host::project_path(t3dd_settings::PROJECT_FILE))
                .is_none(),
            "nothing written to the project"
        );
        let listed = host.run(SourceListCommand::NAME, r#"{"name":"calls.count"}"#);
        let rows = &listed.result_as::<ProvenanceResult>().ok_or("rows")?.rows;
        let first = rows
            .first()
            .and_then(|row| row.candidates.first())
            .ok_or("a candidate")?;
        assert!(first.position.starts_with("all_projects"), "{first:?}");
        assert_eq!(value(&mut host, "calls.count")?, "6");
        Ok(())
    }

    /// `setting.diff` compares the source for all the projects with another: each setting that
    /// differs, with both values. Faults seen failing: `all_projects` refused as a side; read as
    /// the project.
    #[test]
    fn diff_compares_the_all_projects_source() -> Outcome {
        let mut host = host_with(Some(GLOBAL), Some(PROJECT));
        let diff = host.run(
            DiffCommand::NAME,
            &json!({"a": {"source": "all_projects"}, "b": {"source": "project"}}).to_string(),
        );
        let differences = &diff.result_as::<DiffResult>().ok_or("a diff")?.differences;
        let count = differences
            .iter()
            .find(|difference| difference.name == "calls.count")
            .ok_or("calls.count differs")?;
        assert_eq!(
            (count.a.as_deref(), count.b.as_deref()),
            (Some("9"), Some("7"))
        );
        let title = differences
            .iter()
            .find(|difference| difference.name == "calls.title")
            .ok_or("calls.title differs")?;
        assert_eq!(
            (title.a.as_deref(), title.b.as_deref()),
            (Some("\"mine\""), None)
        );
        Ok(())
    }

    /// An export of the explicit values carries those of the file for all the projects, their
    /// position naming the source and its file, and is applied again by `setting.import`. Faults
    /// seen failing: the entries absent; ranked under the project.
    #[test]
    fn export_explicit_carries_the_all_projects_entries() -> Outcome {
        let mut host = host_with(Some(GLOBAL), None);
        let exported = host.run(
            ExportCommand::NAME,
            r#"{"include":"explicit","with_provenance":true}"#,
        );
        let values = &exported
            .result_as::<ExportResult>()
            .ok_or("an export")?
            .values;
        let count = values
            .iter()
            .find(|entry| entry.name == "calls.count")
            .ok_or("calls.count exported")?;
        assert_eq!(count.value, "9");
        assert_eq!(
            count.position.as_deref(),
            Some(format!("all_projects, {}", all_projects_path().to_text()).as_str())
        );
        let back: Vec<_> = values
            .iter()
            .filter(|entry| entry.name.starts_with("calls."))
            .map(|entry| json!({"name": entry.name, "value": entry.value}))
            .collect();
        let imported = host.run(ImportCommand::NAME, &json!({ "values": back }).to_string());
        assert_eq!(imported.error_code(), None, "{imported:?}");
        assert_eq!(value(&mut host, "calls.count")?, "9");
        Ok(())
    }

    /// `setting.file.list` has one row of the file for all the projects on a host of development:
    /// its source, its path, TOML, its fingerprint, read; none on a headless host. Faults seen
    /// failing: the file absent from the list; listed as the file of the user.
    #[test]
    fn file_list_has_one_all_projects_row() -> Outcome {
        let mut host = host_with(Some(GLOBAL), None);
        let rows: Vec<_> = file_rows(&mut host)?
            .into_iter()
            .filter(|row| row.path == all_projects_path().to_text())
            .collect();
        let [row] = rows.as_slice() else {
            return Err(format!("one row: {rows:?}").into());
        };
        assert_eq!(
            (row.source.as_str(), row.format.as_str(), row.state),
            (
                "all_projects",
                t3dd_settings::AUTHOR_EXTENSION_NAME,
                FileState::Read
            )
        );
        assert!(
            !row.fingerprint.is_empty() && row.errors.is_empty(),
            "{row:?}"
        );
        assert_eq!(row.entries, 2);
        let mut headless = headless();
        assert!(
            file_rows(&mut headless)?
                .iter()
                .all(|row| row.source != "all_projects"),
            "no row on a headless host"
        );
        Ok(())
    }

    /// A list of the file for all the projects past the cap of every list the project sets is
    /// refused at the start, its value never in force, and the row of the file says the refusal.
    /// Fault seen failing: the file for all the projects left out of the judgment at the cap,
    /// its list in force past the cap.
    #[test]
    fn an_all_projects_list_past_the_cap_is_refused_at_the_start() -> Outcome {
        const CAPPED: &str =
            "format = \"t3dd.settings.v1\"\n\n[values]\n\"setting.max_list_items\" = 1\n";
        const LONG: &str =
            "format = \"t3dd.settings.v1\"\n\n[values]\n\"pick.notes\" = [\"a\", \"b\"]\n";
        let mut host = Host::new(Start {
            project: Some(CAPPED),
            config_folder: true,
            all_projects: Some(LONG),
            choices: true,
            ..Start::default()
        });
        assert_eq!(value(&mut host, "pick.notes")?, "[]");
        let row = global_row(&mut host)?;
        assert!(
            row.errors
                .iter()
                .any(|error| error.contains("setting.list_too_long")),
            "{row:?}"
        );
        Ok(())
    }

    /// `setting.all_projects_file` holds an empty text or a file of the author in the storage of
    /// the user: an absolute path, a path of another system, a file that is no TOML are refused
    /// by the pattern of its field, the place in force kept. Fault seen failing: the setting not
    /// checked, `/a/b.toml` taken as `user:a/b.toml`.
    #[test]
    fn the_all_projects_file_setting_is_a_toml_path_of_the_user() -> Outcome {
        let mut host = host_with(Some(GLOBAL), None);
        let json_file = format!(
            "{}/all-projects{}",
            t3dd_user_folders::ENGINE_USER_FOLDER,
            t3dd_base::JSON_EXTENSION
        );
        for text in [
            "/a/b.toml",
            "C:\\a\\b.toml",
            json_file.as_str(),
            "a//b.toml",
            "../b.toml",
        ] {
            let message = refused_with(
                &mut host,
                SetCommand::NAME,
                &json!({"name": t3dd_settings::commands::FileSettings::ALL_PROJECTS_FILE_NAME, "value": text}).to_string(),
                codes::WRONG_TYPE,
            )?;
            assert!(message.contains("pattern"), "{text}: {message}");
        }
        assert_eq!(
            value(
                &mut host,
                t3dd_settings::commands::FileSettings::ALL_PROJECTS_FILE_NAME
            )?,
            format!("\"{}\"", t3dd_settings::commands::ALL_PROJECTS_FILE_PATH)
        );
        let other = format!(
            "{}/other{}",
            t3dd_user_folders::ENGINE_USER_FOLDER,
            t3dd_settings::AUTHOR_EXTENSION
        );
        for text in [other.as_str(), ""] {
            let set = host.run(
                SetCommand::NAME,
                &json!({"name": t3dd_settings::commands::FileSettings::ALL_PROJECTS_FILE_NAME, "value": text}).to_string(),
            );
            assert_eq!(set.error_code(), None, "{text}: {set:?}");
        }
        Ok(())
    }

    /// A profile the file for all the projects chooses is in use: its removal is refused, and
    /// the refusal names that file. Fault seen failing: the choice of the file for all the
    /// projects passed by, the profile removed under it.
    #[test]
    fn a_profile_chosen_in_all_projects_is_in_use() -> Outcome {
        const TIERS: &str =
            "format = \"t3dd.settings.v1\"\n\n[profiles.calls_tier.low]\n\"calls.quality\" = 1\n";
        const CHOOSES: &str =
            "format = \"t3dd.settings.v1\"\n\n[select]\n\"calls.tier\" = \"low\"\n";
        let mut host = host_with(Some(CHOOSES), Some(TIERS));
        assert_eq!(value(&mut host, "calls.quality")?, "1");
        let message = refused_with(
            &mut host,
            ProfileRemoveCommand::NAME,
            &json!({"selector": "calls.tier", "profile": "low"}).to_string(),
            codes::PROFILE_IN_USE,
        )?;
        assert!(
            message.contains(&all_projects_path().to_text()),
            "{message}"
        );
        Ok(())
    }

    /// A file for all the projects removed from the disk, then every file read again: its
    /// values leave, the defaults show again. Fault seen failing: the comparison to the values
    /// held skipping the change of every setting it held, the values left in force.
    #[test]
    fn a_removed_all_projects_file_read_again_leaves_its_values() -> Outcome {
        let mut host = host_with(Some(GLOBAL), None);
        assert_eq!(value(&mut host, "calls.count")?, "9");
        host.storage
            .remove(&all_projects_path())
            .map_err(|error| format!("{error:?}"))?;
        let every = host.run(FileReloadCommand::NAME, "{}");
        assert_eq!(every.error_code(), None, "{every:?}");
        assert_eq!(value(&mut host, "calls.count")?, "4");
        assert_eq!(value(&mut host, "calls.title")?, "\"calls\"");
        Ok(())
    }

    /// A file for all the projects changed on the disk, read again: only the settings whose entry
    /// changed are taken as changed. Faults seen failing: the reading passing the file by; every
    /// setting of it taken as changed.
    #[test]
    fn reloading_the_all_projects_file_swaps_only_what_changed() -> Outcome {
        let mut host = host_with(Some(GLOBAL), None);
        let (topics, mut sorter) = t3dd_command::test_support::listen(
            &host.commands,
            &[t3dd_settings::commands::FILE_CHANGED.name],
            CallSource::interface(71).id(),
        )?;
        host.put(
            &all_projects_path(),
            &GLOBAL.replace("\"calls.count\" = 9", "\"calls.count\" = 8"),
        );
        let reloaded = host.run(
            FileReloadCommand::NAME,
            &json!({"path": all_projects_path().to_text()}).to_string(),
        );
        assert_eq!(reloaded.status, Status::Done, "{reloaded:?}");
        let written = reloaded.result_as::<FileWritten>().ok_or("a reading")?;
        assert_eq!(written.changed, 1, "{written:?}");
        assert_eq!(value(&mut host, "calls.count")?, "8");
        assert_eq!(value(&mut host, "calls.title")?, "\"mine\"");
        // `setting.file.changed` names the source by its rank, one setting changed.
        host.commands.sort_events(&mut sorter);
        let events = host.commands.read_events(&topics, 0, 16).events;
        let rank = u64::from(t3dd_settings::Source::AllProjects.byte());
        assert!(
            events
                .iter()
                .any(|event| event.payload[0] == rank && event.payload[2] == 1),
            "{events:?}"
        );
        // Every file read again: the one for all the projects with them.
        host.put(
            &all_projects_path(),
            &GLOBAL.replace("\"calls.count\" = 9", "\"calls.count\" = 3"),
        );
        let every = host.run(FileReloadCommand::NAME, "{}");
        assert_eq!(every.status, Status::Done, "{every:?}");
        assert_eq!(value(&mut host, "calls.count")?, "3");
        Ok(())
    }

    /// The row of the file for all the projects.
    fn global_row(host: &mut Host) -> Outcome<t3dd_settings::commands::forms::FileRow> {
        Ok(file_rows(host)?
            .into_iter()
            .find(|row| row.source == "all_projects")
            .ok_or("the row of the file for all the projects")?)
    }

    /// Sets `calls.count` to 5 in the file for all the projects, the write done; its answer.
    fn set_calls_count(host: &mut Host) -> Envelope {
        let written = host.run(
            AllProjectsSetCommand::NAME,
            &json!({"name": "calls.count", "value": "5"}).to_string(),
        );
        assert_eq!(written.status, Status::Done, "{written:?}");
        written
    }

    /// Writes bytes that are not text into the file for all the projects.
    fn spoil_all_projects(host: &mut Host) -> Outcome {
        host.storage
            .write(&all_projects_path(), &[0xff, 0xfe, 0x80])
            .map_err(|error| format!("{error:?}"))?;
        Ok(())
    }

    /// The errors of the row of the file for all the projects.
    fn global_errors(host: &mut Host) -> Outcome<Vec<String>> {
        Ok(global_row(host)?.errors)
    }

    /// A file for all the projects read again whose lines a check of their set takes out says
    /// those refusals on its row: the faults of its reading go first, those of the judgment of
    /// its swap after, never written over. Fault seen failing: the faults of the reading put on
    /// the row after the judgment, its refusals lost.
    #[test]
    fn a_line_of_all_projects_refused_by_its_set_stays_on_its_row() -> Outcome {
        const BROKEN: &str =
            "format = \"t3dd.settings.v1\"\n\n[values]\n\"duo.low\" = 9\n\"duo.high\" = 3\n";
        let mut host = host_with(Some(GLOBAL), None);
        host.put(&all_projects_path(), BROKEN);
        let reloaded = host.run(FileReloadCommand::NAME, "{}");
        assert_eq!(reloaded.error_code(), None, "{reloaded:?}");
        let errors = global_errors(&mut host)?;
        assert!(
            errors
                .iter()
                .any(|error| error.contains("setting.invalid_combination")),
            "{errors:?}"
        );
        Ok(())
    }

    /// A file for all the projects that cannot be read, then removed, then read again: its row
    /// says `absent`, never `unreadable` for a file that is no more. Fault seen failing: the
    /// file refused whole taken as an absent file unchanged, nothing swapped.
    #[test]
    fn an_unreadable_all_projects_file_removed_is_absent() -> Outcome {
        let mut host = host_with(Some(GLOBAL), None);
        spoil_all_projects(&mut host)?;
        let reloaded = host.run(FileReloadCommand::NAME, "{}");
        assert_eq!(reloaded.error_code(), None, "{reloaded:?}");
        host.storage
            .remove(&all_projects_path())
            .map_err(|error| format!("{error:?}"))?;
        let reloaded = host.run(FileReloadCommand::NAME, "{}");
        assert_eq!(reloaded.error_code(), None, "{reloaded:?}");
        let row = global_row(&mut host)?;
        assert_eq!(row.state, FileState::Absent, "{row:?}");
        Ok(())
    }

    /// A file for all the projects that cannot be read at all never stops a reading of every
    /// file: the project is read again, and the row of that file says `unreadable`. Fault seen
    /// failing: the call refused whole, the project never read again.
    #[test]
    fn an_unreadable_all_projects_file_never_stops_a_reading_again() -> Outcome {
        let mut host = host_with(Some(GLOBAL), Some(PROJECT));
        spoil_all_projects(&mut host)?;
        host.put(
            &crate::host::project_path(t3dd_settings::PROJECT_FILE),
            &PROJECT.replace("= 7", "= 6"),
        );
        let reloaded = host.run(FileReloadCommand::NAME, "{}");
        assert_eq!(reloaded.error_code(), None, "{reloaded:?}");
        assert_eq!(value(&mut host, "calls.count")?, "6");
        assert_eq!(value(&mut host, "calls.title")?, "\"calls\"");
        let row = global_row(&mut host)?;
        assert_eq!(row.state, FileState::Unreadable, "{row:?}");
        // Unreadable, it holds no text: an empty file is no text unchanged, it is read.
        host.put(&all_projects_path(), "");
        let reloaded = host.run(FileReloadCommand::NAME, "{}");
        assert_eq!(reloaded.error_code(), None, "{reloaded:?}");
        let row = global_row(&mut host)?;
        assert_eq!(row.state, FileState::Read, "{row:?}");
        // Written again, it is read.
        host.put(&all_projects_path(), GLOBAL);
        let reloaded = host.run(FileReloadCommand::NAME, "{}");
        assert_eq!(reloaded.error_code(), None, "{reloaded:?}");
        assert_eq!(value(&mut host, "calls.title")?, "\"mine\"");
        Ok(())
    }

    /// A line of the file for all the projects that a series of values imposed takes out, then
    /// gives back when the imposition itself leaves, is no longer refused on its row. Fault seen
    /// failing: its refusal left on the row, refusals piling up.
    #[test]
    fn a_line_of_all_projects_given_back_leaves_its_row() -> Outcome {
        const CAP: &str = "format = \"t3dd.settings.v1\"\n\n[values]\n\"tilt.cap\" = 10\n";
        let mut host = Host::new(Start {
            config_folder: true,
            all_projects: Some(CAP),
            tilted: true,
            ..Start::default()
        });
        host.main_world_born();
        for _ in 0..2 {
            let registry = host.lent.0.registry_mut();
            let Lookup::Found { key, .. } = registry.decl_index().lookup("tilt.rate") else {
                return Err("tilt.rate".into());
            };
            let mut imposed = t3dd_settings::ImposedValues::new(t3dd_base::TrackId::from_raw(1));
            imposed.push(key, t3dd_settings::SettingValue::Unsigned(50));
            registry
                .impose(t3dd_base::TrackId::MAIN, &imposed, t3dd_base::TickIndex(0))
                .map_err(|error| format!("{error}"))?;
            host.settle();
        }
        let errors = global_errors(&mut host)?;
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(value(&mut host, "tilt.cap@0")?, "10");
        Ok(())
    }
}
