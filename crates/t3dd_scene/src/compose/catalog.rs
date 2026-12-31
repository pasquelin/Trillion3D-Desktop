//! The catalog of the open documents (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md §3.10): one entry per document,
//! the sources of compositions included, each opened once and shared by all the instances
//! that need it. No fixed ceiling: its room is reserved when the module is switched on
//! (`scene.documents.capacity`), nothing is allocated while it suffices, and past it the
//! table doubles, which is said. Only a safety bound, `scene.documents.limit`, refuses an
//! opening, before anything is changed.

use core::num::NonZeroU32;

use t3dd_base::{RawHandle, StableId};
use t3dd_collections::FastMap;
use t3dd_command::DocumentId;

use crate::compose::ComposeError;
use crate::document::DocumentKey;
use crate::format::syntax::value::to_u32;
use crate::settings::{SceneDocumentSettings, SceneDocumentsSettings, SettingOutOfRange};

/// Fixed (structure): what the room of the catalog is multiplied by when it is full, the
/// doubling of §3.10: the growth costs a constant per opening, amortized.
const CATALOG_GROWTH_FACTOR: u32 = 2;

/// The bounds of the catalog, from the settings of the scene: made by `from_settings` from
/// the values the registry resolved and checked, or by `Default` from their declared defaults.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CatalogLimits {
    /// The documents room is reserved for (`scene.documents.capacity`).
    capacity: u32,
    /// The most documents open at once (`scene.documents.limit`).
    limit: u32,
}

impl CatalogLimits {
    /// The bounds `capacity` and `limit`, given by hand.
    ///
    /// # Errors
    ///
    /// A value out of the range its setting declares (`setting.out_of_range`).
    pub fn new(capacity: u32, limit: u32) -> Result<Self, SettingOutOfRange> {
        let limits = Self { capacity, limit };
        limits.check()?;
        Ok(limits)
    }

    /// Refuses a value out of the range its setting declares.
    fn check(&self) -> Result<(), SettingOutOfRange> {
        SettingOutOfRange::check(
            SceneDocumentsSettings::CAPACITY,
            self.capacity,
            &SceneDocumentsSettings::CAPACITY_RANGE,
        )?;
        SettingOutOfRange::check(
            SceneDocumentsSettings::LIMIT,
            self.limit,
            &SceneDocumentsSettings::LIMIT_RANGE,
        )
    }

    /// The documents room is reserved for.
    pub fn capacity(&self) -> u32 {
        self.capacity
    }

    /// The most documents open at once.
    pub fn limit(&self) -> u32 {
        self.limit
    }

    /// The bounds `settings` give.
    pub fn from_settings(settings: &SceneDocumentSettings) -> Self {
        Self::of(&settings.documents)
    }

    /// The bounds `documents` give.
    fn of(documents: &SceneDocumentsSettings) -> Self {
        Self {
            capacity: documents.capacity,
            limit: documents.limit,
        }
    }
}

impl Default for CatalogLimits {
    /// The bounds of the declared defaults.
    fn default() -> Self {
        Self::of(&SceneDocumentsSettings::default())
    }
}

/// What an opening gave.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Opened {
    /// The handle of the document, for the time it is open.
    pub id: DocumentId,
    /// Whether it was not open before: its file is to be read.
    pub new: bool,
    /// The new capacity, when the table doubled for it (`scene.catalog_grown`).
    pub grown: Option<u32>,
}

/// One slot of the catalog.
#[derive(Clone, Copy, Debug)]
struct Entry {
    key: DocumentKey,
    generation: NonZeroU32,
    /// The openings that hold it: the document itself, each instance that needs it as a
    /// source; zero for a free slot.
    users: u32,
}

/// The open documents.
#[derive(Debug)]
pub struct DocumentCatalog {
    entries: Vec<Entry>,
    free: Vec<u32>,
    by_key: FastMap<StableId, u32>,
    open: u32,
    capacity: u32,
    limit: u32,
}

impl DocumentCatalog {
    /// A catalog with room for `limits.capacity` documents, reserved now.
    ///
    /// # Errors
    ///
    /// A bound out of the range its setting declares (`setting.out_of_range`): limits made by
    /// hand are checked here, those of the registry already are.
    pub fn new(limits: CatalogLimits) -> Result<Self, SettingOutOfRange> {
        limits.check()?;
        let capacity = limits.capacity;
        let room = capacity as usize;
        let mut by_key = FastMap::default();
        by_key.reserve(room);
        Ok(Self {
            entries: Vec::with_capacity(room),
            free: Vec::with_capacity(room),
            by_key,
            open: 0,
            capacity,
            limit: limits.limit,
        })
    }

    /// The count of documents open.
    pub fn len(&self) -> usize {
        self.open as usize
    }

    /// Whether no document is open.
    pub fn is_empty(&self) -> bool {
        self.open == 0
    }

    /// The documents room is reserved for, without allocating.
    pub fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Changes the bound of the documents open (`scene.documents.limit`, taken at once); the
    /// documents already open stay.
    ///
    /// # Errors
    ///
    /// A bound out of the range of the setting: the bound before stays.
    pub fn set_limit(&mut self, limit: u32) -> Result<(), SettingOutOfRange> {
        SettingOutOfRange::check(
            SceneDocumentsSettings::LIMIT,
            limit,
            &SceneDocumentsSettings::LIMIT_RANGE,
        )?;
        self.limit = limit;
        Ok(())
    }

    /// Opens the document `key`: the handle it already has, one user more, or a new entry.
    /// Past the reserved room, the table doubles, said in `grown`; past the bound, refused
    /// with nothing changed.
    pub fn open(&mut self, key: DocumentKey) -> Result<Opened, ComposeError> {
        if let Some(&at) = self.by_key.get(&key.0)
            && let Some(entry) = self.entries.get_mut(at as usize)
        {
            entry.users = entry.users.saturating_add(1);
            return Ok(Opened {
                id: handle(at, entry.generation),
                new: false,
                grown: None,
            });
        }
        if self.open >= self.limit {
            return Err(ComposeError::TooManyDocuments {
                count: self.open,
                limit: self.limit,
            });
        }
        let grown = (self.open >= self.capacity).then(|| self.grow());
        let at = match self.free.pop() {
            Some(at) => at,
            None => {
                self.entries.push(Entry {
                    key,
                    generation: NonZeroU32::MIN,
                    users: 0,
                });
                to_u32(self.entries.len() - 1)
            }
        };
        let generation = match self.entries.get_mut(at as usize) {
            Some(entry) => {
                entry.key = key;
                entry.users = 1;
                entry.generation
            }
            None => NonZeroU32::MIN,
        };
        self.by_key.insert(key.0, at);
        self.open += 1;
        Ok(Opened {
            id: handle(at, generation),
            new: true,
            grown,
        })
    }

    /// Doubles the room of every table, once: the new capacity.
    fn grow(&mut self) -> u32 {
        let capacity = self.capacity.saturating_mul(CATALOG_GROWTH_FACTOR);
        let room = capacity as usize;
        self.entries
            .reserve_exact(room.saturating_sub(self.entries.len()));
        self.free
            .reserve_exact(room.saturating_sub(self.free.len()));
        self.by_key.reserve(room.saturating_sub(self.by_key.len()));
        self.capacity = capacity;
        capacity
    }

    /// Closes one user of `id`: the document stays open while another holds it. Whether the
    /// document is closed now; `false` for a handle no longer valid.
    pub fn close(&mut self, id: DocumentId) -> bool {
        let raw = id.raw();
        let Some(entry) = self
            .entries
            .get_mut(raw.index() as usize)
            .filter(|entry| entry.users > 0 && entry.generation == raw.generation())
        else {
            return false;
        };
        entry.users -= 1;
        if entry.users > 0 {
            return false;
        }
        let key = entry.key;
        // A slot at its last generation is never given again: a stale handle stays stale.
        if let Some(next) = entry.generation.checked_add(1) {
            entry.generation = next;
            self.free.push(raw.index());
        }
        self.by_key.remove(&key.0);
        self.open -= 1;
        true
    }

    /// The handle of the document `key`, when it is open.
    pub fn find(&self, key: DocumentKey) -> Option<DocumentId> {
        let at = *self.by_key.get(&key.0)?;
        let entry = self.entries.get(at as usize)?;
        Some(handle(at, entry.generation))
    }

    /// The identity of the document `id`, while it is open.
    pub fn key(&self, id: DocumentId) -> Option<DocumentKey> {
        let raw = id.raw();
        self.entries
            .get(raw.index() as usize)
            .filter(|entry| entry.users > 0 && entry.generation == raw.generation())
            .map(|entry| entry.key)
    }

    /// The users of the document `id`: itself, and each instance that holds it.
    pub fn users(&self, id: DocumentId) -> u32 {
        let raw = id.raw();
        self.entries
            .get(raw.index() as usize)
            .filter(|entry| entry.generation == raw.generation())
            .map_or(0, |entry| entry.users)
    }
}

fn handle(at: u32, generation: NonZeroU32) -> DocumentId {
    DocumentId::from_raw(RawHandle::new(at, generation))
}
