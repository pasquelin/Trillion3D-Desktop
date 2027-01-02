//! What a handler receives: one context per class of effect (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md §3.4),
//! so a command cannot do more than its class. A context carries neither the surface nor the
//! client: a command behaves the same for a person and for an agent. The world is reached
//! through `WorldRead` and `WorldAccess`, defined here and implemented by the ECS: this crate
//! names none of its types.

use core::any::{Any, TypeId};

use t3dd_base::{ErrorCode, IdSource, TickIndex, TrackId};
use t3dd_collections::ContentHash;

use crate::codes;
use crate::copies::{CopyGroup, KeptCopies};
use crate::decl::LENT_TRACKS_MOST;
use crate::endpoint::CallSource;
use crate::envelope::{UndoRef, Warnings};
use crate::error::CommandError;
use crate::history::StepSink;
use crate::ids::{DocumentId, GestureId, StepScope};
use crate::jobs::JobControl;
use crate::persist::{
    FileWrite, RemovedFiles, StorageCalls, StorageError, StorageLog, StoragePath, StorageReads,
    WrittenFiles,
};
use crate::play::PlayStamp;
use crate::registry::Registry;
use crate::settings::PersistSync;

/// A world, read: implemented by the ECS for `World` and for the view of the node of reads.
/// A resource lives in a cell whose borrow must last the access: access goes through a
/// closure, never a bare reference.
pub trait WorldRead: Sync {
    /// Calls `f` with the resource of type `id`; `false` when the world has none.
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool;
    /// The concrete read view, for reads.
    fn as_any(&self) -> &dyn Any;
    /// The worlds of other tracks this value lends to read: what the service lot lends at
    /// node S2 to the plan of a move (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.15).
    /// `None` everywhere else.
    fn lent_reads(&self) -> Option<&dyn LentReads> {
        None
    }
}

/// A world, written: `&mut World`.
pub trait WorldAccess: WorldRead + Send {
    /// Calls `f` with the resource of type `id`, to write; `false` when the world has none.
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool;
    /// The concrete world, for writes.
    fn as_any_mut(&mut self) -> &mut dyn Any;
    /// The worlds of the tracks this value lends: what the service lot lends at node S2 to a
    /// command that declares `lends_tracks` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md
    /// §3.15). `None` everywhere else.
    fn lent_worlds(&mut self) -> Option<&mut dyn LentWorlds> {
        None
    }
}

/// Why a world is not lent to a call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LendRefusal {
    /// The world of that track is not lent here: the call is played off node S2, or the lot
    /// lends no such world. The command says `command.unavailable`.
    NotLent,
    /// The world is one of a pair in motion: no world leaves or enters it. The command says
    /// so with its own code.
    PairRunning,
}

/// The worlds of the tracks the service lot lends at node S2, to write: the world of the main
/// track and the lots lent besides. A call takes two distinct worlds at once, never two
/// borrows of one world.
pub trait LentWorlds {
    /// Whether the world of `track` is lent now.
    fn has(&self, track: TrackId) -> bool;
    /// Whether the world of `track` may be lent to a next pass, what a call reads of each of its
    /// tracks before it asks for any (`want`).
    ///
    /// # Errors
    ///
    /// The world of `track` will never be lent here (the host stops, the track leaves): the call
    /// ends with that refusal said, instead of a wait without end. A track that is only away, in
    /// a lot that comes back, is never refused.
    fn may_lend(&self, track: TrackId) -> Result<(), LendRefusal>;
    /// Asks the world of `track`, which may be lent (`may_lend`), for a next pass: the call that
    /// needs it waits until then, apart from the calls that need none of its worlds. A waiting call
    /// asks again at each pass: the value keeps a track once, its list bounded by the tracks open.
    fn want(&mut self, track: TrackId);
    /// The world of `track`, to write.
    fn world(&mut self, track: TrackId) -> Result<&mut dyn WorldAccess, LendRefusal>;
    /// The worlds of `a` and of `b`, two distinct tracks, to write together.
    fn two(
        &mut self,
        a: TrackId,
        b: TrackId,
    ) -> Result<[&mut dyn WorldAccess; LENT_TRACKS_MOST], LendRefusal>;
}

/// The worlds of the tracks the service lot lends at node S2, to read: what the plan of a move
/// reads.
pub trait LentReads {
    /// The world of `track`, to read.
    fn read(&self, track: TrackId) -> Result<&dyn WorldRead, LendRefusal>;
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
        t3dd_base::message!("the world of this track does not hold the state this command reads"; hint_command = crate::grammar::cited_below::MODULE_LIST),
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
        t3dd_base::message!("this command needs the world of a track; call it on a track"; hint_command = crate::grammar::cited_below::FRAME_TRACK_LIST),
    )
}

/// What a write answers in a dry run, nothing touched (`WrittenFiles::planned`): the files go
/// to the plan of the prepared command, staged until the step is over.
fn planned_write(
    prepared: Option<&mut crate::envelope::PreparedCall>,
    planned: WrittenFiles,
) -> WrittenFiles {
    if let Some(prepared) = prepared {
        prepared.staged.extend(planned.files.iter().cloned());
    }
    planned
}

/// What a removal answers in a dry run, nothing touched (`RemovedFiles::planned`): the files go to
/// the plan of the prepared command.
fn planned_removal(
    prepared: Option<&mut crate::envelope::PreparedCall>,
    planned: RemovedFiles,
) -> RemovedFiles {
    if let Some(prepared) = prepared {
        prepared
            .staged_removals
            .extend(planned.files.iter().map(|file| file.path.clone()));
    }
    planned
}

/// What a write or a removal of files settled on the way, said the one way for every context
/// that writes: the interrupted writes resumed (a warning, and an event each in the name of
/// `call`), the resume records that could not be read, the old copies left; and the group of the
/// copies it kept, which the answer of the call names (`way_back`). The events once: `first` is
/// false for a run again of the step, which went past this answer already.
fn say_settled(
    settled: &Settled<'_>,
    registry: &Registry,
    (call, first): (&SettledCall, bool),
    warnings: &mut Warnings,
) {
    if !settled.resumed.is_empty() {
        warnings.push(codes::WRITE_INTERRUPTED);
    }
    if !settled.unreadable_records.is_empty() {
        warnings.push(codes::RECORD_UNREADABLE);
    }
    if !settled.copies_left.is_empty() {
        warnings.push(codes::IO_FAILED);
    }
    if let Some(group) = settled.group {
        warnings.kept_in(group, settled.file);
    }
    for outcome in settled.resumed.iter().filter(|_| first) {
        registry.write_resumed(call.track, call.tick, call.invocation, outcome);
    }
}

/// What a write or a removal of files settled on the way, borrowed from its answer.
struct Settled<'w> {
    /// The interrupted writes resumed.
    resumed: &'w [crate::persist::ResumeOutcome],
    /// The resume records that could not be read.
    unreadable_records: &'w [String],
    /// The old kept copies left.
    copies_left: &'w [StoragePath],
    /// The group of the copies kept, when it kept one, and one of its files.
    group: Option<&'w CopyGroup>,
    file: Option<&'w StoragePath>,
}

impl<'w> Settled<'w> {
    /// What a write settled.
    fn of_write(written: &'w WrittenFiles) -> Self {
        Self {
            resumed: &written.resumed,
            unreadable_records: &written.unreadable_records,
            copies_left: &written.copies_left,
            group: written.group.as_ref(),
            file: (written.files.iter())
                .find(|file| file.backup.is_some())
                .map(|file| &file.path),
        }
    }

    /// What a removal settled.
    fn of_removal(removed: &'w RemovedFiles) -> Self {
        Self {
            resumed: &removed.resumed,
            unreadable_records: &removed.unreadable_records,
            copies_left: &removed.copies_left,
            group: removed.group.as_ref(),
            file: removed.files.first().map(|file| &file.path),
        }
    }

    /// What the copies of `files`, given up, settled.
    fn of_copies(kept: &'w KeptCopies, files: &[FileWrite<'w>]) -> Self {
        Self {
            resumed: &[],
            unreadable_records: &[],
            copies_left: &kept.copies_left,
            group: kept.group.as_ref(),
            file: files.first().map(|file| file.path),
        }
    }
}

/// The call a resumed write is recorded in the name of.
struct SettledCall {
    track: TrackId,
    tick: TickIndex,
    invocation: crate::ids::InvocationId,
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

/// The files of a site, through its log in a job; on a thread of a frame there are none
/// (`files_in_job`). Read by `CallSite::files`, and by a handler that borrows the fields of
/// its site one by one.
pub(crate) fn storage_calls<'s>(
    registry: &'s Registry,
    files: Option<&'s mut StorageLog>,
) -> Result<StorageCalls<'s>, CommandError> {
    match files {
        Some(log) => Ok(StorageCalls::new(registry.storage(), log)),
        None => Err(files_in_job()),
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
    /// call goes on as a job (`files_in_job`): the job answers the caller then. A case lent
    /// by whoever runs the call (the job's own envelope, in a job), never moved out of it:
    /// what a resume takes (the mark of its point, its folder adopted) stays there through a
    /// panic, for the end of the job to give back; its one place is the job's own, given back
    /// at its end. `None` where nothing lends one (a batch, a boundary).
    pub(crate) spawned: Option<&'a mut Option<crate::envelope::SpawnedCall>>,
    /// Whether the call is a dry run: read by the preparation of a prepared command, its job
    /// and the end applied at the boundary, which change nothing then.
    pub(crate) dry_run: bool,
    /// What a prepared command carries from its preparation to its job and to the end
    /// applied at the boundary.
    pub(crate) prepared: Option<&'a mut crate::envelope::PreparedCall>,
    /// The scopes of the caller, copied at the gate into its envelope: what a command applied
    /// later, at a boundary or at node S2, without its source, still reads
    /// (`ControlCtx::caller_grants`).
    pub(crate) grants: crate::endpoint::Grants,
    /// Where a command whose end is an event notes it (`ControlCtx::end_on_event`): open at the
    /// gate only, for a command that declares an `ending`.
    pub(crate) ending: EndingSlot,
    /// What the holder of the boundary lends the handlers of its track for the call
    /// (`BoundaryInput::owner_state`; docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1): present at
    /// node 1 only, for the calls of the surfaces, the plans of their dry runs and the commands
    /// the systems sent; absent everywhere else (the gate, its plans, a read at node 2, the end
    /// of a job applied at the boundary, a job, node S2 and its plans, the steps of a batch).
    /// This crate never reads it.
    pub(crate) owner_state: Option<&'a mut (dyn Any + Send)>,
    /// Where a handler holds its answer (`CallSite::hold_answer`): lent at node 1 only, for a
    /// call of a surface applied there; absent everywhere else.
    pub(crate) hold: Option<HoldLend<'a>>,
    /// The instant the budget of the boundary ends, on the clock of the registry; `u64::MAX`
    /// without a budget, in a step of a batch, and everywhere else than node 1.
    pub(crate) deadline: u64,
}

/// The table of the answers held of a track, lent to a call applied at its boundary, and where
/// the call notes the place it takes (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1): the
/// boundary hands its envelope over to that place once the handler answered.
pub(crate) struct HoldLend<'a> {
    /// The answers the track holds now: where the handler takes its place, or finds the one it
    /// took at a run before.
    pub(crate) table: &'a mut crate::boundary::HeldAnswers,
    /// The receipt the handler took, if it held its answer.
    pub(crate) asked: &'a mut Option<crate::boundary::HeldCall>,
    /// The place the call took at a run before, kept on its envelope (`Envelope::held_place`):
    /// found again in constant time, and noted when the call takes one.
    pub(crate) place: &'a mut Option<u32>,
    /// The replay whose call left an order to the loop at this boundary (`orders_the_track`).
    pub(crate) ordered_by: &'a mut Option<crate::ids::SourceId>,
}

/// Where a handler notes that the end of its call is an event.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum EndingSlot {
    /// Nothing may be noted: the command declares no `ending`, or the gate does not wait here.
    Closed,
    /// The gate waits for the end once noted.
    Open,
    /// Noted.
    Noted(crate::decl::Ending),
}

impl<'a> CallSite<'a> {
    /// The site of a call that is lent nothing: no source, no gestures, no history, no files,
    /// no case for a job it starts, nothing prepared, no state of the holder and no table of
    /// held answers; not a dry run, and no end to note. Each caller sets what it lends over it.
    #[inline]
    pub(crate) fn plain(
        registry: &'a Registry,
        track: TrackId,
        tick: TickIndex,
        warnings: &'a mut Warnings,
        invocation: crate::ids::InvocationId,
        grants: crate::endpoint::Grants,
    ) -> Self {
        Self {
            registry,
            track,
            tick,
            warnings,
            source: None,
            gestures: None,
            steps: None,
            files: None,
            invocation,
            spawned: None,
            dry_run: false,
            prepared: None,
            grants,
            ending: EndingSlot::Closed,
            owner_state: None,
            hold: None,
            deadline: u64::MAX,
        }
    }

    /// The files (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md §3.18.7). In a job, through the log of this
    /// handler; on a thread of a frame there are none: the call goes on as a job, where the
    /// handler runs again from its start. A handler therefore reaches its files before it
    /// changes anything or writes its result. They are read only: a file is written, removed or
    /// given up by `PersistCtx::replace_files`, `remove_files` and `keep_copies`, which keep a copy
    /// of it.
    pub fn files(&mut self) -> Result<StorageReads<'_>, CommandError> {
        match self.files.as_deref_mut() {
            Some(log) => Ok(StorageReads::new(self.registry.storage(), log)),
            None => Err(files_in_job()),
        }
    }

    /// Every operation on the files, for the one way a context writes them.
    pub(crate) fn storage(&mut self) -> Result<StorageCalls<'_>, CommandError> {
        storage_calls(self.registry, self.files.as_deref_mut())
    }

    /// What a write or a removal of files settled on the way, and the group of the copies it kept:
    /// `first` says whether it is told for the first time.
    fn files_settled(&mut self, settled: &Settled<'_>, first: bool) {
        let call = SettledCall {
            track: self.track,
            tick: self.tick,
            invocation: self.invocation,
        };
        say_settled(settled, self.registry, (&call, first), self.warnings);
    }

    /// Writes files the one way a command does: `PersistCtx::replace_files`.
    fn replace_files(&mut self, files: &[FileWrite<'_>]) -> Result<WrittenFiles, CommandError> {
        if self.dry_run {
            // A dry run writes nothing: what it would write goes to its plan.
            let planned = WrittenFiles::planned(&self.files()?, files)?;
            return Ok(planned_write(self.prepared.as_deref_mut(), planned));
        }
        let registry = self.registry;
        let mut storage = self.storage()?;
        let written = registry.replace_files(&mut storage, files)?;
        let first = storage.first_said();
        self.files_settled(&Settled::of_write(&written), first);
        Ok(written)
    }

    /// Removes files, a copy of each kept: `PersistCtx::remove_files`.
    fn remove_files(&mut self, paths: &[&StoragePath]) -> Result<RemovedFiles, CommandError> {
        if self.dry_run {
            let planned = RemovedFiles::planned(&mut self.files()?, paths)?;
            return Ok(planned_removal(self.prepared.as_deref_mut(), planned));
        }
        let registry = self.registry;
        let mut storage = self.storage()?;
        let removed = registry.remove_files(&mut storage, paths)?;
        let first = storage.first_said();
        self.files_settled(&Settled::of_removal(&removed), first);
        Ok(removed)
    }

    /// Keeps a copy of what is given up: `PersistCtx::keep_copies`.
    fn keep_copies(&mut self, files: &[FileWrite<'_>]) -> Result<KeptCopies, CommandError> {
        if self.dry_run {
            return Ok(KeptCopies::default());
        }
        let options = self.registry.persist_options();
        let mut storage = self.storage()?;
        let kept = crate::copies::keep_copies(&mut storage, files, &options)?;
        let first = storage.first_said();
        self.files_settled(&Settled::of_copies(&kept, files), first);
        Ok(kept)
    }

    /// The registry, for the commands of the registry itself: for the whole life of the
    /// call, what a handler reads of it (a state published) is borrowed while it also uses
    /// its context.
    pub fn registry(&self) -> &'a Registry {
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

    /// Names the call that puts back what this one took away, `args` read after it applied: the
    /// member `way_back` of its answer (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.2). Of a
    /// command that says a way back, never of one that allocates nothing. Said again, the last
    /// one holds.
    pub fn undone_by(&mut self, command: &'static str, args: &dyn t3dd_reflect::Reflect) {
        match serde_json::to_value(t3dd_reflect::ValueToSerde(args)) {
            Ok(mut json) => {
                // A value the caller writes as any JSON is said so, never as the text that holds it.
                if let Ok(places) = crate::value::ValueSlots::of(args.type_desc()) {
                    places.as_objects(&mut json);
                }
                self.warnings.undone_by(command, json);
            }
            // A value JSON cannot say: the declaration still names the command.
            Err(_) => self.warnings.push(codes::INTERNAL),
        }
    }

    /// Says that this call took nothing away: of a command whose answer names what undoes it
    /// (`undone_by = result`), which would otherwise tell to look for it in the result. Copies kept
    /// by the call, or a way back it names, win over it. A dry run takes nothing: it says nothing of
    /// what the call would take, and its answer keeps the way back of the declaration.
    pub fn took_nothing(&mut self) {
        if !self.dry_run {
            self.warnings.took_nothing();
        }
    }

    /// Says that nothing puts back what this call took away, `reason` in words: of a command whose
    /// way back holds under a condition (`undone_by(…, while = …)`) that did not hold.
    pub fn not_undone(&mut self, reason: String, loses_work: bool) {
        self.warnings.way_back = Some(Box::new(crate::catalog::GivenWayBack::Never {
            reason,
            loses_work,
        }));
    }

    /// Whether the call is a dry run. A preparation, a job or an end applied at the boundary
    /// of a prepared command runs in a dry run too: it then takes nothing and poses nothing;
    /// it validates and answers as it would.
    pub fn dry_run(&self) -> bool {
        self.dry_run
    }

    /// The state the preparation of this prepared command handed on: read and changed by
    /// its job.
    pub fn handed(&mut self) -> Option<&mut (dyn Any + Send)> {
        self.prepared.as_deref_mut()?.handed.as_deref_mut()
    }

    /// Holds the answer of this call, to give it later at the boundary of its track
    /// (`TrackCommands::answer_held`; docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1): once the handler answers, its envelope goes out `pending`, recorded at its rank
    /// and marked that its answer follows, and a new envelope of the same call, which keeps its
    /// arguments and the result the handler wrote, waits in a place of the table of the track.
    /// The receipt names the call and its place; a second hold of the same call, at the same run
    /// or at a run again at the next boundary, gives the same receipt and the same place. A
    /// handler that fails, goes on as a job, or answers without asking at its last run gives the
    /// place back: its receipt then names no call held. Refused with `command.busy`, worth
    /// retrying, when every place the opener of the track asked is taken; with
    /// `command.unavailable`, never worth retrying, on a track opened without a place, and off
    /// the boundary of a track (a plan, a job, the gate, node S2, a command a system sent), where
    /// no call is held. No allocation, no lock.
    pub fn hold_answer(&mut self) -> Result<crate::boundary::HeldCall, CommandError> {
        let Some(hold) = self.hold.as_mut().filter(|hold| hold.table.has_places()) else {
            return Err(CommandError::new(
                codes::UNAVAILABLE,
                t3dd_base::message!(
                    "only a call applied at the boundary of a track opened with places for answers held holds its answer"
                ),
            ));
        };
        let place = hold
            .table
            .take_for(self.invocation, *hold.place)
            .ok_or_else(|| self.registry.busy(self.track))?;
        *hold.place = Some(place);
        let held = crate::boundary::HeldCall::new(self.invocation, place);
        *hold.asked = Some(held);
        Ok(held)
    }

    /// The handler left the holder of the track an order that it takes once this boundary is over
    /// (a pause, a resume). The later calls of the same replay wait for the next boundary: they
    /// were recorded once that order was taken, and would be refused here. Nothing for the call
    /// of a live source, whose next call is refused and says so. No allocation, no lock.
    pub fn orders_the_track(&mut self) {
        let source = self.invocation.source;
        if let Some(hold) = self.hold.as_mut().filter(|_| source.run != 0) {
            *hold.ordered_by = Some(source);
        }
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

    /// The world of `track` the service lot lends, to read: at node S2 only, for the plan of a
    /// command that declares `lends_tracks`; `LendRefusal::NotLent` everywhere else.
    pub fn lent_world(&self, track: TrackId) -> Result<&dyn WorldRead, LendRefusal> {
        self.world
            .and_then(WorldRead::lent_reads)
            .ok_or(LendRefusal::NotLent)?
            .read(track)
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

    /// The scopes of the caller: a plan says what the call would do for this caller.
    pub fn caller_grants(&self) -> crate::endpoint::Grants {
        self.site.grants
    }

    /// What the holder of the boundary of the track lends its handlers, to read
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1): present when node 1 runs this handler,
    /// the plan of a dry run judged there included; absent everywhere else (a read at node 2,
    /// the gate and its plans, a job, node S2 and its plans, the steps of a batch).
    pub fn owner_state(&self) -> Option<&(dyn Any + Send)> {
        self.site.owner_state.as_deref()
    }

    /// Answers this call when a condition of the module holds on its topics, or at the end of
    /// a bounded wait (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1 and §3.7.3):
    /// what an `observe`, `immediate` command gives back in place of its answer. The wait is
    /// held by the endpoint of the caller, as `event.read` with a duration, no thread blocked:
    /// counted among the readers of each of its topics (never among their subscriptions), then
    /// among the waits of the sorter; the level of the sorter read; then the condition judged
    /// on the state the module published (`TopicCondition::holds`). True, the answer is written
    /// in `out` at once (`Applied::Done`). Otherwise the module is asked to publish again
    /// (`TopicCondition::nudge`) and the call answers `pending`, its answer to follow: judged on
    /// each event of its topics (`met`), again on the state after a gap, and at its deadline,
    /// where it answers what it reads, never a failure. A caller that cannot wait, a wait of no
    /// length, or a call without a source to hold the wait, has the answer of the state now.
    /// `wait_ms` is bounded by `event.read_wait_max_ms`; the waits of a source by
    /// `command.max_waiting_calls` (full: `command.busy`). Off any frame: the topics are copied
    /// into the wait.
    pub fn wait_on_topics(
        &mut self,
        wait: crate::events::TopicWait<'_>,
        out: &mut dyn t3dd_reflect::Reflect,
    ) -> Result<crate::decl::Applied, CommandError> {
        let site = &mut self.site;
        site.registry.wait_on_topics(
            site.source.as_deref_mut(),
            (site.invocation, site.track),
            wait,
            out,
        )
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

    /// The worlds of the tracks `a` and `b` the service lot lends, to write together: at node
    /// S2 only, for a command that declares `lends_tracks`; `LendRefusal::NotLent` everywhere
    /// else.
    pub fn lent_worlds(
        &mut self,
        a: TrackId,
        b: TrackId,
    ) -> Result<[&mut dyn WorldAccess; LENT_TRACKS_MOST], LendRefusal> {
        self.world
            .as_deref_mut()
            .and_then(WorldAccess::lent_worlds)
            .ok_or(LendRefusal::NotLent)?
            .two(a, b)
    }

    /// What every context shares.
    pub fn site(&mut self) -> &mut CallSite<'a> {
        &mut self.site
    }

    /// The registry, for the whole life of the call (see `CallSite::registry`).
    pub fn registry(&self) -> &'a Registry {
        self.site.registry
    }

    /// Calls `f` with the state `T` of a module, a resource of the world of the track.
    pub fn with_module_state<T: 'static, R>(
        &mut self,
        f: impl FnOnce(&mut T) -> R,
    ) -> Result<R, CommandError> {
        with_resource_mut(self.world()?, f)
    }

    /// The scopes of the caller (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.3), copied at the
    /// gate: the same for a command applied at once, at a boundary or at node S2.
    pub fn caller_grants(&self) -> crate::endpoint::Grants {
        self.site.grants
    }

    /// What the holder of the boundary of the track lends its handlers for the call, to write
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1): present at node 1 (a call of a surface,
    /// a command a system sent), absent everywhere else (the gate, a job, node S2, a batch).
    /// The handler knows its type and reads it by `downcast_mut`.
    pub fn owner_state(&mut self) -> Option<&mut (dyn Any + Send)> {
        self.site.owner_state.as_deref_mut()
    }

    /// Notes that the end of this call is an event (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.3): the handler deposited a request its module applies later, and gives the
    /// subject of the events of its end and the receipt of its deposit. Answers `pending`, what
    /// the handler gives back; the gate then waits for the end, or answers `pending` with the
    /// command that reads the outcome. Refused (`command.ending_undeclared`) for a command that
    /// declares no `ending`, and for a second note.
    pub fn end_on_event(&mut self, subject: u64, noted: u64) -> crate::decl::HandlerResult {
        if self.site.ending != EndingSlot::Open {
            return Err(CommandError::new(
                codes::ENDING_UNDECLARED,
                t3dd_base::message!(
                    "this command declares no end by an event, or noted one already: its declaration says `ending(…)`, and its handler notes its end once"
                ),
            ));
        }
        self.site.ending = EndingSlot::Noted(crate::decl::Ending {
            invocation: self.site.invocation,
            subject,
            noted,
        });
        Ok(crate::decl::Applied::Pending)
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

    /// Takes back the state the preparation handed on, at the end of a prepared command:
    /// what the preparation took (a compiler, a reserved place) is given back here, whatever
    /// became of the job.
    pub fn take_handed(&mut self) -> Option<Box<dyn Any + Send>> {
        self.site.prepared.as_deref_mut()?.handed.take()
    }

    /// How the job of this end ended: `Finished`, or `Failed` or `Cancelled` when the end of
    /// a prepared command is applied to give back what its preparation took; the envelope
    /// keeps the failure then.
    pub fn job_outcome(&self) -> crate::jobs::JobState {
        self.site
            .prepared
            .as_deref()
            .map_or(crate::jobs::JobState::Finished, |prepared| prepared.outcome)
    }

    /// The job of a prepared command this end is applied for, whose first step may never have
    /// run: a job cancelled before it, or refused by its runner. `None` when no place was left
    /// for it, and for the end of a command that is not prepared.
    pub fn job(&self) -> Option<crate::ids::JobId> {
        self.site.prepared.as_deref()?.job
    }

    /// Whether the call is a dry run: the end applied poses nothing then.
    pub fn dry_run(&self) -> bool {
        self.site.dry_run
    }

    /// Records that the call pushed `undo`: the envelope says it.
    pub fn pushed(&mut self, undo: UndoRef) {
        self.undo = Some(undo);
    }

    /// Whether the budget of the boundary is spent: an edit of many objects reads it between two
    /// of them, then stops and goes on at the next boundary (`again`). Never without a budget
    /// (`command.boundary_budget_permille` at 0), nor in a step of a batch, nor where no boundary
    /// runs the call.
    pub fn past_deadline(&self) -> bool {
        crate::boundary::past_deadline(self.site.registry, self.site.deadline)
    }

    /// The call is not over: it runs again at the next boundary of its track, under the same
    /// scope (one step), before any other call of that track. Its result is written by the
    /// run that ends it. An edit that calls it says `takes_several_boundaries = true`, except the
    /// `history.*` commands: they say `false`, as their undo entry says the length and a batch
    /// refuses a long one before any effect. A batch refuses an edit said to take several
    /// boundaries before any effect; in a step of a batch, an edit said not to that calls it runs
    /// again at once, to its end, in at most `history.max_slices` runs.
    pub fn again(&mut self) {
        self.again = true;
    }

    /// Refused while an undo or a redo of `document` goes on over several boundaries: what edits a
    /// document its arguments do not name asks it before it changes anything, as no step could be
    /// recorded.
    pub fn check_free(&mut self, document: DocumentId) -> Result<(), CommandError> {
        match self.steps.store() {
            Some(store) if store.is_sliced(document) => Err(crate::history::sliced()),
            _ => Ok(()),
        }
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
    /// Writes files the one way a command does (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md §3.4.1):
    /// temporaries synced per `persist.sync`, previous versions kept, a resume record,
    /// folders synced before the first rename, renames, record removed. In a job: a
    /// `persist` command always runs as one.
    pub fn replace_files(&mut self, files: &[FileWrite<'_>]) -> Result<WrittenFiles, CommandError> {
        self.site.replace_files(files)
    }

    /// Removes files, the last version of each kept in the reserve (`persist::remove_files`): the
    /// answer of the call names their group, which `backup.restore` puts back. In a dry run nothing
    /// is touched: the answer names the files that exist, and so does the plan.
    pub fn remove_files(&mut self, paths: &[&StoragePath]) -> Result<RemovedFiles, CommandError> {
        self.site.remove_files(paths)
    }

    /// Keeps a copy of what the command gives up and is written nowhere else, each under the path
    /// it would be restored at (`copies::keep_copies`), before it gives it up. In a dry run nothing
    /// is kept.
    pub fn keep_copies(&mut self, files: &[FileWrite<'_>]) -> Result<KeptCopies, CommandError> {
        self.site.keep_copies(files)
    }

    /// The case of one file.
    pub fn replace_file(
        &mut self,
        path: &StoragePath,
        bytes: &[u8],
    ) -> Result<WrittenFiles, CommandError> {
        self.replace_files(&[FileWrite { path, bytes }])
    }

    /// The files, to read before writing.
    pub fn files(&mut self) -> Result<StorageReads<'_>, CommandError> {
        self.site.files()
    }

    /// Puts the file `path`, which this call wrote or removed, back as it found it: see
    /// [`JobCtx::take_back`].
    pub fn take_back(
        &mut self,
        path: &StoragePath,
        left: Option<ContentHash>,
        copy: Option<&StoragePath>,
    ) -> Result<(), StorageError> {
        let sync = self.site.registry.persist_sync() == PersistSync::Full;
        match self.site.storage() {
            Ok(mut storage) => crate::persist::take_back(&mut storage, path, left, copy, sync),
            Err(error) => Err(StorageError::failed(
                path,
                crate::envelope::message_text(&error),
            )),
        }
    }

    /// The world of the track, when the command touches one.
    pub fn world(&mut self) -> Result<&mut dyn WorldAccess, CommandError> {
        world_or_refuse(&mut self.world)
    }

    /// The state the preparation of this prepared command handed on.
    pub fn handed(&mut self) -> Option<&mut (dyn Any + Send)> {
        self.site.handed()
    }

    /// What every context shares.
    pub fn site(&mut self) -> &mut CallSite<'a> {
        &mut self.site
    }
}

/// What a `destroy` handler receives: applied at once, all or nothing. It keeps what it takes away
/// before it does, and says how it comes back, or the mark that nothing brings it back
/// (`CommandDecl::way_back`).
pub struct DestroyCtx<'a> {
    pub(crate) site: CallSite<'a>,
    pub(crate) world: Option<&'a mut dyn WorldAccess>,
}

impl<'a> DestroyCtx<'a> {
    /// The world of the track.
    pub fn world(&mut self) -> Result<&mut dyn WorldAccess, CommandError> {
        world_or_refuse(&mut self.world)
    }

    /// The files, to read only.
    pub fn files(&mut self) -> Result<StorageReads<'_>, CommandError> {
        self.site.files()
    }

    /// Removes files, the last version of each kept: `PersistCtx::remove_files`.
    pub fn remove_files(&mut self, paths: &[&StoragePath]) -> Result<RemovedFiles, CommandError> {
        self.site.remove_files(paths)
    }

    /// Keeps a copy of what the command gives up: `PersistCtx::keep_copies`.
    pub fn keep_copies(&mut self, files: &[FileWrite<'_>]) -> Result<KeptCopies, CommandError> {
        self.site.keep_copies(files)
    }

    /// The state the preparation of this prepared command handed on.
    pub fn handed(&mut self) -> Option<&mut (dyn Any + Send)> {
        self.site.handed()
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
    /// What the preparation of a prepared command handed on.
    pub(crate) prepared: Option<&'a mut crate::envelope::PreparedCall>,
}

impl<'a> JobCtx<'a> {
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

    /// The bytes of what the job made, as the checkpoint it resumes from kept them (empty for a
    /// fresh job): with [`JobCtx::resumed_stage`], where it goes on from.
    pub fn resumed_state(&self) -> &[u8] {
        self.control.resumed_state()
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
    pub fn files(&mut self) -> StorageReads<'_> {
        StorageReads::new(self.registry.storage(), &mut self.control.storage)
    }

    /// Every operation on the files of the job, for the one way it writes them.
    pub(crate) fn storage(&mut self) -> StorageCalls<'_> {
        StorageCalls::new(self.registry.storage(), &mut self.control.storage)
    }

    /// The state the preparation of this prepared command handed on: the job reads and
    /// changes it, the end applied at the boundary takes it back.
    pub fn handed(&mut self) -> Option<&mut (dyn Any + Send)> {
        self.prepared.as_deref_mut()?.handed.as_deref_mut()
    }

    /// Whether the job runs for a dry run: its storage refuses every change, and
    /// `replace_files` answers what it would write.
    pub fn dry_run(&self) -> bool {
        self.control.storage.reads_only
    }

    /// Writes files, for a job of class `persist`. In a dry run nothing is touched: the
    /// answer says what would be written (`WrittenFiles::dry_run`), and so does the plan.
    pub fn replace_files(&mut self, files: &[FileWrite<'_>]) -> Result<WrittenFiles, CommandError> {
        if self.dry_run() {
            let planned = WrittenFiles::planned(&self.files(), files)?;
            return Ok(planned_write(self.prepared.as_deref_mut(), planned));
        }
        let registry = self.registry;
        let written = registry.replace_files(&mut self.storage(), files)?;
        self.job_settled(&Settled::of_write(&written));
        Ok(written)
    }

    /// Removes files, for a job of class `persist`, the last version of each kept in the
    /// common store of copies (`persist::remove_files`). In a dry run nothing is touched: the
    /// answer names the files that exist, without copies (`RemovedFiles::dry_run`), and so
    /// does the plan.
    pub fn remove_files(&mut self, paths: &[&StoragePath]) -> Result<RemovedFiles, CommandError> {
        if self.dry_run() {
            let planned = RemovedFiles::planned(&mut self.files(), paths)?;
            return Ok(planned_removal(self.prepared.as_deref_mut(), planned));
        }
        let registry = self.registry;
        let removed = registry.remove_files(&mut self.storage(), paths)?;
        self.job_settled(&Settled::of_removal(&removed));
        Ok(removed)
    }

    /// Renames the file `path`, which cannot be read, onto `aside`, a free name beside it, so that a
    /// new one takes its place and nothing of it is lost: `false`, nothing touched, when a file has
    /// that name. Refused in a dry run, which changes no file.
    pub fn set_aside(
        &mut self,
        path: &StoragePath,
        aside: &StoragePath,
    ) -> Result<bool, StorageError> {
        self.storage().set_aside(path, aside)
    }

    /// Puts the file `path`, which this job wrote or removed, back as it found it, by its kept copy
    /// `copy`, or removed when there was none; only what the job left there gives way (`left`, the
    /// hash of its bytes, none for a file removed): what another program wrote since stays.
    pub fn take_back(
        &mut self,
        path: &StoragePath,
        left: Option<ContentHash>,
        copy: Option<&StoragePath>,
    ) -> Result<(), StorageError> {
        let sync = self.registry.persist_sync() == PersistSync::Full;
        crate::persist::take_back(&mut self.storage(), path, left, copy, sync)
    }

    /// Keeps a copy of what the job gives up and is written nowhere else (`copies::keep_copies`).
    /// In a dry run nothing is kept.
    pub fn keep_copies(&mut self, files: &[FileWrite<'_>]) -> Result<KeptCopies, CommandError> {
        if self.dry_run() {
            return Ok(KeptCopies::default());
        }
        let options = self.registry.persist_options();
        let kept = crate::copies::keep_copies(&mut self.storage(), files, &options)?;
        self.job_settled(&Settled::of_copies(&kept, files));
        Ok(kept)
    }

    /// What a write or a removal of files of the job settled on the way (`say_settled`).
    fn job_settled(&mut self, settled: &Settled<'_>) {
        let call = SettledCall {
            track: self.control.track,
            tick: t3dd_base::TickIndex(0),
            invocation: self.control.invocation,
        };
        let first = self.storage().first_said();
        say_settled(settled, self.registry, (&call, first), self.warnings);
    }

    /// The registry, for the whole life of the context: what a job reads of it (a catalogue
    /// published) is borrowed while the job also uses its files.
    pub fn registry(&self) -> &'a Registry {
        self.registry
    }
}
