//! The file of the player (`docs/design/reglages.md`, amendment 16, point 9;
//! `docs/design/frame.md`, amendment 7, point 7): a value posed at once, the file written once,
//! `setting.user_save_delay_ms` after the last change; a replayed call writes no file.

use t3dd_base::Nanos;
use t3dd_command::persist::copies_of;
use t3dd_command::{Status, StorageCalls, StoragePath, StorageRoot};
use t3dd_settings::commands::forms::{GetResult, UserList, UserSaved};

use crate::host::{Host, Outcome, Start, queued};

/// Nanoseconds in a millisecond.
const NS_PER_MS: u64 = 1_000_000;

/// The file of the player the host publishes.
fn player_file() -> Result<StoragePath, Box<dyn std::error::Error>> {
    Ok(StoragePath::new(StorageRoot::User, "player/settings.json").ok_or("a path")?)
}

/// `setting.user_save_delay_ms` as the registry runs it.
fn save_delay_ms(host: &mut Host) -> Result<u32, Box<dyn std::error::Error>> {
    let set = host
        .lent
        .service()
        .registry()
        .current(&t3dd_settings::commands::FILE_SET, None)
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
            "setting.user.set",
            &format!(r#"{{"name":"calls.count","value":"{value}"}}"#),
        );
        assert_eq!(envelope.status, Status::Done, "{envelope:?}");
        host.now = Nanos(host.now.0 + delay / 4);
    }
    let get = host.run("setting.get", r#"{"names":["calls.count"]}"#);
    assert_eq!(
        get.result_as::<GetResult>().ok_or("a state")?.states[0].value,
        "3"
    );
    // Before the delay after the last change, nothing is written.
    host.settle();
    assert_eq!(host.spawned("setting.user.save"), 0);
    assert!(host.file(&player_file()?).is_none());
    // Past it, one write.
    host.now = Nanos(host.now.0 + delay);
    host.settle();
    host.settle();
    assert_eq!(host.spawned("setting.user.save"), 1);
    let text = host.file(&player_file()?).ok_or("the player's file")?;
    assert!(text.contains("\"calls.count\": 3"), "{text}");
    assert!(host.lent.service().user_saves().is_empty(), "nothing waits");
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
        "setting.user.set",
        r#"{"name":"calls.count","value":"9"}"#,
    ));
    host.settle();
    assert_eq!(host.answer(write).status, Status::Done);
    // The value is posed; no file of the player is marked to write.
    assert!(host.lent.service().user_saves().is_empty());
    // A write of the file asked by a replayed call answers « not written », without a job.
    let save = queued(host.call_from(&mut replay, "setting.user.save", "{}"));
    host.settle();
    let envelope = host.answer(save);
    let saved = envelope.result_as::<UserSaved>().ok_or("the answer")?;
    assert!(!saved.written, "{envelope:?}");
    assert_eq!(host.spawned("setting.user.save"), 0);
    assert!(host.file(&player_file()?).is_none());
    // A live write during the replay is saved as ever.
    let live = host.run("setting.user.set", r#"{"name":"calls.count","value":"5"}"#);
    assert_eq!(live.status, Status::Done);
    assert_eq!(host.lent.service().user_saves().len(), 1);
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
    let service = host.lent.service();
    let mut counts = Vec::new();
    for round in 0..8_u64 {
        let (first, second) = (user_write(round % 50), user_write(round % 50 + 50));
        let mut version = None;
        let counted = allocation_counter::measure(|| {
            service.begin_lot(Nanos(round), commands);
            let _ = service.apply_call(live, first);
            let _ = service.apply_call(replayed, second);
            version = service.close_pass(commands);
        });
        if let Some(version) = version {
            service.give_back_version(version);
        }
        service.free_released();
        counts.push(counted.count_total);
    }
    // The first rounds size the buffers; then nothing is allocated.
    assert!(counts[4..].iter().all(|count| *count == 0), "{counts:?}");
}

/// A host with the user profile `guest` and its file written; the path of the file.
fn guest_written() -> Result<(Host, StoragePath), Box<dyn std::error::Error>> {
    let mut host = Host::new(Start {
        user_place: true,
        ..Start::default()
    });
    let created = host.run("setting.user.create", r#"{"profile":"guest"}"#);
    assert_eq!(created.status, Status::Done, "{created:?}");
    let saved = host.run("setting.user.save", r#"{"profile":"guest"}"#);
    let written = saved.result_as::<UserSaved>().ok_or("the file written")?;
    let path = StoragePath::parse(&written.path).ok_or("a path")?;
    assert!(host.file(&path).is_some(), "{saved:?}");
    Ok((host, path))
}

/// Whether the registry holds the user profile `guest`.
fn guest_alive(host: &mut Host) -> Result<bool, Box<dyn std::error::Error>> {
    let list = host.run("setting.user.list", "{}");
    Ok(list
        .result_as::<UserList>()
        .ok_or("the profiles")?
        .profiles
        .iter()
        .any(|row| row.profile == "guest"))
}

#[test]
fn user_remove_takes_the_file_then_the_profile() -> Outcome {
    let (mut host, path) = guest_written()?;
    let before = host.file(&path).ok_or("the file")?;
    let removed = host.run("setting.user.remove", r#"{"profile":"guest"}"#);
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
    let removed = host.run("setting.user.remove", r#"{"profile":"guest"}"#);
    assert_eq!(removed.status, Status::Failed, "{removed:?}");
    // The profile stays, with its file: nothing would bring back a profile that left.
    assert!(guest_alive(&mut host)?);
    assert!(host.file(&path).is_some());
    // The file is let go: a later write of the profile runs.
    host.storage.fail_removes_ending(None);
    let saved = host.run("setting.user.save", r#"{"profile":"guest"}"#);
    assert_eq!(saved.status, Status::Done, "{saved:?}");
    assert!(saved.result_as::<UserSaved>().ok_or("the answer")?.written);
    Ok(())
}
