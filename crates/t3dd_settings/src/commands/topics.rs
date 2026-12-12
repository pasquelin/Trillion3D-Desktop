//! The topics of the domain `setting` (`docs/design/reglages.md` §9; amendment 16, point 14):
//! declared here, emitted by `SettingsService` at the end of a pass, put in the set of commands
//! of the domain with its commands. An event of the engine carries fixed words
//! (`t3dd_command::EVENT_PAYLOAD_WORDS`), never a text nor a heap: a name of setting travels as
//! its key in the registry, a file as the first bytes of the hash of its content; the client
//! reads the rest by a command (`setting.get`, `setting.file.list`, `setting.fact.list`).

use t3dd_command::{EVENT_PAYLOAD_WORDS, TopicDecl};
use t3dd_reflect::Reflected;

use t3dd_base::TrackId;
use t3dd_collections::ContentHash;

use crate::decl::{ReloadTarget, Source};
use crate::file::source_of;
use crate::index::SettingKey;
use crate::registry::publish::PublishTarget;
use crate::registry::types::{Cause, SettingChanged};
use crate::source::FileLayer;
use crate::value::SettingValue;

/// The words of an event of the domain, as the reader of events gives them; each topic says
/// what they mean (`SettingChangedEvent::from_words` for `setting.changed`).
#[t3dd_command::command_result]
#[reflect(name = "setting.event_words", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingEventWords {
    /// The words.
    pub words: Vec<u64>,
}

/// The payload of every topic of the domain.
const PAYLOAD: &t3dd_reflect::TypeDesc = <SettingEventWords as Reflected>::TYPE_DESC;

/// A setting changed its effective value: `{name, target?, source, cause, version,
/// invocation, old?, new?}`, the former and the new value only for a scalar.
pub static SETTING_CHANGED: TopicDecl = TopicDecl {
    name: "setting.changed",
    summary: "A setting changed its effective value: its key, source, cause and version.",
    payload: PAYLOAD,
};

/// A value began or ended to wait for the reload of its target: `{name, target, state}`, the
/// target being the context that waits, and the moment it waits for.
pub static PENDING_CHANGED: TopicDecl = TopicDecl {
    name: "setting.pending.changed",
    summary: "A value began or ended to wait for its target to reload.",
    payload: PAYLOAD,
};

/// A file of settings was read again and swapped in: `{path, source, changed_count}`.
pub static FILE_CHANGED: TopicDecl = TopicDecl {
    name: "setting.file.changed",
    summary: "A file of settings was read again: its layer, its content and the settings changed.",
    payload: PAYLOAD,
};

/// Facts of the machine changed: `{names}`, as the counts applied and waiting.
pub static FACT_CHANGED: TopicDecl = TopicDecl {
    name: "setting.fact.changed",
    summary: "Facts of the machine changed: how many applied, how many wait to settle.",
    payload: PAYLOAD,
};

/// The topics of the domain, in the order the set of commands lists them.
pub static TOPICS: &[&TopicDecl] = &[
    &SETTING_CHANGED,
    &PENDING_CHANGED,
    &FILE_CHANGED,
    &FACT_CHANGED,
];

/// The words of one event.
pub(crate) type Words = [u64; EVENT_PAYLOAD_WORDS];

/// Fixed (format): where, in the first word of `setting.changed`, the cause lies, above the
/// key of the setting (32 bits): a layout of the words, not a choice.
const CAUSE_SHIFT: u32 = u32::BITS;
/// Fixed (format): where the source lies, one byte above the cause.
const SOURCE_SHIFT: u32 = CAUSE_SHIFT + u8::BITS;
/// Fixed (format): where the tag of the former value lies, one byte above the source.
const OLD_SHIFT: u32 = SOURCE_SHIFT + u8::BITS;
/// Fixed (format): where the tag of the new value lies, one byte above the former.
const NEW_SHIFT: u32 = OLD_SHIFT + u8::BITS;
/// One byte.
const BYTE: u64 = u8::MAX as u64;

/// Fixed (format): where, in the last word of `setting.changed`, the kind of the target lies,
/// in its last byte; below it, the number of a world or the head of the hash of a name.
const TARGET_SHIFT: u32 = u64::BITS - u8::BITS;
/// The bytes of the head of the hash of a name a target word carries: the bytes below the
/// kind of the target (`TARGET_SHIFT` bits).
const NAME_HEAD_BYTES: usize = (TARGET_SHIFT / u8::BITS) as usize;

/// The bytes of the head of the hash of a content `setting.file.changed` carries: one word.
pub(crate) const CONTENT_HEAD_BYTES: usize = size_of::<u64>();

/// The bits below the kind of the target.
const TARGET_BITS: u64 = (1 << TARGET_SHIFT) - 1;

/// Fixed (format): the kind of the target a `setting.changed` names, the number in the last
/// byte of its word.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TargetKind {
    /// The common value: no target.
    Common = 0,
    /// A world.
    Track = 1,
    /// An output stage.
    Output = 2,
    /// A user profile.
    User = 3,
}

impl TargetKind {
    /// Every kind, by its rank.
    const ALL: &[Self] = &[Self::Common, Self::Track, Self::Output, Self::User];

    /// The kind whose rank is `rank`, if any.
    fn of(rank: u64) -> Option<Self> {
        Self::ALL.get(usize::try_from(rank).ok()?).copied()
    }

    /// The kind, above the bits of the target.
    const fn word(self) -> u64 {
        (self as u64) << TARGET_SHIFT
    }
}

/// The world, output or user profile a `setting.changed` names. A name travels as the first
/// seven bytes of the hash of its text, which `EventTarget::of` gives for a name known.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EventTarget {
    /// A world.
    Track(TrackId),
    /// An output stage, by the head of the hash of its name.
    Output(u64),
    /// A user profile, by the head of the hash of its name.
    User(u64),
}

impl EventTarget {
    /// The target `target` as an event names it.
    pub fn of(target: PublishTarget) -> Self {
        let head = |name: &str| {
            let hash = ContentHash::of(name.as_bytes());
            let mut head = [0_u8; size_of::<u64>()];
            head[..NAME_HEAD_BYTES].copy_from_slice(&hash.0[..NAME_HEAD_BYTES]);
            u64::from_le_bytes(head)
        };
        match target {
            PublishTarget::Track(track) => Self::Track(track),
            PublishTarget::Output(name) => Self::Output(head(name.as_str())),
            PublishTarget::User(profile) => Self::User(head(profile.0.as_str())),
        }
    }

    /// The word of the target; that of the common kind, 0, for a common value.
    pub(crate) fn word(target: Option<Self>) -> u64 {
        match target {
            None => TargetKind::Common.word(),
            Some(Self::Track(track)) => TargetKind::Track.word() | u64::from(track.to_raw()),
            Some(Self::Output(head)) => TargetKind::Output.word() | (head & TARGET_BITS),
            Some(Self::User(head)) => TargetKind::User.word() | (head & TARGET_BITS),
        }
    }

    /// The target of `word`.
    fn of_word(word: u64) -> Option<Self> {
        let below = word & TARGET_BITS;
        match TargetKind::of(word >> TARGET_SHIFT)? {
            TargetKind::Track => u16::try_from(below)
                .ok()
                .map(|raw| Self::Track(TrackId::from_raw(raw))),
            TargetKind::Output => Some(Self::Output(below)),
            TargetKind::User => Some(Self::User(below)),
            TargetKind::Common => None,
        }
    }
}

/// `setting.changed`, read back from its words.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingChangedEvent {
    /// The setting: `SettingsCatalog::index().name(key)` gives its name.
    pub key: SettingKey,
    /// The world, output or profile whose value changed; `None` for the common value.
    pub target: Option<EventTarget>,
    /// Why it changed.
    pub cause: Cause,
    /// The source of the position that gives the new value.
    pub source: Source,
    /// The version of the pass.
    pub version: u64,
    /// The invocation that caused it (0 for none).
    pub invocation: u64,
    /// The former value, for a scalar carried.
    pub old: Option<SettingValue>,
    /// The new value, likewise.
    pub new: Option<SettingValue>,
}

impl SettingChangedEvent {
    /// The event of `words`; `None` for words of another topic.
    pub fn from_words(words: &[u64]) -> Option<Self> {
        let [head, version, invocation, old, new, target] = *words else {
            return None;
        };
        let byte = |shift: u32| u8::try_from((head >> shift) & BYTE).unwrap_or_default();
        Some(Self {
            key: SettingKey(u32::try_from(head & u64::from(u32::MAX)).ok()?),
            target: EventTarget::of_word(target),
            cause: *CAUSES.get(usize::from(byte(CAUSE_SHIFT)))?,
            source: *Source::ALL.get(usize::from(byte(SOURCE_SHIFT)))?,
            version,
            invocation,
            // A mark no table knows loses its value only: the event stays.
            old: ScalarTag::of(byte(OLD_SHIFT)).and_then(|tag| scalar_of(tag, old)),
            new: ScalarTag::of(byte(NEW_SHIFT)).and_then(|tag| scalar_of(tag, new)),
        })
    }
}

/// The causes, by the rank their word carries.
const CAUSES: &[Cause] = &[
    Cause::Write,
    Cause::Clear,
    Cause::File,
    Cause::Fact,
    Cause::Reload,
    Cause::Imposed,
];

/// The words of `event`, with the word of its target (`EventTarget::word`), made once per
/// target by the caller.
pub(crate) fn setting_changed_words(event: &SettingChanged, target: u64) -> Words {
    let cause = CAUSES
        .iter()
        .position(|cause| *cause == event.cause)
        .unwrap_or_default();
    let source = Source::ALL
        .iter()
        .position(|source| *source == event.position.source())
        .unwrap_or_default();
    let (old_tag, old) = scalar_word(event.old.as_ref());
    let (new_tag, new) = scalar_word(event.new.as_ref());
    let head = u64::from(event.key.0)
        | (u64::try_from(cause).unwrap_or_default() << CAUSE_SHIFT)
        | (u64::try_from(source).unwrap_or_default() << SOURCE_SHIFT)
        | ((old_tag as u64) << OLD_SHIFT)
        | ((new_tag as u64) << NEW_SHIFT);
    [head, event.version, event.invocation, old, new, target]
}

/// Fixed (format): the kind of a scalar an event carries, the number in the byte of its
/// mark.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ScalarTag {
    /// No value carried: none, or not one word (a rate, a vector, a text).
    None = 0,
    /// A boolean.
    Bool = 1,
    /// A signed integer.
    Signed = 2,
    /// An unsigned integer.
    Unsigned = 3,
    /// A float.
    Float = 4,
    /// The rank of a choice.
    Choice = 5,
    /// An interned name.
    Name = 6,
}

impl ScalarTag {
    /// Every tag, by its rank.
    const ALL: &[Self] = &[
        Self::None,
        Self::Bool,
        Self::Signed,
        Self::Unsigned,
        Self::Float,
        Self::Choice,
        Self::Name,
    ];

    /// The tag whose rank is `byte`, if any.
    fn of(byte: u8) -> Option<Self> {
        Self::ALL.get(usize::from(byte)).copied()
    }
}

/// The tag and the word of a scalar an event carries; `ScalarTag::None` when there is none,
/// or when it is not one word (a rate, a vector, a text).
fn scalar_word(value: Option<&SettingValue>) -> (ScalarTag, u64) {
    match value {
        Some(SettingValue::Bool(value)) => (ScalarTag::Bool, u64::from(*value)),
        Some(SettingValue::Signed(value)) => (ScalarTag::Signed, value.cast_unsigned()),
        Some(SettingValue::Unsigned(value)) => (ScalarTag::Unsigned, *value),
        Some(SettingValue::Float(value)) => (ScalarTag::Float, value.to_bits()),
        Some(SettingValue::Choice(rank)) => (ScalarTag::Choice, u64::from(*rank)),
        Some(SettingValue::Name(name)) => (ScalarTag::Name, u64::from(name.raw())),
        _ => (ScalarTag::None, 0),
    }
}

/// The scalar of `tag` and `word`.
fn scalar_of(tag: ScalarTag, word: u64) -> Option<SettingValue> {
    match tag {
        ScalarTag::Bool => Some(SettingValue::Bool(word != 0)),
        ScalarTag::Signed => Some(SettingValue::Signed(word.cast_signed())),
        ScalarTag::Unsigned => Some(SettingValue::Unsigned(word)),
        ScalarTag::Float => Some(SettingValue::Float(f64::from_bits(word))),
        ScalarTag::Choice => u16::try_from(word).ok().map(SettingValue::Choice),
        ScalarTag::Name => u32::try_from(word)
            .ok()
            .and_then(t3dd_collections::NameId::from_raw)
            .map(SettingValue::Name),
        ScalarTag::None => None,
    }
}

/// Fixed (format): what a value waiting for its reload did, the number `setting.pending.changed`
/// carries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PendingState {
    /// It began to wait for its target.
    Waiting = 0,
    /// The wait ended: its target reloaded, or a new value brought back the one that runs.
    Ended = 1,
}

/// The words of `setting.pending.changed`: the setting, the state, the moment its value waits
/// for, and the world, output or profile that waits (`EventTarget::word`, 0 for the common
/// value). An end by a reload is said once per value, with its context, as every other end.
pub(crate) fn pending_words(
    (key, place): (SettingKey, u64),
    state: PendingState,
    target: ReloadTarget,
) -> Words {
    [
        u64::from(key.0),
        state as u64,
        WaitMoment::of(target) as u64,
        0,
        place,
        0,
    ]
}

/// Fixed (format): the moment a value waits for, the number `setting.pending.changed` carries:
/// the resource named is read again by the command that lists the waits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WaitMoment {
    /// A resource is loaded again.
    Resource = 0,
    /// The scene is loaded again.
    Scene = 1,
    /// The module is loaded again.
    Module = 2,
    /// The program restarts.
    Program = 3,
}

impl WaitMoment {
    /// Every moment, by the rank its word carries.
    pub const ALL: &[Self] = &[Self::Resource, Self::Scene, Self::Module, Self::Program];

    /// The moment of `target`.
    fn of(target: ReloadTarget) -> Self {
        match target {
            ReloadTarget::Resource(_) => Self::Resource,
            ReloadTarget::Scene => Self::Scene,
            ReloadTarget::Module => Self::Module,
            ReloadTarget::Host => Self::Program,
        }
    }
}

/// `setting.pending.changed`, read back from its words.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PendingChangedEvent {
    /// The setting.
    pub key: SettingKey,
    /// Whether the wait ended (`false`: it began).
    pub ended: bool,
    /// The moment the value waits for.
    pub moment: WaitMoment,
    /// The world, output or profile that waits; `None` for the common value.
    pub target: Option<EventTarget>,
}

impl PendingChangedEvent {
    /// The event of `words`; `None` for words of another topic.
    pub fn from_words(words: &[u64]) -> Option<Self> {
        let [key, state, moment, _, place, _] = *words else {
            return None;
        };
        Some(Self {
            key: SettingKey(u32::try_from(key).ok()?),
            ended: match state {
                0 => false,
                1 => true,
                _ => return None,
            },
            moment: *WaitMoment::ALL.get(usize::try_from(moment).ok()?)?,
            target: EventTarget::of_word(place),
        })
    }
}

/// The words of `setting.file.changed`: the source of the file, the first eight bytes of the
/// hash of its content, the count of settings whose entry changed.
pub(crate) fn file_words(
    layer: FileLayer,
    content: Option<[u8; CONTENT_HEAD_BYTES]>,
    changed: u32,
) -> Words {
    let source = Source::ALL
        .iter()
        .position(|source| *source == source_of(layer))
        .unwrap_or_default();
    [
        u64::try_from(source).unwrap_or_default(),
        content.map_or(0, u64::from_le_bytes),
        u64::from(changed),
        0,
        0,
        0,
    ]
}

/// The words of `setting.fact.changed`: the facts applied and those that wait to settle.
pub(crate) fn fact_words(applied: u32, waiting: u32) -> Words {
    [u64::from(applied), u64::from(waiting), 0, 0, 0, 0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_the_words_of_an_event_are_fixed() {
        // A format: the numbers an event carries never move, and each table of decoding
        // finds a variant at its number.
        let targets = [
            TargetKind::Common,
            TargetKind::Track,
            TargetKind::Output,
            TargetKind::User,
        ];
        assert_eq!(targets.map(|kind| kind as u8), [0, 1, 2, 3]);
        let tags = [
            ScalarTag::None,
            ScalarTag::Bool,
            ScalarTag::Signed,
            ScalarTag::Unsigned,
            ScalarTag::Float,
            ScalarTag::Choice,
            ScalarTag::Name,
        ];
        assert_eq!(tags.map(|tag| tag as u8), [0, 1, 2, 3, 4, 5, 6]);
        let moments = [
            WaitMoment::Resource,
            WaitMoment::Scene,
            WaitMoment::Module,
            WaitMoment::Program,
        ];
        assert_eq!(moments.map(|moment| moment as u8), [0, 1, 2, 3]);
        for (rank, kind) in TargetKind::ALL.iter().enumerate() {
            assert_eq!(*kind as usize, rank);
        }
        for (rank, tag) in ScalarTag::ALL.iter().enumerate() {
            assert_eq!(*tag as usize, rank);
        }
        for (rank, moment) in WaitMoment::ALL.iter().enumerate() {
            assert_eq!(*moment as usize, rank);
        }
    }

    /// Each of the seven sources goes and comes back through the words of `setting.changed`, and
    /// the word of `setting.file.changed` names the source of each layer by its rank in
    /// `Source::ALL` (`docs/design/reglages.md`, amendment 26, point 2). Fault seen failing: a
    /// rank coded on the former table of six.
    #[test]
    fn events_carry_each_of_the_seven_sources() {
        assert_eq!(Source::ALL.len(), 7);
        for &source in Source::ALL {
            let position = match source {
                Source::Declared => crate::registry::types::Position::Default { derived: false },
                other => crate::registry::types::Position::direct(other, false),
            };
            let event = SettingChanged {
                key: SettingKey(3),
                target: None,
                position,
                cause: Cause::File,
                version: 1,
                invocation: 0,
                old: None,
                new: None,
            };
            let words = setting_changed_words(&event, 0);
            let read = SettingChangedEvent::from_words(&words).map(|event| event.source);
            assert_eq!(read, Some(source));
        }
        for layer in [
            FileLayer::AllProjects,
            FileLayer::Project,
            FileLayer::User,
            FileLayer::Session,
        ] {
            let words = file_words(layer, None, 1);
            let named = usize::try_from(words[0])
                .ok()
                .and_then(|rank| Source::ALL.get(rank));
            assert_eq!(named, Some(&source_of(layer)));
        }
    }

    #[test]
    fn an_unknown_mark_loses_its_value_only() {
        // A mark of a scalar no table knows (a newer engine's): the event stays, without that
        // value.
        let event = SettingChanged {
            key: SettingKey(7),
            target: None,
            position: crate::registry::types::Position::direct(Source::Session, false),
            cause: Cause::Write,
            version: 3,
            invocation: 9,
            old: Some(SettingValue::Bool(false)),
            new: Some(SettingValue::Bool(true)),
        };
        let mut words = setting_changed_words(&event, 0);
        let unknown = u64::try_from(ScalarTag::ALL.len()).unwrap_or(u64::MAX);
        words[0] = (words[0] & !(BYTE << OLD_SHIFT)) | (unknown << OLD_SHIFT);
        let Some(read) = SettingChangedEvent::from_words(&words) else {
            panic!("the event stays");
        };
        assert_eq!(
            (read.key, read.version, read.invocation),
            (SettingKey(7), 3, 9)
        );
        assert_eq!(read.old, None);
        assert_eq!(read.new, Some(SettingValue::Bool(true)));
    }
}
