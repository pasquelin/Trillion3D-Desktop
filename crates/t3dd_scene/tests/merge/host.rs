//! The merge in a host: the blocks of the three versions brought to the version of the code
//! first, a document in shards merged whole and laid out again, and the three commands as a
//! client calls them.

use std::num::NonZeroU32;
use std::sync::Arc;

use t3dd_base::test_support::Outcome;
use t3dd_base::{HostSet, KnownModule, ModuleName, Nanos, RawHandle, TickIndex, TrackId};
use t3dd_command::persist::{
    FileWrite, MemoryStorage, PersistOptions, StorageCalls, StorageError, StoragePath,
    StorageReads, WrittenFiles, replace_files,
};
use t3dd_command::test_support::{
    HeldJobs, KeptAnswers, OneResource, ResourceList, TestServiceLot, local_person,
    test_registry_builder,
};
use t3dd_command::{
    BoundaryBudget, BoundaryInput, BoundaryReads, CallRequest, CallTicket, CommandError,
    DocumentId, Envelope, HistoryBounds, HistoryStore, HostFacts, OpenDocuments, PersistSync,
    PlayLimits, PlayerTable, Registry, Status, apply_surface_writes, boundary_read_count,
    play_boundary_reads,
};
use t3dd_ecs::test_support::types_of;
use t3dd_ecs::{Component, ComponentDecl, ComponentSet, Role};
use t3dd_scene::document::{DocumentLimits, DocumentWriter};
use t3dd_scene::edit::EditedDocument;
use t3dd_scene::merge::{
    ConflictListResult, ConflictSetResult, DEFAULT_MAX_CONFLICTS, MergeDocuments, MergeHost,
    MergeResult, MergedDocument, commands, conflicts_of, merge_documents,
};
use t3dd_scene::migrate::{MigrationRegistry, MigrationStep};
use t3dd_scene::save::SaveStorage;
use t3dd_scene::settings::SceneEditSettings;
use t3dd_scene::test_support::{open_document, tree_of};

use super::{id, line, object, scene};

/// A crate: version 1 gave its mass in grams, under the name `weight`.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.crate", version = 2)]
struct Crate {
    label: String,
    mass: f32,
}

impl Component for Crate {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Crate>().with_role(Role::Authored);
}

static TYPES: ComponentSet = ComponentSet {
    module: "test",
    components: &[Crate::DECL],
};

static STEPS: &[MigrationStep] = t3dd_scene::scene_migrations! {
    "test.crate": 1 => 2, "the mass is in kilograms, was in grams under the name `weight`",
        ops: [
            RenameField { from: "weight", to: "mass" },
            ScaleNumber { field: "mass", factor: 0.001 },
        ],
        fixture: ("weight = 2000.0", "mass = 2.0");
};

fn host() -> Outcome<MergeHost> {
    let mut migrations = MigrationRegistry::new();
    migrations.declare(STEPS)?;
    Ok(MergeHost {
        types: Arc::new(types_of(&[&TYPES])?),
        migrations: Arc::new(migrations),
        limits: DocumentLimits::default(),
    })
}

/// A storage in memory, written as a job writes it; `meddler`, if any, is written at `out` by
/// another program once the versions are read.
struct Files<'s> {
    storage: &'s MemoryStorage,
    meddler: Option<(&'s StoragePath, &'s str)>,
    calls: usize,
}

impl<'s> Files<'s> {
    fn of(storage: &'s MemoryStorage) -> Self {
        Self {
            storage,
            meddler: None,
            calls: 0,
        }
    }
}

/// The call of the storage that follows the reading of `out` and of the three versions.
const AFTER_THE_READINGS: usize = 5;

impl SaveStorage for Files<'_> {
    fn files(&mut self) -> Result<StorageReads<'_>, CommandError> {
        self.calls += 1;
        if let (AFTER_THE_READINGS, Some((path, text))) = (self.calls, self.meddler) {
            self.storage
                .write(path, text.as_bytes())
                .map_err(StorageError::into_command)?;
        }
        Ok(StorageReads::immediate(self.storage))
    }

    fn replace_files(&mut self, files: &[FileWrite<'_>]) -> Result<WrittenFiles, CommandError> {
        let options = PersistOptions {
            sync: PersistSync::Full,
            backups_kept: 3,
            keeps_copies: true,
            cut: None,
        };
        replace_files(&mut StorageCalls::immediate(self.storage), files, &options)
    }
}

fn path(text: &str) -> Outcome<StoragePath> {
    Ok(StoragePath::parse(&format!("project:{text}")).ok_or("a path")?)
}

fn put(storage: &MemoryStorage, at: &str, text: &str) -> Outcome {
    storage
        .write(&path(at)?, text.as_bytes())
        .map_err(StorageError::into_command)?;
    Ok(())
}

fn read(storage: &MemoryStorage, at: &str) -> Outcome<String> {
    let bytes = storage
        .read(&path(at)?)
        .map_err(StorageError::into_command)?;
    Ok(String::from_utf8(bytes)?)
}

fn documents(versions: [&str; 3], out: Option<&str>) -> Outcome<MergeDocuments> {
    let [base, ours, theirs] = versions;
    Ok(MergeDocuments {
        versions: [path(base)?, path(ours)?, path(theirs)?],
        out: out.map(path).transpose()?,
        max_conflicts: DEFAULT_MAX_CONFLICTS,
    })
}

fn named(done: &MergedDocument) -> Vec<String> {
    done.report.conflicts.iter().map(line).collect()
}

fn crate_at(version: u32, fields: &str) -> String {
    scene(&object(
        1,
        "order = \"a\"",
        &format!("[object.\"test.crate@{version}\"]\n{fields}\n"),
    ))
}

/// Fault this test is made to see: the blocks merged at the versions of their files.
#[test]
fn merge3_version_split_migrated_in_host() -> Outcome {
    let storage = MemoryStorage::new();
    let base = crate_at(1, "label = \"a\"\nweight = 1000.0");
    put(&storage, "base", &base)?;
    put(
        &storage,
        "ours",
        &crate_at(1, "label = \"a\"\nweight = 2000.0"),
    )?;
    put(
        &storage,
        "theirs",
        &crate_at(2, "label = \"b\"\nmass = 1.0"),
    )?;
    let documents = documents(["base", "ours", "theirs"], None)?;
    let split = merge_documents(&mut Files::of(&storage), &documents, None)?;
    assert_eq!(named(&split), ["version_split 1 test.crate"]);

    let mut writing = documents.clone();
    writing.out = Some(path("out")?);
    let done = merge_documents(&mut Files::of(&storage), &writing, Some(&host()?))?;
    assert_eq!(named(&done), Vec::<String>::new());
    assert_eq!(
        read(&storage, "out")?,
        crate_at(2, "label = \"b\"\nmass = 2.0")
    );

    // The same field on both sides is still a conflict, in the units of the code.
    put(
        &storage,
        "theirs",
        &crate_at(2, "label = \"b\"\nmass = 3.0"),
    )?;
    let done = merge_documents(&mut Files::of(&storage), &documents, Some(&host()?))?;
    assert_eq!(named(&done), ["field 1 test.crate mass"]);
    let conflict = done.report.conflicts.first().ok_or("a conflict")?;
    assert_eq!(
        [&conflict.base, &conflict.ours, &conflict.theirs].map(Option::as_deref),
        [Some("1.0"), Some("2.0"), Some("3.0")]
    );
    Ok(())
}

/// The fixtures of the steps, as the module that declares them proves them.
#[test]
fn the_steps_of_the_tests_hold() -> Outcome {
    let mut migrations = MigrationRegistry::new();
    migrations.declare(STEPS)?;
    let mut failures = Vec::new();
    migrations.check_fixtures(&mut failures);
    assert!(failures.is_empty(), "{failures:?}");
    Ok(())
}

/// A document in `count` shards at `at`: its header, then each object in its shard.
fn put_shards(storage: &MemoryStorage, at: &str, count: u32, masses: [&str; 4]) -> Outcome {
    put(
        storage,
        &format!("{at}/scene.toml"),
        &format!("format = \"t3dd.scene.v1\"\nlayout = \"shards\"\nshards = {count}\n"),
    )?;
    let mut shards = vec![String::new(); usize::try_from(count)?];
    for (rank, mass) in (1..).zip(masses) {
        let id = t3dd_base::StableId::parse(&id(rank))?;
        let shard = shards
            .get_mut(usize::try_from(t3dd_scene::format::syntax::shard_of(
                id, count,
            ))?)
            .ok_or("a shard")?;
        if !shard.is_empty() {
            shard.push('\n');
        }
        shard.push_str(
            object(
                rank,
                "order = \"a\"",
                &format!("[object.\"test.crate@2\"]\nmass = {mass}\n"),
            )
            .trim_end(),
        );
        shard.push('\n');
    }
    for (rank, text) in shards
        .iter()
        .enumerate()
        .filter(|(_, text)| !text.is_empty())
    {
        put(storage, &format!("{at}/objects/{rank:02x}.toml"), text)?;
    }
    Ok(())
}

/// The masses of the document at `at`, in the order of the identities, read as the engine
/// opens it.
fn masses(storage: &MemoryStorage, at: &str) -> Outcome<Vec<String>> {
    let whole = merge_documents(
        &mut Files::of(storage),
        &MergeDocuments {
            out: Some(path("whole/scene.toml")?),
            ..documents([at; 3], None)?
        },
        Some(&host()?),
    )?;
    assert_eq!(named(&whole), Vec::<String>::new());
    let mut found = Vec::new();
    for file in &whole.written {
        let text = read(storage, file.to_text().trim_start_matches("project:"))?;
        let mut object = String::new();
        for line in text.lines() {
            if let Some(id) = line.strip_prefix("id = ") {
                object = id.to_owned();
            }
            if let Some(mass) = line.strip_prefix("mass = ") {
                found.push((object.clone(), mass.to_owned()));
            }
        }
    }
    found.sort();
    Ok(found.into_iter().map(|(_, mass)| mass).collect())
}

/// What git lists file by file, the count of shards changed on one side, merges whole: each
/// object in its new shard, the old shard files named for their removal.
#[test]
fn a_document_in_shards_is_merged_whole_and_laid_out_again() -> Outcome {
    let storage = MemoryStorage::new();
    put_shards(&storage, "base", 16, ["1.0", "1.0", "1.0", "1.0"])?;
    put_shards(&storage, "ours", 16, ["2.0", "1.0", "1.0", "5.0"])?;
    put_shards(&storage, "theirs", 32, ["1.0", "3.0", "1.0", "6.0"])?;
    let documents = documents(
        ["base/scene.toml", "ours/scene.toml", "theirs/scene.toml"],
        Some("ours/scene.toml"),
    )?;
    let done = merge_documents(&mut Files::of(&storage), &documents, None)?;
    assert_eq!(named(&done), ["field 4 test.crate mass"]);
    let header = read(&storage, "ours/scene.toml")?;
    assert!(header.contains("shards = 32"), "{header}");
    assert_eq!(
        conflicts_of(&tree_of(&header)?),
        done.report.conflicts,
        "the conflicts are in the header"
    );
    for stale in &done.stale {
        storage.remove(stale).map_err(StorageError::into_command)?;
    }
    assert_eq!(
        masses(&storage, "ours/scene.toml")?,
        ["2.0", "3.0", "1.0", "5.0"]
    );
    // What the merge did not change is not written again.
    let again = MergeDocuments {
        versions: [
            path("ours/scene.toml")?,
            path("ours/scene.toml")?,
            path("ours/scene.toml")?,
        ],
        ..documents
    };
    let done = merge_documents(&mut Files::of(&storage), &again, None)?;
    assert_eq!((done.written, done.stale), (Vec::new(), Vec::new()));
    Ok(())
}

/// What another program writes in the document the result goes to, while the versions are
/// read, is never lost.
#[test]
fn a_file_changed_meanwhile_is_never_overwritten() -> Outcome {
    let storage = MemoryStorage::new();
    let one = |mass: &str| crate_at(2, &format!("mass = {mass}"));
    put(&storage, "base", &one("1.0"))?;
    put(&storage, "ours", &one("2.0"))?;
    put(&storage, "theirs", &one("1.0"))?;
    let other = one("9.0");
    for out in ["ours", "new"] {
        let at = path(out)?;
        let mut files = Files {
            meddler: Some((&at, &other)),
            ..Files::of(&storage)
        };
        let documents = documents(["base", "base", "theirs"], Some(out))?;
        let refused = merge_documents(&mut files, &documents, None);
        let code = refused.err().map(|error| error.code().as_str());
        assert_eq!(code, Some("command.conflict"), "{out}");
        assert_eq!(read(&storage, out)?, other, "{out}");
    }
    Ok(())
}

/// The modules of the tests.
static DIRECTORY: &[KnownModule] = &[KnownModule {
    name: ModuleName("scene"),
    extra_domains: &[],
    hosts: HostSet::ALL,
}];

/// A registry of the commands of the merge, its host published.
fn registry(storage: &Arc<MemoryStorage>) -> Outcome<Registry> {
    let mut builder = test_registry_builder(DIRECTORY, HostFacts::for_tests());
    builder.add_set(&t3dd_command::CORE_SET)?;
    builder.add_set(&commands::SET)?;
    builder.publish(Box::new(host()?))?;
    builder.with_storage(Box::new(Arc::clone(storage)));
    Ok(builder.freeze()?)
}

/// The final answer of `scene.merge` called with `args`.
fn merge(registry: &Registry, jobs: &HeldJobs, args: &str) -> Outcome<Box<Envelope>> {
    let mut lot = TestServiceLot::open(registry)?;
    let mut answers = KeptAnswers::default();
    let mut lent = OneResource(());
    let invocation = match registry.call(
        &mut local_person(false),
        CallRequest::json("scene.merge", args),
    ) {
        CallTicket::Ready(envelope) => return Ok(envelope),
        CallTicket::Queued(invocation) => invocation,
    };
    // The preparation, the job, then its end put out.
    for _ in 0..4 {
        lot.run(registry, &mut lent);
        jobs.finish(registry);
        if let Some(envelope) = answers.take_final(registry, invocation) {
            return Ok(envelope);
        }
    }
    Err("the merge never ended".into())
}

/// `scene.merge`: without `out` nothing is written; with it, the document, and its old shards
/// go; `migrate` merges the fields of two versions.
#[test]
fn the_command_merges_documents() -> Outcome {
    let storage = &Arc::new(MemoryStorage::new());
    let registry = registry(storage)?;
    let jobs = Arc::new(HeldJobs::default());
    assert!(registry.set_runner(Box::new(Arc::clone(&jobs))));
    put(
        storage,
        "base",
        &crate_at(1, "label = \"a\"\nweight = 1000.0"),
    )?;
    put(
        storage,
        "ours",
        &crate_at(1, "label = \"a\"\nweight = 2000.0"),
    )?;
    put(storage, "theirs", &crate_at(2, "label = \"b\"\nmass = 1.0"))?;
    let answer = merge(
        &registry,
        &jobs,
        r#"{"base": "project:base", "ours": "project:ours", "theirs": "project:theirs"}"#,
    )?;
    assert_eq!(answer.status, Status::Done, "{:?}", answer.error);
    let result = answer.result_as::<MergeResult>().ok_or("a result")?;
    assert_eq!(result.written, None);
    assert_eq!(
        result
            .conflicts
            .iter()
            .map(|row| row.kind.as_str())
            .collect::<Vec<_>>(),
        ["version_split"]
    );
    let answer = merge(
        &registry,
        &jobs,
        r#"{"base": "project:base", "ours": "project:ours", "theirs": "project:theirs",
            "out": "project:ours", "migrate": true}"#,
    )?;
    assert_eq!(answer.status, Status::Done, "{:?}", answer.error);
    let result = answer.result_as::<MergeResult>().ok_or("a result")?;
    assert_eq!(result.written.as_deref(), Some("project:ours"));
    assert_eq!(result.conflicts, Vec::new());
    assert_eq!(
        read(storage, "ours")?,
        crate_at(2, "label = \"b\"\nmass = 2.0")
    );
    let refused = merge(
        &registry,
        &jobs,
        r#"{"base": "nowhere", "ours": "project:ours", "theirs": "project:theirs"}"#,
    )?;
    let code = refused.error.as_ref().map(|error| error.0.code.as_str());
    assert_eq!(code, Some("command.invalid_arguments"));
    Ok(())
}

/// The track a document with conflicts is edited in.
struct Track {
    registry: Registry,
    world: ResourceList,
    commands: t3dd_command::TrackCommands,
    history: HistoryStore,
    limits: PlayLimits,
    tick: u64,
}

/// The handle of the document of the track, `1v1`.
fn handle() -> DocumentId {
    DocumentId::from_raw(RawHandle::new(1, NonZeroU32::MIN))
}

impl Track {
    fn open(text: &str) -> Outcome<Self> {
        let registry = registry(&Arc::new(MemoryStorage::new()))?;
        let host = host()?;
        let rate = NonZeroU32::new(registry.host().steps_per_second).ok_or("a rate")?;
        let limits = PlayLimits::with_rules(rate);
        let commands = registry
            .open_track(TrackId::MAIN, &limits)
            .map_err(|error| format!("the track opens: {error:?}"))?;
        let mut players =
            PlayerTable::new(&limits).map_err(|error| format!("the players: {error:?}"))?;
        players.add(true).ok_or("a local player")?;
        let (document, _) = open_document(text, &host.types, &host.migrations)?;
        let mut documents = OpenDocuments::default();
        let edited = EditedDocument::new(document, host.types, &SceneEditSettings::default());
        documents.open(handle(), Box::new(edited));
        Ok(Self {
            world: ResourceList::new(vec![
                Box::new(BoundaryReads::new(&commands)),
                Box::new(players),
                Box::new(documents),
            ]),
            commands,
            history: HistoryStore::new(HistoryBounds {
                max_steps: 1_000,
                max_slices: t3dd_command::settings::defaults::HISTORY_MAX_SLICES,
                max_bytes: 64 << 20,
            }),
            limits,
            registry,
            tick: 0,
        })
    }

    fn call(&mut self, name: &str, args: &str) -> Outcome<Box<Envelope>> {
        let called = self
            .registry
            .call(&mut local_person(false), CallRequest::json(name, args));
        let invocation = match called {
            CallTicket::Ready(envelope) => return Ok(envelope),
            CallTicket::Queued(invocation) => invocation,
        };
        let step_ns = 1_000_000_000 / u64::from(self.registry.host().steps_per_second.max(1));
        apply_surface_writes(
            &self.registry,
            BoundaryInput {
                world: &mut self.world,
                steps: &mut self.history,
                tick: TickIndex(self.tick),
                opens_step: true,
                track: TrackId::MAIN,
                budget: BoundaryBudget::with_defaults(step_ns),
                play_limits: self.limits,
                commands: &mut self.commands,
                hook: None,
                owner_state: None,
            },
        );
        self.tick += 1;
        let reads = boundary_read_count(&self.world);
        play_boundary_reads(&self.registry, &self.world, 0..reads, Nanos(u64::MAX));
        KeptAnswers::default()
            .take(&self.registry, invocation)
            .ok_or_else(|| format!("{name} never answered").into())
    }

    /// The conflicts the document keeps.
    fn listed(&mut self) -> Outcome<ConflictListResult> {
        let answer = self.call("scene.conflict.list", r#"{"document": "1v1"}"#)?;
        assert_eq!(answer.status, Status::Done, "{:?}", answer.error);
        Ok(answer
            .result_as::<ConflictListResult>()
            .cloned()
            .ok_or("a list")?)
    }

    /// Settles the conflict `conflict` by `how` (`"pick": "ours"`); what the document now holds
    /// there, and the conflicts left.
    fn settle(&mut self, conflict: &str, how: &str) -> Outcome<ConflictSetResult> {
        let args = format!(r#"{{"document": "1v1", "conflict": "{conflict}", {how}}}"#);
        let answer = self.call("scene.conflict.set", &args)?;
        assert_eq!(answer.status, Status::Done, "{args}: {:?}", answer.error);
        assert!(answer.undo.is_some(), "one step of undo");
        Ok(answer
            .result_as::<ConflictSetResult>()
            .cloned()
            .ok_or("a result")?)
    }

    /// The text of the document.
    fn text(&mut self) -> Outcome<String> {
        let documents = self
            .world
            .resource::<OpenDocuments>()
            .ok_or("the documents")?;
        let edited = documents
            .get(handle())
            .and_then(|access| access.as_any().downcast_ref::<EditedDocument>())
            .ok_or("the document")?;
        let mut text = String::new();
        DocumentWriter::new().write_text(edited.document(), &mut text)?;
        Ok(text)
    }
}

/// A conflict is listed, settled by a version or by a value, and brought back by one undo; the
/// others stay.
#[test]
fn a_conflict_is_listed_then_settled() -> Outcome {
    let with = |mass: &str, label: &str| {
        scene(&object(
            1,
            "order = \"a\"",
            &format!("[object.\"test.crate@2\"]\nlabel = {label}\nmass = {mass}\n"),
        ))
    };
    let (text, _) = super::merged([
        &with("1.0", "\"a\""),
        &with("2.0", "\"b\""),
        &with("3.0", "\"c\""),
    ])?;
    let mut track = Track::open(&text)?;
    let listed = track.listed()?;
    assert_eq!(listed.total, 2);
    let of = |field: &str| {
        listed
            .conflicts
            .iter()
            .find(|row| row.field.as_deref() == Some(field))
            .map(|row| row.conflict.clone())
            .ok_or("the conflict of a field")
    };
    let (label, mass) = (of("label")?, of("mass")?);
    assert_eq!(
        track.settle(&label, r#""pick": "theirs""#)?,
        ConflictSetResult {
            value: Some("\"c\"".to_owned()),
            left: 1,
        }
    );
    let one_settled = track.text()?;
    assert!(one_settled.contains("label = \"c\""), "{one_settled}");
    assert!(one_settled.contains("mass = 2.0"), "{one_settled}");
    assert_eq!(track.listed()?.total, 1);
    track.settle(&mass, r#""value": "4.5""#)?;
    assert_eq!(track.text()?, with("4.5", "\"c\""));

    // One undo brings back the value and the conflict.
    let undone = track.call("history.undo", r#"{"document": "1v1"}"#)?;
    assert_eq!(undone.status, Status::Done, "{:?}", undone.error);
    assert_eq!(track.text()?, one_settled);

    for (args, code) in [
        (
            format!(r#"{{"document": "1v1", "conflict": "{label}", "pick": "ours"}}"#),
            "scene.conflict_not_found",
        ),
        (
            format!(r#"{{"document": "1v1", "conflict": "{mass}"}}"#),
            "command.invalid_arguments",
        ),
        (
            format!(r#"{{"document": "1v1", "conflict": "{mass}", "value": "1.0\nlabel = 2"}}"#),
            "scene.conflict_not_applicable",
        ),
        (
            format!(r#"{{"document": "2v1", "conflict": "{mass}", "pick": "ours"}}"#),
            "scene.wrong_track",
        ),
    ] {
        let refused = track.call("scene.conflict.set", &args)?;
        let found = refused.error.as_ref().map(|error| error.0.code.as_str());
        assert_eq!(found, Some(code), "{args}");
        assert_eq!(track.text()?, one_settled, "{args}");
    }
    Ok(())
}

/// A component the build has no type for: merged by its fields, and settled like another.
#[test]
fn a_conflict_of_an_unknown_component_is_settled() -> Outcome {
    let with = |gain: &str, pitch: &str| {
        let block = format!("[object.\"test.unknown@1\"]\ngain = {gain}\npitch = {pitch}\n");
        scene(&object(1, "order = \"a\"", &block))
    };
    let storage = MemoryStorage::new();
    put(&storage, "base", &with("1.0", "1.0"))?;
    put(&storage, "ours", &with("2.0", "1.0"))?;
    put(&storage, "theirs", &with("3.0", "4.0"))?;
    let documents = documents(["base", "ours", "theirs"], Some("out"))?;
    let done = merge_documents(&mut Files::of(&storage), &documents, Some(&host()?))?;
    assert_eq!(named(&done), ["field 1 test.unknown gain"]);

    let mut track = Track::open(&read(&storage, "out")?)?;
    let listed = track.listed()?;
    let [row] = listed.conflicts.as_slice() else {
        return Err(format!("one conflict, not {listed:?}").into());
    };
    track.settle(&row.conflict, r#""pick": "theirs""#)?;
    assert_eq!(track.text()?, with("3.0", "4.0"));
    Ok(())
}
