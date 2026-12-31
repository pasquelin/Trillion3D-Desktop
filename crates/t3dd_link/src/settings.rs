//! The settings `link.*` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/013-commandes-reglages.md §9.4): declared here, by the derivation of
//! `t3dd_settings`, each default and each bound written once, in the attributes of its field.
//! The module inscribes the set; the endpoint reads its values when it opens. While it serves,
//! the values that take effect without a restart reach its loop through atomic words, written
//! by the module when the set changes; the others wait for the module to start again.

use std::path::PathBuf;

use t3dd_base::{GIB, KIB, MIB};
use t3dd_command::{Effect, Grants};
use t3dd_reflect::{Reflect, Reflected as _, value_as};
use t3dd_settings::fact_names::USER_RUNTIME_DIR;
use t3dd_settings::{
    CombinationError, FactView, SettingChoice, SettingList, SettingSetValue, SettingType,
    SettingValue, Settings,
};

// The bound of `link.socket_dir`, the cell of a path of `t3dd_command` in the width of a
// length, written there once; given here to the tool `t3dd`, which declares its own paths.
pub use t3dd_command::settings::PATH_BYTES_MOST;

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

/// When a client of the link keeps the program at a normal priority (`link.keep_awake`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "link.keep_awake_choice")]
pub enum KeepAwake {
    /// Never: the system decides alone; a program out of sight may answer late.
    Never,
    /// While a client greets, or waits for an answer.
    DuringCalls,
    /// While a client is connected, between two calls too.
    WhileConnected,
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

/// The choice of rank `rank` of `link.grants` or `link.terminal_grants` added to `grants`: the
/// class of effect of that rank, then `admin`, then `approve` (the terminal's alone).
const fn add_rank(grants: Grants, rank: usize) -> Grants {
    match Effect::from_rank(rank) {
        Some(effect) => grants.grant(effect),
        None if rank == Effect::ALL.len() => grants.grant_admin(),
        None => grants.grant_approve(),
    }
}

// The choices of the three lists are the classes of effect, rank by rank, then `admin`, then
// `approve`: the class of a choice is read by its rank in `Effect::ALL`, the one list of them.
const _: () = assert!(
    Effect::choices_are(LinkClass::TYPE_DESC.variants, &[])
        && Effect::choices_are(LinkScope::TYPE_DESC.variants, &["admin"])
        && Effect::choices_are(TerminalScope::TYPE_DESC.variants, &["admin", "approve"])
);

/// The most scopes `link.grants` holds: one of each of its choices.
const LINK_SCOPE_CHOICES: u32 = t3dd_base::exact_u32_of_usize(LinkScope::TYPE_DESC.variants.len());
/// The most scopes `link.terminal_grants` holds: one of each of its choices.
const TERMINAL_SCOPE_CHOICES: u32 =
    t3dd_base::exact_u32_of_usize(TerminalScope::TYPE_DESC.variants.len());
/// The most classes `link.confirm_classes` holds: one of each of its choices.
const LINK_CLASS_CHOICES: u32 = t3dd_base::exact_u32_of_usize(LinkClass::TYPE_DESC.variants.len());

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
        // The choices of `link.confirm_classes` are the classes of effect, rank by rank.
        for effect in self
            .ranks(CONFIRM_CLASSES_AT, LINK_CLASS_CHOICES)
            .filter_map(Effect::from_rank)
        {
            grants = grants.under_confirmation(effect);
        }
        let (first, count) = if terminal {
            (TERMINAL_GRANTS_AT, TERMINAL_SCOPE_CHOICES)
        } else {
            (GRANTS_AT, LINK_SCOPE_CHOICES)
        };
        for rank in self.ranks(first, count) {
            grants = add_rank(grants, rank);
        }
        grants
    }

    /// The ranks set among the first `count` bits of the list whose first bit is `first`.
    fn ranks(self, first: u32, count: u32) -> impl Iterator<Item = usize> {
        (0..count)
            .filter(move |rank| (self.0 >> (first + rank)) & 1 == 1)
            .filter_map(|rank| usize::try_from(rank).ok())
    }
}

/// The ranks of the choices of `list`.
fn ranks<T: SettingType>(list: &SettingList<T>) -> impl Iterator<Item = usize> + '_ {
    list.iter().filter_map(|choice| match choice.to_value() {
        SettingValue::Choice(rank) => Some(usize::from(rank)),
        _ => None,
    })
}

/// The list of the choices of `T` whose rank `takes` admits.
fn listed<T: SettingType>(takes: impl Fn(usize) -> bool) -> SettingList<T> {
    let taken: Vec<T> = (0..LIST_BITS)
        .filter_map(|rank| u16::try_from(rank).ok())
        .filter(|rank| takes(usize::from(*rank)))
        .filter_map(|rank| T::from_value(&SettingValue::Choice(rank)).ok())
        .collect();
    SettingList::of(&taken)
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
const SOCKET_BUFFER_SETTING: &[&str] = &[LinkSettings::SOCKET_BUFFER_BYTES_NAME];

/// Why a size of buffer between 1 byte and the least is refused.
const SOCKET_BUFFER_HOLE: &str =
    "0 keeps the buffers of the system; any other size is at least the least the setting admits";

/// `link.socket_dir`: `t3dd/` under the folder of run of the user; empty where the system
/// gives none (the module then takes its fallback, §3.9.1).
fn socket_dir(view: &FactView<'_>) -> SettingValue {
    view.folder_under(USER_RUNTIME_DIR, t3dd_user_folders::ENGINE_USER_FOLDER)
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
    #[setting(default = derived(socket_dir, reads = [USER_RUNTIME_DIR]),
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
    /// `command.answer_too_large`. Takes effect when the module starts again.
    #[reflect(range(MESSAGE_BYTES_LEAST..=MESSAGE_BYTES_MOST), unit = "bytes")]
    #[setting(default = 64 * MIB, machine = none,
              origin = "trillion3d: the actions and MCP, reported in docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md",
              sources = "project", writer = author,
              takes_effect = reload(module, reason = "the bound is written in the announcement every client reads when it attaches"))]
    pub(crate) max_message_bytes: u64,

    /// How long a client may leave an answer unread before its connection is cut, so that it
    /// holds no other.
    #[reflect(range(10..=60000), unit = "ms")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: a local client that reads no answer for a second is stuck; a duration of a client, not a budget of computing",
              sources = "project, user", writer = author)]
    pub(crate) write_timeout_ms: u32,

    /// How long a new connection may stay without a valid greeting before it is closed, and how long
    /// a client gone has to come back before its source leaves the tracks it played on. Takes effect
    /// for the next connections, the open ones keep theirs; the time to come back follows at once.
    #[reflect(range(10..=60000), unit = "ms")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: a local client reads the announcement and the token before it connects, then greets at once (a round trip under a millisecond at the median, 2.27 ms at the 99th percentile on saturated cores, prep-commandes-socket); a second covers a loaded machine with a wide margin, and bounds to a second the time a place stays taken without the token",
              sources = "project, user, session", writer = author)]
    pub(crate) greeting_timeout_ms: u32,

    /// When a client keeps the program at a normal priority though none of its windows is in sight.
    /// macOS alone puts such a program to rest. A program without a client is always left to rest.
    #[setting(default = KeepAwake::DuringCalls, machine = none,
              origin = "reasoning: a program is driven the same with its window covered; between two calls it costs what a covered program costs",
              sources = "project, platform, user, session", writer = author)]
    pub(crate) keep_awake: KeepAwake,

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

    /// These settings, their private folder `dir`.
    #[must_use]
    pub fn with_socket_dir(self, dir: String) -> Self {
        Self {
            socket_dir: dir,
            ..self
        }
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

    /// How long an answer may stay unread before the connection is cut.
    pub fn write_timeout_ms(&self) -> u32 {
        self.write_timeout_ms
    }

    /// How long a new connection may stay without a valid greeting.
    pub fn greeting_timeout_ms(&self) -> u32 {
        self.greeting_timeout_ms
    }

    /// When a client keeps the program at a normal priority.
    pub fn keep_awake(&self) -> KeepAwake {
        self.keep_awake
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

    /// These settings, a connection out of a terminal allowed no more than `limit` allows
    /// (`Grants::within`): what a host started in place of another opens with, so that a scope a
    /// person took back from the agents meanwhile stays taken back.
    #[must_use]
    pub fn agents_within(self, limit: Grants) -> Self {
        let own = self.grants_of(false);
        let both = own.within(limit);
        if both == own {
            return self;
        }
        Self {
            grants: listed(|rank| match Effect::from_rank(rank) {
                Some(effect) => both.grants(effect),
                None => rank == Effect::ALL.len() && both.admin(),
            }),
            // One list for every connection: a class granted here still waits for a person there.
            confirm_classes: listed(|rank| {
                Effect::from_rank(rank).is_some_and(|effect| {
                    both.confirms(effect)
                        || (both.grants(effect)
                            && ranks(&self.confirm_classes).any(|at| at == rank))
                })
            }),
            ..self
        }
    }

    /// The settings that say what a connection out of a terminal is allowed, each with its value as
    /// a command writes it (`setting.set`).
    pub fn agents_said(&self) -> Vec<(&'static str, String)> {
        let word = |rank| Effect::from_rank(rank).map_or(Grants::ADMIN_SCOPE, Effect::as_str);
        let granted: Vec<_> = ranks(&self.grants).map(word).collect();
        let confirmed: Vec<_> = ranks(&self.confirm_classes).map(word).collect();
        vec![
            (Self::GRANTS_NAME, format!("{granted:?}")),
            (Self::CONFIRM_CLASSES_NAME, format!("{confirmed:?}")),
        ]
    }
}
