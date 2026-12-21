//! The tests of the saving (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md §3.13, §3.22.7, §3.22.8; lot scene-L6): the
//! snapshot of a document is its state at the moment of the save, copied by pages, a page an
//! edit is about to change copied first, and it writes the bytes the document writes; a list
//! too long for the text refuses the save; the files go through the storage of the engine only,
//! the same on a disk and in memory; a write that fails leaves the old version whole; a file
//! another tool changed refuses the save; « Play » starts from the state in memory.

#![cfg(feature = "engine")]

#[path = "common/written.rs"]
mod written;

use std::fmt::Write as _;

use t3dd_base::test_support::{Draws, Outcome, allocations_of};
use t3dd_base::{
    ErrorCode, HasErrorCode, IdSource, NanoDuration, RawHandle, SessionSeed, StableId,
};
use t3dd_collections::ContentHash;
use t3dd_command::persist::{
    COPY_PATH_EXTRA_BYTES, FileWrite, MemoryStorage, PersistOptions, StorageCalls, StorageError,
    StoragePath, StorageRoot, TEMPORARY_NAME_EXTRA_BYTES, WrittenFiles, replace_files,
};
use t3dd_command::{CommandError, PersistSync};
use t3dd_ecs::test_support::types_of;
use t3dd_ecs::{Component, ComponentDecl, ComponentSet, EcsError, FrozenTypes, Role};
use t3dd_scene::diff::{Validation, Validator, codes as diff_codes};
use t3dd_scene::document::{
    Document, DocumentKey, DocumentLimits, DocumentRead, DocumentWriter, InstanceLink,
    KeysReplaced, OverrideEdit, Removed, Replaced,
};
use t3dd_scene::format::syntax::{SceneText, SourceTree, TreeWriter, shard_of};
use t3dd_scene::format::{ReadReport, RecordReader};
use t3dd_scene::index::DocumentIndex;
use t3dd_scene::migrate::MigrationRegistry;
use t3dd_scene::save::{
    FileStamp, ReloadApplied, ReloadOptions, Reloaded, SaveAs, SaveBegin, SaveError, SaveFile,
    SaveLimits, SaveOptions, SaveSerializer, SaveSnapshot, SaveStorage, SaveWork, Saved,
    SavedState, begin_reload, begin_save, begin_save_in, check_unchanged, codes,
    play_snapshot_path, read_scene_file, read_shards, shard_count_in, shard_count_of, shard_path,
    snapshot_budget,
};
use t3dd_scene::settings::{SceneSaveSettingSets, SceneSaveSettings};
use t3dd_scene::test_support::{open_document, read_context};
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

/// A value made of others, held by a component.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.lining")]
struct Lining {
    layers: Vec<u32>,
}

/// A component whose fields are values made of others.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.lined_crate", version = 1)]
struct LinedCrate {
    lining: Lining,
    count: u32,
}

impl Component for LinedCrate {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<LinedCrate>().with_role(Role::Authored);
}

static TEST_TYPES: ComponentSet = ComponentSet {
    module: "test",
    components: &[Crate::DECL, Lamp::DECL, LinedCrate::DECL, Samples::DECL],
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
        .map(|copy| *copy)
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

/// The start of a snapshot keeps nothing of the free places of the document: no copy of them on
/// the thread of a frame, however many there are.
#[test]
fn a_snapshot_begins_without_the_free_places() -> Outcome {
    let types = types()?;
    let mut document = open(&crates(10), &types)?;
    let settings = paged(64);
    let counted =
        |document: &Document| allocations_of!(|| drop(SaveSnapshot::begin(document, &settings)));
    let without = counted(&document);
    let slots: Vec<_> = document.slots().skip(1).collect();
    document.advance_revision();
    for slot in slots {
        document.remove_subtree(slot, &types, &mut Removed::default())?;
    }
    assert_eq!(counted(&document), without);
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
    document: &mut Document,
    state: &mut SavedState,
    options: SaveOptions,
    storage: &MemoryStorage,
    types: &FrozenTypes,
) -> Outcome<Option<Saved>> {
    copied(document, state, options, types)?
        .map(|work| run_work(work, storage))
        .transpose()
}

/// Begins a save of `document` and copies it whole at the boundary: the work of its job;
/// `None` when the save had nothing to do.
fn copied(
    document: &mut Document,
    state: &mut SavedState,
    options: SaveOptions,
    types: &FrozenTypes,
) -> Outcome<Option<SaveWork>> {
    let settings = SceneSaveSettings::default();
    let mut run = match begin_save(document, state, options, &settings)? {
        SaveBegin::Unchanged => return Ok(None),
        SaveBegin::Begun(run) => run,
    };
    while !run.copy_at_boundary(document, types, STEP_AT_120)? {}
    Ok(Some(run.take_work().ok_or("the work of a whole snapshot")?))
}

/// Runs the job of a save into `storage`.
fn run_work(work: SaveWork, storage: &MemoryStorage) -> Outcome<Saved> {
    Ok(work.run(
        &mut SaveSerializer::new(),
        limits(),
        &mut InMemory { storage },
    )?)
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
    let mut state = SavedState::never_saved(Some(project_path("scenes/a.scene.toml")?));
    let SaveBegin::Begun(mut run) = begin_save(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &paged(64),
    )?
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
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let before = storage.snapshot();
    let saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?;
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
    let mut saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a save")?;
    assert_eq!(saved.revision, revision);
    assert_eq!(saved.document, document.key());
    assert_eq!(saved.file.path, path);
    assert!(saved.written.files.iter().all(|file| file.backup.is_some()));
    let on_disk = bytes_at(&storage, &path)?;
    assert_eq!(on_disk, written(&document)?.as_bytes());
    assert_eq!(saved.bytes, u64::try_from(on_disk.len())?);
    assert!(state.record(&mut saved, &mut document, &types).outcome?);
    assert!(
        save_all(
            &mut document,
            &mut state,
            SaveOptions::default(),
            &storage,
            &types
        )?
        .is_none()
    );
    // An edit lands between the snapshot and the end of the save.
    document.advance_revision();
    document.set_component(first, &types, &Crate::default(), &mut Replaced::default())?;
    let mut saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a save")?;
    document.advance_revision();
    assert!(!state.record(&mut saved, &mut document, &types).outcome?);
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
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    document.advance_revision();
    put(&storage, &path, b"another tool")?;
    let refused = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )
    .err();
    assert!(refused.is_some_and(|error| error.to_string().contains("command.conflict")));
    assert_eq!(bytes_at(&storage, &path)?, b"another tool");
    let overwrite = SaveOptions {
        overwrite: true,
        ..SaveOptions::default()
    };
    let saved =
        save_all(&mut document, &mut state, overwrite, &storage, &types)?.ok_or("a save")?;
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
        &mut document,
        &mut SavedState::never_saved(None),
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
        let mut saved =
            save_all(&mut document, &mut state, options, &storage, &types)?.ok_or("a save")?;
        assert_eq!(saved.document, Some(key));
        state.record(&mut saved, &mut document, &types).outcome?;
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
    let mut saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a first save")?;
    assert_eq!(saved.written.files.len(), 1 + shards as usize);
    assert_eq!(
        saved.written.files.last().map(|file| &file.path),
        Some(&header)
    );
    assert!(state.record(&mut saved, &mut document, &types).outcome?);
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
    let mut saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a second save")?;
    let shard = shard_of(
        StableId::parse("1f2c4a1b7e3d5f60-0000000000000028")?,
        shards,
    );
    let shard_file = shard_path(&header, shard, shards)?;
    let paths: Vec<&StoragePath> = saved.written.files.iter().map(|file| &file.path).collect();
    assert_eq!(paths, vec![&shard_file]);
    assert!(state.record(&mut saved, &mut document, &types).outcome?);
    // The shard holds what the writer gives it for the whole document.
    let mut tree = SourceTree::new();
    DocumentWriter::new().write_tree(&document, &mut tree)?;
    let mut outs = vec![String::new(); shards as usize];
    TreeWriter::new().write_shards(&tree, &mut outs)?;
    let expected = outs.get(shard as usize).ok_or("the shard")?;
    assert_eq!(bytes_at(&storage, &shard_file)?, expected.as_bytes());
    assert!(
        save_all(
            &mut document,
            &mut state,
            SaveOptions::default(),
            &storage,
            &types
        )?
        .is_none()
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
        .run(&mut InMemory { storage }, (&context, limits()))
        .map_err(Box::new)?
    {
        Reloaded::Unchanged => Ok(false),
        Reloaded::Read(read) => {
            read.apply(document, state).outcome().map_err(Box::new)?;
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

/// A header changed puts the text together whatever its shards, even with no shard file to hash
/// (`shards = 0`): a reload never says unchanged a file whose header changed.
#[test]
fn a_header_changed_puts_the_text_together_without_shards() -> Outcome {
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    let header = b"format = \"t3dd.scene.v1\"\nshards = 0\n";
    let mut text = SceneText::default();
    let mut files = Vec::new();
    let joined = read_shards(
        &mut StorageCalls::immediate(&storage),
        &path,
        0,
        (header, None),
        &mut text,
        &mut files,
    )?;
    assert!(joined);
    assert_eq!(text.text.as_bytes(), header);
    assert!(files.is_empty());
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
    let mut saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a save")?;
    assert!(state.record(&mut saved, &mut document, &types).outcome?);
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
    let mut saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("the copy saved")?;
    assert!(state.record(&mut saved, &mut document, &types).outcome?);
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
    let mut saved =
        save_all(&mut document, &mut state, options, &storage, &types)?.ok_or("a save")?;
    let old = document
        .slots()
        .find_map(|slot| document.id(slot))
        .ok_or("an id")?;
    let new = saved
        .renewed
        .as_ref()
        .and_then(|renewed| renewed.of(old))
        .ok_or("the identities given")?;
    assert!(state.record(&mut saved, &mut document, &types).outcome?);
    assert_eq!(state.path(), Some(&other));
    assert_eq!(document.key(), Some(key));
    assert_eq!(document.find(old), None);
    assert!(document.find(new).is_some());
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
    let mut saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a first save")?;
    assert!(state.record(&mut saved, &mut document, &types).outcome?);
    let header_bytes = bytes_at(&storage, &header)?;
    assert_eq!(shard_count_in(&header_bytes), Some(shards));
    let (mut text, mut files) = (SceneText::default(), Vec::new());
    let joined = read_shards(
        &mut StorageCalls::immediate(&storage),
        &header,
        shards,
        (&header_bytes, None),
        &mut text,
        &mut files,
    )?;
    assert!(joined);
    // Every file as known: hashed only, nothing put together.
    let known = files.clone();
    let mut again = SceneText::default();
    let joined = read_shards(
        &mut StorageCalls::immediate(&storage),
        &header,
        shards,
        (&header_bytes, Some(&known)),
        &mut again,
        &mut files,
    )?;
    assert!(!joined);
    assert!(again.text.is_empty());
    let read = open(&text.text, &types)?;
    assert_eq!(written(&read)?, written(&document)?);
    assert_eq!(
        files.iter().filter(|file| file.is_some()).count(),
        shards as usize
    );
    // Another tool rewrites the first shard: the document is read again, its shards with it.
    let first = shard_path(&header, 0, shards)?;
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
    assert!(
        save_all(
            &mut document,
            &mut state,
            SaveOptions::default(),
            &storage,
            &types
        )?
        .is_none()
    );
    // An edit of A: the save writes the new path.
    let object = document.slots().next().ok_or("the object")?;
    document.advance_revision();
    document.set_component(object, &types, &Crate::default(), &mut Replaced::default())?;
    let settings = SceneSaveSettings::default();
    let SaveBegin::Begun(mut run) =
        begin_save(&mut document, &mut state, SaveOptions::default(), &settings)?
    else {
        return Err("a changed document is saved".into());
    };
    while !run.copy_at_boundary(&document, &types, STEP_AT_120)? {}
    let mut work = run.take_work().ok_or("the work")?;
    assert_eq!(work.refresh_path_hints(&index), 1);
    let mut saved = work.run(
        &mut SaveSerializer::new(),
        limits(),
        &mut InMemory { storage: &storage },
    )?;
    assert!(state.record(&mut saved, &mut document, &types).outcome?);
    let on_disk = String::from_utf8(bytes_at(&storage, &path)?)?;
    assert!(
        on_disk.contains("path = \"scenes/moved/b.scene.toml\""),
        "{on_disk}"
    );
    assert!(!on_disk.contains("path = \"scenes/b.scene.toml\""));
    Ok(())
}

/// A path hint brought up to date by a save is not taken by the open document when its link
/// names another document since the copy: the new link keeps its own hint.
#[test]
fn a_path_hint_passes_over_a_link_changed_during_the_save() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/a.scene.toml")?;
    put(&storage, &path, linked("scenes/b.scene.toml").as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let mut index = DocumentIndex::new();
    index.add(
        "scenes/moved/b.scene.toml",
        DocumentKey(StableId::parse("0bb0bb0bb0bb0bb0-0000000000000001")?),
    );
    let object = document.slots().next().ok_or("the object")?;
    document.advance_revision();
    document.set_component(object, &types, &Crate::default(), &mut Replaced::default())?;
    let settings = SceneSaveSettings::default();
    let SaveBegin::Begun(mut run) =
        begin_save(&mut document, &mut state, SaveOptions::default(), &settings)?
    else {
        return Err("a changed document is saved".into());
    };
    while !run.copy_at_boundary(&document, &types, STEP_AT_120)? {}
    let mut work = run.take_work().ok_or("the work")?;
    assert_eq!(work.refresh_path_hints(&index), 1);
    // The link changes while the job writes: it names another document.
    let other = DocumentKey(StableId::parse("0cc0cc0cc0cc0cc0-0000000000000001")?);
    document.advance_revision();
    document.set_instance(
        object,
        Some(InstanceLink {
            document: other,
            hint: Some("scenes/c.scene.toml"),
        }),
        None,
        &mut KeysReplaced::default(),
    )?;
    let mut saved = work.run(
        &mut SaveSerializer::new(),
        limits(),
        &mut InMemory { storage: &storage },
    )?;
    state.record(&mut saved, &mut document, &types).outcome?;
    let link = document.instance_of(object).ok_or("the link")?;
    assert_eq!(link.document, other);
    assert_eq!(link.hint, Some("scenes/c.scene.toml"));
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
    let mut state = SavedState::never_saved(Some(path.clone()));
    let SaveBegin::Begun(mut run) = begin_save(
        &mut document,
        &mut state,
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
        &mut document,
        &mut SavedState::never_saved(Some(project_path("scenes/b.scene.toml")?)),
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

/// The migrations of the tests of the saving.
fn crate_migrations() -> Outcome<MigrationRegistry> {
    let mut migrations = MigrationRegistry::new();
    migrations.declare(CRATE_WEIGHT_IS_MASS)?;
    migrations.declare(LAMP_WATTS_IS_POWER)?;
    Ok(migrations)
}

/// A change made before the document moves to its next revision is a touch all the same: its
/// object is written at the version of the code, never as its file had it, the change kept.
#[test]
fn a_change_before_its_revision_is_still_touched() -> Outcome {
    let types = types()?;
    let migrations = crate_migrations()?;
    let (mut document, _) = open_document(&old_crates(), &types, &migrations)?;
    let second = document
        .find(StableId::parse("1f2c4a1b7e3d5f60-0000000000000002")?)
        .ok_or("the second crate")?;
    let changed = Crate {
        label: "changed".to_owned(),
        ..Crate::default()
    };
    document.set_component(second, &types, &changed, &mut Replaced::default())?;
    document.advance_revision();
    let text = written(&document)?;
    let after = objects_of(&text);
    let second_block = after.get(1).ok_or("the second object")?;
    assert!(second_block.contains("label = \"changed\""), "{text}");
    assert!(second_block.contains("test.crate@2"), "{text}");
    Ok(())
}

/// Two crates written at version 1, the second pointing at the first.
fn old_crates_linked() -> String {
    old_crates().replacen(
        "count = 2\n",
        "count = 2\ntarget = \"1f2c4a1b7e3d5f60-0000000000000001\"\n",
        1,
    )
}

/// A save under another path gives new identities wherever the old ones are written as text:
/// in a block written again as its file had it (an object not touched), and in the targets of
/// the overrides of a variant of the header. The identities of another document stay.
#[test]
fn save_as_renumbers_the_identities_written_as_text() -> Outcome {
    let types = types()?;
    let migrations = crate_migrations()?;
    let mut ids = IdSource::new(SessionSeed(11), 1)?;
    let key = DocumentKey(ids.next());
    // A block as its file had it, naming an object of the document.
    let (document, _) = open_document(&old_crates_linked(), &types, &migrations)?;
    let mut copy = snapshot_of(&document, &types, 64)?;
    let renewed = copy.renew_identities(key, &mut ids);
    let text = written(&copy)?;
    assert!(text.contains("test.crate@1"), "{text}");
    assert!(!text.contains("1f2c4a1b7e3d5f60-"), "{text}");
    let first = renewed
        .of(StableId::parse("1f2c4a1b7e3d5f60-0000000000000001")?)
        .ok_or("the first crate renewed")?;
    assert!(text.contains(&format!("target = \"{first}\"")), "{text}");
    // A shelf: the targets of its variant name its own object, then one of the board.
    let (document, _) = open_document(SHELF, &types, &MigrationRegistry::new())?;
    let mut copy = snapshot_of(&document, &types, 64)?;
    let renewed = copy.renew_identities(key, &mut ids);
    let text = written(&copy)?;
    let board = renewed
        .of(StableId::parse("bbbb000000000000-0000000000000020")?)
        .ok_or("the board renewed")?;
    assert!(
        !text.contains("bbbb000000000000-0000000000000020"),
        "{text}"
    );
    assert_eq!(
        text.matches(&format!(
            "target = \"{board}/aaaa000000000000-0000000000000010\""
        ))
        .count(),
        2,
        "{text}"
    );
    assert!(text.contains("document = \"aaaa000000000000-0000000000000001\""));
    Ok(())
}

/// Three objects; the second and the third name the first in a kept block and in an unknown
/// field, the second also in its name and in a comment.
const NAMED: &str = r#"format = "t3dd.scene.v1"
id = "0aa0aa0aa0aa0aa0-0000000000000007"

[[object]]
id = "1f2c4a1b7e3d5f60-0000000000000001"
name = "Crate 1"

[[object]]
id = "1f2c4a1b7e3d5f60-0000000000000002"
name = "after 1f2c4a1b7e3d5f60-0000000000000001"

[object."far.module@1"]
friend = "1f2c4a1b7e3d5f60-0000000000000001"

# see 1f2c4a1b7e3d5f60-0000000000000001
[object."test.crate@2"]
label = "c2"
mass = 2.0
tags = []
count = 2
friend = "1f2c4a1b7e3d5f60-0000000000000001"

[[object]]
id = "1f2c4a1b7e3d5f60-0000000000000003"
name = "Crate 3"

[object."far.module@1"]
friend = "1f2c4a1b7e3d5f60-0000000000000001"

[object."test.crate@2"]
label = "c3"
mass = 3.0
tags = []
count = 3
friend = "1f2c4a1b7e3d5f60-0000000000000001"
"#;

/// A save under another path the session follows renews the identities written as text — kept
/// blocks, unknown fields — in the copy and in the open document, never those a name or a comment
/// cites; the open document takes them at the places the job found for an object not changed
/// since the copy, and searches again an object changed since.
#[test]
fn save_as_renews_the_identities_of_the_texts_not_those_of_names_nor_comments() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/named.scene.toml")?;
    let other = project_path("scenes/named-copy.scene.toml")?;
    put(&storage, &path, NAMED.as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let mut ids = IdSource::new(SessionSeed(23), 1)?;
    let options = SaveOptions {
        overwrite: false,
        save_as: Some(SaveAs {
            path: other.clone(),
            key: DocumentKey(ids.next()),
            ids: ids.split(16),
            switch: true,
        }),
    };
    let SaveBegin::Begun(mut run) = begin_save(
        &mut document,
        &mut state,
        options,
        &SceneSaveSettings::default(),
    )?
    else {
        return Err("a save under another path is begun".into());
    };
    while !run.copy_at_boundary(&document, &types, STEP_AT_120)? {}
    let work = run.take_work().ok_or("the work")?;
    // The third changes after the copy: its texts are searched again at the boundary.
    let old = StableId::parse("1f2c4a1b7e3d5f60-0000000000000001")?;
    let third = document
        .find(StableId::parse("1f2c4a1b7e3d5f60-0000000000000003")?)
        .ok_or("the third")?;
    document.advance_revision();
    document.set_name(third, Some("Crate three"))?;
    let mut saved = work.run(
        &mut SaveSerializer::new(),
        limits(),
        &mut InMemory { storage: &storage },
    )?;
    let new = saved
        .renewed
        .as_ref()
        .and_then(|renewed| renewed.of(old))
        .ok_or("the first renewed")?;
    state.record(&mut saved, &mut document, &types).outcome?;
    let on_disk = String::from_utf8(bytes_at(&storage, &other)?)?;
    for text in [on_disk, written(&document)?] {
        let cited = old.to_string();
        assert_eq!(text.matches(&cited).count(), 2, "{text}");
        assert!(
            text.contains(&format!("name = \"after {cited}\"")),
            "{text}"
        );
        assert!(text.contains(&format!("# see {cited}")), "{text}");
        assert_eq!(
            text.matches(&format!("friend = \"{new}\"")).count(),
            4,
            "{text}"
        );
    }
    Ok(())
}

/// A save under another path the session follows renews, in the open document, an identity
/// written since the copy: by an object made in a place free in the copy, and at a new place
/// of an object the copy held, both at the revision of the copy.
#[test]
fn save_as_renews_an_identity_written_since_the_copy() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/named.scene.toml")?;
    let other = project_path("scenes/named-copy.scene.toml")?;
    put(&storage, &path, NAMED.as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let old = StableId::parse("1f2c4a1b7e3d5f60-0000000000000001")?;
    let third = document
        .find(StableId::parse("1f2c4a1b7e3d5f60-0000000000000003")?)
        .ok_or("the third")?;
    document.advance_revision();
    document.remove_subtree(third, &types, &mut Removed::default())?;
    let mut saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a save")?;
    state.record(&mut saved, &mut document, &types).outcome?;
    let mut ids = IdSource::new(SessionSeed(29), 1)?;
    let options = SaveOptions {
        overwrite: false,
        save_as: Some(SaveAs {
            path: other.clone(),
            key: DocumentKey(ids.next()),
            ids: ids.split(16),
            switch: true,
        }),
    };
    let settings = SceneSaveSettings::default();
    let SaveBegin::Begun(mut run) = begin_save(&mut document, &mut state, options, &settings)?
    else {
        return Err("a save under another path is begun".into());
    };
    while !run.copy_at_boundary(&document, &types, STEP_AT_120)? {}
    let work = run.take_work().ok_or("the work")?;
    // At the revision of the copy: an object made in the free place, and a new override of the
    // second, each naming the first.
    let first = document.find(old).ok_or("the first")?;
    let second = document
        .find(StableId::parse("1f2c4a1b7e3d5f60-0000000000000002")?)
        .ok_or("the second")?;
    let made = StableId::parse("1f2c4a1b7e3d5f60-00000000000000ff")?;
    let slot = document.insert_object(made, Some(first), None, Some("Made"), "a0")?;
    assert_eq!(slot.raw().index(), third.raw().index());
    let target = old.to_string();
    for at in [slot, second] {
        document.set_override(
            at,
            &target,
            Some("test.crate@2"),
            Some("label"),
            OverrideEdit::Value("\"named\""),
            &mut KeysReplaced::default(),
        )?;
    }
    let mut saved = work.run(
        &mut SaveSerializer::new(),
        limits(),
        &mut InMemory { storage: &storage },
    )?;
    let new = saved
        .renewed
        .as_ref()
        .and_then(|renewed| renewed.of(old))
        .ok_or("the first renewed")?;
    state.record(&mut saved, &mut document, &types).outcome?;
    let text = written(&document)?;
    assert_eq!(
        text.matches(&format!("target = \"{new}\"")).count(),
        2,
        "{text}"
    );
    // Only the name and the comment of the second cite the old identity.
    assert_eq!(text.matches(&target).count(), 2, "{text}");
    Ok(())
}

/// A shelf: an instance of a board, and a variant whose overrides name the board through it.
const SHELF: &str = r#"format = "t3dd.scene.v1"
id = "bbbb000000000000-0000000000000001"

[[variant]]
name = "loaded"

[[variant.override]]
target = "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000010"
component = "test.crate@2"
field = "mass"
value = 9.0

[[variant.override]]
target = "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000010"
component = "test.crate@2"
field = "label"
value = "loaded"

[[object]]
id = "bbbb000000000000-0000000000000020"
name = "Shelf board"
order = "a0"
instance_of = { document = "aaaa000000000000-0000000000000001", path = "scenes/board.scene.toml" }

[[object.override]]
target = "aaaa000000000000-0000000000000010"
component = "test.crate@2"
field = "label"
value = "shelf"
"#;

/// An object made after the save began, in the place of an object removed before, is not in the
/// snapshot: the place is free there, as it was at the moment of the save.
#[test]
fn snapshot_leaves_out_an_object_made_in_a_free_place() -> Outcome {
    let types = types()?;
    let mut document = open(&crates(3), &types)?;
    let before = written(&document)?;
    let third = document
        .find(StableId::parse("1f2c4a1b7e3d5f60-0000000000000003")?)
        .ok_or("the third crate")?;
    document.advance_revision();
    document.remove_subtree(third, &types, &mut Removed::default())?;
    let removed = written(&document)?;
    assert_ne!(removed, before);
    let mut snapshot = SaveSnapshot::begin(&document, &paged(64));
    // Made at the revision of the snapshot: its page is copied before the place is taken, never
    // told by a revision.
    let made = StableId::parse("1f2c4a1b7e3d5f60-00000000000000ff")?;
    let first = document.slots().next().ok_or("the first crate")?;
    snapshot.before_insert(&document, &types, 1)?;
    let slot = document.insert_object(made, Some(first), None, Some("Made"), "a0")?;
    assert_eq!(slot.raw().index(), third.raw().index());
    snapshot.copy_pages(&document, &types, &mut || false)?;
    let copy = snapshot.finish().ok_or("the snapshot")?;
    assert_eq!(copy.find(made), None);
    assert_eq!(written(&copy)?, removed);
    Ok(())
}

/// A lamp whose light is a table of its own.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.lamp", version = 2)]
struct Lamp {
    power: f32,
    light: Light,
}

/// The light of a lamp.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.light")]
struct Light {
    intensity: f32,
}

impl Component for Lamp {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Lamp>().with_role(Role::Authored);
}

/// The step that brings a lamp of version 1 (`watts`) to version 2 (`power`).
static LAMP_WATTS_IS_POWER: &[t3dd_scene::migrate::MigrationStep] = t3dd_scene::scene_migrations! {
    "test.lamp": 1 => 2, "the watts are the power",
        ops: [RenameField { from: "watts", to: "power" }],
        fixture: ("watts = 1.0", "power = 1.0");
};

/// A block of several tables, migrated and not touched, is written again with every comment it
/// had: before its header, on its header line, on its fields, alone inside a list.
#[test]
fn an_untouched_block_of_several_tables_keeps_its_comments() -> Outcome {
    let types = types()?;
    let migrations = crate_migrations()?;
    let text = "format = \"t3dd.scene.v1\"\nid = \"0aa0aa0aa0aa0aa0-0000000000000004\"\n\n\
                [[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nname = \"Lamp\"\n\n\
                # the old lamp\n[object.\"test.lamp@1\"] # before the power\nwatts = 60.0 # in watts\n\
                notes = [ # the notes\n    # the first note\n    \"bright\",\n]\n\n\
                [object.\"test.lamp@1\".light]\nintensity = 3.0\n";
    let (document, report) = open_document(text, &types, &migrations)?;
    assert_eq!(report.migrated, 1);
    let again = written(&document)?;
    for comment in [
        "# the old lamp",
        "# before the power",
        "# in watts",
        "notes = [ # the notes\n    # the first note\n    \"bright\",\n]\n",
    ] {
        assert!(again.contains(comment), "{comment}: {again}");
    }
    assert!(again.contains("test.lamp@1"), "{again}");
    let (read, _) = open_document(&again, &types, &migrations)?;
    assert_eq!(written(&read)?, again);
    Ok(())
}

/// The validation of the canonical form follows `scene.save.migrate`: an old block not touched
/// is canonical under `touched`, as a save writes it again as it is; under `all` it is not.
#[test]
fn the_canonical_check_follows_the_migration_of_the_save() -> Outcome {
    let types = types()?;
    let migrations = crate_migrations()?;
    let text = old_crates();
    let context = read_context(&types, &migrations);
    let mut validator = Validator::new();
    let mut out = Validation::new();
    validator.validate_text(&text, &context, true, &mut out)?;
    assert_eq!(out.remarks().of(diff_codes::NOT_CANONICAL).count(), 0);
    validator.follow_save(SaveLimits {
        migrate_all: true,
        ..limits()
    });
    validator.validate_text(&text, &context, true, &mut out)?;
    assert!(out.remarks().of(diff_codes::NOT_CANONICAL).count() > 0);
    Ok(())
}

/// Under `scene.save.migrate = all`, a reading keeps no text of a migrated block: the one
/// reading of the setting (`SaveLimits`) gives the bounds of the reading, and a block not
/// touched is then written at the version of the code.
#[test]
fn a_reading_under_migrate_all_keeps_no_block_as_its_file_had_it() -> Outcome {
    let types = types()?;
    let migrations = crate_migrations()?;
    let text = old_crates();
    let all = SaveLimits {
        migrate_all: true,
        ..limits()
    };
    let context = DocumentRead {
        limits: all.reading(DocumentLimits::default()),
        ..read_context(&types, &migrations)
    };
    let mut document = Document::new();
    let mut report = ReadReport::new();
    document.read(&text, &context, &mut RecordReader::new(), &mut report)?;
    assert_eq!(report.migrated, 2);
    let mut serializer = SaveSerializer::new();
    let (touched, _) = serializer.serialize(&document, limits())?;
    assert!(!touched.contains("test.crate@1"), "{touched}");
    Ok(())
}

/// A step of a lamp that doubles its watts: it fails on watts that are no number.
static LAMP_WATTS_DOUBLED: &[t3dd_scene::migrate::MigrationStep] = t3dd_scene::scene_migrations! {
    "test.lamp": 1 => 2, "the watts doubled are the power",
        ops: [
            ScaleNumber { field: "watts", factor: 2.0 },
            RenameField { from: "watts", to: "power" },
        ],
        fixture: ("watts = 1.0", "power = 2.0");
};

/// A block of several tables whose steps fail is kept as its file had it — its comments, its
/// tables under their own headers — even when the reading keeps no block for the save
/// (`scene.save.migrate = all`).
#[test]
fn a_failed_block_of_several_tables_keeps_its_comments_under_migrate_all() -> Outcome {
    let types = types()?;
    let mut migrations = MigrationRegistry::new();
    migrations.declare(LAMP_WATTS_DOUBLED)?;
    // The step doubles `watts`, which is no number here: it fails.
    let text = "format = \"t3dd.scene.v1\"\nid = \"0aa0aa0aa0aa0aa0-0000000000000004\"\n\n\
                [[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nname = \"Lamp\"\n\n\
                # the old lamp\n[object.\"test.lamp@1\"] # before the power\nwatts = \"bright\" # in watts\n\
                \n[object.\"test.lamp@1\".light]\nintensity = 3.0\n";
    let all = SaveLimits {
        migrate_all: true,
        ..limits()
    };
    let context = DocumentRead {
        limits: all.reading(DocumentLimits::default()),
        ..read_context(&types, &migrations)
    };
    let mut document = Document::new();
    let mut report = ReadReport::new();
    document.read(text, &context, &mut RecordReader::new(), &mut report)?;
    assert_eq!(report.migrated, 0);
    let again = written(&document)?;
    for kept in [
        "# the old lamp",
        "# before the power",
        "# in watts",
        "[object.\"test.lamp@1\".light]",
    ] {
        assert!(again.contains(kept), "{kept}: {again}");
    }
    Ok(())
}

/// A path hint brought up to date rewrites only the path of the link: its time offset and its
/// scale stay; a duplicate of an identity, read only, is left as read and the save goes on.
#[test]
fn a_path_hint_keeps_the_other_keys_of_its_link() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/a.scene.toml")?;
    let link = "instance_of = { document = \"0bb0bb0bb0bb0bb0-0000000000000001\", path = \
                \"scenes/b.scene.toml\", time_offset = 2.0, time_scale = 0.5 }\n";
    let text = format!(
        "format = \"t3dd.scene.v1\"\nid = \"0aa0aa0aa0aa0aa0-0000000000000002\"\n\n\
         [[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n{link}\n\
         [[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n{link}\n\
         [[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\nname = \"Crate\"\n\n\
         [[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000003\"\n{link}"
    );
    put(&storage, &path, text.as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let duplicate = document.slots().find(|&slot| document.is_read_only(slot));
    assert!(duplicate.is_some());
    let mut index = DocumentIndex::new();
    index.add(
        "scenes/moved/b.scene.toml",
        DocumentKey(StableId::parse("0bb0bb0bb0bb0bb0-0000000000000001")?),
    );
    let crate_slot = document
        .find(StableId::parse("1f2c4a1b7e3d5f60-0000000000000002")?)
        .ok_or("the crate")?;
    document.advance_revision();
    document.set_component(
        crate_slot,
        &types,
        &Crate::default(),
        &mut Replaced::default(),
    )?;
    let SaveBegin::Begun(mut run) = begin_save(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &SceneSaveSettings::default(),
    )?
    else {
        return Err("a changed document is saved".into());
    };
    while !run.copy_at_boundary(&document, &types, STEP_AT_120)? {}
    let mut work = run.take_work().ok_or("the work")?;
    assert_eq!(work.refresh_path_hints(&index), 1);
    let mut saved = work.run(
        &mut SaveSerializer::new(),
        limits(),
        &mut InMemory { storage: &storage },
    )?;
    assert!(state.record(&mut saved, &mut document, &types).outcome?);
    let on_disk = String::from_utf8(bytes_at(&storage, &path)?)?;
    assert!(
        on_disk.contains(
            "instance_of = { document = \"0bb0bb0bb0bb0bb0-0000000000000001\", path = \
             \"scenes/moved/b.scene.toml\", time_offset = 2.0, time_scale = 0.5 }"
        ),
        "{on_disk}"
    );
    // The duplicates, read only, keep their hint; the open document took the new one.
    assert_eq!(
        on_disk.matches("scenes/b.scene.toml").count(),
        2,
        "{on_disk}"
    );
    assert_eq!(written(&document)?, on_disk);
    Ok(())
}

/// A path hint brought up to date is no edit: an object not touched keeps its migrated blocks as
/// its file had them, its hint written anew.
#[test]
fn a_path_hint_leaves_an_untouched_object_as_read() -> Outcome {
    let types = types()?;
    let migrations = crate_migrations()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/a.scene.toml")?;
    let text = old_crates().replacen(
        "name = \"Crate 1\"\n",
        "name = \"Crate 1\"\ninstance_of = { document = \"0bb0bb0bb0bb0bb0-0000000000000001\", \
         path = \"scenes/b.scene.toml\" }\n",
        1,
    );
    put(&storage, &path, text.as_bytes())?;
    let read = read_scene_file(&mut StorageCalls::immediate(&storage), &path)?;
    let (mut document, _) = open_document(&text, &types, &migrations)?;
    let mut state = SavedState::opened(
        FileStamp {
            path: path.clone(),
            hash: read.hash,
        },
        document.revision(),
    );
    let second = document
        .find(StableId::parse("1f2c4a1b7e3d5f60-0000000000000002")?)
        .ok_or("the second crate")?;
    document.advance_revision();
    document.set_component(second, &types, &Crate::default(), &mut Replaced::default())?;
    let SaveBegin::Begun(mut run) = begin_save(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &SceneSaveSettings::default(),
    )?
    else {
        return Err("a changed document is saved".into());
    };
    while !run.copy_at_boundary(&document, &types, STEP_AT_120)? {}
    let mut work = run.take_work().ok_or("the work")?;
    let mut index = DocumentIndex::new();
    index.add(
        "scenes/moved/b.scene.toml",
        DocumentKey(StableId::parse("0bb0bb0bb0bb0bb0-0000000000000001")?),
    );
    assert_eq!(work.refresh_path_hints(&index), 1);
    work.run(
        &mut SaveSerializer::new(),
        limits(),
        &mut InMemory { storage: &storage },
    )?;
    let on_disk = String::from_utf8(bytes_at(&storage, &path)?)?;
    let first = objects_of(&on_disk).first().copied().unwrap_or_default();
    assert!(first.contains("scenes/moved/b.scene.toml"), "{on_disk}");
    assert!(first.contains("test.crate@1"), "{on_disk}");
    assert!(first.contains("weight = 1.5 # in kilograms"), "{on_disk}");
    Ok(())
}

/// A reload whose files were read while an edit came is refused at the boundary: the edit is
/// kept, nothing replaced.
#[test]
fn a_reload_refuses_an_edit_made_while_it_read() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(3).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    put(&storage, &path, crates(2).as_bytes())?;
    let work = begin_reload(&document, &state, ReloadOptions::default())?;
    let migrations = MigrationRegistry::new();
    let context = read_context(&types, &migrations);
    let Reloaded::Read(read) =
        work.run(&mut InMemory { storage: &storage }, (&context, limits()))?
    else {
        return Err("a changed file is read again".into());
    };
    let first = document.slots().next().ok_or("an object")?;
    document.advance_revision();
    let kept = Crate {
        label: "kept".to_owned(),
        ..Crate::default()
    };
    document.set_component(first, &types, &kept, &mut Replaced::default())?;
    let refused = read.apply(&mut document, &mut state).outcome().err();
    assert_eq!(refused, Some(SaveError::UnsavedChanges));
    assert!(written(&document)?.contains("label = \"kept\""));
    assert_eq!(document.slots().count(), 3);
    Ok(())
}

/// A save under another path the session follows, made while a reload reads, refuses the end of
/// the reload: the document has another file and another identity, which the file read would
/// undo.
#[test]
fn a_reload_refuses_a_save_under_another_path_made_while_it_read() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    let other = project_path("scenes/copy.scene.toml")?;
    put(&storage, &path, crates(3).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    put(&storage, &path, crates(2).as_bytes())?;
    let work = begin_reload(&document, &state, ReloadOptions::default())?;
    let migrations = MigrationRegistry::new();
    let context = read_context(&types, &migrations);
    let Reloaded::Read(read) =
        work.run(&mut InMemory { storage: &storage }, (&context, limits()))?
    else {
        return Err("a changed file is read again".into());
    };
    let mut ids = IdSource::new(SessionSeed(21), 1)?;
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
    let mut saved =
        save_all(&mut document, &mut state, options, &storage, &types)?.ok_or("a save")?;
    state.record(&mut saved, &mut document, &types).outcome?;
    let refused = read.apply(&mut document, &mut state).outcome().err();
    assert_eq!(refused, Some(SaveError::UnsavedChanges));
    assert_eq!(state.path(), Some(&other));
    assert_eq!(document.key(), Some(key));
    assert_eq!(document.slots().count(), 3);
    Ok(())
}

/// For a document in shards, a header another tool changed refuses the save even when the save
/// does not write it.
#[test]
fn a_header_changed_on_disk_refuses_a_save_in_shards() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    let mut document = open(&crates_in_shards(8, 4), &types)?;
    document.advance_revision();
    let mut state = SavedState::never_saved(Some(header.clone()));
    let mut saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a first save")?;
    assert!(state.record(&mut saved, &mut document, &types).outcome?);
    let mut other = bytes_at(&storage, &header)?;
    other.extend_from_slice(b"# another tool\n");
    put(&storage, &header, &other)?;
    let first = document.slots().next().ok_or("an object")?;
    document.advance_revision();
    document.set_component(first, &types, &Crate::default(), &mut Replaced::default())?;
    let refused = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )
    .err();
    assert!(refused.is_some_and(|error| error.to_string().contains("command.conflict")));
    assert_eq!(bytes_at(&storage, &header)?, other);
    Ok(())
}

/// A document in shards saved once, then an object of it changed: the next save has a shard to
/// write, its header text the same.
fn sharded_and_changed(
    storage: &MemoryStorage,
    header: &StoragePath,
    types: &FrozenTypes,
) -> Outcome<(Document, SavedState, Vec<u8>)> {
    let mut document = open(&crates_in_shards(8, 4), types)?;
    document.advance_revision();
    let mut state = SavedState::never_saved(Some(header.clone()));
    let mut saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        storage,
        types,
    )?
    .ok_or("a first save")?;
    assert!(state.record(&mut saved, &mut document, types).outcome?);
    let written = bytes_at(storage, header)?;
    let first = document.slots().next().ok_or("an object")?;
    document.advance_revision();
    document.set_component(first, types, &Crate::default(), &mut Replaced::default())?;
    Ok((document, state, written))
}

/// An overwrite writes the header again over the one another tool changed, even when its text
/// did not change: the disk holds what the module says, and the next save is not refused.
#[test]
fn an_overwrite_writes_again_a_header_another_tool_changed() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    let (mut document, mut state, written) = sharded_and_changed(&storage, &header, &types)?;
    let mut other = written.clone();
    other.extend_from_slice(b"# another tool\n");
    put(&storage, &header, &other)?;
    let options = SaveOptions {
        overwrite: true,
        save_as: None,
    };
    let mut saved =
        save_all(&mut document, &mut state, options, &storage, &types)?.ok_or("a save")?;
    assert_eq!(bytes_at(&storage, &header)?, written);
    assert_eq!(saved.file.hash, ContentHash::of(&written));
    assert!(state.record(&mut saved, &mut document, &types).outcome?);
    let first = document.slots().next().ok_or("an object")?;
    document.advance_revision();
    let moved = Crate {
        label: "again".to_owned(),
        ..Crate::default()
    };
    document.set_component(first, &types, &moved, &mut Replaced::default())?;
    save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a save")?;
    Ok(())
}

/// A header another tool removed is written again by the next save, which names it.
#[test]
fn a_header_gone_is_written_again() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    let (mut document, mut state, written) = sharded_and_changed(&storage, &header, &types)?;
    storage
        .remove(&header)
        .map_err(StorageError::into_command)?;
    let saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a save")?;
    assert_eq!(bytes_at(&storage, &header)?, written);
    assert!(saved.written.files.iter().any(|file| file.path == header));
    Ok(())
}

/// The refusal of a file changed on the disk says what passes over it, never a reload that the
/// changes in memory would refuse.
#[test]
fn a_file_changed_says_what_to_do() {
    let path = StoragePath::new(StorageRoot::Project, "scenes/a.scene.toml");
    let said = path.map(|path| SaveError::FileChanged(path).to_string());
    assert!(
        said.as_deref()
            .is_some_and(|said| said.contains("overwrite")
                && said.contains("scene.save_as")
                && said.contains("scene.changes.clear"))
    );
}

/// A block kept outside any object, after an object of a clean shard, stays in that shard: the
/// header is not written for it, and only the dirty shard is.
#[test]
fn a_loose_block_stays_in_its_clean_shard() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    let shards = 4;
    let ids: Vec<StableId> = (1..=8_u64)
        .map(|rank| StableId::parse(&format!("1f2c4a1b7e3d5f60-{rank:016x}")))
        .collect::<Result<_, _>>()?;
    let first_shard = shard_of(*ids.first().ok_or("an id")?, shards);
    let other = ids
        .iter()
        .copied()
        .find(|&id| shard_of(id, shards) != first_shard)
        .ok_or("an object of another shard")?;
    let text = crates_in_shards(8, shards).replacen(
        "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"",
        "\n[[object]]\nid = \"not an identity\"\nname = \"Kept whole\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"",
        1,
    );
    let mut document = open(&text, &types)?;
    assert_eq!(document.loose_blocks().count(), 1);
    document.advance_revision();
    let mut state = SavedState::never_saved(Some(header.clone()));
    let mut saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a first save")?;
    assert!(state.record(&mut saved, &mut document, &types).outcome?);
    let header_bytes = bytes_at(&storage, &header)?;
    assert!(!String::from_utf8(header_bytes.clone())?.contains("Kept whole"));
    let slot = document.find(other).ok_or("the other object")?;
    document.advance_revision();
    document.set_component(slot, &types, &Crate::default(), &mut Replaced::default())?;
    let saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a second save")?;
    let paths: Vec<&StoragePath> = saved.written.files.iter().map(|file| &file.path).collect();
    let dirty = shard_path(&header, shard_of(other, shards), shards)?;
    assert_eq!(paths, vec![&dirty]);
    assert_eq!(bytes_at(&storage, &header)?, header_bytes);
    Ok(())
}

/// The count of shards of a header is read by the reader of TOML: an integer with separators
/// is the same count.
#[test]
fn the_count_of_shards_is_read_as_toml() {
    let header = b"format = \"t3dd.scene.v1\"\nid = \"0aa0aa0aa0aa0aa0-0000000000000001\"\n\
                   shards = 1_6\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n";
    assert_eq!(shard_count_in(header), Some(16));
    assert_eq!(shard_count_in(b"format = \"t3dd.scene.v1\"\n"), None);
    // Only the header is checked: bytes that are no text after it do not hide its count.
    let mut broken = header.to_vec();
    broken.extend_from_slice(b"\n[[object]]\nid = \"\xff\"\n");
    assert_eq!(shard_count_in(&broken), Some(16));
}

/// Samples: a component that is a list, wrapped.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.samples")]
struct Samples(Vec<u32>);

impl Component for Samples {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Samples>().with_role(Role::Authored);
}

/// A component that wraps a list too long is refused naming the field of the wrapper, never an
/// empty name.
#[test]
fn a_heavy_list_always_names_a_field() -> Outcome {
    let types = types()?;
    let mut document = open(&crates(1), &types)?;
    let first = document.slots().next().ok_or("an object")?;
    document.advance_revision();
    document.set_component(
        first,
        &types,
        &Samples(vec![0; 20]),
        &mut Replaced::default(),
    )?;
    let small = SaveLimits {
        inline_max_values: 16,
        ..limits()
    };
    let refused = SaveSerializer::new().serialize(&document, small).err();
    let Some(SaveError::HeavyInline { field, count, .. }) = refused else {
        return Err(format!("a refusal, not {refused:?}").into());
    };
    assert_eq!(field, "0");
    assert_eq!(count, 20);
    Ok(())
}

/// A file whose path a system the project may be opened on refuses is refused at the save,
/// with its path, before anything is copied or written and before the document changes
/// revision: a name longer than 255 bytes, or than the name of its temporary leaves, a whole
/// path longer than 1 024 bytes less the room of its temporary or of its kept copy, and, for a
/// document in shards, the files of its shards beside a header whose own path still passes.
#[test]
fn a_path_too_long_is_refused_at_the_save() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates_in_shards(3, 2).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let long_name = format!("scenes/{}.scene.toml", "n".repeat(250));
    // Under 255 bytes, but not with the name of its temporary beside it.
    let temporary = format!(
        "scenes/{}.toml",
        "m".repeat(255 - TEMPORARY_NAME_EXTRA_BYTES)
    );
    let deep = format!("{}/crates.scene.toml", vec!["f".repeat(200); 6].join("/"));
    // The header passes, the files of its shards beside it, with their temporary, do not.
    let room = 1_024 - TEMPORARY_NAME_EXTRA_BYTES.max(COPY_PATH_EXTRA_BYTES);
    let prefix = vec!["g".repeat(200); 4].join("/");
    let (file, shard, short_by) = ("s.toml", "objects/00.toml", 4);
    let filler = "f".repeat(room - prefix.len() - "/".len() - "/".len() - file.len() - short_by);
    let header = format!("{prefix}/{filler}/{file}");
    assert!(header.len() <= room && header.len() - file.len() + shard.len() > room);
    for (relative, name) in [
        (long_name, true),
        (temporary, true),
        (deep, false),
        (header, false),
    ] {
        let at = project_path(&relative)?;
        let mut ids = IdSource::new(SessionSeed(41), 1)?;
        let options = SaveOptions {
            overwrite: false,
            save_as: Some(SaveAs {
                path: at.clone(),
                key: DocumentKey(ids.next()),
                ids: ids.split(16),
                switch: true,
            }),
        };
        let revision = document.revision();
        let refused = begin_save(
            &mut document,
            &mut state,
            options,
            &SceneSaveSettings::default(),
        )
        .err()
        .ok_or("a path too long is refused")?;
        assert_eq!(refused.code(), codes::PATH_TOO_LONG, "{refused}");
        let SaveError::PathTooLong {
            path: said,
            name: on_name,
            ..
        } = &refused
        else {
            return Err(format!("not a path too long: {refused}").into());
        };
        assert_eq!(*on_name, name, "{refused}");
        assert!(said.relative.starts_with(&relative[..8]), "{refused}");
        assert!(refused.to_string().contains(&said.to_text()), "{refused}");
        assert_eq!(document.revision(), revision);
        assert!(state.is_clean(&document));
    }
    assert!(codes::ALL.contains(&&codes::PATH_TOO_LONG));
    let header = project_path("scenes/crates.scene.toml")?;
    let long = shard_path(&header, 0, 2)?;
    assert_eq!(long.relative, "scenes/objects/00.toml");
    Ok(())
}

/// A save under another path the session follows moves a clean document to its next revision
/// before its copy; refused afterwards — here, by its write — the document stays clean: a
/// reload, a closing are not refused for changes it does not have.
#[test]
fn a_refused_save_as_leaves_a_clean_document_clean() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(3).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    assert!(state.is_clean(&document));
    let mut ids = IdSource::new(SessionSeed(43), 1)?;
    let options = SaveOptions {
        overwrite: false,
        save_as: Some(SaveAs {
            path: project_path("scenes/copy.scene.toml")?,
            key: DocumentKey(ids.next()),
            ids: ids.split(16),
            switch: true,
        }),
    };
    storage.fail_writes_after(1);
    let before = document.revision();
    assert!(save_all(&mut document, &mut state, options, &storage, &types).is_err());
    assert!(document.revision() > before);
    assert!(state.is_clean(&document));
    // The host ends the save it will not record.
    state.save_ended(&mut document);
    assert!(begin_reload(&document, &state, ReloadOptions::default()).is_ok());
    Ok(())
}

/// A file read again that is not UTF-8 text is refused with its path and the offset of its
/// first byte that is not: the file of a document, and the file of a shard, named.
#[test]
fn a_file_read_again_that_is_not_text_says_where() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(3).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let mut bytes = crates(3).into_bytes();
    let offset = 40;
    if let Some(byte) = bytes.get_mut(offset) {
        *byte = 0xFF;
    }
    put(&storage, &path, &bytes)?;
    let refused = reload_to_end(
        &mut document,
        &mut state,
        ReloadOptions::default(),
        &storage,
        &types,
    )
    .err()
    .ok_or("a file not text is refused")?;
    assert_eq!(
        *refused,
        SaveError::NotText {
            path: path.clone(),
            offset: 40
        }
    );
    let said = refused.to_string();
    assert!(
        said.contains(&path.to_text()) && said.contains("40"),
        "{said}"
    );
    // A shard: its own file named, its own offset.
    let header = project_path("scenes/shelf.scene.toml")?;
    put(&storage, &header, crates_in_shards(3, 2).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &header, &types)?;
    document.advance_revision();
    let mut first = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a save")?;
    state.record(&mut first, &mut document, &types).outcome?;
    let holding = shard_of(StableId::parse("1f2c4a1b7e3d5f60-0000000000000001")?, 2);
    let shard = shard_path(&header, holding, 2)?;
    let mut bytes = bytes_at(&storage, &shard)?;
    assert!(bytes.len() > 4);
    if let Some(byte) = bytes.get_mut(3) {
        *byte = 0xC3;
    }
    if let Some(byte) = bytes.get_mut(4) {
        *byte = b'(';
    }
    put(&storage, &shard, &bytes)?;
    let refused = reload_to_end(
        &mut document,
        &mut state,
        ReloadOptions::default(),
        &storage,
        &types,
    )
    .err()
    .ok_or("a shard not text is refused")?;
    assert_eq!(
        *refused,
        SaveError::NotText {
            path: shard,
            offset: 3
        }
    );
    Ok(())
}

/// A save under another path the session follows gives the open document as it is at the
/// boundary — the objects renamed, moved, made and removed since the copy included — under the
/// identities of the copy: the text it writes is the text it wrote before, each identity of the
/// copy replaced by its new one, and the identity of the document by that of the copy.
#[test]
fn a_followed_save_as_gives_the_document_as_it_is_now() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(6).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let mut ids = IdSource::new(SessionSeed(47), 1)?;
    let key = DocumentKey(ids.next());
    let options = SaveOptions {
        overwrite: false,
        save_as: Some(SaveAs {
            path: project_path("scenes/copy.scene.toml")?,
            key,
            ids: ids.split(16),
            switch: true,
        }),
    };
    let settings = SceneSaveSettings::default();
    let SaveBegin::Begun(mut run) = begin_save(&mut document, &mut state, options, &settings)?
    else {
        return Err("a save under another path is begun".into());
    };
    while !run.copy_at_boundary(&document, &types, STEP_AT_120)? {}
    let work = run.take_work().ok_or("the work")?;
    let crate_at = |rank: u64| StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, rank);
    let slot = |document: &Document, rank: u64| {
        document
            .find(crate_at(rank))
            .ok_or_else(|| format!("the crate {rank}"))
    };
    // Since the copy: a crate renamed, one moved under another, one removed, one made.
    document.set_name(slot(&document, 2)?, Some("Renamed"))?;
    let third = slot(&document, 3)?;
    document.set_parent(slot(&document, 4)?, Some(third), None)?;
    document.remove_subtree(slot(&document, 5)?, &types, &mut Removed::default())?;
    let made = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0xff);
    document.insert_object(made, Some(slot(&document, 1)?), None, Some("Made"), "a0")?;
    let before = written(&document)?;
    let old_key = document.key().ok_or("the identity of the document")?;
    let mut saved = work.run(
        &mut SaveSerializer::new(),
        limits(),
        &mut InMemory { storage: &storage },
    )?;
    let renewed = saved.renewed.as_ref().ok_or("the identities given")?;
    let mut expected = before.replace(&old_key.0.to_string(), &key.0.to_string());
    for rank in 1..=6 {
        if let Some(new) = renewed.of(crate_at(rank)) {
            expected = expected.replace(&crate_at(rank).to_string(), &new.to_string());
        }
    }
    let first = renewed.of(crate_at(1)).ok_or("the first renewed")?;
    state.record(&mut saved, &mut document, &types).outcome?;
    assert_eq!(written(&document)?, expected);
    assert_eq!(document.key(), Some(key));
    assert_eq!(document.find(crate_at(1)), None);
    let first = document.find(first).ok_or("the first, renewed")?;
    assert_eq!(
        document.find(made).and_then(|slot| document.parent(slot)),
        Some(first)
    );
    assert_eq!(document.len(), 6);
    Ok(())
}

/// The options of a save under another path that the session follows, at `relative`.
fn followed_at(relative: &str, seed: u64) -> Outcome<SaveOptions> {
    let mut ids = IdSource::new(SessionSeed(seed), 1)?;
    Ok(SaveOptions {
        overwrite: false,
        save_as: Some(SaveAs {
            path: project_path(relative)?,
            key: DocumentKey(ids.next()),
            ids: ids.split(1_024),
            switch: true,
        }),
    })
}

/// A parent and its child removed, then given back (their places swap: the child takes the
/// place of the parent), after the copy of a save under another path that the session
/// follows: both are found by their new identity once the copy is taken, none dropped from
/// the index by the other.
#[test]
fn a_subtree_given_back_after_the_copy_stays_in_the_index() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    let mut text = crates(4);
    text.push_str(
        "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000005\"\n\
         parent = \"1f2c4a1b7e3d5f60-0000000000000003\"\nname = \"Child\"\n",
    );
    put(&storage, &path, text.as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let options = followed_at("scenes/copy.scene.toml", 51)?;
    let work = copied(&mut document, &mut state, options, &types)?.ok_or("the work")?;
    let parent = StableId::parse("1f2c4a1b7e3d5f60-0000000000000003")?;
    let child = StableId::parse("1f2c4a1b7e3d5f60-0000000000000005")?;
    let places = |document: &Document| {
        (
            document.find(parent).map(|slot| slot.raw().index()),
            document.find(child).map(|slot| slot.raw().index()),
        )
    };
    let before = places(&document);
    let mut removed = Removed::default();
    let slot = document.find(parent).ok_or("the parent")?;
    document.remove_subtree(slot, &types, &mut removed)?;
    let after = removed.after().and_then(|id| document.find(id));
    document.restore_subtree(&removed, after, &types)?;
    let given_back = places(&document);
    assert_ne!(before, given_back, "the places did not swap");
    let mut saved = run_work(work, &storage)?;
    let renewed = saved.renewed.as_ref().ok_or("the identities given")?;
    let (new_parent, new_child) = (
        renewed.of(parent).ok_or("the parent renewed")?,
        renewed.of(child).ok_or("the child renewed")?,
    );
    state.record(&mut saved, &mut document, &types).outcome?;
    let found_parent = document
        .find(new_parent)
        .ok_or("the parent, by its new identity")?;
    let found_child = document
        .find(new_child)
        .ok_or("the child, by its new identity")?;
    assert_eq!(document.parent(found_child), Some(found_parent));
    assert_eq!(document.len(), 5);
    Ok(())
}

/// A followed save under another path that fails ends (its token dropped, `save_ended`): a
/// reload and a new save are no longer refused, and the next followed save takes again only
/// what changed since its own copy — the change made during the save that failed is in its
/// copy, not taken again.
#[test]
fn a_failed_followed_save_ends_and_the_next_one_starts_anew() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(3).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let options = followed_at("scenes/copy.scene.toml", 53)?;
    let work = copied(&mut document, &mut state, options, &types)?.ok_or("the work")?;
    let first = document
        .find(StableId::parse("1f2c4a1b7e3d5f60-0000000000000001")?)
        .ok_or("the first")?;
    document.set_name(first, Some("During the first save"))?;
    storage.fail_writes_after(1);
    assert!(run_work(work, &storage).is_err());
    // The job refused, its token went with it: the save is over, the host says it too.
    assert!(!state.follows_a_save());
    state.save_ended(&mut document);
    assert!(begin_reload(&document, &state, ReloadOptions::default()).is_ok());
    storage.fail_writes_after(0);
    let options = followed_at("scenes/copy-2.scene.toml", 55)?;
    let work = copied(&mut document, &mut state, options, &types)?.ok_or("the work")?;
    let second = document
        .find(StableId::parse("1f2c4a1b7e3d5f60-0000000000000002")?)
        .ok_or("the second")?;
    document.set_name(second, Some("During the second save"))?;
    let mut saved = run_work(work, &storage)?;
    state.record(&mut saved, &mut document, &types).outcome?;
    let text = written(&document)?;
    assert!(text.contains("During the first save"), "{text}");
    assert!(text.contains("During the second save"), "{text}");
    assert_eq!(
        state.path(),
        Some(&project_path("scenes/copy-2.scene.toml")?)
    );
    Ok(())
}

/// While a save under another path that the session follows is under way, a reload is refused
/// (its end would take the copy over what is read), and so is another save; a save under
/// another path followed is refused while a plain save is under way. A document replaced whole
/// while the copy was written (read again) is not taken over: the copy is written, the session
/// stays on its file, and says so.
#[test]
fn a_followed_save_refuses_a_reload_and_a_second_save() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(3).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let settings = SceneSaveSettings::default();
    // A plain save under way: no followed save beside it.
    document.advance_revision();
    let SaveBegin::Begun(plain) =
        begin_save(&mut document, &mut state, SaveOptions::default(), &settings)?
    else {
        return Err("a save is begun".into());
    };
    let refused = begin_save(
        &mut document,
        &mut state,
        followed_at("scenes/copy.scene.toml", 57)?,
        &settings,
    )
    .err()
    .ok_or("a followed save beside a save is refused")?;
    assert_eq!(refused.code(), codes::SAVE_UNDER_WAY, "{refused}");
    drop(plain);
    state.save_ended(&mut document);
    // A followed save under way: neither a reload, nor another save.
    let options = followed_at("scenes/copy.scene.toml", 59)?;
    let work = copied(&mut document, &mut state, options, &types)?.ok_or("the work")?;
    let reload = begin_reload(&document, &state, ReloadOptions::default())
        .err()
        .ok_or("a reload is refused")?;
    assert_eq!(reload.code(), codes::SAVE_UNDER_WAY);
    assert!(reload.to_string().contains("scene.saved"), "{reload}");
    for options in [
        SaveOptions::default(),
        followed_at("scenes/other.scene.toml", 61)?,
    ] {
        assert_eq!(
            begin_save(&mut document, &mut state, options, &settings).err(),
            Some(SaveError::SaveUnderWay)
        );
    }
    // The document replaced whole meanwhile, as a reading would.
    document.replace_with(open(&crates(3), &types)?);
    let mut saved = run_work(work, &storage)?;
    let copy = project_path("scenes/copy.scene.toml")?;
    let recorded = state.record(&mut saved, &mut document, &types);
    assert_eq!(
        recorded.outcome.err(),
        Some(SaveError::NotFollowed(copy.clone()))
    );
    assert!(recorded.released.is_some());
    assert!(saved.renewed.is_none());
    assert_eq!(state.path(), Some(&path));
    assert!(storage.exists(&copy));
    assert!(!state.follows_a_save());
    Ok(())
}

/// The end of a save under another path that the session follows frees nothing of the
/// document the copy replaces: `record` hands it back (`Recorded::released`), for a job to drop. The frees of
/// the boundary are those of the objects changed since the copy, whatever the size of the
/// document; the document released is dropped afterwards, elsewhere.
#[test]
fn a_followed_save_frees_nothing_of_the_old_document_at_the_boundary() -> Outcome {
    let types = types()?;
    let mut frees = Vec::new();
    for count in [16_u32, 256] {
        let storage = MemoryStorage::new();
        let path = project_path("scenes/crates.scene.toml")?;
        put(&storage, &path, crates(count).as_bytes())?;
        let (mut document, mut state) = opened(&storage, &path, &types)?;
        let options = followed_at("scenes/copy.scene.toml", 63)?;
        let work = copied(&mut document, &mut state, options, &types)?.ok_or("the work")?;
        let mut saved = run_work(work, &storage)?;
        let mut recorded = None;
        let counted = ::allocation_counter::measure(|| {
            recorded = Some(state.record(&mut saved, &mut document, &types));
        });
        frees.push(i64::try_from(counted.count_total)? - counted.count_current);
        let recorded = recorded.ok_or("recorded")?;
        assert!(recorded.outcome?);
        // The event keeps neither the old document nor the identities given.
        assert!(saved.renewed.is_none());
        let released = recorded.released.ok_or("the old document released")?;
        std::thread::spawn(move || drop(released.into_document()))
            .join()
            .map_err(|_| "the drop of the old document")?;
    }
    assert_eq!(frees.first(), frees.last(), "{frees:?}");
    Ok(())
}

/// One save of a document at a time, whatever its kind: a second plain save while the first is
/// under way is refused, so that the first to end never clears the mark of the other; once the
/// first is recorded, a new save is taken.
#[test]
fn a_save_is_refused_while_another_save_of_the_document_is_under_way() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(3).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    document.advance_revision();
    let work =
        copied(&mut document, &mut state, SaveOptions::default(), &types)?.ok_or("the work")?;
    assert!(state.saves());
    let refused = begin_save(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &SceneSaveSettings::default(),
    )
    .err()
    .ok_or("a second plain save is refused")?;
    assert_eq!(refused.code(), codes::SAVE_UNDER_WAY, "{refused}");
    let mut saved = run_work(work, &storage)?;
    state.record(&mut saved, &mut document, &types).outcome?;
    assert!(!state.saves());
    document.advance_revision();
    assert!(
        save_all(
            &mut document,
            &mut state,
            SaveOptions::default(),
            &storage,
            &types
        )?
        .is_some()
    );
    Ok(())
}

/// The end of a save is sure: a run given up, or a job whose error is passed up, drops its
/// token, which ends the save; the next save is taken without the host saying anything.
#[test]
fn a_dropped_save_run_ends_the_save() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(3).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let settings = SceneSaveSettings::default();
    let options = followed_at("scenes/copy.scene.toml", 65)?;
    let SaveBegin::Begun(run) = begin_save(&mut document, &mut state, options, &settings)? else {
        return Err("a save under another path is begun".into());
    };
    assert!(state.follows_a_save());
    drop(run);
    assert!(!state.follows_a_save());
    // A job refused, its error passed up: its work, and the token with it, dropped.
    let options = followed_at("scenes/copy.scene.toml", 67)?;
    let work = copied(&mut document, &mut state, options, &types)?.ok_or("the work")?;
    storage.fail_writes_after(1);
    assert!(run_work(work, &storage).is_err());
    storage.fail_writes_after(0);
    assert!(!state.saves());
    assert!(begin_reload(&document, &state, ReloadOptions::default()).is_ok());
    let options = followed_at("scenes/copy-2.scene.toml", 69)?;
    let mut saved =
        save_all(&mut document, &mut state, options, &storage, &types)?.ok_or("a save")?;
    state.record(&mut saved, &mut document, &types).outcome?;
    assert_eq!(
        state.path(),
        Some(&project_path("scenes/copy-2.scene.toml")?)
    );
    Ok(())
}

/// The end of a reload frees nothing of a document at the boundary: the document replaced
/// comes back (`ReloadApplied::released`), and so does the one read when the end is refused,
/// for a job to drop. The frees of the boundary are the same for 16 objects and for 256.
#[test]
fn a_reload_frees_nothing_of_a_document_at_the_boundary() -> Outcome {
    let types = types()?;
    let migrations = MigrationRegistry::new();
    let context = read_context(&types, &migrations);
    let mut frees = Vec::new();
    for count in [16_u32, 256] {
        let storage = MemoryStorage::new();
        let path = project_path("scenes/crates.scene.toml")?;
        put(&storage, &path, crates(count).as_bytes())?;
        let (mut document, mut state) = opened(&storage, &path, &types)?;
        put(&storage, &path, crates(count + 1).as_bytes())?;
        for refuse in [false, true] {
            let work = begin_reload(&document, &state, ReloadOptions::default())?;
            if refuse {
                put(&storage, &path, crates(count).as_bytes())?;
            }
            let Reloaded::Read(read) =
                work.run(&mut InMemory { storage: &storage }, (&context, limits()))?
            else {
                return Err("a changed file is read again".into());
            };
            if refuse {
                document.advance_revision();
            }
            let mut applied = None;
            let counted = ::allocation_counter::measure(|| {
                applied = Some(read.apply(&mut document, &mut state));
            });
            frees.push(i64::try_from(counted.count_total)? - counted.count_current);
            let spent = match applied.ok_or("applied")? {
                ReloadApplied::Applied { released, .. } => {
                    assert!(!refuse);
                    std::thread::spawn(move || drop(released.into_document()))
                }
                ReloadApplied::Refused { read, .. } => {
                    assert!(refuse);
                    std::thread::spawn(move || drop(read))
                }
            };
            spent.join().map_err(|_| "the drop of a document")?;
        }
    }
    let (small, large) = frees.split_at(2);
    assert_eq!(small, large, "{frees:?}");
    Ok(())
}

/// A followed save fills the room a former one released, emptied off the frame
/// (`Released::into_room`, `begin_save_in`): its copy allocates less than one made anew — no new
/// document, its buffers taken again. A save refused, or with nothing to do, leaves the room to
/// its caller.
#[test]
fn a_followed_save_fills_the_room_a_former_one_released() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(64).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let options = followed_at("scenes/copy.scene.toml", 71)?;
    let mut saved =
        save_all(&mut document, &mut state, options, &storage, &types)?.ok_or("a save")?;
    let recorded = state.record(&mut saved, &mut document, &types);
    recorded.outcome?;
    // In a job: emptied, its buffers kept.
    let room = recorded
        .released
        .ok_or("released")?
        .into_room()
        .ok_or("a room")?;
    let settings = SceneSaveSettings::default();
    // Refused, or nothing to do: the room stays the caller's, never freed in the frame.
    let mut room = Some(room);
    document.advance_revision();
    let SaveBegin::Begun(mut plain) =
        begin_save(&mut document, &mut state, SaveOptions::default(), &settings)?
    else {
        return Err("a save is begun".into());
    };
    let options = followed_at("scenes/copy-2.scene.toml", 75)?;
    assert!(begin_save_in(&mut document, &mut state, options, (&settings, &mut room)).is_err());
    assert!(room.is_some());
    plain.snapshot_mut().copy_rest(&document, &types)?;
    let mut plain = plain.take_work().ok_or("the work")?.run(
        &mut SaveSerializer::new(),
        limits(),
        &mut InMemory { storage: &storage },
    )?;
    state.record(&mut plain, &mut document, &types).outcome?;
    let unchanged = begin_save_in(
        &mut document,
        &mut state,
        SaveOptions::default(),
        (&settings, &mut room),
    )?;
    assert!(matches!(unchanged, SaveBegin::Unchanged));
    assert!(room.is_some());
    let mut allocations = Vec::new();
    for mut room in [None, room] {
        let options = followed_at("scenes/copy-2.scene.toml", 73)?;
        let mut work = None;
        let mut copied = Ok(());
        let mut begun = Err(Box::new(SaveError::NoPath));
        let counted = t3dd_base::test_support::allocations_of!(|| {
            begun = begin_save_in(&mut document, &mut state, options, (&settings, &mut room))
                .map_err(Box::new);
            if let Ok(SaveBegin::Begun(run)) = &mut begun {
                copied = run.snapshot_mut().copy_rest(&document, &types);
                work = run.take_work();
            }
        });
        begun?;
        copied?;
        allocations.push(counted);
        drop(work.ok_or("the work")?);
    }
    let (anew, refilled) = (allocations.first(), allocations.last());
    assert!(refilled < anew, "{allocations:?}");
    Ok(())
}

/// The mark of a save leaves only with that save: `save_ended` forgets a save whose token is
/// dropped, never one begun since; and a `Saved` recorded twice changes nothing the second
/// time — the save begun since stays under way.
#[test]
fn a_save_ended_or_recorded_late_leaves_the_mark_of_the_next() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(3).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let settings = SceneSaveSettings::default();
    // A: its token drops on the job thread; B begins; the host then says A ended.
    document.advance_revision();
    let SaveBegin::Begun(first) =
        begin_save(&mut document, &mut state, SaveOptions::default(), &settings)?
    else {
        return Err("a save is begun".into());
    };
    std::thread::spawn(move || drop(first))
        .join()
        .map_err(|_| "the drop of the first save")?;
    let SaveBegin::Begun(mut second) =
        begin_save(&mut document, &mut state, SaveOptions::default(), &settings)?
    else {
        return Err("the next save is begun".into());
    };
    state.save_ended(&mut document);
    assert!(state.saves());
    // B recorded, then recorded again once C began: C stays under way.
    second.snapshot_mut().copy_rest(&document, &types)?;
    let mut saved = second.take_work().ok_or("the work")?.run(
        &mut SaveSerializer::new(),
        limits(),
        &mut InMemory { storage: &storage },
    )?;
    assert!(state.record(&mut saved, &mut document, &types).outcome?);
    document.advance_revision();
    let work =
        copied(&mut document, &mut state, SaveOptions::default(), &types)?.ok_or("a third save")?;
    let again = state.record(&mut saved, &mut document, &types);
    assert!(again.released.is_none());
    assert!(state.saves());
    drop(work);
    assert!(!state.saves());
    Ok(())
}

/// The end of a reload refused gives back the whole reading, which applies once the cause is
/// gone: a save leaving the session on its file, under way, then recorded.
#[test]
fn a_refused_reload_gives_back_its_reading() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(3).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    put(&storage, &path, crates(4).as_bytes())?;
    let work = begin_reload(&document, &state, ReloadOptions::default())?;
    let migrations = MigrationRegistry::new();
    let context = read_context(&types, &migrations);
    let Reloaded::Read(read) =
        work.run(&mut InMemory { storage: &storage }, (&context, limits()))?
    else {
        return Err("a changed file is read again".into());
    };
    let mut ids = IdSource::new(SessionSeed(77), 1)?;
    let left = SaveOptions {
        overwrite: false,
        save_as: Some(SaveAs {
            path: project_path("scenes/left.scene.toml")?,
            key: DocumentKey(ids.next()),
            ids: ids.split(16),
            switch: false,
        }),
    };
    let work = copied(&mut document, &mut state, left, &types)?.ok_or("a save")?;
    let ReloadApplied::Refused { error, read } = read.apply(&mut document, &mut state) else {
        return Err("the end of a reload during a save is refused".into());
    };
    assert_eq!(error, SaveError::SaveUnderWay);
    let mut saved = run_work(work, &storage)?;
    state.record(&mut saved, &mut document, &types).outcome?;
    assert!(read.apply(&mut document, &mut state).outcome().is_ok());
    assert_eq!(document.slots().count(), 4);
    Ok(())
}

/// A document in shards opened from its files (`SavedState::opened_in_shards`, as the opening
/// does) knows each shard as read: unchanged, a save writes nothing; one object changed, its
/// shard alone is written.
#[test]
fn a_document_opened_in_shards_writes_only_its_dirty_shard() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    let shards = 4;
    let mut document = open(&crates_in_shards(40, shards), &types)?;
    document.advance_revision();
    let mut state = SavedState::never_saved(Some(header.clone()));
    let mut saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a first save")?;
    state.record(&mut saved, &mut document, &types).outcome?;
    // Opened again from its files.
    let header_bytes = bytes_at(&storage, &header)?;
    let (mut text, mut files) = (SceneText::default(), Vec::new());
    read_shards(
        &mut StorageCalls::immediate(&storage),
        &header,
        shards,
        (&header_bytes, None),
        &mut text,
        &mut files,
    )?;
    let mut document = open(&text.text, &types)?;
    let stamp = FileStamp {
        path: header.clone(),
        hash: ContentHash::of(&header_bytes),
    };
    let mut state = SavedState::opened_in_shards(stamp, &files, &document);
    assert!(state.is_clean(&document));
    assert!(
        save_all(
            &mut document,
            &mut state,
            SaveOptions::default(),
            &storage,
            &types
        )?
        .is_none()
    );
    let last = StableId::parse("1f2c4a1b7e3d5f60-0000000000000028")?;
    let slot = document.find(last).ok_or("the last crate")?;
    document.advance_revision();
    document.set_name(slot, Some("Renamed"))?;
    let saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a save of one shard")?;
    let shard = shard_path(&header, shard_of(last, shards), shards)?;
    assert_eq!(saved.written.files.len(), 1);
    assert_eq!(
        saved.written.files.first().map(|file| &file.path),
        Some(&shard)
    );
    Ok(())
}

/// A document of 40 crates saved in 4 shards at `header`, and what the module keeps of it.
fn saved_in_shards(
    storage: &MemoryStorage,
    header: &StoragePath,
    types: &FrozenTypes,
) -> Outcome<(Document, SavedState)> {
    let mut document = open(&crates_in_shards(40, 4), types)?;
    document.advance_revision();
    let mut state = SavedState::never_saved(Some(header.clone()));
    let mut saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        storage,
        types,
    )?
    .ok_or("a first save")?;
    state.record(&mut saved, &mut document, types).outcome?;
    Ok((document, state))
}

/// The text of the shard file `shard` of the 4 beside `header`.
fn shard_text(storage: &MemoryStorage, header: &StoragePath, shard: u32) -> Outcome<String> {
    let path = shard_path(header, shard, 4)?;
    Ok(String::from_utf8(bytes_at(storage, &path)?)?)
}

/// The document of the 4 shards beside `header`, read anew, and what its reading says.
fn read_in_shards(
    storage: &MemoryStorage,
    header: &StoragePath,
    types: &FrozenTypes,
) -> Outcome<(Document, ReadReport)> {
    read_in_shards_of(4, storage, header, types)
}

/// The document of the `count` shards beside `header`, read anew, and what its reading says.
fn read_in_shards_of(
    count: u32,
    storage: &MemoryStorage,
    header: &StoragePath,
    types: &FrozenTypes,
) -> Outcome<(Document, ReadReport)> {
    let header_bytes = bytes_at(storage, header)?;
    let (mut text, mut files) = (SceneText::default(), Vec::new());
    read_shards(
        &mut StorageCalls::immediate(storage),
        header,
        count,
        (&header_bytes, None),
        &mut text,
        &mut files,
    )?;
    let migrations = MigrationRegistry::new();
    let mut document = Document::new();
    let mut report = ReadReport::new();
    document.read_scene_text(
        &text,
        &read_context(types, &migrations),
        &mut RecordReader::new(),
        &mut report,
    )?;
    Ok((document, report))
}

/// Reads again the files another tool changed.
fn reload(
    (document, state): (&mut Document, &mut SavedState),
    storage: &MemoryStorage,
    types: &FrozenTypes,
) -> Outcome {
    assert_eq!(
        reload_all(document, state, ReloadOptions::default(), storage, types),
        Ok(true)
    );
    Ok(())
}

/// Renames an object of the shard `shard`, then saves.
fn save_a_change_in(
    (document, state): (&mut Document, &mut SavedState),
    shard: u32,
    storage: &MemoryStorage,
    types: &FrozenTypes,
) -> Outcome<Saved> {
    let slot = document
        .slots()
        .find(|&slot| document.id(slot).is_some_and(|id| shard_of(id, 4) == shard))
        .ok_or("an object of the shard")?;
    document.advance_revision();
    document.set_name(slot, Some("Renamed"))?;
    let mut saved = save_all(document, state, SaveOptions::default(), storage, types)?
        .ok_or("a save of one shard")?;
    state.record(&mut saved, document, types).outcome?;
    Ok(saved)
}

/// A text of several lines never closed in a shard file stays in it, whatever delimiter the next
/// one holds: no object of another shard is taken with it, none is lost by a save, and the
/// comment that ends a shard file stays in it, once.
#[test]
fn a_text_left_open_in_a_shard_takes_no_object_of_the_next() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    let (mut document, mut state) = saved_in_shards(&storage, &header, &types)?;
    let broken = "[[object]]\nid = '''\nnever closed";
    let note = "# the mark ''' in a note";
    for (shard, added) in [(0, broken), (1, note)] {
        let text = format!("{}\n{added}\n", shard_text(&storage, &header, shard)?);
        put(&storage, &shard_path(&header, shard, 4)?, text.as_bytes())?;
    }
    for shard in [1, 0] {
        reload((&mut document, &mut state), &storage, &types)?;
        assert_eq!(document.slots().count(), 40, "every object read");
        assert_eq!(document.loose_blocks().count(), 1);
        let saved = save_a_change_in((&mut document, &mut state), shard, &storage, &types)?;
        assert_eq!(saved.written.files.len(), 1, "its shard alone");
        let mut whole = String::new();
        for shard in 0..4 {
            whole.push_str(&shard_text(&storage, &header, shard)?);
        }
        assert_eq!(
            whole.matches("[[object]]").count(),
            41,
            "the crates and the broken block"
        );
        assert_eq!(whole.matches(note).count(), 1, "the note, once");
        let first = shard_text(&storage, &header, 0)?;
        assert!(first.ends_with(&format!("\n{broken}\n")), "{first}");
        let second = shard_text(&storage, &header, 1)?;
        assert!(second.ends_with(&format!("\n{note}\n")), "{second}");
        // Another tool touches the last shard, so that the document is read again.
        let mut last = shard_text(&storage, &header, 3)?;
        last.push_str("# touched\n");
        put(&storage, &shard_path(&header, 3, 4)?, last.as_bytes())?;
    }
    Ok(())
}

/// A block that cannot be read, first in its shard file, stays in that file: the save of its
/// shard never drops it, the save of the shard before never copies it.
#[test]
fn a_broken_block_first_in_its_shard_stays_there() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    let (mut document, mut state) = saved_in_shards(&storage, &header, &types)?;
    let broken = "[[object]]\nid = = 1\n";
    let second = format!("{broken}{}", shard_text(&storage, &header, 1)?);
    put(&storage, &shard_path(&header, 1, 4)?, second.as_bytes())?;
    reload((&mut document, &mut state), &storage, &types)?;
    for changed in [1, 0] {
        save_a_change_in((&mut document, &mut state), changed, &storage, &types)?;
        for shard in 0..4 {
            let text = shard_text(&storage, &header, shard)?;
            assert_eq!(
                text.contains("id = = 1"),
                shard == 1,
                "the shard {shard} after a save of the shard {changed}"
            );
        }
        assert!(shard_text(&storage, &header, 1)?.starts_with(broken));
    }
    Ok(())
}

/// What is said of a block of a shard file names that file, by its rank, and the line of the
/// block in it, not in the text put together.
#[test]
fn a_broken_block_of_a_shard_is_said_at_its_line_of_its_file() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    saved_in_shards(&storage, &header, &types)?;
    let second = format!(
        "{}\n[[object]]\nid = = 1\n",
        shard_text(&storage, &header, 1)?
    );
    put(&storage, &shard_path(&header, 1, 4)?, second.as_bytes())?;
    let (_, report) = read_in_shards(&storage, &header, &types)?;
    let spot = report
        .remarks
        .of(t3dd_scene::format::codes::PARSE_FAILED)
        .map(|remark| remark.spot)
        .next()
        .ok_or("the broken block said")?;
    let before = second.split("id = = 1").next().unwrap_or_default();
    assert_eq!(spot.shard, Some(1));
    assert_eq!(spot.line, u32::try_from(before.matches('\n').count() + 1)?);
    Ok(())
}

/// What a shard file holds outside any object is a part of it: changed alone, it makes its
/// shard dirty, and no other.
#[test]
fn a_text_outside_any_object_changed_alone_makes_its_shard_dirty() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    saved_in_shards(&storage, &header, &types)?;
    let whole = shard_text(&storage, &header, 1)?;
    let mut stamps = Vec::new();
    for added in ["", "# a note\n", "# another\n", "[[object]]\nid = = 1\n"] {
        let text = format!("{whole}\n{added}");
        put(&storage, &shard_path(&header, 1, 4)?, text.as_bytes())?;
        let (document, _) = read_in_shards(&storage, &header, &types)?;
        let mut of_document = Vec::new();
        t3dd_scene::save::ShardStamp::of_files(&document, &[], &mut of_document);
        let members: Vec<_> = of_document.iter().map(|stamp| stamp.members).collect();
        assert!(!stamps.contains(&members), "{added:?} is a change");
        if let Some(first) = stamps.first() {
            let changed: Vec<usize> = (0..4).filter(|&at| members[at] != first[at]).collect();
            assert_eq!(changed, [1], "its shard alone");
        }
        stamps.push(members);
    }
    Ok(())
}

/// What a shard file holds before its first object is kept in it, first, and said at its line:
/// the mark of a text merge left there, a line an editor broke; comments alone are kept too.
#[test]
fn a_text_before_the_first_object_of_a_shard_stays_in_it() -> Outcome {
    let types = types()?;
    for (added, said) in [
        ("<<<<<<< HEAD\n", 1),
        ("# kept\n\n[[objet]]\nid = 4\n", 3),
        ("note = 1\n", 1),
    ] {
        for shard in [0, 1] {
            let storage = MemoryStorage::new();
            let header = project_path("scenes/city.scene/scene.toml")?;
            let (mut document, mut state) = saved_in_shards(&storage, &header, &types)?;
            let head = bytes_at(&storage, &header)?;
            let text = format!("{added}{}", shard_text(&storage, &header, shard)?);
            put(&storage, &shard_path(&header, shard, 4)?, text.as_bytes())?;
            let (_, report) = read_in_shards(&storage, &header, &types)?;
            let spot = report
                .remarks
                .of(t3dd_scene::format::codes::PARSE_FAILED)
                .map(|remark| remark.spot)
                .next()
                .ok_or("said")?;
            assert_eq!((spot.shard, spot.line), (Some(shard), said), "{added}");
            reload((&mut document, &mut state), &storage, &types)?;
            assert_eq!(document.slots().count(), 40);
            for changed in [shard, 2] {
                save_a_change_in((&mut document, &mut state), changed, &storage, &types)?;
                let text = shard_text(&storage, &header, shard)?;
                assert!(text.starts_with(added.trim_end()), "{text}");
                assert_eq!(text.matches(added.trim_end()).count(), 1);
                assert_eq!(bytes_at(&storage, &header)?, head, "the header as it was");
            }
            // Written in one file, it stays a block of its own, and spoils no object.
            let whole = written(&document)?;
            assert_eq!(whole.matches(added.trim_end()).count(), 1);
            let again = open(&whole, &types)?;
            assert_eq!(again.slots().count(), 40);
            assert_eq!(again.loose_blocks().count(), 1);
            assert_eq!(written(&again)?, whole);
        }
    }
    Ok(())
}

/// The first object of a shard file opens though a person indented its line, or an editor began
/// the file with the mark of the order of bytes.
#[test]
fn the_first_object_of_a_shard_opens_indented_or_after_a_mark() -> Outcome {
    let types = types()?;
    for before in ["  ", "\u{feff}"] {
        let storage = MemoryStorage::new();
        let header = project_path("scenes/city.scene/scene.toml")?;
        saved_in_shards(&storage, &header, &types)?;
        let text = format!("{before}{}", shard_text(&storage, &header, 1)?.trim_start());
        assert!(text.starts_with(&format!("{before}[[object]]")));
        put(&storage, &shard_path(&header, 1, 4)?, text.as_bytes())?;
        let (document, report) = read_in_shards(&storage, &header, &types)?;
        assert_eq!(document.slots().count(), 40);
        assert_eq!(
            report
                .remarks
                .of(t3dd_scene::format::codes::PARSE_FAILED)
                .count(),
            0
        );
    }
    Ok(())
}

/// A comment TOML refuses, alone in its shard file, is kept apart: an object added there later
/// still reads.
#[test]
fn a_comment_toml_refuses_spoils_no_object() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    let (mut document, mut state) = saved_in_shards(&storage, &header, &types)?;
    put(&storage, &shard_path(&header, 2, 4)?, b"# a \x01 note\n")?;
    reload((&mut document, &mut state), &storage, &types)?;
    assert_eq!(document.loose_blocks().count(), 1, "said and kept apart");
    let id = (0..)
        .map(|rank| StableId::from_parts(7, rank))
        .find(|&id| shard_of(id, 4) == 2)
        .ok_or("an identity of the shard")?;
    document.advance_revision();
    let parent = document.slots().last();
    document.insert_object(id, parent, None, Some("Added"), "a0")?;
    let mut saved = save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a save")?;
    state.record(&mut saved, &mut document, &types).outcome?;
    let (read, _) = read_in_shards(&storage, &header, &types)?;
    assert!(read.find(id).is_some(), "the object reads");
    assert!(shard_text(&storage, &header, 2)?.contains("# a \u{1} note"));
    Ok(())
}

/// A shard file that holds comments alone, its last object removed, keeps them; none goes to
/// the file of the document, whatever the count of openings and saves.
#[test]
fn a_shard_of_comments_alone_keeps_them() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    let (mut document, mut state) = saved_in_shards(&storage, &header, &types)?;
    let head = bytes_at(&storage, &header)?;
    for shard in [0, 2] {
        put(&storage, &shard_path(&header, shard, 4)?, b"# a note\n")?;
    }
    for _ in 0..2 {
        reload((&mut document, &mut state), &storage, &types)?;
        save_a_change_in((&mut document, &mut state), 1, &storage, &types)?;
        let mut last = shard_text(&storage, &header, 1)?;
        last.push_str("# touched\n");
        put(&storage, &shard_path(&header, 1, 4)?, last.as_bytes())?;
        for shard in [0, 2] {
            assert_eq!(shard_text(&storage, &header, shard)?, "# a note\n");
        }
        assert_eq!(bytes_at(&storage, &header)?, head);
        let (read, report) = read_in_shards(&storage, &header, &types)?;
        assert_eq!(written(&read)?.matches("# a note").count(), 2);
        assert_eq!(
            report
                .remarks
                .of(t3dd_scene::format::codes::PARSE_FAILED)
                .count(),
            0
        );
    }
    Ok(())
}

/// An object a person wrote in the file of another shard, or in the one of the document, is on
/// the disk once after any save: in its own.
#[test]
fn an_object_written_in_another_file_is_never_lost() -> Outcome {
    let types = types()?;
    for (into, changed, indent) in [
        (Some(0), 0, ""),
        (Some(0), 3, ""),
        (None, 0, ""),
        // Not cut as a block, so that the header holds it.
        (None, 0, "  "),
    ] {
        let storage = MemoryStorage::new();
        let header = project_path("scenes/city.scene/scene.toml")?;
        let (mut document, mut state) = saved_in_shards(&storage, &header, &types)?;
        // The first object of the shard 2 cut from it, and pasted in the other file.
        let from = shard_text(&storage, &header, 2)?;
        let at = from.rfind("[[object]]").ok_or("an object")?;
        let moved = from.get(at..).ok_or("its text")?;
        let id = moved.lines().nth(1).ok_or("its identity")?;
        put(
            &storage,
            &shard_path(&header, 2, 4)?,
            from.get(..at).ok_or("the others")?.as_bytes(),
        )?;
        let path = match into {
            Some(shard) => shard_path(&header, shard, 4)?,
            None => header.clone(),
        };
        let mut text = String::from_utf8(bytes_at(&storage, &path)?)?;
        text.push('\n');
        text.push_str(indent);
        text.push_str(moved);
        put(&storage, &path, text.as_bytes())?;
        reload((&mut document, &mut state), &storage, &types)?;
        assert_eq!(document.slots().count(), 40);
        save_a_change_in((&mut document, &mut state), changed, &storage, &types)?;
        assert_eq!(
            shard_text(&storage, &header, 2)?.matches(id).count(),
            1,
            "in its own file"
        );
        let (read, _) = read_in_shards(&storage, &header, &types)?;
        assert_eq!(read.slots().count(), 40, "once on the disk");
    }
    Ok(())
}

/// The tables that end a shard file go to the file of the document at the next save, once.
#[test]
fn the_tables_that_end_a_shard_file_are_written_once() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    let (mut document, mut state) = saved_in_shards(&storage, &header, &types)?;
    let table = "[[merge_conflict]]\nkind = \"name\"\n";
    let text = format!("{}\n{table}", shard_text(&storage, &header, 1)?);
    put(&storage, &shard_path(&header, 1, 4)?, text.as_bytes())?;
    reload((&mut document, &mut state), &storage, &types)?;
    save_a_change_in((&mut document, &mut state), 0, &storage, &types)?;
    let (read, _) = read_in_shards(&storage, &header, &types)?;
    assert_eq!(written(&read)?.matches("merge_conflict").count(), 1);
    Ok(())
}

/// A kept block that leaves a text open ends the file a save writes: a text of several lines
/// written later, in an object that came after it, never closes it.
#[test]
fn a_block_that_leaves_a_text_open_ends_its_file() -> Outcome {
    let types = types()?;
    let broken = "[[object]]\nid = \"\"\"\nnever closed\n";
    let second = "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"";
    let text = crates(3).replacen(second, &format!("\n{broken}{second}"), 1);
    let mut document = open(&text, &types)?;
    assert_eq!(document.slots().count(), 3);
    let last = document.slots().last().ok_or("the last crate")?;
    let changed = Crate {
        label: "two\nlines".to_owned(),
        ..Crate::default()
    };
    document.set_component(last, &types, &changed, &mut Replaced::default())?;
    let first = written(&document)?;
    assert!(first.ends_with(&format!("\n{broken}")), "{first}");
    let again = open(&first, &types)?;
    assert_eq!(again.slots().count(), 3, "no object taken by the open text");
    assert_eq!(again.loose_blocks().count(), 1);
    assert_eq!(written(&again)?, first, "stable from then on");
    Ok(())
}

/// A save given up before its job ends, and its copy, whole or in part, comes back to drop off
/// the thread of the frame: the next save is taken.
#[test]
fn an_abandoned_save_gives_its_copy_back() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let path = project_path("scenes/crates.scene.toml")?;
    put(&storage, &path, crates(8).as_bytes())?;
    let (mut document, mut state) = opened(&storage, &path, &types)?;
    let settings = SceneSaveSettings::default();
    let options = followed_at("scenes/copy.scene.toml", 79)?;
    let SaveBegin::Begun(mut run) = begin_save(&mut document, &mut state, options, &settings)?
    else {
        return Err("a save under another path is begun".into());
    };
    run.copy_at_node(&document, &types, NanoDuration(0))?;
    let released = run.abandon(&mut state, &mut document);
    assert!(!state.saves());
    std::thread::spawn(move || drop(released.into_document()))
        .join()
        .map_err(|_| "the drop of the copy")?;
    let options = followed_at("scenes/copy-2.scene.toml", 81)?;
    assert!(save_all(&mut document, &mut state, options, &storage, &types)?.is_some());
    Ok(())
}

/// The frees `work` makes on this thread: the allocations it made, less those it still holds.
fn frees_of(work: impl FnOnce()) -> Outcome<i64> {
    let counted = ::allocation_counter::measure(work);
    Ok(i64::try_from(counted.count_total)? - counted.count_current)
}

/// The end of a followed save frees nothing of the values the objects changed since the copy
/// replace in it: they leave with the `Released`, moved, not dropped. Each crate holds two
/// buffers (its label, its tags): dropped, 32 objects changed would free 64 of them; the frees
/// of the boundary stay those of the buffers that grow, fewer than the objects changed.
#[test]
fn a_followed_save_frees_no_value_of_the_objects_taken_again() -> Outcome {
    let types = types()?;
    let mut frees = Vec::new();
    for changes in [4_u64, 32] {
        let storage = MemoryStorage::new();
        let path = project_path("scenes/crates.scene.toml")?;
        put(&storage, &path, crates(64).as_bytes())?;
        let (mut document, mut state) = opened(&storage, &path, &types)?;
        let options = followed_at("scenes/copy.scene.toml", 83)?;
        let work = copied(&mut document, &mut state, options, &types)?.ok_or("the work")?;
        for rank in 1..=changes {
            let slot = document
                .find(StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, rank))
                .ok_or("a crate")?;
            document.set_name(slot, Some("renamed"))?;
        }
        let mut saved = run_work(work, &storage)?;
        let mut recorded = None;
        frees.push(frees_of(|| {
            recorded = Some(state.record(&mut saved, &mut document, &types));
        })?);
        let recorded = recorded.ok_or("recorded")?;
        recorded.outcome?;
        let released = recorded.released.ok_or("released")?;
        std::thread::spawn(move || drop(released))
            .join()
            .map_err(|_| "the drop of what the save released")?;
    }
    let (few, many) = (frees.first().copied(), frees.last().copied());
    assert!(
        many.zip(few).is_some_and(|(many, few)| many - few < 28),
        "{frees:?}"
    );
    assert!(many.is_some_and(|many| many < 32), "{frees:?}");
    Ok(())
}

/// The arena of the blocks kept as their file had them, built again at the end of a save once
/// most migrated objects are touched, leaves with the `Released`: the bytes freed at the
/// boundary are the same for 16 migrated objects and for 256.
#[test]
fn a_save_frees_no_arena_of_the_blocks_as_read_at_the_boundary() -> Outcome {
    let types = types()?;
    let migrations = crate_migrations()?;
    let mut freed = Vec::new();
    for count in [16_u64, 256] {
        let mut text = String::from(
            "format = \"t3dd.scene.v1\"\nid = \"0aa0aa0aa0aa0aa0-0000000000000003\"\n",
        );
        for rank in 1..=count {
            let _ = write!(
                text,
                "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-{rank:016x}\"\n\
                 \n# the old crate {rank}\n[object.\"test.crate@1\"]\nlabel = \"c{rank}\"\n\
                 weight = {rank}.5 # in kilograms\ntags = []\ncount = {rank}\n"
            );
        }
        let storage = MemoryStorage::new();
        let path = project_path("scenes/old.scene.toml")?;
        put(&storage, &path, text.as_bytes())?;
        let (mut document, _) = open_document(&text, &types, &migrations)?;
        let mut state = SavedState::opened(
            FileStamp {
                path: path.clone(),
                hash: ContentHash::of(text.as_bytes()),
            },
            document.revision(),
        );
        document.advance_revision();
        for rank in 1..=count {
            let slot = document
                .find(StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, rank))
                .ok_or("a crate")?;
            document.set_name(slot, Some("touched"))?;
        }
        let mut saved = save_all(
            &mut document,
            &mut state,
            SaveOptions::default(),
            &storage,
            &types,
        )?
        .ok_or("a save")?;
        let mut recorded = None;
        let counted = ::allocation_counter::measure(|| {
            recorded = Some(state.record(&mut saved, &mut document, &types));
        });
        freed.push(i64::try_from(counted.bytes_total)? - counted.bytes_current);
        let recorded = recorded.ok_or("recorded")?;
        recorded.outcome?;
        let released = recorded.released.ok_or("the old arena released")?;
        std::thread::spawn(move || drop(released))
            .join()
            .map_err(|_| "the drop of the old arena")?;
    }
    assert_eq!(freed.first(), freed.last(), "{freed:?}");
    Ok(())
}

/// What a person, an editor or a text merge made of the text of a shard file.
type LeftInShard = (&'static str, fn(&str) -> String, &'static [&'static str]);

/// The text of every file of the document of the 4 shards beside `header`.
fn every_text(storage: &MemoryStorage, header: &StoragePath) -> Outcome<String> {
    let mut all = String::from_utf8(bytes_at(storage, header)?)?;
    for shard in 0..4 {
        all.push_str(&shard_text(storage, header, shard)?);
    }
    Ok(all)
}

/// Whatever a shard file holds: the save of another shard leaves it as it is, its own saves keep
/// every object and every text once, in it, and a file read then written gives the same bytes.
#[test]
fn whatever_a_shard_file_holds_is_on_the_disk_once() -> Outcome {
    let cases: [LeftInShard; 15] = [
        (
            "a text never closed first",
            |t| format!("x = '''MARK\n{t}"),
            &["MARK"],
        ),
        (
            "the other delimiter",
            |t| format!("x = \"\"\"MARK\n{t}"),
            &["MARK"],
        ),
        ("the line ends of Windows", |t| t.replace('\n', "\r\n"), &[]),
        (
            "a mark of the order of bytes, then a comment",
            |t| format!("\u{feff}# MARK\r\n{}", t.trim_start().replace('\n', "\r\n")),
            &["# MARK"],
        ),
        (
            "blanks in the line of the object",
            |t| t.replacen("[[object]]", "[[ object ]]", 1),
            &[],
        ),
        (
            "its name quoted",
            |t| t.replacen("[[object]]", "[[\"object\"]]", 1),
            &[],
        ),
        (
            "every object indented",
            |t| t.replace("[[object]]", "  [[object]]"),
            &[],
        ),
        (
            "a line, then a comment",
            |t| format!("MARK = 1\n# NOTE\n\n{}", t.trim_start()),
            &["MARK = 1", "# NOTE"],
        ),
        (
            "a table first",
            |t| format!("[settings.a]\nMARK = 1\n{t}"),
            &["MARK = 1"],
        ),
        (
            "two broken blocks first",
            |t| format!("[[object]]\nid = = MARK\n\n[[object]]\nid = = NOTE\n{t}"),
            &["MARK", "NOTE"],
        ),
        (
            "a text never closed, a broken block, a last comment",
            |t| format!("{t}\n[[object]]\nid = '''MARK\n\n[[object]]\nid = = NOTE\n\n# LAST\n"),
            &["MARK", "NOTE", "# LAST"],
        ),
        (
            "a comment alone, its line not ended",
            |_| "# MARK".to_owned(),
            &["# MARK"],
        ),
        (
            "a comment, then a text never closed, no object",
            |_| "# NOTE\nx = '''MARK\n".to_owned(),
            &["# NOTE", "MARK"],
        ),
        ("blank lines alone", |_| "\n \n".to_owned(), &[]),
        (
            "a mark of the order of bytes alone",
            |_| "\u{feff}".to_owned(),
            &[],
        ),
    ];
    let types = types()?;
    for (what, change, marks) in cases {
        let storage = MemoryStorage::new();
        let header = project_path("scenes/city.scene/scene.toml")?;
        let (mut document, mut state) = saved_in_shards(&storage, &header, &types)?;
        let head = bytes_at(&storage, &header)?;
        let path = shard_path(&header, 1, 4)?;
        let whole = shard_text(&storage, &header, 1)?;
        let text = change(&whole);
        put(&storage, &path, text.as_bytes())?;
        reload((&mut document, &mut state), &storage, &types)?;
        let emptied = !text.contains("id = \"");
        let gone = if emptied {
            whole.matches("[[object]]").count()
        } else {
            0
        };
        assert_eq!(
            document.slots().count(),
            40 - gone,
            "{what}: every object read"
        );
        save_a_change_in((&mut document, &mut state), 2, &storage, &types)?;
        assert_eq!(
            bytes_at(&storage, &path)?,
            text.as_bytes(),
            "{what}: not its save"
        );
        if emptied {
            // An object of its own, so that the shard is written.
            let id = (0..)
                .map(|rank| StableId::from_parts(7, rank))
                .find(|&id| shard_of(id, 4) == 1)
                .ok_or("an identity of the shard")?;
            document.advance_revision();
            let parents: Vec<_> = document.slots().collect();
            assert!(parents.into_iter().any(|parent| {
                document
                    .insert_object(id, Some(parent), None, Some("Added"), "a0")
                    .is_ok()
            }));
        }
        for turn in 0..2 {
            save_a_change_in((&mut document, &mut state), 1, &storage, &types)?;
            let all = every_text(&storage, &header)?;
            for mark in marks {
                assert_eq!(all.matches(mark).count(), 1, "{what}, save {turn}: {mark}");
            }
            assert_eq!(
                bytes_at(&storage, &header)?,
                head,
                "{what}: the header as it was"
            );
            let (mut read, _) = read_in_shards(&storage, &header, &types)?;
            assert_eq!(read.slots().count(), document.slots().count(), "{what}");
            // Read, then written whole elsewhere: the same bytes.
            let copy = project_path("scenes/copy.scene/scene.toml")?;
            let mut fresh = SavedState::never_saved(Some(copy.clone()));
            read.advance_revision();
            save_all(
                &mut read,
                &mut fresh,
                SaveOptions::default(),
                &storage,
                &types,
            )?
            .ok_or("a save of the copy")?;
            assert_eq!(
                shard_text(&storage, &copy, 1)?,
                shard_text(&storage, &header, 1)?,
                "{what}, save {turn}: stable"
            );
            // Another tool touches a file, so that the document is read again.
            let far = format!("{}# touched\n", shard_text(&storage, &header, 3)?);
            put(&storage, &shard_path(&header, 3, 4)?, far.as_bytes())?;
            reload((&mut document, &mut state), &storage, &types)?;
        }
    }
    Ok(())
}

/// What the file of a document in shards holds after its header is on the disk once after any
/// save, and the document saved is then the one its files say: a return to them changes nothing.
#[test]
fn what_the_header_of_a_document_in_shards_holds_is_saved_once() -> Outcome {
    let object = "[[object]]\nid = \"1f2c4a1b7e3d5f60-00000000000000ff\"\n";
    let broken = "[[object]]\nid = = MARK\n";
    let open = "[[object]]\nid = '''MARK\n";
    let held = "00000000000000ff";
    let types = types()?;
    for (added, marks) in [
        (broken.to_owned(), &["MARK"][..]),
        (open.to_owned(), &["MARK"]),
        ("# NOTE\n".to_owned(), &["# NOTE"]),
        (format!("{object}\n{broken}"), &[held, "MARK"]),
        (format!("{object}\n{open}"), &[held, "MARK"]),
        (format!("{object}\n# NOTE\n"), &[held, "# NOTE"]),
    ] {
        for first in 0..4 {
            let storage = MemoryStorage::new();
            let header = project_path("scenes/city.scene/scene.toml")?;
            let (mut document, mut state) = saved_in_shards(&storage, &header, &types)?;
            let text = format!(
                "{}\n{added}",
                String::from_utf8(bytes_at(&storage, &header)?)?
            );
            put(&storage, &header, text.as_bytes())?;
            reload((&mut document, &mut state), &storage, &types)?;
            for changed in [first, (first + 1) % 4] {
                save_a_change_in((&mut document, &mut state), changed, &storage, &types)?;
                let all = every_text(&storage, &header)?;
                for mark in marks {
                    assert_eq!(all.matches(mark).count(), 1, "{added}: {mark}");
                }
                let (read, _) = read_in_shards(&storage, &header, &types)?;
                assert_eq!(read.slots().count(), document.slots().count(), "{added}");
                let mut diff = t3dd_scene::document::RevertDiff::default();
                document.revert_diff(&read, &mut diff)?;
                assert!(!diff.head() && !diff.loose(), "{added}: as its files say");
            }
        }
    }
    Ok(())
}

/// A block kept after an object gone stays in its shard file, once, when another object takes
/// the identity of the one gone: it never goes to the file of the document.
#[test]
fn a_block_whose_object_is_gone_stays_in_its_shard() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    let (mut document, mut state) = saved_in_shards(&storage, &header, &types)?;
    let head = bytes_at(&storage, &header)?;
    let of_shard = |shard, session| {
        (0..)
            .map(|rank| StableId::from_parts(session, rank))
            .find(|&id| shard_of(id, 4) == shard)
            .ok_or("an identity of the shard")
    };
    let (gone, twin) = (of_shard(1, 7)?, of_shard(2, 8)?);
    let object = |id: StableId| format!("\n[[object]]\nid = \"{id}\"\n");
    for (shard, added) in [
        (1, format!("{}\n[[object]]\nid = = MARK\n", object(gone))),
        (2, format!("{0}{0}", object(twin))),
    ] {
        let text = format!("{}{added}", shard_text(&storage, &header, shard)?);
        put(&storage, &shard_path(&header, shard, 4)?, text.as_bytes())?;
    }
    reload((&mut document, &mut state), &storage, &types)?;
    document.advance_revision();
    let slot = document.find(gone).ok_or("the object")?;
    document.remove_subtree(slot, &types, &mut Removed::default())?;
    document.reidentify_occurrence(twin, 2, gone)?;
    for changed in [1, 0] {
        save_a_change_in((&mut document, &mut state), changed, &storage, &types)?;
        assert_eq!(
            shard_text(&storage, &header, 1)?
                .matches("= = MARK")
                .count(),
            1
        );
        assert_eq!(bytes_at(&storage, &header)?, head, "the header as it was");
    }
    Ok(())
}

/// Whether a return of `document` to `file` would change what lies outside any object, or the
/// header; it changes no object.
fn outside_differs(document: &Document, file: &Document) -> Outcome<bool> {
    let mut diff = t3dd_scene::document::RevertDiff::default();
    document.revert_diff(file, &mut diff)?;
    assert!(
        diff.going().is_empty() && diff.changed().is_empty(),
        "{diff:?}"
    );
    Ok(diff.head() || diff.loose())
}

/// Several blocks kept in one shard file, whose objects changed place since — moved in the
/// order, removed, or of a new identity, so of another shard —: once saved, the document is the
/// one its files say. A block changed on the disk is still said.
#[test]
fn blocks_whose_objects_changed_place_are_said_as_their_files_hold_them() -> Outcome {
    let types = types()?;
    for change in ["order", "removed", "identities", "open text"] {
        let storage = MemoryStorage::new();
        let header = project_path("scenes/city.scene/scene.toml")?;
        let (mut document, mut state) = saved_in_shards(&storage, &header, &types)?;
        // A block after each of the two roots of the shard, then a comment that ends it.
        let of_shard: Vec<StableId> = (0..)
            .map(|rank| StableId::from_parts(7, rank))
            .filter(|&id| shard_of(id, 4) == 1)
            .take(2)
            .collect();
        let mut text = shard_text(&storage, &header, 1)?;
        for (rank, id) in of_shard.iter().enumerate() {
            let broken = if change == "open text" && rank == 0 {
                "'''MARK"
            } else {
                "= MARK"
            };
            text.push_str(&format!(
                "\n[[object]]\nid = \"{id}\"\norder = \"z{}\"\n\n[[object]]\nid = {broken}{rank}\n",
                rank + 1
            ));
        }
        // An object after them, so that the comment ends the file.
        let last = (9..)
            .map(|rank| StableId::from_parts(8, rank))
            .find(|&id| shard_of(id, 4) == 1)
            .ok_or("an identity of the shard")?;
        text.push_str(&format!(
            "\n[[object]]\nid = \"{last}\"\norder = \"z9\"\n\n# the end\n"
        ));
        put(&storage, &shard_path(&header, 1, 4)?, text.as_bytes())?;
        reload((&mut document, &mut state), &storage, &types)?;
        assert_eq!(document.loose_blocks().count(), 2);
        document.advance_revision();
        let first = document.find(of_shard[0]).ok_or("the first")?;
        match change {
            "order" => {
                let second = document.find(of_shard[1]);
                document.move_object(first, None, second, "z5")?;
            }
            "removed" => {
                document.remove_subtree(first, &types, &mut Removed::default())?;
            }
            "identities" => {
                let mut ids = IdSource::new(SessionSeed(91), 1)?;
                let mut pairs = Vec::new();
                document.fresh_identities(&mut ids, &mut pairs);
                document.reidentify(
                    &pairs,
                    None,
                    &mut KeysReplaced::default(),
                    &mut t3dd_scene::document::HeadReplaced::default(),
                )?;
            }
            _ => {}
        }
        save_a_change_in((&mut document, &mut state), 1, &storage, &types)?;
        let (file, _) = read_in_shards(&storage, &header, &types)?;
        assert!(
            !outside_differs(&document, &file)?,
            "{change}: as its files say"
        );
        for (from, to) in [("MARK0", "MARK7"), ("# the end", "# an end")] {
            let saved = shard_text(&storage, &header, 1)?;
            let edited = saved.replace(from, to);
            assert_ne!(saved, edited);
            put(&storage, &shard_path(&header, 1, 4)?, edited.as_bytes())?;
            let (file, _) = read_in_shards(&storage, &header, &types)?;
            assert!(
                outside_differs(&document, &file)?,
                "{change}: {from} changed"
            );
            put(&storage, &shard_path(&header, 1, 4)?, saved.as_bytes())?;
        }
        // The two blocks exchanged in the file: said.
        let saved = shard_text(&storage, &header, 1)?;
        let edited = saved
            .replace("MARK0", "MARKx")
            .replace("MARK1", "MARK0")
            .replace("MARKx", "MARK1");
        put(&storage, &shard_path(&header, 1, 4)?, edited.as_bytes())?;
        let (file, _) = read_in_shards(&storage, &header, &types)?;
        assert!(outside_differs(&document, &file)?, "{change}: exchanged");
    }
    Ok(())
}

/// The comment that ends a file after its last block stays the last, whatever object comes
/// between the two; one right under the block is the block's.
#[test]
fn the_comment_that_ends_a_file_is_not_its_last_block_s() -> Outcome {
    let types = types()?;
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\norder = \"b\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\norder = \"c\"\n\n[[object]]\nid = = MARK\n# its own\n\n# the end\n# of the file\n";
    let mut document = open(text, &types)?;
    assert_eq!(written(&document)?, text, "as it was");
    let first = document.find(StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 1));
    document.move_object(first.ok_or("the object")?, None, None, "a")?;
    let saved = written(&document)?;
    assert!(saved.ends_with("\n\n# the end\n# of the file\n"), "{saved}");
    Ok(())
}

/// The same in one file.
#[test]
fn blocks_of_one_file_whose_objects_changed_place_are_said_as_the_file_holds_them() -> Outcome {
    let types = types()?;
    let object = |rank: u32| {
        format!(
            "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000000{rank}\"\norder = \"z{rank}\"\n\n[[object]]\nid = = MARK{rank}\n"
        )
    };
    let text = format!(
        "format = \"t3dd.scene.v1\"\n{}{}{}",
        object(1),
        object(2),
        object(3)
    );
    let id = |rank| StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, rank);
    for change in ["order", "removed", "all removed", "open text"] {
        let text = if change == "open text" {
            format!(
                "{}\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000004\"\norder = \"z4\"\n\n# the end\n",
                text.replace("= MARK1", "'''MARK1")
            )
        } else {
            text.clone()
        };
        let mut document = open(&text, &types)?;
        assert_eq!(document.loose_blocks().count(), 3);
        let first = document.find(id(1)).ok_or("the first")?;
        if change == "order" {
            let after = document.find(id(2));
            document.move_object(first, None, after, "z25")?;
        } else {
            document.remove_subtree(first, &types, &mut Removed::default())?;
        }
        if change == "all removed" {
            for rank in [2, 3] {
                let slot = document.find(id(rank)).ok_or("the object")?;
                document.remove_subtree(slot, &types, &mut Removed::default())?;
            }
        }
        let saved = written(&document)?;
        assert!(
            !outside_differs(&document, &open(&saved, &types)?)?,
            "{change}"
        );
        let edited = open(&saved.replace("MARK1", "MARK7"), &types)?;
        assert!(
            outside_differs(&document, &edited)?,
            "{change}: a block changed"
        );
    }
    Ok(())
}

/// How many tables of conflicts `document` holds.
fn conflicts(document: &Document) -> Outcome<usize> {
    let mut tree = SourceTree::new();
    DocumentWriter::new().write_tree(document, &mut tree)?;
    // The blocks whose object is gone are written there too, before them.
    let tables = tree.trailer_tables().iter();
    Ok(tables
        .filter(|table| tree.name(table) == "merge_conflict")
        .count())
}

/// The tables that end a file are read after a block that cannot be, in a file that already holds
/// them so; the comment right under the block stays its own, the one above the table is the
/// table's.
#[test]
fn the_tables_that_end_a_file_are_read_after_an_unreadable_block() -> Outcome {
    let types = types()?;
    let head =
        "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n";
    let tables = "\n# settle it\n[[merge_conflict]]\nkind = \"name\"\n\n[[merge_conflict]]\nkind = \"key\"\n\n# the end\n";
    for broken in [
        "id = = MARK",
        "id = \"nope\"",
        "id = = MARK\n# its own",
        "label = '''\n[[merge_conflict]]\n'''\nid = = MARK",
        "[[merge_conflict]]\nkind = = MARK",
    ] {
        let text = format!("{head}\n[[object]]\n{broken}\n{tables}");
        let document = open(&text, &types)?;
        assert_eq!(conflicts(&document)?, 2, "{broken}");
        let kept = format!("[[object]]\n{broken}");
        let blocks: Vec<&str> = document.loose_blocks().map(|(_, text)| text).collect();
        assert_eq!(blocks, [kept.as_str()]);
        assert_eq!(written(&document)?, text, "as it was");
    }
    Ok(())
}

/// The comment right under a block that cannot be read stays its own when an object comes after
/// it, and the file that holds neither change is written as it was.
#[test]
fn the_comment_under_an_unreadable_block_stays_with_it() -> Outcome {
    let types = types()?;
    let id = |rank| StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, rank);
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\norder = \"a\"\n\n[[object]]\nid = = MARK\n# its own\n";
    let mut document = open(text, &types)?;
    assert_eq!(written(&document)?, text, "as it was");
    let first = document.find(id(1));
    let added = document.insert_object(id(2), None, first, None, "b")?;
    let saved = written(&document)?;
    let mut again = open(&saved, &types)?;
    assert!(!outside_differs(&document, &again)?, "{saved}");
    assert_eq!(written(&again)?, saved);
    document.remove_subtree(added, &types, &mut Removed::default())?;
    assert_eq!(written(&document)?, text);
    let added = again.find(id(2)).ok_or("the object added")?;
    again.remove_subtree(added, &types, &mut Removed::default())?;
    assert_eq!(
        written(&again)?,
        text,
        "the comment did not go with the object"
    );
    // Right above an object, with no blank line, it is the object's.
    let above = saved.replace("# its own\n\n", "# its own\n");
    let mut document = open(&above, &types)?;
    let added = document.find(id(2)).ok_or("the object")?;
    document.remove_subtree(added, &types, &mut Removed::default())?;
    assert!(!written(&document)?.contains("# its own"));
    Ok(())
}

/// A table of the header written after an object is said and kept, never lost.
#[test]
fn a_table_of_the_header_after_an_object_is_kept() -> Outcome {
    let types = types()?;
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n\n# late\n[settings.values]\n\"frame.sim.rate_hz\" = 60\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\n\n[[variant]]\nname = \"ruined\"\n\n# the end\n";
    let (document, report) = open_document(text, &types, &MigrationRegistry::new())?;
    assert_eq!(report.kept, 2);
    let lines: Vec<u32> = report
        .remarks
        .list()
        .iter()
        .map(|remark| remark.spot.line)
        .collect();
    assert_eq!(lines, [7, 13]);
    let saved = written(&document)?;
    for held in [
        "# late\n[settings.values]\n\"frame.sim.rate_hz\" = 60\n",
        "[[variant]]\nname = \"ruined\"\n",
    ] {
        assert_eq!(saved.matches(held).count(), 1, "{saved}");
    }
    assert!(saved.ends_with("\n\n# the end\n"), "{saved}");
    let again = open(&saved, &types)?;
    assert!(!outside_differs(&document, &again)?);
    assert_eq!(written(&again)?, saved);
    Ok(())
}

/// What a made scene holds: each text it writes bears a mark of its own.
#[derive(Default)]
struct MadeFile {
    text: String,
    /// The marks, and the object whose removal takes each with it.
    marks: Vec<(String, Option<StableId>)>,
    conflicts: usize,
    /// The marks of the comments that go to what comes next.
    waiting: Vec<String>,
    /// What opens each text of several lines left open.
    open: Vec<&'static str>,
    /// The marks of the comments at the end of a list: to the object, or to what comes next.
    inner: Vec<(String, Option<StableId>)>,
    /// Whether an object, readable or not, ended the header.
    opened: bool,
}

impl MadeFile {
    /// Whether this is a header that holds a conflict already: a table of the header after it
    /// refuses the file.
    fn header_is_over(&self) -> bool {
        self.text.starts_with("format") && !self.opened && self.conflicts > 0
    }

    fn mark(&mut self, count: &mut u32) -> String {
        *count += 1;
        format!("MARK{count}.")
    }

    /// What comes next takes the comments above it.
    fn settle(&mut self, object: Option<StableId>) {
        for mark in self.waiting.drain(..) {
            self.marks.push((mark, object));
        }
    }

    /// The line that opens an object, sometimes as only a person writes it.
    fn object_line(&mut self, draws: &mut Draws) -> &'static str {
        self.opened = true;
        let by_hand = [
            "[[ object ]]",
            "  [[object]]",
            "[[\"object\"]]",
            "\t[[ 'object' ]]",
            "[[\"obj\\u0065ct\"]]",
        ];
        by_hand.get(draws.below(16)).unwrap_or(&"[[object]]")
    }

    /// The text of a list of several lines: lists in it, one that looks like the line of an
    /// object, and a comment at its end, of `object` or of what follows.
    fn list(&mut self, object: Option<StableId>, draws: &mut Draws, count: &mut u32) -> String {
        let mark = self.mark(count);
        let nested = [
            "",
            "[[\"object\"]]\n",
            "[['object']], # it\n[[\"object\"]]\n\n",
        ];
        let nested = nested[draws.below(3)];
        let list = if draws.below(2) == 0 {
            format!("[\n{nested}# {mark}\n]")
        } else {
            format!("[[1],\n  # {mark}\n  {nested}]")
        };
        self.inner.push((mark, object));
        list
    }

    /// Adds up to three things after what is there, drawn.
    fn gap(&mut self, draws: &mut Draws, count: &mut u32) {
        for _ in 0..draws.below(4) {
            let mark = self.mark(count);
            let drawn = draws.below(9);
            let delimiter = ["'''", "\"\"\""][draws.below(2)];
            let broken = match drawn {
                0 | 1 => Some(format!("id = = {mark}")),
                3 if !self.open.contains(&delimiter) => {
                    self.open.push(delimiter);
                    Some(format!("id = {delimiter}{mark}"))
                }
                _ => None,
            };
            let line = match (&broken, drawn) {
                (Some(_), _) | (None, 2) => self.object_line(draws),
                _ => "",
            };
            if let Some(broken) = broken.or((drawn == 2).then(|| format!("id = \"nope {mark}\""))) {
                self.settle(None);
                self.text.push_str(&format!("\n{line}\n{broken}\n"));
                self.marks.push((mark, None));
                if draws.below(2) == 0 {
                    let own = self.mark(count);
                    self.text.push_str(&format!("# {own}\n"));
                    self.marks.push((own, None));
                }
            } else if drawn == 4 {
                self.settle(None);
                self.text
                    .push_str(&format!("\n[[merge_conflict]]\nkind = \"{mark}\"\n"));
                self.marks.push((mark, None));
                self.conflicts += 1;
            } else if drawn == 5 && !self.header_is_over() {
                // A table of the header, at its place or after an object.
                self.settle(None);
                let list = self.list(None, draws, count);
                self.text.push_str(&format!(
                    "\n[settings.s{count}]\nnote = \"{mark}\"\ndeep = {list}\n"
                ));
                self.marks.push((mark, None));
            } else {
                self.text.push_str(&format!("\n# {mark}\n"));
                self.waiting.push(mark);
            }
        }
    }

    /// Adds the object `id`, sometimes with a component and with a block of a module absent.
    fn object(
        &mut self,
        (id, parent, order): (StableId, Option<StableId>, usize),
        draws: &mut Draws,
        count: &mut u32,
    ) {
        self.settle(Some(id));
        let line = self.object_line(draws);
        let parent = parent.map_or_else(String::new, |id| format!("parent = \"{id}\"\n"));
        self.text.push_str(&format!(
            "\n{line}\nid = \"{id}\"\n{parent}order = \"k{order}\"\n"
        ));
        if draws.below(4) == 0 {
            let list = self.list(Some(id), draws, count);
            self.text.push_str(&format!("deep = {list}\n"));
        }
        for (block, key) in [("far.module@1", "kept"), ("test.crate@2", "label")] {
            if draws.below(4) == 0 {
                let (note, value) = (self.mark(count), self.mark(count));
                self.text.push_str(&format!(
                    "\n# {note}\n[object.\"{block}\"]\n{key} = \"{value}\"\n"
                ));
                self.marks.extend([(note, Some(id)), (value, Some(id))]);
                if draws.below(2) == 0 {
                    let mark = self.mark(count);
                    self.text
                        .push_str(&format!("tags = [\"a\",\n  # {mark}\n]\n"));
                    self.inner.push((mark, Some(id)));
                }
            }
        }
    }
}

/// A change of one object, as an undo holds it.
enum Change {
    /// Removed, when it is not `made`; added, when it is.
    Presence {
        removed: Box<Removed>,
        made: Option<StableId>,
    },
    /// Moved: where it was, then where it went.
    Place {
        id: StableId,
        places: [(Option<StableId>, Option<StableId>, String); 2],
    },
}

impl Change {
    /// Makes a change of one object of `document`, drawn: the `rank`-th one; with the objects it
    /// changes.
    fn make(
        (document, rank): (&mut Document, usize),
        draws: &mut Draws,
        types: &FrozenTypes,
    ) -> Outcome<(Self, Vec<StableId>)> {
        let slots: Vec<_> = document.slots().collect();
        document.advance_revision();
        let drawn = draws.below(5);
        // Before, or after, every key of the changes made before.
        let (first, end) = (format!("a{}", 99 - rank), format!("z{}", 10 + rank));
        let Some(&slot) = slots.get(draws.below(slots.len())).filter(|_| drawn < 4) else {
            let after = document.children(None).last();
            let id = StableId::from_parts(77, draws.number());
            document.insert_object(id, None, after, None, &end)?;
            let change = Self::Presence {
                removed: Box::default(),
                made: Some(id),
            };
            return Ok((change, vec![id]));
        };
        let id = document.id(slot).ok_or("its identity")?;
        if drawn < 2 {
            let mut removed = Removed::default();
            document.remove_subtree(slot, types, &mut removed)?;
            let gone = removed.ids().collect();
            let change = Self::Presence {
                removed: Box::new(removed),
                made: None,
            };
            return Ok((change, gone));
        }
        let parent = document.parent(slot);
        let before = document.children(parent).take_while(|&other| other != slot);
        let before = before.last().and_then(|other| document.id(other));
        let was = (
            parent.and_then(|parent| document.id(parent)),
            before,
            document.order(slot).unwrap_or_default().to_owned(),
        );
        let last = document.children(None).filter(|&root| root != slot).last();
        let goes = if drawn == 2 {
            (None, None, first)
        } else {
            (None, last.and_then(|last| document.id(last)), end)
        };
        let change = Self::Place {
            id,
            places: [was, goes],
        };
        change.move_to(document, 1)?;
        Ok((change, vec![id]))
    }

    fn move_to(&self, document: &mut Document, which: usize) -> Outcome {
        if let Self::Place { id, places } = self {
            let (parent, after, order) = &places[which];
            let of = |id: &Option<StableId>| id.and_then(|id| document.find(id));
            let (slot, parent, after) = (of(&Some(*id)), of(parent), of(after));
            document.move_object(slot.ok_or("the object")?, parent, after, order)?;
        }
        Ok(())
    }

    /// Takes the change back (`back`), or makes it again.
    fn turn(&mut self, document: &mut Document, back: bool, types: &FrozenTypes) -> Outcome {
        document.advance_revision();
        let Self::Presence { removed, made } = self else {
            return self.move_to(document, usize::from(!back));
        };
        if made.is_some() == back {
            let top = made.or_else(|| removed.ids().next()).ok_or("the object")?;
            let slot = document.find(top).ok_or("the object")?;
            document.remove_subtree(slot, types, removed)?;
        } else {
            let after = removed.after().and_then(|after| document.find(after));
            document.restore_subtree(removed, after, types)?;
        }
        Ok(())
    }
}

/// The files of the document at `header`: its own, then each of its shards.
fn files_of(storage: &MemoryStorage, header: &StoragePath) -> Outcome<Vec<String>> {
    let bytes = bytes_at(storage, header)?;
    let shards = shard_count_in(&bytes);
    let mut files = vec![String::from_utf8(bytes)?];
    for shard in 0..shards.unwrap_or(0) {
        let path = shard_path(header, shard, shards.unwrap_or(0))?;
        files.push(String::from_utf8(
            bytes_at(storage, &path).unwrap_or_default(),
        )?);
    }
    Ok(files)
}

/// The document at `header`, read anew, in one file or in shards.
fn read_anew(
    storage: &MemoryStorage,
    header: &StoragePath,
    types: &FrozenTypes,
) -> Outcome<Document> {
    let bytes = bytes_at(storage, header)?;
    match shard_count_in(&bytes) {
        Some(count) => Ok(read_in_shards_of(count, storage, header, types)?.0),
        None => open(core::str::from_utf8(&bytes)?, types),
    }
}

/// The text of `document`: in one file or, when only its shards can hold the texts it leaves
/// open, that of its files.
fn text_of(document: &mut Document, header: &StoragePath, types: &FrozenTypes) -> Outcome<String> {
    match written(document) {
        Ok(text) => Ok(text),
        Err(_) => Ok(saved_anew(document, header, types)?.concat()),
    }
}

/// Writes `document` in `storage`, empty, whole.
fn saved_anew(
    document: &mut Document,
    header: &StoragePath,
    types: &FrozenTypes,
) -> Outcome<Vec<String>> {
    let storage = MemoryStorage::new();
    let mut state = SavedState::never_saved(Some(header.clone()));
    document.advance_revision();
    save_all(
        document,
        &mut state,
        SaveOptions::default(),
        &storage,
        types,
    )?
    .ok_or("a save")?;
    files_of(&storage, header)
}

/// A scene being worked on: its document, what the module keeps of its files, and its files.
struct Worked<'t> {
    document: Document,
    state: SavedState,
    storage: MemoryStorage,
    header: StoragePath,
    types: &'t FrozenTypes,
    made: Vec<MadeFile>,
    /// How many changes were made.
    changes: usize,
    /// Whether what ends the file of the document is held by its header, as a reading in shards
    /// leaves it: the header can then change alone.
    read_in_shards: bool,
    /// The files a save wrote, by their rank.
    written: std::collections::BTreeSet<usize>,
}

impl<'t> Worked<'t> {
    /// Puts `made` on the disk and opens it.
    fn open(made: Vec<MadeFile>, types: &'t FrozenTypes) -> Outcome<Self> {
        let storage = MemoryStorage::new();
        let header = project_path("scenes/city.scene/scene.toml")?;
        let (document, state) = if made.len() == 1 {
            put(&storage, &header, made[0].text.as_bytes())?;
            opened(&storage, &header, types)?
        } else {
            let text = format!("{HEADER}shards = 4\n");
            put(&storage, &header, text.as_bytes())?;
            let (mut document, mut state) = opened(&storage, &header, types)?;
            put(&storage, &header, made[0].text.as_bytes())?;
            for (shard, file) in made[1..].iter().enumerate() {
                let path = shard_path(&header, u32::try_from(shard)?, 4)?;
                put(&storage, &path, file.text.as_bytes())?;
            }
            reload_all(
                &mut document,
                &mut state,
                ReloadOptions::default(),
                &storage,
                types,
            )
            .map_err(|code| format!("{code:?}"))?;
            (document, state)
        };
        Ok(Self {
            // A text left open takes the comments above it, which a header alone then lacks.
            read_in_shards: made.len() > 1 && made[0].open.is_empty(),
            written: std::collections::BTreeSet::new(),
            document,
            state,
            storage,
            header,
            types,
            made,
            changes: 0,
        })
    }

    /// Saves, then checks that the files give the same document, with every text once, and that
    /// the files read then saved whole are the same, byte for byte.
    fn save(&mut self) -> Outcome {
        let mut saved = save_all(
            &mut self.document,
            &mut self.state,
            SaveOptions::default(),
            &self.storage,
            self.types,
        )?
        .ok_or("a save")?;
        let recorded = self
            .state
            .record(&mut saved, &mut self.document, self.types);
        recorded.outcome?;
        let files = files_of(&self.storage, &self.header)?;
        let mut again = read_anew(&self.storage, &self.header, self.types)?;
        let gone: Vec<StableId> = self
            .made
            .iter()
            .flat_map(|file| file.marks.iter().chain(&file.inner))
            .filter_map(|&(_, object)| object)
            .filter(|&id| self.document.find(id).is_none())
            .collect();
        same_once_read_again((&self.document, &again), &files.concat(), &self.made, &gone)?;
        let whole = saved_anew(&mut again, &self.header, self.types)?;
        for (rank, (file, whole)) in files.iter().zip(&whole).enumerate() {
            let path = match rank.checked_sub(1) {
                Some(shard) => shard_path(
                    &self.header,
                    u32::try_from(shard)?,
                    u32::try_from(files.len() - 1)?,
                )?,
                None => self.header.clone(),
            };
            // A file this save left alone is as a person, or the saves before, left it.
            if saved.written.files.iter().all(|file| file.path != path) {
                continue;
            }
            self.written.insert(rank);
            assert!(
                file == whole,
                "file {rank} saved whole\n{file}\n---\n{whole}"
            );
        }
        Ok(())
    }

    /// Changes one object, takes the change back and makes it again, saved at each step or not;
    /// of the files a save wrote, only those of the object change.
    fn change(&mut self, draws: &mut Draws) -> Outcome {
        let settled = self.written.clone();
        let files = files_of(&self.storage, &self.header)?;
        let before = text_of(&mut self.document, &self.header, self.types)?;
        let (mut change, objects) =
            Change::make((&mut self.document, self.changes), draws, self.types)?;
        self.changes += 1;
        let after = text_of(&mut self.document, &self.header, self.types)?;
        if draws.below(2) == 0 {
            self.save()?;
        }
        change.turn(&mut self.document, true, self.types)?;
        assert_eq!(
            text_of(&mut self.document, &self.header, self.types)?,
            before,
            "taken back"
        );
        if draws.below(2) == 0 {
            self.save()?;
            // Objects under one of another file may lie in another order there: their file is not
            // written again when that one moves.
            let sorted = |text: &str| {
                let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
                lines.sort_unstable();
                lines
            };
            let now = files_of(&self.storage, &self.header)?;
            for &rank in &settled {
                assert_eq!(sorted(&now[rank]), sorted(&files[rank]), "taken back");
            }
        }
        change.turn(&mut self.document, false, self.types)?;
        assert_eq!(
            text_of(&mut self.document, &self.header, self.types)?,
            after,
            "made again"
        );
        self.save()?;
        let shards = shard_count_of(&self.document);
        let of_objects = |shard| {
            let mut objects = objects.iter();
            shards.is_none_or(|count| objects.any(|&id| shard_of(id, count) == shard))
        };
        let now = files_of(&self.storage, &self.header)?;
        for &rank in settled.iter().filter(|&&rank| rank > 0) {
            assert!(
                of_objects(u32::try_from(rank - 1)?) || files[rank] == now[rank],
                "the file {rank} changed"
            );
        }
        Ok(())
    }

    /// Puts the document in `shards` shards, or in one file: `whole`, as a reading of its text
    /// gives it; otherwise its header alone changes, as when another tool writes the key. When two
    /// blocks of a same file would then leave the same text open, the writing is refused, each
    /// named, and nothing is written.
    fn lay_out(&mut self, shards: Option<u32>, whole: bool) -> Outcome {
        let now = shard_count_of(&self.document);
        let key = |count: Option<u32>| {
            count.map_or_else(String::new, |count| format!("shards = {count}\n"))
        };
        let changed = |text: &str| {
            let (from, to) = (key(now), key(shards));
            text.replacen(&format!("{ID_LINE}{from}"), &format!("{ID_LINE}{to}"), 1)
        };
        let replaced = &mut t3dd_scene::document::HeadReplaced::default();
        let mut left_open: Vec<&str> = self
            .made
            .iter()
            .flat_map(|file| file.open.clone())
            .collect();
        left_open.sort_unstable();
        let apart = left_open.windows(2).all(|two| two[0] != two[1]);
        let in_one_text = written(&self.document);
        assert_eq!(in_one_text.is_ok(), apart, "in one text");
        if !apart && (whole || shards.is_none() || !self.read_in_shards) {
            return Ok(());
        }
        self.document.advance_revision();
        let was_written = core::mem::take(&mut self.written);
        let files = files_of(&self.storage, &self.header)?;
        let read_in_shards = core::mem::take(&mut self.read_in_shards);
        if let (false, true, Some(count)) = (whole, read_in_shards, shards) {
            let alone = MemoryStorage::new();
            let text = changed(&files[0]);
            put(&alone, &self.header, text.as_bytes())?;
            let (file, _) = read_in_shards_of(count, &alone, &self.header, self.types)?;
            self.document.take_head_of(&file, replaced);
        } else {
            let file = open(&changed(&in_one_text?), self.types)?;
            self.document.take_head_of(&file, replaced);
            self.document
                .take_loose_of(&file, &mut t3dd_scene::document::LooseReplaced::default())?;
        }
        assert_eq!(shard_count_of(&self.document), shards);
        match self.save() {
            Err(error) if !apart && error.to_string().contains("each leave a text open") => {
                assert_eq!(error.to_string().matches("(shard ").count(), 2, "{error}");
                assert_eq!(files_of(&self.storage, &self.header)?, files, "{error}");
                self.document
                    .restore_head(replaced, &mut Default::default());
                (self.written, self.read_in_shards) = (was_written, true);
                Ok(())
            }
            saved => saved,
        }
    }
}

/// The header of a made scene, whose identity is on `ID_LINE`.
const HEADER: &str = "format = \"t3dd.scene.v1\"\nid = \"0aa0aa0aa0aa0aa0-0000000000000001\"\n";
const ID_LINE: &str = "id = \"0aa0aa0aa0aa0aa0-0000000000000001\"\n";

/// Checks `document`, saved as `saved` and read again as `again`: the same document, the same
/// conflicts, no text lost nor doubled but those of the objects `gone`.
fn same_once_read_again(
    (document, again): (&Document, &Document),
    saved: &str,
    files: &[MadeFile],
    gone: &[StableId],
) -> Outcome {
    let expected = files.iter().map(|file| file.conflicts).sum::<usize>();
    assert_eq!(
        conflicts(document)?,
        expected,
        "the conflicts of the document"
    );
    assert_eq!(
        conflicts(again)?,
        expected,
        "the conflicts read again\n{saved}"
    );
    assert_eq!(document.len(), again.len(), "the objects\n{saved}");
    assert!(!outside_differs(document, again)?, "a difference\n{saved}");
    assert_eq!(
        document.loose_blocks().count(),
        again.loose_blocks().count()
    );
    for (mark, object) in files.iter().flat_map(|file| &file.marks) {
        let held = usize::from(object.is_none_or(|object| !gone.contains(&object)));
        assert_eq!(saved.matches(mark.as_str()).count(), held, "{mark}");
    }
    for (mark, object) in files.iter().flat_map(|file| &file.inner) {
        let count = saved.matches(mark.as_str()).count();
        let may_be_gone = count == 0 && object.is_some_and(|object| gone.contains(&object));
        assert!(count == 1 || may_be_gone, "{mark} {count} times\n{saved}");
    }
    Ok(())
}

/// The files of a scene drawn, and its objects: in one file, or in 4 shards.
fn made_files(draws: &mut Draws, in_shards: bool) -> Vec<MadeFile> {
    let mut count = 0;
    let mut files: Vec<MadeFile> = Vec::new();
    files.resize_with(if in_shards { 5 } else { 1 }, MadeFile::default);
    let key = if in_shards { "shards = 4\n" } else { "" };
    files[0].text = format!("{HEADER}{key}");
    let ids: Vec<StableId> = (0..2 + draws.below(4))
        .map(|_| StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, draws.number()))
        .collect();
    for (rank, &id) in ids.iter().enumerate() {
        let parent = (rank > 0 && draws.below(4) == 0).then(|| ids[draws.below(rank)]);
        // Most objects in their shard; some where a person left them.
        let own = 1 + shard_of(id, 4) as usize;
        let at = match draws.below(6) {
            _ if !in_shards => 0,
            0 => draws.below(5),
            _ => own,
        };
        files[at].gap(draws, &mut count);
        files[at].object((id, parent, rank), draws, &mut count);
    }
    let windows = draws.below(4) == 0;
    for file in &mut files {
        file.gap(draws, &mut count);
        file.settle(None);
        if windows {
            file.text = file.text.replace('\n', "\r\n");
        }
    }
    files
}

/// Scenes made of objects, of blocks that cannot be read, of comments under them or apart and of
/// tables of conflicts, in every order, in one file or in shards, with the line breaks of any
/// system; objects removed, moved or added, the change taken back and made again, saved several
/// times; then the scene put in more shards, in fewer or in one file. At each save the files give
/// the same document, the same conflicts, no difference said, no text lost, and no shard file
/// changes but those of the object.
#[test]
fn whatever_a_scene_mixes_is_saved_then_read_the_same() -> Outcome {
    const IN_ONE_FILE: u64 = 4000;
    const IN_SHARDS: u64 = 2000;
    /// The scenes are shared between a few threads: the test stays short.
    const THREADS: u64 = 4;
    let failed: Vec<String> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..THREADS)
            .map(|first| {
                let cases = (first..IN_ONE_FILE + IN_SHARDS).step_by(THREADS as usize);
                scope.spawn(move || {
                    cases
                        .filter_map(|case| made_scene_fails(case, case >= IN_ONE_FILE))
                        .next()
                })
            })
            .collect();
        let ended = threads.into_iter().map(|thread| thread.join());
        ended
            .filter_map(|failed| failed.unwrap_or_else(|_| Some("a thread fails".to_owned())))
            .collect()
    });
    assert!(failed.is_empty(), "{}", failed.join("\n\n"));
    Ok(())
}

/// Why the scene drawn from `case` is not saved then read the same, with its files; `None` when
/// it is.
fn made_scene_fails(case: u64, in_shards: bool) -> Option<String> {
    let mut draws = Draws::new(0x5eed_0001 + case * 2);
    let files = made_files(&mut draws, in_shards);
    let made: Vec<String> = files.iter().map(|file| file.text.clone()).collect();
    let check = || -> Outcome {
        let types = types()?;
        let mut scene = Worked::open(files, &types)?;
        scene.change(&mut draws)?;
        scene.change(&mut draws)?;
        for _ in 0..2 {
            let now = shard_count_of(&scene.document);
            let to = [None, Some(2), Some(4), Some(8)][draws.below(4)];
            if to != now {
                scene.lay_out(to, draws.below(2) == 0)?;
                scene.change(&mut draws)?;
            }
        }
        Ok(())
    };
    let why = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(check)) {
        Ok(Ok(())) => return None,
        Ok(Err(error)) => error.to_string(),
        Err(panic) => panic
            .downcast_ref::<String>()
            .map_or_else(|| "a check fails".to_owned(), String::clone),
    };
    Some(format!(
        "case {case}: {why}\nmade of:\n{}",
        made.join("\n======\n")
    ))
}

/// Objects only a person opens so (blanks between the brackets, an indented line, a name in
/// quotes) beside one that cannot be read: no text between them is lost, each comment stays to
/// what it is under, in the header of the file as after it.
#[test]
fn objects_opened_by_hand_lose_nothing_beside_an_unreadable_one() -> Outcome {
    let types = types()?;
    let object = |line: &str, rank: u32| {
        format!("\n{line}\nid = \"1f2c4a1b7e3d5f60-000000000000000{rank}\"\n")
    };
    let broken = |line: &str, mark: &str| format!("\n{line}\nid = \"nope {mark}\"\n");
    let setting = "\n[settings.s1]\nnote = \"MARK1\"\n";
    let conflict = "\n[[merge_conflict]]\nkind = \"MARK1\"\n";
    let (cut, spaced, quoted) = ("[[object]]", "[[ object ]]", "[[\"object\"]]");
    for (name, objects, text) in [
        (
            "a table of the header before an unreadable object",
            1,
            [&object(cut, 1), setting, &broken(quoted, "MARK2")].concat(),
        ),
        (
            "a conflict before an unreadable object",
            2,
            [
                &object(cut, 1),
                conflict,
                &object(spaced, 2),
                &broken("  [[object]]", "MARK2"),
            ]
            .concat(),
        ),
        (
            "an unreadable object in the header",
            1,
            [&broken(spaced, "MARK1"), "# MARK2\n", &object(cut, 1)].concat(),
        ),
        (
            "an object under an unreadable one of the header",
            1,
            [&broken(quoted, "MARK1"), "# MARK2\n", &object(spaced, 1)].concat(),
        ),
    ] {
        let document = open(&format!("{HEADER}{text}"), &types)?;
        assert_eq!(document.len(), objects, "{name}");
        let saved = written(&document)?;
        for mark in ["MARK1", "MARK2"] {
            assert_eq!(saved.matches(mark).count(), 1, "{name}: {mark}\n{saved}");
        }
        let again = open(&saved, &types)?;
        assert!(!outside_differs(&document, &again)?, "{name}");
        assert_eq!(written(&again)?, saved, "{name}");
    }
    // The comment right under an unreadable object does not go with the object under it.
    let text = [
        &broken(cut, "MARK1"),
        "# MARK2\n",
        &object(spaced, 1),
        &object(cut, 2),
    ]
    .concat();
    let mut document = open(&format!("{HEADER}{text}"), &types)?;
    let first = document.find(StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 1));
    document.remove_subtree(first.ok_or("the object")?, &types, &mut Removed::default())?;
    assert!(written(&document)?.contains("# MARK2\n"));
    // An unreadable object of the header hides no count of shards.
    let header = format!("{HEADER}shards = 4\n{}", broken(spaced, "MARK1"));
    assert_eq!(shard_count_in(header.as_bytes()), Some(4));
    Ok(())
}

/// Objects written inline at the start of a shard file: every one is read or kept, none is lost.
#[test]
fn objects_inline_in_a_shard_file_lose_nothing() -> Outcome {
    let types = types()?;
    let [first, second] = two_of_shard(1);
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    put(
        &storage,
        &header,
        format!("{HEADER}shards = 4\n").as_bytes(),
    )?;
    let text = format!(
        "object = [{{ id = \"{first}\", name = \"MARK1\" }}, {{ id = \"{second}\", name = \"MARK2\" }}]\n"
    );
    put(&storage, &shard_path(&header, 1, 4)?, text.as_bytes())?;
    let (document, _) = read_in_shards(&storage, &header, &types)?;
    let saved = written(&document)?;
    for mark in ["MARK1", "MARK2"] {
        assert_eq!(saved.matches(mark).count(), 1, "{mark}\n{saved}");
    }
    Ok(())
}

/// A line of a list that looks like the one of an object opens none: in the header, in a table of
/// it, in an object.
#[test]
fn a_line_inside_a_list_opens_no_object() -> Outcome {
    let types = types()?;
    let object = "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n";
    for list in [
        "[\n[[\"object\"]]\n]",
        "[\n[['object']], # it\n  [[ \"object\" ]] # last\n\n# c\n]",
        "[\n[[\"obj\\u0065ct\"]]\n, 1]",
    ] {
        for text in [
            format!("{HEADER}deep = {list}\n{object}"),
            format!("{HEADER}\n[settings.s]\ndeep = {list}\n{object}"),
            format!("{HEADER}{object}deep = {list}\n"),
        ] {
            let (document, report) = open_document(&text, &types, &MigrationRegistry::new())?;
            assert_eq!((document.len(), report.kept), (1, 0), "{text}");
            let saved = written(&document)?;
            assert_eq!(written(&open(&saved, &types)?)?, saved);
        }
    }
    Ok(())
}

/// An object a person opened is read under a block that is not TOML, however its line is written.
#[test]
fn an_object_opened_by_hand_is_read_under_a_block_that_is_not_toml() -> Outcome {
    let types = types()?;
    for line in [
        "  [[object]]",
        "[[ object ]]",
        "[[\"object\"]]",
        "[['object']]",
        "[[\"\\x6fbj\\U00000065ct\"]]",
    ] {
        let id = "1f2c4a1b7e3d5f60-0000000000000001";
        let text = format!("{HEADER}\n[[object]]\nid = = 1\n\n{line}\nid = \"{id}\"\n");
        let (document, report) = open_document(&text, &types, &MigrationRegistry::new())?;
        assert_eq!((document.len(), report.kept), (1, 1), "{line}");
        assert!(written(&document)?.contains(&format!("[[object]]\nid = \"{id}\"\n")));
    }
    Ok(())
}

/// Two blocks that each leave the same text open, each in its shard, are never put in one file:
/// the second would be lost in the first. The save is refused before anything is written, and
/// names both.
#[test]
fn two_texts_left_open_are_refused_in_one_file() -> Outcome {
    let types = types()?;
    let [first, second] = [0, 1].map(|shard| two_of_shard(shard)[0]);
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    let head = format!("{HEADER}shards = 4\n");
    put(&storage, &header, head.as_bytes())?;
    for (shard, id, text) in [(0, first, "MARK1"), (1, second, "")] {
        let text = format!("[[object]]\nid = \"{id}\"\nname = \"\"\"{text}\n");
        put(&storage, &shard_path(&header, shard, 4)?, text.as_bytes())?;
    }
    let (mut document, mut state) = opened(&storage, &header, &types)?;
    reload((&mut document, &mut state), &storage, &types)?;
    let files = files_of(&storage, &header)?;
    let mut save = |document: &mut Document, head: &str| -> Outcome {
        document.advance_revision();
        document.take_head_of(
            &open(head, &types)?,
            &mut t3dd_scene::document::HeadReplaced::default(),
        );
        let options = SaveOptions::default();
        let saved = save_all(document, &mut state, options, &storage, &types)?;
        let mut saved = saved.ok_or("a save")?;
        state.record(&mut saved, document, &types).outcome?;
        Ok(())
    };
    let refused = save(&mut document, HEADER)
        .err()
        .ok_or("a refusal")?
        .to_string();
    for block in ["shard 0, line 3", "shard 1, line 3"] {
        assert!(refused.contains(block), "{refused}");
    }
    assert_eq!(files_of(&storage, &header)?, files, "nothing written");
    assert!(written(&document).is_err());
    // Its shards still hold it.
    save(&mut document, &head)?;
    assert_eq!(files_of(&storage, &header)?, files);
    Ok(())
}

/// Two texts left open that share a file without ending each other, the first with the line breaks
/// of Windows: once saved, no difference is said.
#[test]
fn two_texts_left_open_in_one_file_are_said_the_same_once_saved() -> Outcome {
    let types = types()?;
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    put(
        &storage,
        &header,
        format!("{HEADER}shards = 4\n").as_bytes(),
    )?;
    let first = "[[object]]\r\nid = \"\"\"MARK1\r\n\r\n# MARK2\r\n";
    for (shard, text) in [(0, first), (1, "[[object]]\nid = \'\'\'MARK3\n")] {
        put(&storage, &shard_path(&header, shard, 4)?, text.as_bytes())?;
    }
    let (mut document, _) = read_in_shards(&storage, &header, &types)?;
    document.take_head_of(
        &open(HEADER, &types)?,
        &mut t3dd_scene::document::HeadReplaced::default(),
    );
    let saved = written(&document)?;
    for mark in ["MARK1", "MARK2", "MARK3"] {
        assert_eq!(saved.matches(mark).count(), 1, "{saved}");
    }
    let again = open(&saved, &types)?;
    assert_eq!(again.loose_blocks().count(), 2);
    assert!(!outside_differs(&document, &again)?, "{saved:?}");
    assert_eq!(written(&again)?, saved);
    Ok(())
}

/// A comment inside the last list of a table stays to the field of that list, whatever follows:
/// a table of the header, a kept block, nothing.
#[test]
fn a_comment_inside_the_last_list_stays_to_its_field() -> Outcome {
    let types = types()?;
    let far = "\n[object.\"far.module@1\"]\nkept = 1\n";
    for field in [
        "x = [1,\n# inner\n]\n",
        "\n[object.\"test.crate@2\"]\ntags = [\"a\", # first\n# inner\n] # last\n",
        "\n[object.\"far.other@1\"]\ntags = [\"a\",\n# inner\n]\n",
    ] {
        for after in [
            "",
            "\n[settings.s]\nnote = 1\n",
            far,
            "\n[[object]]\nid = = 1\n",
        ] {
            let id = "1f2c4a1b7e3d5f60-0000000000000001";
            let text = format!("{HEADER}\n[[object]]\nid = \"{id}\"\n{field}{after}");
            let mut document = open(&text, &types)?;
            let saved = written(&document)?;
            for comment in ["# inner", "# first", "# last"] {
                let held = usize::from(field.contains(comment));
                assert_eq!(saved.matches(comment).count(), held, "{text}\n---\n{saved}");
            }
            let again = open(&saved, &types)?;
            assert_eq!(written(&again)?, saved);
            assert!(!outside_differs(&document, &again)?, "{saved}");
            // It goes with its object.
            let slot = document.slots().next().ok_or("the object")?;
            document.remove_subtree(slot, &types, &mut Removed::default())?;
            assert!(!written(&document)?.contains("# inner"), "{text}");
        }
    }
    Ok(())
}

/// A kept block of several tables keeps every comment of its file.
#[test]
fn a_kept_block_of_several_tables_keeps_its_comments() -> Outcome {
    let types = types()?;
    let object = "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n";
    let block = "\n# a\n[object.\"far.module@1\"] # b\nkept = [1,\n# c\n] # d\n\n# e\n[object.\"far.module@1\".sub] # f\n# g\nx = 1 # h\n";
    let text = format!("{HEADER}{object}{block}");
    assert_eq!(written(&open(&text, &types)?)?, text);
    Ok(())
}

/// Two identities of the shard `shard` of 4.
fn two_of_shard(shard: u32) -> [StableId; 2] {
    let mut of_shard = (1..)
        .map(|rank| StableId::from_parts(9, rank))
        .filter(|&id| shard_of(id, 4) == shard);
    core::array::from_fn(|_| of_shard.next().unwrap_or(StableId::from_parts(9, 1)))
}

/// The text of a shard file is the same whatever the other shards written with it: an object whose
/// parent is in a clean shard keeps its place in the order of the whole document.
#[test]
fn a_shard_written_alone_keeps_the_order_of_the_whole_document() -> Outcome {
    let types = types()?;
    let ([first, last], [child, root]) = (two_of_shard(0), two_of_shard(1));
    // The child sorts after the root by its key, and before it by its parent.
    let text = format!(
        "{HEADER}shards = 4\n\n[[object]]\nid = \"{first}\"\norder = \"a\"\n\n[[object]]\nid = \"{child}\"\nparent = \"{first}\"\norder = \"z\"\n\n[[object]]\nid = \"{root}\"\norder = \"b\"\n\n[[object]]\nid = \"{last}\"\norder = \"c\"\n"
    );
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    let mut document = open(&text, &types)?;
    document.advance_revision();
    let mut state = SavedState::never_saved(Some(header.clone()));
    let options = SaveOptions::default;
    let mut saved =
        save_all(&mut document, &mut state, options(), &storage, &types)?.ok_or("a first save")?;
    state.record(&mut saved, &mut document, &types).outcome?;
    let whole = shard_text(&storage, &header, 1)?;
    document.advance_revision();
    let slot = document.find(root).ok_or("the root")?;
    document.set_name(slot, Some("Named"))?;
    let saved = save_all(&mut document, &mut state, options(), &storage, &types)?;
    assert_eq!(saved.ok_or("a save")?.written.files.len(), 1);
    let named = format!("id = \"{root}\"\n");
    assert_eq!(
        shard_text(&storage, &header, 1)?,
        whole.replace(&named, &format!("{named}name = \"Named\"\n"))
    );
    Ok(())
}

/// A block kept outside any object that comes after another object, or that was read in no shard,
/// makes the shard it is written in dirty, though no object of it changed.
#[test]
fn a_block_that_changes_place_alone_is_written() -> Outcome {
    let types = types()?;
    let [first, second] = two_of_shard(1);
    let block = "\n[[object]]\nid = = MARK\n";
    let objects = |of_first: &str, of_second: &str| {
        format!(
            "[[object]]\nid = \"{first}\"\norder = \"a\"\n{of_first}\n[[object]]\nid = \"{second}\"\norder = \"b\"\n{of_second}"
        )
    };
    let storage = MemoryStorage::new();
    let header = project_path("scenes/city.scene/scene.toml")?;
    let head = format!("{HEADER}shards = 4\n");
    put(&storage, &header, head.as_bytes())?;
    let (mut document, mut state) = opened(&storage, &header, &types)?;
    put(
        &storage,
        &shard_path(&header, 1, 4)?,
        objects(block, "").as_bytes(),
    )?;
    reload((&mut document, &mut state), &storage, &types)?;
    // The same scene, its block after the second object: read in shards, then in one text.
    let other = MemoryStorage::new();
    put(&other, &header, head.as_bytes())?;
    put(
        &other,
        &shard_path(&header, 1, 4)?,
        objects("", block).as_bytes(),
    )?;
    let (in_shards, _) = read_in_shards(&other, &header, &types)?;
    let in_one = open(&format!("{head}\n{}", objects(block, "")), &types)?;
    for (file, expected) in [
        (in_shards, objects("", block)),
        (in_one, objects(block, "")),
    ] {
        document.advance_revision();
        document.take_loose_of(&file, &mut t3dd_scene::document::LooseReplaced::default())?;
        let mut saved = save_all(
            &mut document,
            &mut state,
            SaveOptions::default(),
            &storage,
            &types,
        )?
        .ok_or("a save")?;
        state.record(&mut saved, &mut document, &types).outcome?;
        assert_eq!(shard_text(&storage, &header, 1)?, expected);
    }
    // Read in no shard, then gone: its shard file loses it.
    document.advance_revision();
    let none = open(&head, &types)?;
    document.take_loose_of(&none, &mut t3dd_scene::document::LooseReplaced::default())?;
    save_all(
        &mut document,
        &mut state,
        SaveOptions::default(),
        &storage,
        &types,
    )?
    .ok_or("a save")?;
    assert_eq!(shard_text(&storage, &header, 1)?, objects("", ""));
    Ok(())
}

/// A file left with no object holds its last comments in its header: taking its header back takes
/// what ended the objects too, and the comments are there once.
#[test]
fn a_return_to_a_file_without_objects_holds_its_last_comments_once() -> Outcome {
    let types = types()?;
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n\n# the end\n";
    let mut document = open(text, &types)?;
    let slot = document.slots().next().ok_or("the object")?;
    document.remove_subtree(slot, &types, &mut Removed::default())?;
    let saved = written(&document)?;
    assert!(!outside_differs(&document, &open(&saved, &types)?)?);
    let changed = saved.replace("# the end", "[settings.s1]\nnote = 1\n\n# the end");
    let file = open(&changed, &types)?;
    let mut diff = t3dd_scene::document::RevertDiff::default();
    document.revert_diff(&file, &mut diff)?;
    if diff.head() {
        document.take_head_of(&file, &mut t3dd_scene::document::HeadReplaced::default());
    }
    if diff.loose() {
        document.take_loose_of(&file, &mut t3dd_scene::document::LooseReplaced::default())?;
    }
    assert_eq!(written(&document)?, changed);
    Ok(())
}

/// Objects a person wrote with blanks between the brackets, so that one block holds them all: one
/// that cannot be read is kept with the comments above it, a table of conflict after it is read.
#[test]
fn an_unreadable_object_of_a_block_of_several_keeps_its_comments() -> Outcome {
    let types = types()?;
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n\n# MARK1\n[[ object ]]\nid = \"nope MARK2\"\n\n# MARK3\n[[ object ]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\n\n# MARK4\n[[ object ]]\nid = \"nope MARK5\"\n\n[[merge_conflict]]\nkind = \"MARK6\"\n";
    let document = open(text, &types)?;
    assert_eq!(
        (document.slots().count(), document.loose_blocks().count()),
        (2, 2)
    );
    assert_eq!(conflicts(&document)?, 1);
    let saved = written(&document)?;
    for rank in 1..=6 {
        assert_eq!(
            saved.matches(&format!("MARK{rank}")).count(),
            1,
            "{rank}: {saved}"
        );
    }
    let again = open(&saved, &types)?;
    assert!(!outside_differs(&document, &again)?);
    assert_eq!(conflicts(&again)?, 1);
    Ok(())
}

/// What a person writes with the forms of TOML 1.1, the line breaks of Windows or no last line
/// break: every comment is written once, and a second writing changes nothing. Fault seen failing:
/// the comments of a dotted key of the object itself were lost.
#[test]
fn every_comment_is_kept_whatever_the_form_of_the_file() -> Outcome {
    let types = types()?;
    let object = "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n";
    let tables = [
        "",
        "\n[object.\"test.crate@2\"]\n",
        "\n[object.\"far.module@1\"]\n",
        "\n[object.\"far.module@1\"]\nk = 1\n\n[object.\"far.module@1\".sub]\n",
        "\n[object.\"test.lined_crate@1\"]\n",
        "\n[object.\"test.crate@2\"]\nmore = [1, # more\n2]\n\n[object.\"test.lined_crate@1\"]\n",
    ];
    let values = [
        "tags = [\"a\", # C1\n# C2\n\"b\", # C3\n] # C4\n",
        // An unknown field inside a known one.
        "lining = { layers = [1, 2], deep = [1, # C1\n# C2\n2], # C3\n} # C4\n",
        "lining = { deep = { a = 1, # C1\n# C2\n}, layers = [\n# C3\n1] } # C4\n",
        "deep = [1, # C1\n# C2\n\n  # C3\n] # C4\n",
        "deep = { a = 1, # C1\n# C2\n b = [\n# C3\n2],\n} # C4\n",
        "deep = [[1], # C1\n# C2\n[\n# C3\n[\"object\"]]\n] # C4\n",
        "deep = \"\"\"\n[[object]]\n# no\n\"\"\" # C1\n# C2\nlast = '''\n[[ 'object' ]]''' # C3\n# C4\n",
        "# C1\n# C2\ndeep = [\n[[\"object\"]]\n# C3\n]\n\n# C4",
        // Two fields side by side, each with its comments.
        "tags = [\"a\", # C1\n# C2\n]\ndeep = [1, # C3\n2] # C4\n",
        "deep = [1, # C1\n# C2\n2]\ntags = [\"a\", # C3\n] # C4\n",
        "deep = [1 # C1\n, 2 # C2\n # C3\n] # C4\n",
        // A dotted key, its table then written on one line.
        "lining.deep = [1, # C1\n# C2\n2, # C3\n] # C4\n",
        "deep.a = [1, # C1\n# C2\n 2 # C3\n] # C4\n",
        "deep.a = [1, # C1\n 2]\n# C2\ndeep.b = [\n# C3\n 2]\n# C4\n",
    ];
    let afters = [
        "",
        "\n  [[ \"object\" ]] # next\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\n",
        // The block is read through the tree.
        "\n[object.\"test.crate@2\".sub]\nz = 1\n",
        "\n[object.\"test.lined_crate@1\".sub]\nz = 1\n",
        // Another field follows: it takes none of the comments at the end of a line.
        "count = 1\n",
    ];
    let mut faults = String::new();
    for table in tables {
        for value in values {
            for after in afters {
                let text = format!("{HEADER}{object}{table}{value}{after}");
                let cut = text.trim_end().to_owned();
                for text in [text.clone(), cut, text.replace('\n', "\r\n")] {
                    let (document, report) =
                        open_document(&text, &types, &MigrationRegistry::new())?;
                    let saved = written(&document)?;
                    let twice = written(&open(&saved, &types)?)?;
                    let objects = 1 + usize::from(after.contains("[["));
                    let mut lost = String::new();
                    for mark in ["# C1", "# C2", "# C3", "# C4"] {
                        if saved.matches(mark).count() != 1 {
                            lost.push_str(mark);
                        }
                    }
                    // At the end of the line of the value, as it was written.
                    let ends_line = |text: &str| {
                        text.lines().any(|line| {
                            let line = line.split_once("# C4").map(|(before, _)| before.trim());
                            line.is_some_and(|line| !line.is_empty() && !line.starts_with("count"))
                        })
                    };
                    if ends_line(&text) && !ends_line(&saved) {
                        lost.push_str("the end of the line");
                    }
                    if document.len() != objects || !lost.is_empty() || twice != saved {
                        faults.push_str(&format!(
                            "== {} objects, lost {lost}, stable {}, kept {}\n{text:?}\n-> {saved:?}\n",
                            document.len(),
                            twice == saved,
                            report.kept
                        ));
                    }
                }
            }
        }
    }
    assert!(faults.is_empty(), "{faults}");
    Ok(())
}
