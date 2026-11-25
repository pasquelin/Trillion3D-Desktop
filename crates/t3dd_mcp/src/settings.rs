//! The values of the settings `mcp.*` this crate reads (docs/design/commandes.md §9.4). The tool
//! `t3dd` declares the settings (lot `commandes-L6`) with the defaults and the bounds written
//! here, and hands their values to the server; this crate never names `t3dd_settings`.

use t3dd_command::{Effect, Grants};

/// The fewest tools a page of `tools/list` holds (`mcp.list_page_size`).
pub const LIST_PAGE_SIZE_MIN: u32 = 1;
/// The most tools a page of `tools/list` holds (`mcp.list_page_size`): a page of 1 000 tools
/// is about 1.6 MiB of schemas, the most one answer may hold the one thread of the tool.
pub const LIST_PAGE_SIZE_MAX: u32 = 1_000;
/// The longest freshness a list announces (`mcp.list_ttl_ms`): one day.
pub const LIST_TTL_MS_MAX: u64 = 86_400_000;
/// The fewest jobs a connection follows (`mcp.followed_jobs`).
pub const FOLLOWED_JOBS_MIN: u32 = 1;
/// The most jobs a connection follows (`mcp.followed_jobs`).
pub const FOLLOWED_JOBS_MAX: u32 = 4_096;
/// The jobs a connection follows by default (`mcp.followed_jobs`, amendments 26 and 28 of
/// docs/design/commandes.md): the calls that launched a job, which a `notifications/cancelled`
/// cancels. One more forgets the oldest followed job, without cancelling it, and counts it.
pub const DEFAULT_FOLLOWED_JOBS: u32 = 64;
/// The fewest calls of tools served at once (`mcp.concurrent_calls`).
pub const CONCURRENT_CALLS_MIN: u32 = 1;
/// The most calls of tools served at once (`mcp.concurrent_calls`).
pub const CONCURRENT_CALLS_MAX: u32 = 256;
/// The calls of tools served at once by default (`mcp.concurrent_calls`, amendment 28): every
/// `tools/call` is served out of the reading loop, by a small group of threads; past this
/// many, a call that waits is served with no wait and any other call waits for its place.
pub const DEFAULT_CONCURRENT_CALLS: u32 = 16;
/// The shortest bound of a message (`mcp.max_message_bytes`): 64 KiB.
pub const MAX_MESSAGE_BYTES_MIN: u64 = 64 * 1024;
/// The longest bound of a message (`mcp.max_message_bytes`): 1 GiB.
pub const MAX_MESSAGE_BYTES_MAX: u64 = 1024 * 1024 * 1024;
/// The longest message read by default (`mcp.max_message_bytes`, amendment 28): that of
/// `link.max_message_bytes`, 64 MiB; a longer line or body is refused (`-32600`) without being
/// read whole.
pub const DEFAULT_MAX_MESSAGE_BYTES: u64 = 64 * 1024 * 1024;

/// Which tools `tools/list` gives (`mcp.exposure`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextMirror {
    /// The whole envelope, as JSON; each text that comes from data between the bounds
    /// `«untrusted:…»`.
    Json,
    /// One line: the command, its status, and its error's code and message when it failed.
    Summary,
    /// No text block.
    None,
}

/// A value of a setting out of its bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutOfBounds {
    /// The name of the setting.
    pub setting: &'static str,
}

impl std::fmt::Display for OutOfBounds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} is out of its bounds", self.setting)
    }
}

impl std::error::Error for OutOfBounds {}

/// The values of the settings `mcp.*`, each checked against its bounds when it is set.
#[derive(Clone, Debug, PartialEq)]
pub struct McpSettings {
    grants: Grants,
    exposure: Exposure,
    pinned: Vec<String>,
    domains: Vec<String>,
    list_page_size: u32,
    list_ttl_ms: u64,
    text_mirror: TextMirror,
    followed_jobs: u32,
    concurrent_calls: u32,
    max_message_bytes: u64,
}

/// The classes a connection of MCP is granted by default (`mcp.grants`): `observe` only. A
/// connection of MCP is an agent of AI, read-only by default (DEC-210, DEC-216).
pub const DEFAULT_GRANTED: &[Effect] = &[Effect::Observe];

/// The classes that wait for a person by default (`mcp.confirm_classes`): every class that
/// changes something. Each change an agent of AI asks is confirmed by a person (DEC-210); a
/// person who wants an autonomous agent takes classes out here, or launches the host with
/// `--grant`.
pub const DEFAULT_CONFIRMED: &[Effect] = &[
    Effect::Control,
    Effect::Edit,
    Effect::Persist,
    Effect::Destroy,
    Effect::External,
];

/// The tools pinned by default (`mcp.pinned`): the meta-tools of the mode `search` and the
/// reads that orient an agent.
pub const DEFAULT_PINNED: &[&str] = &[
    "session.info",
    "command.list",
    "command.search",
    "command.describe",
    "command.call",
    "event.read",
    "job.wait",
];

/// The tools of a page by default (`mcp.list_page_size`): the page of `command.list_limit`;
/// about 160 KiB of schemas, an answer that does not hold the one thread of the tool
/// (`bench/resultats/P1/prep-commandes-mcp-liste.json`: a page of 100 tools served in 25 µs
/// at the p99 over standard input and output).
pub const DEFAULT_LIST_PAGE_SIZE: u32 = 100;

/// How long a list stays fresh by default (`mcp.list_ttl_ms`): one hour; the catalogue only
/// changes at a hot reload, which notifies.
pub const DEFAULT_LIST_TTL_MS: u64 = 3_600_000;

impl Default for McpSettings {
    fn default() -> Self {
        Self {
            grants: grants_of(DEFAULT_GRANTED, false, DEFAULT_CONFIRMED),
            exposure: Exposure::Search,
            pinned: DEFAULT_PINNED
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
            domains: Vec::new(),
            list_page_size: DEFAULT_LIST_PAGE_SIZE,
            list_ttl_ms: DEFAULT_LIST_TTL_MS,
            text_mirror: TextMirror::Json,
            followed_jobs: DEFAULT_FOLLOWED_JOBS,
            concurrent_calls: DEFAULT_CONCURRENT_CALLS,
            max_message_bytes: DEFAULT_MAX_MESSAGE_BYTES,
        }
    }
}

/// The scopes of `granted` classes, `admin` when asked, and of `confirmed` classes, never
/// `approve`. A class both granted and confirmed is granted.
fn grants_of(granted: &[Effect], admin: bool, confirmed: &[Effect]) -> Grants {
    let mut grants = Grants::NONE;
    for effect in confirmed {
        grants = grants.under_confirmation(*effect);
    }
    for effect in granted {
        grants = grants.grant(*effect);
    }
    if admin {
        grants = grants.grant_admin();
    }
    grants.without_approve()
}

/// `value` when it is within `bounds`; the setting named `setting` is refused otherwise.
fn within<T: PartialOrd>(
    value: T,
    bounds: std::ops::RangeInclusive<T>,
    setting: &'static str,
) -> Result<T, OutOfBounds> {
    if bounds.contains(&value) {
        Ok(value)
    } else {
        Err(OutOfBounds { setting })
    }
}

impl McpSettings {
    /// `mcp.grants` and `mcp.confirm_classes`: the classes granted, `admin`, and the classes
    /// that wait for a person. `approve` is never given to MCP.
    pub fn with_grants(mut self, granted: &[Effect], admin: bool, confirmed: &[Effect]) -> Self {
        self.grants = grants_of(granted, admin, confirmed);
        self
    }

    /// `mcp.exposure`.
    pub fn with_exposure(mut self, exposure: Exposure) -> Self {
        self.exposure = exposure;
        self
    }

    /// `mcp.pinned`.
    pub fn with_pinned(mut self, pinned: Vec<String>) -> Self {
        self.pinned = pinned;
        self
    }

    /// `mcp.domains`.
    pub fn with_domains(mut self, domains: Vec<String>) -> Self {
        self.domains = domains;
        self
    }

    /// `mcp.list_page_size`, refused out of [`LIST_PAGE_SIZE_MIN`]..=[`LIST_PAGE_SIZE_MAX`].
    pub fn with_list_page_size(mut self, size: u32) -> Result<Self, OutOfBounds> {
        self.list_page_size = within(
            size,
            LIST_PAGE_SIZE_MIN..=LIST_PAGE_SIZE_MAX,
            "mcp.list_page_size",
        )?;
        Ok(self)
    }

    /// `mcp.list_ttl_ms`, refused above [`LIST_TTL_MS_MAX`].
    pub fn with_list_ttl_ms(mut self, ttl_ms: u64) -> Result<Self, OutOfBounds> {
        self.list_ttl_ms = within(ttl_ms, 0..=LIST_TTL_MS_MAX, "mcp.list_ttl_ms")?;
        Ok(self)
    }

    /// `mcp.followed_jobs`, refused out of [`FOLLOWED_JOBS_MIN`]..=[`FOLLOWED_JOBS_MAX`].
    pub fn with_followed_jobs(mut self, jobs: u32) -> Result<Self, OutOfBounds> {
        self.followed_jobs = within(
            jobs,
            FOLLOWED_JOBS_MIN..=FOLLOWED_JOBS_MAX,
            "mcp.followed_jobs",
        )?;
        Ok(self)
    }

    /// `mcp.followed_jobs`.
    pub fn followed_jobs(&self) -> u32 {
        self.followed_jobs
    }

    /// `mcp.concurrent_calls`, refused out of [`CONCURRENT_CALLS_MIN`]..=[`CONCURRENT_CALLS_MAX`].
    pub fn with_concurrent_calls(mut self, calls: u32) -> Result<Self, OutOfBounds> {
        self.concurrent_calls = within(
            calls,
            CONCURRENT_CALLS_MIN..=CONCURRENT_CALLS_MAX,
            "mcp.concurrent_calls",
        )?;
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
            .saturating_add(3)
    }

    /// `mcp.max_message_bytes`, refused out of
    /// [`MAX_MESSAGE_BYTES_MIN`]..=[`MAX_MESSAGE_BYTES_MAX`].
    pub fn with_max_message_bytes(mut self, bytes: u64) -> Result<Self, OutOfBounds> {
        self.max_message_bytes = within(
            bytes,
            MAX_MESSAGE_BYTES_MIN..=MAX_MESSAGE_BYTES_MAX,
            "mcp.max_message_bytes",
        )?;
        Ok(self)
    }

    /// `mcp.max_message_bytes`.
    pub fn max_message_bytes(&self) -> u64 {
        self.max_message_bytes
    }

    /// `mcp.text_mirror`.
    pub fn with_text_mirror(mut self, mirror: TextMirror) -> Self {
        self.text_mirror = mirror;
        self
    }

    /// The scopes a connection of MCP asks the host for.
    pub fn grants(&self) -> Grants {
        self.grants
    }

    /// `mcp.exposure`.
    pub fn exposure(&self) -> Exposure {
        self.exposure
    }

    /// `mcp.pinned`.
    pub fn pinned(&self) -> &[String] {
        &self.pinned
    }

    /// `mcp.domains`.
    pub fn domains(&self) -> &[String] {
        &self.domains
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
    use super::*;

    #[test]
    fn mcp_defaults_are_read_only() {
        let grants = McpSettings::default().grants();
        assert!(grants.grants(Effect::Observe));
        for effect in DEFAULT_CONFIRMED {
            assert!(!grants.grants(*effect), "{effect:?}");
            assert!(grants.confirms(*effect), "{effect:?}");
        }
        assert!(!grants.admin());
        assert!(!grants.approve());
    }

    #[test]
    fn bounds_are_refused() {
        let settings = McpSettings::default();
        assert!(settings.clone().with_list_page_size(0).is_err());
        assert!(
            settings
                .clone()
                .with_list_page_size(LIST_PAGE_SIZE_MAX + 1)
                .is_err()
        );
        assert!(
            settings
                .clone()
                .with_list_ttl_ms(LIST_TTL_MS_MAX + 1)
                .is_err()
        );
        assert!(settings.clone().with_followed_jobs(0).is_err());
        assert!(
            settings
                .clone()
                .with_followed_jobs(FOLLOWED_JOBS_MAX + 1)
                .is_err()
        );
        assert_eq!(settings.followed_jobs(), DEFAULT_FOLLOWED_JOBS);
        assert!(settings.clone().with_concurrent_calls(0).is_err());
        assert!(
            settings
                .clone()
                .with_concurrent_calls(CONCURRENT_CALLS_MAX + 1)
                .is_err()
        );
        assert!(
            settings
                .clone()
                .with_max_message_bytes(MAX_MESSAGE_BYTES_MIN - 1)
                .is_err()
        );
        assert!(
            settings
                .clone()
                .with_max_message_bytes(MAX_MESSAGE_BYTES_MAX + 1)
                .is_err()
        );
        assert_eq!(settings.concurrent_calls(), DEFAULT_CONCURRENT_CALLS);
        assert_eq!(
            settings.blocking_threads(),
            usize::try_from(DEFAULT_CONCURRENT_CALLS).unwrap_or_default() + 3
        );
        assert_eq!(settings.max_message_bytes(), DEFAULT_MAX_MESSAGE_BYTES);
        assert_eq!(
            settings
                .with_list_page_size(LIST_PAGE_SIZE_MAX)
                .map(|s| s.list_page_size()),
            Ok(LIST_PAGE_SIZE_MAX)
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
