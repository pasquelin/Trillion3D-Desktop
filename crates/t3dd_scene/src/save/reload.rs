//! Reading a document again from the disk (`scene.reload {document, backup?}`,
//! docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md §3.13): refused while the document has unsaved changes; without `backup`,
//! nothing done when its files still hold what was read or written last; otherwise the files
//! are read again by a job, like an opening, and the document read takes the place of the open
//! one at the boundary, its revision following.
//!
//! 1. `begin_reload`, at the boundary: the refusal, or the owned `ReloadWork`.
//! 2. `ReloadWork::run`, in a job: `Reloaded::Unchanged`, or the document read.
//! 3. At the boundary: `ReloadedDocument::apply`.

use t3dd_collections::ContentHash;
use t3dd_command::Revision;
use t3dd_command::copies::copies_of;
use t3dd_command::persist::{StorageError, StoragePath, StorageReads};

use crate::document::Released;
use crate::document::{Document, DocumentKey, DocumentRead};
use crate::format::syntax::SceneText;
use crate::format::{ReadReport, RecordReader};
use crate::save::error::SaveError;
use crate::save::files::into_text;
use crate::save::run::{FileStamp, SaveStorage, SavedState};
use crate::save::serialize::SaveLimits;
use crate::save::shards::{ShardStamp, read_shards, shard_count_in};

/// How a reload goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ReloadOptions {
    /// The rank of a kept copy of the document, 1 the most recent: the copy is put in the open
    /// document, which a save then writes; `None` reads its file.
    pub backup: Option<u32>,
}

/// The owned work of a reload, given to a job.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ReloadWork {
    path: StoragePath,
    known: Option<ContentHash>,
    /// For a document in shards, the hash of each shard file as read or written last.
    shards: Vec<Option<ContentHash>>,
    backup: Option<u32>,
    /// The document when the reload began — its revision and its identity, with `path` its
    /// file: an edit, or a save under another path, made while the files are read refuses the
    /// end of the reload, never lost.
    begun: Begun,
}

/// The document when a reload began: what its end checks again at the boundary.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Begun {
    revision: Revision,
    key: Option<DocumentKey>,
}

/// What a reload read.
pub enum Reloaded {
    /// The file still holds what was read or written last: nothing to do, history included.
    Unchanged,
    /// The document read, to put in the place of the open one at the boundary.
    Read(Box<ReloadedDocument>),
}

/// A document read again, and what its reading met.
pub struct ReloadedDocument {
    /// The document read.
    pub document: Document,
    /// What its reading met.
    pub report: ReadReport,
    /// Its file on the disk now, and the hash of what it holds.
    pub file: FileStamp,
    /// For a document in shards read from its files, the stamp of each shard: what says a
    /// shard dirty afterwards; none from a kept copy.
    pub shards: Vec<ShardStamp>,
    /// Read from a kept copy: the document differs from its file until it is saved.
    pub from_backup: bool,
    /// The open document when the reload began.
    begun: Begun,
}

/// Begins a reload of `document` at the boundary: refused while a save under another path that
/// the session follows is under way (`scene.save_under_way`: its end would take the copy over
/// what is read), while it has unsaved changes (`scene.unsaved_changes`), or when it has no
/// file.
pub fn begin_reload(
    document: &Document,
    saved: &SavedState,
    options: ReloadOptions,
) -> Result<ReloadWork, SaveError> {
    if saved.follows_a_save() {
        return Err(SaveError::SaveUnderWay);
    }
    if !saved.is_clean(document) {
        return Err(SaveError::UnsavedChanges);
    }
    let path = saved.path().cloned().ok_or(SaveError::NoPath)?;
    Ok(ReloadWork {
        path,
        known: saved.hash(),
        shards: saved.shard_files(),
        backup: options.backup,
        begun: Begun {
            revision: document.revision(),
            key: document.key(),
        },
    })
}

impl ReloadWork {
    /// Reads the document again, in a job, with `context`, its bounds those of a reading of a
    /// document these saves write (`SaveLimits::reading`).
    pub fn run(
        &self,
        storage: &mut dyn SaveStorage,
        (context, limits): (&DocumentRead<'_>, SaveLimits),
    ) -> Result<Reloaded, SaveError> {
        let _zone = t3dd_profiling::cpu_zone!("scene.reload.run");
        let mut files = storage.files()?;
        // The interrupted write of the file is not asked: a reload does not say it.
        let current = files.read(&self.path).map_err(StorageError::into_command)?;
        let hash = ContentHash::of(&current);
        let (text, shards, from_backup) = match self.backup {
            None => {
                let unchanged = Some(hash) == self.known;
                let mut shards = Vec::new();
                let text = match shard_count_in(&current) {
                    Some(count) => {
                        // The shards hashed first, under a header unchanged: put together only
                        // when one differs. A header changed puts it together always.
                        let known = unchanged.then_some(self.shards.as_slice());
                        let mut text = SceneText::default();
                        let header = (current.as_slice(), known);
                        if !read_shards(
                            &mut files,
                            &self.path,
                            count,
                            header,
                            &mut text,
                            &mut shards,
                        )? {
                            return Ok(Reloaded::Unchanged);
                        }
                        text
                    }
                    None if unchanged => return Ok(Reloaded::Unchanged),
                    None => into_text(current, &self.path)?.into(),
                };
                (text, shards, false)
            }
            Some(rank) => {
                if shard_count_in(&current).is_some() {
                    return Err(SaveError::UnknownCopy {
                        rank,
                        in_shards: true,
                    });
                }
                (
                    kept_copy(&mut files, &self.path, rank)?.into(),
                    Vec::new(),
                    true,
                )
            }
        };
        let mut document = Document::new();
        let mut report = ReadReport::new();
        let context = DocumentRead {
            types: context.types,
            migrations: context.migrations,
            limits: limits.reading(context.limits),
        };
        document.read_scene_text(&text, &context, &mut RecordReader::new(), &mut report)?;
        let mut stamps = Vec::new();
        if !from_backup {
            ShardStamp::of_files(&document, &shards, &mut stamps);
        }
        Ok(Reloaded::Read(Box::new(ReloadedDocument {
            document,
            report,
            file: FileStamp {
                path: self.path.clone(),
                hash,
            },
            shards: stamps,
            from_backup,
            begun: self.begun,
        })))
    }
}

/// The text of the kept copy of rank `rank` of `path`, 1 the most recent: refused, the copy
/// named, when it is not UTF-8.
fn kept_copy(
    files: &mut StorageReads<'_>,
    path: &StoragePath,
    rank: u32,
) -> Result<String, SaveError> {
    let copies = copies_of(files, path)?;
    let copy = usize::try_from(rank)
        .ok()
        .filter(|&rank| rank >= 1)
        .and_then(|rank| copies.len().checked_sub(rank))
        .and_then(|at| copies.get(at))
        .ok_or(SaveError::UnknownCopy {
            rank,
            in_shards: false,
        })?;
    let bytes = files.read(copy).map_err(StorageError::into_command)?;
    into_text(bytes, copy)
}

impl ReloadedDocument {
    /// Applies the end of a reload at the boundary: the document read takes the place of
    /// `document` (`Document::replace_with`, its revision following), and `saved` starts again
    /// from it — clean when read from its file; from a kept copy, it differs from its file until
    /// it is saved, and every shard is to be written. What the reading met. Refused
    /// (`scene.unsaved_changes`), nothing replaced, when `document` changed since the reload
    /// began — an edit, or a save under another path that gave it another file or another
    /// identity: the edit is kept, and a new reload says it; refused too while a save of the
    /// document is under way (`scene.save_under_way`).
    ///
    /// Nothing is freed here: the document replaced comes back in `ReloadApplied::Applied`,
    /// and, refused, the whole reading in `ReloadApplied::Refused`, for the host to drop off the
    /// thread of the frame — or to apply later.
    pub fn apply(self, document: &mut Document, saved: &mut SavedState) -> ReloadApplied {
        let refused = if saved.saves() {
            Some(SaveError::SaveUnderWay)
        } else if document.revision() != self.begun.revision
            || document.key() != self.begun.key
            || saved.path() != Some(&self.file.path)
        {
            Some(SaveError::UnsavedChanges)
        } else {
            None
        };
        if let Some(error) = refused {
            return ReloadApplied::Refused {
                error,
                read: Box::new(self),
            };
        }
        let (_, old) = document.replace_with(self.document);
        saved.restart(
            (!self.from_backup).then(|| document.revision()),
            self.file,
            self.shards,
        );
        ReloadApplied::Applied {
            report: self.report,
            released: Released::of(old, None),
        }
    }
}

/// What `ReloadedDocument::apply` gives. Either way, what the session no longer needs comes
/// back whole, for the host to drop off the thread of the frame.
pub enum ReloadApplied {
    /// The document read is in place: what its reading met, and the document it replaced.
    Applied {
        /// What the reading met.
        report: ReadReport,
        /// The document replaced.
        released: Released,
    },
    /// Nothing replaced: why, and the whole reading.
    Refused {
        /// Why (`scene.unsaved_changes`, `scene.save_under_way`).
        error: SaveError,
        /// The reading, untouched.
        read: Box<ReloadedDocument>,
    },
}

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
impl ReloadApplied {
    /// What the reading met, or why it was refused; what the session no longer needs dropped
    /// here, on the calling thread: for the tests only.
    pub fn outcome(self) -> Result<ReadReport, SaveError> {
        match self {
            Self::Applied { report, .. } => Ok(report),
            Self::Refused { error, .. } => Err(error),
        }
    }
}
