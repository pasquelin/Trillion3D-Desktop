//! The settings `link.*` (docs/design/commandes.md §9.4): declared here, by the derivation of
//! `t3dd_settings`, each default and each bound written once, in the attributes of its field.
//! The module inscribes the set; the endpoint reads its values when it opens. While it serves,
//! the values that take effect without a restart reach its loop through atomic words, written
//! by the module when the set changes; the others wait for the module to start again.

use std::path::PathBuf;

use t3dd_base::{GIB, KIB, MIB};
use t3dd_command::settings::PATH_SETTING_MAX_BYTES;
use t3dd_command::{Effect, Grants};
use t3dd_reflect::{Reflect, Reflected as _, value_as};
use t3dd_settings::fact_names::USER_RUNTIME_DIR;
use t3dd_settings::{
    CombinationError, FactView, SettingChoice, SettingList, SettingSetValue, SettingType,
    SettingValue, Settings, choice_value,
};

/// Fixed (format): the folder of the engine under the folder of run of the user (§3.9.1).
pub const ENGINE_SUBDIR: &str = "t3dd";

/// Setting bound (link.socket_dir): the cell of a path of `t3dd_command`, in the width of a
/// length.
pub const PATH_BYTES_MOST: u32 = {
    assert!(PATH_SETTING_MAX_BYTES <= u32::MAX as usize);
    PATH_SETTING_MAX_BYTES as u32
};

/// Setting bound (link.max_connections): the most connections served at once; the loop of the
/// endpoint takes its room of events for them once, whatever is set after.
pub const CONNECTIONS_MOST: u32 = 64;

/// Setting bound (link.socket_buffer_bytes): the least size asked of the system, 0 aside (0
/// keeps the buffers of the system).
pub const SOCKET_BUFFER_LEAST: u64 = 4 * KIB;

/// Setting bound (link.socket_buffer_bytes): the most size asked of the system.
pub const SOCKET_BUFFER_MOST: u64 = 64 * MIB;

/// Setting bound (link.max_message_bytes): the least bound of a message; the most bound of
/// `link.greeting_max_bytes` too, so that a greeting never passes the bound of a message and no
/// combination is to check.
pub const MESSAGE_BYTES_LEAST: u64 = 64 * KIB;

/// Setting bound (link.max_message_bytes): the most bound of a message.
pub const MESSAGE_BYTES_MOST: u64 = GIB;

/// The way to the host a connection takes (`link.local_transport`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "link.local_transport_choice")]
pub enum LocalTransport {
    /// The socket of the Unix domain where the system offers one, the loopback of TCP when it
    /// is missing or its creation fails, said in the journal.
    UnixThenTcp,
    /// The socket of the Unix domain alone: without it the module refuses to start
    /// (`link.local_transport_unavailable`).
    Unix,
    /// The loopback of TCP alone, with the token.
    Tcp,
}

/// A scope a connection out of a terminal may be granted (`link.grants`): a class of effect,
/// or `admin`; never `approve` (§3.9.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "link.granted_scope")]
pub enum LinkScope {
    /// The class `observe`.
    Observe,
    /// The class `control`.
    Control,
    /// The class `edit`.
    Edit,
    /// The class `persist`.
    Persist,
    /// The class `destroy`.
    Destroy,
    /// The class `external`.
    External,
    /// The scope `admin`.
    Admin,
}

/// A scope a connection of a terminal may be granted (`link.terminal_grants`): a class of
/// effect, `admin`, or `approve` (a person at the keyboard, presumed).
#[derive(Clone, Copy, Debug, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "link.terminal_scope")]
pub enum TerminalScope {
    /// The class `observe`.
    Observe,
    /// The class `control`.
    Control,
    /// The class `edit`.
    Edit,
    /// The class `persist`.
    Persist,
    /// The class `destroy`.
    Destroy,
    /// The class `external`.
    External,
    /// The scope `admin`.
    Admin,
    /// The scope `approve`.
    Approve,
}

/// A class of effect that waits for a person (`link.confirm_classes`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "link.confirmed_class")]
pub enum LinkClass {
    /// The class `observe`.
    Observe,
    /// The class `control`.
    Control,
    /// The class `edit`.
    Edit,
    /// The class `persist`.
    Persist,
    /// The class `destroy`.
    Destroy,
    /// The class `external`.
    External,
}

impl LinkClass {
    /// The class of effect.
    pub const fn effect(self) -> Effect {
        match self {
            Self::Observe => Effect::Observe,
            Self::Control => Effect::Control,
            Self::Edit => Effect::Edit,
            Self::Persist => Effect::Persist,
            Self::Destroy => Effect::Destroy,
            Self::External => Effect::External,
        }
    }
}

impl LinkScope {
    /// The scope as a terminal holds it: the same, `approve` never among them.
    const fn as_terminal(self) -> TerminalScope {
        match self {
            Self::Observe => TerminalScope::Observe,
            Self::Control => TerminalScope::Control,
            Self::Edit => TerminalScope::Edit,
            Self::Persist => TerminalScope::Persist,
            Self::Destroy => TerminalScope::Destroy,
            Self::External => TerminalScope::External,
            Self::Admin => TerminalScope::Admin,
        }
    }
}

impl TerminalScope {
    /// The scope added to `grants`.
    const fn add_to(self, grants: Grants) -> Grants {
        match self {
            Self::Observe => grants.grant(Effect::Observe),
            Self::Control => grants.grant(Effect::Control),
            Self::Edit => grants.grant(Effect::Edit),
            Self::Persist => grants.grant(Effect::Persist),
            Self::Destroy => grants.grant(Effect::Destroy),
            Self::External => grants.grant(Effect::External),
            Self::Admin => grants.grant_admin(),
            Self::Approve => grants.grant_approve(),
        }
    }
}

/// The count of the choices of a list, in 32 bits, from the list of its choices.
const fn choices(count: usize) -> u32 {
    assert!(count <= u32::MAX as usize);
    count as u32
}

/// The most scopes `link.grants` holds: one of each of its choices.
const LINK_SCOPE_CHOICES: u32 = choices(LinkScope::TYPE_DESC.variants.len());
/// The most scopes `link.terminal_grants` holds: one of each of its choices.
const TERMINAL_SCOPE_CHOICES: u32 = choices(TerminalScope::TYPE_DESC.variants.len());
/// The most classes `link.confirm_classes` holds: one of each of its choices.
const LINK_CLASS_CHOICES: u32 = choices(LinkClass::TYPE_DESC.variants.len());

/// Fixed (structure): the bits of one list of scopes in the word of the scopes, each choice
/// at the rank of its declaration; every list holds in them.
const LIST_BITS: u32 = 8;
/// Fixed (structure): the first bit of `link.grants` in the word of the scopes.
const GRANTS_AT: u32 = 0;
/// Fixed (structure): the first bit of `link.terminal_grants` in the word of the scopes.
const TERMINAL_GRANTS_AT: u32 = GRANTS_AT + LIST_BITS;
/// Fixed (structure): the first bit of `link.confirm_classes` in the word of the scopes.
const CONFIRM_CLASSES_AT: u32 = TERMINAL_GRANTS_AT + LIST_BITS;

const _: () = assert!(
    LINK_SCOPE_CHOICES <= LIST_BITS
        && TERMINAL_SCOPE_CHOICES <= LIST_BITS
        && LINK_CLASS_CHOICES <= LIST_BITS
        && CONFIRM_CLASSES_AT + LIST_BITS <= u64::BITS
);

/// The three sets of scopes of a connection — `link.grants`, `link.terminal_grants`,
/// `link.confirm_classes` — in one word, each choice its bit by the rank of its declaration
/// from the first bit of its list: what one atomic word carries from the settings to the loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScopeWord(u64);

impl ScopeWord {
    /// The word of the scopes of `settings`: a walk of its three lists, nothing copied.
    pub(crate) fn of(settings: &LinkSettings) -> Self {
        Self(
            list_bits(settings.grants.values(), GRANTS_AT)
                | list_bits(settings.terminal_grants.values(), TERMINAL_GRANTS_AT)
                | list_bits(settings.confirm_classes.values(), CONFIRM_CLASSES_AT),
        )
    }

    /// The word whose bits are `bits`.
    pub(crate) const fn from_bits(bits: u64) -> Self {
        Self(bits)
    }

    /// Its bits.
    pub(crate) const fn bits(self) -> u64 {
        self.0
    }

    /// The scopes of a connection: those of a terminal when `terminal`, the others otherwise;
    /// the classes confirmed that are not granted wait for a person. `approve` comes only with
    /// a terminal.
    pub(crate) fn grants(self, terminal: bool) -> Grants {
        let mut grants = Grants::NONE;
        for class in self.choices::<LinkClass>(CONFIRM_CLASSES_AT) {
            grants = grants.under_confirmation(class.effect());
        }
        if terminal {
            for scope in self.choices::<TerminalScope>(TERMINAL_GRANTS_AT) {
                grants = scope.add_to(grants);
            }
        } else {
            for scope in self.choices::<LinkScope>(GRANTS_AT) {
                grants = scope.as_terminal().add_to(grants);
            }
        }
        grants
    }

    /// The choices of the list whose first bit is `first`.
    fn choices<T: SettingType>(self, first: u32) -> impl Iterator<Item = T> {
        (0..LIST_BITS)
            .filter(move |rank| (self.0 >> (first + rank)) & 1 == 1)
            .filter_map(|rank| T::from_value(&choice_value(usize::try_from(rank).ok()?)).ok())
    }
}

/// The bits of a list of choices whose first bit is `first`.
fn list_bits(values: &[SettingValue], first: u32) -> u64 {
    values.iter().fold(0, |bits, value| match value {
        SettingValue::Choice(rank) if u32::from(*rank) < LIST_BITS => {
            bits | (1 << (first + u32::from(*rank)))
        }
        _ => bits,
    })
}

/// `link.socket_buffer_bytes`, as a refusal of the check of the set names it.
const SOCKET_BUFFER_SETTING: &[&str] = &["link.socket_buffer_bytes"];

/// Why a size of buffer between 1 byte and the least is refused.
const SOCKET_BUFFER_HOLE: &str =
    "0 keeps the buffers of the system; any other size is at least the least the setting admits";

/// `link.socket_dir`: `t3dd/` under the folder of run of the user; empty where the system
/// gives none (the module then takes its fallback, §3.9.1).
fn socket_dir(view: &FactView<'_>) -> SettingValue {
    let path = view
        .text(USER_RUNTIME_DIR)
        .map(|run| PathBuf::from(run).join(ENGINE_SUBDIR))
        .and_then(|path| path.to_str().map(str::to_owned))
        .unwrap_or_default();
    SettingValue::Text(path.into_boxed_str())
}

/// The check of the set (REG-6): a size of buffer is 0, or at least the least.
pub(crate) fn buffers_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let Some(settings) = value_as::<LinkSettings>(set) else {
        return Ok(());
    };
    if settings.socket_buffer_bytes != 0 && settings.socket_buffer_bytes < SOCKET_BUFFER_LEAST {
        return Err(CombinationError {
            settings: SOCKET_BUFFER_SETTING,
            reason: SOCKET_BUFFER_HOLE,
        });
    }
    Ok(())
}

/// The settings `link.*`: where the endpoint listens, how many connections it serves, the
/// bounds of what it reads and holds, and the scopes of a connection.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "link.settings", version = 1, default)]
#[settings(domain = "link", group = none, check = buffers_valid)]
pub struct LinkSettings {
    /// The private folder of the socket, the announcement and the token; empty: the fallback
    /// of the system (§3.9.1).
    #[reflect(length(0..=PATH_BYTES_MOST))]
    #[setting(default = derived(socket_dir, reads = ["os.user_runtime_dir"]),
              origin = "fact: os.user_runtime_dir: a folder of the user alone, for the time of a session",
              sources = "user", writer = author,
              takes_effect = reload(module, reason = "the socket, the announcement and the token are made in it when the module starts"))]
    pub(crate) socket_dir: String,

    /// The way to the host: the socket of the Unix domain, the loopback of TCP in fallback.
    #[setting(default = LocalTransport::UnixThenTcp, machine = none,
              origin = "reasoning: the socket of the Unix domain where the system offers one, with the check of the peer on top of the token; the loopback of TCP with the token when it is missing",
              sources = "project, platform, user", writer = author,
              takes_effect = reload(module, reason = "the transport is chosen when the module starts"))]
    pub(crate) local_transport: LocalTransport,

    /// The connections served at once; past it, a connection is refused `busy`. Takes effect
    /// for the next connections; the open ones keep their places.
    #[reflect(range(1..=CONNECTIONS_MOST), unit = "count(connections)")]
    #[setting(default = 4, machine = none,
              origin = "reasoning: the tool t3dd, which gathers the agents, and three direct calls",
              sources = "project, user, session", writer = author)]
    pub(crate) max_connections: u32,

    /// The buffers of sending and of receiving asked for each connection; 0 keeps those of the
    /// system; bounded by the most the system allows, read when the module starts. Takes
    /// effect for the next connections; the open ones keep theirs.
    #[reflect(range(0..=SOCKET_BUFFER_MOST), unit = "bytes")]
    #[setting(default = 256 * KIB, machine = none,
              origin = "to_measure: prep-commandes-socket (b), 64 KiB measured again with 0, 64 KiB, 256 KiB and 1 MiB; four messages of 64 KiB, and a page of the catalogue in one send, where small buffers of the system cut a message of 64 KiB into pieces",
              sources = "project, platform", writer = author)]
    pub(crate) socket_buffer_bytes: u64,

    /// The longest message read or written: a longer one read is refused `limit_exceeded`
    /// without being read; a longer answer is not written, its call refused
    /// `link.answer_too_large`. Takes effect when the module starts again.
    #[reflect(range(MESSAGE_BYTES_LEAST..=MESSAGE_BYTES_MOST), unit = "bytes")]
    #[setting(default = 64 * MIB, machine = none,
              origin = "trillion3d: trillion3d-actions-et-mcp.md §6.3",
              sources = "project", writer = author,
              takes_effect = reload(module, reason = "the bound is written in the announcement every client reads when it attaches"))]
    pub(crate) max_message_bytes: u64,

    /// The keys of request a source holds, in flight or kept with their answers: calling again
    /// with one joins its call still in flight, or gives its answer kept, instead of applying
    /// again; with every place in flight, a new key is refused `busy`.
    #[reflect(range(0..=65536), unit = "count(keys)")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: the calls an agent may have to call again after a cut, with room",
              sources = "project", writer = author)]
    pub(crate) request_keys_kept: u32,

    /// Bytes the kept answers of one source may take: past it, the oldest go; an answer longer
    /// than it is kept as its refusal, which says the call was applied.
    #[reflect(range(MESSAGE_BYTES_LEAST..=MESSAGE_BYTES_MOST), unit = "bytes")]
    #[setting(default = 16 * MIB, machine = none,
              origin = "reasoning: the answers of the calls that write are the effective state after their application, of the order of a KiB; 256 keys of a page of the catalogue (64 KiB) make 16 MiB; at worst twice link.max_connections sources kept, living and gone",
              sources = "project", writer = author)]
    pub(crate) request_keys_bytes: u64,

    /// How long a client may leave an answer unread before its connection is cut, so that it
    /// holds no other.
    #[reflect(range(10..=60000), unit = "ms")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: a local client that reads no answer for a second is stuck; a duration of a client, not a budget of computing",
              sources = "project, user", writer = author)]
    pub(crate) write_timeout_ms: u32,

    /// How long a new connection may stay without a valid greeting before it is closed. Takes
    /// effect for the next connections; the open ones keep theirs.
    #[reflect(range(10..=60000), unit = "ms")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: a local client reads the announcement and the token before it connects, then greets at once (a round trip under a millisecond at the median, 2.27 ms at the 99th percentile on saturated cores, prep-commandes-socket); a second covers a loaded machine with a wide margin, and bounds to a second the time a place stays taken without the token",
              sources = "project, user, session", writer = author)]
    pub(crate) greeting_timeout_ms: u32,

    /// Largest first message a connection may send before it greeted.
    #[reflect(range(256..=MESSAGE_BYTES_LEAST), unit = "bytes")]
    #[setting(default = 4 * KIB, machine = none,
              origin = "reasoning: a greeting carries the name of the wire, the token as text (64 characters), the name of the client and two small fields, under a KiB; four times that; the high bound never passes the low bound of link.max_message_bytes, so that no combination is to check",
              sources = "project", writer = author)]
    pub(crate) greeting_max_bytes: u64,

    /// The scopes granted to a connection out of a terminal: the classes of effect and
    /// `admin`, never `approve`. Takes effect for the next connections, or at their next
    /// greeting; the open ones keep theirs.
    #[setting(default = SettingList::of(&[LinkScope::Observe, LinkScope::Control,
                                          LinkScope::Edit, LinkScope::Persist]),
              machine = none,
              origin = "reasoning: what an agent may do without a person (§3.9.2); what is destroyed or leaves the machine waits for one",
              sources = "user, session", writer = author, admin)]
    #[reflect(length(0..=LINK_SCOPE_CHOICES))]
    pub(crate) grants: SettingList<LinkScope>,

    /// The scopes granted to a connection of a terminal: a person at the keyboard, presumed.
    /// Takes effect for the next connections, or at their next greeting; the open ones keep
    /// theirs.
    #[setting(default = SettingList::of(&[TerminalScope::Observe, TerminalScope::Control,
                                          TerminalScope::Edit, TerminalScope::Persist,
                                          TerminalScope::Admin, TerminalScope::Approve]),
              machine = none,
              origin = "reasoning: a person at the keyboard, presumed; the limit is the one the model of threats says (§3.9.2)",
              sources = "user", writer = author, admin)]
    #[reflect(length(0..=TERMINAL_SCOPE_CHOICES))]
    pub(crate) terminal_grants: SettingList<TerminalScope>,

    /// The classes of effect that wait for a person; a class both granted and confirmed is
    /// granted. Takes effect for the next connections, or at their next greeting; the open
    /// ones keep theirs.
    #[setting(default = SettingList::of(&[LinkClass::Destroy, LinkClass::External]),
              machine = none,
              origin = "reasoning: what cannot be undone or leaves the machine waits for a person",
              sources = "user, session", writer = author, admin)]
    #[reflect(length(0..=LINK_CLASS_CHOICES))]
    pub(crate) confirm_classes: SettingList<LinkClass>,
}

impl LinkSettings {
    /// The private folder; `None` when the setting is empty.
    pub fn socket_dir(&self) -> Option<PathBuf> {
        (!self.socket_dir.is_empty()).then(|| PathBuf::from(&self.socket_dir))
    }

    /// The way to the host.
    pub fn local_transport(&self) -> LocalTransport {
        self.local_transport
    }

    /// The connections served at once.
    pub fn max_connections(&self) -> u32 {
        self.max_connections
    }

    /// The buffers asked of the system; 0 keeps its own.
    pub fn socket_buffer_bytes(&self) -> u64 {
        self.socket_buffer_bytes
    }

    /// The longest message read or written.
    pub fn max_message_bytes(&self) -> u64 {
        self.max_message_bytes
    }

    /// The keys of request a connection keeps.
    pub fn request_keys_kept(&self) -> u32 {
        self.request_keys_kept
    }

    /// The bytes the answers kept under the keys of one source may take.
    pub fn request_keys_bytes(&self) -> u64 {
        self.request_keys_bytes
    }

    /// How long an answer may stay unread before the connection is cut.
    pub fn write_timeout_ms(&self) -> u32 {
        self.write_timeout_ms
    }

    /// How long a new connection may stay without a valid greeting.
    pub fn greeting_timeout_ms(&self) -> u32 {
        self.greeting_timeout_ms
    }

    /// The longest first message read before a connection greeted.
    pub fn greeting_max_bytes(&self) -> u64 {
        self.greeting_max_bytes
    }

    /// The scopes of a connection: those of a terminal when `terminal`, the others otherwise;
    /// the classes of `link.confirm_classes` that are not granted wait for a person. `approve`
    /// comes only with a terminal, by `link.terminal_grants`.
    pub fn grants_of(&self, terminal: bool) -> Grants {
        ScopeWord::of(self).grants(terminal)
    }
}
