//! The file of the player (`docs/design/reglages.md`, amendment 16, point 9;
//! `docs/design/frame.md`, amendment 7, point 7): a value posed at once, the file written once,
//! `setting.user_save_delay_ms` after the last change; a replayed call writes no file.

use t3dd_base::test_support::Outcome;
use t3dd_base::test_support::allocations_of;
use t3dd_base::{NanoDuration, Nanos};
use t3dd_command::persist::copies_of;
use t3dd_command::{Status, StorageCalls, StoragePath, StorageRoot};
use t3dd_settings::commands::forms::{UserList, UserSaved};

use t3dd_base::NS_PER_MS;

use crate::host::{Host, Start, queued, value};
use t3dd_settings::commands::commands::{
    ClearCommand, FileMigrateCommand, FileReloadCommand, GetCommand, SaveCommand, SetCommand,
    UserCreateCommand, UserListCommand, UserRemoveCommand, UserSaveCommand, UserSetCommand,
};

/// The file of the player the host publishes.
fn player_file() -> Outcome<StoragePath> {
    Ok(StoragePath::new(StorageRoot::User, "player/settings.json").ok_or("a path")?)
}

/// `setting.user_save_delay_ms` as the registry runs it.
fn save_delay_ms(host: &mut Host) -> Outcome<u32> {
    let set = host
        .lent
        .0
        .registry()
        .current(t3dd_settings::commands::FileSettings::DECL, None)
        .ok_or("the settings of the files")?;
    Ok(
        t3dd_reflect::value_as::<t3dd_settings::commands::FileSettings>(set)
            .ok_or("the set of the files")?
            .user_save_delay_ms,
    )
}

#[test]
fn user_file_written_once_after_the_delay() -> Outcome {
    let mut host = Host::new(Start {
        user_place: true,
        ..Start::default()
    });
    let delay = u64::from(save_delay_ms(&mut host)?) * NS_PER_MS;
    // A slider dragged: three values, each posed at once.
    for value in ["1", "2", "3"] {
        let envelope = host.run(
            UserSetCommand::NAME,
            &format!(r#"{{"name":"calls.count","value":"{value}"}}"#),
        );
        assert_eq!(envelope.status, Status::Done, "{envelope:?}");
        host.now = host.now.saturating_add(NanoDuration(delay / 4));
    }
    assert_eq!(value(&mut host, "calls.count")?, "3");
    // Before the delay after the last change, nothing is written.
    host.settle();
    assert_eq!(host.spawned(UserSaveCommand::NAME), 0);
    assert!(host.file(&player_file()?).is_none());
    // Past it, one write.
    host.now = host.now.saturating_add(NanoDuration(delay));
    host.settle();
    assert_eq!(host.spawned(UserSaveCommand::NAME), 1);
    let text = host.file(&player_file()?).ok_or("the player's file")?;
    assert!(text.contains("\"calls.count\": 3"), "{text}");
    assert!(host.lent.0.user_saves().is_empty(), "nothing waits");
    Ok(())
}

#[test]
fn replayed_user_writes_write_no_file() -> Outcome {
    let mut host = Host::new(Start {
        user_place: true,
        ..Start::default()
    });
    let mut replay = host.replay_source();
    let write = queued(host.call_from(
        &mut replay,
        UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"9"}"#,
    ));
    host.settle();
    assert_eq!(host.answer(write).status, Status::Done);
    // The value is posed; no file of the player is marked to write.
    assert!(host.lent.0.user_saves().is_empty());
    // A write of the file asked by a replayed call answers « not written », without a job.
    let save = queued(host.call_from(&mut replay, UserSaveCommand::NAME, "{}"));
    host.settle();
    let envelope = host.answer(save);
    let saved = envelope.result_as::<UserSaved>().ok_or("the answer")?;
    assert!(!saved.written, "{envelope:?}");
    assert_eq!(host.spawned(UserSaveCommand::NAME), 0);
    assert!(host.file(&player_file()?).is_none());
    // A live write during the replay is saved as ever.
    let live = host.run(
        UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"5"}"#,
    );
    assert_eq!(live.status, Status::Done);
    assert_eq!(host.lent.0.user_saves().len(), 1);
    Ok(())
}

/// A write of the user source by a call, live or replayed, as `setting.user.set` makes it.
fn user_write(value: u64) -> t3dd_settings::SettingsEntry {
    t3dd_settings::SettingsEntry::Write(t3dd_settings::WriteRequest {
        target: t3dd_settings::SettingTarget::Ref(
            t3dd_settings::SettingRef {
                set: crate::host::CallSettings::DECL,
                field: t3dd_settings::FieldIndex(0),
            },
            t3dd_settings::Address::Common,
        ),
        value: t3dd_settings::EntryValue::Value(t3dd_settings::SettingValue::Unsigned(value)),
        source: t3dd_settings::Source::User,
        dry_run: false,
    })
}

#[test]
fn user_write_by_call_allocates_nothing_in_steady_state() {
    let mut host = Host::new(Start::default());
    let live = t3dd_command::InvocationId {
        source: t3dd_command::SourceId::live(3),
        seq: 1,
    };
    let replayed = t3dd_command::InvocationId {
        source: t3dd_command::SourceId::replay(1, t3dd_command::SourceId::live(3)),
        seq: 1,
    };
    let commands = &host.commands;
    let service = &mut host.lent.0;
    let mut counts = Vec::new();
    for round in 0..8_u64 {
        let (first, second) = (user_write(round), user_write(round + 50));
        let mut version = None;
        let counted = allocations_of!(|| {
            service.begin_lot(Nanos(round), commands);
            let _ = service.apply_call(live, first);
            let _ = service.apply_call(replayed, second);
            version = service.close_pass(commands);
        });
        if let Some(version) = version {
            service.give_back_version(version);
        }
        service.free_released();
        counts.push(counted);
    }
    // The first rounds size the buffers; then nothing is allocated.
    assert!(counts[4..].iter().all(|count| *count == 0), "{counts:?}");
}

/// A host with the user profile `guest` and its file written; the path of the file.
fn guest_written() -> Outcome<(Host, StoragePath)> {
    let mut host = Host::new(Start {
        user_place: true,
        ..Start::default()
    });
    let created = host.run(UserCreateCommand::NAME, r#"{"profile":"guest"}"#);
    assert_eq!(created.status, Status::Done, "{created:?}");
    let saved = host.run(UserSaveCommand::NAME, r#"{"profile":"guest"}"#);
    let written = saved.result_as::<UserSaved>().ok_or("the file written")?;
    let path = StoragePath::parse(&written.path).ok_or("a path")?;
    assert!(host.file(&path).is_some(), "{saved:?}");
    Ok((host, path))
}

/// Whether the registry holds the user profile `guest`.
fn guest_alive(host: &mut Host) -> Outcome<bool> {
    let list = host.run(UserListCommand::NAME, "{}");
    Ok(list
        .result_as::<UserList>()
        .ok_or("the profiles")?
        .profiles
        .iter()
        .any(|row| row.profile == "guest"))
}

/// The value of `setting.user.follow_platform` for the profile `guest`, as text.
fn guest_follows(host: &mut Host) -> Outcome<String> {
    value(host, "setting.user.follow_platform@user:guest")
}

/// The other value of a boolean, as text.
fn other(text: &str) -> &'static str {
    if text == "true" { "false" } else { "true" }
}

#[test]
fn a_profile_never_written_keeps_its_values_on_a_reading() -> Outcome {
    let mut host = Host::new(Start {
        user_place: true,
        ..Start::default()
    });
    let created = host.run(UserCreateCommand::NAME, r#"{"profile":"guest"}"#);
    assert_eq!(created.status, Status::Done, "{created:?}");
    let chosen = other(&guest_follows(&mut host)?);
    let set = host.run(
        UserSetCommand::NAME,
        &format!(r#"{{"name":"setting.user.follow_platform@user:guest","value":"{chosen}"}}"#),
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    // Read again before its first write: the profile has no file, nothing to read.
    let reload = host.run(FileReloadCommand::NAME, "{}");
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    assert_eq!(guest_follows(&mut host)?, chosen);
    // The write due makes the file, with the value.
    let saved = host.run(UserSaveCommand::NAME, r#"{"profile":"guest"}"#);
    let written = saved.result_as::<UserSaved>().ok_or("the file written")?;
    let path = StoragePath::parse(&written.path).ok_or("a path")?;
    let text = host.file(&path).ok_or("the file of the profile")?;
    assert!(
        text.contains(&format!("\"setting.user.follow_platform\": {chosen}")),
        "{text}"
    );
    Ok(())
}

#[test]
fn a_change_of_a_profile_made_while_it_is_read_stays() -> Outcome {
    let (mut host, path) = guest_written()?;
    // The file of the profile holds no value: taken in, it would give the value back to what
    // the platform says.
    host.storage
        .write(&path, b"{\"format\":\"t3dd.settings.v1\",\"values\":{}}")
        .map_err(|_| "the file is written")?;
    let read = host.run(
        FileReloadCommand::NAME,
        &format!(r#"{{"path":"{}"}}"#, path.to_text()),
    );
    assert_eq!(read.status, Status::Done, "{read:?}");
    let platform = guest_follows(&mut host)?;
    // The profile's only setting given its own entry, at the value it already runs: the
    // effective value stays, the entry is new, a change is due. (No other setting has a value
    // per user profile.) The answer says the value did not change; the profile is marked all
    // the same, and nothing else is due.
    let set = host.run(
        UserSetCommand::NAME,
        &format!(r#"{{"name":"setting.user.follow_platform@user:guest","value":"{platform}"}}"#),
    );
    assert_eq!(set.status, Status::Unchanged, "{set:?}");
    let saves = host.lent.0.user_saves();
    assert!(
        !saves.is_empty() && saves.iter().all(|save| save.profile.is_some()),
        "{saves:?}"
    );
    // The reading prepared with that change due, then a change of the same profile before its
    // end is applied: the other value, which the file, taken in, would not give.
    let reload = queued(host.call(FileReloadCommand::NAME, "{}"));
    host.lot();
    let second = other(&platform);
    let again = queued(host.call(
        UserSetCommand::NAME,
        &format!(r#"{{"name":"setting.user.follow_platform@user:guest","value":"{second}"}}"#),
    ));
    host.lot();
    host.settle();
    let reload = host.answer(reload);
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    assert!(
        reload
            .warnings
            .codes()
            .contains(&t3dd_settings::codes::warnings::CHANGED_DURING_READ),
        "{reload:?}"
    );
    assert_eq!(host.answer(again).status, Status::Done);
    assert_eq!(guest_follows(&mut host)?, second);
    assert!(!host.lent.0.user_saves().is_empty());
    Ok(())
}

#[test]
fn a_migration_of_a_profile_with_a_change_due_takes_the_file() -> Outcome {
    let (mut host, path) = guest_written()?;
    // The file of the profile, written by hand in a form its migration rewrites, read in.
    let held = other(&guest_follows(&mut host)?);
    let text = format!(
        "{{\"format\":\"t3dd.settings.v1\",\"values\":{{\"setting.user.follow_platform\":{held}}}}}"
    );
    host.storage
        .write(&path, text.as_bytes())
        .map_err(|_| "the file is written")?;
    let reload = host.run(
        FileReloadCommand::NAME,
        &format!(r#"{{"path":"{}"}}"#, path.to_text()),
    );
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    assert_eq!(guest_follows(&mut host)?, held);
    // A change not written yet, then the file migrated: the registry takes what the file says.
    let set = host.run(
        UserSetCommand::NAME,
        &format!(
            r#"{{"name":"setting.user.follow_platform@user:guest","value":"{}"}}"#,
            other(held)
        ),
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let migrate = host.run(
        FileMigrateCommand::NAME,
        &format!(r#"{{"path":"{}"}}"#, path.to_text()),
    );
    assert_eq!(migrate.status, Status::Done, "{migrate:?}");
    assert_ne!(
        host.file(&path).ok_or("the file")?,
        text,
        "the migration rewrites it"
    );
    assert_eq!(guest_follows(&mut host)?, held);
    // The change dropped, its write is forgotten.
    assert!(host.lent.0.user_saves().is_empty());
    Ok(())
}

#[test]
fn user_remove_takes_the_file_then_the_profile() -> Outcome {
    let (mut host, path) = guest_written()?;
    let before = host.file(&path).ok_or("the file")?;
    let removed = host.run(UserRemoveCommand::NAME, r#"{"profile":"guest"}"#);
    assert_eq!(removed.status, Status::Done, "{removed:?}");
    assert!(host.file(&path).is_none());
    assert!(!guest_alive(&mut host)?);
    // The last version of the file is kept in the common store of copies.
    let copies = copies_of(&mut StorageCalls::immediate(host.storage.as_ref()), &path)?;
    let last = copies.last().ok_or("a copy kept")?;
    assert_eq!(host.file(last).ok_or("the copy")?, before);
    Ok(())
}

#[test]
fn user_remove_that_fails_keeps_the_profile() -> Outcome {
    let (mut host, path) = guest_written()?;
    // The storage refuses to remove the file of the profile.
    host.storage.fail_removes_ending(Some("guest.json"));
    let removed = host.run(UserRemoveCommand::NAME, r#"{"profile":"guest"}"#);
    assert_eq!(removed.status, Status::Failed, "{removed:?}");
    // The profile stays, with its file: nothing would bring back a profile that left.
    assert!(guest_alive(&mut host)?);
    assert!(host.file(&path).is_some());
    // The file is let go: a later write of the profile runs (it would wait otherwise), and
    // finds the file saying what it would write: kept as it is.
    host.storage.fail_removes_ending(None);
    let saved = host.run(UserSaveCommand::NAME, r#"{"profile":"guest"}"#);
    assert_eq!(saved.status, Status::Done, "{saved:?}");
    assert!(!saved.result_as::<UserSaved>().ok_or("the answer")?.written);
    Ok(())
}

#[test]
fn a_save_of_any_caller_holds_the_file_from_a_removal() -> Outcome {
    let (mut host, path) = guest_written()?;
    let saves = host.spawned(UserSaveCommand::NAME);
    // A save asked by a caller, not by the service: prepared, its job not run yet.
    let save = queued(host.call(UserSaveCommand::NAME, r#"{"profile":"guest"}"#));
    host.lot();
    assert_eq!(host.spawned(UserSaveCommand::NAME), saves + 1);
    // The removal waits for the write that holds the file: no job of its own meanwhile.
    let remove = queued(host.call(UserRemoveCommand::NAME, r#"{"profile":"guest"}"#));
    host.lot();
    assert_eq!(host.spawned(UserRemoveCommand::NAME), 0);
    host.settle();
    assert_eq!(host.answer(save).status, Status::Done);
    assert_eq!(host.answer(remove).status, Status::Done);
    // The file went after the write, never brought back by it.
    assert!(host.file(&path).is_none());
    assert!(!guest_alive(&mut host)?);
    Ok(())
}

#[test]
fn a_replayed_removal_removes_nothing() -> Outcome {
    let (mut host, path) = guest_written()?;
    let mut replay = host.replay_source();
    let remove = queued(host.call_from(
        &mut replay,
        UserRemoveCommand::NAME,
        r#"{"profile":"guest"}"#,
    ));
    host.settle();
    let envelope = host.answer(remove);
    assert_eq!(envelope.status, Status::Unchanged, "{envelope:?}");
    assert!(
        !envelope
            .result_as::<UserSaved>()
            .ok_or("the answer")?
            .written
    );
    assert_eq!(host.spawned(UserRemoveCommand::NAME), 0);
    assert!(host.file(&path).is_some());
    assert!(guest_alive(&mut host)?);
    Ok(())
}

#[test]
fn an_unreadable_file_of_the_player_is_set_aside() -> Outcome {
    let mut host = Host::new(Start {
        user_place: true,
        ..Start::default()
    });
    // Bytes that are no text: the file cannot be read.
    if host
        .storage
        .write(&player_file()?, &[0xff, 0xfe, 0x00])
        .is_err()
    {
        return Err("the file is written".into());
    }
    let set = host.run(
        UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"5"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let save = host.run(UserSaveCommand::NAME, "{}");
    assert_eq!(save.status, Status::Done, "{save:?}");
    let text = host.file(&player_file()?).ok_or("the player's file")?;
    assert!(text.contains("\"calls.count\": 5"), "{text}");
    // The unreadable bytes kept beside it, under the suffix of the setting.
    let suffix: String = serde_json::from_str(&value(
        &mut host,
        t3dd_settings::commands::FileSettings::UNREADABLE_USER_FILE_SUFFIX_NAME,
    )?)?;
    let stem = format!("player/settings.json{suffix}");
    let aside = host
        .storage
        .snapshot()
        .into_iter()
        .find(|(path, _)| path.relative.starts_with(&stem))
        .ok_or("the file set aside")?;
    assert_eq!(aside.1, [0xff, 0xfe, 0x00]);
    Ok(())
}

#[test]
fn writes_of_many_settings_go_all_or_nothing() -> Outcome {
    let mut host = Host::new(Start {
        user_place: true,
        ..Start::default()
    });
    let count = host.run(SetCommand::NAME, r#"{"name":"calls.count","value":"9"}"#);
    assert_eq!(count.status, Status::Done, "{count:?}");
    let title = host.run(SetCommand::NAME, r#"{"name":"calls.title","value":"kept"}"#);
    assert_eq!(title.status, Status::Done, "{title:?}");
    // The user source does not admit the title: nothing is saved, the count stays in the
    // session.
    let save = host.run(
        SaveCommand::NAME,
        r#"{"names":["calls.count","calls.title"],"to":"user"}"#,
    );
    assert_eq!(
        save.error_code(),
        Some(t3dd_settings::codes::SOURCE_NOT_ALLOWED),
        "{save:?}"
    );
    assert!(host.lent.0.user_saves().is_empty());
    let count = host.run(GetCommand::NAME, r#"{"names":["calls.count"]}"#);
    let count = count
        .result_as::<t3dd_settings::commands::forms::GetResult>()
        .ok_or("a state")?;
    let count = count.states.first().ok_or("one state")?;
    assert_eq!(
        (count.value.as_str(), count.position.as_str()),
        ("9", "session")
    );
    // A clear of a name and of a world that does not live: nothing is cleared.
    let clear = host.run(
        ClearCommand::NAME,
        r#"{"names":["calls.count","calls.steps@99"]}"#,
    );
    assert_eq!(clear.status, Status::Failed, "{clear:?}");
    assert_eq!(value(&mut host, "calls.count")?, "9");
    // A save names common values: an address is refused.
    let addressed = host.run(
        SaveCommand::NAME,
        r#"{"names":["calls.count@user:guest"],"to":"user"}"#,
    );
    assert_eq!(
        addressed.error_code(),
        Some(t3dd_settings::codes::ADDRESS_INVALID),
        "{addressed:?}"
    );
    Ok(())
}

#[test]
fn the_service_stops_its_writes_without_a_place() -> Outcome {
    // No place of the files published: the write cannot start, and is not tried again until
    // the next change.
    let mut host = Host::new(Start::default());
    let delay = u64::from(save_delay_ms(&mut host)?) * NS_PER_MS;
    let set = host.run(
        UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"5"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    t3dd_journal::drain();
    let before = t3dd_journal::newest_sequence();
    host.now = host.now.saturating_add(NanoDuration(delay));
    host.settle();
    let [save] = *host.lent.0.user_saves() else {
        return Err("one file".into());
    };
    assert!(!save.writing);
    assert_eq!(save.due, Nanos(u64::MAX));
    assert!(host.lent.0.next_due().is_none());
    // The journal says the stop, and why, once: a second change stops again without a word.
    let stopped = "the files of the player are not written, and not tried again until they \
                   change: the place of the files of the player is not published";
    assert_eq!(said_after(before, stopped), 1);
    let set = host.run(
        UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"6"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    host.now = host.now.saturating_add(NanoDuration(delay));
    host.settle();
    // A mark written after the second stop: once it is read, all that came before it is too,
    // and the stop is still said once.
    let mark = "the second stop is behind this line";
    t3dd_journal::journal!(info, t3dd_settings::CHANNEL, "{}", mark);
    assert_eq!(said_after(before, mark), 1);
    assert_eq!(said_after(before, stopped), 1);
    Ok(())
}

/// How many times the journal says `text` on the channel of the settings after `before`: it
/// is emptied and read again until the count holds, a bounded number of times (an empty
/// holds only what came before its instant).
fn said_after(before: u64, text: &str) -> usize {
    let mut count = 0;
    for _ in 0..JOURNAL_TRIES {
        t3dd_journal::drain();
        let (said, _) =
            t3dd_journal::test_support::messages_after(before, Some(t3dd_settings::CHANNEL));
        count = said.iter().filter(|message| *message == text).count();
        if count > 0 {
            return count;
        }
        std::thread::sleep(JOURNAL_WAIT);
    }
    count
}

/// How many times a test empties and reads the journal before it gives up.
const JOURNAL_TRIES: u32 = 200;

/// How long it waits between two.
const JOURNAL_WAIT: std::time::Duration = std::time::Duration::from_millis(5);

#[test]
fn a_clear_of_all_with_an_unknown_name_clears_nothing() -> Outcome {
    let mut host = Host::new(Start::default());
    let set = host.run(SetCommand::NAME, r#"{"name":"calls.count","value":"9"}"#);
    assert_eq!(set.status, Status::Done, "{set:?}");
    for args in [
        r#"{"all":true,"names":["calls.nope"]}"#,
        r#"{"prefix":"calls.","names":["calls.nope"]}"#,
        r#"{"prefix":"calls.","names":["calls.steps@99"]}"#,
    ] {
        let clear = host.run(ClearCommand::NAME, args);
        assert_eq!(clear.status, Status::Failed, "{args}: {clear:?}");
        assert_eq!(value(&mut host, "calls.count")?, "9", "{args}");
    }
    Ok(())
}

#[test]
fn a_clear_counts_an_entry_once() -> Outcome {
    let mut host = Host::new(Start::default());
    host.main_world_born();
    let set = host.run(SetCommand::NAME, r#"{"name":"calls.steps@0","value":"3"}"#);
    assert_eq!(set.status, Status::Done, "{set:?}");
    // The world 0 named, and the prefix that covers it: one entry.
    let dry = host.run_dry(
        ClearCommand::NAME,
        r#"{"names":["calls.steps@0"],"prefix":"calls."}"#,
    );
    let plan = dry.result_as::<t3dd_command::Plan>().ok_or("the plan")?;
    assert!(plan.summary.starts_with("1 entries"), "{plan:?}");
    Ok(())
}

#[test]
fn a_write_of_the_same_text_keeps_the_file() -> Outcome {
    let mut host = Host::new(Start {
        user_place: true,
        ..Start::default()
    });
    let set = host.run(
        UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"6"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let first = host.run(UserSaveCommand::NAME, "{}");
    assert!(first.result_as::<UserSaved>().ok_or("the answer")?.written);
    let before = host.kept_copies();
    // Nothing changed: not written again, no copy kept.
    let again = host.run(UserSaveCommand::NAME, "{}");
    assert!(
        !again.result_as::<UserSaved>().ok_or("the answer")?.written,
        "{again:?}"
    );
    assert_eq!(host.kept_copies(), before);
    Ok(())
}

#[test]
fn a_save_to_the_player_moves_a_value_out_of_the_session() -> Outcome {
    let mut host = Host::new(Start {
        user_place: true,
        ..Start::default()
    });
    let session = host.run(SetCommand::NAME, r#"{"name":"calls.count","value":"6"}"#);
    assert_eq!(session.status, Status::Done, "{session:?}");
    // The person chose the same value for the player: an entry under the session's.
    let user = host.run(
        UserSetCommand::NAME,
        r#"{"name":"calls.count","value":"6"}"#,
    );
    assert_ne!(user.status, Status::Failed, "{user:?}");
    // The user source holds the value already: the session gives up its entry, and the value
    // comes from the user source. (A guard: a write under the session answers `Done`.)
    let save = host.run(
        SaveCommand::NAME,
        r#"{"names":["calls.count"],"to":"user"}"#,
    );
    assert_eq!(save.status, Status::Done, "{save:?}");
    let get = host.run(GetCommand::NAME, r#"{"names":["calls.count"]}"#);
    let get = get
        .result_as::<t3dd_settings::commands::forms::GetResult>()
        .ok_or("a state")?;
    assert_eq!(
        get.states.first().ok_or("one state")?.position,
        "user",
        "{get:?}"
    );
    Ok(())
}

#[test]
fn a_dry_removal_plans_the_file_it_removes() -> Outcome {
    let (mut host, path) = guest_written()?;
    let dry = host.run_dry(UserRemoveCommand::NAME, r#"{"profile":"guest"}"#);
    let plan = dry.result_as::<t3dd_command::Plan>().ok_or("the plan")?;
    assert!(
        plan.changes
            .iter()
            .any(|change| change.contains(&path.to_text()) && change.starts_with("removes")),
        "{plan:?}"
    );
    assert!(host.file(&path).is_some());
    Ok(())
}
