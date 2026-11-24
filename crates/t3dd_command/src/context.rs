//! What a handler receives: one context per class of effect (docs/design/commandes.md §3.4),
//! so a command cannot do more than its class. A context carries neither the surface nor the
//! client: a command behaves the same for a person and for an agent. The world is reached
//! through `WorldRead` and `WorldAccess`, defined here and implemented by the ECS: this crate
//! names none of its types.

use core::any::{Any, TypeId};

use t3dd_base::{ErrorCode, IdSource, TickIndex, TrackId};

use crate::codes;
use crate::endpoint::CallSource;
use crate::envelope::{UndoRef, Warnings};
use crate::error::CommandError;
use crate::history::StepSink;
use crate::ids::{DocumentId, GestureId, StepScope};
use crate::jobs::JobControl;
use crate::persist::{FileWrite, StorageCalls, StorageLog, WrittenFiles};
use crate::play::PlayStamp;
use crate::registry::Registry;

/// A world, read: implemented by the ECS for `World` and for the view of the node of reads.
/// A resource lives in a cell whose borrow must last the access: access goes through a
/// closure, never a bare reference.
pub trait WorldRead: Sync {
    /// Calls `f` with the resource of type `id`; `false` when the world has none.
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool;
    /// The concrete read view, for reads.
    fn as_any(&self) -> &dyn Any;
}

/// A world, written: `&mut World`.
pub trait WorldAccess: WorldRead + Send {
    /// Calls `f` with the resource of type `id`, to write; `false` when the world has none.
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool;
    /// The concrete world, for writes.
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

/// Calls `f` with the resource `T` of `world`, to read.
pub fn with_resource<T: 'static, R>(
    world: &dyn WorldRead,
    f: impl FnOnce(&T) -> R,
) -> Result<R, CommandError> {
    let mut f = Some(f);
    let mut out = None;
    world.with_resource(TypeId::of::<T>(), &mut |any| {
        if let (Some(value), Some(f)) = (any.downcast_ref::<T>(), f.take()) {
            out = Some(f(value));
        }
    });
    out.ok_or_else(missing_state)
}

/// Calls `f` with the resource `T` of `world`, to write.
pub fn with_resource_mut<T: 'static, R>(
    world: &mut dyn WorldAccess,
    f: impl FnOnce(&mut T) -> R,
) -> Result<R, CommandError> {
    let mut f = Some(f);
    let mut out = None;
    world.with_resource_mut(TypeId::of::<T>(), &mut |any| {
        if let (Some(value), Some(f)) = (any.downcast_mut::<T>(), f.take()) {
            out = Some(f(value));
        }
    });
    out.ok_or_else(missing_state)
}

/// The state `T` a module published with the registry (`RegistryBuilder::publish`): frozen,
/// read without a lock by any command, at once on the caller's thread as in a plan, a job or
/// the end of a job. `None` when no state of that type was published.
pub fn published<T: Any>(registry: &Registry) -> Option<&T> {
    registry
        .published(TypeId::of::<T>())
        .and_then(|state| state.downcast_ref::<T>())
}

/// The error of a state the world does not hold.
fn missing_state() -> CommandError {
    CommandError::new(
        codes::UNAVAILABLE,
        t3dd_base::message!("the world of this track does not hold the state this command reads"; hint_command = "module.list"),
    )
}

/// The error of a handler that reaches files on a thread of a frame: never seen by a caller,
/// the call goes on as a job.
pub(crate) fn files_in_job() -> CommandError {
    crate::error::built(
        codes::FILES_IN_JOB,
        "files are reached in a job; the call goes on as one".to_owned(),
    )
}

/// The error of a command that reaches a world where it has none.
pub(crate) fn no_world() -> CommandError {
    CommandError::new(
        codes::UNAVAILABLE,
        t3dd_base::message!("this command needs the world of a track; call it on a track"; hint_command = "frame.track.list"),
    )
}

/// The world of a context that may have none, or the error that says so.
fn world_or_refuse<'s>(
    world: &'s mut Option<&mut dyn WorldAccess>,
) -> Result<&'s mut dyn WorldAccess, CommandError> {
    match world.as_deref_mut() {
        Some(world) => Ok(world),
        None => Err(no_world()),
    }
}

/// What every context shares: the registry, the track, the step, the warnings.
pub struct CallSite<'a> {
    pub(crate) registry: &'a Registry,
    pub(crate) track: TrackId,
    pub(crate) tick: TickIndex,
    pub(crate) warnings: &'a mut Warnings,
    pub(crate) source: Option<&'a mut CallSource>,
    pub(crate) gestures: Option<&'a mut crate::boundary::GestureTable>,
    pub(crate) steps: Option<&'a mut dyn StepSink>,
    /// The log of the operations of storage, in a job only: a thread of a frame has none.
    pub(crate) files: Option<&'a mut StorageLog>,
    /// The call: what a handler names when it acts in the caller's name (a gesture, a
    /// subscription, a job it starts).
    pub(crate) invocation: crate::ids::InvocationId,
    /// The caller of a job this call starts, drawn on the caller's thread and kept when the
    /// call goes on as a job (`files_in_job`): the job answers the caller then.
    pub(crate) spawned: Option<crate::envelope::SpawnedCall>,
}

impl CallSite<'_> {
    /// The files (docs/design/commandes.md §3.18.7). In a job, through the log of this
    /// handler; on a thread of a frame there are none: the call goes on as a job, where the
    /// handler runs again from its start. A handler therefore reaches its files before it
    /// changes anything or writes its result.
    pub fn files(&mut self) -> Result<StorageCalls<'_>, CommandError> {
        let registry = self.registry;
        match self.files.as_deref_mut() {
            Some(log) => Ok(StorageCalls::new(registry.storage(), log)),
            None => Err(files_in_job()),
        }
    }

    /// The registry, for the commands of the registry itself.
    pub fn registry(&self) -> &Registry {
        self.registry
    }

    /// The track of the call.
    pub fn track(&self) -> TrackId {
        self.track
    }

    /// The call.
    pub fn invocation(&self) -> crate::ids::InvocationId {
        self.invocation
    }

    /// The step before which the call is applied.
    pub fn tick(&self) -> TickIndex {
        self.tick
    }

    /// Adds a warning to the envelope.
    pub fn warn(&mut self, code: ErrorCode) {
        self.warnings.push(code);
    }
}

/// What an `observe` handler receives: reads only.
pub struct ObserveCtx<'a> {
    pub(crate) site: CallSite<'a>,
    pub(crate) world: Option<&'a dyn WorldRead>,
}

impl<'a> ObserveCtx<'a> {
    /// The world of the track, when the call reads one.
    pub fn world(&self) -> Option<&dyn WorldRead> {
        self.world
    }

    /// What every context shares.
    pub fn site(&mut self) -> &mut CallSite<'a> {
        &mut self.site
    }

    /// The registry.
    pub fn registry(&self) -> &Registry {
        self.site.registry
    }

    /// Calls `f` with the state `T` of a module, a resource of the world of the track.
    pub fn with_module_state<T: 'static, R>(
        &self,
        f: impl FnOnce(&T) -> R,
    ) -> Result<R, CommandError> {
        with_resource(self.world.ok_or_else(no_world)?, f)
    }
}

/// What a `control` handler receives: a state of the session.
pub struct ControlCtx<'a> {
    pub(crate) site: CallSite<'a>,
    pub(crate) world: Option<&'a mut dyn WorldAccess>,
}

impl<'a> ControlCtx<'a> {
    /// The world of the track (or, for a global command, what the service lot lends).
    pub fn world(&mut self) -> Result<&mut dyn WorldAccess, CommandError> {
        world_or_refuse(&mut self.world)
    }

    /// What every context shares.
    pub fn site(&mut self) -> &mut CallSite<'a> {
        &mut self.site
    }

    /// The registry.
    pub fn registry(&self) -> &Registry {
        self.site.registry
    }

    /// Calls `f` with the state `T` of a module, a resource of the world of the track.
    pub fn with_module_state<T: 'static, R>(
        &mut self,
        f: impl FnOnce(&mut T) -> R,
    ) -> Result<R, CommandError> {
        with_resource_mut(self.world()?, f)
    }
}

/// What an `edit` handler receives: the world of the track, the sink of steps, the source
/// of identities, the open gesture, the scope of the step.
pub struct EditCtx<'a> {
    pub(crate) site: CallSite<'a>,
    pub(crate) world: &'a mut dyn WorldAccess,
    pub(crate) steps: &'a mut dyn StepSink,
    pub(crate) ids: &'a mut IdSource,
    pub(crate) scope: StepScope,
    pub(crate) gesture: Option<(DocumentId, GestureId)>,
    pub(crate) undo: Option<UndoRef>,
    pub(crate) again: bool,
}

impl<'a> EditCtx<'a> {
    /// The world of the targeted track.
    pub fn world(&mut self) -> &mut dyn WorldAccess {
        &mut *self.world
    }

    /// Calls `f` with the state `T` of a module, a resource of the world of the track.
    pub fn with_module_state<T: 'static, R>(
        &mut self,
        f: impl FnOnce(&mut T) -> R,
    ) -> Result<R, CommandError> {
        with_resource_mut(&mut *self.world, f)
    }

    /// The source of identities: the session's, or the replayed script's.
    pub fn ids(&mut self) -> &mut IdSource {
        self.ids
    }

    /// The open gesture on `document`, if any.
    pub fn gesture(&self, document: DocumentId) -> Option<GestureId> {
        self.gesture
            .filter(|(open, _)| *open == document)
            .map(|(_, gesture)| gesture)
    }

    /// The history.
    pub fn steps(&mut self) -> &mut dyn StepSink {
        &mut *self.steps
    }

    /// The scope of the step.
    pub fn scope(&self) -> &StepScope {
        &self.scope
    }

    /// Records that the call pushed `undo`: the envelope says it.
    pub fn pushed(&mut self, undo: UndoRef) {
        self.undo = Some(undo);
    }

    /// The call is not over: it runs again at the next boundary of its track, under the same
    /// scope (one step), before any other call of that track. Its result is written by the
    /// run that ends it.
    pub fn again(&mut self) {
        self.again = true;
    }

    /// Records the step of `entry` on `document` and announces the steps the bound of the
    /// history removed (`history.trimmed`).
    pub fn record_step(
        &mut self,
        document: DocumentId,
        entry: Box<dyn crate::history::UndoEntry>,
    ) -> Result<crate::history::RecordedStep, CommandError> {
        // The step carries the revision of the document it leaves.
        let revision =
            with_resource_mut::<crate::history::OpenDocuments, _>(&mut *self.world, |documents| {
                documents.get_mut(document).map(|access| access.revision())
            })
            .ok()
            .flatten();
        let recorded = match revision {
            Some(revision) => self
                .steps
                .record_at(&self.scope, document, revision, entry)?,
            None => self.steps.record(&self.scope, document, entry)?,
        };
        if recorded.removed_steps > 0 {
            self.site.registry.history_trimmed(
                self.site.track,
                self.site.tick,
                self.scope.invocation,
                &recorded,
            );
        }
        Ok(recorded)
    }

    /// What every context shares.
    pub fn site(&mut self) -> &mut CallSite<'a> {
        &mut self.site
    }
}

/// What a `persist` handler receives: the only context that writes files.
pub struct PersistCtx<'a> {
    pub(crate) site: CallSite<'a>,
    pub(crate) world: Option<&'a mut dyn WorldAccess>,
}

impl<'a> PersistCtx<'a> {
    /// Writes files the one way a command does (docs/design/commandes.md §3.4.1):
    /// temporaries synced per `persist.sync`, previous versions kept, a resume record,
    /// folders synced before the first rename, renames, record removed. In a job: a
    /// `persist` command always runs as one.
    pub fn replace_files(&mut self, files: &[FileWrite<'_>]) -> Result<WrittenFiles, CommandError> {
        let registry = self.site.registry;
        let written = registry.replace_files(&mut self.site.files()?, files)?;
        if !written.resumed.is_empty() {
            self.site.warn(codes::WRITE_INTERRUPTED);
        }
        if !written.unreadable_records.is_empty() {
            self.site.warn(codes::RECORD_UNREADABLE);
        }
        if !written.copies_left.is_empty() {
            self.site.warn(codes::IO_FAILED);
        }
        for outcome in &written.resumed {
            registry.write_resumed(
                self.site.track,
                self.site.tick,
                self.site.invocation,
                outcome,
            );
        }
        Ok(written)
    }

    /// The case of one file.
    pub fn replace_file(
        &mut self,
        path: &crate::persist::StoragePath,
        bytes: &[u8],
    ) -> Result<WrittenFiles, CommandError> {
        self.replace_files(&[FileWrite { path, bytes }])
    }

    /// The files, to read before writing.
    pub fn files(&mut self) -> Result<StorageCalls<'_>, CommandError> {
        self.site.files()
    }

    /// The world of the track, when the command touches one.
    pub fn world(&mut self) -> Result<&mut dyn WorldAccess, CommandError> {
        world_or_refuse(&mut self.world)
    }

    /// What every context shares.
    pub fn site(&mut self) -> &mut CallSite<'a> {
        &mut self.site
    }
}

/// What a `destroy` handler receives: applied at once, all or nothing, never undone.
pub struct DestroyCtx<'a> {
    pub(crate) site: CallSite<'a>,
    pub(crate) world: Option<&'a mut dyn WorldAccess>,
}

impl<'a> DestroyCtx<'a> {
    /// The world of the track.
    pub fn world(&mut self) -> Result<&mut dyn WorldAccess, CommandError> {
        world_or_refuse(&mut self.world)
    }

    /// The files, to erase through.
    pub fn files(&mut self) -> Result<StorageCalls<'_>, CommandError> {
        self.site.files()
    }

    /// What every context shares.
    pub fn site(&mut self) -> &mut CallSite<'a> {
        &mut self.site
    }
}

/// What an `external` handler receives.
pub struct ExternalCtx<'a> {
    pub(crate) site: CallSite<'a>,
    pub(crate) world: Option<&'a mut dyn WorldAccess>,
}

impl<'a> ExternalCtx<'a> {
    /// The world of the track.
    pub fn world(&mut self) -> Result<&mut dyn WorldAccess, CommandError> {
        world_or_refuse(&mut self.world)
    }

    /// What every context shares.
    pub fn site(&mut self) -> &mut CallSite<'a> {
        &mut self.site
    }
}

/// What the handler of a game action receives: the world of the track and the stamp. No
/// wall clock, no source of identities, no surface: it depends only on the world, the
/// arguments and the stamp, so it replays and resimulates as it is.
pub struct PlayCtx<'a> {
    pub(crate) world: &'a mut dyn WorldAccess,
    pub(crate) stamp: &'a PlayStamp,
}

impl PlayCtx<'_> {
    /// The world of the track.
    pub fn world(&mut self) -> &mut dyn WorldAccess {
        &mut *self.world
    }

    /// The stamp.
    pub fn stamp(&self) -> &PlayStamp {
        self.stamp
    }
}

/// What one step of a background job receives: its control (progress, cancellation,
/// pause, checkpoints), the registry, and the storage for a job of class `persist`.
pub struct JobCtx<'a> {
    pub(crate) registry: &'a Registry,
    pub(crate) control: &'a mut JobControl,
    pub(crate) warnings: &'a mut Warnings,
}

impl JobCtx<'_> {
    /// Whether a cancellation was asked: the job stops between two steps.
    pub fn is_cancelled(&self) -> bool {
        self.control.is_cancelled(self.registry)
    }

    /// Whether a pause was asked: the step answers `Continue` and is not taken again until
    /// resumed.
    pub fn is_paused(&self) -> bool {
        self.control.is_paused(self.registry)
    }

    /// Publishes the progress: a ratio in thousandths and the index of the stage.
    pub fn progress(&mut self, permille: u32, stage: u32) {
        self.control.progress(self.registry, permille, stage);
    }

    /// The scopes of the caller that started the job: what it may do in its name.
    pub fn caller_grants(&self) -> crate::endpoint::Grants {
        self.control.grants
    }

    /// The stage the job resumes from (0 for a fresh job).
    pub fn resumed_stage(&self) -> u32 {
        self.control.resumed_stage()
    }

    /// Writes a checkpoint of a job declared `resumable = checkpoint`: the stage done and
    /// the bytes of what the job made, through `PersistCtx::replace_file`'s mechanism.
    pub fn checkpoint(&mut self, stage: u32, state: &[u8]) -> Result<(), CommandError> {
        self.registry.write_checkpoint(self.control, stage, state)
    }

    /// What the job keeps between its steps, made by `make` at its first step.
    pub fn state<T: core::any::Any + Send>(
        &mut self,
        make: impl FnOnce(&Registry) -> Result<T, CommandError>,
    ) -> Result<&mut T, CommandError> {
        if self.control.state.is_none() {
            self.control.state = Some(Box::new(make(self.registry)?));
        }
        self.control
            .state
            .as_mut()
            .and_then(|state| state.downcast_mut::<T>())
            .ok_or_else(crate::gate::internal)
    }

    /// The job waits for something to come (an answer, a file): its step answers
    /// `Continue`, and it is not taken again before a wake.
    pub fn sleep(&mut self) {
        self.control.sleeping = true;
    }

    /// The job.
    pub fn job(&self) -> crate::ids::JobId {
        self.control.id
    }

    /// The files of the job, through the log of this step: an operation that answers later
    /// stops the step, which runs again from its start once the answer is there.
    pub fn files(&mut self) -> StorageCalls<'_> {
        StorageCalls::new(self.registry.storage(), &mut self.control.storage)
    }

    /// Writes files, for a job of class `persist`.
    pub fn replace_files(&mut self, files: &[FileWrite<'_>]) -> Result<WrittenFiles, CommandError> {
        let registry = self.registry;
        let written = registry.replace_files(&mut self.files(), files)?;
        if !written.resumed.is_empty() {
            self.warnings.push(codes::WRITE_INTERRUPTED);
        }
        if !written.unreadable_records.is_empty() {
            self.warnings.push(codes::RECORD_UNREADABLE);
        }
        if !written.copies_left.is_empty() {
            self.warnings.push(codes::IO_FAILED);
        }
        for outcome in &written.resumed {
            registry.write_resumed(
                self.control.track,
                t3dd_base::TickIndex(0),
                self.control.invocation,
                outcome,
            );
        }
        Ok(written)
    }

    /// The registry.
    pub fn registry(&self) -> &Registry {
        self.registry
    }
}
