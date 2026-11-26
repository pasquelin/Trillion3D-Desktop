//! The settings `mcp.*` (docs/design/commandes.md §9.4, amendment 32 points 14 to 16): declared
//! here, by the derivation of `t3dd_settings`, each default and each bound written once, in the
//! attributes of its field (reglages.md, amendment 19, point 8). The host that serves MCP — the
//! tool `t3dd`, or a host that is never a game — inscribes the set and hands its values to the
//! server; code without a registry sets them through the `with_*` methods, which refuse a value
//! out of the bounds of the declaration, naming them.

use t3dd_command::{Effect, Grants};
use t3dd_reflect::{NumericRange, Reflect, Reflected};
use t3dd_settings::{SettingChoice, SettingList, SettingRef, SettingValue, Settings};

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
    /// The meta-tools (`command.search`, `command.describe`, `command.call`) and the pinned
    /// list: an initial call of a few KiB whatever the catalogue.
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

/// A value of a setting out of the bounds its declaration gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutOfBounds {
    /// The name of the setting.
    pub setting: &'static str,
    /// Its bounds, as its declaration gives them.
    pub bounds: Option<NumericRange>,
}

impl std::fmt::Display for OutOfBounds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} is out of its bounds", self.setting)?;
        match self.bounds {
            Some(NumericRange::Signed { min, max }) => write!(f, " {min}..={max}"),
            Some(NumericRange::Unsigned { min, max }) => write!(f, " {min}..={max}"),
            Some(NumericRange::Float { min, max }) => write!(f, " {min}..={max}"),
            None => Ok(()),
        }
    }
}

impl std::error::Error for OutOfBounds {}

/// Fixed (structure): the threads of blocking the executor that serves MCP on `rmcp` holds
/// besides one per call served at once, one for each of the three tasks of the server that
/// block: the reading of the standard input, the writing on the standard output, and the
/// reading of the catalogue with the `job.cancel` and the calls whose wait is set to zero
/// (amendment 30, point 10).
const FIXED_BLOCKING_THREADS: usize = 3;

/// The settings `mcp.*`: what a connection of MCP may do, which tools it sees, and the bounds of
/// what the server reads and holds.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "mcp.settings", version = 1, default)]
#[settings(domain = "mcp", group = none)]
pub struct McpSettings {
    /// The scopes granted to a connection of MCP: the classes of effect and `admin`, never
    /// `approve`.
    #[setting(default = SettingList::of(&[GrantedScope::Observe]), machine = none,
              origin = "reasoning: a connection of MCP is an agent of AI, read-only by default (DEC-210, DEC-216); what changes something goes through mcp.confirm_classes",
              sources = "user, session", writer = author)]
    grants: SettingList<GrantedScope>,

    /// The classes of effect that wait for a person; a class both granted and confirmed is
    /// granted.
    #[setting(default = SettingList::of(&[ConfirmedClass::Control, ConfirmedClass::Edit,
                                          ConfirmedClass::Persist, ConfirmedClass::Destroy,
                                          ConfirmedClass::External]),
              machine = none,
              origin = "reasoning: each change an agent of AI asks is confirmed by a person (DEC-210); a person who wants an autonomous agent takes classes out here, or launches the host with --grant",
              sources = "user, session", writer = author)]
    confirm_classes: SettingList<ConfirmedClass>,

    /// Which tools `tools/list` gives: the meta-tools and the pinned list, the native tools of
    /// chosen domains too, or the whole catalogue.
    #[setting(default = Exposure::Search, machine = none,
              origin = "reasoning: an initial call bounded whatever the catalogue (§3.12.2)",
              sources = "project, user", writer = author)]
    exposure: Exposure,

    /// The tools always listed, by their names in the catalogue.
    #[setting(default = SettingList::of(&["session.info", "command.list", "command.search",
                                          "command.describe", "command.call", "event.read",
                                          "job.wait"].map(String::from)),
              machine = none,
              origin = "reasoning: the meta-tools of the mode search and the reads that orient an agent (§3.12.2)",
              sources = "project, user", writer = author)]
    pinned: SettingList<String>,

    /// The domains of the catalogue whose commands are native tools in the mode `domains`.
    #[setting(default = SettingList::new(), machine = none,
              origin = "reasoning: the default mode, search, needs none",
              sources = "project, user", writer = author)]
    domains: SettingList<String>,

    /// The tools of a page of `tools/list`.
    #[reflect(range(1..=1000), unit = "count(tools)")]
    #[setting(default = 100, machine = none,
              origin = "reasoning: the page of command.list_limit, about 160 KiB of schemas, an answer that does not hold the one thread of the tool; prep-commandes-mcp-liste served a page of 100 tools in 25 µs at the p99 over standard input and output",
              sources = "project, user", writer = author)]
    list_page_size: u32,

    /// How long a list stays fresh.
    #[reflect(range(0..=86400000), unit = "ms")]
    #[setting(default = 3_600_000, machine = none,
              origin = "reasoning: the catalogue only changes at a hot reload, which notifies",
              sources = "user", writer = author)]
    list_ttl_ms: u64,

    /// What the text block of a result copies, for a client that does not read
    /// `structuredContent`.
    #[setting(default = TextMirror::Json, machine = none,
              origin = "standard: MCP 2026-07-28, Structured Content",
              sources = "user", writer = author)]
    text_mirror: TextMirror,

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
    #[setting(default = 64 * 1024 * 1024, machine = none,
              origin = "reasoning: the longest message a client of an agent sends, both transports included",
              sources = "project, user, session", writer = author,
              takes_effect = reload(host, reason = "the server reads it when it starts"))]
    max_message_bytes: u64,

    /// The bytes the pipe between `rmcp` and the reader of its answers holds before a writer
    /// waits: it only paces the copy of a line from one side to the other, messages are whole
    /// lines either way.
    #[reflect(range(4096..=16777216), unit = "bytes")]
    #[setting(default = 64 * 1024, machine = none,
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
}

/// `value` when it is within the bounds the declaration of `setting` gives; refused with them
/// otherwise.
fn within(setting: SettingRef, value: u64) -> Result<u64, OutOfBounds> {
    let decl = setting.decl();
    let bounds = decl
        .and_then(|decl| decl.path.first())
        .and_then(|rank| usize::try_from(*rank).ok())
        .and_then(|rank| McpSettings::TYPE_DESC.fields.get(rank))
        .and_then(|field| field.range);
    match bounds {
        Some(range) if range.contains_unsigned(value) => Ok(value),
        _ => Err(OutOfBounds {
            setting: decl.map_or(McpSettings::DECL.domain, |decl| decl.name),
            bounds,
        }),
    }
}

/// `within` for a setting held in 32 bits: its bounds hold it there.
fn within_u32(setting: SettingRef, value: u32) -> Result<u32, OutOfBounds> {
    within(setting, u64::from(value)).map(|_| value)
}

impl McpSettings {
    /// `mcp.grants` and `mcp.confirm_classes`: the classes granted, `admin`, and the classes
    /// that wait for a person. `approve` is never given to MCP.
    pub fn with_grants(mut self, granted: &[Effect], admin: bool, confirmed: &[Effect]) -> Self {
        let scopes: Vec<GrantedScope> = granted
            .iter()
            .map(|effect| GrantedScope::of(*effect))
            .chain(admin.then_some(GrantedScope::Admin))
            .collect();
        let classes: Vec<ConfirmedClass> = confirmed
            .iter()
            .map(|effect| ConfirmedClass::of(*effect))
            .collect();
        self.grants = SettingList::of(&scopes);
        self.confirm_classes = SettingList::of(&classes);
        self
    }

    /// `mcp.exposure`.
    pub fn with_exposure(mut self, exposure: Exposure) -> Self {
        self.exposure = exposure;
        self
    }

    /// `mcp.pinned`.
    pub fn with_pinned(mut self, pinned: &[String]) -> Self {
        self.pinned = SettingList::of(pinned);
        self
    }

    /// `mcp.domains`.
    pub fn with_domains(mut self, domains: &[String]) -> Self {
        self.domains = SettingList::of(domains);
        self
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
    /// catalogue and the `job.cancel`. The tool builds its executor `current_thread` with this
    /// many (`max_blocking_threads`), as the tests do.
    pub fn blocking_threads(&self) -> usize {
        usize::try_from(self.concurrent_calls)
            .unwrap_or(usize::MAX)
            .saturating_add(FIXED_BLOCKING_THREADS)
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
        self.pinned
            .values()
            .iter()
            .filter_map(SettingValue::as_text)
    }

    /// `mcp.domains`, in its order.
    pub fn domains(&self) -> impl Iterator<Item = &str> + '_ {
        self.domains
            .values()
            .iter()
            .filter_map(SettingValue::as_text)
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
}

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, HostProfile, ModuleName};
    use t3dd_reflect::NumericRange;
    use t3dd_settings::{SettingSetValue, SettingsBuilder};

    use super::*;

    /// The bounds of the setting `setting`, as its declaration gives them.
    fn bounds_of(setting: SettingRef) -> (u64, u64) {
        match within(setting, u64::MAX) {
            Err(OutOfBounds {
                bounds: Some(NumericRange::Unsigned { min, max }),
                ..
            }) => (min, max),
            other => panic!("the setting has unsigned bounds: {other:?}"),
        }
    }

    #[test]
    fn mcp_defaults_are_read_only() {
        let grants = McpSettings::default().grants();
        assert!(grants.grants(Effect::Observe));
        for effect in &Effect::ALL[1..] {
            assert!(!grants.grants(*effect), "{effect:?}");
            assert!(grants.confirms(*effect), "{effect:?}");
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
                "mcp.followed_jobs",
                "mcp.concurrent_calls",
                "mcp.max_message_bytes",
                "mcp.pipe_bytes",
                "mcp.pending_lines",
            ]
        );
        let mut builder = SettingsBuilder::new(&[], HostKind::Tool, HostProfile::Development);
        if let Err(error) = builder.add_set(ModuleName("mcp"), McpSettings::DECL) {
            panic!("the set is taken: {error}");
        }
        if let Err(error) = builder.freeze() {
            panic!("the registry freezes with the set: {error}");
        }
    }

    #[test]
    fn the_default_of_each_setting_is_its_declaration() {
        let settings = McpSettings::default();
        assert_eq!(settings.exposure(), Exposure::Search);
        assert_eq!(settings.text_mirror(), TextMirror::Json);
        assert_eq!(settings.domains().count(), 0);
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
        let unsigned = |setting: SettingRef| match settings.read(setting.field) {
            SettingValue::Unsigned(value) => value,
            other => panic!("an unsigned value: {other:?}"),
        };
        assert_eq!(
            unsigned(McpSettings::LIST_PAGE_SIZE),
            u64::from(settings.list_page_size())
        );
        assert_eq!(
            unsigned(McpSettings::MAX_MESSAGE_BYTES),
            settings.max_message_bytes()
        );
        assert_eq!(
            unsigned(McpSettings::PIPE_BYTES),
            u64::from(settings.pipe_bytes())
        );
        assert_eq!(
            unsigned(McpSettings::PENDING_LINES),
            u64::from(settings.pending_lines())
        );
    }

    #[test]
    fn bounds_are_refused_with_their_range() {
        let settings = McpSettings::default();
        let (least, most) = bounds_of(McpSettings::LIST_PAGE_SIZE);
        let most_u32 = u32::try_from(most).unwrap_or(u32::MAX);
        let least_u32 = u32::try_from(least).unwrap_or_default();
        let refused = settings.clone().with_list_page_size(most_u32 + 1);
        let Err(refused) = refused else {
            panic!("a page above its bound is refused");
        };
        assert_eq!(refused.setting, "mcp.list_page_size");
        assert_eq!(
            refused.to_string(),
            format!("mcp.list_page_size is out of its bounds {least}..={most}")
        );
        assert!(settings.clone().with_list_page_size(least_u32 - 1).is_err());
        assert_eq!(
            settings
                .clone()
                .with_list_page_size(most_u32)
                .map(|s| s.list_page_size()),
            Ok(most_u32)
        );
        let (_, most) = bounds_of(McpSettings::LIST_TTL_MS);
        assert!(settings.clone().with_list_ttl_ms(most + 1).is_err());
        let (least, most) = bounds_of(McpSettings::FOLLOWED_JOBS);
        for refused in [least - 1, most + 1] {
            let jobs = u32::try_from(refused).unwrap_or(u32::MAX);
            assert!(settings.clone().with_followed_jobs(jobs).is_err());
        }
        let (least, most) = bounds_of(McpSettings::CONCURRENT_CALLS);
        for refused in [least - 1, most + 1] {
            let calls = u32::try_from(refused).unwrap_or(u32::MAX);
            assert!(settings.clone().with_concurrent_calls(calls).is_err());
        }
        let (least, most) = bounds_of(McpSettings::MAX_MESSAGE_BYTES);
        assert!(settings.clone().with_max_message_bytes(least - 1).is_err());
        assert!(settings.clone().with_max_message_bytes(most + 1).is_err());
        for setting in [McpSettings::PIPE_BYTES, McpSettings::PENDING_LINES] {
            let (least, most) = bounds_of(setting);
            for refused in [least - 1, most + 1] {
                let value = u32::try_from(refused).unwrap_or(u32::MAX);
                let outcome = if setting.field == McpSettings::PIPE_BYTES.field {
                    settings.clone().with_pipe_bytes(value).map(|_| ())
                } else {
                    settings.clone().with_pending_lines(value).map(|_| ())
                };
                assert!(outcome.is_err(), "{value}");
            }
        }
        assert_eq!(
            settings.blocking_threads(),
            usize::try_from(settings.concurrent_calls()).unwrap_or_default()
                + FIXED_BLOCKING_THREADS
        );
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
