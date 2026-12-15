//! The file of a scene (docs/design/editeur.md, amendment 27): read into a document of the engine
//! (`t3dd_scene`), its objects made the entities of the world of the view, and written back with
//! what the person changed, by the engine's one safe writing of a file
//! (`t3dd_command::persist::replace_files`: a file beside it, synced, renamed over it, its folder
//! synced). All of it off the images, on a thread of its own ([`SceneFiles`]), which keeps the
//! document read: what the editor does not show (blocks it does not know, comments, objects with
//! none of its components) is written back as it was read.
//!
//! An entity is an object of the document by its identity (`editor.identity`); its name is the
//! name of the object (« Box 3 »), its components `editor.position`, `editor.tint`,
//! `editor.kind`, `editor.extent` and `editor.visibility`. What moves (the boxes of the swarm, a
//! tool of measure) is never written. The hierarchy of the objects is kept by the document; the
//! view of the editor shows them all at the root, each where its file places it.
//!
//! This goes when the engine saves and reloads its scenes by its own commands (`scene.save`,
//! `scene.reload`, docs/design/scene.md, lots L6 and L7): the editor then calls them.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use t3dd_base::StableId;
use t3dd_command::persist::{CutPoint, PersistOptions, replace_files};
use t3dd_command::{FileWrite, NativeFiles, PersistSync, StorageCalls, StoragePath, StorageRoot};
use t3dd_ecs::{ComponentKey, ComponentSet, FrozenTypes, TypeRegistry, component_set};
use t3dd_reflect::{Reflect, Reflected, value_as};
use t3dd_scene::document::{
    Document, DocumentKey, DocumentLimits, DocumentRead, DocumentWriter, ObjectSlot, Removed,
    Replaced,
};
use t3dd_scene::format::{ReadReport, RecordReader};
use t3dd_scene::migrate::MigrationRegistry;

use crate::swarm::{
    EntityValues, Extent, GivenNames, Kind, NUMBER_SPACE, Naming, Position, Swarm, Tint, Visibility,
};

/// Fixed (format): the end of the name of a file of a scene (docs/design/scene.md §3.4).
pub(crate) const SCENE_EXTENSION: &str = ".scene.toml";

/// Fixed (name): the thread that reads and writes the files of the scenes, as a profiler lists
/// it.
const SCENE_FILES_THREAD: &str = "scene-files";

/// Fixed (structure): the least count of copies `PersistOptions` holds, unread here: a saving keeps
/// no copy of the version it replaces (`PersistOptions::keeps_copies` off), the rename alone never
/// leaving a file half written; the kept copies and the restoring after a crash are those of the
/// engine's saving (docs/design/scene.md, lot L6).
const BACKUPS_KEPT: u32 = 1;

/// Fixed (structure): the components of an entity a file of a scene holds, [`SCENE_TYPES`].
const SAVED_COMPONENTS: usize = 5;

/// The components of the editor a file of a scene holds, as the engine's format reads them.
static SCENE_TYPES: ComponentSet = component_set!(
    editor: Position,
    Tint,
    Kind,
    Extent,
    Visibility
);

/// Whether `path` names a file of a scene, by the end of its name.
pub(crate) fn is_scene(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.len() > SCENE_EXTENSION.len() && name.ends_with(SCENE_EXTENSION))
}

/// The name of a file of a scene without the end of a scene.
pub(crate) fn scene_stem(name: &str) -> &str {
    name.strip_suffix(SCENE_EXTENSION).unwrap_or(name)
}

/// The name a scene shows for its file at `path`: its file's name without the end of a scene.
pub(crate) fn scene_name(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_default();
    scene_stem(&name).to_owned()
}

/// An entity of the scene as its file holds it: its values and its name in words.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SceneObject {
    pub(crate) values: EntityValues,
    pub(crate) name: String,
}

impl SceneObject {
    /// The entity `values`, named as the editor names it, `given` the names given by a rename.
    pub(crate) fn named(values: EntityValues, given: &[String]) -> Self {
        let mut name = String::new();
        crate::panels::write_name(&mut name, values.naming, given);
        Self { values, name }
    }
}

/// The naming of the words `words` ([`crate::panels::write_name`] read back): a stem and the number after its last space when
/// it is a number and the stem has no number of its own, else the words whole.
fn naming_of(words: &str, names: &mut GivenNames) -> Option<Naming> {
    if let Some((stem, digits)) = words.rsplit_once(NUMBER_SPACE)
        && !stem.is_empty()
        && let Ok(number) = digits.parse::<u32>()
        && number > 0
        && digits.bytes().all(|byte| byte.is_ascii_digit())
    {
        return names.naming(stem).map(|naming| Naming { number, ..naming });
    }
    names.naming(words)
}

/// What a scene read gives: the world made of its entities and the boxes of the swarm, the names
/// given in it, and how many remarks its reading made (blocks kept, fields unknown…).
pub(crate) struct Opened {
    pub(crate) swarm: Swarm,
    pub(crate) names: GivenNames,
    pub(crate) remarks: usize,
}

/// The document of the scene shown, as read, and what reads and writes it: its buffers kept from
/// one reading to the next. Lives on the thread of the files of the scenes.
pub(crate) struct SceneKeeper {
    types: FrozenTypes,
    migrations: MigrationRegistry,
    reader: RecordReader,
    writer: DocumentWriter,
    document: Document,
    /// The objects of the document the world shows: the only ones a saving may take away.
    shown: Vec<StableId>,
    /// The objects a saving keeps, sorted: its room kept from one saving to the next.
    kept: Vec<StableId>,
    replaced: Replaced,
    removed: Removed,
    order: String,
    text: String,
    keys: [ComponentKey; SAVED_COMPONENTS],
}

impl SceneKeeper {
    /// A keeper of no document yet. At the start of its thread: it allocates.
    pub(crate) fn new() -> Result<Self, String> {
        let mut registry = TypeRegistry::new();
        registry.declare(&SCENE_TYPES);
        let types = registry
            .freeze()
            .map_err(|error| format!("the types of a scene: {error:?}"))?;
        let key = |name: &str| {
            types
                .type_by_name(name)
                .map_err(|error| format!("the type {name}: {error:?}"))
        };
        let keys = [
            key(<Position as Reflected>::TYPE_DESC.stable_name)?,
            key(<Tint as Reflected>::TYPE_DESC.stable_name)?,
            key(<Kind as Reflected>::TYPE_DESC.stable_name)?,
            key(<Extent as Reflected>::TYPE_DESC.stable_name)?,
            key(<Visibility as Reflected>::TYPE_DESC.stable_name)?,
        ];
        Ok(Self {
            types,
            migrations: MigrationRegistry::new(),
            reader: RecordReader::new(),
            writer: DocumentWriter::new(),
            document: Document::new(),
            shown: Vec::new(),
            kept: Vec::new(),
            replaced: Replaced::default(),
            removed: Removed::default(),
            order: String::new(),
            text: String::new(),
            keys,
        })
    }

    /// A new document of identity `key`, no object in it: the scene of example, which has no
    /// file until it is saved.
    pub(crate) fn begin(&mut self, key: StableId) {
        self.document = Document::create(DocumentKey(key));
        self.shown.clear();
    }

    /// Reads the file at `path`, `most_bytes` at most, into the document: its objects that hold a
    /// place (`editor.position`), as entities, the names given in them, and the remarks of the
    /// reading. Refused, the document kept as it was, for a file that cannot be read, too large,
    /// or of a format the engine cannot read.
    pub(crate) fn read(
        &mut self,
        path: &Path,
        most_bytes: u64,
    ) -> Result<(Vec<EntityValues>, GivenNames, usize), String> {
        let (backend, file) = local_file(path)?;
        let most = usize::try_from(most_bytes).unwrap_or(usize::MAX);
        let bytes = StorageCalls::immediate(&backend)
            .read_at_most(&file, most)
            .map_err(|error| format!("{}: {}", path.display(), error.cause))?;
        if bytes.len() > most {
            return Err(format!(
                "{}: more than editor.scene_file.most_bytes ({most_bytes}) bytes",
                path.display()
            ));
        }
        let text =
            String::from_utf8(bytes).map_err(|error| format!("{}: {error}", path.display()))?;
        let mut document = Document::new();
        let mut report = ReadReport::new();
        let context = DocumentRead {
            types: &self.types,
            migrations: &self.migrations,
            limits: DocumentLimits::default(),
        };
        document
            .read(&text, &context, &mut self.reader, &mut report)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        self.document = document;
        self.shown.clear();
        let mut names = GivenNames::default();
        let entities: Vec<EntityValues> = self
            .document
            .slots()
            .filter_map(|slot| self.entity_of(slot, &mut names))
            .collect();
        self.shown
            .extend(entities.iter().map(|values| values.identity.id()));
        Ok((entities, names, report.remarks.list().len()))
    }

    /// The entity of the object `slot`, if it holds a place: what it lacks is taken from a box made
    /// by a command; its name read back into `names`.
    fn entity_of(&self, slot: ObjectSlot, names: &mut GivenNames) -> Option<EntityValues> {
        let id = self.document.id(slot)?;
        let read = |key: ComponentKey| self.document.component(slot, key);
        let position = *value_as::<Position>(read(self.keys[0])?)?;
        let mut values = EntityValues::newborn(0, id);
        values.position = position;
        if let Some(tint) = read(self.keys[1]).and_then(value_as::<Tint>) {
            values.tint = *tint;
        }
        if let Some(kind) = read(self.keys[2]).and_then(value_as::<Kind>) {
            values.kind = *kind;
        }
        if let Some(extent) = read(self.keys[3]).and_then(value_as::<Extent>) {
            values.extent = *extent;
        }
        if let Some(visibility) = read(self.keys[4]).and_then(value_as::<Visibility>) {
            values.visibility = *visibility;
        }
        let words = self.document.name(slot).unwrap_or_default();
        if let Some(naming) = naming_of(words, names) {
            values.naming = naming;
        }
        Some(values)
    }

    /// Puts `objects`, the entities of the scene as they stand, into the document: an object the
    /// world showed and no longer holds taken away (with what lies under it), an entity of no
    /// object added at the end of the roots, every one given its name and its components. What
    /// the world does not show is left as it was read.
    pub(crate) fn apply(&mut self, objects: &[SceneObject]) -> Result<(), String> {
        let failed = |error: t3dd_scene::document::DocumentError| format!("{error}");
        self.kept.clear();
        self.kept
            .extend(objects.iter().map(|object| object.values.identity.id()));
        self.kept.sort_unstable();
        for &id in &self.shown {
            if self.kept.binary_search(&id).is_err()
                && let Some(slot) = self.document.find(id)
            {
                self.document
                    .remove_subtree(slot, &self.types, &mut self.removed)
                    .map_err(failed)?;
            }
        }
        let mut last = self.document.children(None).last();
        for object in objects {
            let id = object.values.identity.id();
            let slot = match self.document.find(id) {
                Some(slot) => slot,
                None => {
                    self.order.clear();
                    self.document
                        .order_key_for(None, last, &mut self.order)
                        .map_err(failed)?;
                    let slot = self
                        .document
                        .insert_object(id, None, last, Some(&object.name), &self.order)
                        .map_err(failed)?;
                    last = Some(slot);
                    slot
                }
            };
            if self.document.name(slot) != Some(object.name.as_str()) {
                self.document
                    .set_name(slot, Some(&object.name))
                    .map_err(failed)?;
            }
            let values = &object.values;
            let components: [&dyn Reflect; SAVED_COMPONENTS] = [
                &values.position,
                &values.tint,
                &values.kind,
                &values.extent,
                &values.visibility,
            ];
            for component in components {
                self.document
                    .set_component(slot, &self.types, component, &mut self.replaced)
                    .map_err(failed)?;
            }
        }
        std::mem::swap(&mut self.shown, &mut self.kept);
        Ok(())
    }

    /// The canonical text of the document, as a saving writes it.
    fn text(&mut self) -> Result<&str, String> {
        self.text.clear();
        self.writer
            .write_text(&self.document, &mut self.text)
            .map_err(|error| format!("{error}"))?;
        Ok(&self.text)
    }

    /// Writes the document at `path`, whole or not at all ([`write_whole`]), synced when
    /// `durable`.
    pub(crate) fn write(&mut self, path: &Path, durable: bool) -> Result<(), String> {
        self.text()?;
        write_whole(path, self.text.as_bytes(), durable, None)
    }
}

/// Writes `bytes` in the file at `path` by the engine's one safe writing of a file
/// (`replace_files`, docs/design/commandes.md §3.4.1): into a file beside it, locked and synced,
/// renamed over it, its folder synced (when `durable`); a temporary a writing cut short left
/// beside it is taken away first. Never a file half written: cut anywhere, the file holds what it
/// held, or what is written. `cut` cuts the writing where a test asks.
fn write_whole(
    path: &Path,
    bytes: &[u8],
    durable: bool,
    cut: Option<CutPoint>,
) -> Result<(), String> {
    let (backend, file) = local_file(path)?;
    let options = PersistOptions {
        sync: if durable {
            PersistSync::Full
        } else {
            PersistSync::None
        },
        backups_kept: BACKUPS_KEPT,
        keeps_copies: false,
        cut,
    };
    replace_files(
        &mut StorageCalls::immediate(&backend),
        &[FileWrite { path: &file, bytes }],
        &options,
    )
    .map(drop)
    .map_err(|error| format!("{}: {error}", path.display()))
}

/// The engine's files rooted at the folder of `path`, and the name of its file in them: the one
/// way the scenes are read and written.
fn local_file(path: &Path) -> Result<(NativeFiles, StoragePath), String> {
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .ok_or_else(|| format!("{}: no folder", path.display()))?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("{}: no name", path.display()))?;
    let file = StoragePath::new(StorageRoot::Local, name)
        .ok_or_else(|| format!("{}: not a name of a file", path.display()))?;
    let backend = NativeFiles::new(vec![(StorageRoot::Local, folder.to_path_buf())]);
    Ok((backend, file))
}

/// What the thread of the files of the scenes is asked.
pub(crate) enum Job {
    /// Open the file at `path` (none: the scene of example again, a new document of identity
    /// `key`), `most_bytes` at most, and make its world with `boxes` boxes in its swarm, its steps
    /// numbered at `rate_hz`.
    Open {
        path: Option<PathBuf>,
        key: StableId,
        most_bytes: u64,
        boxes: u64,
        rate_hz: u32,
    },
    /// Write the scene `objects` as it stood at the point `point` of its history into the file
    /// at `path`, synced when `durable`.
    Save {
        path: PathBuf,
        objects: Vec<SceneObject>,
        point: Option<u64>,
        durable: bool,
    },
}

/// What the thread of the files of the scenes answers.
pub(crate) enum Answer {
    /// The scene of `path` opened, or why not.
    Opened(Option<PathBuf>, Result<Box<Opened>, String>),
    /// The scene written at `path`, as it stood at `point`, or why not.
    Saved(PathBuf, Option<u64>, Result<(), String>),
}

/// The thread that reads and writes the files of the scenes, off the images, one job after the
/// other in the order asked; `wake` wakes the loop of the window at each answer. It ends once
/// what it was given is done, when this is let go: a saving asked is never cut.
pub(crate) struct SceneFiles {
    jobs: Option<Sender<Job>>,
    answers: Receiver<Answer>,
    thread: Option<JoinHandle<()>>,
}

impl SceneFiles {
    /// Starts the thread.
    pub(crate) fn start(wake: impl Fn() + Send + 'static) -> std::io::Result<Self> {
        let (jobs, taken) = channel::<Job>();
        let (answer, answers) = channel::<Answer>();
        let thread = std::thread::Builder::new()
            .name(SCENE_FILES_THREAD.to_owned())
            .spawn(move || {
                let mut keeper = SceneKeeper::new();
                while let Ok(job) = taken.recv() {
                    let answered = match keeper.as_mut() {
                        Ok(keeper) => run(keeper, job),
                        Err(why) => refused(job, why.clone()),
                    };
                    if answer.send(answered).is_err() {
                        return;
                    }
                    wake();
                }
            })?;
        Ok(Self {
            jobs: Some(jobs),
            answers,
            thread: Some(thread),
        })
    }

    /// Gives `job` to the thread; whether it took it.
    pub(crate) fn give(&self, job: Job) -> bool {
        self.jobs
            .as_ref()
            .is_some_and(|jobs| jobs.send(job).is_ok())
    }

    /// An answer of the thread, if one came.
    pub(crate) fn take(&self) -> Option<Answer> {
        self.answers.try_recv().ok()
    }
}

impl Drop for SceneFiles {
    /// The thread finishes what it was given, then ends; it is joined: a saving under way when
    /// the editor closes reaches the disk.
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Plays `job` with `keeper`.
fn run(keeper: &mut SceneKeeper, job: Job) -> Answer {
    match job {
        Job::Open {
            path,
            key,
            most_bytes,
            boxes,
            rate_hz,
        } => {
            let read = match &path {
                Some(path) => keeper.read(path, most_bytes),
                None => {
                    keeper.begin(key);
                    Ok((EntityValues::example(), GivenNames::default(), 0))
                }
            };
            let opened = read.and_then(|(entities, names, remarks)| {
                Swarm::carrying(&entities, boxes, Some(rate_hz)).map(|(swarm, _)| {
                    Box::new(Opened {
                        swarm,
                        names,
                        remarks,
                    })
                })
            });
            Answer::Opened(path, opened)
        }
        Job::Save {
            path,
            objects,
            point,
            durable,
        } => {
            let written = keeper
                .apply(&objects)
                .and_then(|()| keeper.write(&path, durable));
            Answer::Saved(path, point, written)
        }
    }
}

/// The answer to `job` when the thread could not make its keeper: `why`.
fn refused(job: Job, why: String) -> Answer {
    match job {
        Job::Open { path, .. } => Answer::Opened(path, Err(why)),
        Job::Save { path, point, .. } => Answer::Saved(path, point, Err(why)),
    }
}

#[cfg(test)]
mod tests;
