//! The native pipelines of a device (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/009-gpu-lectures-gpu-vers-processeur-ex.md` §3.14, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): the layer
//! compiles no shader; it makes the native object from the sealed artifacts `shader` gives, in the
//! background, and keeps it.
//!
//! - **`create_pipeline` gives a handle at once**, `Pending`; the creation runs off the image as
//!   an **indivisible step** of a work of the background of the module `gpu` (`JobTraits {
//!   indivisible: true, blocking: false }`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment
//!   86): the workers of service take it, never a worker of an image. It ends `Ready` or `Failed
//!   { error }`, never fatal. Every API takes the same road (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 7): Metal 4 and
//!   Metal 3 too, until a measure keeps their asynchronous form (line 6 (c)), Vulkan after its
//!   creation by trial (line 8), and the reference backend.
//! - **The works that create** (`gpu.pipeline.creation_works` of them at most) each take one
//!   creation after another from one queue without a lock, one creation per step: the box of a
//!   job is not made per pipeline, the works of a module stay within
//!   `module.background_per_module`, and a loading of thousands of pipelines spreads on every
//!   worker of service. NVIDIA advises to create the objects of pipelines "on worker threads
//!   asynchronously", early (*Advanced API Performance: Pipeline State Objects*).
//! - **A recording of a pipeline not ready is refused** (`gpu.pipeline_not_ready`), one acquire
//!   load: what the caller does then (skip, bind a fallback) is the policy of `shader`. Nothing
//!   waits.
//! - **The counters of C-3** and `mark_loading_done`: a pipeline asked after the end of the
//!   loading counts in `created_after_load`, and the module says it (`gpu.pipeline.created_after_load`).
//! - **The end of a creation wakes who waits for it** (`watch_pipeline_ends`), a module by its
//!   point of service (`watch_pipeline_ends_for`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1): never a polling.
//! - **A pipeline is given back** by `release_pipeline` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2): its native object
//!   by the queue of the retirements, after the last submission that may bind it.
//! - **The cache of the driver** is read at the opening, written at the end of the loading and at
//!   the close, by one work that holds it alone while no creation runs (`cache.rs`).

pub(crate) mod cache;
pub(crate) mod desc;
pub(crate) mod key;
pub(crate) mod shape_list;
pub(crate) mod state;

use core::mem;
use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock, RwLockWriteGuard, TryLockError, Weak};

use t3dd_base::sync::{MutexThroughPoison, RwLockThroughPoison};
use t3dd_base::{MonotonicClock, NanoDuration};
use t3dd_collections::{BoundedQueue, ContentHash, FastMap, NameId};
use t3dd_frame::conductor::WakeHandle;
use t3dd_journal::journal;
use t3dd_module::{
    BackgroundContext, BackgroundStep, BackgroundWork, JobPriority, JobTraits, ModuleOpener,
    ServiceRequester,
};

use crate::backend::DeviceBackend;
use crate::backend::objects::NativeSlot;
use crate::device::GpuDevice;
use crate::memory::kinds::TextureFormat;
use crate::model::error::GpuError;
use crate::model::handles::PipelineId;
use crate::model::identity::DriverIdentity;
use crate::module::GPU_CHANNEL;
use crate::pipeline::cache::CacheLoad;
use crate::pipeline::desc::{
    ConstantValue, FixedState, PieceUse, PipelineDesc, PipelineFallbacks, PipelineKind,
    PipelineReads, SIGNATURE_BYTES, STAGE_SLOTS, SealedArtifact, StageEntry,
    TARGET_SHAPE_COLORS_U32, TargetShape, VerifiedPackage,
};
use crate::pipeline::state::{
    EndWake, EndWatchers, PipelineCountsReading, PipelineEnds, PipelineEntry, PipelineState,
    PipelineTable,
};
use crate::retire::widen;
use crate::settings::pipeline::{GpuPipelineCacheSettings, PipelineOptions};
use crate::settings::tape::WORD_BYTES;

/// A stage of a creation, owned: its bytes shared by every creation of the same artifact (one
/// copy per artifact, `ArtifactBytes`), its package shared.
struct OwnedStage {
    bytes: Arc<[u8]>,
    package: VerifiedPackage,
    index: u32,
    entry: NameId,
}

impl OwnedStage {
    fn of(stage: &StageEntry<'_>, bytes: &ArtifactBytes) -> Self {
        Self {
            bytes: bytes.shared(&stage.artifact),
            package: stage.artifact.package.share(),
            index: stage.artifact.index,
            entry: stage.entry,
        }
    }

    fn lent(&self) -> StageEntry<'_> {
        StageEntry {
            artifact: SealedArtifact {
                bytes: &self.bytes,
                package: &self.package,
                index: self.index,
            },
            entry: self.entry,
        }
    }
}

/// An artifact, by the hash of the table of its package and its index in it.
type ArtifactKey = (ContentHash, u32);

/// The key of `artifact`.
fn artifact_key(artifact: &SealedArtifact<'_>) -> ArtifactKey {
    (artifact.package.table_hash(), artifact.index)
}

/// The bytes of the artifacts of the creations not yet made, one copy per artifact (constat M1 of
/// the conformity): known by their `ArtifactKey`, held weakly; the entry of an artifact is
/// removed as the last creation that holds its bytes ends, so that a weak reference never keeps
/// the copy of bytes no creation needs (a `Weak` keeps the allocation of its `Arc`).
#[derive(Default)]
struct ArtifactBytes {
    by_artifact: Mutex<FastMap<ArtifactKey, Weak<[u8]>>>,
}

impl ArtifactBytes {
    /// The bytes of `artifact`, shared with every creation of it still waiting; copied once when
    /// none holds them. Bytes given under the same artifact but not equal are copied apart: the
    /// realization compares each copy with the table. A request never waits for the lock (it may
    /// come during an image): held by another thread, the bytes are copied apart, unshared. The
    /// lock is held for a look-up or an insertion only: the comparison and the copy run outside it.
    fn shared(&self, artifact: &SealedArtifact<'_>) -> Arc<[u8]> {
        let key = artifact_key(artifact);
        let found = self
            .try_held()
            .and_then(|held| held.get(&key).and_then(Weak::upgrade));
        if let Some(bytes) = found
            && *bytes == *artifact.bytes
        {
            return bytes;
        }
        let bytes: Arc<[u8]> = Arc::from(artifact.bytes);
        // Written only over an entry absent or dead: bytes not equal under a live artifact are
        // copied apart and leave the shared copy in place.
        if let Some(mut held) = self.try_held()
            && held
                .get(&key)
                .is_none_or(|shared| shared.strong_count() == 0)
        {
            held.insert(key, Arc::downgrade(&bytes));
        }
        bytes
    }

    /// The map, unless another thread holds it.
    fn try_held(&self) -> Option<MutexGuard<'_, FastMap<ArtifactKey, Weak<[u8]>>>> {
        self.by_artifact.try_locked()
    }

    /// Lets `creation` go, and forgets the artifacts of its stages no creation holds any more.
    fn let_go(&self, creation: Box<Creation>) {
        let keys = creation.kind.artifact_keys();
        drop(creation);
        let mut held = self.by_artifact.locked();
        for key in keys.iter().flatten() {
            if held.get(key).is_some_and(|bytes| bytes.strong_count() == 0) {
                held.remove(key);
            }
        }
    }

    /// Forgets every artifact no creation holds any more, in one pass under the lock.
    fn forget_unheld(&self) {
        self.by_artifact
            .locked()
            .retain(|_, bytes| bytes.strong_count() > 0);
    }

    /// The artifacts it keeps bytes of now.
    #[cfg(test)]
    fn kept(&self) -> usize {
        self.by_artifact.locked().len()
    }
}

/// The sort and the stages of a creation, owned.
enum OwnedKind {
    Render {
        vertex: OwnedStage,
        fragment: Option<OwnedStage>,
    },
    Mesh {
        task: Option<OwnedStage>,
        mesh: OwnedStage,
        fragment: Option<OwnedStage>,
    },
    Compute {
        kernel: OwnedStage,
        group: [u32; t3dd_gpu_words::GROUP_AXES],
    },
    Tile {
        tile: OwnedStage,
    },
}

impl OwnedKind {
    fn of(kind: &PipelineKind<'_>, bytes: &ArtifactBytes) -> Self {
        let own = |stage: &StageEntry<'_>| OwnedStage::of(stage, bytes);
        match kind {
            PipelineKind::Render { vertex, fragment } => Self::Render {
                vertex: own(vertex),
                fragment: fragment.as_ref().map(own),
            },
            PipelineKind::Mesh {
                task,
                mesh,
                fragment,
            } => Self::Mesh {
                task: task.as_ref().map(own),
                mesh: own(mesh),
                fragment: fragment.as_ref().map(own),
            },
            PipelineKind::Compute { kernel, group } => Self::Compute {
                kernel: own(kernel),
                group: *group,
            },
            PipelineKind::Tile { tile } => Self::Tile { tile: own(tile) },
        }
    }

    /// The artifacts of its stages.
    fn artifact_keys(&self) -> [Option<ArtifactKey>; STAGE_SLOTS] {
        self.lent()
            .stage_slots()
            .map(|stage| stage.map(|stage| artifact_key(&stage.artifact)))
    }

    fn lent(&self) -> PipelineKind<'_> {
        match self {
            Self::Render { vertex, fragment } => PipelineKind::Render {
                vertex: vertex.lent(),
                fragment: fragment.as_ref().map(OwnedStage::lent),
            },
            Self::Mesh {
                task,
                mesh,
                fragment,
            } => PipelineKind::Mesh {
                task: task.as_ref().map(OwnedStage::lent),
                mesh: mesh.lent(),
                fragment: fragment.as_ref().map(OwnedStage::lent),
            },
            Self::Compute { kernel, group } => PipelineKind::Compute {
                kernel: kernel.lent(),
                group: *group,
            },
            Self::Tile { tile } => PipelineKind::Tile { tile: tile.lent() },
        }
    }
}

/// A creation asked and not yet run: its handle and its description, owned. Made at the request,
/// off the image; its stages hold the bytes until the native object is made.
struct Creation {
    id: PipelineId,
    name: NameId,
    kind: OwnedKind,
    constants: Box<[ConstantValue]>,
    fixed: FixedState,
    targets: TargetShape,
    push_bytes: u32,
    reads: PipelineReads,
    pieces: PieceUse,
    fallbacks: PipelineFallbacks,
    account: t3dd_alloc::MemoryAccount,
}

impl Creation {
    /// Makes the native object on `backend`: its description lent, its reads moved into it and
    /// nothing copied.
    fn make(&mut self, backend: &dyn DeviceBackend) -> Result<NativeSlot, GpuError> {
        let reads = mem::take(&mut self.reads);
        let desc = PipelineDesc {
            name: self.name,
            kind: self.kind.lent(),
            constants: &self.constants,
            fixed: self.fixed,
            targets: self.targets,
            push_bytes: self.push_bytes,
            reads,
            pieces: self.pieces,
            fallbacks: self.fallbacks,
            account: self.account,
        };
        backend.create_pipeline(&desc)
    }
}

/// A work counted in a call of the driver (`PipelineShared::calling`) while it lives.
struct CallingGuard<'a>(&'a AtomicU32);

impl Drop for CallingGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Forgets, as a step unwinds, the artifacts no creation holds any more.
struct ForgetOnUnwind<'a>(&'a ArtifactBytes);

impl Drop for ForgetOnUnwind<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.forget_unheld();
        }
    }
}

/// Who posts the works that create.
enum Poster {
    /// No module: every creation is refused, said by its state.
    Unarmed,
    /// The module `gpu`, for the life that opened the device.
    Module(ModuleOpener),
    /// The tests of the crate, the conformance suite and the tests of a realization run each step
    /// themselves (`create_pipeline_now`).
    #[cfg(any(test, feature = "conformance"))]
    Manual,
    /// The tests of the crate: every post refused with this code, as the module refuses one (past
    /// `module.background_per_module`: `module.background_busy`), the work dropped in the post.
    #[cfg(test)]
    Refusing(t3dd_base::ErrorCode),
}

/// Why the creations still asked are refused: no work may ever make them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NoWork {
    /// The device was opened outside the module `gpu`: nothing posts its works.
    Unarmed,
    /// The life of the module that opened the device ended, or the scheduler stops.
    Stopped,
    /// The device closed.
    Closed,
    /// The scheduler refused the post for good, by this code (a table of works full, no worker of
    /// service, …): only `module.background_busy` waits for the end of a work.
    Refused(t3dd_base::ErrorCode),
}

/// What a refusal of a post by `code` means for the creations waiting: `Ok` while they may wait
/// (`module.background_busy`: a work held by the module ends at node S3, which posts again); `Err`
/// for good, any other code (constat A of the review of the conformity).
fn refused_post(code: t3dd_base::ErrorCode) -> Result<bool, NoWork> {
    if code == t3dd_module::codes::BACKGROUND_BUSY {
        Ok(false)
    } else if code == t3dd_tasks::codes::OWNER_REVOKED || code == t3dd_tasks::codes::STOPPING {
        Err(NoWork::Stopped)
    } else {
        Err(NoWork::Refused(code))
    }
}

impl NoWork {
    /// The refusal of a creation for this reason.
    const fn refusal(self) -> GpuError {
        GpuError::PathBlocked {
            capability: "pipeline_creation",
            reason: match self {
                Self::Unarmed => {
                    "the device was opened outside the module gpu: no work of the background makes its pipelines"
                }
                Self::Stopped => {
                    "the module gpu that opened the device stopped: no work of the background may make it"
                }
                Self::Closed => "the device closed before its pipeline was made",
                // The code the scheduler refused the post with.
                Self::Refused(code) => code.as_str(),
            },
        }
    }
}

thread_local! {
    /// Set on the thread that posts a work that creates, for the time of the post: a work dropped
    /// there is one the module refused at its post, never a cancel.
    static POSTING: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// What a step of a work that creates did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CreationStep {
    /// A creation ran.
    Ran,
    /// None waits.
    Empty,
    /// The cache is being written: the creations wait for its end.
    Held,
}

/// The cache of the driver as the layer holds it: the lock that keeps the creations off it while
/// it is written, the request of a writing, what its reading at the opening gave.
struct CacheHold {
    /// Read by each creation, written by the work that writes the cache: no creation runs on the
    /// cache while it is written (P103).
    lock: RwLock<()>,
    /// A writing is asked: the works that create take no new creation, so that it is not starved.
    wanted: AtomicBool,
    /// A creation made a pipeline since the last writing.
    dirty: AtomicBool,
    /// The end of the loading asked a writing, once the creations asked before it are made.
    after_loading: AtomicBool,
    /// The settings `gpu.pipeline_cache.*` in force.
    settings: Mutex<GpuPipelineCacheSettings>,
    /// What its reading at the opening gave.
    loaded: CacheLoad,
}

/// What the pipelines of a device share with the works that create them.
pub(crate) struct PipelineShared {
    /// The table.
    pub(crate) table: PipelineTable,
    /// The creations asked and not yet taken: one per slot at most, never full.
    queue: BoundedQueue<Box<Creation>>,
    /// The works that create, running.
    running: AtomicU32,
    /// Those of them in a call of the driver now: the others are free to take a creation.
    calling: AtomicU32,
    /// The works that create at most (`gpu.pipeline.creation_works`).
    works: u32,
    /// Who posts them.
    poster: Mutex<Poster>,
    /// A post of a work was refused since the last post that succeeded or the last end of a work
    /// (or of a loading), said once.
    refusal_said: AtomicBool,
    /// The device closed: no creation runs any more, and every one asked is refused.
    closed: AtomicBool,
    /// The watchers of the ends.
    pub(crate) ends: EndWatchers,
    /// Pipelines were given back since the last service point of the objects, which wakes the
    /// watchers once for all of them (`serve_objects`).
    pub(crate) given_back: AtomicBool,
    /// The bytes of the artifacts of the creations waiting, one copy per artifact.
    artifact_bytes: ArtifactBytes,
    /// The ends a watcher holds.
    ends_per_watcher: NonZeroUsize,
    /// The cache of the driver.
    cache: CacheHold,
    /// The identity of the driver, the key of its cache.
    identity: DriverIdentity,
    /// The clock of the engine: the times of the creations.
    clock: MonotonicClock,
    /// The realization, weakly: the device alone holds it, so that it ends after the parts of the
    /// device and before its system, on the thread the device ends on (constat G3 of the review).
    /// A creation holds it only for its call, under the lock of the cache, which the close of the
    /// device waits for.
    backend: Weak<dyn DeviceBackend>,
}

/// The part of a device that holds its pipelines.
pub(crate) struct Pipelines {
    pub(crate) shared: Arc<PipelineShared>,
}

impl Pipelines {
    /// The pipelines of a device of `backend`, of `capacity` slots, reading `options`; its cache
    /// read at once, off the image.
    ///
    /// # Errors
    ///
    /// `gpu.processor_memory_refused` when its table is refused; `gpu.setting_out_of_range` for
    /// a setting outside its range.
    pub(crate) fn new(
        capacity: u32,
        options: &PipelineOptions,
        identity: DriverIdentity,
        clock: MonotonicClock,
        backend: &Arc<dyn DeviceBackend>,
    ) -> Result<Self, GpuError> {
        let works = options.creation_works()?.get();
        let ends_per_watcher = options.ends_per_watcher()?;
        // The settings of the cache are read only when it is on: a cache off reads none of them.
        let loaded = if options.cache_folder.is_some() {
            options.cache.keep()?;
            options.cache.set_max_bytes()?;
            options.cache.first_bytes()?;
            options.cache.orphan_age()?;
            backend.load_pipeline_cache(&identity, &options.cache)
        } else {
            CacheLoad::Off
        };
        if let CacheLoad::Refused(refusal) = loaded {
            journal!(
                info,
                GPU_CHANNEL,
                "the cache of pipelines of the driver was refused ({}): it starts empty",
                refusal.as_str()
            );
        }
        let slots = NonZeroUsize::new(widen(capacity)).unwrap_or(NonZeroUsize::MIN);
        Ok(Self {
            shared: Arc::new(PipelineShared {
                table: PipelineTable::new(capacity)?,
                queue: BoundedQueue::new(slots),
                running: AtomicU32::new(0),
                calling: AtomicU32::new(0),
                works,
                poster: Mutex::new(Poster::Unarmed),
                refusal_said: AtomicBool::new(false),
                closed: AtomicBool::new(false),
                given_back: AtomicBool::new(false),
                ends: EndWatchers::default(),
                artifact_bytes: ArtifactBytes::default(),
                ends_per_watcher,
                cache: CacheHold {
                    lock: RwLock::new(()),
                    wanted: AtomicBool::new(false),
                    dirty: AtomicBool::new(false),
                    after_loading: AtomicBool::new(false),
                    settings: Mutex::new(options.cache.clone()),
                    loaded,
                },
                identity,
                clock,
                backend: Arc::downgrade(backend),
            }),
        })
    }
}

impl Pipelines {
    /// Closes the pipelines as the device ends, first of all its parts (`impl Drop for
    /// GpuDevice`), on the thread it ends on (its watcher's, never a worker of the image): the
    /// creation running ends first (the close takes the lock of the cache it holds), the cache is
    /// written when a creation made a pipeline since its last writing, and every creation still
    /// asked is refused; no work reaches the realization nor any part of the device after. The
    /// memory of the native objects still held leaves their accounts: the realization gives them
    /// back as it ends. Once: a second call does nothing.
    pub(crate) fn close(&self) {
        let shared = &self.shared;
        let guard = shared.cache_alone();
        if shared.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        if shared.cache_to_write() {
            shared.write_cache_held();
        }
        drop(guard);
        shared.fail_waiting(NoWork::Closed);
        shared.table.give_back_accounts();
    }
}

/// The work of the background that makes pipelines: one creation per step, as long as some wait.
/// It holds a place among the works running from its post to its end, which it gives back once
/// whatever the end: `Done`, cancelled before or during a step, or a step that panicked, when the
/// work drops (constat G2 of the review).
struct CreationWork {
    /// What it makes pipelines for; let go as it answers `Done`.
    shared: Option<Arc<PipelineShared>>,
    /// The creation its step runs, ended `Failed` if the step panics.
    running: Option<PipelineId>,
}

impl CreationWork {
    /// A work posted for `shared`, its place taken.
    fn new(shared: &Arc<PipelineShared>) -> Self {
        Self {
            shared: Some(Arc::clone(shared)),
            running: None,
        }
    }

    /// One step, `cancelled` as its context says.
    fn advance(&mut self, cancelled: bool) -> BackgroundStep {
        let Some(shared) = &self.shared else {
            return BackgroundStep::Done;
        };
        if cancelled {
            self.leave(Leaving::Cancelled);
            return BackgroundStep::Done;
        }
        match shared.run_one(&mut self.running) {
            CreationStep::Ran => BackgroundStep::Continue,
            CreationStep::Held => {
                self.leave(Leaving::Held);
                BackgroundStep::Done
            }
            CreationStep::Empty => {
                // Its place given back first, then taken again for a creation pushed meanwhile,
                // which saw this work running and posted none: never a creation left behind.
                shared.leave();
                if shared.retake() {
                    BackgroundStep::Continue
                } else {
                    // The place is given back already: the work lets the pipelines go.
                    self.shared = None;
                    BackgroundStep::Done
                }
            }
        }
    }

    /// Gives its place back, once, for `why`: on a panic, ending `Failed` the creation it
    /// stopped; the last work that leaves on a cancel refuses the creations still asked, none
    /// would be made.
    fn leave(&mut self, why: Leaving) {
        if let Some(shared) = self.shared.take() {
            if let Some(id) = self.running.take()
                && why == Leaving::Panicked
            {
                shared.finish(
                    id,
                    Err(GpuError::NativeRefused {
                        object: "a pipeline: its creation stopped in the middle (a panic)",
                    }),
                    None,
                );
            }
            if shared.leave() == 0 && why == Leaving::Cancelled {
                shared.fail_waiting(NoWork::Stopped);
            }
        }
    }
}

/// Runs `post` with the thread marked posting: a work dropped in it was refused at its post. The
/// mark is put down by a guard, a panic of the post included.
fn posting<R>(post: impl FnOnce() -> R) -> R {
    let _posting = PostingMark::set();
    post()
}

/// The mark of a post on this thread while it lives.
struct PostingMark;

impl PostingMark {
    fn set() -> Self {
        POSTING.with(|marked| marked.set(true));
        Self
    }
}

impl Drop for PostingMark {
    fn drop(&mut self) {
        POSTING.with(|marked| marked.set(false));
    }
}

/// Why a work that creates leaves without its `Done`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Leaving {
    /// The cache is being written, or the device closed: the creations wait for the works posted
    /// again.
    Held,
    /// Cancelled, before or between its steps.
    Cancelled,
    /// A step panicked: the creation it ran is failed.
    Panicked,
    /// Refused at its post (the works of the module all held, `module.background_busy`): the
    /// creations wait for the end of a work, at node S3, where the works are posted again
    /// (constat G1 of the conformity).
    RefusedAtPost,
}

impl BackgroundWork for CreationWork {
    fn step(&mut self, ctx: &BackgroundContext<'_>) -> BackgroundStep {
        self.advance(ctx.is_cancelled())
    }

    fn name(&self) -> &'static str {
        "gpu.pipeline.create"
    }
}

impl Drop for CreationWork {
    /// A work dropped without its `Done` gives its place back here: dropped as a step panics (the
    /// thread unwinds), it is a panic; otherwise its work was cancelled before or between its
    /// steps, or refused at its post. The module posts the works again at node S3, where every end
    /// of a work comes back.
    fn drop(&mut self) {
        let why = if std::thread::panicking() {
            Leaving::Panicked
        } else if POSTING.with(core::cell::Cell::get) {
            Leaving::RefusedAtPost
        } else {
            Leaving::Cancelled
        };
        self.leave(why);
    }
}

/// The work of the background that writes the cache of the driver, alone on it.
struct CacheWork {
    shared: Arc<PipelineShared>,
}

impl BackgroundWork for CacheWork {
    fn step(&mut self, _ctx: &BackgroundContext<'_>) -> BackgroundStep {
        if self.shared.cache_to_write() {
            self.shared.store_cache();
        }
        BackgroundStep::Done
    }

    fn name(&self) -> &'static str {
        "gpu.pipeline_cache.write"
    }
}

impl PipelineShared {
    /// Whether the cache of the driver is to be written: read at the opening by a realization that
    /// keeps one, and a creation ran since its last writing.
    fn cache_to_write(&self) -> bool {
        !matches!(self.cache.loaded, CacheLoad::Unsupported | CacheLoad::Off)
            && self.cache.dirty.load(Ordering::Acquire)
    }

    fn poster(&self) -> MutexGuard<'_, Poster> {
        self.poster.locked()
    }

    /// The traits of the works that create: a person waits for the loading; after it, an
    /// ordinary work.
    fn creation_traits(&self) -> JobTraits {
        JobTraits {
            priority: if self.table.loading_done.load(Ordering::Acquire) {
                JobPriority::Normal
            } else {
                JobPriority::Interactive
            },
            blocking: false,
            indivisible: true,
            // A creation is a step of preparation: during a window of preparation, the helpers
            // of preparation take it besides the workers of service (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
            // `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` point 4 (a), `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1).
            preparation: true,
        }
    }

    /// Runs one creation waiting, unless the cache is being written or the device closed;
    /// `running` names it while its call runs.
    pub(crate) fn run_one(&self, running: &mut Option<PipelineId>) -> CreationStep {
        if self.cache.wanted.load(Ordering::Acquire) {
            return CreationStep::Held;
        }
        let guard = match self.cache.lock.try_read() {
            Ok(guard) => guard,
            Err(TryLockError::WouldBlock) => return CreationStep::Held,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
        };
        // Read under the lock: the close of the device sets it holding the lock.
        if self.closed.load(Ordering::Acquire) {
            return CreationStep::Held;
        }
        let Some(backend) = self.backend.upgrade() else {
            return CreationStep::Held;
        };
        // Counted in a call before the creation leaves the queue (`SeqCst`, the one order of the
        // queue's own operations): a work posted for a creation pushed meanwhile never counts this
        // one as free; given back as it drops, the queue empty, the call ended or a panic in it.
        let calling = self.calling_guard();
        // Dropped after the creation, a panic of its call included: the bytes of its artifacts
        // dropped as it unwinds leave no dead entry (constat D).
        let _forget = ForgetOnUnwind(&self.artifact_bytes);
        let Some(mut creation) = self.queue.pop() else {
            return CreationStep::Empty;
        };
        *running = Some(creation.id);
        let started = self.clock.now();
        let made = creation.make(backend.as_ref());
        drop(calling);
        let bytes = made
            .as_ref()
            .ok()
            .and_then(|native| backend.pipeline_bytes(*native));
        drop(backend);
        drop(guard);
        let took = self.clock.now().saturating_since(started);
        if made.is_ok() {
            self.cache.dirty.store(true, Ordering::Release);
        }
        self.table.end(creation.id, made, Some(took), bytes);
        // Ended in the table: a panic of what follows fails no pipeline made.
        *running = None;
        // The bytes of its artifacts are given back here, on the worker of service.
        let id = creation.id;
        self.artifact_bytes.let_go(creation);
        self.ends.tell(id);
        CreationStep::Ran
    }

    /// Ends the creation of `id` in the table, and tells the watchers.
    fn finish(
        &self,
        id: PipelineId,
        made: Result<NativeSlot, GpuError>,
        took: Option<NanoDuration>,
    ) {
        self.table.end(id, made, took, None);
        self.ends.tell(id);
    }

    /// Ends the creation of `id` refused before any call of the driver.
    fn refuse(&self, id: PipelineId, refusal: GpuError) {
        self.finish(id, Err(refusal), None);
    }

    /// A work counted in a call of the driver until the guard drops.
    fn calling_guard(&self) -> CallingGuard<'_> {
        self.calling.fetch_add(1, Ordering::SeqCst);
        CallingGuard(&self.calling)
    }

    /// A work that found nothing to create and gave its place back: whether it takes a place again
    /// for a creation asked meanwhile.
    fn retake(&self) -> bool {
        !self.queue.is_empty() && self.enter()
    }

    /// A work leaves: the works still running.
    fn leave(&self) -> u32 {
        self.running
            .fetch_sub(1, Ordering::AcqRel)
            .saturating_sub(1)
    }

    /// A place of a work taken, while one is free and fewer works are free (running, not in a call
    /// of the driver) than creations wait: a creation asked while the others are in their calls
    /// gets a work of its own at once (constat 1 of the second round of the review), and never a
    /// work posted for nothing. The count of the calls is read apart: at worst a work too many,
    /// which finds nothing and leaves.
    fn enter(&self) -> bool {
        // The creations waiting read first, then the calls: a creation taken between the two
        // reads counts in a call already (`calling_guard`), never twice as waiting and free.
        let waiting = t3dd_base::saturated_u32(self.queue.len());
        let calling = self.calling.load(Ordering::SeqCst);
        self.running
            .try_update(Ordering::AcqRel, Ordering::Acquire, |running| {
                (running < self.works && running.saturating_sub(calling) < waiting)
                    .then_some(running + 1)
            })
            .is_ok()
    }

    /// Posts the works that create, up to `gpu.pipeline.creation_works`, while creations wait.
    /// Out of a step: at the request, or at node S3 after the cache was written.
    pub(crate) fn post_works(self: &Arc<Self>) {
        while !self.cache.wanted.load(Ordering::Acquire)
            && !self.closed.load(Ordering::Acquire)
            && self.enter()
        {
            let posted = match &*self.poster() {
                // The work is made before the post: a refused one gives its place back as it
                // drops.
                Poster::Module(opener) => match posting(|| {
                    opener
                        .spawn_background(Box::new(CreationWork::new(self)), self.creation_traits())
                }) {
                    Ok(_) => {
                        // Posted again: a later refusal is a new one, said again.
                        self.refusal_said.store(false, Ordering::Release);
                        Ok(true)
                    }
                    Err(error) => {
                        let meant = refused_post(error.code);
                        // Busy, said once until a post succeeds or a work ends: past
                        // `module.background_per_module` works of the module, every post until
                        // then is refused alike, and the end of a work, at node S3, posts them
                        // again (`after_work`).
                        if meant.is_ok() && !self.refusal_said.swap(true, Ordering::AcqRel) {
                            journal!(
                                warn,
                                GPU_CHANNEL,
                                "a work that creates pipelines was not posted ({}): the creations wait for the end of a work",
                                error.code
                            );
                        }
                        meant
                    }
                },
                Poster::Unarmed => {
                    self.leave();
                    Err(NoWork::Unarmed)
                }
                #[cfg(test)]
                Poster::Refusing(code) => {
                    posting(|| drop(Box::new(CreationWork::new(self))));
                    refused_post(*code)
                }
                #[cfg(any(test, feature = "conformance"))]
                Poster::Manual => {
                    self.leave();
                    return;
                }
            };
            match posted {
                Ok(true) => {}
                // Refused for now: the places held give their ends back at node S3, which posts
                // again; the creations wait, never refused.
                Ok(false) => return,
                Err(no_work) => {
                    if self.running.load(Ordering::Acquire) == 0 {
                        self.fail_waiting(no_work);
                    }
                    return;
                }
            }
        }
    }

    /// What follows the end of a work, at node S3: the works posted again while creations wait;
    /// the cache written in the background once the creations asked before the end of the loading
    /// are made.
    pub(crate) fn after_work(self: &Arc<Self>) {
        // A work or a loading ended: a refusal of a post is a new one, said again.
        self.refusal_said.store(false, Ordering::Release);
        self.post_works();
        if self.queue.is_empty()
            && self.running.load(Ordering::Acquire) == 0
            && self.cache.after_loading.swap(false, Ordering::AcqRel)
        {
            self.post_cache_writing();
        }
    }

    /// Posts the work that writes the cache, when it is to be written.
    fn post_cache_writing(self: &Arc<Self>) {
        if !self.cache_to_write() {
            return;
        }
        let traits = JobTraits {
            priority: JobPriority::Normal,
            blocking: true,
            indivisible: true,
            // The writing of the cache waits on the disk: no step of preparation.
            preparation: false,
        };
        if let Poster::Module(opener) = &*self.poster() {
            let posted = opener.spawn_background(
                Box::new(CacheWork {
                    shared: Arc::clone(self),
                }),
                traits,
            );
            if let Err(error) = posted {
                journal!(
                    warn,
                    GPU_CHANNEL,
                    "the writing of the cache of pipelines was not posted ({}): it is written at the close",
                    error.code
                );
            }
        }
    }

    /// Fails every creation waiting: no work runs, and none may ever be posted, for `why`.
    fn fail_waiting(&self, why: NoWork) {
        let refused = why.refusal();
        while let Some(creation) = self.queue.pop() {
            self.refuse(creation.id, refused);
        }
        self.artifact_bytes.forget_unheld();
    }

    /// Writes the cache of the driver now, alone on it: the creations running end first, and no
    /// new one starts until it is written. Off the image, on a work of service or at the close.
    fn store_cache(&self) {
        let guard = self.cache_alone();
        self.write_cache_held();
        drop(guard);
        self.cache.wanted.store(false, Ordering::Release);
    }

    /// The cache taken alone: the writing asked, so that no new creation starts, and its lock
    /// taken once the creation running ends.
    fn cache_alone(&self) -> RwLockWriteGuard<'_, ()> {
        self.cache.wanted.store(true, Ordering::Release);
        self.cache.lock.write_locked()
    }

    /// Writes the cache, the lock of the cache held by the caller.
    fn write_cache_held(&self) {
        let Some(backend) = self.backend.upgrade() else {
            return;
        };
        let settings = self.cache.settings.locked().clone();
        match backend.store_pipeline_cache(&self.identity, &settings) {
            Ok(_) => self.cache.dirty.store(false, Ordering::Release),
            Err(error) => journal!(
                warn,
                GPU_CHANNEL,
                "the cache of pipelines of the driver was not written ({}): it is written again at the next end of a loading or at the close",
                t3dd_base::HasErrorCode::code(&error)
            ),
        }
    }
}

/// The refusal of a pipeline that blends into a target of an integer format.
pub(crate) const BLENDED_INTEGER_TARGET: GpuError = GpuError::InvalidDescription {
    reason: "an integer target takes no blending",
};

/// The refusal of a description the layer itself makes before any native call.
fn refused_early(desc: &PipelineDesc<'_>, device: &GpuDevice) -> Option<GpuError> {
    let limits = &device.capabilities().profile().limits;
    let carried = limits.color_targets.min(TARGET_SHAPE_COLORS_U32);
    let Some(asked) = desc.targets.color_count() else {
        return Some(GpuError::InvalidDescription {
            reason: "a target of color after a missing one: the formats of color are packed from the first",
        });
    };
    if asked > carried {
        return Some(GpuError::TargetsBeyondLimit { asked, carried });
    }
    // An integer target holds bits, never a sum of two colours: on every realization.
    if let TargetShape::Fixed { colors, .. } = &desc.targets
        && colors
            .iter()
            .zip(&desc.fixed.blend)
            .any(|(color, target)| {
                target.blend.is_some() && color.is_some_and(TextureFormat::is_integer)
            })
    {
        return Some(BLENDED_INTEGER_TARGET);
    }
    let push_bytes = device.tapes.push_words.saturating_mul(WORD_BYTES);
    if desc.push_bytes > push_bytes {
        return Some(GpuError::OutOfBounds {
            what: t3dd_base::joined_text!(
                "the pushed data of a pipeline, set by ",
                crate::GpuPushSettings::PUSH_DATA_BYTES_NAME
            ),
        });
    }
    let fallbacks = [desc.fallbacks.branching, desc.fallbacks.neutral];
    if fallbacks
        .into_iter()
        .flatten()
        .any(|fallback| !device.pipelines.shared.table.is_live(fallback))
    {
        return Some(GpuError::StaleHandle {
            object: "fallback pipeline",
        });
    }
    let draws = !matches!(desc.kind, PipelineKind::Compute { .. });
    // A test of depth on a shape of targets without a format of depth: no pass could pose it.
    if draws
        && desc.fixed.depth.is_some()
        && matches!(desc.targets, TargetShape::Fixed { depth: None, .. })
    {
        return Some(GpuError::InvalidDescription {
            reason: "a test of depth on targets without a format of depth",
        });
    }
    if draws
        && (desc.fixed.stencil.is_some() || desc.fixed.samples > 1)
        && !device.backend_ref().makes_stencil_and_samples()
    {
        return Some(GpuError::StencilOrSamplesUnsupported);
    }
    if desc.pieces == PieceUse::Pieces && !device.backend_ref().carries_pipeline_pieces() {
        return Some(GpuError::PathBlocked {
            capability: "pipeline_pieces",
            reason: "the device makes no pipeline from pieces",
        });
    }
    None
}

impl GpuDevice {
    /// Asks the pipeline `desc` describes (§3.14): its handle at once, `Pending`; the native object
    /// is made off the image, by a work of the background of the module, and the pipeline ends
    /// `Ready` or `Failed { error }`, never fatal (`pipeline_state`). Refused at once, its state
    /// `Failed` before any native call: more targets than the device carries
    /// (`gpu.targets_beyond_limit`), more pushed data than `gpu.push_data_bytes`
    /// (`gpu.out_of_bounds`), a fallback that is not a live pipeline of this device
    /// (`gpu.stale_handle`), a blending into a target of an integer format
    /// (`gpu.invalid_description`), pieces on a device that makes none (`gpu.path_blocked`); every slot
    /// held: the handle of a slot that reads `gpu.table_full`. A pipeline asked after
    /// `mark_loading_done` counts in `created_after_load` (C-3). Off the image: it copies the
    /// bytes of its artifacts once, and posts a work while fewer than `gpu.pipeline.creation_works`
    /// run.
    pub fn create_pipeline(&self, desc: &PipelineDesc<'_>) -> PipelineId {
        let shared = &self.pipelines.shared;
        let after_load = shared.table.loading_done.load(Ordering::Acquire);
        // Counted before any refusal, a full table's included: an ask is an ask (C-3).
        shared.table.counts.asked.fetch_add(1, Ordering::Relaxed);
        if after_load {
            shared
                .table
                .counts
                .after_load
                .fetch_add(1, Ordering::Relaxed);
            // The module says it at its service point (`gpu.pipeline.created_after_load`).
            self.objects.ask_service();
        }
        let entry = PipelineEntry {
            name: desc.name,
            sort: desc.kind.sort(),
            targets: desc.targets,
            reads: desc.reads.clone(),
            fallbacks: desc.fallbacks,
            account: desc.account,
            after_load,
            took: None,
            bytes: None,
            error: None,
            fallback_users: 0,
        };
        let Some(id) = shared.table.take(entry) else {
            // Never told in the ring of a watcher: the handle names no creation of its own, shared
            // by every refusal of a full table; the caller reads its state `Failed` at once.
            shared.table.counts.failed.fetch_add(1, Ordering::Relaxed);
            return PipelineTable::full_table_id();
        };
        if let Some(refusal) = refused_early(desc, self) {
            shared.refuse(id, refusal);
            return id;
        }
        let creation = Box::new(Creation {
            id,
            name: desc.name,
            kind: OwnedKind::of(&desc.kind, &shared.artifact_bytes),
            constants: desc.constants.into(),
            fixed: desc.fixed,
            targets: desc.targets,
            push_bytes: desc.push_bytes,
            reads: desc.reads.clone(),
            pieces: desc.pieces,
            fallbacks: desc.fallbacks,
            account: desc.account,
        });
        // The queue holds one place per slot of the table, and a slot holds at most one creation
        // waiting: a pipeline pending is never given back (`gpu.pipeline_in_use`), so its slot is
        // taken again only once its creation left the queue. Never full.
        if let Err(refused) = shared.queue.push(creation) {
            drop(refused);
            shared.artifact_bytes.forget_unheld();
            shared.refuse(
                id,
                GpuError::TableFull {
                    table: "creations of pipelines",
                    capacity: t3dd_base::noise::saturated_u32(shared.queue.capacity()),
                    setting: crate::GpuHandleSettings::MAX_PIPELINES_NAME,
                },
            );
            return id;
        }
        shared.post_works();
        id
    }

    /// What the pipeline `id` is now: one acquire load, and the entry for a failure.
    pub fn pipeline_state(&self, id: PipelineId) -> PipelineState {
        self.pipelines.shared.table.state(id)
    }

    /// Whether the module `gpu`, at the first closing of the window of loading, said the
    /// loading ended (`mark_loading_done`, C-3): one acquire load, what
    /// a module reads so that its end of the loading is the layer's (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3).
    pub fn loading_done(&self) -> bool {
        self.pipelines
            .shared
            .table
            .loading_done
            .load(Ordering::Acquire)
    }

    /// The table's word for `id`, for a recording: `gpu.pipeline_not_ready` while it is pending
    /// or failed.
    #[inline]
    pub(crate) fn check_pipeline_ready(&self, id: PipelineId) -> Result<(), GpuError> {
        self.pipelines.shared.table.check_ready(id)
    }

    /// What the pipeline `id` reads of the indices of resources (G-S2): shared, without a copy nor
    /// an allocation, off the image (the compilation of a shape of the graph of rendering).
    /// `gpu.stale_handle` for a handle no slot holds.
    ///
    /// # Errors
    ///
    /// `gpu.stale_handle`.
    pub fn pipeline_reads(&self, id: PipelineId) -> Result<PipelineReads, GpuError> {
        self.pipeline_entry(id, |entry| entry.reads.clone())
    }

    /// The targets the pipeline `id` writes (G-S2), off the image.
    ///
    /// # Errors
    ///
    /// `gpu.stale_handle`.
    pub fn pipeline_targets(&self, id: PipelineId) -> Result<TargetShape, GpuError> {
        self.pipeline_entry(id, |entry| entry.targets)
    }

    /// The two fallbacks given with the pipeline `id` (G-S2), off the image.
    ///
    /// # Errors
    ///
    /// `gpu.stale_handle`.
    pub fn pipeline_fallbacks(&self, id: PipelineId) -> Result<PipelineFallbacks, GpuError> {
        self.pipeline_entry(id, |entry| entry.fallbacks)
    }

    /// What `read` reads of the entry of `id`: `gpu.stale_handle` for a handle no slot holds.
    fn pipeline_entry<R>(
        &self,
        id: PipelineId,
        read: impl FnOnce(&PipelineEntry) -> R,
    ) -> Result<R, GpuError> {
        self.pipelines
            .shared
            .table
            .read_entry(id, read)
            .ok_or(GpuError::StaleHandle { object: "pipeline" })
    }

    /// Verifies the signed table of a package of shaders (§3.14): its signature under the key of
    /// the build, by the boundary of the realization; the package verified, its artifacts may be
    /// given to `create_pipeline`. Off the image, once per package.
    ///
    /// # Errors
    ///
    /// `gpu.artifact_unsealed` for a signature that does not verify, a table of another form or
    /// that names a capability nobody knows; `gpu.path_blocked` on a realization that verifies no
    /// package yet.
    pub fn verify_package(
        &self,
        table: &[u8],
        signature: &[u8; SIGNATURE_BYTES],
    ) -> Result<VerifiedPackage, GpuError> {
        self.backend_ref().verify_package(table, signature)
    }

    /// Gives the API an archive of pipelines prepared off the game and sealed as an artifact
    /// (§3.14, F27, P118): its bytes compared with its table before the API reads them. Off the
    /// image, at the loading.
    ///
    /// # Errors
    ///
    /// `gpu.artifact_unsealed` for an archive outside its seal: nothing is given to the API;
    /// `gpu.path_blocked` on a realization that reads no archive yet.
    pub fn load_archive(&self, archive: &SealedArtifact<'_>) -> Result<(), GpuError> {
        self.backend_ref().load_sealed_archive(archive)
    }

    /// Whether the device makes a pipeline from pieces made apart (`PieceUse::Pieces`): Vulkan's
    /// libraries of pipelines, Metal 4's pipelines specialized from an unspecialized one, Direct3D
    /// 12's partial programs, where the device carries them.
    pub fn carries_pipeline_pieces(&self) -> bool {
        self.backend_ref().carries_pipeline_pieces()
    }

    /// Says the loading ended (C-3): every pipeline asked from now on counts in
    /// `created_after_load`. Called by the module `gpu` at the first closing of the
    /// window of loading; the watchers of the ends
    /// are woken, so that a module reads it at once (`loading_done`); the cache of the driver is
    /// written then, by a work of the background. Once: a second call does nothing.
    pub fn mark_loading_done(&self) {
        let shared = &self.pipelines.shared;
        if shared.table.loading_done.swap(true, Ordering::AcqRel) {
            return;
        }
        shared.ends.wake_all(false);
        // Written once the creations asked before are made: now if none waits, else at the end
        // of the last work that makes them (`after_work`, node S3).
        shared.cache.after_loading.store(true, Ordering::Release);
        shared.after_work();
    }

    /// The ends of the creations, from now on, for a watcher with a thread of its own, woken by
    /// `wake` at each end (a tool); a module, which has none, takes `watch_pipeline_ends_for`.
    pub fn watch_pipeline_ends(&self, wake: WakeHandle) -> PipelineEnds {
        let shared = &self.pipelines.shared;
        shared
            .ends
            .watch(shared.ends_per_watcher, EndWake::Thread(wake))
    }

    /// The ends of the creations, from now on, for a module, whose point of service `requester`
    /// asks at each end (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1): the work that creates puts the pipeline in the
    /// ring of the watcher (`gpu.pipeline.ends_per_watcher` places), then asks the service, no
    /// lock and no allocation. The module reads the ring at its point of service
    /// (`PipelineEnds::take`); a ring full loses ends, said by `take`, and the module then reads
    /// the state of its creations in flight once.
    pub fn watch_pipeline_ends_for(&self, requester: ServiceRequester) -> PipelineEnds {
        let shared = &self.pipelines.shared;
        shared
            .ends
            .watch(shared.ends_per_watcher, EndWake::Service(requester))
    }

    /// What the counters of the pipelines say now (C-3).
    pub fn pipeline_counts(&self) -> PipelineCountsReading {
        self.pipelines.shared.table.counts()
    }

    /// What reading the cache of the driver at the opening gave.
    pub fn pipeline_cache_load(&self) -> CacheLoad {
        self.pipelines.shared.cache.loaded
    }

    /// Arms the creations of the device with the opener of the life of the module that opened it:
    /// the works that create are posted under its name. Off the image, at the preparation.
    pub(crate) fn arm_pipeline_creation(&self, opener: &ModuleOpener) {
        *self.pipelines.shared.poster() = Poster::Module(opener.clone());
    }

    /// Takes the settings `gpu.pipeline_cache.*` changed while the device runs: the identities
    /// kept, the largest cache and the age of an orphan, read at the next writing.
    pub(crate) fn set_pipeline_cache_settings(&self, settings: &GpuPipelineCacheSettings) {
        *self.pipelines.shared.cache.settings.locked() = settings.clone();
    }

    /// Posts again the works that create, once the cache was written: at node S3, after the end
    /// of the work that wrote it.
    pub(crate) fn resume_pipeline_creation(&self) {
        self.pipelines.shared.after_work();
    }
}

/// For the tests: a step run at the close of a device.
#[cfg(test)]
type CloseStep = Box<dyn FnOnce(&GpuDevice)>;

#[cfg(test)]
thread_local! {
    /// For the tests: what the drop of a device runs once its pipelines are closed, every other
    /// part of it still there.
    pub(crate) static AT_DEVICE_CLOSE: core::cell::Cell<Option<CloseStep>> =
        const { core::cell::Cell::new(None) };
}

/// For the tests: runs the step a test set at the close of a device, once.
#[cfg(test)]
pub(crate) fn at_device_close(device: &GpuDevice) {
    if let Some(step) = AT_DEVICE_CLOSE.with(core::cell::Cell::take) {
        step(device);
    }
}

/// The creation by hand, for the tests of the crate, the conformance suite and the tests of a
/// realization, which open their device outside the module `gpu` (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 1): under the option `conformance`, the third
/// exception of the rule of the aids of tests, so that the tests of a realization make their
/// pipelines under the profile `bridge-alloc` too.
#[cfg(any(test, feature = "conformance"))]
impl GpuDevice {
    /// For the tests: the creations are run by the test, step by step, as a work would.
    pub(crate) fn create_by_hand(&self) {
        *self.pipelines.shared.poster() = Poster::Manual;
    }

    /// For the tests: one step of a work that creates.
    pub(crate) fn creation_step(&self) -> CreationStep {
        self.pipelines.shared.run_one(&mut None)
    }

    /// Asks the pipeline `desc` describes and makes it at once, on the calling thread, by the
    /// step a work of the module would run: its handle, whose state says how its creation ended.
    /// The creations of the device are made by hand from then on. Off the image.
    pub fn create_pipeline_now(&self, desc: &PipelineDesc<'_>) -> PipelineId {
        self.create_by_hand();
        let id = self.create_pipeline(desc);
        while self.creation_step() == CreationStep::Ran {}
        id
    }
}

#[cfg(test)]
impl GpuDevice {
    /// For the tests: every post of a work refused as busy, the work dropped in its post.
    pub(crate) fn refuse_posts_as_busy(&self) {
        self.refuse_posts_with(t3dd_module::codes::BACKGROUND_BUSY);
    }

    /// For the tests: every post of a work refused with `code`, the work dropped in its post.
    pub(crate) fn refuse_posts_with(&self, code: t3dd_base::ErrorCode) {
        *self.pipelines.shared.poster() = Poster::Refusing(code);
    }

    /// For the tests: nothing posts the works, as a device opened outside the module.
    pub(crate) fn unarm(&self) {
        *self.pipelines.shared.poster() = Poster::Unarmed;
    }

    /// For the tests: writes the cache now, as the work of the end of the loading does.
    pub(crate) fn store_pipeline_cache_now(&self) {
        self.pipelines.shared.store_cache();
    }
}

#[cfg(test)]
pub(crate) mod tests;
