//! The tests of the saving (docs/design/scene.md §3.13, §3.22.7, §3.22.8; lot scene-L6): the
//! snapshot of a document is its state at the moment of the save, copied by pages, a page an
//! edit is about to change copied first, and it writes the bytes the document writes; a list
//! too long for the text refuses the save; the files go through the storage of the engine only,
//! the same on a disk and in memory; a write that fails leaves the old version whole; a file
//! another tool changed refuses the save; « Play » starts from the state in memory.

#![cfg(feature = "engine")]

#[path = "common/documents.rs"]
mod documents;
#[path = "common/written.rs"]
mod written;

use std::fmt::Write as _;

use documents::{open_document, read_context};
use t3dd_base::test_support::{Outcome, allocations_of};
use t3dd_base::{
    ErrorCode, HasErrorCode, IdSource, NanoDuration, RawHandle, SessionSeed, StableId,
};
use t3dd_collections::ContentHash;
use t3dd_command::persist::{
    FileWrite, MemoryStorage, PersistOptions, StorageCalls, StorageError, StoragePath, StorageRoot,
    WrittenFiles, replace_files,
};
use t3dd_command::{CommandError, PersistSync};
use t3dd_ecs::test_support::types_of;
use t3dd_ecs::{Component, ComponentDecl, ComponentSet, EcsError, FrozenTypes, Role};
use t3dd_scene::document::{Document, DocumentKey, DocumentWriter, Replaced};
use t3dd_scene::format::syntax::{SourceTree, TreeWriter, shard_of};
use t3dd_scene::index::DocumentIndex;
use t3dd_scene::migrate::MigrationRegistry;
use t3dd_scene::save::{
    FileStamp, ReloadOptions, Reloaded, SaveAs, SaveBegin, SaveError, SaveFile, SaveLimits,
    SaveOptions, SaveSerializer, SaveSnapshot, SaveStorage, Saved, SavedState, begin_reload,
    begin_save, check_unchanged, codes, join_shards, play_snapshot_path, read_scene_file,
    read_shards, shard_count_in, shard_count_of, shard_path, snapshot_budget,
};
use t3dd_scene::settings::{SceneSaveSettingSets, SceneSaveSettings};
use written::written;

/// A crate: a text, a list of texts, and a reference to another object.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.crate", version = 2)]
struct Crate {
    label: String,
    mass: f32,
    tags: Vec<String>,
    count: u64,
    target: Option<RawHandle>,
}

impl Component for Crate {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Crate>().with_role(Role::Authored);
}

static TEST_TYPES: ComponentSet = ComponentSet {
    module: "test",
    components: &[Crate::DECL],
};

/// The component types of these tests, frozen.
fn types() -> Result<FrozenTypes, EcsError> {
    types_of(&[&TEST_TYPES])
}

/// A scene of `count` crates, each with a comment and a field the code does not know, and a
/// block of a module the build does not have on the first one.
fn crates(count: u32) -> String {
    let mut text =
        String::from("format = \"t3dd.scene.v1\"\nid = \"0aa0aa0aa0aa0aa0-0000000000000001\"\n");
    for rank in 1..=count {
        let _ = write!(
            text,
            "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-{rank:016x}\"\nname = \"Crate {rank}\"\n"
        );
        if rank == 1 {
            text.push_str("\n[object.\"far.module@1\"]\nkept = true\n");
        }
        let _ = write!(
            text,
            "\n# the crate {rank}\n[object.\"test.crate@2\"]\nlabel = \"c{rank}\"\nmass = {rank}.0\n\
             tags = [\"a\"]\ncount = {rank}\ntarget = \"1f2c4a1b7e3d5f60-0000000000000001\"\n\
             shade = 3\n"
        );
    }
    text
}

/// The settings of a save with `page` objects by page.
fn paged(page: u32) -> SceneSaveSettings {
    SceneSaveSettings {
        snapshot_page_objects: page,
        ..SceneSaveSettings::default()
    }
}

/// The limits of a save at their declared defaults.
fn limits() -> SaveLimits {
    SaveLimits::from_settings(&SceneSaveSettingSets::default())
}

/// Opens `text` with the test types.
fn open(text: &str, types: &FrozenTypes) -> Outcome<Document> {
    let (document, _) = open_document(text, types, &MigrationRegistry::new())?;
    Ok(document)
}

/// The whole snapshot of `document`, taken at once.
fn snapshot_of(document: &Document, types: &FrozenTypes, page: u32) -> Outcome<Document> {
    let mut snapshot = SaveSnapshot::begin(document, &paged(page));
    snapshot.copy_pages(document, types, &mut || false)?;
    snapshot
        .finish()
        .ok_or_else(|| "the snapshot was not done".into())
}

/// The canonical text of the snapshot of `document`.
fn serialized(document: &Document, types: &FrozenTypes) -> Outcome<String> {
    let copy = snapshot_of(document, types, 64)?;
    let mut serializer = SaveSerializer::new();
    let (text, _) = serializer.serialize(&copy, limits())?;
    Ok(text.to_owned())
}

/// A path of the project.
fn project_path(relative: &str) -> Outcome<StoragePath> {
    StoragePath::new(StorageRoot::Project, relative).ok_or_else(|| "a valid path".into())
}

/// How the tests write: synced, copies kept.
fn persist() -> PersistOptions {
    PersistOptions {
        sync: PersistSync::Full,
        backups_kept: 3,
        keeps_copies: true,
        cut: None,
    }
}

/// The snapshot writes the bytes the document writes: comments, an unknown field, a block of a
/// module absent, references, across several pages.
#[test]
fn snapshot_writes_the_bytes_of_the_document() -> Outcome {
    let types = types()?;
    let text = crates(150);
    let document = open(&text, &types)?;
    assert_eq!(written(&document)?, text);
    let copy = snapshot_of(&document, &types, 64)?;
    assert_eq!(written(&copy)?, text);
    Ok(())
}

/// Copied under a budget spent at once, the snapshot takes one page per call.
#[test]
fn snapshot_copies_one_page_per_spent_budget() -> Outcome {
    let types = types()?;
    let document = open(&crates(150), &types)?;
    let mut snapshot = SaveSnapshot::begin(&document, &paged(64));
    let mut calls = 0;
    while !snapshot.copy_pages(&document, &types, &mut || true)? {
        calls += 1;
    }
    // 150 records: pages of 64, 64 and 22.
    assert_eq!(calls + 1, 3);
    assert!(snapshot.is_done());
    Ok(())
}

/// An edit after the save began does not enter the snapshot: the page it changes is copied
/// first; what the snapshot writes is the document at the moment of the save.
#[test]
fn snapshot_is_the_state_at_the_save() -> Outcome {
    let types = types()?;
    let text = crates(150);
    let mut document = open(&text, &types)?;
    let mut snapshot = SaveSnapshot::begin(&document, &paged(64));
    // The first page only.
    snapshot.copy_pages(&document, &types, &mut || true)?;
    let far = document
        .find(StableId::parse("1f2c4a1b7e3d5f60-0000000000000096")?)
        .ok_or("the last crate")?;
    snapshot.before_change(&document, &types, far)?;
    let changed = Crate {
        label: "changed".to_owned(),
        ..Crate::default()
    };
    document.set_component(far, &types, &changed, &mut Replaced::default())?;
    document.advance_revision();
    snapshot.copy_pages(&document, &types, &mut || false)?;
    let copy = snapshot.finish().ok_or("the snapshot was not done")?;
    assert_eq!(written(&copy)?, text);
    assert_ne!(written(&document)?, text);
    Ok(())
}

/// A change to a page already copied asks nothing more of the snapshot, and allocates
/// nothing: what an edit pays at the boundary while a save runs.
#[test]
fn a_change_on_a_copied_page_allocates_nothing() -> Outcome {
    let types = types()?;
    let document = open(&crates(10), &types)?;
    let mut snapshot = SaveSnapshot::begin(&document, &paged(64));
    snapshot.copy_pages(&document, &types, &mut || false)?;
    let first = document.slots().next().ok_or("an object")?;
    let mut result = Ok(());
    let counted = allocations_of!(|| {
        result = snapshot.before_change(&document, &types, first);
    });
    result?;
    assert_eq!(counted, 0);
    Ok(())
}

/// A list longer than `scene.inline_array.max_values` refuses the save, the type and the field
/// named; at the bound, the save writes.
#[test]
fn heavy_inline_refused_at_save() -> Outcome {
    let types = types()?;
    let most = 16;
    let bounded = SaveLimits {
        inline_max_values: most,
        ..limits()
    };
    let mut document = open(&crates(1), &types)?;
    let slot = document.slots().next().ok_or("an object")?;
    let mut serializer = SaveSerializer::new();
    for count in [most, most + 1] {
        let heavy = Crate {
            tags: (0..count).map(|rank| format!("t{rank}")).collect(),
            ..Crate::default()
        };
        document.set_component(slot, &types, &heavy, &mut Replaced::default())?;
        let saved = serializer.serialize(&document, bounded).map(|_| ());
        if count == most {
            saved?;
            continue;
        }
        let refused = saved.err();
        assert_eq!(
            refused,
            Some(SaveError::HeavyInline {
                type_name: "test.crate",
                field: "tags",
                count: u64::from(count),
                most,
            })
        );
        assert_eq!(
            refused.map(|error| error.code()),
            Some(codes::HEAVY_INLINE_REFUSED)
        );
    }
    Ok(())
}

/// Saved in a storage in memory, read back through it: the same bytes, the same hash, and the
/// same document as on a disk.
#[test]
fn scene_round_trip_on_memory_storage() -> Outcome {
    let types = types()?;
    let text = crates(20);
    let document = open(&text, &types)?;
    let bytes = serialized(&document, &types)?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    let mut calls = StorageCalls::immediate(&storage);
    let written_files = replace_files(
        &mut calls,
        &[FileWrite {
            path: &path,
            bytes: bytes.as_bytes(),
        }],
        &persist(),
    )?;
    let read = read_scene_file(&mut calls, &path)?;
    assert_eq!(read.bytes, text.as_bytes());
    assert_eq!(read.pending, None);
    assert_eq!(
        written_files.files.first().map(|file| file.hash),
        Some(read.hash)
    );
    let again = open(core::str::from_utf8(&read.bytes)?, &types)?;
    assert_eq!(written(&again)?, text);
    Ok(())
}

/// A save whose write fails leaves the old version of the file whole, never a file cut, and
/// says why.
#[test]
fn save_written_atomically() -> Outcome {
    let types = types()?;
    let old = crates(3);
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    storage
        .write(&path, old.as_bytes())
        .map_err(StorageError::into_command)?;
    let mut document = open(&old, &types)?;
    let first = document.slots().next().ok_or("an object")?;
    let changed = Crate {
        label: "changed".to_owned(),
        ..Crate::default()
    };
    document.set_component(first, &types, &changed, &mut Replaced::default())?;
    let new = serialized(&document, &types)?;
    storage.fail_writes_after(1);
    let mut calls = StorageCalls::immediate(&storage);
    let failed = replace_files(
        &mut calls,
        &[FileWrite {
            path: &path,
            bytes: new.as_bytes(),
        }],
        &persist(),
    );
    assert!(failed.is_err());
    assert_eq!(
        storage.read(&path).map_err(StorageError::into_command)?,
        old.as_bytes()
    );
    Ok(())
}

/// A file another tool changed since it was read refuses the save (`command.conflict`), with
/// nothing written; `overwrite` passes over it; a file that already holds the new bytes, or a
/// file gone, is no conflict.
#[test]
fn file_changed_on_disk_refuses_the_save() -> Outcome {
    let storage = MemoryStorage::new();
    let path = project_path("scenes/a.scene.toml")?;
    storage
        .write(&path, b"read")
        .map_err(StorageError::into_command)?;
    let known = Some(ContentHash::of(b"read"));
    storage
        .write(&path, b"changed by another tool")
        .map_err(StorageError::into_command)?;
    let mut calls = StorageCalls::immediate(&storage);
    let file = SaveFile {
        path: &path,
        known,
        bytes: b"ours",
    };
    let refused = check_unchanged(&mut calls, &[file], false).err();
    assert_eq!(refused, Some(SaveError::FileChanged(path.clone())));
    assert_eq!(
        refused.map(|error| error.code()),
        Some(t3dd_command::codes::CONFLICT)
    );
    check_unchanged(&mut calls, &[file], true)?;
    storage
        .write(&path, b"ours")
        .map_err(StorageError::into_command)?;
    check_unchanged(&mut calls, &[file], false)?;
    storage.remove(&path).map_err(StorageError::into_command)?;
    check_unchanged(&mut calls, &[file], false)?;
    let unknown = SaveFile {
        known: None,
        ..file
    };
    check_unchanged(&mut calls, &[unknown], false)?;
    Ok(())
}

/// « Play » starts from the state in memory, edits not saved included, written in the local
/// folder of the project; the document's own file is not touched.
#[test]
fn play_snapshot_is_current_state() -> Outcome {
    let types = types()?;
    let text = crates(3);
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    storage
        .write(&path, text.as_bytes())
        .map_err(StorageError::into_command)?;
    let mut document = open(&text, &types)?;
    let first = document.slots().next().ok_or("an object")?;
    let changed = Crate {
        label: "not saved".to_owned(),
        ..Crate::default()
    };
    document.set_component(first, &types, &changed, &mut Replaced::default())?;
    let state = serialized(&document, &types)?;
    let key = document.key().ok_or("a document with an identity")?;
    let play = play_snapshot_path(key).ok_or("a path for Play")?;
    assert_eq!(
        play.relative,
        ".t3dd/local/play/0aa0aa0aa0aa0aa0-0000000000000001.scene.toml"
    );
    let mut calls = StorageCalls::immediate(&storage);
    replace_files(
        &mut calls,
        &[FileWrite {
            path: &play,
            bytes: state.as_bytes(),
        }],
        &persist(),
    )?;
    assert_eq!(
        storage.read(&play).map_err(StorageError::into_command)?,
        written(&document)?.as_bytes()
    );
    assert!(state.contains("not saved"));
    assert_eq!(
        storage.read(&path).map_err(StorageError::into_command)?,
        text.as_bytes()
    );
    Ok(())
}

/// The codes of the saving are a closed list, each said once.
#[test]
fn the_codes_of_the_saving_are_listed() {
    assert!(codes::ALL.contains(&&codes::HEAVY_INLINE_REFUSED));
    assert_eq!(
        SaveError::Write(t3dd_scene::format::SceneError::FileTooLarge).code(),
        t3dd_scene::format::SceneError::FileTooLarge.code()
    );
}

/// The files of a save in a storage in memory, written as a command writes them.
struct InMemory<'s> {
    storage: &'s MemoryStorage,
}

impl SaveStorage for InMemory<'_> {
    fn files(&mut self) -> Result<StorageCalls<'_>, CommandError> {
        Ok(StorageCalls::immediate(self.storage))
    }

    fn replace_files(&mut self, files: &[FileWrite<'_>]) -> Result<WrittenFiles, CommandError> {
        replace_files(
            &mut StorageCalls::immediate(self.storage),
            files,
            &persist(),
        )
    }
}

/// Writes `bytes` at `path` in `storage`, as another tool would.
fn put(storage: &MemoryStorage, path: &StoragePath, bytes: &[u8]) -> Outcome {
    storage
        .write(path, bytes)
        .map_err(StorageError::into_command)?;
    Ok(())
}

/// The bytes at `path` in `storage`.
fn bytes_at(storage: &MemoryStorage, path: &StoragePath) -> Outcome<Vec<u8>> {
    Ok(storage.read(path).map_err(StorageError::into_command)?)
}

/// A document opened from `path` in `storage`, and what the module keeps of its file.
fn opened(
    storage: &MemoryStorage,
    path: &StoragePath,
    types: &FrozenTypes,
) -> Outcome<(Document, SavedState)> {
    let read = read_scene_file(&mut StorageCalls::immediate(storage), path)?;
    let document = open(core::str::from_utf8(&read.bytes)?, types)?;
    let state = SavedState::opened(
        FileStamp {
            path: path.clone(),
            hash: read.hash,
        },
        document.revision(),
    );
    Ok((document, state))
}

/// The nominal step of a track at 120 steps per second.
const STEP_AT_120: NanoDuration = NanoDuration(8_333_333);

/// Takes the whole snapshot at the boundary, then runs the job: what `scene.saved` says.
fn save_all(
    document: &Document,
    state: &SavedState,
    options: SaveOptions,
    storage: &MemoryStorage,
    types: &FrozenTypes,
) -> Outcome<Option<Saved>> {
    let settings = SceneSaveSettings::default();
    let mut run = match begin_save(document, state, options, &settings)? {
        SaveBegin::Unchanged => return Ok(None),
        SaveBegin::Begun(run) => run,
    };
    while !run.copy_at_boundary(document, types, STEP_AT_120)? {}
    let work = run.take_work().ok_or("the work of a whole snapshot")?;
    Ok(Some(work.run(
        &mut SaveSerializer::new(),
        limits(),
        &mut InMemory { storage },
    )?))
}

/// The budget of the snapshot at the boundary is `scene.save.snapshot_budget_fraction` of the
/// nominal step: 0.25 ms at 120 steps per second, by default; a budget spent copies one page.
#[test]
fn snapshot_budget_is_its_share_of_the_step() -> Outcome {
    let settings = SceneSaveSettings::default();
    let budget = snapshot_budget(&settings, STEP_AT_120);
    assert!((249_999..=250_000).contains(&budget.0), "{budget:?}");
    let half = SceneSaveSettings {
        snapshot_budget_fraction: 0.5,
        ..SceneSaveSettings::default()
    };
    assert_eq!(snapshot_budget(&half, NanoDuration(1_000)).0, 500);
    // A step of no time: one page per boundary.
    let types = types()?;
    let mut document = open(&crates(150), &types)?;
    document.advance_revision();
    let state = SavedState::never_saved(Some(project_path("scenes/a.scene.toml")?));
    let SaveBegin::Begun(mut run) =
        begin_save(&document, &state, SaveOptions::default(), &paged(64))?
    else {
        return Err("a document never saved is saved".into());
    };
    let mut boundaries = 1;
    while !run.copy_at_boundary(&document, &types, NanoDuration(0))? {
        boundaries += 1;
    }
    assert_eq!(boundaries, 3);
    Ok(())
}

/// A clean document saves nothing: no snapshot, no file touched, no copy kept.
#[test]
fn save_unchanged_writes_nothing() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(3).as_bytes())?;
    let (document, state) = opened(&storage, &path, &types)?;
    let before = storage.snapshot();
    let saved = save_all(&document, &state, SaveOptions::default(), &storage, &types)?;
    assert!(saved.is_none());
    assert_eq!(storage.snapshot(), before);
    Ok(())
}

/// A save writes the revision of the moment it began, keeps the previous version, and leaves the
/// document clean; a second save then writes nothing. An edit during the save leaves it dirty.
#[test]
fn save_records_its_revision_and_cleans_the_document() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(3).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let first = document.slots().next().ok_or("an object")?;
    let changed = Crate {
        label: "changed".to_owned(),
        ..Crate::default()
    };
    let revision = document.advance_revision();
    document.set_component(first, &types, &changed, &mut Replaced::default())?;
    assert!(!state.is_clean(&document));
    let saved =
        save_all(&document, &state, SaveOptions::default(), &storage, &types)?.ok_or("a save")?;
    assert_eq!(saved.revision, revision);
    assert_eq!(saved.document, document.key());
    assert_eq!(saved.file.path, path);
    assert!(saved.written.files.iter().all(|file| file.backup.is_some()));
    let on_disk = bytes_at(&storage, &path)?;
    assert_eq!(on_disk, written(&document)?.as_bytes());
    assert_eq!(saved.bytes, u64::try_from(on_disk.len())?);
    assert!(state.record(&saved, &mut document));
    assert_eq!(
        save_all(&document, &state, SaveOptions::default(), &storage, &types)?,
        None
    );
    // An edit lands between the snapshot and the end of the save.
    document.advance_revision();
    document.set_component(first, &types, &Crate::default(), &mut Replaced::default())?;
    let saved =
        save_all(&document, &state, SaveOptions::default(), &storage, &types)?.ok_or("a save")?;
    document.advance_revision();
    assert!(!state.record(&saved, &mut document));
    Ok(())
}

/// A file another tool changed refuses the save, nothing written; `overwrite` writes it, the
/// other version kept.
#[test]
fn save_refuses_a_file_changed_on_disk() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(3).as_bytes())?;
    let (mut document, state) = opened(&storage, &path, &types)?;
    document.advance_revision();
    put(&storage, &path, b"another tool")?;
    let refused = save_all(&document, &state, SaveOptions::default(), &storage, &types).err();
    assert!(refused.is_some_and(|error| error.to_string().contains("command.conflict")));
    assert_eq!(bytes_at(&storage, &path)?, b"another tool");
    let overwrite = SaveOptions {
        overwrite: true,
        ..SaveOptions::default()
    };
    let saved = save_all(&document, &state, overwrite, &storage, &types)?.ok_or("a save")?;
    assert!(saved.written.files.iter().all(|file| file.backup.is_some()));
    Ok(())
}

/// A document without a file is refused without a path.
#[test]
fn save_without_a_file_is_refused() -> Outcome {
    let types = types()?;
    let mut document = open(&crates(1), &types)?;
    document.advance_revision();
    let refused = begin_save(
        &document,
        &SavedState::never_saved(None),
        SaveOptions::default(),
        &SceneSaveSettings::default(),
    )
    .err();
    assert_eq!(refused, Some(SaveError::NoPath));
    Ok(())
}

/// A save under another path writes a copy with an identity of its own and new identities for
/// its objects, its references to its own objects following them; the file of origin is not
/// touched; `switch: false` leaves the session on the file of origin.
#[test]
fn save_as_leaves_original_untouched() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    let text = crates(3);
    put(&storage, &path, text.as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let old_ids: Vec<StableId> = document
        .slots()
        .filter_map(|slot| document.id(slot))
        .collect();
    let other = project_path("scenes/copy.scene.toml")?;
    let mut ids = IdSource::new(SessionSeed(7), 1)?;
    let key = DocumentKey(ids.next());
    for switch in [false, true] {
        let options = SaveOptions {
            overwrite: true,
            save_as: Some(SaveAs {
                path: other.clone(),
                key,
                ids: ids.split(16),
                switch,
            }),
        };
        let saved = save_all(&document, &state, options, &storage, &types)?.ok_or("a save")?;
        assert_eq!(saved.document, Some(key));
        state.record(&saved, &mut document);
        assert_eq!(state.path(), Some(if switch { &other } else { &path }));
    }
    assert_eq!(bytes_at(&storage, &path)?, text.as_bytes());
    let copy_text = String::from_utf8(bytes_at(&storage, &other)?)?;
    let copy = open(&copy_text, &types)?;
    assert_eq!(copy.key(), Some(key));
    let new_ids: Vec<StableId> = copy.slots().filter_map(|slot| copy.id(slot)).collect();
    assert_eq!(new_ids.len(), old_ids.len());
    assert!(new_ids.iter().all(|id| !old_ids.contains(id)));
    // Every crate pointed at the first object: in the copy, at the first object of the copy.
    let first = new_ids.first().ok_or("an object")?.to_string();
    assert_eq!(
        copy_text.matches(&format!("target = \"{first}\"")).count(),
        3
    );
    assert!(!copy_text.contains("1f2c4a1b7e3d5f60-"));
    Ok(())
}

/// A scene of `count` crates laid out in `shards` shards.
fn crates_in_shards(count: u32, shards: u32) -> String {
    crates(count).replacen(
        "id = \"0aa0aa0aa0aa0aa0-0000000000000001\"\n",
        &format!("id = \"0aa0aa0aa0aa0aa0-0000000000000001\"\nshards = {shards}\n"),
        1,
    )
}

/// A document in shards: its first save writes every shard and its header; then a change of one
/// object writes its shard alone, the header untouched; a clean document writes nothing. What a
/// shard holds is what the writer gives that shard for the whole document.
#[test]
fn save_writes_only_dirty_shards() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    let shards = 4;
    let mut document = open(&crates_in_shards(40, shards), &types)?;
    assert_eq!(shard_count_of(&document), Some(shards));
    document.advance_revision();
    let mut state = SavedState::never_saved(Some(header.clone()));
    let saved = save_all(&document, &state, SaveOptions::default(), &storage, &types)?
        .ok_or("a first save")?;
    assert_eq!(saved.written.files.len(), 1 + shards as usize);
    assert_eq!(
        saved.written.files.last().map(|file| &file.path),
        Some(&header)
    );
    assert!(state.record(&saved, &mut document));
    // One object changed: its shard alone.
    let last = document
        .find(StableId::parse("1f2c4a1b7e3d5f60-0000000000000028")?)
        .ok_or("the last crate")?;
    document.advance_revision();
    let changed = Crate {
        label: "changed".to_owned(),
        ..Crate::default()
    };
    document.set_component(last, &types, &changed, &mut Replaced::default())?;
    let saved = save_all(&document, &state, SaveOptions::default(), &storage, &types)?
        .ok_or("a second save")?;
    let shard = shard_of(
        StableId::parse("1f2c4a1b7e3d5f60-0000000000000028")?,
        shards,
    );
    let shard_file = shard_path(&header, shard, shards).ok_or("a shard path")?;
    let paths: Vec<&StoragePath> = saved.written.files.iter().map(|file| &file.path).collect();
    assert_eq!(paths, vec![&shard_file]);
    assert!(state.record(&saved, &mut document));
    // The shard holds what the writer gives it for the whole document.
    let mut tree = SourceTree::new();
    DocumentWriter::new().write_tree(&document, &mut tree)?;
    let mut outs = vec![String::new(); shards as usize];
    TreeWriter::new().write_shards(&tree, &mut outs)?;
    let expected = outs.get(shard as usize).ok_or("the shard")?;
    assert_eq!(bytes_at(&storage, &shard_file)?, expected.as_bytes());
    assert_eq!(
        save_all(&document, &state, SaveOptions::default(), &storage, &types)?,
        None
    );
    assert_eq!(
        shard_file.relative,
        format!("scenes/city.scene/objects/{shard:02x}.toml")
    );
    Ok(())
}

/// A long list of texts read from a file is a component like any other, whatever its length;
/// the save then refuses it past the bound, as it refuses the same value set by an edit.
#[test]
fn a_long_list_read_from_text_is_a_component() -> Outcome {
    let types = types()?;
    let most = 16;
    for count in [2_u32, most, most + 1, 40] {
        let tags: Vec<String> = (0..count).map(|rank| format!("\"t{rank}\"")).collect();
        let text = crates(1).replace("tags = [\"a\"]", &format!("tags = [{}]", tags.join(", ")));
        let (document, report) = open_document(&text, &types, &MigrationRegistry::new())?;
        assert_eq!(report.components, 1, "{count} texts");
        let saved = SaveSerializer::new()
            .serialize(
                &document,
                SaveLimits {
                    inline_max_values: most,
                    ..limits()
                },
            )
            .map(|_| ());
        assert_eq!(saved.is_err(), count > most, "{count} texts");
    }
    Ok(())
}

/// Runs a reload of `document` to its end, in the job then at the boundary: whether it read
/// something.
fn reload_all(
    document: &mut Document,
    state: &mut SavedState,
    options: ReloadOptions,
    storage: &MemoryStorage,
    types: &FrozenTypes,
) -> Result<bool, ErrorCode> {
    reload_to_end(document, state, options, storage, types).map_err(|error| error.code())
}

/// The steps of `reload_all`, with the whole refusal.
fn reload_to_end(
    document: &mut Document,
    state: &mut SavedState,
    options: ReloadOptions,
    storage: &MemoryStorage,
    types: &FrozenTypes,
) -> Result<bool, Box<SaveError>> {
    let work = begin_reload(document, state, options).map_err(Box::new)?;
    let migrations = MigrationRegistry::new();
    let context = read_context(types, &migrations);
    match work
        .run(&mut InMemory { storage }, &context)
        .map_err(Box::new)?
    {
        Reloaded::Unchanged => Ok(false),
        Reloaded::Read(read) => {
            read.apply(document, state).map_err(Box::new)?;
            Ok(true)
        }
    }
}

/// A document with unsaved changes is not read again: nothing lost.
#[test]
fn reload_refuses_unsaved_changes() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(3).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    document.advance_revision();
    let refused = reload_all(
        &mut document,
        &mut state,
        ReloadOptions::default(),
        &storage,
        &types,
    )
    .err();
    assert_eq!(refused, Some(codes::UNSAVED_CHANGES));
    Ok(())
}

/// A file that still holds what was read gives `unchanged`, the document untouched; a file
/// another tool rewrote is read again, the document clean at a later revision.
#[test]
fn reload_reads_a_file_changed_on_disk() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(3).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let before = document.revision();
    let options = ReloadOptions::default();
    assert_eq!(
        reload_all(&mut document, &mut state, options, &storage, &types),
        Ok(false)
    );
    assert_eq!(document.revision(), before);
    put(&storage, &path, crates(5).as_bytes())?;
    assert_eq!(
        reload_all(&mut document, &mut state, options, &storage, &types),
        Ok(true)
    );
    assert!(document.revision() > before);
    assert_eq!(document.slots().count(), 5);
    assert!(state.is_clean(&document));
    assert_eq!(written(&document)?, crates(5));
    assert_eq!(
        reload_all(&mut document, &mut state, options, &storage, &types),
        Ok(false)
    );
    Ok(())
}

/// `backup: 1` puts the version before the last save in the open document, which differs from
/// its file until a save writes it; a rank without a copy is `backup.unknown_copy`.
#[test]
fn reload_backup_gives_back_a_kept_copy() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(3).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let first = document.slots().next().ok_or("an object")?;
    document.advance_revision();
    let changed = Crate {
        label: "changed".to_owned(),
        ..Crate::default()
    };
    document.set_component(first, &types, &changed, &mut Replaced::default())?;
    let saved =
        save_all(&document, &state, SaveOptions::default(), &storage, &types)?.ok_or("a save")?;
    assert!(state.record(&saved, &mut document));
    let after_save = written(&document)?;
    let unknown = reload_all(
        &mut document,
        &mut state,
        ReloadOptions { backup: Some(9) },
        &storage,
        &types,
    )
    .err();
    assert_eq!(unknown, Some(t3dd_command::codes::UNKNOWN_COPY));
    let backup = ReloadOptions { backup: Some(1) };
    assert_eq!(
        reload_all(&mut document, &mut state, backup, &storage, &types),
        Ok(true)
    );
    assert_eq!(written(&document)?, crates(3));
    assert!(!state.is_clean(&document));
    assert_eq!(bytes_at(&storage, &path)?, after_save.as_bytes());
    let saved = save_all(&document, &state, SaveOptions::default(), &storage, &types)?
        .ok_or("the copy saved")?;
    assert!(state.record(&saved, &mut document));
    assert_eq!(bytes_at(&storage, &path)?, crates(3).as_bytes());
    Ok(())
}

/// With `switch: true`, the open document takes the identities of the copy at the boundary: it
/// writes the bytes of the file written, and is clean on it; an object made during the save
/// keeps its own identity.
#[test]
fn save_as_switch_follows_in_the_open_document() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(3).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let other = project_path("scenes/copy.scene.toml")?;
    let mut ids = IdSource::new(SessionSeed(9), 1)?;
    let key = DocumentKey(ids.next());
    let options = SaveOptions {
        overwrite: false,
        save_as: Some(SaveAs {
            path: other.clone(),
            key,
            ids: ids.split(16),
            switch: true,
        }),
    };
    let saved = save_all(&document, &state, options, &storage, &types)?.ok_or("a save")?;
    let renewed = saved.renewed.as_ref().ok_or("the identities given")?;
    let old = document
        .slots()
        .find_map(|slot| document.id(slot))
        .ok_or("an id")?;
    assert!(state.record(&saved, &mut document));
    assert_eq!(state.path(), Some(&other));
    assert_eq!(document.key(), Some(key));
    assert_eq!(document.find(old), None);
    assert!(
        renewed
            .of(old)
            .is_some_and(|new| document.find(new).is_some())
    );
    assert_eq!(written(&document)?.as_bytes(), bytes_at(&storage, &other)?);
    assert_eq!(bytes_at(&storage, &path)?, crates(3).as_bytes());
    Ok(())
}

/// A document in shards written by a save reads back from its folder: the same document, the
/// same shards; a shard another tool rewrote is read again.
#[test]
fn a_document_in_shards_reads_back() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    let shards = 4;
    let mut document = open(&crates_in_shards(40, shards), &types)?;
    document.advance_revision();
    let mut state = SavedState::never_saved(Some(header.clone()));
    let saved = save_all(&document, &state, SaveOptions::default(), &storage, &types)?
        .ok_or("a first save")?;
    assert!(state.record(&saved, &mut document));
    let header_bytes = bytes_at(&storage, &header)?;
    assert_eq!(shard_count_in(&header_bytes), Some(shards));
    let (mut parts, mut files) = (Vec::new(), Vec::new());
    read_shards(
        &mut StorageCalls::immediate(&storage),
        &header,
        shards,
        &mut parts,
        &mut files,
    )?;
    let text = join_shards(&header_bytes, &parts);
    let read = open(core::str::from_utf8(&text)?, &types)?;
    assert_eq!(written(&read)?, written(&document)?);
    assert_eq!(
        files.iter().filter(|file| file.is_some()).count(),
        shards as usize
    );
    // Another tool rewrites the first shard: the document is read again, its shards with it.
    let first = shard_path(&header, 0, shards).ok_or("a shard path")?;
    let mut changed = bytes_at(&storage, &first)?;
    changed.extend_from_slice(b"# a note\n");
    put(&storage, &first, &changed)?;
    let options = ReloadOptions::default();
    assert_eq!(
        reload_all(&mut document, &mut state, options, &storage, &types),
        Ok(true)
    );
    assert!(state.is_clean(&document));
    assert_eq!(document.slots().count(), 40);
    Ok(())
}

/// A scene whose one object is an instance of the document `0bb0…-1`, its path hint `hint`.
fn linked(hint: &str) -> String {
    format!(
        "format = \"t3dd.scene.v1\"\nid = \"0aa0aa0aa0aa0aa0-0000000000000002\"\n\n\
         [[object]]\n\
         id = \"1f2c4a1b7e3d5f60-0000000000000001\"\n\
         instance_of = {{ document = \"0bb0bb0bb0bb0bb0-0000000000000001\", path = \"{hint}\" }}\n"
    )
}

/// B moved: A, linked to B by its old path, writes the path the index finds at its next save
/// that writes it; a clean A still writes nothing.
#[test]
fn stale_path_hints_refreshed_on_save() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/a.scene.toml")?;
    let text = linked("scenes/b.scene.toml");
    put(&storage, &path, text.as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    assert_eq!(written(&document)?, text);
    let mut index = DocumentIndex::new();
    index.add(
        "scenes/moved/b.scene.toml",
        DocumentKey(StableId::parse("0bb0bb0bb0bb0bb0-0000000000000001")?),
    );
    // Clean: nothing to save, the stale hint waits for a save that writes the document.
    assert_eq!(
        save_all(&document, &state, SaveOptions::default(), &storage, &types)?,
        None
    );
    // An edit of A: the save writes the new path.
    let object = document.slots().next().ok_or("the object")?;
    document.advance_revision();
    document.set_component(object, &types, &Crate::default(), &mut Replaced::default())?;
    let settings = SceneSaveSettings::default();
    let SaveBegin::Begun(mut run) =
        begin_save(&document, &state, SaveOptions::default(), &settings)?
    else {
        return Err("a changed document is saved".into());
    };
    while !run.copy_at_boundary(&document, &types, STEP_AT_120)? {}
    let mut work = run.take_work().ok_or("the work")?;
    assert_eq!(work.refresh_path_hints(&index), 1);
    let saved = work.run(
        &mut SaveSerializer::new(),
        limits(),
        &mut InMemory { storage: &storage },
    )?;
    assert!(state.record(&saved, &mut document));
    let on_disk = String::from_utf8(bytes_at(&storage, &path)?)?;
    assert!(
        on_disk.contains("path = \"scenes/moved/b.scene.toml\""),
        "{on_disk}"
    );
    assert!(!on_disk.contains("path = \"scenes/b.scene.toml\""));
    Ok(())
}

/// A file written past `scene.file.shard_warn_bytes` is said, and written all the same.
#[test]
fn a_file_past_the_warning_size_is_said() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    let mut document = open(&crates(3), &types)?;
    document.advance_revision();
    let state = SavedState::never_saved(Some(path.clone()));
    let SaveBegin::Begun(mut run) = begin_save(
        &document,
        &state,
        SaveOptions::default(),
        &SceneSaveSettings::default(),
    )?
    else {
        return Err("a document never saved is saved".into());
    };
    while !run.copy_at_boundary(&document, &types, STEP_AT_120)? {}
    let work = run.take_work().ok_or("the work")?;
    let small = SaveLimits {
        warn_bytes: 64,
        ..limits()
    };
    let saved = work.run(
        &mut SaveSerializer::new(),
        small,
        &mut InMemory { storage: &storage },
    )?;
    let size = u64::try_from(bytes_at(&storage, &path)?.len())?;
    assert_eq!(saved.oversized, vec![(path, size)]);
    let quiet = save_all(
        &document,
        &SavedState::never_saved(Some(project_path("scenes/b.scene.toml")?)),
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a save")?;
    assert!(quiet.oversized.is_empty());
    Ok(())
}

/// The step that brings a crate of version 1 (`weight`) to version 2 (`mass`).
static CRATE_WEIGHT_IS_MASS: &[t3dd_scene::migrate::MigrationStep] = t3dd_scene::scene_migrations! {
    "test.crate": 1 => 2, "the weight is the mass",
        ops: [RenameField { from: "weight", to: "mass" }],
        fixture: ("weight = 1.0", "mass = 1.0");
};

/// Two crates written at version 1, each with a comment before its block and on a field.
fn old_crates() -> String {
    let mut text =
        String::from("format = \"t3dd.scene.v1\"\nid = \"0aa0aa0aa0aa0aa0-0000000000000003\"\n");
    for rank in 1..=2 {
        let _ = write!(
            text,
            "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-{rank:016x}\"\nname = \"Crate {rank}\"\n\
             \n# the old crate {rank}\n[object.\"test.crate@1\"]\nlabel = \"c{rank}\"\n\
             weight = {rank}.5 # in kilograms\ntags = []\ncount = {rank}\n"
        );
    }
    text
}

/// The blocks of each object of `text`, from its `[[object]]` on.
fn objects_of(text: &str) -> Vec<&str> {
    text.split("[[object]]").skip(1).collect()
}

/// With `scene.save.migrate = touched`, an object the session did not touch keeps the text of
/// its old block, its comments with it; a touched object is written at the version of the code.
/// With `all`, every block is.
#[test]
fn save_migrates_only_touched_objects() -> Outcome {
    let types = types()?;
    let mut migrations = MigrationRegistry::new();
    migrations.declare(CRATE_WEIGHT_IS_MASS)?;
    let text = old_crates();
    let (mut document, report) = open_document(&text, &types, &migrations)?;
    assert_eq!(report.migrated, 2);
    // Opened and written without a touch: the file as it was.
    assert_eq!(written(&document)?, text);
    let second = document
        .find(StableId::parse("1f2c4a1b7e3d5f60-0000000000000002")?)
        .ok_or("the second crate")?;
    document.advance_revision();
    let changed = Crate {
        label: "changed".to_owned(),
        mass: 2.5,
        ..Crate::default()
    };
    document.set_component(second, &types, &changed, &mut Replaced::default())?;
    let mut serializer = SaveSerializer::new();
    let (touched, _) = serializer.serialize(&document, limits())?;
    let touched = touched.to_owned();
    let before = objects_of(&text);
    let after = objects_of(&touched);
    assert_eq!(after.first(), before.first(), "{touched}");
    let second_block = after.get(1).ok_or("the second object")?;
    assert!(second_block.contains("test.crate@2"), "{touched}");
    assert!(second_block.contains("mass = 2.5"), "{touched}");
    assert!(!second_block.contains("weight"), "{touched}");
    let all = SaveLimits {
        migrate_all: true,
        ..limits()
    };
    let (every, _) = serializer.serialize(&document, all)?;
    assert!(!every.contains("test.crate@1"), "{every}");
    assert!(every.contains("mass = 1.5"), "{every}");
    Ok(())
}
