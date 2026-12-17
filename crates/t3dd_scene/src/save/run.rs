//! The conduct of a save (docs/design/scene.md §3.13, §4, §5): what the module keeps of the last
//! save of each document, the beginning at the boundary of the edit track (nothing to do when the
//! revision is the one saved), the snapshot under its budget, the job of the background that
//! serializes and writes, and its end applied at the boundary.
//!
//! 1. `begin_save`, at the boundary: `Unchanged` when the document is at the revision of its last
//!    save, no file touched; otherwise a `SaveRun`.
//! 2. `SaveRun::copy_at_boundary`, under `scene.save.snapshot_budget_fraction` of the nominal step
//!    of the track (`snapshot_budget`); `SaveRun::copy_at_node`, at the scene node of the next
//!    service batches, under what remains of the budget of the batch.
//! 3. `SaveRun::take_work`, once the snapshot is whole: the owned `SaveWork` goes to a job of the
//!    service family, which `run`s it: serialization, the check of the file on the disk, one
//!    `replace_files`.
//! 4. `SavedState::record`, at the boundary, with what the job gave (`Saved`, the content of the
//!    event `scene.saved`): the revision saved, the file and its hash; the document is clean when
//!    no edit came in between.

use t3dd_base::{IdSource, NanoDuration, ThreadStopwatch};
use t3dd_collections::ContentHash;
use t3dd_command::persist::{FileWrite, StorageCalls, StoragePath, WrittenFiles};
use t3dd_command::{CommandError, JobCtx, PersistCtx, Revision};
use t3dd_ecs::FrozenTypes;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::document::{Document, DocumentKey, Renewed, SaveSnapshot, SnapshotRoom, Take};
use crate::index::DocumentIndex;
use crate::save::error::SaveError;
use crate::save::files::{OnDisk, SaveFile, check_path_length, check_unchanged, on_disk};
use crate::save::hints::{PathHint, apply_path_hints, refresh_path_hints};
use crate::save::serialize::{SaveLimits, SaveSerializer};
use crate::save::shards::{ShardLayout, ShardStamp, shard_count_of, shard_path};
use crate::settings::SceneSaveSettings;

/// The share of the nominal step `nominal_step` the snapshot of a save takes at the boundary
/// (`scene.save.snapshot_budget_fraction`, within the bounds its declaration gives), as a
/// duration.
pub fn snapshot_budget(settings: &SceneSaveSettings, nominal_step: NanoDuration) -> NanoDuration {
    NanoDuration(t3dd_base::noise::whole_of(
        t3dd_base::noise::real(nominal_step.0) * settings.snapshot_budget_fraction,
    ))
}

/// A file of a document as the module knows it: where, and the hash of what was read from it or
/// written to it last.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileStamp {
    /// Where.
    pub path: StoragePath,
    /// The hash of its content.
    pub hash: ContentHash,
}

/// What the module keeps of the last opening or save of a document.
#[derive(Debug, Default)]
pub struct SavedState {
    /// The revision the file holds; `None` for a document never saved.
    revision: Option<Revision>,
    /// Its file, or where it is to go (`scene.create {path}`).
    path: Option<StoragePath>,
    /// The hash of the file as read or written last; `None` before the file exists. For a
    /// document in shards, the file of its header.
    hash: Option<ContentHash>,
    /// For a document in shards, each shard as read or written last.
    shards: Vec<ShardStamp>,
    /// The save of the document under way, from `begin_save` to its end: `record`,
    /// `save_ended`, or the drop of its token (`SaveToken`), wherever the save went.
    under_way: Option<SaveMark>,
}

/// The kind of a save under way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum UnderWay {
    /// A save that leaves the session on its file.
    Plain,
    /// A save under another path that the session follows.
    Followed,
}

/// A save under way, as `SavedState` knows it: its kind, and whether its token was dropped.
#[derive(Debug)]
struct SaveMark {
    kind: UnderWay,
    ended: Arc<AtomicBool>,
}

/// The token of a save under way, held by its run (`SaveRun`), then its job (`SaveWork`), then
/// what the job gave (`Saved`) until `SavedState::record`: dropped anywhere — a run given up,
/// a job refused, an error passed up, an event never recorded —, it ends the save, so that a
/// save under way is never left set.
#[derive(Debug)]
pub(crate) struct SaveToken(Arc<AtomicBool>);

impl Drop for SaveToken {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

impl SavedState {
    /// A document opened from `file` at `revision`.
    pub fn opened(file: FileStamp, revision: Revision) -> Self {
        Self {
            revision: Some(revision),
            path: Some(file.path),
            hash: Some(file.hash),
            ..Self::default()
        }
    }

    /// A document in shards opened from the header `header` at `revision`: the hash of each
    /// shard file read (`None` for a shard without a file), with the members `document` holds.
    /// Called by the opening of a document (`scene-L7`), as `opened` for a document of one file.
    pub fn opened_in_shards(
        header: FileStamp,
        files: &[Option<ContentHash>],
        document: &Document,
    ) -> Self {
        let mut shards = Vec::new();
        ShardStamp::of_files(document, files, &mut shards);
        Self {
            revision: Some(document.revision()),
            path: Some(header.path),
            hash: Some(header.hash),
            shards,
            ..Self::default()
        }
    }

    /// A document never saved, its file to be `path`, if known.
    pub fn never_saved(path: Option<StoragePath>) -> Self {
        Self {
            revision: None,
            path,
            ..Self::default()
        }
    }

    /// Starts again from what a reload read: the revision the file holds (`None` when the
    /// document differs from it), the file, its shards.
    pub(crate) fn restart(
        &mut self,
        revision: Option<Revision>,
        file: FileStamp,
        shards: Vec<ShardStamp>,
    ) {
        self.revision = revision;
        self.path = Some(file.path);
        self.hash = Some(file.hash);
        self.shards = shards;
    }

    /// The hash of the file as read or written last.
    pub fn hash(&self) -> Option<ContentHash> {
        self.hash
    }

    /// For a document in shards, the hash of each shard file as read or written last.
    pub(crate) fn shard_files(&self) -> Vec<Option<ContentHash>> {
        self.shards.iter().map(|stamp| stamp.file).collect()
    }

    /// Whether `document` is at the revision its file holds.
    pub fn is_clean(&self, document: &Document) -> bool {
        self.revision == Some(document.revision())
    }

    /// The file of the document.
    pub fn path(&self) -> Option<&StoragePath> {
        self.path.as_ref()
    }

    /// Applies the end of a save at the boundary: the copy a save under another path renewed,
    /// which the session follows (`Document::take_renewed`, with `types`; taken out of `saved`),
    /// the path hints the save brought up to date, the revision saved, the file and its hash;
    /// the blocks as their file had them of the objects removed or touched since forgotten
    /// (`Document::purge_origins`). Whether `document` is now clean (no edit came in between).
    /// A save under another path that leaves the session on the old file (`switch: false`)
    /// changes nothing here.
    ///
    /// The save ends here, whatever comes: its mark, and only its own, leaves `SavedState`. The
    /// document the copy replaces is not freed here: it comes back in `Recorded::released`,
    /// with the identities the copy gave, for the host to drop off the thread of the frame, in
    /// a job of the service family. Refused (`scene.save_not_followed`), the session left on its
    /// file, when the document was replaced whole since the copy: the copy is written, the
    /// document is not the one it was taken from; the copy comes back the same way. A `Saved`
    /// already recorded changes nothing: whether `document` is clean, and nothing released. When
    /// taking again the objects changed since the copy fails, the document stays as it was, the
    /// copy comes back the same way, and the error is said.
    pub fn record(
        &mut self,
        saved: &mut Saved,
        document: &mut Document,
        types: &FrozenTypes,
    ) -> Recorded {
        let Some(token) = saved.token.take() else {
            return Recorded {
                outcome: Ok(self.is_clean(document)),
                released: None,
            };
        };
        if self
            .under_way
            .as_ref()
            .is_some_and(|mark| Arc::ptr_eq(&mark.ended, &token.0))
        {
            self.under_way = None;
        }
        drop(token);
        let mut released = None;
        if saved.followed {
            if let Some(mut renewed) = saved.renewed.take() {
                match document.take_renewed(&mut renewed, types) {
                    Take::Taken(old) => released = Some(Released::of(old, Some(renewed))),
                    Take::Replaced(copy) => {
                        document.stop_watch();
                        return Recorded {
                            outcome: Err(SaveError::NotFollowed(saved.file.path.clone())),
                            released: Some(Released::of(copy, Some(renewed))),
                        };
                    }
                    Take::Nothing => saved.renewed = Some(renewed),
                    // The document is as it was before the end of the save: its copy, part
                    // taken, comes back; the session stays on its file.
                    Take::Failed(error, copy) => {
                        document.stop_watch();
                        saved.renewed = Some(renewed);
                        return Recorded {
                            outcome: Err(error.into()),
                            released: Some(Released::of(copy, None)),
                        };
                    }
                }
            }
            apply_path_hints(document, &saved.hints);
            self.revision = Some(saved.revision);
            self.path = Some(saved.file.path.clone());
            self.hash = Some(saved.file.hash);
            self.shards.clone_from(&saved.shards);
        }
        document.purge_origins();
        Recorded {
            outcome: Ok(self.is_clean(document)),
            released,
        }
    }

    /// Forgets a save that ended without `record` — refused by its job, given up: its token
    /// dropped —, and stops the note of the changes it took for a copy that will never come.
    /// Only a mark whose token is dropped goes: a save begun since, still under way, keeps its
    /// own.
    pub fn save_ended(&mut self, document: &mut Document) {
        if self
            .under_way
            .as_ref()
            .is_some_and(|mark| mark.ended.load(Ordering::Acquire))
            && self.under_way.take().map(|mark| mark.kind) == Some(UnderWay::Followed)
        {
            document.stop_watch();
        }
    }

    /// The kind of the save under way, if one is: none once its token is dropped.
    fn current(&self) -> Option<UnderWay> {
        self.under_way
            .as_ref()
            .filter(|mark| !mark.ended.load(Ordering::Acquire))
            .map(|mark| mark.kind)
    }

    /// Whether a save under another path that the session follows is under way: a reload, or
    /// another save, is refused until it ends.
    pub fn follows_a_save(&self) -> bool {
        self.current() == Some(UnderWay::Followed)
    }

    /// Whether a save of the document is under way, of any kind: another save is refused.
    pub fn saves(&self) -> bool {
        self.current().is_some()
    }
}

/// What `SavedState::record` gives: whether the document is clean, or why the session does not
/// follow the copy; and the document the session no longer needs, if any, for the host to
/// drop off the thread of the frame — never kept in the event `scene.saved`.
#[derive(Debug)]
pub struct Recorded {
    /// Whether the document is now clean; refused when the session does not follow the copy.
    pub outcome: Result<bool, SaveError>,
    /// The document the copy replaced (or the copy not taken), with the identities it gave.
    pub released: Option<Released>,
}

/// How a save goes.
#[derive(Debug, Default)]
pub struct SaveOptions {
    /// Writes over a file another tool changed since it was read, that version going to the
    /// common store of copies.
    pub overwrite: bool,
    /// `scene.save_as`: the path of the copy, and whether the session follows it (`switch`).
    pub save_as: Option<SaveAs>,
}

/// A save under another path (`scene.save_as`, docs/design/scene.md §3.13): a copy with an
/// identity of its own and new identities for its objects; the file of origin is not touched.
#[derive(Debug)]
pub struct SaveAs {
    /// Where the copy goes.
    pub path: StoragePath,
    /// The identity of the copy.
    pub key: DocumentKey,
    /// Where the identities of its objects are drawn from.
    pub ids: IdSource,
    /// Whether the session goes on with the copy (`true`, the default of the command) or with
    /// the file of origin.
    pub switch: bool,
}

/// How a save begins.
pub enum SaveBegin {
    /// The document is at the revision its file holds: nothing to write, no file touched.
    Unchanged,
    /// A snapshot to take.
    Begun(Box<SaveRun>),
}

/// Begins the save of `document` at the boundary of its edit track: `Unchanged` when it is clean
/// (and the save is not under another path); refused when it has no file to go to, or when a
/// file it would write has a path too long for a system (`scene.path_too_long`) — before
/// anything is copied, and before the document changes revision.
pub fn begin_save(
    document: &mut Document,
    saved: &mut SavedState,
    options: SaveOptions,
    settings: &SceneSaveSettings,
) -> Result<SaveBegin, SaveError> {
    begin_save_in(document, saved, options, (settings, &mut None))
}

/// As `begin_save`, the copy filling `room` — a document a former save released, emptied off
/// the thread of the frame (`Released::into_room`) — instead of a new one. The room is taken
/// only when the save begins: refused or `Unchanged`, it stays in `room`, never freed here.
pub fn begin_save_in(
    document: &mut Document,
    saved: &mut SavedState,
    options: SaveOptions,
    (settings, room): (&SceneSaveSettings, &mut Option<SnapshotRoom>),
) -> Result<SaveBegin, SaveError> {
    let followed = options
        .save_as
        .as_ref()
        .is_some_and(|save_as| save_as.switch);
    // One save of a document at a time: two plain saves would race for its file, and a save
    // under another path followed renews identities no other save may cross.
    if saved.saves() {
        return Err(SaveError::SaveUnderWay);
    }
    // A followed save whose token was dropped noted the changes for nothing: no more.
    saved.save_ended(document);
    let clean = saved.is_clean(document);
    if options.save_as.is_none() && clean {
        return Ok(SaveBegin::Unchanged);
    }
    let (path, known, key) = match &options.save_as {
        Some(save_as) => (save_as.path.clone(), None, Some(save_as.key)),
        None => (
            saved.path.clone().ok_or(SaveError::NoPath)?,
            saved.hash,
            document.key(),
        ),
    };
    check_path_length(&path)?;
    // The names of the shards have one length: the last is as long as any.
    if let Some(count) = shard_count_of(document) {
        check_path_length(&shard_path(&path, count.saturating_sub(1), count)?)?;
    }
    // A save under another path the session follows renews the identities: the document moves
    // to its next revision first, so that the objects of the last command are older than the
    // copy and keep the places of identity the job finds, and a change made after the copy is
    // told by its revision. A document clean before stays clean: its file holds the revision it
    // moves to as well, whether the save then goes through or is refused.
    if followed {
        let revision = document.advance_revision();
        if clean {
            saved.revision = Some(revision);
        }
        document.restart_watch();
        document.reserve_for_take();
    }
    let ended = Arc::new(AtomicBool::new(false));
    saved.under_way = Some(SaveMark {
        kind: if followed {
            UnderWay::Followed
        } else {
            UnderWay::Plain
        },
        ended: Arc::clone(&ended),
    });
    let room = room.take();
    Ok(SaveBegin::Begun(Box::new(SaveRun {
        token: Some(SaveToken(ended)),
        snapshot: SaveSnapshot::begin_in(document, settings, room),
        settings: settings.clone(),
        work: Some(WorkPlan {
            key,
            path,
            known,
            saved: saved.revision,
            shards: saved.shards.clone(),
            options,
        }),
    })))
}

/// What the job will do with the snapshot.
struct WorkPlan {
    key: Option<DocumentKey>,
    path: StoragePath,
    known: Option<ContentHash>,
    /// The revision saved last, and the shards as saved: what tells a dirty shard.
    saved: Option<Revision>,
    shards: Vec<ShardStamp>,
    options: SaveOptions,
}

/// A save whose snapshot is being taken.
pub struct SaveRun {
    /// Ends the save when dropped, with the run, unless handed to its job (`take_work`).
    token: Option<SaveToken>,
    snapshot: SaveSnapshot,
    settings: SceneSaveSettings,
    work: Option<WorkPlan>,
}

impl SaveRun {
    /// The snapshot, for the edits that run while it is taken: each calls
    /// `SaveSnapshot::before_change` first, and one that makes objects `before_insert`
    /// (amendment 28 points 3 and 23).
    pub fn snapshot_mut(&mut self) -> &mut SaveSnapshot {
        &mut self.snapshot
    }

    /// Gives the save up before its job: the save ends (its token dropped), and its copy, whole
    /// or in part, comes back to drop off the thread of the frame, in a job of the service
    /// family — never freed with the run. `None` once the copy went to the job (`take_work`).
    pub fn abandon(mut self: Box<Self>) -> Option<Released> {
        self.snapshot
            .take_copy()
            .map(|copy| Released::of(copy, None))
    }

    /// Copies pages at the boundary of the edit track, under `scene.save.snapshot_budget_fraction`
    /// of `nominal_step`. Whether the snapshot is whole.
    pub fn copy_at_boundary(
        &mut self,
        document: &Document,
        types: &FrozenTypes,
        nominal_step: NanoDuration,
    ) -> Result<bool, SaveError> {
        let budget = snapshot_budget(&self.settings, nominal_step);
        self.copy_at_node(document, types, budget)
    }

    /// Copies pages under `budget`: at the scene node of a service batch, what remains of the
    /// budget of the batch. At least one page. Whether the snapshot is whole.
    pub fn copy_at_node(
        &mut self,
        document: &Document,
        types: &FrozenTypes,
        budget: NanoDuration,
    ) -> Result<bool, SaveError> {
        let stopwatch = ThreadStopwatch::start();
        Ok(self
            .snapshot
            .copy_pages(document, types, &mut || stopwatch.elapsed() >= budget)?)
    }

    /// The work of the background, once the snapshot is whole; `None` before, or once taken.
    pub fn take_work(&mut self) -> Option<SaveWork> {
        let revision = self.snapshot.revision();
        let copy = self.snapshot.finish()?;
        let plan = self.work.take()?;
        Some(SaveWork {
            token: self.token.take(),
            copy,
            revision,
            plan,
            hints: Vec::new(),
        })
    }
}

/// The files a save job reads and writes: the context of its command or of its job.
pub trait SaveStorage {
    /// The files, to read before writing.
    fn files(&mut self) -> Result<StorageCalls<'_>, CommandError>;
    /// Writes `files` in one batch, the previous versions kept (`commandes.md` §3.4.1).
    fn replace_files(&mut self, files: &[FileWrite<'_>]) -> Result<WrittenFiles, CommandError>;
}

impl SaveStorage for PersistCtx<'_> {
    fn files(&mut self) -> Result<StorageCalls<'_>, CommandError> {
        PersistCtx::files(self)
    }

    fn replace_files(&mut self, files: &[FileWrite<'_>]) -> Result<WrittenFiles, CommandError> {
        PersistCtx::replace_files(self, files)
    }
}

impl SaveStorage for JobCtx<'_> {
    fn files(&mut self) -> Result<StorageCalls<'_>, CommandError> {
        Ok(JobCtx::files(self))
    }

    fn replace_files(&mut self, files: &[FileWrite<'_>]) -> Result<WrittenFiles, CommandError> {
        JobCtx::replace_files(self, files)
    }
}

/// The work of a save off the frame: owned, in a job of the service family.
pub struct SaveWork {
    /// Ends the save when dropped, unless handed to what the job gives.
    token: Option<SaveToken>,
    copy: Box<Document>,
    revision: Revision,
    plan: WorkPlan,
    /// The path hints `refresh_path_hints` brought up to date.
    hints: Vec<PathHint>,
}

impl SaveWork {
    /// Brings up to date, in the copy this save writes, the path hints of its links that no
    /// longer name the file `index` finds (`refresh_path_hints`): run in the job, before `run`.
    /// The count of links brought up to date.
    pub fn refresh_path_hints(&mut self, index: &DocumentIndex) -> u32 {
        refresh_path_hints(&mut self.copy, index, &mut self.hints)
    }

    /// Serializes the snapshot by `serializer` (the host keeps it from one save to the next),
    /// checks the files on the disk, writes them by one `replace_files`; what `scene.saved`
    /// says. Nothing is written on a refusal. The work is spent.
    pub fn run(
        mut self,
        serializer: &mut SaveSerializer,
        limits: SaveLimits,
        storage: &mut dyn SaveStorage,
    ) -> Result<Saved, SaveError> {
        let _zone = t3dd_profiling::cpu_zone!("scene.save.run");
        let (followed, renewed) = match self.plan.options.save_as.as_mut() {
            Some(save_as) => {
                let renewed = self.copy.renew_identities(save_as.key, &mut save_as.ids);
                for hint in &mut self.hints {
                    hint.id = renewed.of(hint.id).unwrap_or(hint.id);
                }
                (save_as.switch, save_as.switch.then_some(renewed))
            }
            None => (true, None),
        };
        let wrote = match shard_count_of(&self.copy) {
            Some(count) => self.run_in_shards(serializer, limits, storage, count)?,
            None => self.run_in_one_file(serializer, limits, storage)?,
        };
        // The copy the session follows goes to the boundary whole: the open document takes it
        // there, instead of renewing its own objects.
        let renewed = renewed.map(|mut renewed| {
            renewed.keep_copy(self.copy);
            renewed
        });
        Ok(Saved {
            hints: self.hints,
            document: self.plan.key,
            revision: self.revision,
            bytes: wrote.bytes,
            file: FileStamp {
                path: self.plan.path,
                hash: wrote.hash,
            },
            shards: wrote.shards,
            written: wrote.written,
            followed,
            renewed,
            token: self.token,
            oversized: wrote.oversized,
        })
    }

    /// The save of a document in one file.
    fn run_in_one_file(
        &self,
        serializer: &mut SaveSerializer,
        limits: SaveLimits,
        storage: &mut dyn SaveStorage,
    ) -> Result<Wrote, SaveError> {
        let (text, _) = serializer.serialize(&self.copy, limits)?;
        let files = [SaveFile {
            path: &self.plan.path,
            known: self.plan.known,
            bytes: text.as_bytes(),
        }];
        check_unchanged(&mut storage.files()?, &files, self.plan.options.overwrite)?;
        let size = u64::try_from(text.len()).unwrap_or(u64::MAX);
        let oversized = oversized(&files, limits.warn_bytes);
        let written = storage.replace_files(&[FileWrite {
            path: &self.plan.path,
            bytes: text.as_bytes(),
        }])?;
        Ok(Wrote {
            bytes: size,
            hash: ContentHash::of(text.as_bytes()),
            shards: Vec::new(),
            written,
            oversized,
        })
    }

    /// The save of a document in `count` shards: only its dirty shards serialized and written,
    /// and its header unless the disk already holds its text; the header last, in the same
    /// batch. The header is read on the disk always: a header another tool changed refuses the
    /// save as a shard does, unless it is overwritten; one gone is written again.
    fn run_in_shards(
        &self,
        serializer: &mut SaveSerializer,
        limits: SaveLimits,
        storage: &mut dyn SaveStorage,
        count: u32,
    ) -> Result<Wrote, SaveError> {
        let layout = ShardLayout::of(&self.copy, count);
        // A save under another path writes every shard: none of its files exists yet.
        let saved = self
            .plan
            .saved
            .filter(|_| self.plan.options.save_as.is_none());
        let stamps: &[ShardStamp] = if saved.is_some() {
            &self.plan.shards
        } else {
            &[]
        };
        let mut dirty = Vec::new();
        let hinted = self
            .hints
            .iter()
            .filter_map(|hint| self.copy.index.get(&hint.id).copied());
        layout.dirty(&self.copy, saved, stamps, hinted, &mut dirty);
        let (header, shards) = serializer.serialize_shards(&self.copy, limits, &layout, &dirty)?;
        // The files of the dirty shards only: a clean shard costs no path.
        let mut paths = Vec::new();
        for (shard, _) in (0_u32..).zip(&dirty).filter(|&(_, &dirty)| dirty) {
            let path = shard_path(&self.plan.path, shard, count)?;
            paths.push((shard as usize, path));
        }
        let mut files = Vec::with_capacity(paths.len() + 1);
        for (shard, path) in &paths {
            files.push(SaveFile {
                path,
                known: stamps.get(*shard).and_then(|stamp| stamp.file),
                bytes: shards.get(*shard).map_or(&[][..], String::as_bytes),
            });
        }
        let overwrite = self.plan.options.overwrite;
        let header_file = SaveFile {
            path: &self.plan.path,
            known: self.plan.known,
            bytes: header.as_bytes(),
        };
        let header_written = {
            let mut calls = storage.files()?;
            check_unchanged(&mut calls, &files, overwrite)?;
            // The header is read always: written unless the disk already holds its text — when
            // its text changed, when it is gone, or when an overwrite writes over another one.
            match on_disk(&mut calls, &header_file)? {
                OnDisk::Changed if !overwrite => {
                    return Err(SaveError::FileChanged(self.plan.path.clone()));
                }
                OnDisk::Written => false,
                OnDisk::Absent | OnDisk::Other | OnDisk::Changed => true,
            }
        };
        // The header last in the batch, after the shards it names.
        let writes: Vec<FileWrite<'_>> = files
            .iter()
            .chain(header_written.then_some(&header_file))
            .map(|file| FileWrite {
                path: file.path,
                bytes: file.bytes,
            })
            .collect();
        let written = if writes.is_empty() {
            WrittenFiles::default()
        } else {
            storage.replace_files(&writes)?
        };
        let header_hash = ContentHash::of(header.as_bytes());
        if header_written {
            files.push(header_file);
        }
        let bytes = files.iter().map(|file| file.bytes.len()).sum::<usize>();
        let oversized = oversized(&files, limits.warn_bytes);
        let new_stamps = layout
            .members
            .iter()
            .enumerate()
            .map(|(shard, &members)| ShardStamp {
                members,
                file: if dirty.get(shard).copied().unwrap_or(false) {
                    shards
                        .get(shard)
                        .map(|text| ContentHash::of(text.as_bytes()))
                } else {
                    stamps.get(shard).and_then(|stamp| stamp.file)
                },
            })
            .collect();
        Ok(Wrote {
            bytes: u64::try_from(bytes).unwrap_or(u64::MAX),
            hash: header_hash,
            shards: new_stamps,
            written,
            oversized,
        })
    }
}

/// What the files of a save hold once written: the part of `Saved` the writing gives.
struct Wrote {
    bytes: u64,
    /// The hash of the file of the document: for a document in shards, its header.
    hash: ContentHash,
    shards: Vec<ShardStamp>,
    written: WrittenFiles,
    oversized: Vec<(StoragePath, u64)>,
}

/// The files of `files` larger than `warn_bytes`, and their size.
fn oversized(files: &[SaveFile<'_>], warn_bytes: u64) -> Vec<(StoragePath, u64)> {
    files
        .iter()
        .filter_map(|file| {
            let size = u64::try_from(file.bytes.len()).unwrap_or(u64::MAX);
            (size > warn_bytes).then(|| (file.path.clone(), size))
        })
        .collect()
}

/// A document the session no longer needs — the one a followed copy replaced, a copy not
/// taken, the one a reload replaced or the one it read and could not apply —, whole, with the
/// identities a renewal gave: the host drops it off the thread of the frame, in a job of the
/// service family, so that its millions of buffers are never freed in a frame; or empties it
/// there as the room of the next copy (`into_room`, `begin_save_in`).
pub struct Released {
    document: Box<Document>,
    renewed: Option<Renewed>,
}

impl Released {
    /// `document`, and the identities `renewed` gave, released together.
    pub(crate) fn of(document: Box<Document>, renewed: Option<Renewed>) -> Self {
        Self { document, renewed }
    }

    /// The document, for the job that drops it.
    pub fn into_document(self) -> Document {
        *self.document
    }

    /// The document emptied, its buffers kept, as the room the copy of a next save fills
    /// (`begin_save_in`): the emptying frees its values, so it runs in the job.
    pub fn into_room(self) -> SnapshotRoom {
        drop(self.renewed);
        SnapshotRoom::emptied(self.document)
    }
}

impl core::fmt::Debug for Released {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Released")
    }
}

/// What a save did: the content of the event `scene.saved {document, revision, files, bytes}`.
#[derive(Debug)]
pub struct Saved {
    /// The path hints the save brought up to date: the open document takes them at the boundary
    /// (`SavedState::record`).
    hints: Vec<PathHint>,
    /// The identity of the document written (that of the copy for a save under another path).
    pub document: Option<DocumentKey>,
    /// The revision saved.
    pub revision: Revision,
    /// The bytes written.
    pub bytes: u64,
    /// The file written and its hash: for a document in shards, its header.
    pub file: FileStamp,
    /// For a document in shards, each shard as the save leaves it.
    pub shards: Vec<ShardStamp>,
    /// What the write did: the copies kept, the interrupted writes resumed on the way.
    pub written: WrittenFiles,
    /// Whether the session follows the file written (always, but a save under another path with
    /// `switch: false`).
    pub followed: bool,
    /// A save under another path the session follows (`switch: true`): the identities the copy
    /// gave, and the copy renewed, which the open document takes at the boundary
    /// (`SavedState::record`).
    pub renewed: Option<Renewed>,
    /// Ends the save when dropped: taken by `SavedState::record`, so that an event kept after it
    /// holds no save under way.
    token: Option<SaveToken>,
    /// The files written larger than `scene.file.shard_warn_bytes`, and their size: a warning,
    /// the files written all the same (a document to lay out in shards, or in more shards).
    pub oversized: Vec<(StoragePath, u64)>,
}
