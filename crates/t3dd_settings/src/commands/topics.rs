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

/// Where, in the first word of `setting.changed`, the cause and the source lie, and the marks
/// of the values carried: a layout of the words, not a choice.
const CAUSE_SHIFT: u32 = 32;
const SOURCE_SHIFT: u32 = 40;
const OLD_SHIFT: u32 = 48;
const NEW_SHIFT: u32 = 56;
/// One byte.
const BYTE: u64 = 0xff;

/// Where, in the last word of `setting.changed`, the kind of the target lies; below it, the
/// number of a world or the head of the hash of a name.
const TARGET_SHIFT: u32 = 56;
/// The bytes of the head of the hash of a name a target word carries: the bytes below the
/// kind of the target (`TARGET_SHIFT` bits).
const NAME_HEAD_BYTES: usize = (TARGET_SHIFT / 8) as usize;

/// The bytes of the head of the hash of a content `setting.file.changed` carries: one word.
pub(crate) const CONTENT_HEAD_BYTES: usize = size_of::<u64>();

/// The bits below the kind of the target.
const TARGET_BITS: u64 = (1 << TARGET_SHIFT) - 1;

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

    /// The word of the target; 0 for a common value.
    pub(crate) fn word(target: Option<Self>) -> u64 {
        match target {
            None => 0,
            Some(Self::Track(track)) => (1 << TARGET_SHIFT) | u64::from(track.to_raw()),
            Some(Self::Output(head)) => (2 << TARGET_SHIFT) | (head & TARGET_BITS),
            Some(Self::User(head)) => (3 << TARGET_SHIFT) | (head & TARGET_BITS),
        }
    }

    /// The target of `word`.
    fn of_word(word: u64) -> Option<Self> {
        let below = word & TARGET_BITS;
        match word >> TARGET_SHIFT {
            1 => u16::try_from(below)
                .ok()
                .map(|raw| Self::Track(TrackId::from_raw(raw))),
            2 => Some(Self::Output(below)),
            3 => Some(Self::User(below)),
            _ => None,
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
            old: scalar_of(byte(OLD_SHIFT), old),
            new: scalar_of(byte(NEW_SHIFT), new),
        })
    }
}

/// The causes, by the rank their word carries.
const CAUSES: [Cause; 6] = [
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
        | (u64::from(old_tag) << OLD_SHIFT)
        | (u64::from(new_tag) << NEW_SHIFT);
    [head, event.version, event.invocation, old, new, target]
}

/// The tag and the word of a scalar an event carries; tag 0 when there is none, or when it is
/// not one word (a rate, a vector, a text).
fn scalar_word(value: Option<&SettingValue>) -> (u8, u64) {
    match value {
        Some(SettingValue::Bool(value)) => (1, u64::from(*value)),
        Some(SettingValue::Signed(value)) => (2, value.cast_unsigned()),
        Some(SettingValue::Unsigned(value)) => (3, *value),
        Some(SettingValue::Float(value)) => (4, value.to_bits()),
        Some(SettingValue::Choice(rank)) => (5, u64::from(*rank)),
        Some(SettingValue::Name(name)) => (6, u64::from(name.raw())),
        _ => (0, 0),
    }
}

/// The scalar of `tag` and `word`.
fn scalar_of(tag: u8, word: u64) -> Option<SettingValue> {
    match tag {
        1 => Some(SettingValue::Bool(word != 0)),
        2 => Some(SettingValue::Signed(word.cast_signed())),
        3 => Some(SettingValue::Unsigned(word)),
        4 => Some(SettingValue::Float(f64::from_bits(word))),
        5 => u16::try_from(word).ok().map(SettingValue::Choice),
        6 => u32::try_from(word)
            .ok()
            .and_then(t3dd_collections::NameId::from_raw)
            .map(SettingValue::Name),
        _ => None,
    }
}

/// What a value waiting for its reload did, in `setting.pending.changed`.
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

/// The moment a value waits for, as `setting.pending.changed` says it: the resource named is
/// read again by the command that lists the waits.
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
            moment: match moment {
                0 => WaitMoment::Resource,
                1 => WaitMoment::Scene,
                2 => WaitMoment::Module,
                3 => WaitMoment::Program,
                _ => return None,
            },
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

/// The source a file of `layer` gives its values to.
fn source_of(layer: FileLayer) -> Source {
    match layer {
        FileLayer::Project | FileLayer::EngineProfiles | FileLayer::ProjectProfiles => {
            Source::Project
        }
        FileLayer::Platform(_) => Source::Platform,
        FileLayer::User | FileLayer::UserProfile(_) => Source::User,
        FileLayer::Scene(_) => Source::Scene,
        FileLayer::Session => Source::Session,
    }
}

/// The words of `setting.fact.changed`: the facts applied and those that wait to settle.
pub(crate) fn fact_words(applied: u32, waiting: u32) -> Words {
    [u64::from(applied), u64::from(waiting), 0, 0, 0, 0]
}
