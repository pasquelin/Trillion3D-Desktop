//! The files on the storage (DEC-215, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.11, §3.19): every file
//! read through `StorageBackend`, written by the one way of `t3dd_command::persist`, which
//! keeps the former version; the file of the user local, outside the project, one per
//! project for a host of development; a file changed since it was read never written over.

use t3dd_command::persist::{PersistOptions, replace_files};
use t3dd_command::{FileWrite, MemoryStorage, PersistSync, StorageCalls, StoragePath, StorageRoot};
use t3dd_settings::file::{
    FileLimits, SettingsFileError, SettingsText, UserFilePlace, migrate_player_file, origin_of,
    parse_player_file, read_settings_text, set_aside_unreadable, write_player_file,
};
use t3dd_settings::test_support::user_profile;
use t3dd_settings::{
    Address, DeclIndex, EntryValue, FileLayer, SettingValue, SourceSnapshot, codes,
};

use crate::common::{
    GAME_VERSION, NEWER_DEEP, bytes, effective, index, own, player_within, registry, snapshot,
    written_again,
};

/// The place of the files of the player as a shipped game makes it: from the file
/// `setting.user_file` names, its default on a system that gives a folder of configuration.
fn player_place() -> Option<UserFilePlace> {
    StoragePath::new(StorageRoot::User, t3dd_settings::file::PLAYER_FILE_NAME)
        .map(UserFilePlace::at)
}

/// How the tests write: copies kept, as for every file of the project and of the user.
fn options() -> PersistOptions {
    PersistOptions {
        sync: PersistSync::Full,
        backups_kept: 2,
        keeps_copies: true,
        cut: None,
    }
}

/// Writes `text` at `path`, the one way a command writes.
fn write(storage: &MemoryStorage, path: &StoragePath, text: &str) {
    let mut calls = StorageCalls::immediate(storage);
    let written = replace_files(
        &mut calls,
        &[FileWrite {
            path,
            bytes: text.as_bytes(),
        }],
        &options(),
    );
    if let Err(error) = written {
        panic!("{path} is written: {error}");
    }
}

/// Reads the text at `path`.
fn read(storage: &MemoryStorage, path: &StoragePath) -> SettingsText {
    match read_settings_text(
        &mut StorageCalls::immediate(storage),
        path,
        &FileLimits::default(),
    ) {
        Ok(Some(read)) => read,
        other => panic!("{path} is read: {other:?}"),
    }
}

/// The text of the file of the player for `values`.
fn player_text(index: &DeclIndex, values: &[(&str, SettingValue)]) -> String {
    let mut text = String::new();
    let written = write_player_file(
        index,
        &snapshot(SourceSnapshot::default(), index, values),
        &Default::default(),
        GAME_VERSION,
        &mut text,
    );
    if let Err(error) = written {
        panic!("the file of the player is written: {error}");
    }
    text
}

#[cfg(feature = "author-files")]
#[test]
fn settings_round_trip_on_memory_storage() {
    use t3dd_collections::ContentHash;
    use t3dd_command::persist::copies_of;
    use t3dd_settings::PROJECT_FILE;
    use t3dd_settings::file::{
        FileEdit, FileSection, check_unchanged, new_settings_file, parse_settings_file,
        schema_directive,
    };
    use t3dd_settings::test_support::setting_key;

    use crate::common::edited_file;

    let storage = MemoryStorage::new();
    let index = index();
    // The file of the project, created by the engine.
    let project = t3dd_settings::test_support::project_path(PROJECT_FILE);
    let directive = schema_directive(&project.relative, crate::common::SCHEMA);
    let created = new_settings_file(
        Some(&directive),
        &[
            FileEdit::Set {
                section: FileSection::Values,
                key: setting_key(&index, "shadow.cascades"),
                value: EntryValue::Value(SettingValue::Unsigned(5)),
            },
            FileEdit::Set {
                section: FileSection::Values,
                key: setting_key(&index, "shadow.distance"),
                value: EntryValue::Value(SettingValue::Float(300.0)),
            },
        ],
        &index,
    );
    let Ok(created) = created else {
        panic!("the file is created: {created:?}");
    };
    write(&storage, &project, &created);
    // The file of the player, written whole.
    let Some(place) = player_place() else {
        panic!("a place");
    };
    let player = player_text(
        &index,
        &[
            ("shadow.cascades", SettingValue::Unsigned(2)),
            ("shadow.edge_filter", SettingValue::Choice(0)),
        ],
    );
    write(&storage, place.file(), &player);
    // Read back through the storage, parsed off the frame, frozen.
    let project_read = read(&storage, &project);
    assert_eq!(project_read.text, created);
    assert_eq!(project_read.content, ContentHash::of(created.as_bytes()));
    let player_read = read(&storage, place.file());
    let parsed_project = parse_settings_file(
        &project_read.text,
        origin_of(FileLayer::Project, &project, &project_read),
        &index,
        &own(),
    );
    let (parsed_player, kept) = parse_player_file(
        &player_read.text,
        origin_of(FileLayer::User, place.file(), &player_read),
        &index,
        &own(),
        &FileLimits::default(),
    );
    assert!(parsed_project.errors.is_empty() && parsed_player.errors.is_empty());
    assert!(kept.entries().is_empty());
    let registry = registry(vec![parsed_project, parsed_player]);
    let common = Address::Common;
    // The choice of the player beats the project; the project beats the default.
    assert_eq!(
        effective(&registry, "shadow.cascades", common),
        SettingValue::Unsigned(2)
    );
    assert_eq!(
        effective(&registry, "shadow.distance", common),
        SettingValue::Float(300.0)
    );
    assert_eq!(
        effective(&registry, "shadow.edge_filter", common),
        SettingValue::Choice(0)
    );
    // An edit checks the file did not change, then writes it; the former version is kept.
    let mut calls = StorageCalls::immediate(&storage);
    assert_eq!(
        check_unchanged(&mut calls, &project, Some(project_read.content)),
        Ok(())
    );
    let edited = edited_file(
        &project_read.text,
        &[FileEdit::Set {
            section: FileSection::Values,
            key: setting_key(&index, "shadow.cascades"),
            value: EntryValue::Value(SettingValue::Unsigned(6)),
        }],
        &index,
    );
    write(&storage, &project, &edited);
    assert_eq!(read(&storage, &project).text, edited);
    let copies = copies_of(&mut StorageCalls::immediate(&storage), &project);
    let Ok(copies) = copies else {
        panic!("the copies are listed: {copies:?}");
    };
    assert_eq!(copies.len(), 1);
    assert_eq!(storage.read(&copies[0]).ok(), Some(created.into_bytes()));
    // Changed on the storage since it was read: the write is refused.
    if let Err(error) = storage.write(&project, b"format = \"t3dd.settings.v1\"\n") {
        panic!("the file is changed behind: {error:?}");
    }
    let refused = check_unchanged(
        &mut StorageCalls::immediate(&storage),
        &project,
        Some(ContentHash::of(edited.as_bytes())),
    );
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(t3dd_command::codes::CONFLICT)
    );
    // A file that did not exist, and still does not, is no conflict.
    let absent = t3dd_settings::test_support::project_path("settings/platforms/none.toml");
    assert_eq!(
        check_unchanged(&mut StorageCalls::immediate(&storage), &absent, None),
        Ok(())
    );
    assert_eq!(
        read_settings_text(
            &mut StorageCalls::immediate(&storage),
            &absent,
            &FileLimits::default()
        ),
        Ok(None)
    );
    // Read absent, then made by another program: a conflict.
    if let Err(error) = storage.write(&absent, b"format = \"t3dd.settings.v1\"\n") {
        panic!("the file is made behind: {error:?}");
    }
    assert_eq!(
        check_unchanged(&mut StorageCalls::immediate(&storage), &absent, None)
            .map_err(|error| error.code()),
        Err(t3dd_command::codes::CONFLICT)
    );
    // Read, then removed by another program: a conflict too.
    let read_before = ContentHash::of(b"format = \"t3dd.settings.v1\"\n");
    if let Err(error) = storage.remove(&absent) {
        panic!("the file is removed behind: {error:?}");
    }
    assert_eq!(
        check_unchanged(
            &mut StorageCalls::immediate(&storage),
            &absent,
            Some(read_before)
        )
        .map_err(|error| error.code()),
        Err(t3dd_command::codes::CONFLICT)
    );
}

#[test]
fn user_profile_file_round_trips() {
    let storage = MemoryStorage::new();
    let index = index();
    let Some(place) = UserFilePlace::development(t3dd_settings::commands::DEV_USER_FOLDER, "demo")
    else {
        panic!("a place");
    };
    let profile = user_profile("ann");
    let Some(path) = place.profile_file(profile) else {
        panic!("the file of the profile has a place");
    };
    assert_eq!(path.to_text(), "user:t3dd/projects/demo/users/ann.json");
    let text = player_text(
        &index,
        &[("ui_access.text_scale", SettingValue::Float(1.5))],
    );
    write(&storage, &path, &text);
    let read_back = read(&storage, &path);
    let (parsed, kept) = parse_player_file(
        &read_back.text,
        origin_of(FileLayer::UserProfile(profile), &path, &read_back),
        &index,
        &own(),
        &FileLimits::default(),
    );
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    // The profile comes in with its file: its value is its own.
    let mut registry = registry(Vec::new());
    let (prepared, rewritten) = written_again(&index, parsed, &kept);
    // Written again from what was read: the same text.
    assert_eq!(rewritten, text);
    registry.user_born(profile, Some(prepared));
    assert_eq!(
        effective(&registry, "ui_access.text_scale", Address::User(profile)),
        SettingValue::Float(1.5)
    );
    assert_eq!(
        effective(&registry, "ui_access.text_scale", Address::Common),
        SettingValue::Float(1.0)
    );
}

#[test]
fn dev_user_file_is_per_project_and_outside() {
    let storage = MemoryStorage::new();
    let index = index();
    let places: Vec<UserFilePlace> = ["alpha", "beta"]
        .iter()
        .filter_map(|project| {
            UserFilePlace::development(t3dd_settings::commands::DEV_USER_FOLDER, project)
        })
        .collect();
    assert_eq!(places.len(), 2);
    assert_ne!(places[0].file(), places[1].file());
    for (place, cascades) in places.iter().zip([2, 7]) {
        // Never under the folder of the project.
        assert_eq!(place.file().root, StorageRoot::User);
        let text = player_text(
            &index,
            &[("shadow.cascades", SettingValue::Unsigned(cascades))],
        );
        write(&storage, place.file(), &text);
    }
    // A setting tried on one project does not leak onto the other.
    let values: Vec<Vec<EntryValue>> = places
        .iter()
        .map(|place| {
            let text = read(&storage, place.file());
            let (parsed, _) = parse_player_file(
                &text.text,
                origin_of(FileLayer::User, place.file(), &text),
                &index,
                &own(),
                &FileLimits::default(),
            );
            parsed.values.into_iter().map(|entry| entry.value).collect()
        })
        .collect();
    assert_eq!(
        values,
        [
            vec![EntryValue::Value(SettingValue::Unsigned(2))],
            vec![EntryValue::Value(SettingValue::Unsigned(7))]
        ]
    );
    let project_files = storage
        .snapshot()
        .keys()
        .filter(|path| path.root == StorageRoot::Project)
        .count();
    assert_eq!(project_files, 0);
    // A project is one segment of a path, never a way out of the folder.
    assert!(UserFilePlace::development(t3dd_settings::commands::DEV_USER_FOLDER, "a/b").is_none());
    assert!(UserFilePlace::development(t3dd_settings::commands::DEV_USER_FOLDER, "..").is_none());
}

#[test]
fn broken_user_file_starts_on_defaults() {
    // A file of the player cut in its middle: nothing of it applies, not even the entries
    // read before the fault; the host starts on the other sources, here the defaults.
    let index = index();
    let broken = "{\"format\": \"t3dd.settings.v1\", \"values\": {\"shadow.cascades\": 2,";
    let (parsed, _) = crate::common::player(broken, &index);
    assert!(!parsed.errors.is_empty(), "the fault is said");
    let started = registry(vec![parsed]);
    let defaults = registry(Vec::new());
    let cascades = effective(&started, "shadow.cascades", Address::Common);
    assert_eq!(
        cascades,
        effective(&defaults, "shadow.cascades", Address::Common)
    );
    assert_ne!(cascades, SettingValue::Unsigned(2));
}

#[test]
fn unreadable_user_file_is_set_aside() {
    let storage = MemoryStorage::new();
    let Some(place) = player_place() else {
        panic!("a place");
    };
    let broken = b"{\"format\": \"t3dd.settings.v1\", \"values\": {\0";
    if let Err(error) = storage.write(place.file(), broken) {
        panic!("the file is written: {error:?}");
    }
    let read = read(&storage, place.file());
    let (parsed, _) = parse_player_file(
        &read.text,
        origin_of(FileLayer::User, place.file(), &read),
        &index(),
        &own(),
        &FileLimits::default(),
    );
    assert_eq!(parsed.errors.len(), 1);
    assert_eq!(parsed.errors[0].code, codes::FILE_INVALID);
    // Set aside, never removed: the host starts on the other sources.
    let aside = set_aside_unreadable(
        &mut StorageCalls::immediate(&storage),
        place.file(),
        ".unreadable",
        "2026-11-23",
    );
    let Ok(aside) = aside else {
        panic!("the file is set aside: {aside:?}");
    };
    assert_eq!(aside.relative, "settings.json.unreadable.2026-11-23");
    assert!(!storage.exists(place.file()));
    assert_eq!(storage.read(&aside).ok(), Some(broken.to_vec()));
    // A file that is not UTF-8 text is refused at its first wrong byte.
    if let Err(error) = storage.write(place.file(), b"{\n \xff}") {
        panic!("the file is written: {error:?}");
    }
    let refused = read_settings_text(
        &mut StorageCalls::immediate(&storage),
        place.file(),
        &FileLimits::default(),
    );
    assert!(
        refused.is_err_and(|error| error.code() == codes::FILE_INVALID
            && error.to_string().contains("line 2, column 2"))
    );
}

#[test]
fn a_file_set_aside_twice_keeps_both_copies() {
    let storage = MemoryStorage::new();
    let Some(file) = StoragePath::new(StorageRoot::User, "settings.json") else {
        panic!("a path");
    };
    let mut asides = Vec::new();
    for bytes in [b"first".as_slice(), b"second".as_slice()] {
        if let Err(error) = storage.write(&file, bytes) {
            panic!("the file is written: {error:?}");
        }
        let aside = set_aside_unreadable(
            &mut StorageCalls::immediate(&storage),
            &file,
            ".unreadable",
            "2026-11-24",
        );
        let Ok(aside) = aside else {
            panic!("the file is set aside: {aside:?}");
        };
        asides.push(aside);
    }
    assert_ne!(asides[0], asides[1]);
    assert_eq!(storage.read(&asides[0]).ok(), Some(b"first".to_vec()));
    assert_eq!(storage.read(&asides[1]).ok(), Some(b"second".to_vec()));
}

#[test]
fn the_size_of_a_file_is_bounded_to_the_byte() {
    let index = index();
    let text = "{\"format\": \"t3dd.settings.v1\", \"values\": {\"shadow.cascades\": 3}}";
    let exact = bytes(text.len());
    let short = bytes(text.len() - 1);
    // The player's file.
    let (parsed, _) = player_within(text, &index, &exact);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(parsed.values.len(), 1);
    let (parsed, kept) = player_within(text, &index, &short);
    assert_eq!(parsed.errors[0].code, codes::FILE_INVALID);
    assert!(!kept.is_too_new());
    // The migration.
    assert!(migrate_player_file(text, &index, &exact).is_ok());
    assert!(matches!(
        migrate_player_file(text, &index, &short),
        Err(SettingsFileError::Invalid(error)) if error.code == codes::FILE_INVALID
    ));
    // The storage, before the hash and the UTF-8.
    let storage = MemoryStorage::new();
    let Some(path) = StoragePath::new(StorageRoot::User, "settings.json") else {
        panic!("a path");
    };
    let write = |bytes: &[u8]| {
        if let Err(error) = storage.write(&path, bytes) {
            panic!("the file is written: {error:?}");
        }
    };
    let read = |limits: &FileLimits| {
        read_settings_text(&mut StorageCalls::immediate(&storage), &path, limits)
    };
    write(text.as_bytes());
    assert!(matches!(read(&exact), Ok(Some(read)) if read.text == text));
    assert!(matches!(
        read(&short),
        Err(SettingsFileError::Invalid(error)) if error.code == codes::FILE_INVALID
    ));
    // A byte-order mark is not counted, on any path: `max_bytes` of content are read.
    let marked = format!("\u{feff}{text}");
    write(marked.as_bytes());
    assert!(matches!(read(&exact), Ok(Some(read)) if read.text == marked));
    let (parsed, _) = player_within(&marked, &index, &exact);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert!(migrate_player_file(&marked, &index, &exact).is_ok());
    assert!(read(&short).is_err());
    // A newer file past the size, or not UTF-8, stays known as newer.
    write(NEWER_DEEP.as_bytes());
    assert_eq!(
        read(&bytes(NEWER_DEEP.len() - 1)),
        Err(SettingsFileError::VersionTooNew)
    );
    write(b"{\"format\": \"t3dd.settings.v9\", \"values\": {\"x\": \"\xff\"}}");
    assert_eq!(
        read(&FileLimits::default()),
        Err(SettingsFileError::VersionTooNew)
    );
}

#[test]
fn a_copy_set_aside_stays_next_to_its_file() {
    let storage = MemoryStorage::new();
    let Some(file) = StoragePath::new(StorageRoot::User, "settings.json") else {
        panic!("a path");
    };
    if let Err(error) = storage.write(&file, b"broken") {
        panic!("the file is written: {error:?}");
    }
    for (suffix, stamp) in [(".unreadable", "2026/11/24"), ("/up", "2026-11-24")] {
        let refused =
            set_aside_unreadable(&mut StorageCalls::immediate(&storage), &file, suffix, stamp);
        assert!(
            refused.is_err_and(|error| error.code() == codes::FILE_INVALID),
            "{suffix} {stamp}"
        );
    }
    // Nothing moved.
    assert_eq!(storage.read(&file).ok(), Some(b"broken".to_vec()));
}

/// A storage that says every file exists: another process that takes each name at once.
struct EveryNameTaken(MemoryStorage);

impl t3dd_command::StorageBackend for EveryNameTaken {
    fn begin(
        &self,
        op: t3dd_command::StorageOp<'_>,
        wake: t3dd_command::StorageWake,
    ) -> t3dd_command::StorageStart {
        match op {
            t3dd_command::StorageOp::Exists(_) => {
                t3dd_command::StorageStart::Ready(Ok(t3dd_command::StorageAnswer::Flag(true)))
            }
            other => self.0.begin(other, wake),
        }
    }

    fn take(&self, ticket: t3dd_command::StorageTicket) -> Option<t3dd_command::StorageResult> {
        self.0.take(ticket)
    }

    fn woken(&self, out: &mut dyn FnMut(t3dd_command::StorageWake)) {
        self.0.woken(out);
    }

    fn answers_at_once(&self) -> bool {
        self.0.answers_at_once()
    }

    fn holds_root(&self, root: t3dd_command::StorageRoot) -> bool {
        self.0.holds_root(root)
    }

    fn link_out_of_project(
        &self,
        path: &StoragePath,
    ) -> Result<Option<String>, t3dd_command::StorageError> {
        self.0.link_out_of_project(path)
    }

    fn try_lock(
        &self,
        path: &StoragePath,
    ) -> Result<Option<t3dd_command::persist::StorageLock>, t3dd_command::StorageError> {
        self.0.try_lock(path)
    }

    fn write_locked(
        &self,
        path: &StoragePath,
        bytes: &[u8],
        sync: bool,
    ) -> Result<Option<t3dd_command::persist::StorageLock>, t3dd_command::StorageError> {
        self.0.write_locked(path, bytes, sync)
    }

    fn create_locked(
        &self,
        path: &StoragePath,
        attempts: u32,
    ) -> Result<t3dd_command::persist::StorageLock, t3dd_command::StorageError> {
        self.0.create_locked(path, attempts)
    }
}

#[test]
fn a_name_taken_meanwhile_stops_the_setting_aside() {
    let storage = EveryNameTaken(MemoryStorage::new());
    let Some(file) = StoragePath::new(StorageRoot::User, "settings.json") else {
        panic!("a path");
    };
    if let Err(error) = storage.0.write(&file, b"first") {
        panic!("the file is written: {error:?}");
    }
    // Never a loop without end, never a copy written over: a conflict, the file left in place.
    let aside = set_aside_unreadable(
        &mut StorageCalls::immediate(&storage),
        &file,
        ".unreadable",
        "2026-11-24",
    );
    assert!(
        matches!(aside, Err(SettingsFileError::Conflict { .. })),
        "{aside:?}"
    );
    assert_eq!(storage.0.read(&file).ok(), Some(b"first".to_vec()));
}
