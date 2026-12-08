//! The settings `mcp.*` (docs/design/commandes.md §9.4, amendment 32 points 14 to 16): declared
//! here, by the derivation of `t3dd_settings`, each default and each bound written once, in the
//! attributes of its field (reglages.md, amendment 19, point 8). The host that serves MCP — the
//! tool `t3dd`, or a host that is never a game — inscribes the set and hands its values to the
//! server; code without a registry sets them through the `with_*` methods, which refuse a value
//! out of the bounds of the declaration, naming them.

use t3dd_base::{KIB, MIB};
use t3dd_command::grammar::check_command_name;
use t3dd_command::{
    CALL_BY_NAME, COMMAND_DESCRIBE, COMMAND_LIST, COMMAND_SEARCH, EVENT_READ, Effect, Grants,
    JOB_WAIT, SESSION_INFO,
};
use t3dd_reflect::{
    Admitted, FieldDesc, LengthRange, NumericRange, Reflect, Reflected, VariantDesc, value_as,
};
use t3dd_settings::{
    CombinationError, SettingChoice, SettingList, SettingRef, SettingSetValue, SettingValue,
    Settings,
};

/// A scope a connection of MCP may be granted (`mcp.grants`): a class of effect, or `admin`;
/// never `approve`, which a connection of MCP never holds (§3.9.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "mcp.granted_scope")]
pub enum GrantedScope {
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

impl GrantedScope {
    /// The scope of the class `effect`.
    pub const fn of(effect: Effect) -> Self {
        match effect {
            Effect::Observe => Self::Observe,
            Effect::Control => Self::Control,
            Effect::Edit => Self::Edit,
            Effect::Persist => Self::Persist,
            Effect::Destroy => Self::Destroy,
            Effect::External => Self::External,
        }
    }

    /// The class of effect of the scope; `None` for `admin`.
    pub const fn effect(self) -> Option<Effect> {
        match self {
            Self::Observe => Some(Effect::Observe),
            Self::Control => Some(Effect::Control),
            Self::Edit => Some(Effect::Edit),
            Self::Persist => Some(Effect::Persist),
            Self::Destroy => Some(Effect::Destroy),
            Self::External => Some(Effect::External),
            Self::Admin => None,
        }
    }
}

/// A class of effect that waits for a person (`mcp.confirm_classes`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "mcp.confirmed_class")]
pub enum ConfirmedClass {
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

impl ConfirmedClass {
    /// The class `effect`.
    pub const fn of(effect: Effect) -> Self {
        match effect {
            Effect::Observe => Self::Observe,
            Effect::Control => Self::Control,
            Effect::Edit => Self::Edit,
            Effect::Persist => Self::Persist,
            Effect::Destroy => Self::Destroy,
            Effect::External => Self::External,
        }
    }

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

/// Which tools `tools/list` gives (`mcp.exposure`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "mcp.exposure_choice")]
pub enum Exposure {
    /// The pinned list (`mcp.pinned`) and the three meta-tools (`command.search`,
    /// `command.describe`, `command.call`), listed even when the pinned list does not name
    /// them, each once: an initial call of a few KiB whatever the catalogue.
    Search,
    /// The pinned list and the native tools of the domains chosen (`mcp.domains`).
    Domains,
    /// The whole catalogue as native tools, by pages.
    All,
}

/// What the text block of a result copies (`mcp.text_mirror`), for a client that does not
/// read `structuredContent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "mcp.text_mirror_choice")]
pub enum TextMirror {
    /// The whole envelope, as JSON; each text that comes from data between the bounds
    /// `«untrusted:…»`.
    Json,
    /// One line: the command, its status, and its error's code and message when it failed.
    Summary,
    /// No text block.
    None,
}

/// A name of a list refused for its form: its place in the list, from 0, and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedName {
    /// Its place in the list, from 0.
    pub at: usize,
    /// Its text.
    pub name: String,
}

/// What the pages of `tools/list` and `resources/list` hold of the settings that change while a
/// session stays open (`McpSettings::pages_in_session`): two settings that differ only in what
/// changes in a session, and give the same, make the same pages.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PagesInSession {
    list_ttl_ms: u64,
    /// What makes the list itself: another value makes another list.
    pub(crate) listing: Listing,
}

/// What the list of tools, and its cut into pages, hold of the settings that change while a
/// session stays open: `mcp.exposure`, `mcp.pinned`, `mcp.domains`, `mcp.list_page_size`
/// (amendment 33 point 12 (b)).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Listing {
    exposure: Exposure,
    pinned: SettingList<String>,
    domains: SettingList<String>,
    list_page_size: u32,
}

impl PagesInSession {
    /// Whether these are what `settings` hold, nothing copied.
    pub(crate) fn are_of(&self, settings: &McpSettings) -> bool {
        self.list_ttl_ms == settings.list_ttl_ms && self.listing.is_of(settings)
    }

    /// Whether the list of resources these page is the one `other` pages (the same size of a
    /// page), and whether its pages are the same bytes (the same freshness too).
    pub(crate) fn resources_as(&self, other: &Self) -> (bool, bool) {
        let list = self.listing.list_page_size == other.listing.list_page_size;
        (list, list && self.list_ttl_ms == other.list_ttl_ms)
    }
}

impl Listing {
    /// Whether this is the list `settings` make, nothing copied.
    pub(crate) fn is_of(&self, settings: &McpSettings) -> bool {
        self.exposure == settings.exposure
            && self.pinned == settings.pinned
            && self.domains == settings.domains
            && self.list_page_size == settings.list_page_size
    }
}

/// A value of a setting outside what its declaration admits: a number out of its range, a
/// list longer than its length, a name outside its form.
#[derive(Clone, Debug, PartialEq)]
pub struct OutOfBounds {
    /// The name of the setting.
    pub setting: &'static str,
    /// What the declaration admits.
    pub admitted: Admitted,
    /// The name of the list refused for its form, when one is.
    pub refused: Option<RefusedName>,
}

impl std::fmt::Display for OutOfBounds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} is out of its bounds", self.setting)?;
        match self.admitted {
            Admitted::Range(NumericRange::Signed { min, max }) => write!(f, ": {min}..={max}"),
            Admitted::Range(NumericRange::Unsigned { min, max }) => write!(f, ": {min}..={max}"),
            Admitted::Range(NumericRange::Float { min, max }) => write!(f, ": {min}..={max}"),
            Admitted::Length(LengthRange { min, max }) => write!(f, ": {min}..={max} items"),
            Admitted::Form(form) | Admitted::Pattern(form) => write!(f, ": {form}"),
            Admitted::Kind(kind) => write!(f, ": {}", kind.label()),
            Admitted::Nothing => Ok(()),
        }?;
        match &self.refused {
            Some(RefusedName { at, name }) => write!(f, "; refused: `{name}`, at {at}"),
            None => Ok(()),
        }
    }
}

impl std::error::Error for OutOfBounds {}

/// Fixed (structure): the threads of blocking the executor that serves MCP on `rmcp` holds
/// besides one per call served at once, one for each of the four tasks of the server that
/// block: the reading of the standard input, the writing on the standard output, the reading of
/// the catalogue with the `job.cancel` and the calls whose wait is set to zero (amendment 30,
/// point 10), and the read that watches the topics of the open subscriptions (amendment 32
/// point 18).
const FIXED_BLOCKING_THREADS: usize = 4;

/// Fixed (structure): the threads of the group of calls of the plan B besides one per call
/// served at once: one, for what holds no place (a call whose waits were made waits of 0, a
/// cancellation).
const PLACELESS_THREADS: usize = 1;

/// Fixed (structure): the threads that watch the events of the subscriptions of a connection:
/// one, which makes their one read at a time (amendment 32 point 18, amendment 37 point 4 (b)).
const WATCH_THREADS: usize = 1;

/// The count of `variants`, in 32 bits, counted one by one so that no conversion cuts it: a list
/// past what 32 bits count stops the build.
const fn count_of(variants: &[VariantDesc]) -> u32 {
    let mut count: u32 = 0;
    let mut rank = 0;
    while rank < variants.len() {
        count = match count.checked_add(1) {
            Some(count) => count,
            None => panic!("more choices than 32 bits count"),
        };
        rank += 1;
    }
    count
}

/// The most scopes `mcp.grants` holds: one of each of its choices, counted from the list of its
/// choices.
const GRANTED_SCOPE_CHOICES: u32 = count_of(GrantedScope::TYPE_DESC.variants);

/// The most classes `mcp.confirm_classes` holds: one of each of its choices, counted from the
/// list of its choices.
const CONFIRMED_CLASS_CHOICES: u32 = count_of(ConfirmedClass::TYPE_DESC.variants);

/// The name of `setting`, as its declaration gives it: the rank of a field of the set is its
/// place among the settings of the declaration.
pub(crate) const fn name_of(setting: SettingRef) -> &'static str {
    setting.set.settings[setting.field.index()].name
}

/// `mcp.pinned`, as a refusal of the check of the set names it.
const PINNED_SETTING: &[&str] = &[name_of(McpSettings::PINNED)];

/// `mcp.domains`, as a refusal of the check of the set names it.
const DOMAINS_SETTING: &[&str] = &[name_of(McpSettings::DOMAINS)];

/// The meta-tools of the mode `search`, always listed in that mode: what reaches the rest of the
/// catalogue (§3.12.2, amendment 32 point 22).
pub(crate) const META_TOOLS: &[&str] = &[COMMAND_SEARCH, COMMAND_DESCRIBE, CALL_BY_NAME];

/// Bytes in a kibibyte, the unit of the foundation in the 32 bits of `mcp.pipe_bytes`. It fits
/// 32 bits: the assertion makes the cast exact, at compile time.
const KIB_U32: u32 = {
    assert!(KIB <= u32::MAX as u64);
    KIB as u32
};

/// The default of `mcp.pinned`: the reads that orient an agent around the meta-tools of the
/// mode `search`, in this order.
fn default_pinned() -> SettingList<String> {
    let names: Vec<String> = [SESSION_INFO, COMMAND_LIST]
        .iter()
        .chain(META_TOOLS)
        .chain(&[EVENT_READ, JOB_WAIT])
        .map(|name| (*name).to_owned())
        .collect();
    SettingList::of(&names)
}

/// The form of a name of `mcp.pinned`, said by its refusals.
const PINNED_FORM: &str = "the name of a command: `domain.verb`, segments of `[a-z][a-z0-9_]*` \
joined by dots, its last segment a verb of the closed list, within the segments and the length \
the grammar of the names bounds (docs/design/commandes.md §9.3)";

/// The form of a name of `mcp.domains`, said by its refusals.
const DOMAIN_FORM: &str = "a domain: the first segment of the name of a command, \
`[a-z][a-z0-9_]*`";

/// Whether `name` is a name of `mcp.pinned`: the name of a command.
fn pinned_name(name: &str) -> bool {
    check_command_name(name).is_ok()
}

/// Whether `name` is a name of `mcp.domains`: one segment of a name.
fn domain_name(name: &str) -> bool {
    t3dd_base::is_name_segment(name)
}

/// The check of the set (REG-6): each name of `mcp.pinned` and `mcp.domains` follows the
/// grammar of the names.
fn names_follow_the_grammar(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let Some(settings) = value_as::<McpSettings>(set) else {
        return Ok(());
    };
    if !settings.pinned().all(pinned_name) {
        return Err(CombinationError {
            settings: PINNED_SETTING,
            reason: PINNED_FORM,
        });
    }
    if !settings.domains().all(domain_name) {
        return Err(CombinationError {
            settings: DOMAINS_SETTING,
            reason: DOMAIN_FORM,
        });
    }
    Ok(())
}

/// The settings `mcp.*`: what a connection of MCP may do, which tools it sees, and the bounds of
/// what the server reads and holds.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "mcp.settings", version = 1, default)]
#[settings(domain = "mcp", group = none, check = names_follow_the_grammar)]
pub struct McpSettings {
    /// The scopes granted to a connection of MCP: the classes of effect and `admin`, never
    /// `approve`.
    #[setting(default = SettingList::of(&[GrantedScope::Observe]), machine = none,
              origin = "reasoning: a connection of MCP is an agent of AI, read-only by default (DEC-210, DEC-216); what changes something goes through mcp.confirm_classes",
              sources = "user, session", writer = author, admin,
              takes_effect = reload(host, reason = "the scopes of a connection are set when it opens: the gate applies those of its source, which the host gives once, and the list says those"))]
    #[reflect(length(0..=GRANTED_SCOPE_CHOICES))]
    grants: SettingList<GrantedScope>,

    /// The classes of effect that wait for a person; a class both granted and confirmed is
    /// granted.
    #[setting(default = SettingList::of(&[ConfirmedClass::Control, ConfirmedClass::Edit,
                                          ConfirmedClass::Persist, ConfirmedClass::Destroy,
                                          ConfirmedClass::External]),
              machine = none,
              origin = "reasoning: each change an agent of AI asks is confirmed by a person (DEC-210); a person who wants an autonomous agent takes classes out here, or launches the host with --grant",
              sources = "user, session", writer = author, admin,
              takes_effect = reload(host, reason = "the scopes of a connection are set when it opens: the gate applies those of its source, which the host gives once, and the list says those"))]
    #[reflect(length(0..=CONFIRMED_CLASS_CHOICES))]
    confirm_classes: SettingList<ConfirmedClass>,

    /// Which tools `tools/list` gives: the meta-tools and the pinned list, the native tools of
    /// chosen domains too, or the whole catalogue.
    #[setting(default = Exposure::Search, machine = none,
              origin = "reasoning: an initial call bounded whatever the catalogue (§3.12.2)",
              sources = "project, user", writer = author,
              takes_effect = next_boundary)]
    exposure: Exposure,

    /// The tools always listed, by their names in the catalogue.
    #[setting(default = default_pinned(), machine = none,
              origin = "reasoning: the meta-tools of the mode search and the reads that orient an agent (§3.12.2); bounded, since the list is sent whole with each tools/list, and past that the mode search loses its point",
              sources = "project, user", writer = author,
              takes_effect = next_boundary)]
    #[reflect(length(0..=256))]
    pinned: SettingList<String>,

    /// The domains of the catalogue whose commands are native tools in the mode `domains`.
    #[setting(default = SettingList::new(), machine = none,
              origin = "reasoning: the default mode, search, needs none; bounded, since a domain is the first segment of the name of a command and the catalogue holds about thirty",
              sources = "project, user", writer = author,
              takes_effect = next_boundary)]
    #[reflect(length(0..=64))]
    domains: SettingList<String>,

    /// The tools of a page of `tools/list`.
    #[reflect(range(1..=1000), unit = "count(tools)")]
    #[setting(default = 100, machine = none,
              origin = "reasoning: the page of command.list_limit, about 160 KiB of schemas, an answer that does not hold the one thread of the tool",
              sources = "project, user", writer = author,
              takes_effect = next_boundary)]
    list_page_size: u32,

    /// How long a list stays fresh.
    #[reflect(range(0..=86400000), unit = "ms")]
    #[setting(default = 3_600_000, machine = none,
              origin = "reasoning: the catalogue only changes at a hot reload, which notifies",
              sources = "user", writer = author,
              takes_effect = next_boundary)]
    list_ttl_ms: u64,

    /// What the text block of a result copies, for a client that does not read
    /// `structuredContent`.
    #[setting(default = TextMirror::Json, machine = none,
              origin = "standard: MCP 2026-07-28, Structured Content",
              sources = "user", writer = author,
              takes_effect = next_boundary)]
    text_mirror: TextMirror,

    /// How long the read of the resource of a topic of events stays fresh (`ttlMs` of
    /// `resources/read`).
    #[reflect(range(0..=86400000), unit = "ms")]
    #[setting(default = 0, machine = none,
              origin = "reasoning: a page of events is not kept in a cache, the topic changes at each publication (amendment 32 point 18 (e))",
              sources = "user", writer = author,
              takes_effect = next_boundary)]
    event_read_ttl_ms: u64,

    /// The period of the read that watches the topics of the open subscriptions: how long it
    /// waits for an event in a host that holds a wait, and, after a read that brought nothing,
    /// the least time from its start to the next one, whatever the host does (amendment 37 point
    /// 2): a host that answers at once is read once a period, never in a loop. A subscription
    /// opened, or a resource read, while a read waits joins the watch at its end at the latest;
    /// no event is lost meanwhile, only told then.
    #[reflect(range(10..=60000), unit = "ms")]
    #[setting(default = 1000, machine = none,
              origin = "reasoning: one read of the host a second while nothing comes, and a subscription watched within a second of its opening when another one is watched already",
              sources = "user", writer = author,
              takes_effect = next_boundary)]
    event_watch_ms: u32,

    /// The subscriptions to the events a connection holds open at once: each
    /// `subscriptions/listen`, and those of `resources/subscribe` together as one. One more is
    /// refused (`command.limit_exceeded`).
    #[reflect(range(1..=256), unit = "count(subscriptions)")]
    #[setting(default = 16, machine = none,
              origin = "reasoning: an agent follows a few streams at once, one per task; each is an entry of the server and one read watches them all, bounded so that a client never grows the table without end",
              sources = "user", writer = author,
              takes_effect = next_boundary)]
    open_subscriptions: u32,

    /// The resources one subscription names: the URIs of a `subscriptions/listen`, or those of
    /// `resources/subscribe` together. More are refused (`command.limit_exceeded`).
    #[reflect(range(1..=4096), unit = "count(resources)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: every topic of a project in one subscription, the fifteen of the foundation and those its modules add; each costs one flag and one number, bounded so that a request never grows the table without end",
              sources = "user", writer = author,
              takes_effect = next_boundary)]
    subscription_uris: u32,

    /// The jobs a connection follows: the calls that launched a job, which a
    /// `notifications/cancelled` cancels. One more forgets the oldest followed job, without
    /// cancelling it, and counts it.
    #[reflect(range(1..=4096), unit = "count(jobs)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: an agent follows a few jobs at once; the oldest is forgotten, never cancelled (amendment 26, point 4)",
              sources = "project, user, session", writer = author,
              takes_effect = reload(host, reason = "the server reads it when it starts"))]
    followed_jobs: u32,

    /// The calls of tools served at once, out of the reading loop; past this many, a call that
    /// waits is served with no wait and any other call waits for its place.
    #[reflect(range(1..=256), unit = "count(calls)")]
    #[setting(default = 16, machine = none,
              origin = "reasoning: a small group of threads, never one per call (amendment 28, point 3)",
              sources = "project, user, session", writer = author,
              takes_effect = reload(host, reason = "the places of the calls are made when the server starts"))]
    concurrent_calls: u32,

    /// The longest message read, its line break not counted: a longer line or body is refused
    /// (`-32600`) without being read whole, on both servers.
    #[reflect(range(65536..=1073741824), unit = "bytes")]
    #[setting(default = 64 * MIB, machine = none,
              origin = "reasoning: the longest message a client of an agent sends, both transports included",
              sources = "project, user, session", writer = author,
              takes_effect = reload(host, reason = "the server reads it when it starts"))]
    max_message_bytes: u64,

    /// The bytes the pipe between `rmcp` and the reader of its answers holds before a writer
    /// waits: it only paces the copy of a line from one side to the other, messages are whole
    /// lines either way.
    #[reflect(range(4096..=16777216), unit = "bytes")]
    #[setting(default = 64 * KIB_U32, machine = none,
              origin = "reasoning: a size of reserve that paces the copy of a line, never a choice of what is served (amendment 28, point 7)",
              sources = "project, user, session", writer = author,
              takes_effect = reload(host, reason = "the pipe is made when the server starts"))]
    pipe_bytes: u32,

    /// The messages waiting for the one writer of the output under `rmcp`: it only paces the
    /// reader of the answers of `rmcp`, which never loses one.
    #[reflect(range(1..=4096), unit = "count(lines)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: a size of reserve that paces the reader of the answers, never a choice of what is served (amendment 28, point 7)",
              sources = "project, user, session", writer = author,
              takes_effect = reload(host, reason = "the queue of the output is made when the server starts"))]
    pending_lines: u32,

    /// The keys of request the connection of a host that serves MCP itself holds, in flight or
    /// kept with their answers: calling again with one joins its call still in flight, or gives
    /// its answer kept, instead of applying again; with every place in flight, a new key is
    /// refused `busy`. At 0, no key is held.
    #[reflect(range(0..=65536), unit = "count(keys)")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: the calls an agent may have to call again after a wait that ran out, with room; as link.request_keys_kept",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the table of the keys of the connection is sized when its gate is made"))]
    request_keys_kept: u32,

    /// Bytes the kept answers of the connection of a host that serves MCP itself may take: past
    /// it, the oldest go; an answer longer than it is kept as its refusal, which says the call
    /// was applied.
    #[reflect(range(65536..=1073741824), unit = "bytes")]
    #[setting(default = 16 * MIB, machine = none,
              origin = "reasoning: the answers of the calls that write are the effective state after their application, of the order of a KiB; 256 keys of a page of the catalogue (64 KiB) make 16 MiB; one source per gate; as link.request_keys_bytes",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the table of the keys of the connection is sized when its gate is made"))]
    request_keys_bytes: u64,
}

/// The name of `setting` and the description of its field, as its declaration gives them.
fn declared(setting: SettingRef) -> (&'static str, Option<&'static FieldDesc>) {
    let decl = setting.decl();
    let field = decl
        .and_then(|decl| decl.path.first())
        .and_then(|rank| usize::try_from(*rank).ok())
        .and_then(|rank| McpSettings::TYPE_DESC.fields.get(rank));
    (
        decl.map_or(McpSettings::DECL.domain, |decl| decl.name),
        field,
    )
}

/// `value` when it is within the range the declaration of `setting` gives; refused with it
/// otherwise.
fn within(setting: SettingRef, value: u64) -> Result<u64, OutOfBounds> {
    let (name, field) = declared(setting);
    match field.and_then(|field| field.range) {
        Some(range) if range.contains_unsigned(value) => Ok(value),
        range => Err(OutOfBounds {
            setting: name,
            admitted: range.map_or(Admitted::Nothing, Admitted::Range),
            refused: None,
        }),
    }
}

/// `names` as the list of `setting` when the declaration admits its length and each name has
/// the form `fits` checks; refused with the length or with `form` otherwise.
fn listed(
    setting: SettingRef,
    names: &[String],
    fits: fn(&str) -> bool,
    form: &'static str,
) -> Result<SettingList<String>, OutOfBounds> {
    let (name, field) = declared(setting);
    let count = t3dd_base::noise::saturated_u32(names.len());
    match field.and_then(|field| field.length) {
        Some(length) if (length.min..=length.max).contains(&count) => {}
        length => {
            return Err(OutOfBounds {
                setting: name,
                admitted: length.map_or(Admitted::Nothing, Admitted::Length),
                refused: None,
            });
        }
    }
    match names.iter().position(|name| !fits(name)) {
        None => Ok(SettingList::of(names)),
        Some(at) => Err(OutOfBounds {
            setting: name,
            admitted: Admitted::Form(form),
            refused: Some(RefusedName {
                at,
                name: names[at].clone(),
            }),
        }),
    }
}

/// The names of the list `list`, in its order, without a copy.
fn names_of(list: &SettingList<String>) -> impl Iterator<Item = &str> + '_ {
    list.values().iter().filter_map(SettingValue::as_text)
}

/// `items` in their order, each kept once.
fn each_once<T: PartialEq>(items: impl Iterator<Item = T>) -> Vec<T> {
    let mut kept = Vec::new();
    for item in items {
        if !kept.contains(&item) {
            kept.push(item);
        }
    }
    kept
}

/// `within` for a setting held in 32 bits: its bounds hold it there.
fn within_u32(setting: SettingRef, value: u32) -> Result<u32, OutOfBounds> {
    within(setting, u64::from(value)).map(|_| value)
}

impl McpSettings {
    /// `mcp.grants` and `mcp.confirm_classes`: the classes granted, `admin`, and the classes
    /// that wait for a person. `approve` is never given to MCP. A class given twice is kept
    /// once: each list holds at most one of each of its choices, within the length its
    /// declaration admits.
    pub fn with_grants(mut self, granted: &[Effect], admin: bool, confirmed: &[Effect]) -> Self {
        let scopes = each_once(
            granted
                .iter()
                .map(|effect| GrantedScope::of(*effect))
                .chain(admin.then_some(GrantedScope::Admin)),
        );
        let classes = each_once(confirmed.iter().map(|effect| ConfirmedClass::of(*effect)));
        self.grants = SettingList::of(&scopes);
        self.confirm_classes = SettingList::of(&classes);
        self
    }

    /// `mcp.exposure`.
    pub fn with_exposure(mut self, exposure: Exposure) -> Self {
        self.exposure = exposure;
        self
    }

    /// `mcp.pinned`, refused longer than its declaration admits or with a name that is not
    /// the name of a command.
    pub fn with_pinned(mut self, pinned: &[String]) -> Result<Self, OutOfBounds> {
        self.pinned = listed(Self::PINNED, pinned, pinned_name, PINNED_FORM)?;
        Ok(self)
    }

    /// `mcp.domains`, refused longer than its declaration admits or with a name that is not a
    /// domain.
    pub fn with_domains(mut self, domains: &[String]) -> Result<Self, OutOfBounds> {
        self.domains = listed(Self::DOMAINS, domains, domain_name, DOMAIN_FORM)?;
        Ok(self)
    }

    /// `mcp.list_page_size`, refused out of the bounds of its declaration.
    pub fn with_list_page_size(mut self, size: u32) -> Result<Self, OutOfBounds> {
        self.list_page_size = within_u32(Self::LIST_PAGE_SIZE, size)?;
        Ok(self)
    }

    /// `mcp.list_ttl_ms`, refused out of the bounds of its declaration.
    pub fn with_list_ttl_ms(mut self, ttl_ms: u64) -> Result<Self, OutOfBounds> {
        self.list_ttl_ms = within(Self::LIST_TTL_MS, ttl_ms)?;
        Ok(self)
    }

    /// `mcp.followed_jobs`, refused out of the bounds of its declaration.
    pub fn with_followed_jobs(mut self, jobs: u32) -> Result<Self, OutOfBounds> {
        self.followed_jobs = within_u32(Self::FOLLOWED_JOBS, jobs)?;
        Ok(self)
    }

    /// `mcp.followed_jobs`.
    pub fn followed_jobs(&self) -> u32 {
        self.followed_jobs
    }

    /// `mcp.concurrent_calls`, refused out of the bounds of its declaration.
    pub fn with_concurrent_calls(mut self, calls: u32) -> Result<Self, OutOfBounds> {
        self.concurrent_calls = within_u32(Self::CONCURRENT_CALLS, calls)?;
        Ok(self)
    }

    /// `mcp.concurrent_calls`.
    pub fn concurrent_calls(&self) -> u32 {
        self.concurrent_calls
    }

    /// The threads of blocking of the executor that serves MCP on `rmcp` (amendment 30, point
    /// 10): one per call served at once (`mcp.concurrent_calls`), one for the reading of the
    /// standard input, one for its writing on the standard output, one for the reading of the
    /// catalogue and the `job.cancel`, one for the read that watches the events of the
    /// subscriptions. The tool builds its executor `current_thread` with this many
    /// (`max_blocking_threads`), as the tests do.
    pub fn blocking_threads(&self) -> usize {
        usize::try_from(self.concurrent_calls)
            .unwrap_or(usize::MAX)
            .saturating_add(FIXED_BLOCKING_THREADS)
    }

    /// The threads of the group of calls of the plan B (amendment 33 points 5 and 8): one per
    /// call served at once (`mcp.concurrent_calls`), and one for what holds no place (a call
    /// whose waits were made waits of 0, a cancellation), so that it never waits behind a long
    /// wait.
    pub(crate) fn group_threads(&self) -> usize {
        usize::try_from(self.concurrent_calls)
            .unwrap_or(usize::MAX)
            .saturating_add(PLACELESS_THREADS)
    }

    /// The threads that call the host at once: those of the group of calls of the plan B
    /// (`McpSettings::group_threads`), and the one that watches the events of the
    /// subscriptions (amendment 32 point 18), which may wait in the host as long as
    /// `mcp.event_watch_ms`. Named once: the places of the table of the answers of `GateHost`.
    pub fn call_threads(&self) -> usize {
        self.group_threads().saturating_add(WATCH_THREADS)
    }

    /// `mcp.max_message_bytes`, refused out of the bounds of its declaration.
    pub fn with_max_message_bytes(mut self, bytes: u64) -> Result<Self, OutOfBounds> {
        self.max_message_bytes = within(Self::MAX_MESSAGE_BYTES, bytes)?;
        Ok(self)
    }

    /// `mcp.max_message_bytes`.
    pub fn max_message_bytes(&self) -> u64 {
        self.max_message_bytes
    }

    /// `mcp.pipe_bytes`, refused out of the bounds of its declaration.
    pub fn with_pipe_bytes(mut self, bytes: u32) -> Result<Self, OutOfBounds> {
        self.pipe_bytes = within_u32(Self::PIPE_BYTES, bytes)?;
        Ok(self)
    }

    /// `mcp.pipe_bytes`.
    pub fn pipe_bytes(&self) -> u32 {
        self.pipe_bytes
    }

    /// `mcp.pending_lines`, refused out of the bounds of its declaration.
    pub fn with_pending_lines(mut self, lines: u32) -> Result<Self, OutOfBounds> {
        self.pending_lines = within_u32(Self::PENDING_LINES, lines)?;
        Ok(self)
    }

    /// `mcp.pending_lines`.
    pub fn pending_lines(&self) -> u32 {
        self.pending_lines
    }

    /// `mcp.request_keys_kept`: the places of the table of the keys of request of the
    /// connection of [`crate::GateHost`].
    pub(crate) fn request_keys_kept(&self) -> u32 {
        self.request_keys_kept
    }

    /// `mcp.request_keys_bytes`: the bytes the answers kept under those keys may take.
    pub(crate) fn request_keys_bytes(&self) -> u64 {
        self.request_keys_bytes
    }

    /// `mcp.text_mirror`.
    pub fn with_text_mirror(mut self, mirror: TextMirror) -> Self {
        self.text_mirror = mirror;
        self
    }

    /// The scopes a connection of MCP asks the host for: those of `mcp.grants`, and the
    /// classes of `mcp.confirm_classes` under confirmation; a class both granted and confirmed
    /// is granted, and `approve` is never given.
    pub fn grants(&self) -> Grants {
        let mut grants = Grants::NONE;
        for class in self.confirm_classes.iter() {
            grants = grants.under_confirmation(class.effect());
        }
        for scope in self.grants.iter() {
            grants = match scope.effect() {
                Some(effect) => grants.grant(effect),
                None => grants.grant_admin(),
            };
        }
        grants.without_approve()
    }

    /// `mcp.exposure`.
    pub fn exposure(&self) -> Exposure {
        self.exposure
    }

    /// `mcp.pinned`, in its order.
    pub fn pinned(&self) -> impl Iterator<Item = &str> + '_ {
        names_of(&self.pinned)
    }

    /// `mcp.domains`, in its order.
    pub fn domains(&self) -> impl Iterator<Item = &str> + '_ {
        names_of(&self.domains)
    }

    /// `mcp.list_page_size`.
    pub fn list_page_size(&self) -> u32 {
        self.list_page_size
    }

    /// `mcp.list_ttl_ms`.
    pub fn list_ttl_ms(&self) -> u64 {
        self.list_ttl_ms
    }

    /// `mcp.text_mirror`.
    pub fn text_mirror(&self) -> TextMirror {
        self.text_mirror
    }

    /// `mcp.event_read_ttl_ms`, refused out of the bounds of its declaration.
    pub fn with_event_read_ttl_ms(mut self, ttl_ms: u64) -> Result<Self, OutOfBounds> {
        self.event_read_ttl_ms = within(Self::EVENT_READ_TTL_MS, ttl_ms)?;
        Ok(self)
    }

    /// `mcp.event_read_ttl_ms`.
    pub fn event_read_ttl_ms(&self) -> u64 {
        self.event_read_ttl_ms
    }

    /// `mcp.event_watch_ms`, refused out of the bounds of its declaration.
    pub fn with_event_watch_ms(mut self, wait_ms: u32) -> Result<Self, OutOfBounds> {
        self.event_watch_ms = within_u32(Self::EVENT_WATCH_MS, wait_ms)?;
        Ok(self)
    }

    /// `mcp.event_watch_ms`.
    pub fn event_watch_ms(&self) -> u32 {
        self.event_watch_ms
    }

    /// `mcp.open_subscriptions`, refused out of the bounds of its declaration.
    pub fn with_open_subscriptions(mut self, count: u32) -> Result<Self, OutOfBounds> {
        self.open_subscriptions = within_u32(Self::OPEN_SUBSCRIPTIONS, count)?;
        Ok(self)
    }

    /// `mcp.open_subscriptions`.
    pub fn open_subscriptions(&self) -> u32 {
        self.open_subscriptions
    }

    /// `mcp.subscription_uris`, refused out of the bounds of its declaration.
    pub fn with_subscription_uris(mut self, count: u32) -> Result<Self, OutOfBounds> {
        self.subscription_uris = within_u32(Self::SUBSCRIPTION_URIS, count)?;
        Ok(self)
    }

    /// `mcp.subscription_uris`.
    pub fn subscription_uris(&self) -> u32 {
        self.subscription_uris
    }

    /// What the pages of `tools/list` and `resources/list` hold of the settings that change
    /// while a session stays open ([`McpSettings::with_changed_in_session`]): the one place
    /// that knows it. Of two settings that differ only in what changes in a session, pages made
    /// under one are those of the other when both give the same.
    pub(crate) fn pages_in_session(&self) -> PagesInSession {
        PagesInSession {
            list_ttl_ms: self.list_ttl_ms,
            listing: Listing {
                exposure: self.exposure,
                pinned: self.pinned.clone(),
                domains: self.domains.clone(),
                list_page_size: self.list_page_size,
            },
        }
    }

    /// The settings that change while a session stays open (`McpServer::apply_settings`),
    /// declared to take effect at the next lot of the host (when it publishes them), taken
    /// from `newer`: the list of tools (`mcp.exposure`, `mcp.pinned`, `mcp.domains`,
    /// `mcp.list_page_size`), the freshness of the lists and of a read of events
    /// (`mcp.list_ttl_ms`, `mcp.event_read_ttl_ms`), the text block of a result
    /// (`mcp.text_mirror`), the watch of the events and the bounds of the subscriptions
    /// (`mcp.event_watch_ms`, `mcp.open_subscriptions`, `mcp.subscription_uris`); every other
    /// one as these hold it, until the next launch of the host.
    pub(crate) fn with_changed_in_session(&self, newer: &McpSettings) -> McpSettings {
        McpSettings {
            exposure: newer.exposure,
            pinned: newer.pinned.clone(),
            domains: newer.domains.clone(),
            list_page_size: newer.list_page_size,
            list_ttl_ms: newer.list_ttl_ms,
            text_mirror: newer.text_mirror,
            event_read_ttl_ms: newer.event_read_ttl_ms,
            event_watch_ms: newer.event_watch_ms,
            open_subscriptions: newer.open_subscriptions,
            subscription_uris: newer.subscription_uris,
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, Nanos};
    use t3dd_settings::{
        EntryValue, Refusal, ReloadTarget, ReplyOutcome, SettingType, SettingsBatch,
        SettingsRegistry, Source, TakesEffect, VersionOut,
    };

    use super::*;

    /// A `with_*` method of a list of names.
    type WithNames = fn(McpSettings, &[String]) -> Result<McpSettings, OutOfBounds>;

    /// A `with_*` method of a number held in 32 bits.
    type WithNumber = fn(McpSettings, u32) -> Result<McpSettings, OutOfBounds>;

    /// The bounds of the setting `setting`, as its declaration gives them.
    fn bounds_of(setting: SettingRef) -> (u64, u64) {
        match declared(setting).1.and_then(|field| field.range) {
            Some(NumericRange::Unsigned { min, max }) => (min, max),
            other => panic!("the setting has unsigned bounds: {other:?}"),
        }
    }

    /// The bounds of the length of the list `setting`, as its declaration gives them.
    fn length_of(setting: SettingRef) -> LengthRange {
        match declared(setting).1.and_then(|field| field.length) {
            Some(length) => length,
            None => panic!("the list has a length"),
        }
    }

    /// A registry of a tool with the set `mcp.*`, frozen.
    fn registry() -> SettingsRegistry {
        let registry = t3dd_settings::test_support::registry_of_sets(
            HostKind::Tool,
            &[("mcp", McpSettings::DECL)],
            t3dd_settings::FactSet::new(),
            None,
        );
        registry.unwrap_or_else(|error| panic!("the registry with the set `mcp.*`: {error}"))
    }

    /// Writes `value` into `name` of `registry`, in the file of the user (a source every
    /// setting `mcp.*` admits): the refusal, if any.
    fn written(
        registry: &mut SettingsRegistry,
        name: &str,
        value: SettingValue,
    ) -> Option<Refusal> {
        let mut batch = SettingsBatch::new();
        batch.now = Nanos(0);
        batch.push(
            1,
            t3dd_settings::test_support::named_write(Source::User, name, EntryValue::Value(value)),
        );
        let mut out = VersionOut::new();
        registry.apply_batch(&mut batch, &mut out);
        match out.replies.first().map(|reply| reply.outcome.clone()) {
            Some(ReplyOutcome::Written(outcome)) => outcome.err(),
            other => panic!("a write answers a write: {other:?}"),
        }
    }

    /// A list of `count` texts `name`.
    fn texts(name: &str, count: usize) -> SettingValue {
        SettingValue::List(vec![SettingValue::Text(Box::from(name)); count].into_boxed_slice())
    }

    /// The settings `McpSettings::with_changed_in_session` takes.
    const CHANGED_IN_SESSION: [SettingRef; 10] = [
        McpSettings::EXPOSURE,
        McpSettings::PINNED,
        McpSettings::DOMAINS,
        McpSettings::LIST_PAGE_SIZE,
        McpSettings::LIST_TTL_MS,
        McpSettings::TEXT_MIRROR,
        McpSettings::EVENT_READ_TTL_MS,
        McpSettings::EVENT_WATCH_MS,
        McpSettings::OPEN_SUBSCRIPTIONS,
        McpSettings::SUBSCRIPTION_URIS,
    ];

    #[test]
    fn each_setting_takes_effect_as_the_server_reads_it() {
        let in_session: Vec<&str> = CHANGED_IN_SESSION
            .iter()
            .map(|setting| name_of(*setting))
            .collect();
        for setting in McpSettings::DECL.settings {
            let expected = if in_session.contains(&setting.name) {
                matches!(setting.takes_effect, TakesEffect::NextBoundary)
            } else {
                matches!(
                    setting.takes_effect,
                    TakesEffect::Reload {
                        target: ReloadTarget::Host,
                        ..
                    }
                )
            };
            assert!(expected, "{}: {:?}", setting.name, setting.takes_effect);
        }
        // What `with_changed_in_session` takes is what the declaration says.
        let newer = McpSettings::default()
            .with_text_mirror(TextMirror::Summary)
            .with_list_ttl_ms(1)
            .and_then(|settings| settings.with_concurrent_calls(1))
            .and_then(|settings| settings.with_open_subscriptions(1))
            .unwrap_or_default()
            .with_exposure(Exposure::All);
        let taken = McpSettings::default().with_changed_in_session(&newer);
        assert_eq!(taken.text_mirror(), TextMirror::Summary);
        assert_eq!(taken.list_ttl_ms(), 1);
        assert_eq!(taken.exposure(), Exposure::All);
        assert_eq!(taken.open_subscriptions(), 1);
        assert_eq!(
            taken.concurrent_calls(),
            McpSettings::default().concurrent_calls()
        );
    }

    #[test]
    fn the_scopes_and_classes_follow_the_classes_of_effect() {
        let choice_name = |value: SettingValue, variants: &[VariantDesc]| match value {
            SettingValue::Choice(rank) => {
                variants.get(usize::from(rank)).map(|variant| variant.name)
            }
            _ => None,
        };
        for effect in Effect::ALL {
            let scope = GrantedScope::of(effect);
            assert_eq!(scope.effect(), Some(effect));
            assert_eq!(
                choice_name(scope.to_value(), GrantedScope::TYPE_DESC.variants),
                Some(effect.as_str())
            );
            let class = ConfirmedClass::of(effect);
            assert_eq!(class.effect(), effect);
            assert_eq!(
                choice_name(class.to_value(), ConfirmedClass::TYPE_DESC.variants),
                Some(effect.as_str())
            );
        }
        assert_eq!(GrantedScope::Admin.effect(), None);
        assert_eq!(
            choice_name(
                GrantedScope::Admin.to_value(),
                GrantedScope::TYPE_DESC.variants
            ),
            Some("admin")
        );
        // Every choice is a class of effect, `admin` the one more.
        assert_eq!(
            GrantedScope::TYPE_DESC.variants.len(),
            Effect::ALL.len() + 1
        );
        assert_eq!(ConfirmedClass::TYPE_DESC.variants.len(), Effect::ALL.len());
    }

    #[test]
    fn the_lists_are_bounded() {
        let choices = |variants: &[VariantDesc]| u32::try_from(variants.len()).ok();
        assert_eq!(
            Some(length_of(McpSettings::GRANTS).max),
            choices(GrantedScope::TYPE_DESC.variants)
        );
        assert_eq!(
            Some(length_of(McpSettings::CONFIRM_CLASSES).max),
            choices(ConfirmedClass::TYPE_DESC.variants)
        );
        let mut registry = registry();
        let lists: [(SettingRef, &str, WithNames); 2] = [
            (
                McpSettings::PINNED,
                "session.info",
                McpSettings::with_pinned,
            ),
            (McpSettings::DOMAINS, "session", McpSettings::with_domains),
        ];
        for (setting, fitting, with) in lists {
            let length = length_of(setting);
            let most = usize::try_from(length.max).unwrap_or(usize::MAX);
            let (name, _) = declared(setting);
            // Without a registry: refused with the length.
            let long = vec![fitting.to_owned(); most + 1];
            let Err(refused) = with(McpSettings::default(), &long) else {
                panic!("{name}: a list past its length is refused");
            };
            assert_eq!(refused.admitted, Admitted::Length(length), "{name}");
            assert!(
                refused
                    .to_string()
                    .contains(&format!("{}..={}", length.min, length.max)),
                "{refused}"
            );
            // Through the registry: refused with the length, and the list as long as admitted
            // is taken.
            let through = written(&mut registry, name, texts(fitting, most + 1));
            assert!(
                matches!(through, Some(Refusal::ListTooLong { max }) if max == length.max),
                "{name}: {through:?}"
            );
            assert_eq!(
                written(&mut registry, name, texts(fitting, most)),
                None,
                "{name}"
            );
        }
    }

    #[test]
    fn a_name_outside_the_grammar_is_refused_with_its_form() {
        let mut registry = registry();
        let cases: [(SettingRef, &str, &str, &str, WithNames); 4] = [
            (
                McpSettings::PINNED,
                "session.info",
                "session",
                PINNED_FORM,
                McpSettings::with_pinned,
            ),
            (
                McpSettings::PINNED,
                "session.info",
                "Session.info",
                PINNED_FORM,
                McpSettings::with_pinned,
            ),
            (
                McpSettings::DOMAINS,
                "session",
                "session.info",
                DOMAIN_FORM,
                McpSettings::with_domains,
            ),
            (
                McpSettings::DOMAINS,
                "session",
                "Session",
                DOMAIN_FORM,
                McpSettings::with_domains,
            ),
        ];
        for (setting, fitting, wrong, form, with) in cases {
            let (name, _) = declared(setting);
            // The wrong name after a right one: the refusal says which, and where.
            let names = [fitting.to_owned(), wrong.to_owned()];
            let Err(refused) = with(McpSettings::default(), &names) else {
                panic!("{name}: `{wrong}` is refused");
            };
            assert_eq!(refused.admitted, Admitted::Form(form), "{name}: {wrong}");
            let at = names.iter().position(|name| name == wrong);
            assert_eq!(
                refused.refused,
                at.map(|at| RefusedName {
                    at,
                    name: wrong.to_owned(),
                }),
                "{name}: {wrong}"
            );
            assert!(
                refused.to_string().contains(&format!("`{wrong}`")),
                "{refused}"
            );
            // Refused by the judgment of its series, in its form (`docs/design/reglages.md`,
            // amendment 19, points 47 (b) and 56 (c)): its code, the line written, the setting
            // and the reason.
            let through = written(&mut registry, name, texts(wrong, 1));
            let Some(refusal @ Refusal::Judged { refused }) = &through else {
                panic!("{name}: `{wrong}` is refused by the registry: {through:?}");
            };
            assert_eq!(
                refusal.code(),
                Some(t3dd_settings::codes::INVALID_COMBINATION)
            );
            let [(path, error)] = refused.as_slice() else {
                panic!("{name}: the line written alone is refused: {refused:?}");
            };
            assert!(path.is_empty(), "{name}: a line of no file: {path}");
            assert_eq!(error.code, t3dd_settings::codes::INVALID_COMBINATION);
            let t3dd_settings::Lookup::Found { key, .. } = registry.decl_index().lookup(name)
            else {
                panic!("{name} is declared");
            };
            assert_eq!(error.key, Some(key), "{name}");
            assert_eq!(
                &*error.message,
                format!("{name}: {form}"),
                "{name}: {wrong}"
            );
        }
    }

    /// The scopes of a connection and the classes that wait for a person: an agent that wrote
    /// them would give itself rights.
    #[test]
    fn the_scope_settings_of_mcp_are_marked_admin() {
        t3dd_settings::test_support::all_marked_admin(&[
            McpSettings::GRANTS.decl(),
            McpSettings::CONFIRM_CLASSES.decl(),
        ]);
    }

    #[test]
    fn mcp_defaults_are_read_only() {
        let grants = McpSettings::default().grants();
        for effect in Effect::ALL {
            if effect == Effect::Observe {
                assert!(grants.grants(effect), "{effect:?}");
            } else {
                assert!(!grants.grants(effect), "{effect:?}");
                assert!(grants.confirms(effect), "{effect:?}");
            }
        }
        assert!(!grants.admin());
        assert!(!grants.approve());
    }

    #[test]
    fn the_set_is_declared_whole_and_freezes() {
        let decl = McpSettings::DECL;
        assert_eq!(decl.domain, "mcp");
        let names: Vec<&str> = decl.settings.iter().map(|setting| setting.name).collect();
        assert_eq!(
            names,
            [
                "mcp.grants",
                "mcp.confirm_classes",
                "mcp.exposure",
                "mcp.pinned",
                "mcp.domains",
                "mcp.list_page_size",
                "mcp.list_ttl_ms",
                "mcp.text_mirror",
                "mcp.event_read_ttl_ms",
                "mcp.event_watch_ms",
                "mcp.open_subscriptions",
                "mcp.subscription_uris",
                "mcp.followed_jobs",
                "mcp.concurrent_calls",
                "mcp.max_message_bytes",
                "mcp.pipe_bytes",
                "mcp.pending_lines",
                "mcp.request_keys_kept",
                "mcp.request_keys_bytes",
            ]
        );
        let _frozen = registry();
    }

    /// The defaults the server had before the settings were declared (the constants of
    /// amendment 26 point 7 and of amendment 28 point 7), written here as they were.
    #[test]
    fn the_defaults_are_those_before_the_declaration() {
        let settings = McpSettings::default();
        assert_eq!(
            settings.read(McpSettings::GRANTS.field),
            SettingList::of(&[GrantedScope::Observe]).to_value()
        );
        assert_eq!(
            settings.read(McpSettings::CONFIRM_CLASSES.field),
            SettingList::of(&[
                ConfirmedClass::Control,
                ConfirmedClass::Edit,
                ConfirmedClass::Persist,
                ConfirmedClass::Destroy,
                ConfirmedClass::External,
            ])
            .to_value()
        );
        assert_eq!(settings.exposure(), Exposure::Search);
        assert_eq!(
            settings.pinned().collect::<Vec<_>>(),
            [
                "session.info",
                "command.list",
                "command.search",
                "command.describe",
                "command.call",
                "event.read",
                "job.wait",
            ]
        );
        assert_eq!(settings.domains().count(), 0);
        assert_eq!(settings.list_page_size(), 100);
        assert_eq!(settings.list_ttl_ms(), 3_600_000);
        assert_eq!(settings.text_mirror(), TextMirror::Json);
        assert_eq!(settings.followed_jobs(), 64);
        assert_eq!(settings.concurrent_calls(), 16);
        assert_eq!(settings.max_message_bytes(), 64 * 1024 * 1024);
        assert_eq!(settings.pipe_bytes(), 64 * 1024);
        assert_eq!(settings.pending_lines(), 64);
        assert_eq!(settings.request_keys_kept(), 256);
        assert_eq!(settings.request_keys_bytes(), 16 * 1024 * 1024);
    }

    #[test]
    fn bounds_are_refused_with_their_range() {
        let settings = McpSettings::default();
        let (least, most) = bounds_of(McpSettings::LIST_PAGE_SIZE);
        let most_u32 = t3dd_base::noise::saturated_u32_of(most);
        let least_u32 = u32::try_from(least).unwrap_or_default();
        let refused = settings.clone().with_list_page_size(most_u32 + 1);
        let Err(refused) = refused else {
            panic!("a page above its bound is refused");
        };
        assert_eq!(refused.setting, "mcp.list_page_size");
        assert_eq!(
            refused.to_string(),
            format!("mcp.list_page_size is out of its bounds: {least}..={most}")
        );
        if let Some(below) = least_u32.checked_sub(1) {
            assert!(settings.clone().with_list_page_size(below).is_err());
        }
        assert_eq!(
            settings
                .clone()
                .with_list_page_size(most_u32)
                .map(|s| s.list_page_size()),
            Ok(most_u32)
        );
        let (_, most) = bounds_of(McpSettings::LIST_TTL_MS);
        assert!(settings.clone().with_list_ttl_ms(most + 1).is_err());
        let (_, most) = bounds_of(McpSettings::EVENT_READ_TTL_MS);
        assert!(settings.clone().with_event_read_ttl_ms(most + 1).is_err());
        assert!(settings.clone().with_event_read_ttl_ms(most).is_ok());
        let (least, most) = bounds_of(McpSettings::MAX_MESSAGE_BYTES);
        for refused in [least.checked_sub(1), most.checked_add(1)]
            .into_iter()
            .flatten()
        {
            assert!(settings.clone().with_max_message_bytes(refused).is_err());
        }
        let numbers: [(SettingRef, WithNumber); 7] = [
            (McpSettings::FOLLOWED_JOBS, McpSettings::with_followed_jobs),
            (
                McpSettings::CONCURRENT_CALLS,
                McpSettings::with_concurrent_calls,
            ),
            (McpSettings::PIPE_BYTES, McpSettings::with_pipe_bytes),
            (McpSettings::PENDING_LINES, McpSettings::with_pending_lines),
            (
                McpSettings::EVENT_WATCH_MS,
                McpSettings::with_event_watch_ms,
            ),
            (
                McpSettings::OPEN_SUBSCRIPTIONS,
                McpSettings::with_open_subscriptions,
            ),
            (
                McpSettings::SUBSCRIPTION_URIS,
                McpSettings::with_subscription_uris,
            ),
        ];
        for (setting, with) in numbers {
            let (least, most) = bounds_of(setting);
            for refused in [least.checked_sub(1), most.checked_add(1)]
                .into_iter()
                .flatten()
            {
                let Ok(value) = u32::try_from(refused) else {
                    continue;
                };
                assert!(with(settings.clone(), value).is_err(), "{value}");
            }
        }
        assert_eq!(
            settings.blocking_threads(),
            usize::try_from(settings.concurrent_calls()).unwrap_or_default()
                + FIXED_BLOCKING_THREADS
        );
    }

    #[test]
    fn a_class_given_twice_is_kept_once() {
        let once = McpSettings::default().with_grants(&[Effect::Edit], true, &[Effect::Destroy]);
        let twice = McpSettings::default().with_grants(
            &[Effect::Edit, Effect::Edit],
            true,
            &[Effect::Destroy, Effect::Destroy],
        );
        assert_eq!(twice, once);
        assert_eq!(twice.grants(), once.grants());
        // Every class twice: each list stays within the length its declaration admits.
        let every = McpSettings::default().with_grants(
            &[Effect::ALL, Effect::ALL].concat(),
            true,
            &[Effect::ALL, Effect::ALL].concat(),
        );
        for setting in [McpSettings::GRANTS, McpSettings::CONFIRM_CLASSES] {
            let SettingValue::List(items) = every.read(setting.field) else {
                panic!("a list");
            };
            let count = t3dd_base::noise::saturated_u32(items.len());
            assert_eq!(count, length_of(setting).max);
        }
    }

    #[test]
    fn granted_wins_over_confirmed_and_approve_never_given() {
        let grants = McpSettings::default()
            .with_grants(&[Effect::Edit], true, &[Effect::Edit])
            .grants();
        assert!(grants.grants(Effect::Edit));
        assert!(!grants.confirms(Effect::Edit));
        assert!(grants.admin());
        assert!(!grants.approve());
    }
}
