//! The envelope of a call (`t3dd.result.v1`, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.2): the same on
//! every surface. A call accepted for a boundary travels as one box: it goes through the
//! queue of its track, is filled by the boundary, and comes back through the outbound
//! queue; the frame neither allocates nor frees to route it. The JSON is written by the
//! thread of the endpoint, never in the frame.

use std::io;

use serde::de::{self, Deserialize, Deserializer, IgnoredAny, MapAccess, Visitor};
use serde::ser::{self, Serialize, SerializeMap, Serializer};
use t3dd_base::{
    ArgValue, BuildSetting, BuiltDetail, ErrorCode, ErrorMessage, MessageArgs, MessageTemplate,
    NameLookup, TickIndex, TrackId, build_setting,
};
use t3dd_collections::{InlineVec, NameId, name_text};
use t3dd_reflect::{Reflect, ValueToSerde, write_path_names};

use crate::catalog::{GivenWayBack, WAY_BACK_KEY, WayBackAt, way_back_answered};
use crate::copies::CopyGroup;
use crate::decl::CommandId;
use crate::error::CommandError;
use crate::ids::{Author, CallOrigin, DocumentId, InvocationId, JobId, StepGroup, StepNumber};
use crate::persist::StoragePath;
use crate::play::PlayStamp;
use crate::registry::Registry;

/// The identifier of the format of the envelope.
pub const RESULT_FORMAT: &str = "t3dd.result.v1";

/// Setting default (command.envelope.max_warnings): the warnings a call gives in full, those
/// past them counted.
pub const MAX_WARNINGS_DEFAULT: u64 = 4;

/// Setting bound (command.envelope.max_warnings): one warning in full.
pub const MAX_WARNINGS_LEAST: u64 = 1;

/// Setting bound (command.envelope.max_warnings): the most warnings in full.
pub const MAX_WARNINGS_MOST: u64 = 16;

/// The build setting `command.envelope.max_warnings`, read once, at compile time: the
/// length of the fixed record of the warnings.
pub const MAX_WARNINGS_SETTING: BuildSetting = build_setting!(
    "command.envelope.max_warnings",
    "T3DD_COMMAND_ENVELOPE_MAX_WARNINGS",
    MAX_WARNINGS_DEFAULT,
    MAX_WARNINGS_LEAST,
    MAX_WARNINGS_MOST
);

/// The most warnings an envelope carries, as this build was compiled
/// (`command.envelope.max_warnings`): a fixed record, so that a warning at the boundary
/// allocates nothing. A warning past it is dropped and counted (`warnings_dropped`).
pub const WARNINGS_MAX: usize = MAX_WARNINGS_SETTING.value_usize();

/// What became of a call.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Status {
    /// The effect is applied.
    Done,
    /// Nothing to do: the state already was the target; no step, no event.
    Unchanged,
    /// The command failed.
    Failed,
    /// A job is running, or the application is deferred past the wait asked.
    Pending,
}

// Its table: every status, in the order the schema of the envelope lists them, each at its
// rank, checked against the enumeration by the compiler.
t3dd_base::define_choice_table!(pub(crate) Status { Done, Unchanged, Failed, Pending });

impl Status {
    /// The text form: a status is spelt once, here; `Status::of_text` reads it back, and the
    /// schema of the envelope (`schema.rs`) reads every one through `Status::ALL`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Unchanged => "unchanged",
            Self::Failed => "failed",
            Self::Pending => "pending",
        }
    }

    /// The status a text names, as [`Status::as_str`] writes it; `None` for any other text.
    fn of_text(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.as_str() == text)
    }
}

/// The step a call pushed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct UndoRef {
    /// The document.
    pub document: DocumentId,
    /// The step.
    pub step: StepNumber,
}

/// What a handler says beside its result: the warnings, codes in a fixed record, and the way back
/// it read after it applied (`CallSite::undone_by`), which follow the call together from its handler
/// to its envelope.
#[derive(Clone, Debug, Default)]
pub struct Warnings {
    codes: InlineVec<ErrorCode, WARNINGS_MAX>,
    dropped: u32,
    /// What undoes the call, when its handler named it: never by a command without allocation.
    pub(crate) way_back: Option<Box<GivenWayBack>>,
}

impl Warnings {
    /// Adds a warning; past `WARNINGS_MAX`, counts it as dropped.
    pub fn push(&mut self, code: ErrorCode) {
        if self.codes.contains(&code) {
            return;
        }
        if self.codes.push(code).is_err() {
            self.dropped = self.dropped.saturating_add(1);
        }
    }

    /// Names the call that undoes this one: see `CallSite::undone_by`.
    pub(crate) fn undone_by(&mut self, command: &'static str, args: serde_json::Value) {
        self.way_back = Some(Box::new(GivenWayBack::Command { command, args }));
    }

    /// Says that the call took nothing away, unless something says how it is undone.
    pub(crate) fn took_nothing(&mut self) {
        self.way_back
            .get_or_insert_with(|| Box::new(GivenWayBack::Nothing));
    }

    /// Says the group of the copies the call keeps, `file` one of its files: what undoes it, unless
    /// its handler says it itself.
    pub(crate) fn kept_in(&mut self, group: &CopyGroup, file: Option<&StoragePath>) {
        if matches!(
            self.way_back.as_deref(),
            None | Some(GivenWayBack::Copies { .. } | GivenWayBack::Nothing)
        ) {
            self.way_back = Some(Box::new(GivenWayBack::Copies {
                group: group.to_string(),
                file: file.map(StoragePath::to_text),
            }));
        }
    }

    /// Takes what a step of a job said after the steps before it: its warnings, and what undoes the
    /// call. Copies kept by a step never hide the way back an earlier one named itself.
    pub(crate) fn absorb(&mut self, step: Self) {
        for code in step.codes() {
            self.push(*code);
        }
        self.dropped = self.dropped.saturating_add(step.dropped);
        let named = self.way_back.as_deref().is_some_and(|said| {
            !matches!(said, GivenWayBack::Copies { .. } | GivenWayBack::Nothing)
        });
        match step.way_back.as_deref() {
            None => {}
            Some(GivenWayBack::Nothing) if self.way_back.is_some() => {}
            Some(GivenWayBack::Copies { .. }) if named => {}
            Some(_) => self.way_back = step.way_back,
        }
    }

    /// The warnings kept.
    pub fn codes(&self) -> &[ErrorCode] {
        self.codes.as_slice()
    }

    /// The warnings dropped for want of room.
    pub fn dropped(&self) -> u32 {
        self.dropped
    }
}

/// How a call reached the boundary.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum CallKind {
    /// A call of a surface or of the interface.
    Surface,
    /// The end of a source: its places in the windows of duplicates are freed.
    SourceEnded,
    /// The end of a background job, applied at the boundary of its track: an internal
    /// continuation carrying, by move, what the job made.
    JobEnd,
    /// A game action sampled from the inputs (`crate::PlayActionSink`): nobody waits for its
    /// answer, and its envelope goes back to the reserve of its track.
    Sampled,
}

/// Where the arguments of a call are in the journal of arguments of its source.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub(crate) struct ArgsRef {
    /// The position of the first byte, counted from the creation of the journal.
    pub(crate) at: u64,
    /// The bytes.
    pub(crate) len: u32,
}

/// The envelope of one call, filled as the call goes: the box that crosses the queues.
pub struct Envelope {
    /// The number of the call.
    pub invocation: InvocationId,
    /// The command, when the name was known.
    pub command: Option<CommandId>,
    /// What became of it.
    pub status: Status,
    /// The result: the effective state after an application, read back; a `Plan` for a dry
    /// run.
    pub result: Option<Box<dyn Reflect>>,
    /// The error, when failed.
    pub error: Option<CommandError>,
    /// The track.
    pub track: TrackId,
    /// The generation of the table of the track the call entered by (`TrackInbound::generation`),
    /// written as it enters its queue; 0 for a call that never entered one. The end of a job it
    /// started is applied only by the same generation of its track.
    pub(crate) generation: u64,
    /// The step whose boundary answered the call, a failure included. The one exception: the
    /// `pending` of a change of players dated for a group, marked that its answer follows, says
    /// no step (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/008-commandes-les-commandes-de-jeu-une-estamp.md, §3.16); its end says the step that
    /// applied the change.
    pub applied_at_tick: Option<TickIndex>,
    /// The step a line of a replay that is no game action was recorded at, on the track that paces
    /// it: the boundary of an earlier step keeps it, so that a line given while the step before it is
    /// played never applies a step early. None for any other call.
    pub(crate) not_before: Option<TickIndex>,
    /// The stamp of a game action.
    pub stamp: Option<PlayStamp>,
    /// How many steps the application followed the step aimed at.
    pub late_by: u64,
    /// The step pushed.
    pub undo: Option<UndoRef>,
    /// The job started.
    pub job: Option<JobId>,
    /// A `pending` that announces a second answer: a wait of its source gives the answer of
    /// end of this invocation later (`CallSource::answers_later`), set by the gate; or the
    /// boundary of its track holds the call until its change of players dated for a group
    /// applies, and puts out its end then (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1), set
    /// by the boundary. Written in JSON only when true, so that a caller that does not know it
    /// reads the answer as before.
    pub answer_follows: bool,
    /// For a `pending` of a command whose end is an event, nobody waiting for it any more: the
    /// command that reads its outcome again by the number of its invocation
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.3), said by the help of the answer.
    pub after_pending: Option<&'static str>,
    /// Whether it was a dry run.
    pub dry_run: bool,
    /// The warnings.
    pub warnings: Warnings,
    /// The number of the last event this call emitted.
    pub events_after: u64,
    /// The key of the request, given back.
    pub request_key: Option<String>,
    /// The arguments, read and checked, while the call travels.
    pub(crate) args: Option<Box<dyn Reflect>>,
    /// Where it comes from.
    pub(crate) origin: CallOrigin,
    /// Who made it.
    pub(crate) author: Author,
    /// What groups its step.
    pub(crate) group: StepGroup,
    /// How it reached the boundary.
    pub(crate) kind: CallKind,
    /// Its wait counted already, once, in `deferred_by_budget` or `deferred_by_room`: left by
    /// the budget of the boundary of its track, or in a list of node S2 (the ends in slices,
    /// the starts held, the commands waiting for a retry), where it is cleared when the call
    /// enters the list and kept while the call stays there, whatever its place.
    pub(crate) counted: bool,
    /// Written once to the record of the global commands, by node S2: a prepared command at
    /// its preparation, never again at its end.
    pub(crate) recorded: bool,
    /// The scopes of its caller, set at the gate: what a job it starts may do in its name.
    pub(crate) grants: crate::endpoint::Grants,
    /// The word of the client that made it ([`crate::consent::client_word`]), set at the gate: a job
    /// it starts is that client's to cancel.
    pub(crate) client: u64,
    /// The caller of the job this call starts, drawn before it went on as a job.
    pub(crate) spawned: Option<SpawnedCall>,
    /// Its arguments in the journal of its source.
    pub(crate) args_ref: ArgsRef,
    /// A global command prepared at node S2: what its preparation handed on, the issue of
    /// its job, the plan of its dry run. Travels with the call, never in its result; boxed,
    /// so that a call not prepared carries one empty word.
    pub(crate) prepared: Option<Box<PreparedCall>>,
    /// The boxes the envelope keeps for its next call of the same command while it rests in the
    /// reserve of its source (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1): made at the
    /// first give back, only for a source that keeps envelopes; boxed, so that any other envelope
    /// carries one empty word.
    pub(crate) kept: Option<Box<KeptBoxes>>,
    /// The places of answers this call still holds in the queue of its local source
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1): taken at the gate, one for each answer
    /// the call may still give; 0 for a call of any other source. It travels with the call from
    /// one path to the next; a hand over leaves one with the answer given now and moves the rest
    /// to who carries the call on (`hand_over`).
    pub(crate) local_promised: u8,
    /// The generation of the place of the local source these places were taken in: an answer
    /// of a generation ended is let go, never given to the next holder of the place.
    pub(crate) local_generation: u64,
    /// The place of the table of the answers held of its track its handler took
    /// (`CallSite::hold_answer`) and has not handed it over to yet: what the boundary gives back,
    /// in constant time, when the call ends without holding its answer. `None` for every call
    /// that took none.
    pub(crate) held_place: Option<u32>,
    /// The job of the call, when it went on as a job at a boundary, known (`running`) and not
    /// spawned yet: spawned once this envelope, its `pending`, enters the outbound queue or the
    /// queue of its local source (`Registry::push_out`, `Registry::send_local`,
    /// `Registry::send_out`), never before, so that the end of the job never passes it. Never
    /// copied, never handed over.
    pub(crate) launch: Option<Box<crate::jobs::ContinuedJob>>,
    /// The answer of a provider outside the host, relayed (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1): its result, its error and its warnings, written as the provider wrote them in
    /// place of those of the host. A box: one word for any other envelope.
    #[cfg(feature = "federation")]
    pub(crate) relayed: Option<Box<Relayed>>,
}

/// What an envelope relays of the answer of a provider outside the host: the members of the
/// envelope its provider wrote, read once (`WrittenEnvelope`), written again as they were.
#[cfg(feature = "federation")]
#[derive(Clone, Debug)]
pub(crate) struct Relayed {
    /// Its result as JSON; `Null` when it holds none.
    pub(crate) result: serde_json::Value,
    /// Its error as JSON; `Null` when it holds none.
    pub(crate) error: serde_json::Value,
    /// The codes of its warnings, in their order.
    pub(crate) warnings: Vec<String>,
    /// The warnings past those it wrote in full.
    pub(crate) warnings_dropped: u32,
}

#[cfg(feature = "federation")]
impl Relayed {
    /// The code of its error, when it holds one.
    pub(crate) fn error_code(&self) -> Option<&str> {
        self.error.get(CODE_KEY)?.as_str()
    }
}

/// The boxes of the last command of an envelope a source keeps (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md,
/// §3.5.1): its arguments and its result, out of the envelope while it rests, so
/// that a refusal of the gate answers without them as before; and the default of its result,
/// made once, at the first take for that command, which the result is set back to by a copy.
#[derive(Default)]
pub(crate) struct KeptBoxes {
    /// The box of the arguments, written over by the copy of those of the next call.
    pub(crate) args: Option<Box<dyn Reflect>>,
    /// The box of the result, set back to its default before the next call.
    pub(crate) result: Option<Box<dyn Reflect>>,
    /// The default of the result of the command of the envelope.
    pub(crate) result_default: Option<Box<dyn Reflect>>,
    /// The command the boxes are of: set when a reserve gives an envelope to a call of another
    /// command, its boxes emptied (`EnvelopeReserve::take`), and at a give back
    /// (`EnvelopeReserve::keep`), which empties boxes of another command: those a spare of a
    /// track brought to a call held of another command (`Envelope::hand_over_into`).
    pub(crate) of: Option<crate::decl::CommandId>,
    /// The room of a key of request, empty: of any key (`REQUEST_KEY_MAX_BYTES` bytes) in a
    /// spare of a track (`Envelope::ready_key_room`), where the boundary that holds a call
    /// writes the copy of its key (`Envelope::hand_over_into`), and in an envelope a source
    /// gave back, where the gate writes the key of the next call (`Envelope::write_request_key`);
    /// the key of an answer given back comes back here (`EnvelopeReserve::keep`). Of no command:
    /// kept when the boxes are emptied.
    pub(crate) key: String,
}

impl KeptBoxes {
    /// The boxes emptied, made of `command`: what its next call fills. The room of a key stays.
    pub(crate) fn empty_for(&mut self, command: Option<crate::decl::CommandId>) {
        let key = core::mem::take(&mut self.key);
        *self = Self {
            of: command,
            key,
            ..Self::default()
        };
    }
}

/// The bytes of the room of a key of request: any key holds there
/// ([`crate::REQUEST_KEY_MAX_BYTES`]).
pub(crate) fn key_room_bytes() -> usize {
    usize::try_from(crate::gate::REQUEST_KEY_MAX_BYTES).unwrap_or(usize::MAX)
}

/// `key` copied into the room of a key of `boxes` (`KeptBoxes::key`), which it takes: no
/// allocation when that room holds the key; else the room grows to the bytes of any key.
fn key_in_room(boxes: Option<&mut KeptBoxes>, key: &str) -> String {
    let mut room = boxes
        .map(|boxes| core::mem::take(&mut boxes.key))
        .unwrap_or_default();
    room.clear();
    if room.capacity() < key.len() {
        room.reserve_exact(key_room_bytes().max(key.len()));
    }
    room.push_str(key);
    room
}

/// What a prepared command carries from its preparation to its job, then to the end applied
/// at the boundary (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.15).
pub(crate) struct PreparedCall {
    /// The state its preparation handed on: read by the job, taken back by the end applied.
    pub(crate) handed: Option<Box<dyn core::any::Any + Send>>,
    /// How its job ended: what the end applied at the boundary reads.
    pub(crate) outcome: crate::jobs::JobState,
    /// Its job, once it has its place: what the end applied names, its job run or not.
    pub(crate) job: Option<crate::ids::JobId>,
    /// The plan of a dry run: its `#[plan]` played at node S2, then one line per file its job
    /// would have written.
    pub(crate) plan: Option<Box<crate::decl::Plan>>,
    /// The files a run of a step of its job in a dry run would have written: added to the
    /// plan once the step is over, never twice for a step run again.
    pub(crate) staged: Vec<crate::persist::WrittenFile>,
    /// The files a run of a step of its job in a dry run would have removed: added to the
    /// plan with the files written, under the same rule.
    pub(crate) staged_removals: Vec<crate::persist::StoragePath>,
    /// A caller waits for its final answer (`wait_ms`) on the invocation: what node S2 tells
    /// it, the job once started (its `pending` then not sent), or the end of a call that
    /// started none.
    pub(crate) wait: Option<crate::jobs::PreparedWait>,
}

impl PreparedCall {
    /// Before its preparation: nothing handed, its job not run.
    pub(crate) fn new() -> Self {
        Self {
            handed: None,
            outcome: crate::jobs::JobState::Finished,
            job: None,
            plan: None,
            staged: Vec::new(),
            staged_removals: Vec::new(),
            wait: None,
        }
    }

    /// Adds the files a step that ended well staged to the plan of the dry run: those it
    /// writes, then those it removes.
    pub(crate) fn commit_staged(&mut self) {
        let Some(plan) = self.plan.as_deref_mut() else {
            self.clear_staged();
            return;
        };
        for file in self.staged.drain(..) {
            plan.changes
                .push(format!("writes {} ({} bytes)", file.path, file.bytes));
            plan.bytes_written = plan.bytes_written.saturating_add(file.bytes);
        }
        for path in self.staged_removals.drain(..) {
            plan.changes.push(format!("removes {path}"));
        }
    }

    /// Forgets what a step staged: a step run again stages again, a step that failed adds
    /// nothing.
    pub(crate) fn clear_staged(&mut self) {
        self.staged.clear();
        self.staged_removals.clear();
    }
}

/// The caller of a job a call starts: its own invocation, drawn from the caller's source,
/// and who the caller is; and, for the resume of a checkpoint, the command its path names
/// and where the resume stands from one run of its job to the next. Never copied: a
/// mark or a folder it holds is given back once.
#[derive(Debug)]
pub(crate) struct SpawnedCall {
    pub(crate) invocation: InvocationId,
    pub(crate) origin: CallOrigin,
    pub(crate) author: Author,
    pub(crate) grants: crate::endpoint::Grants,
    /// The command its path names: the job of the call runs on its band from its first
    /// step, and the command resumed after it, in the same place of the runner; a point
    /// of another command is refused.
    pub(crate) asked: &'static crate::decl::CommandDecl,
    /// Where the resume of a checkpoint stands.
    pub(crate) resume: ResumeStep,
    /// The checkpoint this call marked as resumed and has not erased: the mark goes when
    /// the job ends otherwise (refused, cancelled, failed).
    pub(crate) marked: Option<crate::persist::StoragePath>,
    /// The adopted folder, by token, whose giving back by this job waits on the storage:
    /// taken again by its next run only, given back when the job ends otherwise.
    pub(crate) giving_back: Option<String>,
}

impl SpawnedCall {
    /// What the job takes up once the point is read, taken out of the case; `None`, the case
    /// left as it was, before.
    pub(crate) fn take_ready(&mut self) -> Option<Box<ResumedJob>> {
        if !matches!(self.resume, ResumeStep::Ready(_)) {
            return None;
        }
        match core::mem::replace(&mut self.resume, ResumeStep::Start) {
            ResumeStep::Ready(resumed) => Some(resumed),
            _ => None,
        }
    }

    /// Moves an old point kept on to its erasing, once the job resumed wrote its first point
    /// or comes to its end: whether its erasing is due, now or already.
    pub(crate) fn clearing_due(&mut self) -> bool {
        self.resume = match core::mem::replace(&mut self.resume, ResumeStep::Start) {
            ResumeStep::Kept(path) => ResumeStep::Clearing(path),
            other => other,
        };
        matches!(self.resume, ResumeStep::Clearing(_))
    }

    /// The old point of a job resumed, kept or being erased.
    pub(crate) fn old_point(&self) -> Option<&crate::persist::StoragePath> {
        match &self.resume {
            ResumeStep::Kept(path) | ResumeStep::Clearing(path) => Some(path),
            _ => None,
        }
    }
}

/// Where the resume of a checkpoint stands, from one run of its job to the next: one job,
/// one place, from the reading of the point to the end of the command resumed.
#[derive(Debug)]
pub(crate) enum ResumeStep {
    /// Nothing read yet.
    Start,
    /// The point read: what the job takes up once the step of the call is over.
    Ready(Box<ResumedJob>),
    /// The job runs the command resumed and the old point at this path stays, marked, until
    /// the command writes its first point of its own: a cancel or a death meanwhile leaves
    /// it, to resume.
    Kept(crate::persist::StoragePath),
    /// The first point of its own written, or the job at its end: the old point at this path
    /// is erased, then an adopted folder given back, in a pass of their own.
    Clearing(crate::persist::StoragePath),
}

/// What the job of a call `job.resume` takes up once the point is read: one box per resume,
/// made in a job, never in a frame.
#[derive(Debug)]
pub(crate) struct ResumedJob {
    /// The command resumed.
    pub(crate) decl: &'static crate::decl::CommandDecl,
    /// The stage the point kept.
    pub(crate) stage: u32,
    /// The state the point kept.
    pub(crate) state: Vec<u8>,
    /// Its arguments in JSON, for its checkpoints.
    pub(crate) args_json: Vec<u8>,
    /// Its own envelope: its invocation, its origin, its author, its scopes, its arguments
    /// and its result by default.
    pub(crate) envelope: Box<Envelope>,
    /// The point it resumes from.
    pub(crate) path: crate::persist::StoragePath,
}

/// The arguments and the result of a call, taken out of its envelope while its handler runs
/// with them (`Envelope::take_call_parts`).
pub(crate) type CallParts = (Box<dyn Reflect>, Box<dyn Reflect>);

impl Envelope {
    /// An envelope for a call of `invocation`, not yet applied.
    pub(crate) fn new(
        invocation: InvocationId,
        track: TrackId,
        origin: CallOrigin,
        author: Author,
    ) -> Self {
        Self {
            invocation,
            command: None,
            status: Status::Pending,
            result: None,
            error: None,
            track,
            generation: 0,
            applied_at_tick: None,
            not_before: None,
            stamp: None,
            late_by: 0,
            undo: None,
            job: None,
            answer_follows: false,
            after_pending: None,
            dry_run: false,
            warnings: Warnings::default(),
            events_after: 0,
            request_key: None,
            args: None,
            origin,
            author,
            group: StepGroup::Call,
            kind: CallKind::Surface,
            counted: false,
            recorded: false,
            grants: crate::endpoint::Grants::NONE,
            client: 0,
            spawned: None,
            args_ref: ArgsRef::default(),
            prepared: None,
            kept: None,
            local_promised: 0,
            local_generation: 0,
            held_place: None,
            launch: None,
            #[cfg(feature = "federation")]
            relayed: None,
        }
    }

    /// A spare envelope, of no call yet: the box a boundary moves a call it holds into
    /// (`Envelope::hand_over_into`), made at an opening or by the gate, off every frame.
    pub(crate) fn spare() -> Self {
        let mut spare = Self::new(
            InvocationId::NONE,
            TrackId::MAIN,
            CallOrigin::Link,
            Author::FIRST_PERSON,
        );
        spare.ready_key_room();
        spare
    }

    /// This envelope, given back, made a spare (`Envelope::spare`) of `command`, the command
    /// of its kept boxes: what it held goes; its kept boxes stay, with the room of any key.
    pub(crate) fn make_spare(&mut self, command: Option<crate::decl::CommandId>) {
        self.renew(
            InvocationId::NONE,
            TrackId::MAIN,
            CallOrigin::Link,
            Author::FIRST_PERSON,
        );
        self.command = command;
        self.ready_key_room();
    }

    /// Gives the kept boxes of a spare the room of any key of request
    /// ([`crate::REQUEST_KEY_MAX_BYTES`]), so that the boundary that holds a call into it
    /// copies the key of that call without an allocation. Off every frame; nothing when the
    /// room is there, as it is once a spare came back with it.
    fn ready_key_room(&mut self) {
        let room = key_room_bytes();
        let boxes = self.kept.get_or_insert_with(Box::default);
        if boxes.key.capacity() < room {
            boxes.key.clear();
            boxes.key.reserve_exact(room);
        }
    }

    /// The envelope made new for the call `invocation`, without an allocation (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md
    /// , §3.5.1): every field takes the value [`Envelope::new`] gives
    /// it; what it held goes; its kept boxes stay.
    pub(crate) fn renew(
        &mut self,
        invocation: InvocationId,
        track: TrackId,
        origin: CallOrigin,
        author: Author,
    ) {
        let kept = self.kept.take();
        *self = Self::new(invocation, track, origin, author);
        self.kept = kept;
    }

    /// The envelope of a call of `invocation` its endpoint will not answer, its link to the
    /// host gone (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.3): `failed`, `link.interrupted`, worth
    /// retrying with the same key of request; of no call ([`InvocationId::NONE`]) when the call
    /// had no number yet. Made by an endpoint, off every frame; it never enters the registry,
    /// so its origin and its author, which only the registry reads, are those of a call of the
    /// link by the first person.
    pub fn link_interrupted(invocation: InvocationId) -> Self {
        let mut envelope = Self::new(
            invocation,
            TrackId::MAIN,
            CallOrigin::Link,
            Author::FIRST_PERSON,
        );
        envelope.fail(
            CommandError::new(
                crate::codes::LINK_INTERRUPTED,
                t3dd_base::message!(
                    "the link to the host broke before this call was answered: call again with the same key of request"
                ),
            )
            .worth_retrying(),
        );
        envelope
    }

    /// A refusal a host makes of the call `invocation`, with `code` and the text of `template`
    /// filled with `args`: `failed`, made off every frame, and it never enters the registry.
    fn refused_by_its_host(
        invocation: InvocationId,
        code: ErrorCode,
        template: &'static MessageTemplate,
        args: MessageArgs,
    ) -> Self {
        let mut refusal = Self::link_interrupted(invocation);
        refusal.error = Some(CommandError::new(
            code,
            ErrorMessage::Encoded { template, args },
        ));
        refusal
    }

    /// The refusal of a call again of a key of request whose first call already waits on its
    /// connection (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md, §3.9.2): `command.busy`, worth
    /// retrying after `retry_after_ms` (`Registry::retry_after_ms`), of no call, never kept: the
    /// key stays in flight for the call that waits, whose answer goes to it. Written once, for
    /// every host that keeps keys of request.
    pub fn call_again_waits(retry_after_ms: u64) -> Self {
        Self::refused_worth_retrying(
            InvocationId::NONE,
            crate::codes::BUSY,
            &CALL_AGAIN_WAITS,
            retry_after_ms,
        )
    }

    /// The answer of a call again joined under its key to the call `invocation`, which nobody
    /// waits for any more and runs still, its own wait run out or none asked
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md, §3.9.3): `command.timeout`, worth retrying
    /// by the same key after `retry_after_ms`, so that a client never loops on the lock; never
    /// kept, the key left in flight. Written once, for every host that keeps keys of request.
    pub fn first_runs_still(invocation: InvocationId, retry_after_ms: u64) -> Self {
        Self::refused_worth_retrying(
            invocation,
            crate::codes::TIMEOUT,
            &FIRST_RUNS_STILL,
            retry_after_ms,
        )
    }

    /// A refusal of its host worth retrying, its text told the delay it advises.
    fn refused_worth_retrying(
        invocation: InvocationId,
        code: ErrorCode,
        template: &'static MessageTemplate,
        retry_after_ms: u64,
    ) -> Self {
        let mut args = MessageArgs::EMPTY;
        args.writer().write_all(&[&retry_after_ms]);
        let mut refused = Self::refused_by_its_host(invocation, code, template, args);
        refused.error = refused.error.map(CommandError::worth_retrying);
        refused
    }

    /// What a key of request keeps in the place of this answer, which does not hold in what its
    /// host keeps or writes, for the reason `why`: of an answer `pending` (the call runs still),
    /// a short `pending` of the same invocation, command, track and job, without result, which
    /// the end of the call replaces; of an answer of end, its refusal, not worth retrying, since
    /// calling it again would apply it again. `most_bytes` is the bound it passed, the lower of
    /// those of its host, under which the refusal advises a read again to stay. Written once, for
    /// every host.
    pub fn in_place(&self, why: InPlace, most_bytes: u64) -> Self {
        let mut args = MessageArgs::EMPTY;
        if why == InPlace::TooLong {
            args.writer().write_all(&[&most_bytes]);
        }
        let mut kept = Self::refused_by_its_host(self.invocation, why.code(), why.template(), args);
        if self.status == Status::Pending {
            kept.status = Status::Pending;
            kept.error = None;
            kept.job = self.job;
        }
        kept.command = self.command;
        kept.track = self.track;
        kept.request_key.clone_from(&self.request_key);
        kept
    }

    /// Why this envelope is the short refusal a key keeps in the place of an answer
    /// ([`Envelope::in_place`]), when it is one: its code and its very template, never an error
    /// of a command that has the same code.
    pub fn kept_in_place(&self) -> Option<InPlace> {
        let error = self.error.as_ref()?;
        InPlace::ALL.into_iter().find(|why| {
            error.code() == why.code() && core::ptr::eq(error.0.message.template(), why.template())
        })
    }

    /// The bytes a key of request counts for this envelope: its JSON, and `head`, the bytes its
    /// host writes around it (0 when it writes none). For a short envelope kept in the place of
    /// an answer, which always holds: unbounded, and `head` alone when it has no JSON.
    pub fn kept_bytes(&self, registry: &Registry, head: u64) -> u64 {
        match self.measure_json(registry, u64::MAX) {
            JsonMeasure::Fits(body) => body.saturating_add(head),
            JsonMeasure::Past | JsonMeasure::Unwritable => head,
        }
    }

    /// What a key of request keeps of this answer, and the bytes it counts, its host writing
    /// `head` bytes around it: the answer itself (`None`) when its JSON and `head` hold in
    /// `most`, the lower bound of its host (what a key keeps, and what a message holds for a
    /// host that bounds those); otherwise the short envelope kept in its place
    /// ([`Envelope::in_place`]), at its own measure. Measured without being written, and no
    /// further than the bound: one serialization that stops there. Written once, for every host:
    /// a host that writes no head around an envelope gives 0.
    pub fn kept_measure(&self, registry: &Registry, most: u64, head: u64) -> (Option<Self>, u64) {
        let why = match self.measure_json(registry, most.saturating_sub(head)) {
            JsonMeasure::Fits(body) => return (None, body.saturating_add(head)),
            // Past the lower bound, whichever it is: one text says it.
            JsonMeasure::Past => InPlace::TooLong,
            JsonMeasure::Unwritable => InPlace::Unwritable,
        };
        let kept = self.in_place(why, most);
        let bytes = kept.kept_bytes(registry, head);
        (Some(kept), bytes)
    }

    /// Marks the call failed with `error`.
    pub(crate) fn fail(&mut self, error: CommandError) {
        self.status = Status::Failed;
        self.error = Some(error);
    }

    /// Takes the arguments and the result of the call, for its handler to run with. Either one
    /// missing, nothing is given: the call is failed `internal`, and what was taken is let go.
    #[inline]
    pub(crate) fn take_call_parts(&mut self) -> Option<CallParts> {
        if let (Some(args), Some(result)) = (self.args.take(), self.result.take()) {
            return Some((args, result));
        }
        self.fail(crate::gate::internal());
        None
    }

    /// What a prepared call holds goes, once it is answered: the wait of its caller is told,
    /// and what its preparation handed on is dropped.
    pub(crate) fn release_prepared(&mut self) {
        if let Some(wait) = self.prepared.take().and_then(|prepared| prepared.wait) {
            wait.finished();
        }
    }

    /// The call handed over to who carries it on (a job, a confirmation): its arguments
    /// and its result move into a pending envelope of the same call, in a new box; this one
    /// keeps the rest (`handed`).
    pub(crate) fn hand_over(&mut self) -> Box<Envelope> {
        let request_key = self.request_key.clone();
        Box::new(self.handed(request_key))
    }

    /// The call handed over as `hand_over` does, into the box `into`, which it fills whole but
    /// for kept boxes, kept for the give back of its end: what a boundary that holds the answer
    /// of a call does with a spare envelope of its table (`SpareEnvelopes::take`), so that
    /// it never allocates nor frees. The key of request of the call, which both answers carry,
    /// is copied into the room of a key of the spare (`KeptBoxes::key`). A spare of the same
    /// command gives its boxes, whole, to this envelope, whose own the call emptied, and takes
    /// those: both come back whole, each with a room of a key (the room of this envelope stays
    /// here, the end brings the spare's back in its key). Boxes of another command stay as they
    /// are: the give back of its end empties them, on the thread of the caller (`KeptBoxes::of`).
    pub(crate) fn hand_over_into(&mut self, mut into: Box<Envelope>) -> Box<Envelope> {
        let mut kept = into.kept.take();
        let request_key = self.key_into(kept.as_deref_mut());
        if into.command.is_some() && into.command == self.command {
            core::mem::swap(&mut kept, &mut self.kept);
            // The room of a key of this envelope stays here: without it, this answer comes back
            // with none and the end with two, one freed and one made again at each call held.
            if let (Some(here), Some(there)) = (self.kept.as_deref_mut(), kept.as_deref_mut()) {
                core::mem::swap(&mut here.key, &mut there.key);
            }
        }
        *into = self.handed(request_key);
        into.kept = kept;
        into
    }

    /// Gives this envelope `key`, the key of request of its call, copied into the room of a key
    /// of its kept boxes (`KeptBoxes::key`), which it takes: no allocation once the envelope came
    /// back from a call with a key, the room made at the bytes of any key
    /// (`Envelope::ready_key_room`). The give back of the envelope brings the room back
    /// (`EnvelopeReserve::keep`). Nothing taken for a call without a key.
    pub(crate) fn write_request_key(&mut self, key: Option<&str>) {
        self.request_key = key.map(|key| key_in_room(self.kept.as_deref_mut(), key));
    }

    /// The copy of the key of request of this call, written into the room of a key of `boxes`
    /// (`KeptBoxes::key`), which it takes: no allocation when that room holds the key, as a
    /// spare's does (`Envelope::ready_key_room`). Nothing taken for a call without a key.
    fn key_into(&self, boxes: Option<&mut KeptBoxes>) -> Option<String> {
        Some(key_in_room(boxes, self.request_key.as_deref()?))
    }

    /// The pending envelope of the same call that carries it on, with `request_key`, the copy of
    /// the key of this call: its arguments and its result move there. Of the places of answers
    /// of a local source the call holds, this one keeps the place of the answer it gives now,
    /// and the call carried on takes the others (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1).
    fn handed(&mut self, request_key: Option<String>) -> Envelope {
        let kept_here = self.local_promised.min(1);
        let handed = self.local_promised - kept_here;
        self.local_promised = kept_here;
        Envelope {
            invocation: self.invocation,
            command: self.command,
            status: Status::Pending,
            result: self.result.take(),
            error: None,
            track: self.track,
            generation: self.generation,
            applied_at_tick: None,
            not_before: self.not_before,
            stamp: self.stamp,
            late_by: 0,
            undo: None,
            job: None,
            answer_follows: false,
            after_pending: None,
            dry_run: self.dry_run,
            warnings: Warnings::default(),
            events_after: 0,
            request_key,
            args: self.args.take(),
            origin: self.origin,
            author: self.author,
            group: self.group,
            kind: self.kind,
            counted: false,
            recorded: false,
            grants: self.grants,
            client: self.client,
            spawned: self.spawned.take(),
            args_ref: self.args_ref,
            prepared: self.prepared.take(),
            // The kept boxes stay with this envelope, which its caller gives back.
            kept: None,
            local_promised: handed,
            local_generation: self.local_generation,
            // The place is the call's until it is handed over: the envelope handed holds it then.
            held_place: None,
            launch: None,
            #[cfg(feature = "federation")]
            relayed: None,
        }
    }

    /// The answer of a dry run of a prepared command, once its steps are over: its plan, in
    /// place of the result of the command; a failure stays.
    pub(crate) fn settle_dry_run(&mut self) {
        if !self.dry_run {
            return;
        }
        if let Some(plan) = self
            .prepared
            .as_mut()
            .and_then(|prepared| prepared.plan.take())
        {
            let plan: Box<dyn Reflect> = plan;
            self.result = Some(plan);
            if self.status != Status::Failed {
                self.status = Status::Done;
            }
        }
    }

    /// A copy of the envelope, its result copied through the reflection; the arguments are
    /// not copied. Off the frame.
    pub fn duplicate(&self) -> Envelope {
        self.duplicate_with_key(self.request_key.clone())
    }

    /// [`Envelope::duplicate`] without its key of request, never copied: an answer kept under
    /// a key the table holds.
    pub(crate) fn duplicate_without_key(&self) -> Envelope {
        self.duplicate_with_key(None)
    }

    /// [`Envelope::duplicate`], its key of request `request_key`.
    fn duplicate_with_key(&self, request_key: Option<String>) -> Envelope {
        let result = self.result.as_deref().and_then(|value| {
            let mut copy = (value.type_desc().default_value?)();
            t3dd_reflect::copy_value(copy.as_mut(), value).ok()?;
            Some(copy)
        });
        Envelope {
            invocation: self.invocation,
            command: self.command,
            status: self.status,
            result,
            error: self.error.clone(),
            track: self.track,
            generation: self.generation,
            applied_at_tick: self.applied_at_tick,
            not_before: self.not_before,
            stamp: self.stamp,
            late_by: self.late_by,
            undo: self.undo,
            job: self.job,
            // Only the gate marks a `pending` it answers: a copy kept for a key of request
            // announces nothing, no wait answering it again.
            answer_follows: false,
            after_pending: self.after_pending,
            dry_run: self.dry_run,
            warnings: self.warnings.clone(),
            events_after: self.events_after,
            request_key,
            args: None,
            origin: self.origin,
            author: self.author,
            group: self.group,
            kind: self.kind,
            counted: self.counted,
            recorded: self.recorded,
            grants: self.grants,
            client: self.client,
            // A copy never holds what the call took.
            spawned: None,
            args_ref: self.args_ref,
            prepared: None,
            kept: None,
            // A copy holds no place of answer: only the call does.
            local_promised: 0,
            local_generation: 0,
            held_place: None,
            launch: None,
            #[cfg(feature = "federation")]
            relayed: self.relayed.clone(),
        }
    }

    /// The code of the error, when failed: always a code of the host, `None` for an envelope a
    /// provider outside the host answered and the host relays (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md,
    /// §3.14.1): a relayed failure is known by its status, its code read by
    /// [`Envelope::error_code_text`].
    pub fn error_code(&self) -> Option<ErrorCode> {
        self.error.as_ref().map(CommandError::code)
    }

    /// The code of the error as text, when failed: the code of the host, or, under the option
    /// `federation`, the code an envelope relays from a provider outside the host, which is no
    /// code of the host (`dev.*`, or a general code the provider gave). What a reader of a code
    /// reads, as the status of exit of a terminal (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1).
    pub fn error_code_text(&self) -> Option<&str> {
        if let Some(error) = &self.error {
            return Some(error.code().as_str());
        }
        #[cfg(feature = "federation")]
        {
            self.relayed.as_deref().and_then(Relayed::error_code)
        }
        #[cfg(not(feature = "federation"))]
        None
    }

    /// The message of the error, when failed: the text the envelope writes in `message`, its
    /// names written by their text; `None` when it holds no text, so that a reader says what
    /// stands for it. Off the frame.
    /// Under the option `federation`, the message of the error an envelope relays.
    pub fn error_text(&self) -> Option<String> {
        if let Some(error) = &self.error {
            return Some(message_text(error)).filter(|text| !text.is_empty());
        }
        #[cfg(feature = "federation")]
        {
            self.relayed
                .as_deref()
                .and_then(|relayed| relayed.error.get(MESSAGE_KEY)?.as_str())
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        }
        #[cfg(not(feature = "federation"))]
        None
    }

    /// The text of the field `field` of the result, as the envelope writes it; `None` when the
    /// result has no such field, or when it holds no text (an optional text absent included).
    /// Under the option `federation`, the text of the field `field` of the result an envelope
    /// relays.
    pub fn result_text(&self, field: &str) -> Option<&str> {
        #[cfg(feature = "federation")]
        if let Some(relayed) = self.relayed.as_deref() {
            return relayed.result.get(field)?.as_str();
        }
        let result = self.result.as_deref()?;
        let rank = result
            .type_desc()
            .fields
            .iter()
            .position(|described| described.name == field)?;
        let value = result.field(rank)?;
        t3dd_reflect::value_as::<String>(value)
            .or_else(|| t3dd_reflect::value_as::<Option<String>>(value)?.as_ref())
            .map(String::as_str)
    }

    /// The result as `T`, when it is one.
    pub fn result_as<T: Reflect>(&self) -> Option<&T> {
        self.result.as_deref().and_then(t3dd_reflect::value_as::<T>)
    }

    /// Writes the envelope as JSON, `t3dd.result.v1`. Off the frame.
    pub fn write_json(&self, registry: &Registry, out: &mut Vec<u8>) -> io::Result<()> {
        let mut serializer = serde_json::Serializer::new(out);
        EnvelopeJson {
            envelope: self,
            registry,
        }
        .serialize(&mut serializer)
        .map_err(io::Error::other)
    }

    /// The envelope as a JSON value, `t3dd.result.v1`: the same serialization as
    /// [`Envelope::write_json`], built as a value instead of a text, for a reader in the same
    /// process that would read the text again. Each number reads as the text writes it (an
    /// `f32` as the `f64` of the decimal the writer of `serde_json` gives it, not the bits of
    /// the `f32` widened). `Null` when it cannot be written (a number not finite in its
    /// result), where `write_json` fails. Off the frame.
    pub fn json_value(&self, registry: &Registry) -> serde_json::Value {
        EnvelopeJson {
            envelope: self,
            registry,
        }
        .serialize(value_out::ValueOut)
        .unwrap_or(serde_json::Value::Null)
    }

    /// The length of the JSON [`Envelope::write_json`] writes, counted without writing it, and
    /// no further than `most` bytes: the same serialization, into a counter. Off the frame.
    pub fn measure_json(&self, registry: &Registry, most: u64) -> JsonMeasure {
        let mut counter = ByteCounter { bytes: 0, most };
        let written = EnvelopeJson {
            envelope: self,
            registry,
        }
        .serialize(&mut serde_json::Serializer::new(&mut counter));
        match written {
            Ok(()) => JsonMeasure::Fits(counter.bytes),
            Err(_) if counter.bytes > most => JsonMeasure::Past,
            Err(_) => JsonMeasure::Unwritable,
        }
    }

    /// The envelope as a JSON text. Off the frame.
    pub fn to_json(&self, registry: &Registry) -> String {
        let mut out = Vec::new();
        if self.write_json(registry, &mut out).is_err() {
            out.clear();
        }
        String::from_utf8(out).unwrap_or_default()
    }
}

/// The refusal of a call again, of the same key or asking a person the same, whose first call
/// already waits on its connection.
static CALL_AGAIN_WAITS: MessageTemplate = MessageTemplate::checked(
    "the same call already waits on this connection: its answer goes to it; call again once it is answered, in {retry_after_ms} ms at the earliest",
    &["retry_after_ms"],
    None,
    None,
);

/// The answer of a call again joined under its key whose wait ran out, its first call running
/// still: nothing kept, the key left in flight.
static FIRST_RUNS_STILL: MessageTemplate = MessageTemplate::checked(
    "the first call of this key runs still, and did not answer within the wait: call again by the same key in {retry_after_ms} ms to wait for its answer",
    &["retry_after_ms"],
    None,
    None,
);

/// The refusal kept under a key in the place of an answer too long, written at once or kept
/// under its key: one text, whatever bound it passed, since a measure stops at the lower bound
/// and knows no other; it advises that bound.
static TOO_LONG: MessageTemplate = MessageTemplate::checked(
    "the call was applied, and its answer is too long to send, or too long to keep under its key: do not call it again; read its result again, in parts smaller than {most_bytes} bytes",
    &["most_bytes"],
    None,
    None,
);

/// The refusal kept under a key in the place of an answer without JSON (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2).
static UNWRITABLE: MessageTemplate = MessageTemplate::checked(
    "the call ran, and its answer cannot be written: do not call it again; read its result another way",
    &[],
    None,
    None,
);

/// Why a key of request keeps a short envelope in the place of an answer
/// ([`Envelope::in_place`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InPlace {
    /// Past the lower bound of its host: what a key keeps, or what a message holds.
    TooLong,
    /// It has no JSON (a number that is not finite, for one).
    Unwritable,
}

impl InPlace {
    /// Fixed (structure): every one, for a refusal kept to be told apart from any other.
    const ALL: [Self; 2] = [Self::TooLong, Self::Unwritable];

    /// The code of its refusal: `command.answer_too_large`, or `command.io_failed`.
    pub(crate) fn code(self) -> ErrorCode {
        match self {
            Self::TooLong => crate::codes::ANSWER_TOO_LARGE,
            Self::Unwritable => crate::codes::IO_FAILED,
        }
    }

    /// The template of its refusal.
    fn template(self) -> &'static MessageTemplate {
        match self {
            Self::TooLong => &TOO_LONG,
            Self::Unwritable => &UNWRITABLE,
        }
    }
}

/// What [`Envelope::measure_json`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsonMeasure {
    /// The JSON takes these bytes, within the bound.
    Fits(u64),
    /// The JSON is longer than the bound: counted no further.
    Past,
    /// The envelope has no JSON (a number that is not finite, for one).
    Unwritable,
}

/// A writer that keeps nothing: it counts the bytes, and refuses once they pass `most`; with
/// `most` at `u64::MAX`, it never refuses, so that the serializer that writes into it never
/// makes its error (the journal of the arguments, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1).
pub(crate) struct ByteCounter {
    pub(crate) bytes: u64,
    most: u64,
}

impl ByteCounter {
    /// A counter that never refuses.
    pub(crate) const fn unbounded() -> Self {
        Self {
            bytes: 0,
            most: u64::MAX,
        }
    }
}

impl io::Write for ByteCounter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.bytes = self
            .bytes
            .saturating_add(u64::try_from(buf.len()).unwrap_or(u64::MAX));
        if self.bytes > self.most {
            // Never read: an error of a kind alone, boxed only by the serializer that wraps it.
            return Err(io::ErrorKind::Other.into());
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl core::fmt::Debug for Envelope {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Envelope")
            .field("invocation", &self.invocation)
            .field("command", &self.command)
            .field("status", &self.status)
            .field("error", &self.error)
            .field("track", &self.track)
            .field("applied_at_tick", &self.applied_at_tick)
            .field("stamp", &self.stamp)
            .field("job", &self.job)
            .finish_non_exhaustive()
    }
}

/// Names written by their text, from the table of names of the engine.
pub(crate) struct EngineNames;

impl NameLookup for EngineNames {
    fn name_text(&self, raw: u32) -> Option<&str> {
        NameId::from_raw(raw).map(name_text)
    }
}

/// The text of the message of `error`, its names written by their text: what an envelope writes
/// in `message`; empty when it cannot be written.
pub(crate) fn message_text(error: &CommandError) -> String {
    let mut text = String::new();
    if error.0.message.write_text(&EngineNames, &mut text).is_err() {
        text.clear();
    }
    text
}

/// Fixed (format): the key of the format of an envelope, written by [`EnvelopeJson`] and read
/// by [`WrittenEnvelope`], as each key below: the name of a field is written once, in this
/// module, which the schema of the envelope (`schema.rs`) reads too.
pub(crate) const FORMAT_KEY: &str = "format";

/// Fixed (format): the key of the status of an envelope.
pub(crate) const STATUS_KEY: &str = "status";

/// Fixed (format): the key of the result of an envelope.
pub(crate) const RESULT_KEY: &str = "result";

/// Fixed (format): the key of the error of an envelope.
pub(crate) const ERROR_KEY: &str = "error";

/// Fixed (format): the key of the code, in the error of an envelope.
pub(crate) const CODE_KEY: &str = "code";

/// Fixed (format): the key of the message, in the error of an envelope.
pub(crate) const MESSAGE_KEY: &str = "message";

/// Fixed (format): the key that says whether an envelope answers a dry run.
pub(crate) const DRY_RUN_KEY: &str = "dry_run";

/// Fixed (format): the key of the warnings of an envelope.
pub(crate) const WARNINGS_KEY: &str = "warnings";

/// Fixed (format): the key of the number of warnings past those an envelope carries in full.
pub(crate) const WARNINGS_DROPPED_KEY: &str = "warnings_dropped";

/// An envelope (`t3dd.result.v1`) another process wrote, read once, for the program that
/// receives it: its status, whether it answers a dry run, its result, its error and its
/// warnings. Read in one pass over the text: the other members of the envelope are skipped as
/// they are read, never built. Never for an envelope of this process, which is read where it is
/// held.
#[derive(Clone, Debug)]
pub struct WrittenEnvelope {
    status: Status,
    dry_run: bool,
    /// The result as JSON; `Null` when the envelope holds none.
    result: serde_json::Value,
    /// The error as JSON; `Null` when the envelope holds none.
    error: serde_json::Value,
    /// The codes of the warnings, as written.
    warnings: Vec<String>,
    /// The number of warnings past those written in full.
    warnings_dropped: u32,
}

impl WrittenEnvelope {
    /// The envelope `written` holds; `None` for a text that is not one: not JSON, not an
    /// object, not of the format `t3dd.result.v1`, or without a status this format knows.
    pub fn read(written: &[u8]) -> Option<WrittenEnvelope> {
        let mut reader = serde_json::Deserializer::from_slice(written);
        let read = reader.deserialize_map(WrittenVisitor).ok()?;
        reader.end().ok()?;
        read
    }

    /// What became of the call.
    pub fn status(&self) -> Status {
        self.status
    }

    /// Whether the envelope answers a dry run.
    pub fn dry_run(&self) -> bool {
        self.dry_run
    }

    /// The text of the field `field` of the result; `None` when the result has no such field,
    /// or when it is not a text.
    pub fn result_text(&self, field: &str) -> Option<&str> {
        self.result.get(field)?.as_str()
    }

    /// The code of the error, when the envelope holds one.
    pub fn error_code(&self) -> Option<&str> {
        self.error.get(CODE_KEY)?.as_str()
    }

    /// The message of the error, when the envelope holds one.
    pub fn error_message(&self) -> Option<&str> {
        self.error.get(MESSAGE_KEY)?.as_str()
    }

    /// The codes of the warnings, in their order.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// The number of warnings past those written in full ([`WrittenEnvelope::warnings`]):
    /// counted by the writer, so that none is lost unsaid.
    pub fn warnings_dropped(&self) -> u32 {
        self.warnings_dropped
    }

    /// Its status, and what an envelope of the host relays of it: its result, its error and its
    /// warnings, moved, never copied (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1).
    #[cfg(feature = "federation")]
    pub(crate) fn into_relayed(self) -> (Status, Relayed) {
        (
            self.status,
            Relayed {
                result: self.result,
                error: self.error,
                warnings: self.warnings,
                warnings_dropped: self.warnings_dropped,
            },
        )
    }
}

/// The reader of the members of an envelope, in one pass: the envelope, or `None` when its
/// format is not `t3dd.result.v1`, or its status missing or unknown.
struct WrittenVisitor;

impl<'de> Visitor<'de> for WrittenVisitor {
    type Value = Option<WrittenEnvelope>;

    fn expecting(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("an envelope, a JSON object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut format = false;
        let mut status = None;
        let mut dry_run = false;
        let mut result = serde_json::Value::Null;
        let mut error = serde_json::Value::Null;
        let mut warnings = Vec::new();
        let mut warnings_dropped = 0;
        while let Some(key) = map.next_key::<WrittenKey>()? {
            match key {
                WrittenKey::Format => format = map.next_value::<FormatText>()?.0,
                WrittenKey::Status => status = map.next_value::<StatusText>()?.0,
                WrittenKey::Warnings => warnings = map.next_value()?,
                WrittenKey::WarningsDropped => warnings_dropped = map.next_value()?,
                WrittenKey::DryRun => dry_run = map.next_value()?,
                WrittenKey::Result => result = map.next_value()?,
                WrittenKey::Error => error = map.next_value()?,
                WrittenKey::Other => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(status.filter(|_| format).map(|status| WrittenEnvelope {
            status,
            dry_run,
            result,
            error,
            warnings,
            warnings_dropped,
        }))
    }
}

/// A key of an envelope, as its reader tells them apart.
enum WrittenKey {
    Format,
    Status,
    Warnings,
    WarningsDropped,
    DryRun,
    Result,
    Error,
    /// A member the reader skips.
    Other,
}

impl<'de> Deserialize<'de> for WrittenKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_identifier(WrittenKeyVisitor)
    }
}

/// The reader of a key of an envelope.
struct WrittenKeyVisitor;

impl Visitor<'_> for WrittenKeyVisitor {
    type Value = WrittenKey;

    fn expecting(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("a key of an envelope")
    }

    fn visit_str<E: de::Error>(self, key: &str) -> Result<WrittenKey, E> {
        Ok(match key {
            FORMAT_KEY => WrittenKey::Format,
            STATUS_KEY => WrittenKey::Status,
            DRY_RUN_KEY => WrittenKey::DryRun,
            RESULT_KEY => WrittenKey::Result,
            ERROR_KEY => WrittenKey::Error,
            WARNINGS_KEY => WrittenKey::Warnings,
            WARNINGS_DROPPED_KEY => WrittenKey::WarningsDropped,
            _ => WrittenKey::Other,
        })
    }
}

/// Whether the format of an envelope, read from its text, is `t3dd.result.v1`.
struct FormatText(bool);

impl<'de> Deserialize<'de> for FormatText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(FormatTextVisitor)
    }
}

/// The reader of the text of a format.
struct FormatTextVisitor;

impl Visitor<'_> for FormatTextVisitor {
    type Value = FormatText;

    fn expecting(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("the format of an envelope, a text")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<FormatText, E> {
        Ok(FormatText(text == RESULT_FORMAT))
    }
}

/// The status of an envelope, read from its text; `None` for a text this format does not know.
struct StatusText(Option<Status>);

impl<'de> Deserialize<'de> for StatusText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(StatusTextVisitor)
    }
}

/// The reader of the text of a status.
struct StatusTextVisitor;

impl Visitor<'_> for StatusTextVisitor {
    type Value = StatusText;

    fn expecting(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("the status of an envelope, a text")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<StatusText, E> {
        Ok(StatusText(Status::of_text(text)))
    }
}

/// The envelope and the registry that writes it.
struct EnvelopeJson<'a> {
    envelope: &'a Envelope,
    registry: &'a Registry,
}

impl Serialize for EnvelopeJson<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let envelope = self.envelope;
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry(FORMAT_KEY, RESULT_FORMAT)?;
        map.serialize_entry(STATUS_KEY, envelope.status.as_str())?;
        self.result_and_error(&mut map)?;
        map.serialize_entry(
            "invocation",
            &InvocationJson {
                invocation: envelope.invocation,
                request_key: envelope.request_key.as_deref(),
            },
        )?;
        map.serialize_entry("track", &envelope.track.to_raw())?;
        map.serialize_entry(
            "applied_at_tick",
            &envelope.applied_at_tick.map(|tick| tick.0),
        )?;
        map.serialize_entry(
            "stamp",
            &envelope.stamp.as_ref().map(|stamp| StampJson {
                stamp,
                late_by: envelope.late_by,
            }),
        )?;
        map.serialize_entry("undo", &envelope.undo.map(UndoJson))?;
        map.serialize_entry("undoable", &envelope.undo.is_some())?;
        map.serialize_entry(WAY_BACK_KEY, &self.way_back())?;
        map.serialize_entry("job", &envelope.job.map(DisplayJson))?;
        map.serialize_entry(DRY_RUN_KEY, &envelope.dry_run)?;
        self.warnings(&mut map)?;
        map.serialize_entry("events_after", &envelope.events_after)?;
        if envelope.answer_follows {
            map.serialize_entry("answer_follows", &true)?;
        }
        // The help of a `pending` whose end is an event: the command that reads the outcome
        // again, with the number of this call; written only then, so that a caller that does
        // not know it reads the answer as before.
        if let Some(command) = envelope.after_pending {
            let number = envelope.invocation.number();
            map.serialize_entry(
                "hint",
                &format_args!("the outcome is read by {command} {{\"invocation\":\"{number}\"}}"),
            )?;
            map.serialize_entry("hint_command", command)?;
            map.serialize_entry("hint_args", &AfterPendingArgs(number))?;
        }
        map.end()
    }
}

impl EnvelopeJson<'_> {
    /// How what the call took away comes back.
    fn way_back(&self) -> serde_json::Value {
        let envelope = self.envelope;
        let at = match envelope.status {
            _ if envelope.error.is_some() => WayBackAt::Nothing,
            // Nothing to do: nothing was taken away.
            Status::Unchanged => WayBackAt::Nothing,
            Status::Done if !envelope.dry_run => WayBackAt::Applied {
                stepped: envelope.undo.is_some(),
            },
            _ => WayBackAt::Before,
        };
        let decl = envelope.command.and_then(|id| self.registry.decl(id));
        way_back_answered(decl, envelope.warnings.way_back.as_deref(), at)
    }

    /// Writes the result and the error: those of the host, or, under the option `federation`,
    /// those a provider outside the host wrote, relayed as it wrote them, unless the host refused
    /// or ended the call itself (its own error then).
    fn result_and_error<M: SerializeMap>(&self, map: &mut M) -> Result<(), M::Error> {
        let envelope = self.envelope;
        #[cfg(feature = "federation")]
        if let Some(relayed) = envelope.relayed.as_deref() {
            map.serialize_entry(RESULT_KEY, &relayed.result)?;
            return match &envelope.error {
                Some(error) => map.serialize_entry(
                    ERROR_KEY,
                    &ErrorJson {
                        error,
                        envelope,
                        registry: self.registry,
                    },
                ),
                None => map.serialize_entry(ERROR_KEY, &relayed.error),
            };
        }
        // The places of a result, as the JSON they hold; none in the plan of a dry run, or in a
        // result of another type.
        let places = envelope
            .command
            .and_then(|command| {
                Some((
                    self.registry.result_places(command)?,
                    self.registry.decl(command)?,
                ))
            })
            .filter(|(_, decl)| {
                envelope
                    .result
                    .as_deref()
                    .is_some_and(|result| result.type_desc().same_type(decl.result))
            })
            .map(|(places, _)| places);
        map.serialize_entry(
            RESULT_KEY,
            &envelope
                .result
                .as_deref()
                .map(|result| ResultJson { result, places }),
        )?;
        map.serialize_entry(
            ERROR_KEY,
            &envelope.error.as_ref().map(|error| ErrorJson {
                error,
                envelope,
                registry: self.registry,
            }),
        )
    }

    /// Writes the warnings and the count of those past them: those of the host, or, under the
    /// option `federation`, those a provider outside the host wrote.
    fn warnings<M: SerializeMap>(&self, map: &mut M) -> Result<(), M::Error> {
        let envelope = self.envelope;
        #[cfg(feature = "federation")]
        if let Some(relayed) = envelope.relayed.as_deref() {
            map.serialize_entry(WARNINGS_KEY, &relayed.warnings)?;
            return map.serialize_entry(WARNINGS_DROPPED_KEY, &relayed.warnings_dropped);
        }
        map.serialize_entry(WARNINGS_KEY, &WarningsJson(&envelope.warnings))?;
        // The warnings past `WARNINGS_MAX`: counted, so that none is lost unsaid.
        map.serialize_entry(WARNINGS_DROPPED_KEY, &envelope.warnings.dropped())
    }
}

/// The arguments of the command that reads an outcome again after `pending`: the number of the
/// invocation, a number of 64 bits written as text.
struct AfterPendingArgs(u64);

impl Serialize for AfterPendingArgs {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry(
            crate::registry::AFTER_PENDING_ARGUMENT,
            &DisplayJson(self.0),
        )?;
        map.end()
    }
}

/// A value written as the JSON text of its `Display`, straight into the output: no text made
/// for it apart (an identifier of an envelope, written at each envelope).
struct DisplayJson<T>(T);

impl<T: core::fmt::Display> Serialize for DisplayJson<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

/// The codes of the warnings, as a list of texts.
struct WarningsJson<'a>(&'a Warnings);

impl Serialize for WarningsJson<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.codes().iter().map(|code| code.as_str()))
    }
}

/// The step a call pushed, named.
struct UndoJson(UndoRef);

/// Fixed (format): the entries of the step a call pushed, `document` and `step`.
const UNDO_JSON_ENTRIES: usize = 2;

impl Serialize for UndoJson {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(UNDO_JSON_ENTRIES))?;
        map.serialize_entry("document", &DisplayJson(self.0.document))?;
        map.serialize_entry("step", &self.0.step.0)?;
        map.end()
    }
}

/// The number of a call and its key of request.
struct InvocationJson<'a> {
    invocation: InvocationId,
    request_key: Option<&'a str>,
}

impl Serialize for InvocationJson<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("id", &DisplayJson(self.invocation))?;
        if let Some(key) = self.request_key {
            map.serialize_entry("request_key", key)?;
        }
        map.end()
    }
}

/// The stamp of a game action, named.
struct StampJson<'a> {
    stamp: &'a PlayStamp,
    late_by: u64,
}

impl Serialize for StampJson<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let stamp = self.stamp;
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("player", &stamp.player.to_raw())?;
        map.serialize_entry("source", &DisplayJson(stamp.source))?;
        map.serialize_entry("seq", &stamp.seq)?;
        map.serialize_entry("target_tick", &stamp.target.as_tick().map(|tick| tick.0))?;
        map.serialize_entry("origin", stamp.origin.as_str())?;
        map.serialize_entry("late_by", &self.late_by)?;
        map.serialize_entry("state", "authoritative")?;
        map.end()
    }
}

/// The result of an envelope: the serializer of the reflection, with each place of a value
/// whose type the call names written as the JSON it holds, never as a text.
struct ResultJson<'a> {
    result: &'a dyn Reflect,
    places: Option<&'a crate::value::ValueSlots>,
}

impl Serialize for ResultJson<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let Some(places) = self.places else {
            return ValueToSerde(self.result).serialize(serializer);
        };
        // Built as a value first, each number as the text writes it, then written with its
        // places raw.
        let tree = ValueToSerde(self.result)
            .serialize(value_out::ValueOut)
            .map_err(ser::Error::custom)?;
        places.placed(&tree).serialize(serializer)
    }
}

/// The error of an envelope, its fields read from the engine's error.
struct ErrorJson<'a> {
    error: &'a CommandError,
    envelope: &'a Envelope,
    registry: &'a Registry,
}

impl Serialize for ErrorJson<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let error = &self.error.0;
        let template = error.message.template();
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry(CODE_KEY, error.code.as_str())?;
        map.serialize_entry(MESSAGE_KEY, &message_text(self.error))?;
        if template.hint.is_some() {
            let mut hint = String::new();
            if error.message.write_hint(&EngineNames, &mut hint).is_ok() {
                map.serialize_entry("hint", &hint)?;
            }
        }
        if !error.field.is_empty() {
            let mut field = String::new();
            let named = self
                .envelope
                .command
                .and_then(|command| self.registry.decl(command))
                .map(|decl| write_path_names(decl.args, &error.field, &mut field));
            if !matches!(named, Some(Ok(()))) {
                field.clear();
                if error.field.write_ranks(&mut field).is_err() {
                    field.clear();
                }
            }
            // A value refused inside its place: the path inside it follows that of the place.
            if let t3dd_base::ErrorMessage::Built(built) = &error.message
                && let Some((_, BuiltDetail::Text(inside))) = built
                    .details
                    .iter()
                    .find(|(name, _)| *name == crate::value::VALUE_PATH_DETAIL)
                && inside != "/"
            {
                field.push_str(inside);
            }
            map.serialize_entry("field", &field)?;
        }
        if let Some(command) = template.hint_command
            && self.registry.find(command).is_some()
        {
            map.serialize_entry("hint_command", command)?;
        }
        map.serialize_entry("retryable", &error.retryable)?;
        map.serialize_entry("details", &DetailsJson { error })?;
        map.end()
    }
}

/// The named values of a message: the details of the envelope.
struct DetailsJson<'a> {
    error: &'a t3dd_base::EngineError,
}

impl Serialize for DetailsJson<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        match &self.error.message {
            t3dd_base::ErrorMessage::Encoded { template, args } => {
                for (name, value) in template.names.iter().zip(args.view().values()) {
                    map.serialize_entry(name, &ArgJson(value))?;
                }
            }
            t3dd_base::ErrorMessage::Built(built) => {
                for (name, detail) in &built.details {
                    map.serialize_entry(name, &DetailJson(detail))?;
                }
            }
        }
        map.end()
    }
}

/// An encoded value, as JSON: a number, a boolean, or a text.
struct ArgJson<'a>(ArgValue<'a>);

impl Serialize for ArgJson<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            ArgValue::Unsigned(value) => serializer.serialize_u64(value),
            ArgValue::Signed(value) => serializer.serialize_i64(value),
            ArgValue::Float(value) => serializer.serialize_f64(value),
            ArgValue::Float32(value) => serializer.serialize_f32(value),
            ArgValue::Bool(value) => serializer.serialize_bool(value),
            ArgValue::Duration(value) => serializer.serialize_u64(value.0),
            ArgValue::Instant(value) => serializer.serialize_u64(value.0),
            ArgValue::Tick(value) => serializer.serialize_u64(value.0),
            ArgValue::Text { text, .. } => serializer.serialize_str(text),
            ArgValue::Name(raw) => match EngineNames.name_text(raw) {
                Some(text) => serializer.serialize_str(text),
                None => serializer.serialize_u32(raw),
            },
            ArgValue::Handle(handle) => serializer.collect_str(&handle),
            ArgValue::StableId(id) => serializer.collect_str(&id),
            ArgValue::Wide(bits) => serializer.collect_str(&t3dd_base::AssetId::from_bits(bits)),
        }
    }
}

/// A detail of a built message, as JSON.
struct DetailJson<'a>(&'a BuiltDetail);

impl Serialize for DetailJson<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            BuiltDetail::Unsigned(value) => serializer.serialize_u64(*value),
            BuiltDetail::Signed(value) => serializer.serialize_i64(*value),
            BuiltDetail::Float(value) => serializer.serialize_f64(*value),
            BuiltDetail::Bool(value) => serializer.serialize_bool(*value),
            BuiltDetail::Text(text) => serializer.serialize_str(text),
            BuiltDetail::Texts(texts) => texts.serialize(serializer),
        }
    }
}

/// The JSON value of an envelope, built as the text `write_json` writes reads: the value
/// serializer of `serde_json` widens an `f32` to the `f64` of its bits (`0.1` read back as
/// `0.10000000149011612`), where the text writes the decimal the writer of `serde_json` gives
/// the `f32` (`0.1`). This serializer writes that very decimal, by that very writer, on the
/// stack, and gives the `f64` it reads as; an `f32` not finite is `Null`, as both serializers
/// make it; every other value is built as the value serializer of `serde_json` builds it.
mod value_out {
    use serde::ser::{self, Serialize};
    use serde_json::{Map, Value};

    type Error = serde_json::Error;

    /// The serializer into a JSON value, its `f32` read as its text reads.
    pub(super) struct ValueOut;

    /// Fixed (format): room for the text the writer of `serde_json` gives any `f32`. Its worst
    /// case is the form without an exponent at the lowest exponent written so (-6), such as
    /// `-0.00000123456789`: 17 bytes; the writer itself never needs more than 24. Kept above
    /// both.
    const F32_TEXT_BYTES: usize = 32;

    /// The `f64` the text `write_json` writes for `value` reads as: its decimal written by the
    /// writer of `serde_json` itself, on the stack, then read. `None` for a number not finite,
    /// which that writer writes `null`.
    fn read_as_its_text(value: f32) -> Option<f64> {
        let mut bytes = [0; F32_TEXT_BYTES];
        let mut room = &mut bytes[..];
        serde_json::to_writer(&mut room, &value).ok()?;
        let len = F32_TEXT_BYTES - room.len();
        core::str::from_utf8(bytes.get(..len)?).ok()?.parse().ok()
    }

    /// A key of an object: a text, or a number or a boolean written as text, as `serde_json`
    /// takes them.
    fn key_of<T: ?Sized + Serialize>(key: &T) -> Result<String, Error> {
        match key.serialize(ValueOut)? {
            Value::String(text) => Ok(text),
            Value::Number(number) => Ok(number.to_string()),
            Value::Bool(flag) => Ok(flag.to_string()),
            _ => Err(ser::Error::custom("key must be a string")),
        }
    }

    /// One entry: `{variant: value}`, or `value` alone without a variant.
    fn in_variant(variant: Option<&'static str>, value: Value) -> Value {
        match variant {
            Some(variant) => {
                let mut map = Map::with_capacity(1);
                map.insert(variant.to_owned(), value);
                Value::Object(map)
            }
            None => value,
        }
    }

    /// Methods that hold no value inside them, given to the value serializer of `serde_json`.
    macro_rules! as_serde_json {
        ($($method:ident($($arg:ident: $ty:ty),*);)*) => {$(
            fn $method(self, $($arg: $ty),*) -> Result<Value, Error> {
                serde_json::value::Serializer.$method($($arg),*)
            }
        )*};
    }

    impl ser::Serializer for ValueOut {
        type Ok = Value;
        type Error = Error;
        type SerializeSeq = Elements;
        type SerializeTuple = Elements;
        type SerializeTupleStruct = Elements;
        type SerializeTupleVariant = Elements;
        type SerializeMap = Entries;
        // A structure is written by the value serializer of `serde_json`: the reflection and
        // the envelope write maps, and the one structure is the raw JSON of a place
        // (`serde_json::value::RawValue`), which that serializer reads as the value it holds.
        type SerializeStruct = <serde_json::value::Serializer as ser::Serializer>::SerializeStruct;
        type SerializeStructVariant = Entries;

        as_serde_json! {
            serialize_bool(value: bool);
            serialize_i8(value: i8);
            serialize_i16(value: i16);
            serialize_i32(value: i32);
            serialize_i64(value: i64);
            serialize_i128(value: i128);
            serialize_u8(value: u8);
            serialize_u16(value: u16);
            serialize_u32(value: u32);
            serialize_u64(value: u64);
            serialize_u128(value: u128);
            serialize_f64(value: f64);
            serialize_char(value: char);
            serialize_str(value: &str);
            serialize_bytes(value: &[u8]);
            serialize_none();
            serialize_unit();
            serialize_unit_struct(name: &'static str);
            serialize_unit_variant(name: &'static str, index: u32, variant: &'static str);
        }

        fn serialize_f32(self, value: f32) -> Result<Value, Error> {
            match read_as_its_text(value) {
                Some(read) => serde_json::value::Serializer.serialize_f64(read),
                // Not finite: `null`, as the text writes it.
                None => serde_json::value::Serializer.serialize_unit(),
            }
        }
        fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<Value, Error> {
            value.serialize(self)
        }
        fn serialize_newtype_struct<T: ?Sized + Serialize>(
            self,
            _name: &'static str,
            value: &T,
        ) -> Result<Value, Error> {
            value.serialize(self)
        }
        fn serialize_newtype_variant<T: ?Sized + Serialize>(
            self,
            _name: &'static str,
            _index: u32,
            variant: &'static str,
            value: &T,
        ) -> Result<Value, Error> {
            Ok(in_variant(Some(variant), value.serialize(self)?))
        }
        fn serialize_seq(self, len: Option<usize>) -> Result<Elements, Error> {
            Ok(Elements::new(None, len.unwrap_or(0)))
        }
        fn serialize_tuple(self, len: usize) -> Result<Elements, Error> {
            Ok(Elements::new(None, len))
        }
        fn serialize_tuple_struct(
            self,
            _name: &'static str,
            len: usize,
        ) -> Result<Elements, Error> {
            Ok(Elements::new(None, len))
        }
        fn serialize_tuple_variant(
            self,
            _name: &'static str,
            _index: u32,
            variant: &'static str,
            len: usize,
        ) -> Result<Elements, Error> {
            Ok(Elements::new(Some(variant), len))
        }
        fn serialize_map(self, len: Option<usize>) -> Result<Entries, Error> {
            Ok(Entries::new(None, len.unwrap_or(0)))
        }
        fn serialize_struct(
            self,
            name: &'static str,
            len: usize,
        ) -> Result<Self::SerializeStruct, Error> {
            serde_json::value::Serializer.serialize_struct(name, len)
        }
        fn serialize_struct_variant(
            self,
            _name: &'static str,
            _index: u32,
            variant: &'static str,
            len: usize,
        ) -> Result<Entries, Error> {
            Ok(Entries::new(Some(variant), len))
        }
    }

    /// The elements of an array, of a variant when it has a name.
    pub(super) struct Elements {
        variant: Option<&'static str>,
        values: Vec<Value>,
    }

    impl Elements {
        fn new(variant: Option<&'static str>, len: usize) -> Self {
            Self {
                variant,
                values: Vec::with_capacity(len),
            }
        }
    }

    /// The traits of the elements: each takes one value more, then the array.
    macro_rules! elements {
        ($($kind:ident::$method:ident),*) => {$(
            impl ser::$kind for Elements {
                type Ok = Value;
                type Error = Error;
                fn $method<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Error> {
                    self.values.push(value.serialize(ValueOut)?);
                    Ok(())
                }
                fn end(self) -> Result<Value, Error> {
                    Ok(in_variant(self.variant, Value::Array(self.values)))
                }
            }
        )*};
    }

    elements!(
        SerializeSeq::serialize_element,
        SerializeTuple::serialize_element,
        SerializeTupleStruct::serialize_field,
        SerializeTupleVariant::serialize_field
    );

    /// The entries of an object, of a variant when it has a name.
    pub(super) struct Entries {
        variant: Option<&'static str>,
        map: Map<String, Value>,
        /// The key given, until its value comes.
        key: Option<String>,
    }

    impl Entries {
        fn new(variant: Option<&'static str>, len: usize) -> Self {
            Self {
                variant,
                map: Map::with_capacity(len),
                key: None,
            }
        }

        fn insert<T: ?Sized + Serialize>(&mut self, key: String, value: &T) -> Result<(), Error> {
            self.map.insert(key, value.serialize(ValueOut)?);
            Ok(())
        }

        fn done(self) -> Result<Value, Error> {
            Ok(in_variant(self.variant, Value::Object(self.map)))
        }
    }

    impl ser::SerializeMap for Entries {
        type Ok = Value;
        type Error = Error;
        fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), Error> {
            self.key = Some(key_of(key)?);
            Ok(())
        }
        fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Error> {
            let key = self
                .key
                .take()
                .ok_or_else(|| ser::Error::custom("a value without its key"))?;
            self.insert(key, value)
        }
        fn end(self) -> Result<Value, Error> {
            self.done()
        }
    }

    /// The traits of the fields of a structure: each takes its name and its value.
    macro_rules! fields {
        ($($kind:ident),*) => {$(
            impl ser::$kind for Entries {
                type Ok = Value;
                type Error = Error;
                fn serialize_field<T: ?Sized + Serialize>(
                    &mut self,
                    key: &'static str,
                    value: &T,
                ) -> Result<(), Error> {
                    self.insert(key.to_owned(), value)
                }
                fn end(self) -> Result<Value, Error> {
                    self.done()
                }
            }
        )*};
    }

    fields!(SerializeStructVariant);
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_base::test_support::Outcome;

    #[test]
    fn warnings_kept_follow_their_build_setting() {
        assert_eq!(MAX_WARNINGS_SETTING.key(), "command.envelope.max_warnings");
        assert_eq!(
            MAX_WARNINGS_SETTING.variable(),
            "T3DD_COMMAND_ENVELOPE_MAX_WARNINGS"
        );
        assert_eq!(
            u64::try_from(WARNINGS_MAX).ok(),
            Some(MAX_WARNINGS_SETTING.value())
        );
        // As many warnings as the build keeps are kept, the next ones counted.
        let mut warnings = Warnings::default();
        for code in crate::codes::ALL.iter().take(WARNINGS_MAX + 2) {
            warnings.push(**code);
        }
        assert_eq!(warnings.codes().len(), WARNINGS_MAX);
        assert_eq!(warnings.dropped(), 2);
    }

    /// A result of the tests of the measure: a text, and a number that may not be finite.
    #[crate::command_result]
    #[reflect(name = "test.measured", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    struct Measured {
        /// A text of any length.
        #[reflect(untrusted)]
        text: String,
        /// A number.
        value: f64,
    }

    /// An envelope done, its result `text` and `value`.
    fn measured(text: &str, value: f64) -> Envelope {
        let mut envelope = Envelope::new(
            InvocationId::NONE,
            TrackId::MAIN,
            CallOrigin::Link,
            Author::FIRST_PERSON,
        );
        envelope.status = Status::Done;
        envelope.request_key = Some("measured".to_owned());
        envelope.result = Some(Box::new(Measured {
            text: text.to_owned(),
            value,
        }));
        envelope
    }

    /// The length `write_json` writes of `envelope`.
    fn written(envelope: &Envelope, registry: &Registry) -> Outcome<u64> {
        let mut out = Vec::new();
        envelope.write_json(registry, &mut out)?;
        Ok(u64::try_from(out.len())?)
    }

    #[test]
    fn measuring_an_envelope_matches_its_written_length() -> Outcome {
        let registry = crate::tests::registry()?;
        let mut refused = measured("", 0.0);
        refused.fail(crate::gate::internal());
        for envelope in [measured("", 1.5), measured(&"é".repeat(300), -2.0), refused] {
            assert_eq!(
                envelope.measure_json(&registry, u64::MAX),
                JsonMeasure::Fits(written(&envelope, &registry)?)
            );
        }
        Ok(())
    }

    /// An envelope done with a warning, refused by an error whose message names something, then
    /// a dry run, written by the writer, reads back by [`WrittenEnvelope`]: the same status, dry
    /// run, text of a field, code, message and warnings; and the envelope held says the same
    /// message and text of a field ([`Envelope::error_text`], [`Envelope::result_text`]).
    #[test]
    fn a_written_envelope_reads_back_what_the_writer_wrote() -> Outcome {
        // Fixed (structure): the name the message of the refusal names.
        const NAMED: &str = "test.written_envelope_name";
        let registry = crate::tests::registry()?;
        let mut done = measured("its text", 1.5);
        // One warning past those written in full: written counted.
        for code in crate::codes::ALL.iter().take(WARNINGS_MAX + 1) {
            done.warnings.push(**code);
        }
        let mut refused = measured("", 0.0);
        refused.fail(CommandError::new(
            crate::codes::NOT_FOUND,
            t3dd_base::message!(
                "nothing is named {name}",
                name = t3dd_collections::intern(NAMED)?
            ),
        ));
        let mut dry = measured("planned", 2.0);
        dry.dry_run = true;
        for envelope in [&done, &refused, &dry] {
            let read = WrittenEnvelope::read(envelope.to_json(&registry).as_bytes())
                .ok_or("an envelope the writer wrote reads back")?;
            assert_eq!(read.status(), envelope.status);
            assert_eq!(read.dry_run(), envelope.dry_run);
            let text = envelope
                .result_as::<Measured>()
                .map(|result| result.text.as_str());
            assert_eq!(read.result_text("text"), text);
            assert_eq!(envelope.result_text("text"), text);
            assert_eq!(read.result_text("value"), None);
            assert_eq!(envelope.result_text("value"), None);
            assert_eq!(envelope.result_text("absent"), None);
            assert_eq!(
                read.error_code(),
                envelope.error_code().map(|code| code.as_str())
            );
            // The message as the writer writes it: each name by its text.
            let mut message = None;
            if let Some(error) = &envelope.error {
                let mut text = String::new();
                error.0.message.write_text(&EngineNames, &mut text)?;
                message = Some(text);
            }
            assert_eq!(read.error_message(), message.as_deref());
            assert_eq!(envelope.error_text(), message);
            let warnings: Vec<&str> = envelope
                .warnings
                .codes()
                .iter()
                .map(|code| code.as_str())
                .collect();
            assert_eq!(read.warnings(), warnings.as_slice());
            assert_eq!(read.warnings_dropped(), envelope.warnings.dropped());
        }
        assert_eq!(done.warnings.dropped(), 1);
        assert_eq!(
            refused.error_text(),
            Some(format!("nothing is named {NAMED}"))
        );
        assert_eq!(done.error_text(), None);
        Ok(())
    }

    /// The template of an error whose text is built: an empty text in the test below.
    static BUILT_TEXT: MessageTemplate = MessageTemplate::checked("{what}", &["what"], None, None);

    /// An error whose message holds no text has no text of error: the reader says what stands
    /// for it.
    #[test]
    fn an_empty_message_is_no_text_of_error() {
        let mut refused = measured("", 0.0);
        refused.fail(CommandError::built(
            crate::codes::INTERNAL,
            &BUILT_TEXT,
            String::new(),
            Vec::new(),
        ));
        assert!(refused.error.is_some());
        assert_eq!(refused.error_text(), None);
    }

    /// Every status reads back from the text the writer gives it, and no other text does.
    #[test]
    fn every_status_reads_back_from_its_text() {
        for status in Status::ALL {
            assert_eq!(Status::of_text(status.as_str()), Some(status));
        }
        assert_eq!(Status::of_text("Done"), None);
        assert_eq!(Status::of_text(""), None);
    }

    /// A text that is not an envelope reads as none, without a panic.
    #[test]
    fn a_text_that_is_not_an_envelope_reads_as_none() {
        for text in [
            "",
            "not json",
            "[1, 2]",
            r#""done""#,
            r#"{"result": {"text": "a"}}"#,
            r#"{"format": "t3dd.result.v1", "status": "lost"}"#,
            r#"{"format": "t3dd.result.v1", "status": 3}"#,
            r#"{"format": "t3dd.result.v1", "status": "done"} trailing"#,
            r#"{"status": "done"}"#,
            r#"{"format": "t3dd.result.v2", "status": "done"}"#,
            r#"{"format": "t3dd.result.v1", "status": "done", "warnings": [1]}"#,
        ] {
            assert!(WrittenEnvelope::read(text.as_bytes()).is_none(), "{text}");
        }
        let read = WrittenEnvelope::read(
            br#"{"format": "t3dd.result.v1", "status": "unchanged", "warnings": ["a.b"]}"#,
        );
        assert_eq!(
            read.as_ref().map(WrittenEnvelope::status),
            Some(Status::Unchanged)
        );
        assert_eq!(
            read.as_ref().map(WrittenEnvelope::warnings),
            Some(&["a.b".to_owned()][..])
        );
    }

    #[test]
    fn measuring_stops_past_its_bound() -> Outcome {
        let registry = crate::tests::registry()?;
        let envelope = measured(&"a".repeat(4096), 1.0);
        let length = written(&envelope, &registry)?;
        assert_eq!(
            envelope.measure_json(&registry, length),
            JsonMeasure::Fits(length)
        );
        assert_eq!(
            envelope.measure_json(&registry, length - 1),
            JsonMeasure::Past
        );
        assert_eq!(envelope.measure_json(&registry, 0), JsonMeasure::Past);
        Ok(())
    }

    #[test]
    fn measuring_an_unwritable_envelope_says_so() -> Outcome {
        let registry = crate::tests::registry()?;
        let envelope = measured("a", f64::NAN);
        assert_eq!(
            envelope.measure_json(&registry, u64::MAX),
            JsonMeasure::Unwritable
        );
        Ok(())
    }

    /// A call held with a key, of the command of its spare: the boundary hands it over, and
    /// each answer keeps a room of a key, the pending in its kept boxes, the end in its key.
    /// Neither comes back without one, which its next spare would make again.
    #[test]
    fn a_handed_call_of_the_spare_s_command_leaves_a_room_of_a_key_to_each_answer() -> Outcome {
        let room = usize::try_from(crate::gate::REQUEST_KEY_MAX_BYTES)?;
        let command = Some(CommandId(3));
        let mut call = measured("a", 1.0);
        call.command = command;
        call.ready_key_room();
        let mut spare = Box::new(Envelope::spare());
        spare.make_spare(command);
        let end = call.hand_over_into(spare);
        assert_eq!(end.request_key.as_deref(), Some("measured"));
        assert!(
            end.request_key
                .as_ref()
                .is_some_and(|key| key.capacity() >= room)
        );
        let kept_here = call.kept.as_deref().ok_or("the boxes of the pending")?;
        assert!(
            kept_here.key.capacity() >= room,
            "the pending lost its room of a key"
        );
        Ok(())
    }

    /// What a key keeps of an answer `pending` that does not hold in its bound: a short
    /// `pending` of the same invocation, command and key, without error, which the end replaces;
    /// of an answer of end, its refusal, not worth retrying, told apart from any other refusal
    /// of the same code, and advising the bound it passed.
    #[test]
    fn a_short_envelope_kept_in_place_keeps_pending_or_says_the_call_ran() {
        // Fixed (structure): a bound of the test.
        const MOST: u64 = 4096;
        let mut pending = measured("a", 1.0);
        pending.status = Status::Pending;
        pending.command = Some(CommandId(3));
        let short = pending.in_place(InPlace::TooLong, MOST);
        assert_eq!(short.status, Status::Pending);
        assert!(short.error.is_none() && short.result.is_none());
        assert_eq!(short.command, pending.command);
        assert_eq!(short.request_key.as_deref(), Some("measured"));
        let mut ended = pending.duplicate();
        ended.status = Status::Done;
        let refused = ended.in_place(InPlace::TooLong, MOST);
        assert_eq!(refused.error_code(), Some(crate::codes::ANSWER_TOO_LARGE));
        assert_eq!(refused.kept_in_place(), Some(InPlace::TooLong));
        let error = refused.error.as_ref();
        assert!(error.is_some_and(|error| !error.0.retryable));
        assert!(error.is_some_and(|error| {
            error
                .0
                .message
                .to_string()
                .contains(&format!("in parts smaller than {MOST} bytes"))
        }));
        let unwritable = ended.in_place(InPlace::Unwritable, MOST);
        assert_eq!(unwritable.kept_in_place(), Some(InPlace::Unwritable));
        // A refusal of the same code a command made is not one kept in place.
        let mut other = measured("a", 1.0);
        other.fail(CommandError::new(
            crate::codes::IO_FAILED,
            t3dd_base::message!("a refusal of a command"),
        ));
        assert_eq!(other.kept_in_place(), None);
    }

    /// What a key keeps of an answer, its host writing a head around it: the answer itself
    /// within the bound, its head counted; past the bound or without JSON, its short refusal, at
    /// its own measure with the same head.
    #[test]
    fn a_kept_measure_counts_the_head_of_its_host() -> Outcome {
        // Fixed (structure): the bytes a host of the test writes around an envelope.
        const HEAD: u64 = 12;
        let registry = crate::tests::registry()?;
        let envelope = measured(&"a".repeat(256), 1.0);
        let body = written(&envelope, &registry)?;
        assert_eq!(
            envelope.kept_measure(&registry, body + HEAD, HEAD).1,
            body + HEAD
        );
        assert!(
            envelope
                .kept_measure(&registry, body + HEAD, HEAD)
                .0
                .is_none()
        );
        let (kept, bytes) = envelope.kept_measure(&registry, body + HEAD - 1, HEAD);
        let kept = kept.ok_or("kept as its refusal")?;
        assert_eq!(kept.kept_in_place(), Some(InPlace::TooLong));
        assert_eq!(bytes, written(&kept, &registry)? + HEAD);
        let (kept, _) = measured("a", f64::NAN).kept_measure(&registry, u64::MAX, 0);
        assert_eq!(
            kept.and_then(|kept| kept.kept_in_place()),
            Some(InPlace::Unwritable)
        );
        Ok(())
    }

    /// The refusals of a call again under a key: `busy` of no call, and the `timeout` of the call
    /// it joined; both worth retrying after the delay they say.
    #[test]
    fn the_refusals_of_a_call_again_say_their_delay() {
        // Fixed (structure): a delay of the test.
        const AFTER_MS: u64 = 37;
        let busy = Envelope::call_again_waits(AFTER_MS);
        let invocation = InvocationId {
            source: crate::ids::SourceId::live(2),
            seq: 9,
        };
        let runs = Envelope::first_runs_still(invocation, AFTER_MS);
        assert_eq!(busy.invocation, InvocationId::NONE);
        assert_eq!(runs.invocation, invocation);
        for (refused, code) in [(busy, crate::codes::BUSY), (runs, crate::codes::TIMEOUT)] {
            let error = refused.error.as_ref();
            assert_eq!(refused.error_code(), Some(code));
            assert!(error.is_some_and(|error| error.0.retryable));
            assert!(error.is_some_and(|error| {
                error
                    .0
                    .message
                    .to_string()
                    .contains(&format!(" in {AFTER_MS} ms "))
            }));
        }
    }

    /// An envelope that names a job, a document and a stamp, `named`, or none of them.
    fn with_ids(named: bool) -> Outcome<Envelope> {
        let generation = core::num::NonZeroU32::new(1).ok_or("a generation")?;
        let mut envelope = Envelope::new(
            InvocationId {
                source: crate::ids::SourceId::live(5),
                seq: 7,
            },
            TrackId::MAIN,
            CallOrigin::Link,
            Author::FIRST_PERSON,
        );
        envelope.status = Status::Done;
        if named {
            envelope.job = Some(JobId::from_raw(t3dd_base::RawHandle::new(3, generation)));
            envelope.undo = Some(UndoRef {
                document: DocumentId::from_raw(t3dd_base::RawHandle::new(2, generation)),
                step: StepNumber(4),
            });
            envelope.stamp = Some(PlayStamp {
                player: t3dd_base::PlayerId::FIRST_LOCAL,
                source: crate::ids::SourceId::replay(2, crate::ids::SourceId::live(1)),
                seq: 9,
                target: crate::play::StampTarget::tick(t3dd_base::TickIndex(3)),
                origin: CallOrigin::Local,
                sub_step: 0,
                sampled: false,
                source_left: false,
            });
        }
        Ok(envelope)
    }

    /// Fixed (test): room enough for the envelopes of the test, reserved before they are
    /// written, so that the writing alone is counted.
    const WRITTEN_ROOM: usize = 1024;

    #[test]
    fn writing_the_ids_of_an_envelope_allocates_nothing() -> Outcome {
        let registry = crate::tests::registry()?;
        // The bytes, written by hand: the identifiers as their `Display` writes them.
        let expected = [
            (
                false,
                concat!(
                    r#"{"format":"t3dd.result.v1","status":"done","result":null,"error":null,"#,
                    r#""invocation":{"id":"5:7"},"track":0,"applied_at_tick":null,"stamp":null,"#,
                    r#""undo":null,"undoable":false,"way_back":null,"job":null,"dry_run":false,"warnings":[],"#,
                    r#""warnings_dropped":0,"events_after":0}"#
                ),
            ),
            (
                true,
                concat!(
                    r#"{"format":"t3dd.result.v1","status":"done","result":null,"error":null,"#,
                    r#""invocation":{"id":"5:7"},"track":0,"applied_at_tick":null,"#,
                    r#""stamp":{"player":0,"source":"1r2","seq":9,"target_tick":3,"#,
                    r#""origin":"local","late_by":0,"state":"authoritative"},"#,
                    r#""undo":{"document":"2v1","step":4},"undoable":true,"way_back":null,"job":"3v1","#,
                    r#""dry_run":false,"warnings":[],"warnings_dropped":0,"events_after":0}"#
                ),
            ),
        ];
        for (named, text) in expected {
            let envelope = with_ids(named)?;
            let mut out = Vec::with_capacity(WRITTEN_ROOM);
            let mut result = Ok(());
            let allocations = t3dd_base::test_support::allocations_of!(|| {
                result = envelope.write_json(&registry, &mut out);
            });
            result?;
            assert_eq!(String::from_utf8_lossy(&out), text);
            assert_eq!(allocations, 0, "named: {named}");
        }
        Ok(())
    }

    #[test]
    fn an_envelope_as_a_value_reads_as_its_text() -> Outcome {
        let registry = crate::tests::registry()?;
        let mut refused = measured("", 0.0);
        refused.fail(crate::gate::internal());
        // A refusal whose detail is an `f32` not finite: `null` in the text and in the value.
        let mut refused_not_finite = measured("", 0.0);
        refused_not_finite.fail(CommandError::new(
            crate::codes::INVALID_ARGUMENTS,
            t3dd_base::message!("the scale {scale} is not finite", scale = f32::NAN),
        ));
        for envelope in [
            with_ids(false)?,
            with_ids(true)?,
            measured("é", 1.5),
            refused,
            refused_not_finite,
        ] {
            let mut out = Vec::new();
            envelope.write_json(&registry, &mut out)?;
            let read: serde_json::Value = serde_json::from_slice(&out)?;
            assert_eq!(envelope.json_value(&registry), read);
        }
        // Unwritable: nothing, as the text is nothing.
        assert_eq!(
            measured("a", f64::NAN).json_value(&registry),
            serde_json::Value::Null
        );
        Ok(())
    }

    /// A result of the tests of a narrow number: an `f32`.
    #[crate::command_result]
    #[reflect(name = "test.measured_narrow", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    struct MeasuredNarrow {
        /// A number of 32 bits.
        value: f32,
    }

    #[test]
    fn a_narrow_number_as_a_value_reads_as_its_text() -> Outcome {
        let registry = crate::tests::registry()?;
        // A tenth and its negative, whose bits widened read 0.10000000149011612; a small number
        // written with an exponent; the largest finite `f32` and its negative.
        for value in [
            0.1_f32,
            -0.1,
            1e-7,
            f32::MAX,
            -f32::MAX,
            // Halfway between two shortest decimals, where the writer of `serde_json` and the
            // `Display` of the standard library choose differently.
            f32::from_bits(0x3980_0000),
            f32::from_bits(0x4000_4000),
            // The smallest subnormal.
            f32::from_bits(1),
        ] {
            let mut envelope = measured("", 0.0);
            envelope.result = Some(Box::new(MeasuredNarrow { value }));
            let mut out = Vec::new();
            envelope.write_json(&registry, &mut out)?;
            let read: serde_json::Value = serde_json::from_slice(&out)?;
            let built = envelope.json_value(&registry);
            assert_eq!(built, read, "{value}");
        }
        // The tenth as the text of the envelope gives it, not the bits of the `f32` widened.
        let mut envelope = measured("", 0.0);
        envelope.result = Some(Box::new(MeasuredNarrow { value: 0.1 }));
        assert_eq!(
            envelope.json_value(&registry)["result"]["value"].to_string(),
            "0.1"
        );
        Ok(())
    }
}
