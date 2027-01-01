//! The declaration of a command (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md §3.3, §4): static, produced at
//! compile time by the macros of `t3dd_command_macros`, which this crate uses for its own
//! commands too (a declaration written by hand is worth one, as the tests write them).
//! Nothing is built by reflection call by call. The class of effect is the variant of the
//! entry: it fixes the type of the context the handler receives, so a command cannot do more
//! than its class.

use t3dd_base::{ErrorCode, ModuleName, same_text};
use t3dd_reflect::{Reflect, Reflected, TypeDesc, VariantDesc};

use crate::context::{
    ControlCtx, DestroyCtx, EditCtx, ExternalCtx, JobCtx, ObserveCtx, PersistCtx, PlayCtx,
};
use crate::error::CommandError;

/// Fixed (format): the most bytes the arguments of a game action (`play = input`) may take,
/// checked at compile time by the macro and at registration here. A rich input
/// (a stick, buttons, an aim in world position) takes 36 bytes; 64 is the power of two above,
/// which keeps the slots of the typed lanes aligned on any cache line without assuming one.
pub const PLAY_ARGS_MAX_BYTES: usize = 64;

/// The class of effect: what a command may touch.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Effect {
    /// Changes nothing.
    Observe,
    /// Changes a state of the session that is not saved.
    Control,
    /// Changes an open document: one undo step per call.
    Edit,
    /// Writes outside the process, recoverably.
    Persist,
    /// Loses something for good.
    Destroy,
    /// Leaves the machine or costs.
    External,
}

t3dd_base::define_choice_table!(Effect {
    Observe,
    Control,
    Edit,
    Persist,
    Destroy,
    External
} read);

impl Effect {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Observe => "observe",
            Self::Control => "control",
            Self::Edit => "edit",
            Self::Persist => "persist",
            Self::Destroy => "destroy",
            Self::External => "external",
        }
    }

    /// Reads the text form.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|effect| effect.as_str() == text)
    }

    /// The bit of the class in a set of scopes: the bit of its rank.
    pub const fn bit(self) -> u16 {
        1 << self.rank()
    }

    /// Whether `variants` are the classes, rank by rank, each named by its text form, then the
    /// choices named `then`, in order, and no more. The one list of the classes is
    /// [`Effect::ALL`]: a choice of a setting that names the classes asserts this at compile
    /// time, and reads the class of its choice of rank `r` as `Effect::from_rank(r)`.
    pub const fn choices_are(variants: &[VariantDesc], then: &[&str]) -> bool {
        if variants.len() != Self::ALL.len() + then.len() {
            return false;
        }
        let mut rank = 0;
        while rank < variants.len() {
            let name = if rank < Self::ALL.len() {
                Self::ALL[rank].as_str()
            } else {
                then[rank - Self::ALL.len()]
            };
            if !same_text(variants[rank].name.as_bytes(), name.as_bytes()) {
                return false;
            }
            rank += 1;
        }
        true
    }
}

// The bit of each class fits a set of scopes.
const _: () = assert!(Effect::ALL.len() <= u16::BITS as usize);

/// When a command is applied.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Phase {
    /// At once, on the caller's thread, reading only frozen or published data.
    Immediate,
    /// At the boundary of the next step of its track (the default).
    #[default]
    FrameBoundary,
    /// As a job of the scheduler, never in a frame.
    Background,
}

impl Phase {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Immediate => "immediate",
            Self::FrameBoundary => "frame_boundary",
            Self::Background => "background",
        }
    }
}

/// What a command reaches.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Scope {
    /// The world of one track (the default): the only commands a system may send.
    #[default]
    Track,
    /// Modules, settings, the engine, the entry point: accepted at the boundary of the main
    /// track, applied in the service lot.
    Global,
}

impl Scope {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Track => "track",
            Self::Global => "global",
        }
    }
}

/// How a command is undone.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum UndoKind {
    /// It is not (an observation, a control undone by another command, a loss).
    #[default]
    None,
    /// One step per call, in the history of the document.
    Step,
    /// Recoverable: a kept copy, a reserve.
    Recoverable,
}

impl UndoKind {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Step => "step",
            Self::Recoverable => "recoverable",
        }
    }
}

/// What a command does while its module is switched off.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum WhenModuleOff {
    /// Refused with `module_off` (the default).
    #[default]
    Refuse,
    /// Allowed: a command that, while its module is off, reads no state of the module and acts
    /// on nothing (a read of its configuration, or a command that answers its own refusal).
    Allow,
    /// Refused while its module is off, as `Refuse`; while its module waits blocked, it
    /// reaches the module, whose answer says the block better than the gate (where the verdict
    /// of each device is read).
    AnswersBlocked,
}

/// Whether a command is a game action (DEC-136).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum PlayKind {
    /// A command of a tool, an editor or the engine (the default).
    #[default]
    None,
    /// A game action: stamped by the gate, replayable, the only kind a remote origin sends.
    Input,
}

/// Whether a background job pauses and resumes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Resumable {
    /// It runs to its end or is cancelled (the default).
    #[default]
    None,
    /// It pauses and resumes in the same process, keeping its progress.
    InProcess,
    /// It writes a checkpoint at each step it declares; a relaunched process resumes it.
    Checkpoint,
}

impl Resumable {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::InProcess => "in_process",
            Self::Checkpoint => "checkpoint",
        }
    }
}

/// The rank of a background job: the band of the scheduler it goes to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum JobPriority {
    /// A job a person waits on.
    Interactive,
    /// The default.
    #[default]
    Normal,
    /// The background band: imports, cookings, thumbnails, renders; never a frame's time.
    Background,
}

impl JobPriority {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Interactive => "interactive",
            Self::Normal => "normal",
            Self::Background => "background",
        }
    }
}

t3dd_base::define_flags! {
    /// The capabilities of a host a command may require (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.13). The
    /// registry holds the capabilities in force in one atomic word, `bits` and `of_bits`
    /// (`Registry::set_capabilities`).
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct Capabilities(u16) {
        /// A GPU.
        GPU => "gpu",
        /// A window.
        WINDOW => "window",
        /// The editor.
        EDITOR => "editor",
        /// An open document.
        DOCUMENT_OPEN => "document_open",
        /// An audio device.
        AUDIO_DEVICE => "audio_device",
    }
}

/// An example call, with its expected result when it is deterministic.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Example {
    /// The arguments, in JSON.
    pub args: &'static str,
    /// The expected result, in JSON.
    pub result: Option<&'static str>,
}

/// A former name kept as an alias.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Deprecation {
    /// The name that replaces it.
    pub replaced_by: &'static str,
    /// The work package at whose end the alias goes.
    pub until: &'static str,
}

/// What a handler did.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Applied {
    /// The effect is applied.
    Done,
    /// Nothing to do: the state was already the target; no step, no event.
    Unchanged,
    /// The answer comes later, under the same invocation: a bounded wait registered with
    /// the source of the call.
    Pending,
    /// The effect is under way, off the call, which ends here: its status is `pending`, and the
    /// `observe` command named says its outcome, now and later. For what outlives the boundary,
    /// and even the registry that plays the call (another engine taking the place of this one):
    /// no answer comes under the invocation again. The command named takes an argument
    /// `invocation`, as the hint of the answer writes it.
    ReadLater(&'static str),
}

/// What a handler answers.
pub type HandlerResult = Result<Applied, CommandError>;

/// A command whose end is an event (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.3): its
/// handler deposits a request that its module applies later, notes it
/// (`ControlCtx::end_on_event`) and answers `pending`; the gate then waits, without a thread,
/// for the outcome the module writes, read through `answer` and woken by an event of `done` or
/// of `failed`. Declared with the command (`#[command(…, ending(…))]`), on a command played at
/// once on the caller's thread (`phase = immediate`), where the gate sees its handler's answer;
/// its topics are found at the freeze, and a command of `after_pending` that is not an `observe`
/// command taking an argument `invocation` is refused there.
#[derive(Clone, Copy)]
pub struct EndingDecl {
    /// The topic that says the request is applied.
    pub done: &'static str,
    /// The topic that says it failed; none when it cannot fail.
    pub failed: Option<&'static str>,
    /// How the outcome is read and the final answer built, by the module.
    pub answer: &'static dyn EndingAnswer,
    /// The command that reads the outcome again after `pending`: an `observe` command that
    /// takes an argument `invocation`, named by the help of the answer `pending`.
    pub after_pending: &'static str,
}

impl core::fmt::Debug for EndingDecl {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("EndingDecl")
            .field("done", &self.done)
            .field("failed", &self.failed)
            .field("after_pending", &self.after_pending)
            .finish_non_exhaustive()
    }
}

/// What a handler noted of a request whose end is an event: the call, the subject the events
/// of its end carry in their first word (`EventRecord::payload[0]`), and the receipt its module
/// gave at the deposit. Copied into the wait: fixed size, no allocation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ending {
    /// The call.
    pub invocation: crate::ids::InvocationId,
    /// The subject of the events of its end: for the host of the modules, the rank of the
    /// module among the modules present.
    pub subject: u64,
    /// The receipt the module gave at the deposit, on one word.
    pub noted: u64,
}

/// How the module of a command whose end is an event reads the outcome of a request it wrote,
/// and builds the final answer from it (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.3). Never
/// generic: the registry reaches it through its declaration.
pub trait EndingAnswer: Sync {
    /// Whether the outcome of `ending` is written, read on the state the module published.
    fn answered(&self, registry: &crate::registry::Registry, ending: &Ending) -> bool;
    /// The final answer, built from the outcome: `result` filled, and `Done`, `Unchanged` or
    /// the error with its stable code. `event` is the event that woke the wait, when one did:
    /// an outcome no longer readable is answered from it, and the answer says so.
    fn answer(
        &self,
        registry: &crate::registry::Registry,
        ending: &Ending,
        event: Option<&crate::events::EventRecord>,
        result: &mut dyn Reflect,
    ) -> HandlerResult;
    /// The wait of `ending` is over, whatever its end: called exactly once for each request a
    /// handler noted, so that the module gives back what it held for this read.
    fn ended(&self, registry: &crate::registry::Registry, ending: &Ending);
}

/// The handler of an `observe` command: arguments, result to fill, context.
pub type ObserveFn = fn(&dyn Reflect, &mut dyn Reflect, &mut ObserveCtx<'_>) -> HandlerResult;
/// The handler of a `control` command.
pub type ControlFn = fn(&dyn Reflect, &mut dyn Reflect, &mut ControlCtx<'_>) -> HandlerResult;
/// The handler of an `edit` command.
pub type EditFn = fn(&dyn Reflect, &mut dyn Reflect, &mut EditCtx<'_>) -> HandlerResult;
/// The handler of a `persist` command.
pub type PersistFn = fn(&dyn Reflect, &mut dyn Reflect, &mut PersistCtx<'_>) -> HandlerResult;
/// The handler of a `destroy` command.
pub type DestroyFn = fn(&dyn Reflect, &mut dyn Reflect, &mut DestroyCtx<'_>) -> HandlerResult;
/// The handler of an `external` command.
pub type ExternalFn = fn(&dyn Reflect, &mut dyn Reflect, &mut ExternalCtx<'_>) -> HandlerResult;
/// The handler of a game action (`play = input`): class `control`, the world and the stamp.
pub type PlayFn = fn(&dyn Reflect, &mut dyn Reflect, &mut PlayCtx<'_>) -> HandlerResult;
/// One step of a background job: called again while it answers `JobStep::Continue`.
pub type JobFn =
    fn(&dyn Reflect, &mut dyn Reflect, &mut JobCtx<'_>) -> Result<JobStep, CommandError>;
/// The end of a background job applied at the boundary of its track (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md
/// §3.7.1): what the job made, in its result, applied to the world and the
/// documents; `JobStep::Continue` goes on at the next boundary, still one step.
pub type ApplyFn =
    fn(&dyn Reflect, &mut dyn Reflect, &mut EditCtx<'_>) -> Result<JobStep, CommandError>;
/// The preparation of a global command, played at node S2 of the service lot with what the
/// lot lends (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.15): it answers alone,
/// hands a state to the job it starts, or waits. In a dry run (`CallSite::dry_run`) it takes
/// nothing and poses nothing: it validates and answers as it would.
pub type PrepareFn =
    fn(&dyn Reflect, &mut dyn Reflect, &mut ControlCtx<'_>) -> Result<Prepared, CommandError>;

/// What a preparation answers.
pub enum Prepared {
    /// It answered alone: no job starts. `done` or `unchanged` only: `pending` alone would
    /// leave the call without an answer, and is refused (`command.prepared_answer_invalid`).
    Answered(Applied),
    /// The job starts from node S2 with this state, handed to it (`JobCtx::handed`,
    /// `PersistCtx::handed`, `DestroyCtx::handed`) and then to the end applied at the
    /// boundary (`EditCtx::take_handed`).
    Job(Box<dyn core::any::Any + Send>),
    /// What it needs is taken (a job holds it): the command waits, without making a lot run,
    /// and is prepared again only once an end applied at node S2 gave back what a preparation
    /// took: once before the next prepared command of that pass, and once at its end, in the
    /// order of arrival. What it waits for is therefore taken by a preparation and given back by
    /// the end of its job, whatever that end is (`done`, failed, cancelled): given back by
    /// another command, it would prepare nothing again.
    Later,
}

impl core::fmt::Debug for Prepared {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Answered(applied) => f.debug_tuple("Answered").field(applied).finish(),
            Self::Job(_) => f.write_str("Job(..)"),
            Self::Later => f.write_str("Later"),
        }
    }
}

/// The scopes of a command whose class follows from its arguments (a batch, a script):
/// checked by the gate once the arguments are read, against the grants of the caller;
/// `true` when a person must confirm.
pub type GateCheckFn = fn(
    &crate::registry::Registry,
    &dyn Reflect,
    crate::endpoint::Grants,
) -> Result<bool, CommandError>;
/// The plan of a dry run: what the call would change, without applying anything.
pub type PlanFn = fn(&dyn Reflect, &mut ObserveCtx<'_>) -> Result<Plan, CommandError>;
/// A dynamic condition: `Err(unavailable)` with its reason and the command that unblocks.
pub type AvailableFn = fn(&ObserveCtx<'_>) -> Result<(), CommandError>;

/// How a destructive command is undone, or its mark « cannot be undone » (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md
/// §3.3, DEC-270): what the catalogue, `command.describe`, a dry run and the answer say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WayBack {
    /// A step of the history of each document it changes: `history.undo` undoes it.
    Step,
    /// A command of the catalogue puts back what was taken away; the answer gives its arguments
    /// (`CallSite::undone_by`, or the group of the copies kept, for `backup.restore`).
    Command {
        /// That command.
        command: &'static str,
        /// The condition under which the way back holds, in words; otherwise the answer says what
        /// is lost (`CallSite::not_undone`).
        when: Option<&'static str>,
    },
    /// The answer names the command and its arguments (`CallSite::undone_by`).
    InResult,
    /// Nothing undoes it.
    Never {
        /// What is lost, in words.
        reason: &'static str,
        /// It loses the work of a person: she agrees to each call, whatever the scopes of the
        /// caller, never in advance (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2, DEC-274).
        loses_work: bool,
    },
}

/// The mark a person and an agent read of a command that nothing undoes: in the description of its
/// tool, in its request for a confirmation.
pub const CANNOT_BE_UNDONE: &str = "Cannot be undone.";

/// Writes [`CANNOT_BE_UNDONE`] and what is lost, `lost`, when it is said.
pub(crate) fn write_cannot_be_undone(lost: &str, out: &mut String) {
    out.push_str(CANNOT_BE_UNDONE);
    if !lost.is_empty() {
        out.push_str(" Lost for good: ");
        out.push_str(lost);
        out.push('.');
    }
}

/// What one step of a background job answers.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum JobStep {
    /// More to do: the scheduler takes the job again (unless it is paused or cancelled).
    Continue,
    /// The result is written.
    Done,
}

/// The handler of a command, by class of effect.
#[derive(Clone, Copy, Debug)]
pub enum Entry {
    /// Changes nothing.
    Observe(ObserveFn),
    /// Changes a state of the session.
    Control(ControlFn),
    /// Changes a document.
    Edit(EditFn),
    /// Writes files, recoverably.
    Persist(PersistFn),
    /// Loses something for good.
    Destroy(DestroyFn),
    /// Leaves the machine.
    External(ExternalFn),
    /// A game action.
    Play(PlayFn),
    /// A job of the scheduler, of this class.
    Background {
        /// The class of effect of the job.
        effect: Effect,
        /// One step of the job.
        run: JobFn,
    },
}

impl Entry {
    /// The class of effect the entry implies.
    pub const fn effect(&self) -> Effect {
        match self {
            Self::Observe(_) => Effect::Observe,
            Self::Control(_) | Self::Play(_) => Effect::Control,
            Self::Edit(_) => Effect::Edit,
            Self::Persist(_) => Effect::Persist,
            Self::Destroy(_) => Effect::Destroy,
            Self::External(_) => Effect::External,
            Self::Background { effect, .. } => *effect,
        }
    }
}

/// The plan of a dry run: what a call would change, without applying anything.
#[crate::command_result]
#[reflect(name = "command.plan", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// One line: what the call would do.
    pub summary: String,
    /// The changes, one line each: documents, state of the session, files.
    pub changes: Vec<String>,
    /// The bytes that would be written.
    pub bytes_written: u64,
    /// The bytes that would be lost: 0 for a command that is not destructive.
    pub bytes_removed: u64,
    /// The bytes that would be given back, of the memory or of a cache, made again when they are
    /// needed: nothing of anyone's is lost with them.
    pub bytes_given_back: u64,
    /// Whether a background job would start.
    pub starts_job: bool,
}

/// Fixed (format): the most arguments of a command that name a track whose world the call
/// needs (`CommandDecl::lends_tracks`): a move goes from one world to another.
pub const LENT_TRACKS_MOST: usize = 2;

/// The static declaration of one command.
#[derive(Clone, Copy, Debug)]
pub struct CommandDecl {
    /// `domain.verb` or `domain.verb_object`, at most two subdomains between them.
    pub name: &'static str,
    /// The short label of the interface: a key of text.
    pub title: &'static str,
    /// One line, at most `SUMMARY_MAX_CHARS`, written for an agent.
    pub summary: &'static str,
    /// What the command does, its units, what it answers, its side effects, what to call
    /// next.
    pub details: &'static str,
    /// When it is applied.
    pub phase: Phase,
    /// What it reaches.
    pub scope: Scope,
    /// The type of the arguments: it must have a starting value.
    pub args: &'static TypeDesc,
    /// The type of the result: it must have a starting value.
    pub result: &'static TypeDesc,
    /// At least one example call.
    pub examples: &'static [Example],
    /// The codes it may answer with, besides the general codes.
    pub errors: &'static [&'static ErrorCode],
    /// How it is undone.
    pub undo: UndoKind,
    /// The capabilities of the host it requires.
    pub requires: Capabilities,
    /// What it does while its module is off.
    pub when_module_off: WhenModuleOff,
    /// Whether it touches the piloting itself: the scope `admin` is required too.
    pub admin: bool,
    /// A command that may take away or replace something that exists, of any class but
    /// `observe`: said to MCP (`destructiveHint`). A `destroy` command always is
    /// ([`CommandDecl::is_destructive`]).
    pub destructive: bool,
    /// How a destructive command is undone, or its mark that nothing undoes it: required of every
    /// destructive command, refused to any other.
    pub way_back: Option<WayBack>,
    /// An `observe` command that opens or ends a state of its own connection (a subscription):
    /// it changes nothing of the game nor of the project, so the class stays `observe`, but it
    /// is said to MCP as no read only (`readOnlyHint: false`), and idempotent only when
    /// declared so.
    pub connection_state: bool,
    /// Whether calling again with the same arguments changes nothing more.
    pub idempotent: bool,
    /// Whether its handler and result allocate nothing on the frame.
    pub alloc_free: bool,
    /// Whether it is a game action.
    pub play: PlayKind,
    /// The quota of a game action, actions per second and per player; 0 for the quota of
    /// the settings.
    pub play_rate: u32,
    /// The kind of gesture of an `edit` command with a `phase` argument (`begin`,
    /// `update`, `end`), which opens, feeds and closes one step.
    pub gesture: Option<&'static str>,
    /// Whether an `edit` command may take several boundaries: whether it reads
    /// `EditCtx::past_deadline` or calls `EditCtx::again` and goes on at the next boundary. Said by
    /// every edit, with no default: `None` on an edit is refused by the registry, as `Some` off an
    /// edit. Said before any effect: a batch refuses such a step, which ends at the boundary of the
    /// batch, and says to call it alone. An edit that cannot know says `Some(true)`, the safe side.
    /// One that says `Some(false)` runs to its end at the boundary of a batch: it reads no deadline
    /// there, and its `again` runs it again there, in at most `history.max_slices` runs.
    pub takes_several_boundaries: Option<bool>,
    /// The rank of a background job.
    pub priority: JobPriority,
    /// Whether a background job pauses and resumes.
    pub resumable: Resumable,
    /// The level of API it appeared at.
    pub since: u32,
    /// Its replacement, when it is a former name.
    pub deprecated: Option<Deprecation>,
    /// The handler.
    pub entry: Entry,
    /// The plan of a dry run; required for every class but `observe`.
    pub plan: Option<PlanFn>,
    /// A dynamic condition.
    pub available: Option<AvailableFn>,
    /// For a background job whose end touches the world: its application at the boundary
    /// of its track, as an internal continuation.
    pub apply: Option<ApplyFn>,
    /// For a command whose class follows from its arguments: the check of its scopes.
    pub gate_check: Option<GateCheckFn>,
    /// For a global command prepared at node S2 before its job: its preparation.
    pub prepare: Option<PrepareFn>,
    /// For a command that switches a module on or off: the argument, a text, that names the
    /// module. The gate refuses the call without the scope `admin` when that module is one whose
    /// switch needs it (`RegistryBuilder::admin_switched`).
    pub switches_module: Option<&'static str>,
    /// For a command whose end is an event: how the gate waits for it.
    pub ending: Option<&'static EndingDecl>,
    /// The arguments that name a track whose world the call needs, at most
    /// `LENT_TRACKS_MOST`: a global control command served at node S2 once the service lot
    /// lends those worlds (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.15).
    /// Each is an argument of the command that holds the number of a track. Empty for every
    /// other command.
    pub lends_tracks: &'static [&'static str],
}

impl CommandDecl {
    /// A declaration with every optional field at its default: phase `frame_boundary`,
    /// scope `track`, no example, no error, nothing required, level of API 1. An edit says
    /// besides whether it takes several boundaries, which has no default.
    pub const fn new(
        name: &'static str,
        summary: &'static str,
        args: &'static TypeDesc,
        result: &'static TypeDesc,
        entry: Entry,
    ) -> Self {
        Self {
            name,
            title: name,
            summary,
            details: "",
            phase: Phase::FrameBoundary,
            scope: Scope::Track,
            args,
            result,
            examples: &[],
            errors: &[],
            undo: UndoKind::None,
            requires: Capabilities::NONE,
            when_module_off: WhenModuleOff::Refuse,
            admin: false,
            destructive: false,
            way_back: None,
            connection_state: false,
            idempotent: false,
            alloc_free: false,
            play: PlayKind::None,
            play_rate: 0,
            gesture: None,
            takes_several_boundaries: None,
            priority: JobPriority::Normal,
            resumable: Resumable::None,
            since: 1,
            deprecated: None,
            entry,
            plan: None,
            available: None,
            apply: None,
            gate_check: None,
            prepare: None,
            switches_module: None,
            ending: None,
            lends_tracks: &[],
        }
    }

    /// The class of effect: that of the entry.
    pub const fn effect(&self) -> Effect {
        self.entry.effect()
    }

    /// Whether it may take away or replace something that exists, as its class (`destroy`) or its
    /// declaration says: the one reading of it, by the hints of MCP.
    pub const fn is_destructive(&self) -> bool {
        matches!(self.effect(), Effect::Destroy) || self.destructive
    }

    /// Whether nothing undoes what it takes away: what a host says to a person.
    pub const fn loses_for_good(&self) -> bool {
        matches!(self.way_back, Some(WayBack::Never { .. }))
    }

    /// Whether every call of it loses the work of a person ([`WayBack::Never`]).
    pub const fn loses_work(&self) -> bool {
        matches!(
            self.way_back,
            Some(WayBack::Never {
                loses_work: true,
                ..
            })
        )
    }

    /// Destructive, undone as `way_back` says: see [`CommandDecl::way_back`].
    pub const fn destructive(self, way_back: WayBack) -> Self {
        Self {
            destructive: true,
            way_back: Some(way_back),
            ..self
        }
    }

    /// Says whether an edit may take several boundaries: see
    /// [`CommandDecl::takes_several_boundaries`].
    pub const fn takes_several_boundaries(self, several: bool) -> Self {
        Self {
            takes_several_boundaries: Some(several),
            ..self
        }
    }

    /// Whether the command is an edit said to take several boundaries: a batch refuses it.
    pub const fn is_long_edit(&self) -> bool {
        matches!(self.takes_several_boundaries, Some(true))
    }

    /// With the application of the end of its job at the boundary of its track: the job
    /// is finished only once applied, and its envelope leaves with the step of application.
    pub const fn applied_at_boundary(self, apply: ApplyFn) -> Self {
        Self {
            apply: Some(apply),
            ..self
        }
    }

    /// Prepared at node S2 of the service lot, with what the lot lends, before its job: the
    /// gate queues it on the main track instead of starting its job. A global command of
    /// class `persist` or `destroy`, or a global background job of any class.
    pub const fn prepared_at_boundary(self, prepare: PrepareFn) -> Self {
        Self {
            prepare: Some(prepare),
            ..self
        }
    }

    /// With the check of its scopes once its arguments are read: its class follows from
    /// them.
    pub const fn checked_by(self, check: GateCheckFn) -> Self {
        Self {
            gate_check: Some(check),
            ..self
        }
    }
}

/// The declarants the tests of this crate declare commands by hand with: the macros write the
/// fields themselves.
#[cfg(test)]
impl CommandDecl {
    /// With a phase.
    pub const fn phase(self, phase: Phase) -> Self {
        Self { phase, ..self }
    }

    /// Needing the worlds of the tracks its arguments `fields` name (`lends_tracks`).
    pub const fn lends_tracks(self, fields: &'static [&'static str]) -> Self {
        Self {
            lends_tracks: fields,
            ..self
        }
    }

    /// Of global scope.
    pub const fn global(self) -> Self {
        Self {
            scope: Scope::Global,
            ..self
        }
    }

    /// With examples.
    pub const fn examples(self, examples: &'static [Example]) -> Self {
        Self { examples, ..self }
    }

    /// With a way of undoing.
    pub const fn undo(self, undo: UndoKind) -> Self {
        Self { undo, ..self }
    }

    /// Requiring capabilities of the host.
    pub const fn requires(self, requires: Capabilities) -> Self {
        Self { requires, ..self }
    }

    /// Idempotent.
    pub const fn idempotent(self) -> Self {
        Self {
            idempotent: true,
            ..self
        }
    }

    /// Allocating nothing on the frame.
    pub const fn alloc_free(self) -> Self {
        Self {
            alloc_free: true,
            ..self
        }
    }

    /// A game action, with its quota (0: the quota of the settings).
    pub const fn play_input(self, rate: u32) -> Self {
        Self {
            play: PlayKind::Input,
            play_rate: rate,
            ..self
        }
    }

    /// A command of gesture of the kind given.
    pub const fn gesture(self, kind: &'static str) -> Self {
        Self {
            gesture: Some(kind),
            ..self
        }
    }

    /// A background job of this rank and way of resuming.
    pub const fn job(self, priority: JobPriority, resumable: Resumable) -> Self {
        Self {
            phase: Phase::Background,
            priority,
            resumable,
            ..self
        }
    }

    /// With its plan.
    pub const fn plan(self, plan: PlanFn) -> Self {
        Self {
            plan: Some(plan),
            ..self
        }
    }

    /// With a dynamic condition.
    pub const fn available(self, available: AvailableFn) -> Self {
        Self {
            available: Some(available),
            ..self
        }
    }

    /// Switching the module its argument `field` names.
    pub const fn switches_module(self, field: &'static str) -> Self {
        Self {
            switches_module: Some(field),
            ..self
        }
    }

    /// With its end an event.
    pub const fn ending(self, ending: &'static EndingDecl) -> Self {
        Self {
            ending: Some(ending),
            ..self
        }
    }
}

/// The declaration of a topic of events: a name and the schema of its payload.
#[derive(Clone, Copy, Debug)]
pub struct TopicDecl {
    /// `domain[.subdomain].event`.
    pub name: &'static str,
    /// One line.
    pub summary: &'static str,
    /// The type of the payload.
    pub payload: &'static TypeDesc,
}

impl TopicDecl {
    /// A topic written by hand whose payload is the words of an event, `EventWords`, as
    /// `#[event_topic]` declares one whose alias names no type.
    pub const fn of_words(name: &'static str, summary: &'static str) -> Self {
        Self {
            name,
            summary,
            payload: <EventWords as Reflected>::TYPE_DESC,
        }
    }
}

/// The payload of an event, of the foundation or of a module: its words, as the reader of
/// events gives them (`EVENT_PAYLOAD_WORDS` at most). The topic says what each word means,
/// or names the command that reads them; one type for every topic, so one schema.
#[crate::command_result]
#[reflect(name = "event.words", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventWords {
    /// The words.
    pub words: Vec<u64>,
}

/// The commands and topics of one module, or of the foundation.
#[derive(Clone, Copy, Debug)]
pub struct CommandSet {
    /// The module, or `None` for the foundation and the tool, whose domains are fixed
    /// (`CORE_DOMAINS`, `TOOL_DOMAINS`, `DEV_DOMAIN`).
    pub module: Option<ModuleName>,
    /// The commands.
    pub commands: &'static [&'static CommandDecl],
    /// The topics.
    pub topics: &'static [&'static TopicDecl],
}

/// The rank of a command in a frozen registry: the same for the life of the registry.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct CommandId(pub u32);

impl CommandId {
    /// The rank as an index.
    pub fn index(self) -> usize {
        usize::try_from(self.0).unwrap_or(usize::MAX)
    }
}

/// A reference of the interface to a command, by name: resolved at each generation of the
/// catalogue, so it survives a reload of its module.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CommandRef {
    /// The name of the command.
    pub name: &'static str,
}

impl CommandRef {
    /// A reference to the command `name`.
    pub const fn new(name: &'static str) -> Self {
        Self { name }
    }
}

/// A command whose types are known at compile time: what the macro implements, and what a
/// system sends through `DeferredWriter::send` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md §3.8).
pub trait TypedCommand: 'static {
    /// The arguments.
    type Args: Reflected;
    /// The result.
    type Result: Reflected;
    /// The declaration.
    const DECL: &'static CommandDecl;
}

/// A command a system may send: the macro implements it for `scope = track` only. The
/// rule is here, once: `run_sent` (and `DeferredWriter::send`) evaluate `TRACK_ONLY`, so a
/// command of scope `global` marked sendable, a setting written by a system, does not
/// compile.
pub trait SystemSendable: TypedCommand {
    /// Evaluated where the command is sent: fails the build for a `global` command.
    const TRACK_ONLY: () = assert!(
        matches!(Self::DECL.scope, Scope::Track),
        "a system sends commands of its track only"
    );
}

/// A game action. Not sealable (the macro writes the implementation in the game's crate):
/// the table of lanes, built from the declarations, is the guard of the paired shortcut.
pub trait PlayInput: TypedCommand {}

/// The arguments of an applied game action, as node 1 hands them to a hook: the lane of
/// the command recovers its own type by one comparison of type identity.
pub trait PlayArgs: Send {
    /// The command.
    fn command(&self) -> CommandId;
    /// The arguments, to recover their type.
    fn as_any(&self) -> &dyn core::any::Any;
    /// The arguments by their reflection, to copy them without their type.
    fn as_reflect(&self) -> &dyn Reflect;
}
