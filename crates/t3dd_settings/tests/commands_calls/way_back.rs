//! What a destructive command `setting.*` takes away comes back by the call its answer names
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/201-reglages-decision-023-destructrice.md`):
//! the values of the session and of the player by values, the files by the copy kept of them.

use serde_json::{Value, json};
use t3dd_base::test_support::Outcome;
use t3dd_command::{Envelope, Status};
use t3dd_settings::commands::commands::{
    ClearCommand, ExportCommand, FactClearCommand, FactListCommand, FactSimulateCommand,
    ImportCommand, SetCommand, UserClearCommand, UserSetCommand,
};

use crate::host::{Host, Start};

/// Runs `name`, which must be done, its job too.
#[track_caller]
fn done(host: &mut Host, name: &str, args: &str) -> Envelope {
    let mut answer = host.run(name, args);
    if answer.status == Status::Pending {
        host.settle();
        answer = host.answer(answer.invocation);
    }
    assert_eq!(answer.status, Status::Done, "{name} {args}: {answer:?}");
    answer
}

/// The way back `answer` names, as its caller reads it.
fn way_back(host: &Host, answer: &Envelope) -> Value {
    answer.json_value(&host.commands)["way_back"].clone()
}

/// Plays the way back `answer` names.
#[track_caller]
fn undo(host: &mut Host, answer: &Envelope) -> Outcome<Envelope> {
    let way_back = way_back(host, answer);
    let command = way_back["command"]
        .as_str()
        .ok_or_else(|| format!("no way back: {way_back} {answer:?}"))?;
    Ok(done(host, command, &way_back["args"].to_string()))
}

/// Every value a source writes and what writes it, and the facts of the machine.
fn values(host: &mut Host) -> Outcome<String> {
    let export = done(
        host,
        ExportCommand::NAME,
        r#"{"include":"explicit","with_provenance":true}"#,
    );
    let facts = done(host, FactListCommand::NAME, "{}");
    let mut facts = facts.json_value(&host.commands)["result"]["facts"].take();
    // A fact given once stays listed, without a value.
    if let Some(facts) = facts.as_array_mut() {
        facts.retain(|fact| fact["value"] != "null");
    }
    Ok(format!(
        "{} {facts}",
        export.json_value(&host.commands)["result"]
    ))
}

/// Plays `calls` one after the other, each of which changes a value; then undoes each, the last
/// first, every state met again on the way; then does and undoes the last once more.
#[track_caller]
fn round_trips(host: &mut Host, calls: &[(&str, &str)]) -> Outcome {
    let mut met = Vec::new();
    for (name, args) in calls {
        let before = values(host)?;
        let answer = done(host, name, args);
        assert_ne!(values(host)?, before, "{name} {args}: it changes something");
        met.push((before, answer));
    }
    while let Some((before, answer)) = met.pop() {
        let (name, args) = calls[met.len()];
        let after = values(host)?;
        let undone = undo(host, &answer)?;
        assert_eq!(values(host)?, before, "{name} {args}: put back");
        undo(host, &undone)?;
        assert_eq!(values(host)?, after, "{name} {args}: done again");
        undo(host, &answer)?;
        assert_eq!(values(host)?, before, "{name} {args}: put back again");
    }
    Ok(())
}

/// A host with a place for the player's file.
fn with_player() -> Host {
    Host::new(Start {
        user_place: true,
        ..Start::default()
    })
}

/// A value of the session or of the player, set over another or over none, removed one by one or
/// all at once. Faults this test is made to see: the value of before said absent; a value removed by
/// a call that removes several left out of the way back.
#[test]
fn session_set_way_back_round_trips() -> Outcome {
    for (set, clear) in [
        (SetCommand::NAME, ClearCommand::NAME),
        (UserSetCommand::NAME, UserClearCommand::NAME),
    ] {
        round_trips(
            &mut with_player(),
            &[
                (set, r#"{"name":"calls.count","value":"21"}"#),
                (set, r#"{"name":"calls.count","value":"22"}"#),
                (set, r#"{"name":"calls.detail","value":"5"}"#),
                (clear, r#"{"names":["calls.count"]}"#),
                (set, r#"{"name":"calls.count","value":"23"}"#),
                (clear, r#"{"all":true}"#),
            ],
        )?;
    }
    Ok(())
}

/// A call that changes nothing names no way back: playing one would take away a value the call
/// never gave. Fault this test is made to see: nothing taken away not
/// said, and the way back of the declaration answered whatever the status.
#[test]
fn a_call_that_changes_nothing_names_no_way_back() {
    let mut host = with_player();
    done(
        &mut host,
        SetCommand::NAME,
        r#"{"name":"calls.count","value":"21"}"#,
    );
    for (name, args) in [
        (SetCommand::NAME, r#"{"name":"calls.count","value":"21"}"#),
        (ClearCommand::NAME, r#"{"names":["calls.detail"]}"#),
        (
            ImportCommand::NAME,
            r#"{"values":[{"name":"calls.count","value":"21"}]}"#,
        ),
        (FactClearCommand::NAME, "{}"),
    ] {
        let answer = host.run(name, args);
        assert!(
            matches!(answer.status, Status::Done | Status::Unchanged),
            "{name}: {answer:?}"
        );
        assert!(way_back(&host, &answer).is_null(), "{name}: {answer:?}");
    }
}

/// A dry run says how the call would be undone, as its declaration does: it knows nothing of what it
/// would take. Fault this test is made to see: nothing taken away said for the dry run itself.
#[test]
fn a_dry_run_keeps_the_way_back_of_the_declaration() -> Outcome {
    let mut host = with_player();
    done(
        &mut host,
        UserSetCommand::NAME,
        r#"{"name":"calls.detail","value":"5"}"#,
    );
    for (name, args) in [
        (
            UserSetCommand::NAME,
            r#"{"name":"calls.count","value":"21"}"#,
        ),
        (UserClearCommand::NAME, r#"{"names":["calls.detail"]}"#),
        (
            ImportCommand::NAME,
            r#"{"values":[{"name":"calls.count","value":"21"}]}"#,
        ),
    ] {
        let declared: Value = serde_json::from_slice(&host.commands.describe(name)?)?;
        let answer = host.run_dry(name, args);
        assert_eq!(answer.status, Status::Done, "{name}: {answer:?}");
        assert!(!declared["way_back"].is_null(), "{name}");
        assert_eq!(way_back(&host, &answer), declared["way_back"], "{name}");
    }
    Ok(())
}

/// An import over values, and where there was none, undone in one call; the values it refuses are
/// left out. Faults this test is made to see: a value that was absent left in place; `clear`
/// forgotten by the import.
#[test]
fn import_way_back_round_trips() -> Outcome {
    for to in ["session", "user"] {
        let mut host = with_player();
        let import = |values: Value, clear: Value| {
            json!({"values": values, "clear": clear, "to": to}).to_string()
        };
        let first = import(
            json!([{"name": "calls.count", "value": "21"}, {"name": "duo.low", "value": "3"}]),
            json!([]),
        );
        // One value replaced, one added, one removed.
        let second = import(
            json!([{"name": "calls.count", "value": "22"}, {"name": "calls.detail", "value": "5"}]),
            json!(["duo.low"]),
        );
        round_trips(
            &mut host,
            &[
                (ImportCommand::NAME, &first),
                (ImportCommand::NAME, &second),
            ],
        )?;
        let refused = import(
            json!([{"name": "calls.count", "value": "9"}, {"name": "calls.none", "value": "5"}]),
            json!([]),
        );
        let answer = done(&mut host, ImportCommand::NAME, &refused);
        assert!(
            !way_back(&host, &answer).to_string().contains("calls.none"),
            "{answer:?}"
        );
        undo(&mut host, &answer)?;
    }
    Ok(())
}

/// A fact simulated over the one read or over another simulation, then given back. Fault this test is
/// made to see: a simulation replaced by another given back to the machine.
#[test]
fn fact_simulate_and_clear_undo_each_other() -> Outcome {
    let simulate = FactSimulateCommand::NAME;
    let mut host = Host::new(Start::default());
    // A fact that gives back means applies at once, so that each state is read as soon as it is made.
    let at_once = r#"{"name":"setting.fact_settle_ms","value":"0"}"#;
    done(&mut host, SetCommand::NAME, at_once);
    round_trips(
        &mut host,
        &[
            (
                simulate,
                r#"{"facts":[{"name":"cpu.allowed_units","value":"2"}]}"#,
            ),
            (
                simulate,
                r#"{"facts":[{"name":"cpu.allowed_units","value":"6"},{"name":"memory.total_bytes","value":"4294967296"}]}"#,
            ),
            (
                FactClearCommand::NAME,
                r#"{"names":["memory.total_bytes"]}"#,
            ),
            (FactClearCommand::NAME, "{}"),
        ],
    )
}

#[cfg(feature = "author-files")]
mod files {
    //! The files, put back from their copy.

    use std::collections::BTreeMap;

    use serde_json::json;
    use t3dd_base::test_support::Outcome;
    use t3dd_command::persist::{PersistOptions, replace_files};
    use t3dd_command::{
        BACKUP_RESTORE, FileWrite, PersistSync, StorageCalls, StoragePath, StorageRoot,
    };
    use t3dd_settings::PROJECT_FILE;
    use t3dd_settings::commands::SETTING_COMMANDS;
    use t3dd_settings::commands::commands::{
        AllProjectsClearCommand, AllProjectsSetCommand, ExportCommand, FactSimulateCommand,
        FileMergeCommand, FileMigrateCommand, FileReloadCommand, ImportCommand, MatchClearCommand,
        MatchSetCommand, OrderSetCommand, PlatformClearCommand, PlatformCreateCommand,
        PlatformRemoveCommand, PlatformSetCommand, ProfileClearCommand, ProfileCreateCommand,
        ProfileRemoveCommand, ProfileSetCommand, ProjectClearCommand, ProjectSetCommand,
        SaveCommand, SchemaGenerateCommand, SetCommand, UserCreateCommand, UserRemoveCommand,
        UserSaveCommand, UserSetCommand,
    };

    use super::{done, undo, values, way_back};
    use crate::author::{FILES, SHAPED};
    use crate::host::{Host, Start, project_path, value};

    /// A host with every kind of file the commands write.
    fn with_files() -> Host {
        let host = Host::new(Start {
            project: Some(SHAPED),
            files: FILES,
            user_place: true,
            config_folder: true,
            ..Start::default()
        });
        for (name, text) in [
            ("a.base.toml", "format = \"t3dd.settings.v1\"\n"),
            (
                "a.toml",
                "format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.count\" = 8\n",
            ),
            (
                "a.theirs.toml",
                "format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.quality\" = 2\n",
            ),
            (
                "merged.toml",
                "format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.count\" = 1\n",
            ),
            ("export.json", "{}"),
            ("schema.json", "{}"),
        ] {
            host.put(&project_path(name), text);
        }
        host
    }

    /// Every file but the copies kept.
    fn files(host: &Host) -> BTreeMap<String, String> {
        host.storage
            .snapshot()
            .into_iter()
            .filter(|(path, _)| path.root != StorageRoot::Backup)
            .map(|(path, bytes)| (path.to_text(), String::from_utf8_lossy(&bytes).into_owned()))
            .collect()
    }

    /// A command that writes files: the calls made first, its name, its arguments.
    type Written = (
        &'static [(&'static str, &'static str)],
        &'static str,
        &'static str,
    );

    /// A second platform.
    const WIDE: (&str, &str) = (
        PlatformCreateCommand::NAME,
        r#"{"platform":"wide","conditions":[{"fact":"os","equals":"linux"}]}"#,
    );
    /// A value of all the projects.
    const EVERYWHERE: (&str, &str) = (
        AllProjectsSetCommand::NAME,
        r#"{"name":"calls.count","value":"5"}"#,
    );
    /// A second profile of the player.
    const GUEST: (&str, &str) = (UserCreateCommand::NAME, r#"{"profile":"guest"}"#);
    /// A value of the player.
    const COUNTED: (&str, &str) = (
        UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"6"}"#,
    );

    /// Each command whose way back is the copy of its files, over a file that exists.
    const WRITTEN: &[Written] = &[
        (
            &[],
            ProjectSetCommand::NAME,
            r#"{"name":"calls.count","value":"9"}"#,
        ),
        (
            &[],
            ProjectClearCommand::NAME,
            r#"{"names":["calls.count"]}"#,
        ),
        (
            &[EVERYWHERE],
            AllProjectsSetCommand::NAME,
            r#"{"name":"calls.count","value":"3"}"#,
        ),
        (
            &[EVERYWHERE],
            AllProjectsClearCommand::NAME,
            r#"{"names":["calls.count"]}"#,
        ),
        (
            &[],
            PlatformSetCommand::NAME,
            r#"{"platform":"small","name":"calls.count","value":"5"}"#,
        ),
        (
            &[],
            PlatformClearCommand::NAME,
            r#"{"platform":"small","names":["calls.count"]}"#,
        ),
        (&[], PlatformRemoveCommand::NAME, r#"{"platform":"small"}"#),
        (
            &[],
            MatchSetCommand::NAME,
            r#"{"platform":"small","conditions":[{"fact":"os","equals":"linux"}]}"#,
        ),
        (
            &[],
            MatchClearCommand::NAME,
            r#"{"platform":"small","all":true}"#,
        ),
        (
            &[WIDE],
            OrderSetCommand::NAME,
            r#"{"order":["wide","small"]}"#,
        ),
        (
            &[],
            ProfileSetCommand::NAME,
            r#"{"selector":"calls.tier","profile":"high","values":[{"name":"calls.quality","value":"7"}]}"#,
        ),
        (
            &[],
            ProfileClearCommand::NAME,
            r#"{"selector":"calls.tier","profile":"high","all":true}"#,
        ),
        (
            &[],
            ProfileRemoveCommand::NAME,
            r#"{"selector":"calls.tier","profile":"high"}"#,
        ),
        (
            &[],
            ExportCommand::NAME,
            r#"{"path":"project:export.json"}"#,
        ),
        (
            &[],
            SchemaGenerateCommand::NAME,
            r#"{"path":"schema.json"}"#,
        ),
        (
            &[],
            FileMergeCommand::NAME,
            r#"{"base":"project:a.base.toml","ours":"project:a.toml","theirs":"project:a.theirs.toml","out":"project:merged.toml"}"#,
        ),
        (
            &[GUEST, (UserSaveCommand::NAME, r#"{"profile":"guest"}"#)],
            UserRemoveCommand::NAME,
            r#"{"profile":"guest"}"#,
        ),
        (
            &[
                COUNTED,
                (UserSaveCommand::NAME, "{}"),
                (
                    UserSetCommand::NAME,
                    r#"{"name":"calls.count","value":"7"}"#,
                ),
            ],
            UserSaveCommand::NAME,
            "{}",
        ),
    ];

    /// Each file a command replaces or removes comes back as it was, byte for byte, then the command
    /// does the same again. Fault this test is made to see: a command that writes without the copy.
    #[test]
    fn file_writes_restore_from_their_copy() -> Outcome {
        for (first, name, args) in WRITTEN {
            let mut host = with_files();
            for (name, args) in *first {
                done(&mut host, name, args);
            }
            let before = files(&host);
            let answer = done(&mut host, name, args);
            let after = files(&host);
            assert_ne!(before, after, "{name}: it writes");
            assert_eq!(
                way_back(&host, &answer)["command"],
                BACKUP_RESTORE,
                "{name}"
            );
            let restored = undo(&mut host, &answer)?;
            assert_eq!(files(&host), before, "{name}: put back");
            // A file put back where there was none is not taken away again by a restore.
            if before.keys().eq(after.keys()) {
                undo(&mut host, &restored)?;
                assert_eq!(files(&host), after, "{name}: done again");
            }
        }
        // No command is left out, but a migration: no older format of these files exists yet.
        for decl in SETTING_COMMANDS.commands {
            let by_copy = matches!(
                decl.way_back,
                Some(t3dd_command::WayBack::Command {
                    command: BACKUP_RESTORE,
                    ..
                })
            );
            let played = WRITTEN.iter().any(|(_, name, _)| *name == decl.name);
            assert_eq!(
                by_copy && decl.name != FileMigrateCommand::NAME,
                played,
                "{}",
                decl.name
            );
        }
        Ok(())
    }

    /// A file of settings put back is in force at once: no call reads it again, and the version the
    /// registry held, kept as what the restore replaced, is not kept a second time. Faults this test
    /// is made to see: a file put back and not read; the version replaced kept twice.
    #[test]
    fn a_file_of_settings_put_back_is_read_again() -> Outcome {
        for (name, args) in [
            (
                ProjectSetCommand::NAME,
                r#"{"name":"calls.count","value":"9"}"#,
            ),
            (PlatformRemoveCommand::NAME, r#"{"platform":"small"}"#),
            (
                AllProjectsSetCommand::NAME,
                r#"{"name":"calls.detail","value":"6"}"#,
            ),
        ] {
            let mut host = with_files();
            done(&mut host, EVERYWHERE.0, EVERYWHERE.1);
            // The platform is in force: what its file gives is seen to go and to come back.
            if name == PlatformRemoveCommand::NAME {
                let facts = r#"{"facts":[{"name":"os","value":"macos"}]}"#;
                done(&mut host, FactSimulateCommand::NAME, facts);
            }
            let before = values(&mut host)?;
            let answer = done(&mut host, name, args);
            let after = values(&mut host)?;
            assert_ne!(after, before, "{name}: it changes a value");
            let (kept, stored) = (host.kept_copies(), host.storage.snapshot());
            let restored = undo(&mut host, &answer)?;
            assert_eq!(values(&mut host)?, before, "{name}: in force again");
            let said = restored.json_value(&host.commands)["result"].clone();
            assert_eq!(said["read_again"], said["files"], "{name}");
            assert_ne!(said["changed"], 0, "{name}");
            let existed = (said["files"].as_array().into_iter().flatten())
                .filter_map(|file| StoragePath::parse(file.as_str()?))
                .filter(|path| stored.contains_key(path))
                .count();
            assert_eq!(host.kept_copies(), kept + existed, "{name}: kept once");
        }
        Ok(())
    }

    /// A file put back that does not read is back all the same, and the answer says what of it is not
    /// in force. Fault this test is
    /// made to see: a restore that fails, its way back lost, for a file that does not read.
    #[test]
    fn a_file_put_back_that_does_not_read_says_so() -> Outcome {
        let mut host = with_files();
        let (path, _) = FILES.first().ok_or("the file of the platform")?;
        let path = project_path(path);
        host.put(&path, "format = [");
        let removed = done(
            &mut host,
            PlatformRemoveCommand::NAME,
            r#"{"platform":"small"}"#,
        );
        let without = value(&mut host, "calls.count")?;
        let answer = undo(&mut host, &removed)?;
        let said = answer.json_value(&host.commands)["result"].clone();
        assert!(files(&host).contains_key(&path.to_text()), "it is back");
        let others: Vec<&str> = (said["files"].as_array().into_iter().flatten())
            .filter_map(|file| file.as_str())
            .filter(|file| *file != path.to_text())
            .collect();
        assert_eq!(said["read_again"], serde_json::json!(others), "{said}");
        assert_eq!(said["refused"][0]["name"], path.to_text(), "{said}");
        assert_eq!(value(&mut host, "calls.count")?, without);
        Ok(())
    }

    /// The group of the copies of `texts`, each held by its file when one call replaced them all.
    fn group_of(host: &Host, texts: &[(&StoragePath, &str)]) -> Outcome<String> {
        let mut files = Vec::new();
        for (path, text) in texts {
            host.put(path, text);
            files.push(FileWrite {
                path,
                bytes: b"another version",
            });
        }
        let written = replace_files(
            &mut StorageCalls::immediate(&*host.storage),
            &files,
            &PersistOptions {
                sync: PersistSync::Full,
                backups_kept: 2,
                keeps_copies: true,
                cut: None,
            },
        )?;
        Ok(written.group.ok_or("a group")?.to_string())
    }

    /// A file put back holds back none of the others when it does not read, and a file of settings
    /// the registry does not hold is read by its place. Faults this test is made to see: a valid
    /// file left out with its neighbour, under one name; a platform put back and not in force.
    #[test]
    fn a_group_put_back_says_each_file_that_is_not_in_force() -> Outcome {
        let mut first = with_files();
        let (path, text) = FILES.first().ok_or("the file of the platform")?;
        let platform = project_path(path);
        let project = project_path(PROJECT_FILE);
        let held = first.file(&project).ok_or("the file of the project")?;
        let broken = "format = [";
        // One call that replaced the two files: the group of their copies.
        let changed = held.replace("format", "# changed\nformat");
        let group = group_of(&first, &[(&project, &changed), (&platform, broken)])?;
        let args = json!({ "group": group }).to_string();
        let answer = done(&mut first, "backup.restore", &args);
        let said = answer.json_value(&first.commands)["result"].clone();
        assert_eq!(said["read_again"], json!([project.to_text()]), "{said}");
        assert_eq!(said["refused"].as_array().map(Vec::len), Some(1), "{said}");
        assert_eq!(said["refused"][0]["name"], platform.to_text(), "{said}");
        // A host that does not hold the platform puts it back: it is in force at once.
        let mut second = Host::new(Start {
            project: Some(SHAPED),
            user_place: true,
            ..Start::default()
        });
        let facts = r#"{"facts":[{"name":"os","value":"macos"}]}"#;
        done(&mut second, FactSimulateCommand::NAME, facts);
        let group = group_of(&second, &[(&platform, *text)])?;
        let args = json!({ "group": group }).to_string();
        let answer = done(&mut second, "backup.restore", &args);
        let said = answer.json_value(&second.commands)["result"].clone();
        assert_eq!(said["read_again"], json!([platform.to_text()]), "{said}");
        assert_eq!(said["refused"], json!([]), "{said}");
        let held = values(&mut second)?;
        assert!(held.contains("platform small"), "{held}");
        Ok(())
    }

    /// What is created is removed by its way back, and the values are again those of before. Fault
    /// this test is made to see: a platform left in the order of the project.
    #[test]
    fn what_is_created_is_removed_by_its_way_back() -> Outcome {
        for (name, args) in [
            WIDE,
            GUEST,
            (
                ProfileCreateCommand::NAME,
                r#"{"selector":"calls.tier","profile":"top","extends":"high"}"#,
            ),
        ] {
            let mut host = with_files();
            let before = values(&mut host)?;
            let listed = |host: &mut Host| -> Outcome<String> {
                let mut said = String::new();
                for list in ["setting.platform.list", "setting.user.list"] {
                    let answer = done(host, list, "{}");
                    said += &answer.json_value(&host.commands)["result"].to_string();
                }
                let profiles = done(host, "setting.profile.list", r#"{"selector":"calls.tier"}"#);
                said += &profiles.json_value(&host.commands)["result"].to_string();
                Ok(said)
            };
            let lists = listed(&mut host)?;
            let answer = done(&mut host, name, args);
            assert_ne!(listed(&mut host)?, lists, "{name}");
            undo(&mut host, &answer)?;
            assert_eq!(listed(&mut host)?, lists, "{name}");
            assert_eq!(values(&mut host)?, before, "{name}");
        }
        Ok(())
    }

    /// A file another tool wrote again is read again: the version the engine held is kept first, and
    /// comes back by its copy; an unchanged file keeps nothing. Faults this test is made to see: the
    /// version held not kept; a copy of a file that did not change.
    #[test]
    fn file_reload_keeps_the_version_another_tool_replaced() -> Outcome {
        for (path, text) in [
            (
                project_path(PROJECT_FILE),
                "format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.count\" = 12\n",
            ),
            (
                StoragePath::new(StorageRoot::User, "player/settings.json").ok_or("a path")?,
                "{\"format\":\"t3dd.settings.v1\",\"values\":{\"calls.count\":12}}",
            ),
        ] {
            let mut host = with_files();
            if path.root == StorageRoot::User {
                done(&mut host, COUNTED.0, COUNTED.1);
                done(&mut host, UserSaveCommand::NAME, "{}");
            }
            let before = value(&mut host, "calls.count")?;
            let kept = host.kept_copies();
            let same = done(&mut host, FileReloadCommand::NAME, "{}");
            assert!(way_back(&host, &same).is_null(), "{same:?}");
            assert_eq!(host.kept_copies(), kept, "nothing changed, nothing kept");
            host.put(&path, text);
            let reload = done(&mut host, FileReloadCommand::NAME, "{}");
            assert_eq!(value(&mut host, "calls.count")?, "12");
            undo(&mut host, &reload)?;
            assert_eq!(value(&mut host, "calls.count")?, before, "{path:?}");
        }
        Ok(())
    }

    /// `setting.save` takes its values out of the session: its way back puts the file back, and the
    /// values it says it took, imported, are in the session again. Fault this test is made to see: a
    /// value taken out and not said.
    #[test]
    fn save_gives_back_the_file_and_the_session() -> Outcome {
        for to in ["project", "user"] {
            let mut host = with_files();
            done(
                &mut host,
                SetCommand::NAME,
                r#"{"name":"calls.count","value":"15"}"#,
            );
            let before = values(&mut host)?;
            let save = done(
                &mut host,
                SaveCommand::NAME,
                &serde_json::json!({"names": ["calls.count"], "to": to}).to_string(),
            );
            assert_ne!(values(&mut host)?, before, "{to}");
            let left = save.json_value(&host.commands)["result"]["left_session"].clone();
            undo(&mut host, &save)?;
            done(
                &mut host,
                ImportCommand::NAME,
                &serde_json::json!({ "values": left }).to_string(),
            );
            assert_eq!(values(&mut host)?, before, "{to}");
        }
        Ok(())
    }
}
