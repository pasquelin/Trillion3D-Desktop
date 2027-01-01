//! The requests the settings task takes, and what it answers: the envelope of a write
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8), the provenance (§3.7), the events (§3.10).

use core::fmt::Write as _;

use t3dd_base::{ErrorCode, ModuleName, Nanos, TrackId};
use t3dd_reflect::Admitted;

use crate::address::Address;
use crate::codes;
use crate::decl::{CombinationError, ReloadTarget, SettingRef, Source, SourceSet};
use crate::fact::{FactSet, FactValue};
use crate::index::{SettingKey, Suggestions};
use crate::registry::device::{DeviceLimit, LimitOrigin};
use crate::registry::kind::SettingKind;
use crate::registry::publish::{PublishTarget, SettingsVersion, TrackDelta};
use crate::registry::shape::CompiledShape;
use crate::source::{
    EntryValue, FileError, FileLayer, FilePosition, PreparedSource, SourceSnapshot, ValueOrigin,
};
use crate::value::SettingValue;

/// The position that gives a value: one of the fourteen of a resolution, or the value imposed
/// on a world by the world that decides.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Position {
    /// Imposed by the world that decides, as a replay imposes its record (DEC-136).
    Imposed {
        /// The world that decides.
        authority: TrackId,
    },
    /// A value posed directly in a source.
    Direct {
        /// The source.
        source: Source,
        /// Whether the entry aims at this world, output or profile alone.
        addressed: bool,
        /// For the platform source, the rank of the platform in the order of the project.
        platform: u16,
        /// Whether the entry is `auto`: the rule of the derived default, at this position.
        auto: bool,
    },
    /// A value of the profile its selector chooses in a source.
    Profile {
        /// The source where the selector is chosen.
        source: Source,
        /// The selector.
        selector: SettingKey,
    },
    /// The declared default: fixed, by host, or the rule.
    Default {
        /// Whether it is a rule on the facts and the settings.
        derived: bool,
    },
}

impl Position {
    /// The source of the position; an imposed value counts as the session.
    pub fn source(&self) -> Source {
        match *self {
            Self::Imposed { .. } => Source::Session,
            Self::Direct { source, .. } | Self::Profile { source, .. } => source,
            Self::Default { .. } => Source::Declared,
        }
    }

    /// Whether the value comes from the rule of the setting: its derived default, or an entry
    /// `auto`. A value written is not the rule's, even when the rule gives the same.
    pub const fn by_rule(&self) -> bool {
        matches!(
            self,
            Self::Default { derived: true } | Self::Direct { auto: true, .. }
        )
    }

    /// Whether [`Self::source`] alone says what gives the value: a value posed in a source, or the
    /// default. A profile is named by its selector and a value imposed by its world, never by the
    /// source they count for; a platform is one file among several. The one place of that rule:
    /// the events, which carry the source and not the whole position, say it to their readers.
    pub const fn told_by_source(&self) -> bool {
        match self {
            Self::Direct { source, .. } => !matches!(source, Source::Platform),
            Self::Default { .. } => true,
            Self::Profile { .. } | Self::Imposed { .. } => false,
        }
    }

    /// A direct entry of `source`.
    pub(crate) const fn direct(source: Source, addressed: bool) -> Self {
        Self::Direct {
            source,
            addressed,
            platform: 0,
            auto: false,
        }
    }
}

/// What a write or a clear aims at.
#[derive(Clone, Debug)]
pub enum SettingTarget {
    /// A name, with its address (`frame.sim.rate_hz@preview`).
    Name(Box<str>),
    /// A setting designated by its constant, and an address.
    Ref(SettingRef, Address),
}

/// A write: the same function for every path (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8).
#[derive(Clone, Debug)]
pub struct WriteRequest {
    /// The setting.
    pub target: SettingTarget,
    /// The value, already read for its form, or `auto`.
    pub value: EntryValue,
    /// The source written: the session, or the user file (the others are files, edited and
    /// swapped).
    pub source: Source,
    /// Whether to answer the plan only, without posing anything.
    pub dry_run: bool,
}

/// What a clear removes.
#[derive(Clone, Debug)]
pub enum ClearWhat {
    /// One setting.
    One(SettingTarget),
    /// Every setting whose name starts with this prefix.
    Prefix(Box<str>),
    /// Every entry of the source.
    All,
}

/// A clear of entries of a source: what was under them shows again.
#[derive(Clone, Debug)]
pub struct ClearRequest {
    /// What.
    pub what: ClearWhat,
    /// The source: the session, or the user file.
    pub source: Source,
}

/// A read of the state of a setting through the settings task: a coherent state.
#[derive(Clone, Debug)]
pub struct ReadRequest {
    /// The setting.
    pub target: SettingTarget,
}

/// A target that reloaded: the values that waited for it become the running ones.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reloaded {
    /// What reloaded.
    pub target: ReloadTarget,
    /// For a module: which.
    pub module: Option<ModuleName>,
    /// For a scene or a resource of a world: which world; `None` for all.
    pub track: Option<TrackId>,
}

/// One entry of the queue of the settings.
#[derive(Clone, Debug)]
pub enum SettingsEntry {
    /// A write.
    Write(WriteRequest),
    /// A clear.
    Clear(ClearRequest),
    /// A source read and compared off the frame, swapped in one move.
    SwapSource(Box<PreparedSource>),
    /// New facts of the machine.
    Facts(FactSet),
    /// A target reloaded.
    Reloaded(Reloaded),
    /// A read of the state.
    Read(ReadRequest),
}

/// A batch of entries for the settings task, with what comes back from the worlds. Reused:
/// the task empties it and keeps its capacity.
#[derive(Debug, Default)]
pub struct SettingsBatch {
    pub(crate) entries: Vec<(u64, SettingsEntry)>,
    pub(crate) returned: Vec<TrackDelta>,
    pub(crate) returned_versions: Vec<SettingsVersion>,
    /// The instant of the batch: facts that give means back mature against it.
    pub now: Nanos,
    /// Whether a client follows `setting.changed`: no event is made otherwise.
    pub subscribed: bool,
}

impl SettingsBatch {
    /// An empty batch.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an entry, with the invocation that made it (0 for none).
    pub fn push(&mut self, invocation: u64, entry: SettingsEntry) {
        self.entries.push((invocation, entry));
    }

    /// Gives back a buffer a world applied: its capacity is reused, its former texts freed
    /// off the frame.
    pub fn give_back(&mut self, delta: TrackDelta) {
        self.returned.push(delta);
    }

    /// Gives back a version whose buffers were all taken.
    pub fn give_back_version(&mut self, version: SettingsVersion) {
        self.returned_versions.push(version);
    }

    /// Whether the batch holds no entry.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Why a write, a clear or a read is refused: the code and what blocked.
#[derive(Clone, Debug, PartialEq)]
pub enum Refusal {
    /// `setting.unknown`, with the names close to it.
    Unknown {
        /// The names close to it.
        suggestions: Suggestions,
    },
    /// The domain of a known module that the project does not take: the code of the
    /// commands, `command.module_absent`, with the module.
    ModuleAbsent {
        /// The module.
        module: ModuleName,
    },
    /// `setting.source_not_allowed`.
    SourceNotAllowed {
        /// The sources the setting admits.
        allowed: SourceSet,
    },
    /// `setting.not_writable_by_player`.
    NotWritableByPlayer,
    /// `setting.wrong_type`.
    WrongType {
        /// What the setting holds.
        expected: SettingKind,
    },
    /// `setting.out_of_range`.
    OutOfRange {
        /// What the setting admits.
        admitted: Admitted,
    },
    /// `setting.not_in_choices`.
    NotInChoices,
    /// `setting.profile_unknown`: a selector given a profile no file declares.
    ProfileUnknown,
    /// `setting.beyond_device_limit`, with the limit, where it comes from and the value.
    BeyondDeviceLimit {
        /// The least value.
        min: Option<SettingValue>,
        /// The greatest value.
        max: Option<SettingValue>,
        /// Where the side the value is past comes from: a platform file, or a fact.
        origin: LimitOrigin,
        /// The value refused.
        value: SettingValue,
    },
    /// `setting.build_time`.
    BuildTime,
    /// `setting.invalid_combination`, naming the settings in cause.
    InvalidCombination {
        /// What the check of the set says.
        error: CombinationError,
    },
    /// `setting.invalid_combination`: the line written left at the judgment of its set, on the
    /// structure its change resolved
    /// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    /// point 47 (b)); every line the judgment of the change refused, each with the path of its
    /// file, the line written among them.
    Judged {
        /// The lines refused, each with the path of its file (empty for a line of no file).
        refused: Vec<(Box<str>, FileLayer, FileError)>,
    },
    /// `setting.text_too_long`.
    TextTooLong {
        /// The longest text admitted, in bytes.
        max: u32,
    },
    /// `setting.list_too_long`.
    ListTooLong {
        /// The longest list admitted.
        max: u32,
    },
    /// `setting.not_per_track`.
    NotPerTrack,
    /// `setting.unknown_track`.
    UnknownTrack,
    /// `setting.not_per_output`.
    NotPerOutput,
    /// `setting.unknown_output`.
    UnknownOutput,
    /// `setting.not_per_user`.
    NotPerUser,
    /// `setting.unknown_user`.
    UnknownUser,
    /// `setting.imposed_by_authority`, with the world that decides.
    ImposedByAuthority {
        /// The world that decides.
        authority: TrackId,
    },
    /// `setting.address_invalid`: the name is that of a setting, the address after its `@`
    /// is badly written.
    AddressInvalid,
}

impl Refusal {
    /// The stable code of the domain `setting`; `None` for an absent module, whose code
    /// (`command.module_absent`) belongs to the commands.
    pub fn code(&self) -> Option<ErrorCode> {
        Some(match self {
            Self::Unknown { .. } => codes::UNKNOWN,
            Self::ModuleAbsent { .. } => return None,
            Self::SourceNotAllowed { .. } => codes::SOURCE_NOT_ALLOWED,
            Self::NotWritableByPlayer => codes::NOT_WRITABLE_BY_PLAYER,
            Self::WrongType { .. } => codes::WRONG_TYPE,
            Self::OutOfRange { .. } => codes::OUT_OF_RANGE,
            Self::NotInChoices => codes::NOT_IN_CHOICES,
            Self::ProfileUnknown => codes::PROFILE_UNKNOWN,
            Self::BeyondDeviceLimit { .. } => codes::BEYOND_DEVICE_LIMIT,
            Self::BuildTime => codes::BUILD_TIME,
            Self::InvalidCombination { .. } | Self::Judged { .. } => codes::INVALID_COMBINATION,
            Self::TextTooLong { .. } => codes::TEXT_TOO_LONG,
            Self::ListTooLong { .. } => codes::LIST_TOO_LONG,
            Self::NotPerTrack => codes::NOT_PER_TRACK,
            Self::UnknownTrack => codes::UNKNOWN_TRACK,
            Self::NotPerOutput => codes::NOT_PER_OUTPUT,
            Self::UnknownOutput => codes::UNKNOWN_OUTPUT,
            Self::NotPerUser => codes::NOT_PER_USER,
            Self::UnknownUser => codes::UNKNOWN_USER,
            Self::ImposedByAuthority { .. } => codes::IMPOSED_BY_AUTHORITY,
            Self::AddressInvalid => codes::ADDRESS_INVALID,
        })
    }
}

/// The note of a line the judgment of a change refused, when no answer carries it.
pub(crate) fn line_refusal_note(path: &str, error: &FileError) -> Note {
    Note {
        code: error.code,
        key: error.key,
        message: line_refusal_text(path, error).into_boxed_str(),
    }
}

/// What a line the judgment of a change refused says: its file and its place when a file holds it,
/// then why
/// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
/// point 47 (c)); then each further fault of the same sort, at its own place. The one text of such
/// a line, in an answer as in a note.
pub(crate) fn line_refusal_text(path: &str, error: &FileError) -> String {
    let mut text = String::new();
    let mut said = |at: FilePosition, message: &str| {
        if !text.is_empty() {
            text.push_str("; ");
        }
        if path.is_empty() {
            text.push_str(message);
        } else {
            let _ = write!(
                text,
                "{path} (line {}, column {}): {message}",
                at.line, at.column
            );
        }
    };
    said(error.at, &error.message);
    error.write_further(&mut said);
    text
}

/// Whether the effective value changed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WriteStatus {
    /// The source received the value; it is the effective one, or masked.
    Done,
    /// The effective value already was that one: nobody is told.
    Unchanged,
}

/// The state read back after a write (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8).
#[derive(Clone, Debug, PartialEq)]
pub struct WriteOutcome {
    /// Done, or unchanged.
    pub status: WriteStatus,
    /// The setting.
    pub key: SettingKey,
    /// The effective value.
    pub value: SettingValue,
    /// The position that gives it.
    pub position: Position,
    /// The running value, when it differs: the value waits for a reload.
    pub running: Option<SettingValue>,
    /// `setting.pending_reload`: the target the value waits for.
    pub pending: Option<ReloadTarget>,
    /// `setting.masked`: the position that wins over the value written, and its value.
    pub masked_by: Option<(Position, SettingValue)>,
    /// `setting.module_off`.
    pub module_off: bool,
    /// `setting.lost_at_close`.
    pub lost_at_close: bool,
    /// `setting.clamped`: the effective value was brought within a limit of the device.
    pub clamped: bool,
    /// The version the change went out in; none for a dry run or an unchanged value.
    pub version: Option<u64>,
    /// A dry run: nothing was written, and no version is taken.
    pub dry_run: bool,
    /// The lines of other sources refused at the cap of every list or by the judgment of the
    /// change, each with the path of its file and the layer it feeds
    /// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    /// point 47 (c);
    /// `001-socle-du-moteur-et-reglages/227-reglages-decision-049-la-source-global-telle-que-le-lot-lecrit.md`,
    /// point 14). Empty in the common case, and then nothing is allocated.
    pub refused: Vec<(Box<str>, FileLayer, FileError)>,
}

/// What a clear did.
#[derive(Clone, PartialEq, Debug)]
pub struct ClearOutcome {
    /// The entries removed.
    pub removed: u32,
    /// The lines refused at the cap of every list or by the judgment of the change, each with the
    /// path of its file and the layer it feeds
    /// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    /// point 47 (c);
    /// `001-socle-du-moteur-et-reglages/227-reglages-decision-049-la-source-global-telle-que-le-lot-lecrit.md`,
    /// point 14). Empty in the common case, and then nothing is allocated.
    pub refused: Vec<(Box<str>, FileLayer, FileError)>,
}

/// What a swap of a source did.
#[derive(Clone, Debug, PartialEq)]
pub struct SwapOutcome {
    /// The settings whose entry changed.
    pub changed: u32,
    /// For a source of the session (an import): the entries whose value it changes there.
    pub posed: u32,
    /// The entries of the file refused, with their place: those of the reading first, then
    /// those the registry refused.
    pub errors: Vec<FileError>,
    /// How many of `errors`, at their head, come from the reading of the file.
    pub read_errors: usize,
    /// The lines refused at the cap of every list or by the judgment of the swap, each with the
    /// path of its file, which may be another file than the one swapped in, and the layer it feeds
    /// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    /// point 47 (c);
    /// `001-socle-du-moteur-et-reglages/227-reglages-decision-049-la-source-global-telle-que-le-lot-lecrit.md`,
    /// point 14). Empty in the common case, and then nothing is allocated.
    pub refused: Vec<(Box<str>, FileLayer, FileError)>,
}

/// What new facts did.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct FactsOutcome {
    /// The facts applied now.
    pub applied: u32,
    /// The facts that give means back, held for `setting.fact_settle_ms`.
    pub waiting: u32,
    /// The facts the engine does not know (`setting.fact_unknown`).
    pub unknown: Vec<Box<str>>,
}

/// One candidate of a resolution, for the provenance.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    /// Its position.
    pub position: Position,
    /// Its value (`auto` already computed by the rule).
    pub value: SettingValue,
    /// Where it was posed.
    pub origin: ValueOrigin,
    /// Whether a stronger position wins over it.
    pub masked: bool,
}

/// The provenance of a setting in one world, output or profile.
#[derive(Clone, Debug, PartialEq)]
pub struct ProvenanceRow {
    /// The world, output or profile; `None` for the common value.
    pub target: Option<PublishTarget>,
    /// The effective value.
    pub effective: SettingValue,
    /// The position that gives it.
    pub position: Position,
    /// The running value and the target it waits for, when they differ.
    pub pending: Option<(SettingValue, ReloadTarget)>,
    /// Every position that has a value, from the strongest.
    pub candidates: Vec<Candidate>,
    /// The value that would come back if the winning one were removed.
    pub would_return: Option<Candidate>,
    /// The limit of the device that applies, each side with where it comes from.
    pub limit: Option<DeviceLimit>,
    /// Whether the effective value was brought within that limit.
    pub clamped: bool,
    /// For a derived default: what the rule reads.
    pub derived_reads: &'static [&'static str],
    /// Whether the module of the setting is on.
    pub module_on: bool,
    /// The other settings of its set that outweigh it, or that it outweighs.
    pub outweighing: Outweighing,
}

/// What another setting of the same set does to the value of a setting (REG-14,
/// `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`): the one whose value outweighs it — a floor that
/// lifts it, a ceiling that lowers it —, and those whose value it outweighs, each with its value
/// in the set. Empty for a set that declares no rule, and then nothing is allocated.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Outweighing {
    /// The setting whose value acts in place of this one, and that value.
    pub by: Option<(SettingKey, SettingValue)>,
    /// The settings whose value this one acts in place of, each with its value.
    pub over: Vec<(SettingKey, SettingValue)>,
}

/// The provenance of a setting: one row for a global setting, one per live world, output or
/// profile (and the common value) for the others.
#[derive(Clone, Debug, PartialEq)]
pub struct Provenance {
    /// The setting.
    pub key: SettingKey,
    /// The rows.
    pub rows: Vec<ProvenanceRow>,
}

/// What an entry answers.
#[derive(Clone, Debug, PartialEq)]
pub enum ReplyOutcome {
    /// A write.
    Written(Result<WriteOutcome, Refusal>),
    /// A clear.
    Cleared(Result<ClearOutcome, Refusal>),
    /// A swap of a source.
    Swapped(SwapOutcome),
    /// New facts.
    Facts(FactsOutcome),
    /// A reload: the values that became running.
    Reloaded {
        /// Their count.
        applied: u32,
    },
    /// A read.
    Read(Result<Provenance, Refusal>),
}

/// The answer to one entry.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsReply {
    /// The invocation of the entry.
    pub invocation: u64,
    /// What it answers.
    pub outcome: ReplyOutcome,
}

/// Why a value changed, in `setting.changed`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cause {
    /// A write.
    Write,
    /// A clear.
    Clear,
    /// A file read again.
    File,
    /// A fact of the machine.
    Fact,
    /// A target reloaded.
    Reload,
    /// A value imposed by the world that decides, or released.
    Imposed,
}

t3dd_base::define_choice_table!(pub(crate) Cause {
    Write,
    Clear,
    File,
    Fact,
    Reload,
    Imposed
} read byte);

/// The event `setting.changed`, made only when a client follows it; the same words make
/// `setting.origin.changed`, without values.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingChanged {
    /// The setting.
    pub key: SettingKey,
    /// The world, output or profile; `None` for the common value.
    pub target: Option<PublishTarget>,
    /// The position that gives the new value.
    pub position: Position,
    /// Why.
    pub cause: Cause,
    /// The version.
    pub version: u64,
    /// The invocation that caused it (0 for none).
    pub invocation: u64,
    /// The former value, for a scalar, when `setting.event_values` is on.
    pub old: Option<SettingValue>,
    /// The new value, likewise.
    pub new: Option<SettingValue>,
}

/// A warning or an error said once: at the freeze, or by a swap of a source.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// The stable code.
    pub code: ErrorCode,
    /// The setting it is about.
    pub key: Option<SettingKey>,
    /// What, for a person.
    pub message: Box<str>,
}

/// What the settings task gives back besides the version: the answers, the events, the sets
/// changed for the modules outside the worlds, and what is to be freed off the frame.
///
/// The settings task frees nothing (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §6): whatever it replaces or
/// empties goes to a `released_*` list. At each batch it moves the former answers to
/// `released_replies` and the former notes to `released_notes`, and empties the events and
/// the changed sets, which hold no heap, keeping every capacity. It never empties a
/// `released_*` list: the caller does, off the frame (the service batch); left full, they
/// grow from batch to batch.
#[derive(Debug, Default)]
pub struct VersionOut {
    /// One answer per entry, in order: the values a write reads back live here.
    pub replies: Vec<SettingsReply>,
    /// The events `setting.changed`.
    pub events: Vec<SettingChanged>,
    /// The events `setting.origin.changed`: the origin of a value moved, the value stayed. Made
    /// only when a client follows that topic; never a former nor a new value.
    pub origin_events: Vec<SettingChanged>,
    /// The warnings of the batch.
    pub notes: Vec<Note>,
    /// The ranks of the sets whose common values changed (their modules' `settings_changed`),
    /// and of those where the origin alone of a common value moved, which only the core reads;
    /// each once.
    pub changed_sets: Vec<usize>,
    /// The former sources swapped out, to free off the frame.
    pub released_sources: Vec<SourceSnapshot>,
    /// What is left of a prepared source once swapped in (its list of changes, its kept
    /// entries), to free off the frame.
    pub released_prepared: Vec<Box<PreparedSource>>,
    /// The former texts and lists, to free off the frame.
    pub released_values: Vec<SettingValue>,
    /// The answers of the former batches, to free off the frame.
    pub released_replies: Vec<SettingsReply>,
    /// The notes of the former batches, to free off the frame.
    pub released_notes: Vec<Note>,
    /// The facts given, to free off the frame.
    pub released_facts: Vec<FactSet>,
    /// The values of facts replaced, to free off the frame.
    pub released_fact_values: Vec<FactValue>,
    /// The former shapes of the files, swapped out, to free off the frame.
    pub released_shapes: Vec<Box<CompiledShape>>,
}

impl VersionOut {
    /// An empty output.
    pub fn new() -> Self {
        Self::default()
    }

    /// Frees, off the frame, everything the task released: what the service batch does
    /// between two batches.
    pub fn free_released(&mut self) {
        self.released_sources.clear();
        self.released_prepared.clear();
        self.released_values.clear();
        self.released_replies.clear();
        self.released_notes.clear();
        self.released_facts.clear();
        self.released_fact_values.clear();
        self.released_shapes.clear();
    }

    /// Empties the answers and the notes of the former batch into their `released_*` lists,
    /// and the events and changed sets: the settings task frees none of them.
    pub(crate) fn clear(&mut self) {
        self.released_replies.append(&mut self.replies);
        self.released_notes.append(&mut self.notes);
        self.events.clear();
        self.origin_events.clear();
        self.changed_sets.clear();
    }
}
