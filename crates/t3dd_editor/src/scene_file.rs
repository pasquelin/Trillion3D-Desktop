//! The file of a scene (`009-editeur`): read into a document of the engine
//! (`t3dd_scene`), its objects made the entities of the world of the view, and written back with
//! what the person changed, by the engine's one safe writing of a file
//! (`t3dd_command::persist::replace_file_without_copy`: a file beside it, synced, renamed over it,
//! its folder synced). All of it off the images, on a thread of its own ([`SceneFiles`]), which
//! keeps the document read: what the editor does not show (blocks it does not know, comments,
//! objects with none of its components) is written back as it was read.
//!
//! An entity is an object of the document by its identity (`editor.identity`); its name is the name
//! of the object (« Box 3 »), its components `editor.position`, `editor.tint`, `editor.kind`,
//! `editor.extent`, `editor.visibility`, `editor.rotation` and `editor.scale` (a file of before has
//! none of the last two: not turned, at its size). What moves (the boxes of the swarm, a tool of
//! measure) is never written. The hierarchy of the objects is kept by the document; the view of the
//! editor shows them all at the root, each where its file places it.
//!
//! This goes when the engine saves and reloads its scenes by its own commands (`scene.save`,
//! `scene.reload`, docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md, lots L6 and L7): the editor then calls them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::Instant;

use t3dd_base::{ErrorCode, StableId};
use t3dd_command::persist::{
    NoLockKept, PersistOptions, WrittenFiles, landing_out_of, replace_file_without_copy,
    replace_files,
};
use t3dd_command::{
    CommandError, FileWrite, NativeFiles, PersistSync, StorageBackend, StorageCalls, StoragePath,
    StorageRoot, codes, copies,
};
use t3dd_ecs::{ComponentKey, ComponentSet, FrozenTypes, TypeRegistry, component_set};
use t3dd_reflect::{Reflect, Reflected, value_as};
use t3dd_scene::document::{
    Document, DocumentKey, DocumentLimits, DocumentRead, DocumentWriter, ObjectSlot, Removed,
    Replaced,
};
use t3dd_scene::format::{ReadReport, RecordReader};
use t3dd_scene::migrate::MigrationRegistry;

use crate::history::Point;
use crate::kept_files::Locking;
use crate::rescue::Stamp;
use crate::swarm::{
    BOX_NAME, EntityValues, Extent, GivenNames, Kind, NUMBER_SPACE, Naming, Position, Rotation,
    Scale, Swarm, Tint, Visibility,
};

/// Fixed (format): the end of the name of a file of a scene (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/003-architecture-format-et-migration.md §3.4).
pub(crate) const SCENE_EXTENSION: &str = ".scene.toml";

/// Fixed (name): the thread that reads and writes the files of the scenes, as a profiler lists
/// it.
const SCENE_FILES_THREAD: &str = "scene-files";

/// Fixed (format): the folder, beside a scene, of the copies kept of the versions its savings replace:
/// in the folder of the engine's local files, which a project keeps out of its versions.
const COPIES_FOLDER: &str = ".t3dd/backup";

/// How a saving is written, as the settings say.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Saving {
    /// Waits for the disk (`editor.scene_file.durable`).
    pub(crate) durable: bool,
    /// The copies kept of the versions it replaces; none, no copy (`editor.scene_file.copies_kept`).
    pub(crate) copies: u32,
}

/// What came of the writing of a scene: written, with what the person must know of the version it
/// replaced, if anything; or why it is not written.
pub(crate) type Written = Result<Option<SavedNote>, String>;

/// What the person must know of the version a saving replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SavedNote {
    /// Its copy was asked and could not be kept: why.
    NoCopy(String),
    /// Another program wrote it since the scene was read or saved here: the folder of its copy.
    Others(String),
    /// It is back: this writing put it back in the place of what another had written.
    PutBack,
}

impl SavedNote {
    /// What the log says of it: its heading, then its words.
    pub(crate) fn said(&self) -> (crate::labels::Label, &str) {
        match self {
            Self::NoCopy(why) => (crate::labels::Label::SceneSavedNoCopyLog, why),
            Self::Others(copies) => (crate::labels::Label::SceneSavedOverLog, copies),
            Self::PutBack => (crate::labels::Label::SceneFilePutBackLog, ""),
        }
    }
}

#[cfg(test)]
impl Saving {
    /// Synced, without a copy.
    pub(crate) const DURABLE: Self = Self {
        durable: true,
        copies: 0,
    };
    /// Not synced, without a copy.
    pub(crate) const QUICK: Self = Self {
        durable: false,
        copies: 0,
    };
}

/// Fixed (name): the code of the refusal of a saving into another file whose copy could not be
/// given an identity of its own (the head of its text holds none the editor can replace); the
/// engine's documents will set it (`009-editeur`).
const IDENTITY_NOT_SET: &str = "editor.identity_not_set";

/// Whether `why`, the refusal of a saving, is that of [`within_project`].
pub(crate) fn refused_outside(why: &str) -> bool {
    why.starts_with(crate::command::codes::OUTSIDE_PROJECT.as_str())
}

/// `path` lies in the folder `project` once every link is followed (none: no project, any path),
/// as every write of the engine into a project asks it (`t3dd_command::persist::landing_out_of`);
/// refused (the command's `editor.outside_project`) otherwise, or when the folder of the project
/// cannot be read.
pub(crate) fn within_project(path: &Path, project: Option<&Path>) -> Result<(), String> {
    let Some(project) = project else {
        return Ok(());
    };
    match landing_out_of(path, project) {
        Ok(None) => Ok(()),
        _ => Err(format!(
            "{}: {} lies out of the project",
            crate::command::codes::OUTSIDE_PROJECT.as_str(),
            path.display()
        )),
    }
}

/// Fixed (structure): the components of an entity a file of a scene holds, [`SCENE_TYPES`].
const SAVED_COMPONENTS: usize = 7;

/// The components of the editor a file of a scene holds, as the engine's format reads them.
static SCENE_TYPES: ComponentSet = component_set!(
    editor: Position,
    Tint,
    Kind,
    Extent,
    Visibility,
    Rotation,
    Scale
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
/// given in it, how many remarks its reading made (blocks kept, fields unknown…), and the highest
/// number of a box read, less one: what the boxes made by a command count from (« Box 3 » read,
/// the next is « Box 4 »).
pub(crate) struct Opened {
    pub(crate) swarm: Swarm,
    pub(crate) names: GivenNames,
    pub(crate) remarks: usize,
    pub(crate) made: u32,
}

/// A file of a scene read, not yet the keeper's: its document, the objects it shows, those read
/// without a name and the words the world names them by, its entities, the names given in them,
/// the remarks of the reading and the boxes it counts ([`Opened::made`]).
pub(crate) struct ReadScene {
    document: Document,
    shown: Vec<StableId>,
    unnamed: Vec<(StableId, String)>,
    entities: Vec<EntityValues>,
    names: GivenNames,
    remarks: usize,
    made: u32,
}

/// The document of the scene shown, as read, and what reads and writes it: its buffers kept from
/// one reading to the next. Lives on the thread of the files of the scenes.
pub(crate) struct SceneKeeper {
    types: FrozenTypes,
    migrations: MigrationRegistry,
    reader: RecordReader,
    writer: DocumentWriter,
    /// The document of the scene shown; none before the first opening.
    document: Option<Document>,
    /// The file the document was read from or last written to; none for the scene of example.
    file: Option<PathBuf>,
    /// The files of the scenes opened or saved here, each as this editor left it: one found otherwise
    /// was written by another program. Kept as the document is forgotten, for the scene of a tab.
    left: HashMap<PathBuf, Stamp>,
    /// What each saving replaced, by its number, its file and the group of its copy, oldest first:
    /// what [`Self::put_back`] puts back. As many of a file as its copies kept.
    replaced_by: Vec<(u64, PathBuf, copies::CopyGroup)>,
    /// The group of the copy the last writing kept, not yet known by its saving.
    kept_last: Option<copies::CopyGroup>,
    /// The objects of the document the world shows: the only ones a saving may take away.
    shown: Vec<StableId>,
    /// The objects read without a name, and the words the world names them by, sorted by object:
    /// written without a name while the world names them so.
    unnamed: Vec<(StableId, String)>,
    /// The objects a saving keeps, sorted: its room kept from one saving to the next.
    kept: Vec<StableId>,
    /// The objects of a subtree taken away that a saving keeps, taken out of it first.
    kept_under: Vec<ObjectSlot>,
    /// The objects of a subtree walked.
    walked: Vec<ObjectSlot>,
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
            key(<Rotation as Reflected>::TYPE_DESC.stable_name)?,
            key(<Scale as Reflected>::TYPE_DESC.stable_name)?,
        ];
        Ok(Self {
            types,
            migrations: MigrationRegistry::new(),
            reader: RecordReader::new(),
            writer: DocumentWriter::new(),
            document: None,
            file: None,
            left: HashMap::new(),
            replaced_by: Vec::new(),
            kept_last: None,
            shown: Vec::new(),
            unnamed: Vec::new(),
            kept: Vec::new(),
            kept_under: Vec::new(),
            walked: Vec::new(),
            replaced: Replaced::default(),
            removed: Removed::default(),
            order: String::new(),
            text: String::new(),
            keys,
        })
    }

    /// A new document of identity `key`, no object in it, no file: the scene of example.
    pub(crate) fn begin(&mut self, key: StableId) {
        self.forget();
        self.document = Some(Document::create(DocumentKey(key)));
    }

    /// Forgets the document held, and what was read of it, as before the first opening.
    fn forget(&mut self) {
        (self.document, self.file) = (None, None);
        self.shown.clear();
        self.unnamed.clear();
    }

    /// Reads the file at `path`, `most_bytes` at most, into a document of its own, the keeper's
    /// left as it is ([`Self::adopt`] makes it the keeper's): its objects that hold a place
    /// (`editor.position`), as entities, the names given in them, and the remarks of the reading.
    /// Refused for a file that cannot be read, too large, or of a format the engine cannot read.
    pub(crate) fn read_file(&mut self, path: &Path, most_bytes: u64) -> Result<ReadScene, String> {
        let (backend, file) =
            local_file(path).map_err(|why| format!("{}: {why}", path.display()))?;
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
        self.read_text(&text)
            .map_err(|why| format!("{}: {why}", path.display()))
    }

    /// The file at `path` is as this editor left it, in the state `stamp`: none, it cannot be read.
    fn leaves(&mut self, path: &Path, stamp: Option<Stamp>) {
        match stamp {
            Some(stamp) => self.left.insert(path.to_path_buf(), stamp),
            None => self.left.remove(path),
        };
    }

    /// Reads the rescue copy at `copy` as [`Self::read_file`] reads the file of a scene.
    fn read_rescue(&mut self, copy: &Path, most_bytes: u64) -> Result<ReadScene, String> {
        let text = crate::rescue::text_of(copy, most_bytes)?;
        self.read_text(&text)
            .map_err(|why| format!("{}: {why}", copy.display()))
    }

    /// Reads the text `text` of a scene, as [`Self::read_file`] says.
    fn read_text(&mut self, text: &str) -> Result<ReadScene, String> {
        let (document, remarks) = parse(&self.types, &self.migrations, &mut self.reader, text)?;
        let mut read = ReadScene {
            shown: Vec::new(),
            unnamed: Vec::new(),
            entities: Vec::new(),
            names: GivenNames::default(),
            remarks,
            made: 0,
            document,
        };
        for slot in read.document.slots() {
            let Some(values) = self.entity_of(&read.document, slot, &mut read.names) else {
                continue;
            };
            let id = values.identity.id();
            if read.document.name(slot).is_none() {
                let mut words = String::new();
                crate::panels::write_name(&mut words, values.naming, read.names.all());
                read.unnamed.push((id, words));
            }
            if values.naming.name == BOX_NAME {
                read.made = read.made.max(values.naming.number.saturating_sub(1));
            }
            read.shown.push(id);
            read.entities.push(values);
        }
        read.unnamed.sort_unstable_by_key(|(id, _)| *id);
        Ok(read)
    }

    /// Makes `read`, the scene of `file` (none: a rescue copy of a scene never saved), the keeper's
    /// document (its entities taken already, to make its world): the names given in them, the
    /// remarks of the reading and the boxes it counts.
    pub(crate) fn adopt(
        &mut self,
        read: ReadScene,
        file: Option<&Path>,
    ) -> (GivenNames, usize, u32) {
        self.document = Some(read.document);
        self.file = file.map(Path::to_path_buf);
        self.shown = read.shown;
        self.unnamed = read.unnamed;
        (read.names, read.remarks, read.made)
    }

    /// Reads the file at `path` and makes it the keeper's document, at once.
    #[cfg(test)]
    pub(crate) fn read(
        &mut self,
        path: &Path,
        most_bytes: u64,
    ) -> Result<(Vec<EntityValues>, GivenNames, usize), String> {
        let mut read = self.read_file(path, most_bytes)?;
        let entities = std::mem::take(&mut read.entities);
        let (names, remarks, _) = self.adopt(read, Some(path));
        Ok((entities, names, remarks))
    }

    /// The entity of the object `slot` of `document`, if it holds a place: what it lacks is taken
    /// from a box made by a command; its name read back into `names` (none: a box's).
    fn entity_of(
        &self,
        document: &Document,
        slot: ObjectSlot,
        names: &mut GivenNames,
    ) -> Option<EntityValues> {
        let id = document.id(slot)?;
        let read = |key: ComponentKey| document.component(slot, key);
        let position = *value_as::<Position>(read(self.keys[0])?)?;
        let mut values = EntityValues::newborn(0, id);
        values.position.at = crate::pose::kept_place(position.at);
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
        if let Some(rotation) = read(self.keys[5]).and_then(value_as::<Rotation>) {
            values.rotation.turn = crate::pose::kept_turn(rotation.turn);
        }
        if let Some(scale) = read(self.keys[6]).and_then(value_as::<Scale>) {
            values.scale.by = crate::pose::kept_scale(scale.by);
        }
        if let Some(words) = document.name(slot)
            && let Some(naming) = naming_of(words, names)
        {
            values.naming = naming;
        }
        Some(values)
    }

    /// Puts `objects`, the entities of the scene as they stand, into the document (a new one of
    /// identity `key` when none was opened): an object the world showed and no longer holds taken
    /// away, with what lies under it but the objects the world still shows, taken out of it first
    /// to the end of the roots; an entity of no object added at the end of the roots; every one
    /// given its name (an object read without one keeps none while the world names it as read)
    /// and its components. What the world does not show is left as it was read.
    pub(crate) fn apply(&mut self, objects: &[SceneObject], key: StableId) -> Result<(), String> {
        let failed = |error: t3dd_scene::document::DocumentError| format!("{error}");
        let document = self
            .document
            .get_or_insert_with(|| Document::create(DocumentKey(key)));
        self.kept.clear();
        self.kept
            .extend(objects.iter().map(|object| object.values.identity.id()));
        self.kept.sort_unstable();
        let mut last = document.children(None).last();
        for &id in &self.shown {
            if self.kept.binary_search(&id).is_ok() {
                continue;
            }
            let Some(slot) = document.find(id) else {
                continue;
            };
            // What lies under it that the world still shows is taken out of it first.
            self.kept_under.clear();
            self.walked.clear();
            self.walked.extend(document.children(Some(slot)));
            while let Some(under) = self.walked.pop() {
                let still = document
                    .id(under)
                    .is_some_and(|known| self.kept.binary_search(&known).is_ok());
                if still {
                    self.kept_under.push(under);
                } else {
                    self.walked.extend(document.children(Some(under)));
                }
            }
            for &under in &self.kept_under {
                self.order.clear();
                document
                    .order_key_for(None, last, &mut self.order)
                    .map_err(failed)?;
                document
                    .move_object(under, None, last, &self.order)
                    .map_err(failed)?;
                last = Some(under);
            }
            if last == Some(slot) {
                last = document.children(None).filter(|root| *root != slot).last();
            }
            document
                .remove_subtree(slot, &self.types, &mut self.removed)
                .map_err(failed)?;
        }
        for object in objects {
            let id = object.values.identity.id();
            let slot = match document.find(id) {
                Some(slot) => slot,
                None => {
                    self.order.clear();
                    document
                        .order_key_for(None, last, &mut self.order)
                        .map_err(failed)?;
                    let slot = document
                        .insert_object(id, None, last, Some(&object.name), &self.order)
                        .map_err(failed)?;
                    last = Some(slot);
                    slot
                }
            };
            let named_as_read = document.name(slot).is_none()
                && self
                    .unnamed
                    .binary_search_by_key(&id, |(known, _)| *known)
                    .is_ok_and(|at| self.unnamed[at].1 == object.name);
            if !named_as_read && document.name(slot) != Some(object.name.as_str()) {
                document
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
                &values.rotation,
                &values.scale,
            ];
            for component in components {
                document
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
        let Some(document) = self.document.as_ref() else {
            return Err("no scene opened".to_owned());
        };
        self.writer
            .write_text(document, &mut self.text)
            .map_err(|error| format!("{error}"))?;
        Ok(&self.text)
    }

    /// Writes the document at `path`, whole or not at all ([`write_scene`]), as `saving` says;
    /// `path` is its file from then on. Written into another file than the one it
    /// came from, it is a copy: given the identity `key` (the file it came from keeps its own),
    /// and read back as such.
    pub(crate) fn write(&mut self, path: &Path, saving: Saving, key: StableId) -> Written {
        self.text()?;
        let copy = self.file.as_deref().is_some_and(|file| file != path);
        let rekeyed = if copy { Some(self.rekey(key)?) } else { None };
        // Told from what the person was shown: the file read again for a tab that comes back is not.
        let others = Stamp::of(path)
            .zip(self.left.get(path))
            .is_some_and(|(there, left)| there != *left);
        let (note, group) = write_scene(path, self.text.as_bytes(), saving, others)?;
        self.kept_last = group;
        self.leaves(path, Stamp::of(path));
        // Written: only now is the copy the document of the scene, and `path` its file.
        if let Some(document) = rekeyed {
            self.document = Some(document);
        }
        self.file = Some(path.to_path_buf());
        Ok(note)
    }

    /// The saving `save` wrote the file at `path`: the copy its writing kept is known by it. How
    /// many of that file are; none without a copy.
    fn saved_by(&mut self, save: u64, path: &Path, saving: Saving) -> Option<usize> {
        let group = self.kept_last.take()?;
        let most = usize::try_from(saving.copies.max(1)).unwrap_or(usize::MAX);
        self.replaced_by.push((save, path.to_path_buf(), group));
        keep_last(&mut self.replaced_by, most, |(_, of, _)| of == path);
        Some(most)
    }

    /// Writes again at `path` the version the saving `save` replaced there; what it takes the place of
    /// is always kept as a copy. The document held stays: the scene shown is not read again.
    fn put_back(&mut self, path: &Path, save: u64, saving: Saving) -> Written {
        let failed = |why: &dyn std::fmt::Display| format!("{}: {why}", path.display());
        let group = self
            .replaced_by
            .iter()
            .rfind(|(by, of, _)| *by == save && of == path)
            .map(|(_, _, group)| group)
            .ok_or_else(|| failed(&"the version replaced is not known any more"))?;
        let (backend, file) = files_with_copies(path).map_err(|why| failed(&why))?;
        let mut storage = StorageCalls::immediate(&backend);
        let held = copies::copies_of_group(&mut storage, group, Some(&file))
            .map_err(|error| failed(&error))?;
        let copy = held
            .copies
            .first()
            .ok_or_else(|| failed(&"the copy of the version replaced is gone"))?;
        let bytes = storage
            .read(&copy.copy)
            .map_err(|error| failed(&error.cause))?;
        let saving = Saving {
            copies: saving.copies.max(1),
            ..saving
        };
        self.kept_last = write_keeping(path, &bytes, saving).map_err(|(_, why)| why)?;
        self.leaves(path, Stamp::of(path));
        Ok(Some(SavedNote::PutBack))
    }

    /// Gives the text written the identity `key` in its head, and reads it back: the document of
    /// the copy, which becomes the keeper's once written. Refused ([`IDENTITY_NOT_SET`]) when the
    /// copy read back does not hold `key`: its head was not written as the editor writes it.
    fn rekey(&mut self, key: StableId) -> Result<Document, String> {
        let old = self
            .document
            .as_ref()
            .and_then(Document::key)
            .map(|known| format!("id = \"{}\"", known.0));
        let head_end = self.text.find("\n[").unwrap_or(self.text.len());
        let line = format!("id = \"{key}\"");
        match old {
            Some(old) => {
                if let Some(at) = self.text[..head_end].find(&old) {
                    self.text.replace_range(at..at + old.len(), &line);
                }
            }
            // A head without an identity (a file another tool wrote): it is given one, after the
            // line of its format when it has one, else first.
            None => {
                let at = self.text[..head_end]
                    .match_indices("format")
                    .find(|(at, _)| *at == 0 || self.text.as_bytes()[at - 1] == b'\n')
                    .and_then(|(at, _)| self.text[at..].find('\n').map(|end| at + end + 1))
                    .unwrap_or(0);
                self.text.insert_str(at, &format!("{line}\n"));
            }
        }
        let (document, _) = parse(&self.types, &self.migrations, &mut self.reader, &self.text)?;
        if document.key() != Some(DocumentKey(key)) {
            return Err(format!(
                "{IDENTITY_NOT_SET}: the copy could not be given an identity of its own"
            ));
        }
        Ok(document)
    }

    /// A keeper with no document (none before a first opening, or after the thread of the files
    /// was started again) reads first the file the scene was opened from (`opened_from`), when
    /// it has one: a saving never writes a scene from what the editor shows alone, its blocks
    /// unknown lost. Refused when that file cannot be read.
    fn recover(&mut self, opened_from: Option<&(PathBuf, u64)>) -> Result<(), String> {
        if self.document.is_some() {
            return Ok(());
        }
        if let Some((file, most_bytes)) = opened_from {
            let read = self.read_file(file, *most_bytes)?;
            self.adopt(read, Some(file));
        }
        Ok(())
    }

    /// [`Self::recover`], for a saving. A file taken away from its folder, which is still there, holds
    /// nothing to lose: the scene is saved from what the editor shows. Refused, the person could save
    /// her work nowhere, not even under another name.
    fn recover_to_save(&mut self, opened_from: Option<&(PathBuf, u64)>) -> Result<(), String> {
        match self.recover(opened_from) {
            Err(_) if opened_from.is_some_and(|(file, _)| is_taken_away(file)) => Ok(()),
            recovered => recovered,
        }
    }

    /// Writes the rescue copy `ask`: the document held, or read first from the copy restored or
    /// from the file of the scene, with the entities put into it. A file that can no longer be
    /// read holds back no copy: it is then made of what the editor shows alone, and why is
    /// answered. Written at a file of its own, the copy restored is removed.
    fn rescue(&mut self, ask: RescueJob) -> Rescued {
        if !ask.apart {
            return self.rescue_held(ask);
        }
        // Of a scene the window does not show: the document held is not its own, and comes back.
        let held = (self.document.take(), self.file.take());
        let shown = std::mem::take(&mut self.shown);
        let unnamed = std::mem::take(&mut self.unnamed);
        let rescued = self.rescue_held(ask);
        (self.document, self.file) = held;
        (self.shown, self.unnamed) = (shown, unnamed);
        rescued
    }

    /// [`Self::rescue`], of the scene whose document is held, or of none.
    fn rescue_held(&mut self, ask: RescueJob) -> Rescued {
        // Whether the document holds all the copy restored held: kept since its restoring, or read
        // from it now.
        let mut holds_restored = ask.restored.is_some() && self.document.is_some();
        let mut told = None;
        let recovered = match (&ask.restored, &ask.opened_from) {
            (Some(from), opened_from) if self.document.is_none() => {
                match self.read_rescue(&from.copy, from.most_bytes) {
                    Ok(read) => {
                        self.adopt(read, ask.file.as_deref());
                        holds_restored = true;
                        Ok(())
                    }
                    // Gone or unread (on a disk that keeps no lock, another editor that restored
                    // it too may have removed it): the file of the scene keeps what is not shown.
                    Err(why) => match opened_from {
                        Some(_) => {
                            // One gone has done its work; one still there is told.
                            if !matches!(from.copy.try_exists(), Ok(false)) {
                                told = Some(RestoredEnd::Unread(why));
                            }
                            self.recover(opened_from.as_ref())
                        }
                        None => Err(why),
                    },
                }
            }
            (_, opened_from) => self.recover(opened_from.as_ref()),
        };
        let objects: Vec<SceneObject> = ask
            .values
            .into_iter()
            .map(|values| SceneObject::named(values, &ask.given))
            .collect();
        let mut held = None;
        let written = self.apply(&objects, ask.key).and_then(|()| {
            let of = (ask.project.as_path(), ask.file.as_deref());
            let text = self.text()?;
            let Some(bounds) = ask.hold else {
                return crate::rescue::write(&ask.copy, of, text);
            };
            let (locking, offer) = crate::rescue::write_held(&ask.copy, of, text, bounds)?;
            held = Some(Box::new(offer));
            Ok(locking)
        });
        // A copy restored without its lock is never written over (`crate::rescue::target`): the new one,
        // written whole from it, holds all it held, and it goes, never offered again with older
        // work; a new copy partial, or not made from it, keeps it.
        // `holds_restored` implies `recovered` is whole: a document held, or the copy read. One
        // another editor wrote since it was restored holds work of its own: it stays, and is told.
        if written.is_ok()
            && holds_restored
            && let Some(from) = &ask.restored
            && from.copy != ask.copy
            && let Err(why) = crate::rescue::remove_as_read(&from.copy, &from.mark)
        {
            told = Some(RestoredEnd::NotRemoved(why));
        }
        // Made without the file of the scene, the document lacks what the editor does not show: kept,
        // the next saving would write it over that file, readable again.
        if recovered.is_err() {
            self.forget();
        }
        Rescued {
            copy: ask.copy,
            partial: recovered.err(),
            written,
            restored: told,
            held,
        }
    }
}

/// Whether nothing is at `file` any more, not even a link whose target is away, while its folder is
/// there: a disk away takes the folder too.
fn is_taken_away(file: &Path) -> bool {
    std::fs::symlink_metadata(file).is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
        && file.parent().is_some_and(Path::is_dir)
}

/// The document `text` holds, read with the types `types` and the migrations `migrations`, and
/// how many remarks its reading made; refused with what the reader of the format says.
fn parse(
    types: &FrozenTypes,
    migrations: &MigrationRegistry,
    reader: &mut RecordReader,
    text: &str,
) -> Result<(Document, usize), String> {
    let mut document = Document::new();
    let mut report = ReadReport::new();
    let context = DocumentRead {
        types,
        migrations,
        limits: t3dd_scene::save::SaveLimits::default().reading(DocumentLimits::default()),
    };
    document
        .read(text, &context, reader, &mut report)
        .map_err(|error| format!("{error}"))?;
    Ok((document, report.remarks.list().len()))
}

/// Writes `bytes` in the file at `path` by the engine's one safe writing of a file
/// (`replace_file_without_copy`): into a file beside it, locked and synced, renamed over it, its
/// folder synced (when `durable`); a folder missing is made, and synced, when `durable`, too. A
/// temporary a writing cut short left beside it is taken away first. Never a file half written:
/// cut anywhere, the file holds what it held, or what is written. A disk that keeps no lock
/// refuses it ([`NoLockKept::Refused`]): a scene may be shared with another writer (the rule
/// "Disque sans verrou" of
/// `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md`).
pub(crate) fn write_whole(path: &Path, bytes: &[u8], durable: bool) -> Result<(), String> {
    write_with(path, bytes, &persist_options(durable))
}

/// Writes `bytes` as the scene at `path`, as `saving` says: [`write_whole`], or, with copies kept,
/// the engine's writing that keeps the versions replaced (`replace_files`), in [`COPIES_FOLDER`]
/// beside the scene. A copy that cannot be kept (its folder refused, its disk full) never holds the
/// work of the person back: the scene is written without it, and why is given. A scene another
/// process writes at that moment is refused.
///
/// The version replaced is the work of another program (`others`): it always has its copy, whatever
/// the copies asked, and is never written over without it.
fn write_scene(
    path: &Path,
    bytes: &[u8],
    saving: Saving,
    others: bool,
) -> Result<(Option<SavedNote>, Option<copies::CopyGroup>), String> {
    let saving = Saving {
        copies: saving.copies.max(u32::from(others)),
        ..saving
    };
    let not_kept = if saving.copies == 0 {
        None
    } else {
        match write_keeping(path, bytes, saving) {
            Ok(group) if others => {
                let copies = path.with_file_name(COPIES_FOLDER);
                let note = SavedNote::Others(copies.display().to_string());
                return Ok((Some(note), group));
            }
            Ok(group) => return Ok((None, group)),
            Err((code, why)) if others || code == codes::BUSY => return Err(why),
            Err((_, why)) => Some(SavedNote::NoCopy(why)),
        }
    };
    write_whole(path, bytes, saving.durable).map(|()| (not_kept, None))
}

/// The files rooted at the folder of the scene at `path`, its copies in [`COPIES_FOLDER`], and its
/// file in them; why there is none, without `path`.
fn files_with_copies(path: &Path) -> Result<(NativeFiles, StoragePath), &'static str> {
    let (folder, file) = placed(path)?;
    let backend = NativeFiles::new(vec![
        (StorageRoot::Local, folder.to_path_buf()),
        (StorageRoot::Backup, folder.join(COPIES_FOLDER)),
    ]);
    Ok((backend, file))
}

/// Takes from `list`, oldest first, what `of` names past the `most` last of it.
pub(crate) fn keep_last<T>(list: &mut Vec<T>, most: usize, of: impl Fn(&T) -> bool) {
    let held = list.iter().filter(|one| of(one)).count();
    let mut past = held.saturating_sub(most);
    list.retain(|one| {
        let goes = past > 0 && of(one);
        past -= usize::from(goes);
        !goes
    });
}

/// Writes `bytes` as the scene at `path`, the version replaced kept in [`COPIES_FOLDER`]: the group of
/// its copy, if there was one; else the code of the refusal, and why. Its locks are let go as it
/// returns.
fn write_keeping(
    path: &Path,
    bytes: &[u8],
    saving: Saving,
) -> Result<Option<copies::CopyGroup>, (ErrorCode, String)> {
    let failed = |why: &dyn std::fmt::Display| format!("{}: {why}", path.display());
    let (backend, file) =
        files_with_copies(path).map_err(|why| (codes::INVALID_ARGUMENTS, failed(&why)))?;
    let options = PersistOptions {
        backups_kept: saving.copies,
        keeps_copies: true,
        ..persist_options(saving.durable)
    };
    replace_files(
        &mut StorageCalls::immediate(&backend),
        &[FileWrite { path: &file, bytes }],
        &options,
    )
    .map(|written| written.group)
    .map_err(|error| (error.code(), failed(&error)))
}

/// How the editor writes a file: synced when `durable`, no copy of the version it replaces.
pub(crate) fn persist_options(durable: bool) -> PersistOptions {
    PersistOptions {
        sync: if durable {
            PersistSync::Full
        } else {
            PersistSync::None
        },
        // Read only by a writing that keeps copies.
        backups_kept: 1,
        keeps_copies: false,
        cut: None,
    }
}

/// Writes `bytes` in the file at `path` as a scene, as `options` say.
fn write_with(path: &Path, bytes: &[u8], options: &PersistOptions) -> Result<(), String> {
    let (backend, file) = local_file(path).map_err(|why| format!("{}: {why}", path.display()))?;
    write_on(&backend, &file, bytes, options, NoLockKept::Refused)
        .map(drop)
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// Writes `bytes` in the file `file` of the files `backend` by the engine's one safe writing of a
/// file without copy, as `options` say; on a disk that keeps no lock, as `no_lock` says: a scene is
/// refused, a file of one writer written anyway (`crate::kept_files::write_alone`). The one
/// writing of every file the editor writes whole; what it did.
pub(crate) fn write_on(
    backend: &dyn StorageBackend,
    file: &StoragePath,
    bytes: &[u8],
    options: &PersistOptions,
    no_lock: NoLockKept,
) -> Result<WrittenFiles, CommandError> {
    replace_file_without_copy(
        &mut StorageCalls::immediate(backend),
        &FileWrite { path: file, bytes },
        options,
        no_lock,
    )
}

/// The engine's files rooted at the folder of `path`, and the name of its file in them: the one
/// way the scenes and the files of the preferences are read and written. Why there is none, without
/// `path`, which its caller tells with the cause.
pub(crate) fn local_file(path: &Path) -> Result<(NativeFiles, StoragePath), &'static str> {
    let (folder, file) = placed(path)?;
    let backend = NativeFiles::new(vec![(StorageRoot::Local, folder.to_path_buf())]);
    Ok((backend, file))
}

/// The folder of `path`, and its file in the files rooted there; why there is none, without `path`.
fn placed(path: &Path) -> Result<(&Path, StoragePath), &'static str> {
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .ok_or("no folder")?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("no name")?;
    let file = StoragePath::new(StorageRoot::Local, name).ok_or("not a name of a file")?;
    Ok((folder, file))
}

/// What the thread of the files of the scenes is asked.
pub(crate) enum Job {
    /// Open the file at `path` (none: the scene of example again, a new document of identity
    /// `key`), `most_bytes` at most, and make its world with `boxes` boxes in its swarm, its steps
    /// numbered at `rate_hz`; `forgetting`, an opening that forgets the changes of the scene.
    Open {
        path: Option<PathBuf>,
        key: StableId,
        most_bytes: u64,
        boxes: u64,
        rate_hz: u32,
        forgetting: bool,
        /// The folder of the project the file must lie in, its links followed; none: any path.
        project: Option<PathBuf>,
        /// The rescue copy read in place of the file, which stays the scene's; none: the file.
        rescue: Option<PathBuf>,
    },
    /// Write the saving `id`: the entities `values` named with the names `given`, as they stood at
    /// the point `point` of the history, into the file at `path`, as `saving` says; `key`, the
    /// identity of a document made for it, or of a copy into another file.
    Save {
        id: u64,
        path: PathBuf,
        values: Vec<EntityValues>,
        given: Vec<String>,
        point: Point,
        /// The saving whose version replaced is put back, in place of a writing of the scene
        /// (`values`, `given` and `key` say nothing then); none, a saving.
        back: Option<u64>,
        saving: Saving,
        key: StableId,
        /// The file the scene was opened from, and the most bytes it is read with: read first by
        /// a keeper that holds no document (its thread started again), so that what the editor
        /// does not show is never lost.
        opened_from: Option<(PathBuf, u64)>,
        /// The folder of the project the file must lie in, its links followed; none: any path.
        project: Option<PathBuf>,
    },
    /// Forget the document held, that of a scene read and never shown: the next saving reads its
    /// file first (`opened_from`). Nothing is answered.
    Forget,
    /// Write the rescue copy of a scene: while the person works, or as the editor ends.
    Rescue(Box<RescueJob>),
    /// Find, remove or let go of a rescue copy: no keeper is needed.
    RescueCopy(CopyJob),
}

/// A job on the rescue copies that needs no keeper: done the same way whether the thread made
/// its keeper or not.
pub(crate) enum CopyJob {
    /// Look for a rescue copy of the project `project` in `folder`, within `bounds`.
    Find {
        folder: PathBuf,
        project: PathBuf,
        bounds: crate::rescue::Bounds,
    },
    /// Remove a rescue copy restored and saved, or refused.
    Remove(Box<crate::rescue::Offer>),
    /// Let a rescue copy go, kept for another editor: its lock is a file too. Nothing is answered.
    Release(Box<crate::rescue::Offer>),
}

impl CopyJob {
    /// The search for a rescue copy of `project` in `folder`; none when the person does not want one
    /// offered (`editor.scene_file.rescue_offered`): the copies stay where they are.
    pub(crate) fn find(
        offered: bool,
        (folder, project): (PathBuf, PathBuf),
        bounds: crate::rescue::Bounds,
    ) -> Option<Self> {
        offered.then_some(Self::Find {
            folder,
            project,
            bounds,
        })
    }

    /// Plays the job; none for a job that is not answered.
    fn answer(self) -> Option<Answer> {
        match self {
            Self::Find {
                folder,
                project,
                bounds,
            } => {
                let found = crate::rescue::find(&folder, &project, bounds);
                Some(Answer::RescueFound(Box::new(found)))
            }
            Self::Remove(offer) => Some(Answer::RescueRemoved(offer.remove())),
            Self::Release(offer) => {
                drop(offer);
                None
            }
        }
    }
}

/// A rescue copy to write: where, the entities of the scene and the names given, the identity of a
/// document made for it, its project, the file of the scene and what the document is read from.
pub(crate) struct RescueJob {
    pub(crate) copy: PathBuf,
    pub(crate) values: Vec<EntityValues>,
    pub(crate) given: Vec<String>,
    pub(crate) key: StableId,
    pub(crate) project: PathBuf,
    pub(crate) file: Option<PathBuf>,
    /// The file the document is read from, and the most bytes it is read with: not `file`, when the
    /// saving that names it did not finish.
    pub(crate) opened_from: Option<(PathBuf, u64)>,
    /// The copy the scene was restored from, read in place of that file.
    pub(crate) restored: Option<RestoredFrom>,
    /// Whether it is of a scene the window does not show: made apart from the document held, which
    /// stays.
    pub(crate) apart: bool,
    /// The bounds of the taking of its lock, for a copy this editor does not hold yet and keeps
    /// while it lives; none, the copy is left to the next launch.
    pub(crate) hold: Option<crate::rescue::Bounds>,
}

/// The copy a scene was restored from: its file, the most bytes of scene it is read with, and what
/// it held then.
pub(crate) struct RestoredFrom {
    pub(crate) copy: PathBuf,
    pub(crate) most_bytes: u64,
    pub(crate) mark: crate::rescue::Mark,
}

/// What is to be told of the copy a scene was restored from, once a new one is asked.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RestoredEnd {
    /// It is still there and does not read, and why: the new copy is made from the file of the
    /// scene.
    Unread(String),
    /// The new copy holds all it held, and it is not removed: why.
    NotRemoved(String),
}

/// What came of a rescue copy: its file, why it lacks what the editor does not show, if it does,
/// how it is written, or why not, and what is to be told of the one the scene was restored from.
#[derive(Debug)]
pub(crate) struct Rescued {
    pub(crate) copy: PathBuf,
    pub(crate) partial: Option<String>,
    pub(crate) written: Result<Locking, String>,
    pub(crate) restored: Option<RestoredEnd>,
    /// The copy written, held by this editor, when that was asked.
    pub(crate) held: Option<Box<crate::rescue::Offer>>,
}

impl Rescued {
    /// The copy `copy` not written, and why.
    pub(crate) fn not_written(copy: PathBuf, why: String) -> Self {
        Self {
            copy,
            partial: None,
            written: Err(why),
            restored: None,
            held: None,
        }
    }
}

impl Job {
    /// The number of the saving this job writes and its file; none for another job.
    pub(crate) fn saving(&self) -> Option<(u64, &Path)> {
        match self {
            Self::Save { id, path, .. } => Some((*id, path)),
            _ => None,
        }
    }

    /// Whether the end of the thread waits for this job once it is begun: a saving, or a rescue
    /// copy, the first of a scene or not: one that ends later would bring back a copy removed, or
    /// take the place of the last one.
    fn waited_for(&self) -> bool {
        matches!(self, Self::Save { .. } | Self::Rescue(_))
    }

    /// The file this job opens (none: the scene of example), and whether the opening forgets the
    /// changes of the scene; none for another job.
    pub(crate) fn opening(&self) -> Option<(Option<PathBuf>, bool)> {
        match self {
            Self::Open {
                path, forgetting, ..
            } => Some((path.clone(), *forgetting)),
            _ => None,
        }
    }

    /// The file the keeper of a new thread reads before this saving (`opened_from`); an opening
    /// reads its own.
    pub(crate) fn reads_first(&mut self, file: Option<(PathBuf, u64)>) {
        if let Self::Save { opened_from, .. } = self {
            *opened_from = file;
        }
    }
}

/// What the thread of the files of the scenes answers.
pub(crate) enum Answer {
    /// The scene of `path` opened, or why not; whether the opening forgot the changes.
    Opened {
        path: Option<PathBuf>,
        forgetting: bool,
        /// Whether it was read from its rescue copy: no file holds it as it stands.
        rescued: bool,
        opened: Result<Box<Opened>, String>,
    },
    /// The saving `id` written at `path`, as the scene stood at `point`, or why not.
    Saved {
        id: u64,
        path: PathBuf,
        point: Point,
        written: Written,
        /// How many of the versions its savings replaced the file keeps, this one's among them;
        /// none when this writing kept no copy.
        kept: Option<usize>,
    },
    /// What came of the rescue copy asked.
    Rescued(Rescued),
    /// What the search for a rescue copy found.
    RescueFound(Box<crate::rescue::Found>),
    /// Whether a rescue copy is removed, else why not.
    RescueRemoved(Result<(), String>),
}

/// The thread that reads and writes the files of the scenes, off the images, one job after the
/// other in the order asked; `wake` wakes the loop of the window at each answer. When this is let
/// go, it does the savings it was given, then ends: a saving asked is never cut; an opening that
/// is not begun yet is given up, since no window reads its answer.
pub(crate) struct SceneFiles {
    jobs: Option<Sender<Job>>,
    answers: Receiver<Answer>,
    thread: Option<JoinHandle<()>>,
    /// What the thread and the window share: whether the window let go of it, and the savings
    /// given and not yet written.
    shared: Arc<FilesShared>,
}

/// What the thread of the files and the window share.
#[derive(Debug, Default)]
struct FilesShared {
    /// Raised when the window lets go of the thread: an opening not begun is given up.
    closing: AtomicBool,
    /// The savings given to the thread and not yet written, and the rescue copies written while the
    /// person works ([`Job::waited_for`]): the close waits for them alone.
    savings: AtomicUsize,
}

impl SceneFiles {
    /// Starts the thread.
    pub(crate) fn start(wake: impl Fn() + Send + 'static) -> std::io::Result<Self> {
        let (jobs, taken) = channel::<Job>();
        let (answer, answers) = channel::<Answer>();
        let shared = Arc::new(FilesShared::default());
        let ends = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name(SCENE_FILES_THREAD.to_owned())
            .spawn(move || {
                // The loop woken by a panic, after the way of the answers is let go (dropped in
                // the reverse order): it reads the end of the thread ([`SceneFiles::take`]).
                let _woken = WakeOnPanic(&wake);
                let answer = answer;
                let mut keeper = SceneKeeper::new();
                while let Ok(job) = taken.recv() {
                    let waited = job.waited_for();
                    // The window gone: an opening is read by nobody, nor a copy not begun; a saving
                    // still reaches the disk.
                    if job.saving().is_none() && ends.closing.load(Ordering::SeqCst) {
                        if waited {
                            ends.savings.fetch_sub(1, Ordering::SeqCst);
                        }
                        continue;
                    }
                    let answered = match keeper.as_mut() {
                        Ok(keeper) => run(keeper, job),
                        Err(why) => refused(job, why.clone()),
                    };
                    let Some(answered) = answered else {
                        continue;
                    };
                    // A window gone reads no answer: the savings after it are written all the same.
                    let read = answer.send(answered).is_ok();
                    // Counted down once its answer is given: none left, the close reads them all.
                    if waited {
                        ends.savings.fetch_sub(1, Ordering::SeqCst);
                    }
                    if read {
                        wake();
                    }
                }
            })?;
        Ok(Self {
            jobs: Some(jobs),
            answers,
            thread: Some(thread),
            shared,
        })
    }

    /// Gives `job` to the thread; given back when the thread is gone (a panic), so that it may
    /// be given to another.
    pub(crate) fn give(&self, job: Job) -> Result<(), Box<Job>> {
        let Some(jobs) = self.jobs.as_ref() else {
            return Err(Box::new(job));
        };
        let waited = job.waited_for();
        // Counted before it is given: the thread counts it down once written.
        if waited {
            self.shared.savings.fetch_add(1, Ordering::SeqCst);
        }
        jobs.send(job).map_err(|refused| {
            if waited {
                self.shared.savings.fetch_sub(1, Ordering::SeqCst);
            }
            Box::new(refused.0)
        })
    }

    /// An answer of the thread, if one came; `Err` once the thread ended on a panic and every
    /// answer it gave is read (it ends otherwise only when this is let go).
    pub(crate) fn take(&self) -> Option<Result<Answer, ()>> {
        crate::answering::answer_of(&self.answers)
    }

    /// Lets go of the thread, once the savings it was given are written or refused, at `until` at
    /// the latest, or at once when the close waits for none (no `until`): the answers it gave, in
    /// their order. A saving given and not answered is lost (a panic), or not waited for. The
    /// thread is never joined: a disk that answers no more would hold it, and the close, for ever.
    pub(crate) fn end(mut self, until: Option<Instant>) -> Vec<Answer> {
        self.shared.closing.store(true, Ordering::SeqCst);
        self.jobs = None;
        let mut answers = Vec::new();
        if let Some(until) = until {
            while self.shared.savings.load(Ordering::SeqCst) > 0 {
                // None: the thread ended, or the wait is over.
                let Some(answer) = self.wait(until) else {
                    break;
                };
                answers.push(answer);
            }
        }
        answers.extend(self.answers.try_iter());
        self.thread = None;
        answers
    }

    /// Lets go of the thread once every job it was given is done, at `until` at the latest: its
    /// answers, in their order. Never joined, as [`Self::end`].
    pub(crate) fn done(mut self, until: Instant) -> Vec<Answer> {
        self.jobs = None;
        let mut answers = Vec::new();
        // None: the thread ended, or the wait is over.
        while let Some(answer) = self.wait(until) {
            answers.push(answer);
        }
        self.thread = None;
        answers
    }

    /// The next answer of the thread, waited for until `until`; none past it, or once the thread
    /// ended.
    fn wait(&self, until: Instant) -> Option<Answer> {
        let left = until.saturating_duration_since(Instant::now());
        self.answers.recv_timeout(left).ok()
    }

    /// The thread writes the savings it was given, gives up the openings not begun, then ends.
    /// It is joined while a saving waits or is under way, so that it reaches the disk; else it is
    /// let go: a reading of a large scene under way never holds the close. The close of the editor
    /// goes by [`Self::end`], which waits no longer than it may.
    fn let_go(&mut self) {
        self.shared.closing.store(true, Ordering::SeqCst);
        self.jobs = None;
        let thread = self.thread.take();
        if self.shared.savings.load(Ordering::SeqCst) > 0
            && let Some(thread) = thread
        {
            let _ = thread.join();
        }
    }

    /// Whether the thread ended, the way of its jobs gone.
    #[cfg(test)]
    pub(crate) fn ended(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

/// Wakes the loop with its `wake` as the thread of the files ends on a panic, never at its end
/// otherwise: the loop reads that end at once, never at its next wake.
struct WakeOnPanic<'w, W: Fn()>(&'w W);

impl<W: Fn()> Drop for WakeOnPanic<'_, W> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            (self.0)();
        }
    }
}

impl Drop for SceneFiles {
    fn drop(&mut self) {
        self.let_go();
    }
}

/// Plays `job` with `keeper`. A scene opened becomes the keeper's only once its world is made:
/// an opening that fails leaves the document of the scene shown as it was. None for a job that is
/// not answered.
fn run(keeper: &mut SceneKeeper, job: Job) -> Option<Answer> {
    Some(match job {
        Job::Forget => {
            keeper.forget();
            return None;
        }
        Job::Open {
            path,
            key,
            most_bytes,
            boxes,
            rate_hz,
            forgetting,
            project,
            rescue,
        } => {
            let rescued = rescue.is_some();
            // Before the reading: what another program writes meanwhile is not taken for read.
            let stamp = path.as_deref().and_then(Stamp::of);
            let read = match (&rescue, &path) {
                (Some(copy), _) => Some(keeper.read_rescue(copy, most_bytes)),
                (None, Some(file)) => Some(
                    within_project(file, project.as_deref())
                        .and_then(|()| keeper.read_file(file, most_bytes)),
                ),
                (None, None) => None,
            };
            let opened = match read {
                Some(read) => read.and_then(|mut read| {
                    let entities = std::mem::take(&mut read.entities);
                    let (swarm, _) = Swarm::carrying(&entities, boxes, Some(rate_hz))?;
                    let (names, remarks, made) = keeper.adopt(read, path.as_deref());
                    if let Some(file) = &path {
                        keeper.leaves(file, stamp);
                    }
                    Ok(Box::new(Opened {
                        swarm,
                        names,
                        remarks,
                        made,
                    }))
                }),
                None => Swarm::carrying(&EntityValues::example(), boxes, Some(rate_hz)).map(
                    |(swarm, _)| {
                        keeper.begin(key);
                        Box::new(Opened {
                            swarm,
                            names: GivenNames::default(),
                            remarks: 0,
                            made: 0,
                        })
                    },
                ),
            };
            Answer::Opened {
                path,
                forgetting,
                rescued,
                opened,
            }
        }
        Job::Save {
            id,
            path,
            values,
            given,
            point,
            back,
            saving,
            key,
            opened_from,
            project,
        } => {
            let objects: Vec<SceneObject> = values
                .into_iter()
                .map(|values| SceneObject::named(values, &given))
                .collect();
            let written = within_project(&path, project.as_deref()).and_then(|()| match back {
                Some(save) => keeper.put_back(&path, save, saving),
                None => keeper
                    .recover_to_save(opened_from.as_ref())
                    .and_then(|()| keeper.apply(&objects, key))
                    .and_then(|()| keeper.write(&path, saving, key)),
            });
            let kept = (written.is_ok())
                .then(|| keeper.saved_by(id, &path, saving))
                .flatten();
            Answer::Saved {
                id,
                path,
                point,
                written,
                kept,
            }
        }
        Job::Rescue(ask) => Answer::Rescued(keeper.rescue(*ask)),
        Job::RescueCopy(copy) => return copy.answer(),
    })
}

/// The answer to `job` when the thread could not make its keeper: `why`. None for a job that is
/// not answered.
fn refused(job: Job, why: String) -> Option<Answer> {
    Some(match job {
        Job::Forget => return None,
        Job::Open {
            path,
            forgetting,
            rescue,
            ..
        } => Answer::Opened {
            path,
            forgetting,
            rescued: rescue.is_some(),
            opened: Err(why),
        },
        Job::Save {
            id, path, point, ..
        } => Answer::Saved {
            id,
            path,
            point,
            written: Err(why),
            kept: None,
        },
        Job::Rescue(ask) => Answer::Rescued(Rescued::not_written(ask.copy, why)),
        Job::RescueCopy(copy) => return copy.answer(),
    })
}

#[cfg(test)]
mod tests;
