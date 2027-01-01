//! The generic history of undo (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.8.2): one stack of steps per
//! document, kept by the foundation, since scenes, materials and interfaces each have
//! documents with the same rules. The identity of a step is its call, its batch or its
//! gesture, never a key drawn from the content. Undo is linear in P1: undoing a step that is
//! not the last one, or by author, is blocked until the reading of the patents (T-NON-55)
//! and answers `history.selective_undo_blocked`.

use core::any::Any;
use std::collections::{VecDeque, vec_deque};

use t3dd_base::{ErrorMessage, MessageTemplate, TickIndex};

use crate::codes;
use crate::error::CommandError;
use crate::ids::{Author, DocumentId, InvocationId, Revision, StepGroup, StepNumber, StepScope};
use crate::registry::Registry;
use crate::settings::names;

/// What a step touched: an object, a component, a field.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ChangeKey {
    /// The object.
    pub object: t3dd_base::StableId,
    /// The component.
    pub component: u32,
    /// The field.
    pub field: u32,
}

/// Whether an undo or a redo is finished.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum UndoProgress {
    /// Finished.
    Done,
    /// One slice done under the budget of the boundary: the history carries on, still one
    /// step.
    Continue,
}

/// What an entry receives when it is undone or redone.
pub struct UndoCtx<'a> {
    /// The step of the boundary.
    pub tick: TickIndex,
    /// The slice: 0 for the first call, then one more at each boundary the entry answered
    /// `Continue` before. An entry that still goes on after `history.max_slices` slices is
    /// taken for one that never ends: its step fails (`history.step_failed`). The bytes it
    /// announces (`UndoEntry::bytes`) do not count there. After a step that failed, the next
    /// call starts again at 0: an entry then puts every value back, those already there too.
    pub slice: u32,
    /// The clock and the instant the budget of the boundary ends; none without a boundary.
    until: Option<(&'a Registry, u64)>,
}

impl UndoCtx<'_> {
    /// Whether the budget of the boundary is spent: an entry of many objects reads it between two
    /// of them, then answers `Continue`. Never without a budget
    /// (`command.boundary_budget_permille` at 0), nor in a batch or its rollback.
    pub fn past_deadline(&self) -> bool {
        self.until
            .is_some_and(|(registry, deadline)| crate::boundary::past_deadline(registry, deadline))
    }
}

/// The call that undoes or redoes: its step, the deadline of its boundary, and whether it may go
/// on at the next one.
#[derive(Clone, Copy)]
pub struct UndoCall<'a> {
    /// The step of the boundary.
    tick: TickIndex,
    pace: Pace,
    /// The clock and the instant the budget of the boundary ends.
    until: Option<(&'a Registry, u64)>,
}

impl<'a> UndoCall<'a> {
    /// A call applied alone at step `tick`: an entry that answers `Continue` goes on at the next
    /// boundary. Without a deadline.
    pub const fn at(tick: TickIndex) -> Self {
        Self {
            tick,
            pace: Pace::Slices,
            until: None,
        }
    }

    /// The same call, the budget of its boundary ending at `deadline` on the clock of `registry`.
    pub(crate) fn until(self, registry: &'a Registry, deadline: u64) -> Self {
        Self {
            until: Some((registry, deadline)),
            ..self
        }
    }

    /// The same call as a step of a batch: it ends at its boundary, so it is refused before any
    /// effect when an entry takes several (`UndoEntry::takes_several_boundaries`).
    pub(crate) fn in_batch(self) -> Self {
        Self {
            pace: Pace::Batch,
            ..self
        }
    }

    /// Refuses, before any effect, a step of a batch when one of `steps` takes several boundaries
    /// to be undone or redone.
    fn fits_its_boundary<'s>(
        self,
        steps: impl IntoIterator<Item = &'s Step>,
    ) -> Result<(), Box<HistoryFailed>> {
        if self.pace == Pace::Batch
            && steps
                .into_iter()
                .any(|step| step.entry.takes_several_boundaries())
        {
            return Err(crate::batch::too_long_in_batch(
                "this undo or redo",
                "history.undo or history.redo",
            )
            .into());
        }
        Ok(())
    }
}

/// How far an undo or a redo goes at its boundary.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pace {
    /// One slice, the next at the next boundary.
    Slices,
    /// To its end, an entry that takes several boundaries refused before the first is run.
    Batch,
    /// To its end, whatever it takes: the rollback of a batch.
    ToItsEnd,
}

impl Pace {
    /// Where an undo or a redo at this pace runs. A batch all or nothing refuses an undo at its
    /// check: a step of a batch undone or redone is one of a batch that is not.
    const fn place(self) -> StepPlace {
        match self {
            Self::Slices => StepPlace::Alone,
            Self::Batch => StepPlace::Batch,
            Self::ToItsEnd => StepPlace::Rollback,
        }
    }
}

/// Where a step that never ends ran: what its failure leaves, and so its text (`never_ends`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StepPlace {
    /// An undo or a redo called alone, one slice per boundary.
    Alone,
    /// An edit as a step of a batch all or nothing: the batch puts back every step it applied.
    AtomicBatch,
    /// An edit, an undo or a redo as a step of a batch that is not all or nothing: the steps
    /// before stay.
    Batch,
    /// The undo of a step by the rollback of a batch all or nothing.
    Rollback,
}

/// The document side, implemented by the module that owns the kind of document.
pub trait DocumentAccess: Send + Sync {
    /// The revision of the document.
    fn revision(&self) -> Revision;
    /// Checks the revisions the call expects (`expect_revision`, `expect_objects`);
    /// `command.conflict` otherwise.
    fn check_expectations(&self, expect: &EditExpectations) -> Result<(), CommandError>;
    /// The document, for the entries of its kind to recover its type.
    fn as_any_mut(&mut self) -> &mut dyn Any;
    /// The document, to read: what a command that changes nothing reads of it.
    fn as_any(&self) -> &dyn Any;
    /// Follows a batch all or nothing. A document that keeps by itself what its redos need keeps it
    /// aside while the batch edits it: the history gives back what could be redone before a batch
    /// put back (`BatchMoment::PutBack`), and the document must be able to redo it. One whose
    /// entries hold their own redo has nothing to do.
    fn follow_batch(&mut self, moment: BatchMoment);
}

/// Where a batch all or nothing is, for the documents open on its track.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BatchMoment {
    /// It opens, whatever a batch before it that panicked left.
    Opens,
    /// Its steps on the document are undone: what could be redone before it can be again.
    PutBack,
    /// It ended, or steps of it stay in the document: what could be redone before it is dropped.
    Ends,
}

/// The revisions an `edit` call expects: the form of the conditional requests of HTTP.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EditExpectations {
    /// The revision of the document.
    pub revision: Option<Revision>,
    /// Objects that have not changed, with their revision.
    pub objects: Vec<(t3dd_base::StableId, Revision)>,
}

/// One undo step of one kind of document. Object-safe: the store is generic.
pub trait UndoEntry: Send + Sync {
    /// The name of the outermost command.
    fn label(&self) -> &'static str;
    /// Its bytes, counted against the bounds of the history.
    fn bytes(&self) -> usize;
    /// What it touched, for the selective undo of P8.
    fn keys(&self) -> &[ChangeKey];
    /// Whether its undo or its redo takes several boundaries: whether `revert` or `reapply` may
    /// answer `Continue`. Said before any effect: a batch refuses such a step, which ends at the
    /// boundary of the batch. An entry that cannot know says `true`, the safe side. One that says
    /// `false` and goes on runs to its end at the boundary of the batch.
    fn takes_several_boundaries(&self) -> bool;
    /// Undoes the step on `target`.
    fn revert(
        &self,
        target: &mut dyn DocumentAccess,
        ctx: &mut UndoCtx<'_>,
    ) -> Result<UndoProgress, CommandError>;
    /// Redoes the step on `target`.
    fn reapply(
        &self,
        target: &mut dyn DocumentAccess,
        ctx: &mut UndoCtx<'_>,
    ) -> Result<UndoProgress, CommandError>;
    /// Takes the next value of a gesture in place: a drag stays one step of a few bytes.
    fn absorb(&mut self, next: &dyn UndoEntry) -> bool;
    /// The entry, for `absorb` to recover the type of `next`.
    fn as_any(&self) -> &dyn Any;
}

/// What recording a step gives back: its document and number, for the envelope.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RecordedStep {
    /// The document.
    pub document: DocumentId,
    /// The number of the step.
    pub step: StepNumber,
    /// The older steps that left under the bound.
    pub removed_steps: u32,
    /// Their bytes.
    pub removed_bytes: u64,
}

/// The documents open on a track, for the history to reach them: a resource of the world,
/// filled by the modules that own documents.
#[derive(Default)]
pub struct OpenDocuments {
    documents: Vec<(DocumentId, Box<dyn DocumentAccess>)>,
}

impl OpenDocuments {
    /// Opens `document`.
    pub fn open(&mut self, document: DocumentId, access: Box<dyn DocumentAccess>) {
        self.documents.retain(|(open, _)| *open != document);
        self.documents.push((document, access));
    }

    /// Closes `document`.
    pub fn close(&mut self, document: DocumentId) -> Option<Box<dyn DocumentAccess>> {
        let rank = self
            .documents
            .iter()
            .position(|(open, _)| *open == document)?;
        Some(self.documents.swap_remove(rank).1)
    }

    /// The document, to read.
    pub fn get(&self, document: DocumentId) -> Option<&dyn DocumentAccess> {
        self.documents
            .iter()
            .find(|(open, _)| *open == document)
            .map(|(_, access)| access.as_ref())
    }

    /// The document, to write.
    pub fn get_mut(&mut self, document: DocumentId) -> Option<&mut dyn DocumentAccess> {
        self.documents
            .iter_mut()
            .find(|(open, _)| *open == document)
            .map(|(_, access)| access.as_mut() as &mut dyn DocumentAccess)
    }

    /// Tells every document where the batch all or nothing under way is.
    pub(crate) fn follow_batch(&mut self, moment: BatchMoment) {
        for (_, access) in &mut self.documents {
            access.follow_batch(moment);
        }
    }

    /// Each document of `steps` once, with the first step named for it and its revision now (0
    /// when it is open no more).
    pub(crate) fn revisions_of(&self, steps: &[(DocumentId, StepNumber)]) -> Vec<ChangedDocument> {
        let mut changed: Vec<ChangedDocument> = Vec::new();
        for (document, step) in steps {
            if changed.iter().any(|(seen, ..)| seen == document) {
                continue;
            }
            let revision = self
                .documents
                .iter()
                .find(|(open, _)| open == document)
                .map_or(Revision(0), |(_, access)| access.revision());
            changed.push((*document, *step, revision));
        }
        changed
    }
}

/// A document a call on the histories changed: the first step named for it, and its revision.
pub(crate) type ChangedDocument = (DocumentId, StepNumber, Revision);

/// The history side: what an `edit` handler records its step in.
pub trait StepSink: Send {
    /// Records the step of `scope` on `document`; inside a gesture, the entry is absorbed by
    /// the last step of the same gesture when it can be.
    fn record(
        &mut self,
        scope: &StepScope,
        document: DocumentId,
        entry: Box<dyn UndoEntry>,
    ) -> Result<RecordedStep, CommandError>;
    /// Records the step, the document at `revision` after it; a sink that keeps no
    /// revision records it as `record` does.
    fn record_at(
        &mut self,
        scope: &StepScope,
        document: DocumentId,
        _revision: Revision,
        entry: Box<dyn UndoEntry>,
    ) -> Result<RecordedStep, CommandError> {
        self.record(scope, document, entry)
    }
    /// Undoes every step recorded under `scope`'s group: the failure of an atomic batch. None of
    /// them left under the bounds of the history (`HistoryStore::open_batch`), and what could be
    /// redone before the batch can be again.
    fn rollback_scope(
        &mut self,
        scope: &StepScope,
        documents: &mut OpenDocuments,
    ) -> Result<(), CommandError>;
    /// The concrete store, for the commands `history.*`; `None` when no module provides
    /// documents.
    fn store(&mut self) -> Option<&mut HistoryStore>;
}

/// The sink of a host without a module of documents: records nothing.
pub struct NoDocuments;

impl StepSink for NoDocuments {
    fn record(
        &mut self,
        _scope: &StepScope,
        _document: DocumentId,
        _entry: Box<dyn UndoEntry>,
    ) -> Result<RecordedStep, CommandError> {
        Err(unknown_document())
    }

    fn rollback_scope(
        &mut self,
        _scope: &StepScope,
        _documents: &mut OpenDocuments,
    ) -> Result<(), CommandError> {
        Ok(())
    }

    fn store(&mut self) -> Option<&mut HistoryStore> {
        None
    }
}

/// The error of a document the history does not know.
pub(crate) fn unknown_document() -> CommandError {
    CommandError::new(
        codes::NOT_FOUND,
        t3dd_base::message!("no open document of that handle on this track"; hint_command = "history.list"),
    )
}

/// One step of a document.
pub struct Step {
    /// Its number.
    pub number: StepNumber,
    /// The name of the outermost command.
    pub label: &'static str,
    /// What groups it.
    pub group: StepGroup,
    /// The call that made it.
    pub invocation: InvocationId,
    /// Who made it.
    pub author: Author,
    /// The revision of the document when it was made.
    pub revision: Revision,
    /// The entry.
    pub entry: Box<dyn UndoEntry>,
    /// A gesture went on into this step while newer steps stood after it: the newest of
    /// them then. Undoing one of those that touches what this step touches would put back
    /// a value older than the gesture's (the selective path).
    pub(crate) absorbed_past: Option<StepNumber>,
}

/// The steps of a history, oldest first, read where they lie: a reading moves no step.
#[derive(Clone, Copy)]
pub(crate) struct HistorySteps<'a> {
    steps: &'a VecDeque<Step>,
}

impl<'a> HistorySteps<'a> {
    /// How many steps.
    pub(crate) fn len(self) -> usize {
        self.steps.len()
    }

    /// The oldest step.
    #[cfg(test)]
    pub(crate) fn first(self) -> Option<&'a Step> {
        self.steps.front()
    }

    /// The steps, oldest first.
    #[cfg(test)]
    pub(crate) fn iter(self) -> vec_deque::Iter<'a, Step> {
        self.steps.iter()
    }

    /// The steps numbered after `last`, oldest first, and the rank of the first of them,
    /// found by halves: when `last` and the steps after it left by the front, they start
    /// at the oldest still there.
    pub(crate) fn after(self, last: StepNumber) -> (usize, vec_deque::Iter<'a, Step>) {
        let rank = self.steps.partition_point(|step| step.number <= last);
        (rank, self.steps.range(rank..))
    }

    /// The rank of the step numbered `number`, found by halves: the steps are numbered in
    /// their order.
    pub(crate) fn rank_of(self, number: StepNumber) -> Option<usize> {
        self.steps
            .binary_search_by_key(&number, |step| step.number)
            .ok()
    }
}

impl core::ops::Index<usize> for HistorySteps<'_> {
    type Output = Step;

    fn index(&self, rank: usize) -> &Step {
        &self.steps[rank]
    }
}

/// Whether two lists of keys may touch the same field: a list left empty says nothing, so
/// it may touch anything.
fn keys_overlap(first: &[ChangeKey], second: &[ChangeKey]) -> bool {
    first.is_empty() || second.is_empty() || first.iter().any(|key| second.contains(key))
}

/// The bounds of a history.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct HistoryBounds {
    /// `history.max_steps`.
    pub max_steps: u32,
    /// `history.max_slices`.
    pub max_slices: u32,
    /// `history.max_bytes`.
    pub max_bytes: u64,
}

/// The history of one document.
#[derive(Default)]
struct DocumentHistory {
    document: Option<DocumentId>,
    /// The steps, oldest first; those from `applied` on are undone, redoable. A ring with
    /// two ends: the oldest leave by the front under the bounds, and neither a trim nor a
    /// reading moves the steps that stay.
    steps: VecDeque<Step>,
    applied: usize,
    /// The steps that could be redone before the batch all or nothing under way edited the
    /// document, oldest first, their bytes counted: its rollback puts them back, its end drops
    /// them. Empty outside such a batch.
    redoable_before_batch: VecDeque<Step>,
    /// The steps the last `history.clear` set aside, oldest first; they too leave by the
    /// front.
    reserve: VecDeque<Step>,
    /// The last step that left before the first of `steps`, trimmed or set aside: where the
    /// document is when none of `steps` is applied. `None`: nothing ever left.
    base: Option<StepNumber>,
    /// The same before the first of `reserve`.
    reserve_base: Option<StepNumber>,
    next: u64,
    saved: Saved,
    /// The steps of which the document holds a part: an undo or a redo of theirs is cut between
    /// two boundaries, or failed after some slices.
    halfway: Vec<StepNumber>,
    /// A step of `halfway` left for good: the document holds its part, and no undo nor redo
    /// makes it whole.
    halved: bool,
    bytes: u64,
    /// Those of its steps the batch all or nothing under way recorded (`HistoryStore::batch`).
    batch_bytes: u64,
    /// The newest step any of its steps ever absorbed past: an undo below it cannot meet a
    /// cover, and looks no further. Never lowered, so always a bound.
    absorbed_most: Option<StepNumber>,
}

/// Where a document was saved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Saved {
    /// At this step, the last applied then (none: before any step ever recorded).
    At(Option<StepNumber>),
    /// At this step, the document halfway through another: the saved state as long as these
    /// steps hold the same part of it and no step is redone.
    Halfway(Option<StepNumber>),
    /// The saved state is no step any more: a drag changed the saved step, or a step the
    /// document was saved halfway through went on.
    Lost,
}

impl Default for Saved {
    fn default() -> Self {
        Self::At(None)
    }
}

impl DocumentHistory {
    /// Whether the document is at its saved state.
    fn is_clean(&self) -> bool {
        self.saved == self.here()
    }

    /// Where the document is, as a save notes it.
    fn here(&self) -> Saved {
        if self.halfway.is_empty() && !self.halved {
            Saved::At(self.position())
        } else {
            Saved::Halfway(self.position())
        }
    }

    /// The newest applied steps, as long as the call `invocation` made them, newest first.
    fn newest_of(&self, invocation: InvocationId) -> impl Iterator<Item = &Step> {
        self.steps
            .range(..self.applied)
            .rev()
            .take_while(move |step| step.invocation == invocation)
    }

    /// `step` left the document halfway, or went on: what was saved halfway is no more.
    fn stays_halfway(&mut self, step: StepNumber) {
        if !self.halfway.contains(&step) {
            self.halfway.push(step);
        }
        self.leaves_saved_half();
    }

    /// `step` went to its end: the document holds no part of it any more.
    fn ends_whole(&mut self, step: StepNumber) {
        if let Some(rank) = self.halfway.iter().position(|half| *half == step) {
            self.halfway.swap_remove(rank);
            self.leaves_saved_half();
        }
    }

    /// Steps left for good: those of them the document holds a part of need no place any more.
    fn forget_halves(&mut self) {
        let Self {
            steps,
            reserve,
            redoable_before_batch,
            halfway,
            halved,
            ..
        } = self;
        let held = halfway.len();
        halfway.retain(|half| {
            [&*steps, &*reserve, &*redoable_before_batch]
                .into_iter()
                .any(|steps| steps.binary_search_by_key(half, |step| step.number).is_ok())
        });
        *halved |= halfway.len() < held;
    }

    fn leaves_saved_half(&mut self) {
        if let Saved::Halfway(_) = self.saved {
            self.saved = Saved::Lost;
        }
    }

    /// The step the document is at: the last applied, or the last that left before them all.
    /// A step set aside or trimmed is still the one a saved document was saved at.
    fn position(&self) -> Option<StepNumber> {
        self.last_applied().or(self.base)
    }

    /// The `count` oldest steps leave.
    fn drop_oldest(&mut self, count: usize) {
        if let Some(last) = self.steps.drain(..count).next_back() {
            self.base = Some(last.number);
        }
        self.applied = self.applied.saturating_sub(count);
        self.forget_halves();
    }

    fn step_bytes(step: &Step) -> u64 {
        u64::try_from(step.entry.bytes()).unwrap_or(u64::MAX)
    }

    fn bytes_of<'a>(steps: impl IntoIterator<Item = &'a Step>) -> u64 {
        steps.into_iter().map(Self::step_bytes).sum()
    }

    /// Whether undoing its last `count` applied steps would undo a step a gesture covers
    /// (the gesture absorbed edits past it, on the same fields) while that gesture stays: the
    /// value of before would erase the gesture's. A cover undone by the same call refuses
    /// nothing.
    fn covers(&self, count: usize) -> bool {
        let first = self.applied.saturating_sub(count);
        let undone = self.steps.range(first..self.applied);
        let Some(lowest) = undone.clone().next().map(|step| step.number) else {
            return false;
        };
        // No step ever absorbed past the lowest undone: nothing covers, nothing to read.
        if self.absorbed_most.is_none_or(|most| most < lowest) {
            return false;
        }
        // Only the staying steps that went on past the lowest undone; for each, only the
        // undone steps it went past (the steps are numbered in their order).
        self.steps.range(..first).any(|older| {
            older.absorbed_past.is_some_and(|past| {
                past >= lowest
                    && undone
                        .clone()
                        .take_while(|step| step.number <= past)
                        .any(|step| keys_overlap(older.entry.keys(), step.entry.keys()))
            })
        })
    }

    /// How many of its oldest steps a trim may take: applied ones, never the last step.
    fn removable(&self) -> usize {
        self.applied.min(self.steps.len().saturating_sub(1))
    }

    fn recount(&mut self) {
        self.bytes = Self::bytes_of(&self.steps)
            + Self::bytes_of(&self.reserve)
            + Self::bytes_of(&self.redoable_before_batch);
    }

    /// Drops the steps that could be redone, those a batch keeps included: a new edit replaces
    /// them.
    fn drop_redoable(&mut self) {
        let dropped = Self::bytes_of(self.steps.range(self.applied..));
        self.bytes = self.bytes.saturating_sub(dropped);
        self.steps.truncate(self.applied);
        self.drop_kept_redoable();
    }

    /// Takes the steps that could be redone out of the steps, kept for the rollback of the batch
    /// all or nothing under way: an edit of this batch replaces them, for good only once the batch
    /// ends.
    fn keep_redoable(&mut self) {
        self.redoable_before_batch
            .extend(self.steps.drain(self.applied..));
    }

    /// Drops the steps [`Self::keep_redoable`] kept: nothing puts them back any more.
    fn drop_kept_redoable(&mut self) {
        let dropped = Self::bytes_of(&self.redoable_before_batch);
        self.bytes = self.bytes.saturating_sub(dropped);
        self.redoable_before_batch.clear();
        self.forget_halves();
    }

    /// The edits of the batch undone, puts the steps that could be redone before it in their
    /// place.
    fn put_redoable_back(&mut self) {
        self.steps.truncate(self.applied);
        self.steps.append(&mut self.redoable_before_batch);
        self.forget_halves();
        self.recount();
    }

    /// Trims under the bounds: the reserve first, then the oldest steps; a step bigger than
    /// the bound alone is kept alone; a step that can be redone stays, as its document is
    /// before it. No step leaves before the whole reserve: put back, the reserve would stand
    /// under steps that do not follow it. The bytes are counted as the steps leave, once each;
    /// they leave by the front, and the steps that stay do not move.
    fn trim(&mut self, bounds: HistoryBounds) -> (u32, u64) {
        let before = self.bytes;
        let max_steps = usize::try_from(bounds.max_steps).unwrap_or(usize::MAX);
        let mut reserve_out = 0;
        let many = self.steps.len() > max_steps && self.removable() > 0;
        while (many || self.bytes > bounds.max_bytes) && reserve_out < self.reserve.len() {
            self.bytes = self
                .bytes
                .saturating_sub(Self::step_bytes(&self.reserve[reserve_out]));
            reserve_out += 1;
        }
        if let Some(last) = self.reserve.drain(..reserve_out).next_back() {
            self.reserve_base = Some(last.number);
        }
        let mut steps_out = 0;
        let removable = self.removable();
        while (self.steps.len() - steps_out > max_steps || self.bytes > bounds.max_bytes)
            && steps_out < removable
        {
            self.bytes = self
                .bytes
                .saturating_sub(Self::step_bytes(&self.steps[steps_out]));
            steps_out += 1;
        }
        self.drop_oldest(steps_out);
        let removed = t3dd_base::saturated_u32(reserve_out + steps_out);
        (removed, before.saturating_sub(self.bytes))
    }
}

/// How `history.undo` is asked.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum UndoRequest {
    /// The last step.
    Last,
    /// From the last step down to `step`, included: linear.
    Cascade(StepNumber),
    /// One step that may not be the last: the selective path, blocked in P1.
    Selective(StepNumber),
    /// The last steps of an author: blocked in P1.
    ByAuthor,
    /// Every step of a batch or gesture, in every document.
    Group(StepGroup),
}

/// What an undo, a redo, a clear or a restore did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HistoryOutcome {
    /// The steps undone, redone, set aside or put back.
    pub steps: Vec<(DocumentId, StepNumber)>,
    /// The revision of the document after.
    pub revision: Revision,
    /// The bytes set aside or put back.
    pub bytes: u64,
    /// The oldest steps a restore put past the bounds, gone at once.
    pub trimmed: Option<RecordedStep>,
    /// Whether an entry answered `Continue`: the call runs again at the next boundary, and
    /// its outcome then holds every step of the call.
    pub unfinished: bool,
}

/// Why an undo or a redo stopped, and what it leaves changed: it puts nothing back.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryFailed {
    /// The error of the step that failed.
    pub error: CommandError,
    /// The steps the call undid before it, in every document: they stay undone.
    pub steps: Vec<(DocumentId, StepNumber)>,
    /// The steps left with some of their slices done, each with its document: the one that
    /// failed, and those of a group the call had cut and gives up.
    pub halfway: Vec<(DocumentId, StepNumber)>,
}

impl From<CommandError> for Box<HistoryFailed> {
    fn from(error: CommandError) -> Self {
        Self::new(HistoryFailed {
            error,
            steps: Vec::new(),
            halfway: Vec::new(),
        })
    }
}

impl core::fmt::Display for HistoryFailed {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.error.fmt(f)
    }
}

impl std::error::Error for HistoryFailed {}

impl HistoryFailed {
    /// The code of its error.
    pub fn code(&self) -> t3dd_base::ErrorCode {
        self.error.code()
    }

    /// Every step it leaves changed, undone or halfway.
    pub(crate) fn changed(&self) -> Vec<(DocumentId, StepNumber)> {
        [self.steps.as_slice(), &self.halfway].concat()
    }

    /// The error the call answers: it names each document the call undid steps of before the one
    /// that failed, and the oldest of them, its hint that of `stopped` (`STOPPED_BEFORE_ITS_END`
    /// for a call, `ROLLBACK_STOPPED` for the rollback of a batch). Its text is built, as that of
    /// a batch: a call that failed, never the steady path of a boundary.
    pub(crate) fn said(self, stopped: &'static MessageTemplate) -> CommandError {
        let Self {
            mut error, steps, ..
        } = self;
        if steps.is_empty() {
            return error;
        }
        let mut text = crate::envelope::message_text(&error);
        text.push_str("; already undone, and left so:");
        for (rank, (document, _)) in steps.iter().enumerate() {
            if steps[..rank].iter().any(|(seen, _)| seen == document) {
                continue;
            }
            let oldest = steps
                .iter()
                .rev()
                .find(|(other, _)| other == document)
                .map_or(StepNumber(0), |(_, step)| *step);
            name_document(&mut text, rank == 0, *document, oldest);
        }
        error.0.message = ErrorMessage::built(stopped, text, Vec::new());
        error
    }
}

/// The template of the error of a call that stopped after it undid steps.
pub(crate) static STOPPED_BEFORE_ITS_END: MessageTemplate = MessageTemplate::checked(
    "{what}",
    &["what"],
    Some(
        "history.list shows what is applied; the same call goes on with what is left; history.redo puts a step back",
    ),
    Some("history.list"),
);

/// The template of the error of the rollback of a batch that stopped: the batch does not go on, so
/// the steps left are undone by hand.
static ROLLBACK_STOPPED: MessageTemplate = MessageTemplate::checked(
    "{what}",
    &["what"],
    Some(
        "history.list shows what is applied; undo each step of the batch left with history.undo: each starts over and goes to its end; raise history.max_slices first when a step never ends",
    ),
    Some("history.list"),
);

/// The error of a batch all or nothing whose step failed by `cause`, and whose rollback `stopped`
/// before its end: the step at fault first, then what the rollback says it leaves.
pub(crate) fn not_put_back(cause: &CommandError, mut stopped: CommandError) -> CommandError {
    let text = format!(
        "{}; the batch is not put back whole: {}",
        crate::envelope::message_text(cause),
        crate::envelope::message_text(&stopped)
    );
    stopped.0.message = ErrorMessage::built(&ROLLBACK_STOPPED, text, Vec::new());
    stopped
}

/// Adds to `text` that `document` is changed down to its step `oldest`, the first named of its
/// list or not.
fn name_document(text: &mut String, first: bool, document: DocumentId, oldest: StepNumber) {
    let comma = if first { "" } else { "," };
    text.push_str(&format!(
        "{comma} document {document} down to step {}",
        oldest.0
    ));
}

/// Adds to `out` what `document` lost, joined to what it lost already in this pass.
fn trimmed_into(
    out: &mut Vec<RecordedStep>,
    document: DocumentId,
    history: &DocumentHistory,
    steps: u32,
    bytes: u64,
) {
    let step = history.last_applied().unwrap_or(StepNumber(0));
    match out.iter_mut().find(|done| done.document == document) {
        Some(done) => {
            done.removed_steps = done.removed_steps.saturating_add(steps);
            done.removed_bytes = done.removed_bytes.saturating_add(bytes);
            done.step = step;
        }
        None => out.push(RecordedStep {
            document,
            step,
            removed_steps: steps,
            removed_bytes: bytes,
        }),
    }
}

/// An undo or a redo cut between two boundaries: one entry answered `Continue`.
#[derive(Clone, Debug, PartialEq)]
struct Slicing {
    document: DocumentId,
    step: StepNumber,
    undo: bool,
    slice: u32,
    /// The steps the call finished in the boundaries before.
    done: Vec<(DocumentId, StepNumber)>,
    /// The call that runs again to end it (`claim_cut`).
    by: Option<InvocationId>,
    /// The group it undoes, in every document.
    group: Option<StepGroup>,
}

/// The store of the histories of the documents a track holds: a stack per document.
pub struct HistoryStore {
    documents: Vec<DocumentHistory>,
    bounds: HistoryBounds,
    slicing: Vec<Slicing>,
    /// The batch all or nothing under way: no step leaves a document it edits before it ends, so
    /// that its rollback finds every one of them. A batch whose handler panicked leaves its own
    /// here, which no later call shares: the next batch, all or nothing or not, replaces it.
    batch: Option<StepGroup>,
}

impl HistoryStore {
    /// An empty store under `bounds`. They come checked, each in the range of its setting
    /// (`history.max_steps`, `history.max_slices`, `history.max_bytes`: the registry of settings
    /// judges; checked in a debug build).
    pub fn new(bounds: HistoryBounds) -> Self {
        use crate::settings::bounds as b;
        debug_assert!(
            (b::HISTORY_MAX_STEPS_LEAST..=b::HISTORY_MAX_STEPS_MOST).contains(&bounds.max_steps)
                && (b::HISTORY_MAX_SLICES_LEAST..=b::HISTORY_MAX_SLICES_MOST)
                    .contains(&bounds.max_slices)
                && (b::HISTORY_MAX_BYTES_LEAST..=b::HISTORY_MAX_BYTES_MOST)
                    .contains(&bounds.max_bytes),
            "the bounds of a history out of their ranges: {bounds:?}"
        );
        Self {
            documents: Vec::new(),
            bounds,
            slicing: Vec::new(),
            batch: None,
        }
    }

    /// Opens a batch: `group` when it is all or nothing, `None` when it is not. The steps of
    /// `group` stay past the bounds until it ends, by `close_batch` or by its rollback
    /// (`StepSink::rollback_scope`), and so do the steps before them, which a batch put back
    /// leaves as they were. Said by every batch, so that none is judged by one that panicked.
    pub(crate) fn open_batch(&mut self, group: Option<StepGroup>) {
        self.batch = group;
        for history in &mut self.documents {
            history.batch_bytes = 0;
            // Left by a batch that panicked.
            history.drop_kept_redoable();
        }
    }

    /// Checks that the batch all or nothing under way holds no more than `history.max_bytes` in
    /// each document, the steps before it not counted: a document holds at most, over what it held
    /// before, that bound and what the step past it recorded. One step heavier than the bound by
    /// itself is admitted alone, as `trim` keeps it. Read between two steps of the batch, the one
    /// past the bound recorded: the rollback undoes it with the others.
    pub(crate) fn batch_fits(&self) -> Result<(), CommandError> {
        let Some(group) = self.batch else {
            return Ok(());
        };
        let fits = self.documents.iter().all(|history| {
            history.batch_bytes <= self.bounds.max_bytes || !history.ends_with_two_of(group)
        });
        if fits {
            return Ok(());
        }
        Err(CommandError::new(
            codes::LIMIT_EXCEEDED,
            t3dd_base::message!(
                "the steps of this batch hold more than {setting} in one document: the batch is all or nothing, so it undoes every step it applied",
                setting = names::HISTORY_MAX_BYTES;
                hint = "raise history.max_bytes, or cut the batch into smaller ones"
            ),
        ))
    }

    /// Ends the batch all or nothing under way, every step applied: the documents it edited come
    /// back under the bounds, and what could be redone in them before it is dropped. What each
    /// lost to the bounds, for `history.trimmed`.
    pub(crate) fn close_batch(&mut self) -> Vec<RecordedStep> {
        let mut out = Vec::new();
        let Some(group) = self.batch.take() else {
            return out;
        };
        for history in &mut self.documents {
            history.drop_kept_redoable();
            if let Some(document) = history.document
                && history
                    .last_applied_step()
                    .is_some_and(|step| step.group == group)
            {
                let (steps, bytes) = history.trim(self.bounds);
                if steps > 0 {
                    trimmed_into(&mut out, document, history, steps, bytes);
                }
            }
        }
        out
    }

    /// Applies new bounds, at the next boundary.
    pub fn set_bounds(&mut self, bounds: HistoryBounds) {
        self.bounds = bounds;
    }

    /// The bounds in force.
    pub fn bounds(&self) -> HistoryBounds {
        self.bounds
    }

    /// The bytes of every history of the store.
    pub fn total_bytes(&self) -> u64 {
        self.documents.iter().map(|history| history.bytes).sum()
    }

    /// Brings the histories of the store under `share` bytes: the reserves of
    /// `history.clear` first, then the oldest applied steps of the biggest histories; a
    /// history keeps its last step and every step that can be redone. What each document
    /// lost, in `out`.
    pub fn trim_to(&mut self, share: u64, out: &mut Vec<RecordedStep>) {
        // No batch is under way here: one that panicked left what no rollback puts back.
        for history in &mut self.documents {
            history.drop_kept_redoable();
        }
        let mut total = self.total_bytes();
        let Self {
            documents, slicing, ..
        } = self;
        // A document whose undo or redo is cut keeps every step: its cut names one of them.
        let cut = |history: &DocumentHistory| {
            slicing
                .iter()
                .any(|cut| Some(cut.document) == history.document)
        };
        for history in documents.iter_mut() {
            if total <= share {
                return;
            }
            if cut(history) {
                continue;
            }
            let Some(document) = history.document else {
                continue;
            };
            let freed = DocumentHistory::bytes_of(&history.reserve);
            if freed > 0 {
                let removed = t3dd_base::saturated_u32(history.reserve.len());
                history.reserve.clear();
                history.forget_halves();
                history.bytes = history.bytes.saturating_sub(freed);
                total = total.saturating_sub(freed);
                trimmed_into(out, document, history, removed, freed);
            }
        }
        // The biggest history first; from it, its oldest applied steps, a step that can be
        // redone never, its last step never: one `drain` per history, which either brings
        // the total under the share or leaves that history nothing more to give. No list.
        while total > share {
            let Some(history) = documents
                .iter_mut()
                .filter(|history| {
                    history.document.is_some() && history.removable() > 0 && !cut(history)
                })
                .max_by_key(|history| history.bytes)
            else {
                return;
            };
            let Some(document) = history.document else {
                return;
            };
            let removable = history.removable();
            let (mut count, mut freed) = (0, 0_u64);
            while count < removable && total.saturating_sub(freed) > share {
                freed = freed.saturating_add(DocumentHistory::step_bytes(&history.steps[count]));
                count += 1;
            }
            history.drop_oldest(count);
            history.bytes = history.bytes.saturating_sub(freed);
            total = total.saturating_sub(freed);
            trimmed_into(
                out,
                document,
                history,
                t3dd_base::saturated_u32(count),
                freed,
            );
        }
    }

    fn history(&mut self, document: DocumentId) -> Option<&mut DocumentHistory> {
        history_in(&mut self.documents, document)
    }

    /// `error`, which stopped the rollback of the call `invocation`, naming each document of `left`
    /// that still holds steps of it applied: the oldest of them, and the one undone halfway.
    fn naming_left(
        &mut self,
        mut error: CommandError,
        left: &[DocumentId],
        invocation: InvocationId,
    ) -> CommandError {
        let mut text = crate::envelope::message_text(&error);
        text.push_str("; steps of the batch still applied:");
        for (rank, &document) in left.iter().enumerate() {
            let Some(history) = self.history(document) else {
                continue;
            };
            let Some(oldest) = history.newest_of(invocation).last() else {
                continue;
            };
            name_document(&mut text, rank == 0, document, oldest.number);
            let half = history
                .newest_of(invocation)
                .find(|step| history.halfway.contains(&step.number));
            if let Some(half) = half {
                text.push_str(&format!(", its step {} half undone", half.number.0));
            }
        }
        error.0.message = ErrorMessage::built(&ROLLBACK_STOPPED, text, Vec::new());
        error
    }

    fn history_or_new(&mut self, document: DocumentId) -> &mut DocumentHistory {
        let rank = match self
            .documents
            .iter()
            .position(|history| history.document == Some(document))
        {
            Some(rank) => rank,
            None => {
                self.documents.push(DocumentHistory {
                    document: Some(document),
                    next: 1,
                    ..DocumentHistory::default()
                });
                self.documents.len() - 1
            }
        };
        &mut self.documents[rank]
    }

    /// The steps of `document`, oldest first, and how many are applied, read where they
    /// lie: no step moves for a reading.
    pub(crate) fn steps(&self, document: DocumentId) -> Option<(HistorySteps<'_>, usize)> {
        self.documents
            .iter()
            .find(|history| history.document == Some(document))
            .map(|history| {
                (
                    HistorySteps {
                        steps: &history.steps,
                    },
                    history.applied,
                )
            })
    }

    /// The bytes of the history of `document`.
    pub fn bytes(&mut self, document: DocumentId) -> u64 {
        self.history(document).map_or(0, |history| history.bytes)
    }

    /// Marks the current step of `document` as the saved one: the document is clean when its
    /// current step is that one.
    pub fn mark_saved(&mut self, document: DocumentId) {
        if let Some(history) = self.history(document) {
            history.saved = history.here();
        }
    }

    /// The group numbered `number`: a batch or a gesture, whichever made the step. Batches
    /// and gestures draw from one counter, so a number names one group; it is searched in
    /// the applied steps of every document (a step cut between two boundaries stays
    /// applied until it ends), so a call resumed after its first documents were undone still
    /// finds it.
    pub fn group_numbered(&self, number: u64) -> Option<StepGroup> {
        self.documents
            .iter()
            .flat_map(|history| history.steps.range(..history.applied).rev())
            .map(|step| step.group)
            .find(|group| match group {
                StepGroup::Batch(batch) => batch.0 == number,
                StepGroup::Gesture(gesture) => gesture.0 == number,
                _ => false,
            })
    }

    /// Whether `document` is at its saved step.
    pub fn is_clean(&mut self, document: DocumentId) -> bool {
        self.history(document)
            .is_none_or(|history| history.is_clean())
    }

    /// Undoes as asked. Linear only: `Selective` and `ByAuthor` are blocked.
    pub fn undo(
        &mut self,
        document: DocumentId,
        request: UndoRequest,
        documents: &mut OpenDocuments,
        call: UndoCall<'_>,
    ) -> Result<HistoryOutcome, Box<HistoryFailed>> {
        match request {
            UndoRequest::Selective(step) => {
                let last = self
                    .history(document)
                    .ok_or_else(unknown_document)?
                    .last_applied();
                if last != Some(step) {
                    return Err(selective_blocked().into());
                }
                self.undo_steps(document, 1, documents, call)
            }
            UndoRequest::ByAuthor => Err(selective_blocked().into()),
            UndoRequest::Last => self.undo_steps(document, 1, documents, call),
            UndoRequest::Cascade(step) => {
                let history = self.history(document).ok_or_else(unknown_document)?;
                let count = history
                    .steps
                    .range(..history.applied)
                    .rev()
                    .position(|candidate| candidate.number == step)
                    .map(|back| back + 1)
                    .ok_or_else(unknown_step)?;
                self.undo_steps(document, count, documents, call)
            }
            UndoRequest::Group(group) => self.undo_group(document, group, documents, call),
        }
    }

    /// Undoes every step of `group`, document after document; one that goes on stops the call
    /// there (`unfinished`).
    fn undo_group(
        &mut self,
        document: DocumentId,
        group: StepGroup,
        documents: &mut OpenDocuments,
        call: UndoCall<'_>,
    ) -> Result<HistoryOutcome, Box<HistoryFailed>> {
        let mut outcome = HistoryOutcome::default();
        // A document where a newer step covers the group: undoing it would be the
        // selective path.
        // The last applied step first: one read, which spares the walk when it is
        // the group's or absent.
        let covered = self.documents.iter().any(|history| {
            history
                .last_applied_step()
                .is_some_and(|step| step.group != group)
                && history.holds_group(group)
        });
        if covered {
            return Err(selective_blocked().into());
        }
        // Each document, with how many of its last steps are the group's; every one
        // checked before the first step is undone.
        let mut targets: Vec<(DocumentId, usize)> = Vec::new();
        for history in &self.documents {
            let Some(target) = history.document else {
                continue;
            };
            let count = history
                .steps
                .range(..history.applied)
                .rev()
                .take_while(|step| step.group == group)
                .count();
            if count > 0 {
                if history.covers(count) {
                    return Err(selective_blocked().into());
                }
                call.fits_its_boundary(
                    history
                        .steps
                        .range(history.applied - count..history.applied),
                )?;
                targets.push((target, count));
            }
        }
        for (target, count) in targets {
            let done = match self.undo_steps(target, count, documents, call) {
                Ok(done) => done,
                Err(mut failed) => {
                    // The documents before it stay undone: the failure names them too.
                    outcome.steps.append(&mut failed.steps);
                    failed.steps = outcome.steps;
                    return Err(failed);
                }
            };
            outcome.steps.extend(done.steps);
            if done.unfinished {
                // The cut keeps every step the call undid, in every document.
                if let Some(cut) = self.slicing.last_mut() {
                    let mut done = core::mem::take(&mut outcome.steps);
                    done.append(&mut cut.done);
                    cut.done = done;
                    cut.group = Some(group);
                }
                outcome.unfinished = true;
                return Ok(outcome);
            }
        }
        // Read at the end: the document named may have been undone at a boundary before.
        if let Some(access) = documents.get_mut(document) {
            outcome.revision = access.revision();
        }
        Ok(outcome)
    }

    /// Gives the cut the last undo or redo left to the call `by`, which runs again to end it:
    /// until then the calls that touch what it holds wait (`is_held`).
    pub(crate) fn claim_cut(&mut self, by: InvocationId) {
        if let Some(cut) = self.slicing.last_mut() {
            cut.by = Some(by);
        }
    }

    /// Whether the call `by` has an undo or a redo cut between two boundaries: it waits for no
    /// other.
    pub(crate) fn is_cut_by(&self, by: InvocationId) -> bool {
        self.slicing.iter().any(|cut| cut.by == Some(by))
    }

    /// Whether a call undoes or redoes `document` over several boundaries, or a group that holds a
    /// step of it.
    pub(crate) fn is_held(&self, document: DocumentId) -> bool {
        self.slicing.iter().any(|cut| {
            cut.by.is_some()
                && (cut.document == document
                    || cut.done.iter().any(|(done, _)| *done == document)
                    || cut.group.is_some_and(|group| {
                        self.documents.iter().any(|history| {
                            history.document == Some(document) && history.holds_group(group)
                        })
                    }))
        })
    }

    /// Adds to `out` the documents that hold an applied step of the group numbered `number`.
    pub(crate) fn documents_of_group(&self, number: u64, out: &mut Vec<DocumentId>) {
        if let Some(group) = self.group_numbered(number) {
            out.extend(
                self.documents
                    .iter()
                    .filter(|history| history.holds_group(group))
                    .filter_map(|history| history.document),
            );
        }
    }

    /// Lets go the cuts of the calls that are over, `alive` says which are not: nobody would end
    /// them. What each did stays, its document halfway: the steps it changed, by call.
    pub(crate) fn let_go_of_ended(
        &mut self,
        mut alive: impl FnMut(InvocationId) -> bool,
    ) -> Vec<(InvocationId, Vec<(DocumentId, StepNumber)>)> {
        let mut gone = Vec::new();
        self.slicing.retain_mut(|cut| {
            let Some(by) = cut.by.filter(|by| !alive(*by)) else {
                return true;
            };
            let mut changed = core::mem::take(&mut cut.done);
            changed.push((cut.document, cut.step));
            gone.push((by, changed));
            false
        });
        gone
    }

    /// Whether an undo or a redo is cut between two boundaries.
    pub(crate) fn has_cuts(&self) -> bool {
        !self.slicing.is_empty()
    }

    /// The call `by` failed: a cut it left at a boundary before would hold its document for ever.
    /// It is given up, and `failed` names what it did, but for the steps another call redid since.
    pub(crate) fn give_up(
        &mut self,
        by: InvocationId,
        mut failed: Box<HistoryFailed>,
    ) -> Box<HistoryFailed> {
        let Self {
            documents, slicing, ..
        } = self;
        slicing.retain_mut(|cut| {
            if cut.by != Some(by) {
                return true;
            }
            let mut steps = core::mem::take(&mut cut.done);
            steps.retain(|(document, number)| {
                !history_in(documents, *document).is_some_and(|history| {
                    history
                        .steps
                        .range(..history.applied)
                        .any(|step| step.number == *number)
                })
            });
            steps.append(&mut failed.steps);
            failed.steps = steps;
            failed.halfway.push((cut.document, cut.step));
            false
        });
        failed
    }

    /// Undoes the last `count` applied steps of `document`, newest first. An entry that answers
    /// `Continue` stops a call alone there (`unfinished`), to go on at the next boundary; a batch
    /// refuses it before the first step is undone, and its rollback runs it to its end.
    fn undo_steps(
        &mut self,
        document: DocumentId,
        count: usize,
        documents: &mut OpenDocuments,
        call: UndoCall<'_>,
    ) -> Result<HistoryOutcome, Box<HistoryFailed>> {
        let most = self.bounds.max_slices;
        let access = documents.get_mut(document).ok_or_else(unknown_document)?;
        let history = history_in(&mut self.documents, document).ok_or_else(unknown_document)?;
        // Every step checked before the first is undone: a refusal undoes nothing.
        if history.covers(count) {
            return Err(selective_blocked().into());
        }
        call.fits_its_boundary(
            history
                .steps
                .range(history.applied.saturating_sub(count)..history.applied),
        )?;
        let mut slicing = take_cut(&mut self.slicing, document, true)?;
        let mut outcome = HistoryOutcome::default();
        if let Some(cut) = slicing.as_mut() {
            outcome.steps.append(&mut cut.done);
        }
        for _ in 0..count {
            let Some(last) = history.applied.checked_sub(1) else {
                break;
            };
            let step = &history.steps[last];
            let number = step.number;
            let first = slice_of(slicing.as_ref(), document, number, true);
            let progress = run_slices(|ctx| step.entry.revert(access, ctx), most, call, first)
                .map_err(|failed| {
                    failed.leaves(history, number, core::mem::take(&mut outcome.steps))
                })?;
            if let Some(slice) = progress {
                history.stays_halfway(number);
                self.slicing.push(Slicing {
                    document,
                    step: number,
                    undo: true,
                    slice,
                    done: core::mem::take(&mut outcome.steps),
                    by: None,
                    group: None,
                });
                outcome.unfinished = true;
                outcome.revision = access.revision();
                return Ok(outcome);
            }
            history.ends_whole(number);
            history.applied = last;
            outcome.steps.push((document, number));
        }
        outcome.revision = access.revision();
        Ok(outcome)
    }

    /// Redoes the last undone step of `document`; an entry that answers `Continue` goes on
    /// at the next boundary (`unfinished`), and a batch refuses it before any effect.
    pub fn redo(
        &mut self,
        document: DocumentId,
        documents: &mut OpenDocuments,
        call: UndoCall<'_>,
    ) -> Result<HistoryOutcome, Box<HistoryFailed>> {
        let most = self.bounds.max_slices;
        let access = documents.get_mut(document).ok_or_else(unknown_document)?;
        let history = history_in(&mut self.documents, document).ok_or_else(unknown_document)?;
        call.fits_its_boundary(history.steps.get(history.applied))?;
        let slicing = take_cut(&mut self.slicing, document, false)?;
        let mut outcome = HistoryOutcome::default();
        if let Some(step) = history.steps.get(history.applied) {
            let number = step.number;
            let first = slice_of(slicing.as_ref(), document, number, false);
            let progress = run_slices(|ctx| step.entry.reapply(access, ctx), most, call, first)
                .map_err(|failed| failed.leaves(history, number, Vec::new()))?;
            if let Some(slice) = progress {
                history.stays_halfway(number);
                self.slicing.push(Slicing {
                    document,
                    step: number,
                    undo: false,
                    slice,
                    done: Vec::new(),
                    by: None,
                    group: None,
                });
                outcome.unfinished = true;
                outcome.revision = access.revision();
                return Ok(outcome);
            }
            history.ends_whole(number);
            // A step redone writes its own values, over the part a document saved halfway held:
            // back at the same step, it may not be what was saved.
            history.leaves_saved_half();
            outcome.steps.push((document, number));
            history.applied += 1;
        }
        outcome.revision = access.revision();
        Ok(outcome)
    }

    /// Whether an undo or a redo of `document` is cut between two boundaries: a new step
    /// waits until it ends.
    pub fn is_sliced(&self, document: DocumentId) -> bool {
        self.slicing.iter().any(|cut| cut.document == document)
    }

    /// Sets every step of `document` aside, in its reserve (the last clear only; one that finds
    /// no step leaves the reserve as it is). Clearing the history changes nothing of the
    /// document: it stays at the step it is at, saved or not.
    pub fn clear(&mut self, document: DocumentId) -> Result<HistoryOutcome, CommandError> {
        if self.is_sliced(document) {
            return Err(sliced());
        }
        let history = self.history(document).ok_or_else(unknown_document)?;
        history.drop_redoable();
        if history.steps.is_empty() {
            return Ok(HistoryOutcome::default());
        }
        let position = history.position();
        let outcome = HistoryOutcome {
            steps: history
                .steps
                .iter()
                .map(|step| (document, step.number))
                .collect(),
            bytes: DocumentHistory::bytes_of(&history.steps),
            ..HistoryOutcome::default()
        };
        // The rings change places: the steps to come find the room of the old reserve, and what
        // it lacks is taken here, once.
        history.reserve.clear();
        core::mem::swap(&mut history.reserve, &mut history.steps);
        history.steps.reserve(history.reserve.len());
        history.reserve_base = core::mem::replace(&mut history.base, position);
        history.applied = 0;
        history.forget_halves();
        history.recount();
        Ok(outcome)
    }

    /// Puts the reserve of `document` back under the steps done since, then trims under the
    /// bounds: what left is in `trimmed`.
    pub fn restore(&mut self, document: DocumentId) -> Result<HistoryOutcome, CommandError> {
        if self.is_sliced(document) {
            return Err(sliced());
        }
        let bounds = self.bounds;
        let history = self.history(document).ok_or_else(unknown_document)?;
        if history.reserve.is_empty() {
            return Err(CommandError::new(
                codes::NOTHING_TO_RESTORE,
                t3dd_base::message!("this document has no cleared steps to restore"),
            ));
        }
        let mut outcome = HistoryOutcome {
            steps: history
                .reserve
                .iter()
                .map(|step| (document, step.number))
                .collect(),
            bytes: DocumentHistory::bytes_of(&history.reserve),
            ..HistoryOutcome::default()
        };
        history.applied += history.reserve.len();
        history.reserve.append(&mut history.steps);
        core::mem::swap(&mut history.reserve, &mut history.steps);
        history.base = history.reserve_base.take();
        history.recount();
        let (removed, bytes) = history.trim(bounds);
        if removed > 0 {
            outcome.trimmed = Some(RecordedStep {
                document,
                step: history.last_applied().unwrap_or(StepNumber(0)),
                removed_steps: removed,
                removed_bytes: bytes,
            });
        }
        Ok(outcome)
    }

    /// Forgets `document`, at its close: its reserve goes too.
    pub fn forget(&mut self, document: DocumentId) {
        self.slicing.retain(|cut| cut.document != document);
        self.documents
            .retain(|history| history.document != Some(document));
    }

    /// Gives the steps of `document` room for at least `capacity` steps before its first,
    /// and returns the room it got: a test that needs to know where the ring wraps checks
    /// that room before it counts on it.
    #[cfg(test)]
    pub(crate) fn reserve_steps(&mut self, document: DocumentId, capacity: usize) -> usize {
        let steps = &mut self.history_or_new(document).steps;
        steps.reserve_exact(capacity);
        steps.capacity()
    }

    /// How many steps of `document` hold a place as left halfway.
    #[cfg(test)]
    pub(crate) fn halves(&mut self, document: DocumentId) -> usize {
        self.history(document)
            .map_or(0, |history| history.halfway.len())
    }

    /// Where each step of `document` lies in memory, oldest first, read without laying the
    /// ring out: a step that moves changes its place. A move copies a step's bytes as they
    /// are and leaves no trace in what the step holds, so everything read through a step
    /// is the same wherever it lies: its address is the only witness that the steps stay
    /// where they lie. The address is only
    /// compared, never dereferenced, and exists only under `#[cfg(test)]`.
    #[cfg(test)]
    pub(crate) fn step_places(&self, document: DocumentId) -> Vec<usize> {
        self.steps(document)
            .map(|(steps, _)| {
                steps
                    .iter()
                    .map(|step| core::ptr::from_ref(step).addr())
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl DocumentHistory {
    /// Whether one of its applied steps is of `group`.
    fn holds_group(&self, group: StepGroup) -> bool {
        self.steps
            .range(..self.applied)
            .any(|step| step.group == group)
    }

    /// Whether its last two applied steps, at least, are of `group`.
    fn ends_with_two_of(&self, group: StepGroup) -> bool {
        let mut newest = self.steps.range(..self.applied).rev();
        let mut is_of = || newest.next().is_some_and(|step| step.group == group);
        is_of() && is_of()
    }

    /// Trims under `bounds` once a step is recorded; not for a step of the batch all or nothing
    /// under way (`in_batch`), whose end trims: its bytes, `gone` replaced by `added`, are counted
    /// for that batch instead.
    fn trim_after_record(
        &mut self,
        bounds: HistoryBounds,
        in_batch: bool,
        (gone, added): (u64, u64),
    ) -> (u32, u64) {
        if in_batch {
            self.batch_bytes = self.batch_bytes.saturating_sub(gone).saturating_add(added);
            return (0, 0);
        }
        self.trim(bounds)
    }

    fn last_applied_step(&self) -> Option<&Step> {
        self.applied
            .checked_sub(1)
            .and_then(|last| self.steps.get(last))
    }

    fn last_applied(&self) -> Option<StepNumber> {
        self.last_applied_step().map(|step| step.number)
    }
}

impl HistoryStore {
    fn record_step(
        &mut self,
        scope: &StepScope,
        document: DocumentId,
        revision: Option<Revision>,
        entry: Box<dyn UndoEntry>,
    ) -> Result<RecordedStep, CommandError> {
        let bounds = self.bounds;
        let in_batch = self.batch == Some(scope.group);
        if self.is_sliced(document) {
            return Err(CommandError::new(
                codes::INVALID_STATE,
                t3dd_base::message!("an undo of this document goes on over several steps; record after it ends"; hint_command = "history.list"),
            ));
        }
        let history = self.history_or_new(document);
        // A new edit drops what could be redone; that of a batch all or nothing, at its end only.
        if in_batch {
            history.keep_redoable();
        } else {
            history.drop_redoable();
        }
        // A gesture stays one step: its edits join its last step even past a step of another
        // author (an agent's call during a person's drag).
        let saved = history.saved;
        let newest = history.last_applied();
        if let StepGroup::Gesture(_) | StepGroup::Batch(_) = scope.group
            && let Some(last) = history
                .steps
                .range_mut(..history.applied)
                .rev()
                .find(|step| step.group == scope.group)
        {
            let before = DocumentHistory::step_bytes(last);
            if last.entry.absorb(entry.as_ref()) {
                let number = last.number;
                // Newer steps stand after it: an undo of one of them must not erase this.
                if newest.is_some_and(|newest| newest > number) {
                    last.absorbed_past = newest.max(last.absorbed_past);
                    history.absorbed_most = history.absorbed_most.max(last.absorbed_past);
                }
                // Saved at this step or after: the document is no longer what was saved.
                if let Saved::At(Some(at)) | Saved::Halfway(Some(at)) = saved
                    && at >= number
                {
                    history.saved = Saved::Lost;
                }
                let after = DocumentHistory::step_bytes(last);
                history.bytes = history.bytes.saturating_sub(before).saturating_add(after);
                let (removed_steps, removed_bytes) =
                    history.trim_after_record(bounds, in_batch, (before, after));
                return Ok(RecordedStep {
                    document,
                    step: number,
                    removed_steps,
                    removed_bytes,
                });
            }
        }
        let number = StepNumber(history.next);
        history.next += 1;
        let revision = revision.unwrap_or(Revision(history.next));
        let step = Step {
            number,
            label: scope.label,
            group: scope.group,
            invocation: scope.invocation,
            author: scope.author,
            revision,
            entry,
            absorbed_past: None,
        };
        let added = DocumentHistory::step_bytes(&step);
        history.bytes = history.bytes.saturating_add(added);
        history.steps.push_back(step);
        history.applied = history.steps.len();
        let (removed_steps, removed_bytes) =
            history.trim_after_record(bounds, in_batch, (0, added));
        Ok(RecordedStep {
            document,
            step: number,
            removed_steps,
            removed_bytes,
        })
    }
}

impl StepSink for HistoryStore {
    fn record(
        &mut self,
        scope: &StepScope,
        document: DocumentId,
        entry: Box<dyn UndoEntry>,
    ) -> Result<RecordedStep, CommandError> {
        self.record_step(scope, document, None, entry)
    }

    fn record_at(
        &mut self,
        scope: &StepScope,
        document: DocumentId,
        revision: Revision,
        entry: Box<dyn UndoEntry>,
    ) -> Result<RecordedStep, CommandError> {
        self.record_step(scope, document, Some(revision), entry)
    }

    fn rollback_scope(
        &mut self,
        scope: &StepScope,
        documents: &mut OpenDocuments,
    ) -> Result<(), CommandError> {
        let group = scope.group;
        self.batch = None;
        let targets: Vec<DocumentId> = self
            .documents
            .iter()
            .filter(|history| {
                history
                    .steps
                    .range(..history.applied)
                    .any(|step| step.invocation == scope.invocation && step.group == group)
            })
            .filter_map(|history| history.document)
            .collect();
        let call = UndoCall {
            pace: Pace::ToItsEnd,
            ..UndoCall::at(TickIndex(0))
        };
        for (rank, &document) in targets.iter().enumerate() {
            let history = self.history(document).ok_or_else(unknown_document)?;
            let count = history.newest_of(scope.invocation).count();
            if let Err(failed) = self.undo_steps(document, count, documents, call) {
                let error = failed.said(&ROLLBACK_STOPPED);
                // Edits of the batch stay in these documents: what could be redone does not
                // follow them.
                for &left in &targets[rank..] {
                    if let Some(history) = self.history(left) {
                        history.drop_kept_redoable();
                    }
                    if let Some(access) = documents.get_mut(left) {
                        access.follow_batch(BatchMoment::Ends);
                    }
                }
                documents.follow_batch(BatchMoment::PutBack);
                return Err(self.naming_left(error, &targets[rank..], scope.invocation));
            }
            if let Some(history) = self.history(document) {
                history.put_redoable_back();
            }
        }
        documents.follow_batch(BatchMoment::PutBack);
        Ok(())
    }

    fn store(&mut self) -> Option<&mut HistoryStore> {
        Some(self)
    }
}

/// The cut of `document`, taken out of the list.
fn take_cut(
    cuts: &mut Vec<Slicing>,
    document: DocumentId,
    undo: bool,
) -> Result<Option<Slicing>, CommandError> {
    let Some(rank) = cuts.iter().position(|cut| cut.document == document) else {
        return Ok(None);
    };
    if cuts[rank].undo != undo {
        return Err(sliced());
    }
    Ok(Some(cuts.swap_remove(rank)))
}

/// The refusal of a call on a document whose undo or redo goes on over several steps.
pub(crate) fn sliced() -> CommandError {
    CommandError::new(
        codes::INVALID_STATE,
        t3dd_base::message!("an undo or a redo of this document goes on over several steps; call again after it ends"; hint_command = "history.list"),
    )
}

/// The history of `document`, borrowed apart from the rest of the store.
fn history_in(
    histories: &mut [DocumentHistory],
    document: DocumentId,
) -> Option<&mut DocumentHistory> {
    histories
        .iter_mut()
        .find(|history| history.document == Some(document))
}

/// The slice an entry resumes at: the one after the last cut, when the cut is its own.
fn slice_of(cut: Option<&Slicing>, document: DocumentId, step: StepNumber, undo: bool) -> u32 {
    cut.filter(|cut| cut.document == document && cut.step == step && cut.undo == undo)
        .map_or(0, |cut| cut.slice)
}

/// Why the slices of a step stopped before its end.
struct SlicesFailed {
    error: CommandError,
    /// Whether slices of the step were done before: they stay in the document.
    halfway: bool,
}

impl SlicesFailed {
    /// The failure of `step`, `steps` undone by its call before it: the document of `history` is
    /// halfway through it when some of its slices were done.
    fn leaves(
        self,
        history: &mut DocumentHistory,
        step: StepNumber,
        steps: Vec<(DocumentId, StepNumber)>,
    ) -> Box<HistoryFailed> {
        if self.halfway {
            history.stays_halfway(step);
        }
        Box::new(HistoryFailed {
            error: self.error,
            steps,
            halfway: history
                .document
                .filter(|_| self.halfway)
                .map(|document| (document, step))
                .into_iter()
                .collect(),
        })
    }
}

/// Runs an undo or a redo from slice `first`: one slice for a call alone (the next slice to
/// run when it answers `Continue`), every slice to its end otherwise (`None`: done). A step
/// of many slices stays one step. An entry that still goes on after `most` slices
/// (`history.max_slices`) is taken for one that never ends: its step fails, so that neither a
/// boundary nor the documents it holds are ever kept by it.
fn run_slices(
    mut slice: impl FnMut(&mut UndoCtx<'_>) -> Result<UndoProgress, CommandError>,
    most: u32,
    call: UndoCall<'_>,
    first: u32,
) -> Result<Option<u32>, Box<SlicesFailed>> {
    let mut ctx = UndoCtx {
        tick: call.tick,
        slice: first,
        until: call.until,
    };
    loop {
        match slice(&mut ctx) {
            Ok(UndoProgress::Done) => return Ok(None),
            Ok(UndoProgress::Continue) => ctx.slice += 1,
            Err(error) => {
                return Err(Box::new(SlicesFailed {
                    error,
                    halfway: ctx.slice > 0,
                }));
            }
        }
        if ctx.slice >= most {
            return Err(Box::new(SlicesFailed {
                error: never_ends(most, call.pace.place()),
                halfway: true,
            }));
        }
        if call.pace == Pace::Slices {
            return Ok(Some(ctx.slice));
        }
    }
}

/// The failure of a step that still goes on after `most` slices (`history.max_slices`): an undo
/// or a redo, or an edit run to its end as a step of a batch. Its text says what the failure
/// leaves at `place`; this is the one place that writes it, but for the advice of a rollback,
/// that of `ROLLBACK_STOPPED` (`HistoryStore::naming_left`).
pub(crate) fn never_ends(most: u32, place: StepPlace) -> CommandError {
    let message = match place {
        StepPlace::Alone => t3dd_base::message!(
            "the step still goes on after {most} slices (`history.max_slices`): the document stays halfway, part of the step done",
            most = most;
            hint = "raise history.max_slices, then call again: the step starts over and goes to its end"
        ),
        StepPlace::AtomicBatch => t3dd_base::message!(
            "the step still goes on after {most} runs (`history.max_slices`): the batch is all or nothing, so it undoes every step it applied",
            most = most;
            hint = "raise history.max_slices, then call the batch again; or call this step alone, out of the batch: it goes on over several boundaries"
        ),
        StepPlace::Batch => t3dd_base::message!(
            "the step still goes on after {most} runs or slices (`history.max_slices`): it stops there, its document halfway, part of the step done; the steps before it stay applied",
            most = most;
            hint = "raise history.max_slices; called again, an undo or a redo starts over and goes to its end, but an edit goes on from the document as this step left it"
        ),
        StepPlace::Rollback => t3dd_base::message!(
            "the step still goes on after {most} slices (`history.max_slices`): the batch stops putting its steps back there, this document halfway, part of the step undone; its other steps may stay applied",
            most = most
        ),
    };
    CommandError::new(codes::STEP_FAILED, message)
}

/// The refusal of the selective undo, blocked until the reading of the patents.
pub(crate) fn selective_blocked() -> CommandError {
    CommandError::new(
        codes::SELECTIVE_UNDO_BLOCKED,
        t3dd_base::message!(
            "undoing a step that is not the last one, or by author, is blocked: reading of patents pending (T-NON-55)";
            hint = "undo linearly, from the last step";
            hint_command = "history.undo"
        ),
    )
}

/// The error of a step the history does not hold any more.
pub(crate) fn unknown_step() -> CommandError {
    CommandError::new(
        codes::UNKNOWN_STEP,
        t3dd_base::message!("the step does not exist any more: trimmed by the bound, or set aside"; hint_command = "history.list"),
    )
}

/// A document cut into tiles of bytes, written tile by tile: what an entry of differences by
/// tile writes into.
pub trait TileTarget {
    /// Writes the bytes of `tile`.
    fn write_tile(&mut self, tile: u32, bytes: &[u8]) -> Result<(), CommandError>;
}

/// One tile of an entry of differences: its bytes before and after.
#[derive(Clone, Debug, PartialEq)]
pub struct TileDiff {
    /// The tile.
    pub tile: u32,
    /// Its bytes before the step.
    pub before: Box<[u8]>,
    /// Its bytes after the step.
    pub after: Box<[u8]>,
}

/// Puts the tiles back to one side, all or none: when a tile fails, those already written
/// go back to the other side, and the step answers `history.step_failed`. A tile that fails
/// to go back too stops none of the others; the answer says how many did not.
pub fn write_tiles_all_or_none(
    target: &mut dyn TileTarget,
    tiles: &[TileDiff],
    undo: bool,
) -> Result<(), CommandError> {
    fn side(diff: &TileDiff, before: bool) -> &[u8] {
        if before { &diff.before } else { &diff.after }
    }
    let pick = |diff, forward: bool| side(diff, forward == undo);
    for (done, diff) in tiles.iter().enumerate() {
        if target.write_tile(diff.tile, pick(diff, true)).is_err() {
            let stuck = tiles[..done]
                .iter()
                .rev()
                .filter(|back| target.write_tile(back.tile, pick(back, false)).is_err())
                .count();
            if stuck > 0 {
                return Err(CommandError::new(
                    codes::STEP_FAILED,
                    t3dd_base::message!(
                        "tile {tile} could not be put back, nor could {stuck} of the tiles written before it return to what they were",
                        tile = diff.tile,
                        stuck = stuck
                    ),
                ));
            }
            return Err(CommandError::new(
                codes::STEP_FAILED,
                t3dd_base::message!(
                    "tile {tile} could not be put back; every tile of the step stays as it was",
                    tile = diff.tile
                ),
            ));
        }
    }
    Ok(())
}
