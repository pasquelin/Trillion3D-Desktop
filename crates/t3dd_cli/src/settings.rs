//! The settings of the tool
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/013-commandes-reglages.md §9.4;
//! `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/023-core-transport-par-processus.md`
//! point 14): `cli.*`, how the terminal writes and how long it waits, and `cli.provider.*`, the
//! transport of the providers outside the tool. Declared here, by the derivation of
//! `t3dd_settings`, each default and each bound written once; their sources are those of the tool:
//! the default, the person (`user`) and the command line (`session`). The tool inscribes them with
//! the sets of the crates it links ([`tool_sets`]).

use std::path::PathBuf;
use std::time::Duration;

use t3dd_command::{Effect, Grants};
use t3dd_mcp::{CONFIRMED_CLASS_CHOICES, ConfirmedClass, GRANTED_SCOPE_CHOICES, GrantedScope};
use t3dd_process_transport::{
    CALL_WAIT_MS_LEAST, CALL_WAIT_MS_MOST, CallSettings, ERROR_TAIL_BYTES_LEAST,
    ERROR_TAIL_BYTES_MOST, EVENT_LINE_BYTES_LEAST, EVENT_LINE_BYTES_MOST, QUEUE_CAPACITY_LEAST,
    QUEUE_CAPACITY_MOST, STOPPED_LOOK_MS_LEAST, STOPPED_LOOK_MS_MOST,
};
use t3dd_reflect::Reflect;
use t3dd_settings::fact_names::USER_CACHE_DIR;
use t3dd_settings::{FactView, SettingChoice, SettingList, SettingSetDecl, SettingValue, Settings};

/// Setting bound (cli.catalog_cache_dir): the cell of a path of `t3dd_command`, in the width of a
/// length.
pub(crate) use t3dd_link::PATH_BYTES_MOST;

/// Setting bound (cli.call_timeout_ms): a second, the least a call carried through the link,
/// written and read, takes on a loaded machine.
pub(crate) const CALL_TIMEOUT_MS_LEAST: u32 = 1_000;
/// Setting bound (cli.call_timeout_ms): an hour, past which a call no person waits for any more
/// is a job, which `job.wait` follows.
pub(crate) const CALL_TIMEOUT_MS_MOST: u32 = 3_600_000;
/// Setting bound (cli.timeout_margin_ms): a minute, as long as a deadline of a minute leaves
/// nothing to wait for; the least wait asked then is [`TIMEOUT_MARGIN_MS_LEAST`].
pub(crate) const TIMEOUT_MARGIN_MS_MOST: u32 = 60_000;
/// Setting bound (cli.launch_look_ms): a look per millisecond, the finest the clock of a pause
/// gives on every system.
pub(crate) const LAUNCH_LOOK_MS_LEAST: u32 = 1;
/// Setting bound (cli.launch_look_ms): a second, past which a host ready waits for nothing.
pub(crate) const LAUNCH_LOOK_MS_MOST: u32 = 1_000;
/// Setting bound (cli.catalog_retry_ms): a hundredth of a second, under which a host that does not
/// answer is asked again at each call.
pub(crate) const CATALOG_RETRY_MS_LEAST: u32 = 10;
/// Setting bound (cli.catalog_retry_ms): a minute, past which a host back is not seen in time.
pub(crate) const CATALOG_RETRY_MS_MOST: u32 = 60_000;
/// Setting bound (cli.launch_args_max): a short command line.
pub(crate) const LAUNCH_ARGS_LEAST: u32 = 16;
/// Setting bound (cli.launch_args_max): past what a command line of any system takes in ordinary
/// words; the form of `host.launch` admits as many.
pub(crate) const LAUNCH_ARGS_MOST: u32 = 4_096;
/// Setting bound (http.rate_window_s): a second, the unit of `http.max_requests_per_s`.
pub(crate) const RATE_WINDOW_S_LEAST: u32 = 1;
/// Setting bound (http.rate_window_s): a minute, past which a loop gone wrong is stopped too late.
pub(crate) const RATE_WINDOW_S_MOST: u32 = 60;
/// Setting bound (http.allowed_origins): the pages of tools of a person, a few at most; a list
/// read at each request stays short.
pub(crate) const ALLOWED_ORIGINS_MOST: u32 = 64;
/// Setting bound (http.max_requests_per_s): one request a second, the least that serves.
pub(crate) const REQUESTS_PER_S_LEAST: u32 = 1;
/// Setting bound (http.max_requests_per_s): a hundred thousand, past what a loopback serves.
pub(crate) const REQUESTS_PER_S_MOST: u32 = 100_000;
/// Setting bound (http.max_connections): one connection, the least that serves.
pub(crate) const CONNECTIONS_LEAST: u32 = 1;
/// Setting bound (http.max_connections): the connections of a busy machine of a person, well
/// under the descriptors a process gets by default (`ulimit -n`, 256 on macOS, 1 024 on Linux,
/// times four for those that raise it).
pub(crate) const CONNECTIONS_MOST: u32 = 4_096;
/// Setting bound (http.idle_timeout_ms): a second, under which a client on a loaded machine is cut
/// between two writes.
pub(crate) const IDLE_TIMEOUT_MS_LEAST: u32 = 1_000;
/// Setting bound (http.idle_timeout_ms): an hour, past which a connection left open is lost.
pub(crate) const IDLE_TIMEOUT_MS_MOST: u32 = 3_600_000;
/// Setting bound (http.accept_retry_ms): a hundredth of a second, under which the loop only spins.
pub(crate) const ACCEPT_RETRY_MS_LEAST: u32 = 10;
/// Setting bound (http.accept_retry_ms): a minute, past which the server is as good as stopped.
pub(crate) const ACCEPT_RETRY_MS_MOST: u32 = 60_000;
/// Setting bound (http.local_sources): one source, the calls one after the other.
pub(crate) const LOCAL_SOURCES_LEAST: u32 = 1;

/// Setting bound (cli.timeout_margin_ms): the least margin; and the least wait the tool asks a
/// host for (`job.wait`, `event.read`), whatever the margin leaves of `cli.call_timeout_ms`, so
/// that a wait is never asked at zero and called again at once.
pub(crate) const TIMEOUT_MARGIN_MS_LEAST: u32 = 100;

/// How the terminal writes an answer (`cli.output`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "cli.output_choice")]
pub(crate) enum OutputMode {
    /// The envelope as JSON when the output is not a terminal, for a person otherwise.
    Auto,
    /// Always the envelope, as JSON.
    Json,
    /// Always for a person: tables for the lists, `key: value` for the objects.
    Human,
}

/// Whether the terminal writes in colour (`cli.color`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "cli.color_choice")]
pub(crate) enum ColorMode {
    /// Colour only towards a terminal.
    Auto,
    /// Always.
    Always,
    /// Never.
    Never,
}

/// `cli.catalog_cache_dir`: `t3dd/` under the cache folder of the person; empty where the system
/// gives none (the tool then keeps no catalogue on the disk).
fn catalog_cache_dir(view: &FactView<'_>) -> SettingValue {
    view.folder_under(USER_CACHE_DIR, t3dd_user_folders::ENGINE_USER_FOLDER)
}

/// The settings `cli.*`: how the terminal writes an answer and how long it waits for one.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "cli.settings", version = 1, default)]
#[settings(domain = "cli", group = none)]
pub(crate) struct CliSettings {
    /// How an answer is written: the envelope as JSON, or for a person.
    #[setting(default = OutputMode::Auto, machine = none,
              origin = "reasoning: an output redirected is read by a program, a terminal by a person",
              sources = "user, session", writer = author, takes_effect = next_boundary)]
    output: OutputMode,

    /// Whether the terminal writes in colour.
    #[setting(default = ColorMode::Auto, machine = none,
              origin = "reasoning: colour only towards a terminal",
              sources = "user, session", writer = author, takes_effect = next_boundary)]
    color: ColorMode,

    /// How long the tool waits for the answer of a call to a host.
    #[reflect(range(CALL_TIMEOUT_MS_LEAST..=CALL_TIMEOUT_MS_MOST), unit = "ms")]
    #[setting(default = 60_000, machine = none,
              origin = "trillion3d: the actions and MCP, reported in docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md",
              sources = "user, session", writer = author, takes_effect = next_boundary)]
    call_timeout_ms: u32,

    /// What the tool keeps of `cli.call_timeout_ms` to write and carry an answer.
    #[reflect(range(TIMEOUT_MARGIN_MS_LEAST..=TIMEOUT_MARGIN_MS_MOST), unit = "ms")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: writing and carrying an answer, under the second; to_measure: bench/commandes-latence, the slowest writing seen, doubled",
              sources = "user, session", writer = author, takes_effect = next_boundary)]
    timeout_margin_ms: u32,

    /// The folder where the tool keeps the catalogues it read, by their fingerprints; empty: none
    /// kept. Marked `admin`: the tool reads again what it finds there, and a catalogue decides
    /// what the terminal offers (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2).
    #[reflect(length(0..=PATH_BYTES_MOST))]
    #[setting(default = derived(catalog_cache_dir, reads = ["os.user_cache_dir"]),
              origin = "fact: os.user_cache_dir: the cache folder of the person",
              sources = "user", writer = author, admin, takes_effect = next_boundary)]
    catalog_cache_dir: String,

    /// How often the tool looks for the announcement of a host it launched (`host.launch`,
    /// `t3dd mcp --launch`), until `cli.call_timeout_ms` has passed.
    #[reflect(range(LAUNCH_LOOK_MS_LEAST..=LAUNCH_LOOK_MS_MOST), unit = "ms")]
    #[setting(default = 20, machine = none,
              origin = "reasoning: a host announces itself once its module link is on, tens to hundreds of milliseconds after its launch; a look costs the reading of a small folder",
              sources = "user, session", writer = author, takes_effect = next_boundary)]
    launch_look_ms: u32,

    /// How long the tool waits before it reads again a catalogue of the host it could not read;
    /// meanwhile it lists its own commands only.
    #[reflect(range(CATALOG_RETRY_MS_LEAST..=CATALOG_RETRY_MS_MOST), unit = "ms")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: a host that does not give its catalogue is busy or stopping; reading it again at each call would double the cost of every call",
              sources = "user, session", writer = author, takes_effect = next_boundary)]
    catalog_retry_ms: u32,

    /// The most arguments `host.launch` gives the program it launches; more are refused.
    #[reflect(range(LAUNCH_ARGS_LEAST..=LAUNCH_ARGS_MOST), unit = "count(arguments)")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: a command line, far past what a launch of the engine takes",
              sources = "user, session", writer = author, takes_effect = next_boundary)]
    launch_args_max: u32,
}

impl CliSettings {
    /// `cli.output`.
    pub(crate) fn output(&self) -> OutputMode {
        self.output
    }

    /// `cli.color`.
    pub(crate) fn color(&self) -> ColorMode {
        self.color
    }

    /// How long the link waits for an answer: `cli.call_timeout_ms`.
    pub(crate) fn call_timeout(&self) -> Duration {
        Duration::from_millis(u64::from(self.call_timeout_ms))
    }

    /// The longest wait a call may ask the host for (`job.wait`, `event.read`): what
    /// `cli.call_timeout_ms` leaves once `cli.timeout_margin_ms` is kept, never under
    /// [`TIMEOUT_MARGIN_MS_LEAST`] (a margin as long as the deadline leaves no wait).
    pub(crate) fn longest_host_wait_ms(&self) -> u32 {
        self.call_timeout_ms
            .saturating_sub(self.timeout_margin_ms)
            .max(TIMEOUT_MARGIN_MS_LEAST)
    }

    /// How long the tool waits before it reads again a catalogue of the host it could not read.
    pub(crate) fn catalog_retry(&self) -> Duration {
        Duration::from_millis(u64::from(self.catalog_retry_ms))
    }

    /// How often the tool looks for the announcement of a host it launched.
    pub(crate) fn launch_look(&self) -> Duration {
        Duration::from_millis(u64::from(self.launch_look_ms))
    }

    /// `cli.launch_args_max`.
    pub(crate) fn launch_args_max(&self) -> u32 {
        self.launch_args_max
    }

    /// The folder of the catalogues kept; `None` when the setting is empty.
    pub(crate) fn catalog_cache_dir(&self) -> Option<PathBuf> {
        (!self.catalog_cache_dir.is_empty()).then(|| PathBuf::from(&self.catalog_cache_dir))
    }
}

/// The settings `cli.provider.*`: the transport of a provider outside the tool, a child process
/// per call (`t3dd_process_transport`); the bounds are those the crate of the transport publishes.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "cli.provider_settings", version = 1, default)]
#[settings(domain = "cli.provider", group = none)]
pub(crate) struct ProviderSettings {
    /// The deadline of a call of a provider: past it, its whole tree of processes is stopped.
    #[reflect(range(CALL_WAIT_MS_LEAST..=CALL_WAIT_MS_MOST), unit = "ms")]
    #[setting(default = 600_000, machine = none,
              origin = "reasoning: the first call after a change of the tooling builds it again, minutes on a loaded machine; to_measure: bench/editeur-reglages, the scenario of the first call of the tooling",
              sources = "user, session", writer = author, takes_effect = next_boundary)]
    call_wait_ms: u64,

    /// The calls the transport keeps waiting: one more answers `command.busy`.
    #[reflect(range(QUEUE_CAPACITY_LEAST..=QUEUE_CAPACITY_MOST), unit = "count(calls)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: an agent may call in bursts by MCP while a person calls at the terminal",
              sources = "user, session", writer = author,
              takes_effect = reload(resource("provider_transport"), reason = "the queue is made at each birth of the thread of the transport and at each command.provider.enable"))]
    queue_capacity: u32,

    /// The end of the error stream of a failed call kept and said (0: none).
    #[reflect(range(ERROR_TAIL_BYTES_LEAST..=ERROR_TAIL_BYTES_MOST), unit = "bytes")]
    #[setting(default = 4_096, machine = none,
              origin = "reasoning: the end of an error of the compiler, about fifty lines",
              sources = "user, session", writer = author, takes_effect = next_boundary)]
    error_tail_bytes: u32,

    /// The longest event line of a provider passed on.
    #[reflect(range(EVENT_LINE_BYTES_LEAST..=EVENT_LINE_BYTES_MOST), unit = "bytes")]
    #[setting(default = 4_096, machine = none,
              origin = "reasoning: an event line of the tooling with its margin; a line is not a document",
              sources = "user, session", writer = author,
              takes_effect = reload(resource("provider_transport"), reason = "the buffer of a line is made at each birth of the thread of the transport and at each command.provider.enable"))]
    event_line_bytes: u32,

    /// The pause before a child frozen from outside is looked at again.
    #[reflect(range(STOPPED_LOOK_MS_LEAST..=STOPPED_LOOK_MS_MOST), unit = "ms")]
    #[setting(default = 100, machine = none,
              origin = "reasoning: a freeze only comes from outside; a tenth of a second is soon enough to see it end",
              sources = "user, session", writer = author, takes_effect = next_boundary)]
    stopped_look_ms: u64,
}

/// Fixed (structure): the name of the setting of the deadline of a call, said by an answer that
/// ran out of it.
const CALL_WAIT_SETTING: &str = "cli.provider.call_wait_ms";

impl ProviderSettings {
    /// The settings of one call, as the transport reads them.
    pub(crate) fn call_settings(&self) -> CallSettings {
        CallSettings {
            call_wait: Duration::from_millis(self.call_wait_ms),
            call_wait_setting: CALL_WAIT_SETTING,
            error_tail_bytes: self.error_tail_bytes,
            stopped_look: Duration::from_millis(self.stopped_look_ms),
        }
    }

    /// `cli.provider.queue_capacity`.
    pub(crate) fn queue_capacity(&self) -> u32 {
        self.queue_capacity
    }

    /// `cli.provider.event_line_bytes`.
    pub(crate) fn event_line_bytes(&self) -> u32 {
        self.event_line_bytes
    }
}

/// Setting bound (http.local_sources): the places of local sources a registry may have
/// (`command.local.sources_max`, at most).
pub(crate) const LOCAL_SOURCES_MOST: u32 = t3dd_command::settings::bounds::LOCAL_SOURCES_MAX_MOST;

/// Setting bound (http.port): the highest port of TCP.
pub(crate) const PORT_MOST: u32 = u16::MAX as u32;

/// The settings `http.*`: the HTTP server of the tool, off by default (`http.enable`, `t3dd serve
/// --http`), on `127.0.0.1` only, a bearer token always asked.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "http.settings", version = 1, default)]
#[settings(domain = "http", group = none)]
pub(crate) struct HttpSettings {
    /// The port of the server on `127.0.0.1`; 0: one the system gives, written in the
    /// announcement of the tool.
    #[reflect(range(0..=PORT_MOST), unit = "none")]
    #[setting(default = 0, machine = none,
              origin = "reasoning: the system gives a free port, two tools never stand in each other's way",
              sources = "user, session", writer = author,
              takes_effect = reload(host, reason = "the port is taken at each start of the server (http.enable)"))]
    port: u32,

    /// The origins of a browser admitted; a request that carries another `Origin` is refused.
    #[setting(default = SettingList::new(), machine = none,
              origin = "reasoning: a web page must not reach the tool; every request of a browser is refused",
              sources = "user", writer = author, takes_effect = next_boundary)]
    #[reflect(length(0..=ALLOWED_ORIGINS_MOST))]
    allowed_origins: SettingList<String>,

    /// The requests a connection may make in a second, on average over `http.rate_window_s`; past
    /// it, `429`.
    #[reflect(range(REQUESTS_PER_S_LEAST..=REQUESTS_PER_S_MOST), unit = "count(requests)")]
    #[setting(default = 200, machine = none,
              origin = "reasoning: an agent calls in bursts of a few tens; a loop gone wrong is stopped",
              sources = "user", writer = author, takes_effect = next_boundary)]
    max_requests_per_s: u32,

    /// The time the requests of a connection are counted over: longer, a short burst passes as long
    /// as the whole time stays under `http.max_requests_per_s` a second.
    #[reflect(range(RATE_WINDOW_S_LEAST..=RATE_WINDOW_S_MOST), unit = "s")]
    #[setting(default = 1, machine = none,
              origin = "reasoning: a loop gone wrong is stopped within a second",
              sources = "user", writer = author, takes_effect = next_boundary)]
    rate_window_s: u32,

    /// The scopes granted to a connection of HTTP: the classes of effect and `admin`, never
    /// `approve`.
    #[setting(default = SettingList::of(&[GrantedScope::Observe, GrantedScope::Control,
                                          GrantedScope::Edit, GrantedScope::Persist]),
              machine = none,
              origin = "reasoning: what an agent may do without a person (§3.9.2); what is destroyed or leaves the machine waits for one",
              sources = "user, session", writer = author, admin,
              takes_effect = next_boundary)]
    #[reflect(length(0..=GRANTED_SCOPE_CHOICES))]
    grants: SettingList<GrantedScope>,

    /// The classes of effect that wait for a person.
    #[setting(default = SettingList::of(&[ConfirmedClass::Destroy, ConfirmedClass::External]),
              machine = none,
              origin = "reasoning: what takes the work of a person away in a block, or leaves the machine, waits for a person (§3.9.2)",
              sources = "user, session", writer = author, admin,
              takes_effect = next_boundary)]
    #[reflect(length(0..=CONFIRMED_CLASS_CHOICES))]
    confirm_classes: SettingList<ConfirmedClass>,

    /// The connections the server serves at once; one more waits to be accepted until one ends.
    #[reflect(range(CONNECTIONS_LEAST..=CONNECTIONS_MOST), unit = "count(connections)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: a few agents and a page of tools at once hold a few connections each; a client that opens connections in a loop waits at the door instead of taking every descriptor of the process",
              sources = "user, session", writer = author, takes_effect = next_boundary)]
    max_connections: u32,

    /// How long a connection may stay silent: past it, a request whose headers or body do not
    /// come, or a connection kept open between two requests, is closed.
    #[reflect(range(IDLE_TIMEOUT_MS_LEAST..=IDLE_TIMEOUT_MS_MOST), unit = "ms")]
    #[setting(default = 30_000, machine = none,
              origin = "standard: the wait of the headers of a request of hyper 1, 30 seconds",
              sources = "user, session", writer = author, takes_effect = next_boundary)]
    idle_timeout_ms: u32,

    /// The pause after a connection the system refused to accept, before the next one: a refusal
    /// for want of descriptors passes once connections close.
    #[reflect(range(ACCEPT_RETRY_MS_LEAST..=ACCEPT_RETRY_MS_MOST), unit = "ms")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: the descriptors come back as connections close, within a second; trying again at once would only spin",
              sources = "user, session", writer = author, takes_effect = next_boundary)]
    accept_retry_ms: u32,

    /// The sources of the tool's registry the server holds at most, opened as calls come: a slow
    /// call holds one, the others go on by the others.
    #[reflect(range(LOCAL_SOURCES_LEAST..=LOCAL_SOURCES_MOST), unit = "count(sources)")]
    #[setting(default = 2, machine = none,
              origin = "reasoning: a slow call (a manual read from a host) and the others beside it; the registry has four places for every local source of the process",
              sources = "user, session", writer = author,
              takes_effect = reload(host, reason = "the sources of the server are opened when it starts (http.enable)"))]
    local_sources: u32,
}

impl HttpSettings {
    /// `http.port`.
    pub(crate) fn port(&self) -> u16 {
        u16::try_from(self.port).unwrap_or_default()
    }

    /// `http.allowed_origins`.
    pub(crate) fn allowed_origins(&self) -> Vec<&str> {
        self.allowed_origins.texts()
    }

    /// Whether `origin` is one of `http.allowed_origins`, read without a list made; the scheme and
    /// the host of an origin are compared without their case (RFC 6454 §4).
    pub(crate) fn admits_origin(&self, origin: &str) -> bool {
        self.allowed_origins.values().iter().any(
            |value| matches!(value, SettingValue::Text(text) if text.eq_ignore_ascii_case(origin)),
        )
    }

    /// `http.max_connections`.
    pub(crate) fn max_connections(&self) -> u64 {
        u64::from(self.max_connections)
    }

    /// `http.idle_timeout_ms`.
    pub(crate) fn idle_timeout(&self) -> Duration {
        Duration::from_millis(u64::from(self.idle_timeout_ms))
    }

    /// The defaults, `http.idle_timeout_ms` at the longest it allows: far above a wait of a test,
    /// so that a silent connection is never ended by it.
    #[cfg(test)]
    pub(crate) fn idle_the_longest() -> Self {
        Self {
            idle_timeout_ms: IDLE_TIMEOUT_MS_MOST,
            ..Self::default()
        }
    }

    /// `http.local_sources`.
    pub(crate) fn local_sources(&self) -> usize {
        usize::try_from(self.local_sources).unwrap_or(usize::MAX)
    }

    /// `http.accept_retry_ms`.
    pub(crate) fn accept_retry(&self) -> Duration {
        Duration::from_millis(u64::from(self.accept_retry_ms))
    }

    /// `http.rate_window_s`.
    pub(crate) fn rate_window(&self) -> Duration {
        Duration::from_secs(self.rate_window_s.into())
    }

    /// The requests of a connection over that time: `http.max_requests_per_s` for each second.
    pub(crate) fn requests_per_window(&self) -> u32 {
        self.max_requests_per_s.saturating_mul(self.rate_window_s)
    }

    /// The scopes of a connection of HTTP, read by the one rule of `mcp.*`
    /// (`McpSettings::grants`): `approve` never given.
    pub(crate) fn grants(&self) -> Grants {
        let granted: Vec<Effect> = self
            .grants
            .iter()
            .filter_map(GrantedScope::effect)
            .collect();
        let admin = self.grants.iter().any(|scope| scope.effect().is_none());
        let confirmed: Vec<Effect> = self
            .confirm_classes
            .iter()
            .map(ConfirmedClass::effect)
            .collect();
        t3dd_mcp::McpSettings::default()
            .with_grants(&granted, admin, &confirmed)
            .grants()
    }
}

/// The sets the tool declares or serves: its own (`cli.*`, `cli.provider.*`, `http.*`), `mcp.*`
/// and `utcp.*` of the surfaces it serves, and `link.*` (the private folder where it finds the
/// hosts, read with the same sources as a host reads it).
static OWN_SETS: &[&SettingSetDecl] = &[
    CliSettings::DECL,
    ProviderSettings::DECL,
    HttpSettings::DECL,
    t3dd_mcp::McpSettings::DECL,
    t3dd_utcp::UtcpSettings::DECL,
    t3dd_link::LinkSettings::DECL,
];

/// Every set the tool inscribes besides those of the facade: its own ([`OWN_SETS`]), then the
/// sets `project.*` of the tools of a project, taken as `t3dd_project_settings::SETTING_SETS`
/// lists them, never written twice, and those of the build of the shaders. Made once per process.
pub(crate) fn tool_sets() -> &'static [&'static SettingSetDecl] {
    static SETS: std::sync::OnceLock<Vec<&'static SettingSetDecl>> = std::sync::OnceLock::new();
    SETS.get_or_init(|| {
        [
            OWN_SETS,
            t3dd_project_settings::SETTING_SETS,
            t3dd_shader_build::settings::SETTING_SETS,
        ]
        .concat()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No set is inscribed twice: none of the tool's own is also a set of the tools of a project.
    #[test]
    fn no_set_is_inscribed_twice() {
        let sets = tool_sets();
        for (at, set) in sets.iter().enumerate() {
            assert!(
                !sets[..at].iter().any(|known| known.domain == set.domain),
                "{} is inscribed twice",
                set.domain
            );
        }
    }

    /// The defaults read as the design writes them.
    #[test]
    fn the_defaults_are_those_of_the_design() {
        let cli = CliSettings::default();
        assert_eq!(cli.output(), OutputMode::Auto);
        assert_eq!(cli.color(), ColorMode::Auto);
        assert_eq!(cli.call_timeout(), Duration::from_secs(60));
        assert_eq!(cli.longest_host_wait_ms(), 59_000);
        assert_eq!(cli.catalog_retry(), Duration::from_secs(1));
        let provider = ProviderSettings::default().call_settings();
        assert_eq!(provider.call_wait, Duration::from_secs(600));
        assert_eq!(provider.call_wait_setting, CALL_WAIT_SETTING);
        assert_eq!(provider.error_tail_bytes, 4_096);
        assert_eq!(provider.stopped_look, Duration::from_millis(100));
        let http = HttpSettings::default();
        assert_eq!(http.port(), 0);
        assert!(http.allowed_origins().is_empty());
        let grants = http.grants();
        assert!(grants.grants(Effect::Persist) && !grants.grants(Effect::Destroy));
        assert!(grants.confirms(Effect::Destroy) && !grants.admin() && !grants.approve());
    }

    /// A margin as long as the deadline leaves the least wait, never a wait at zero called again
    /// at once (A9).
    #[test]
    fn a_margin_past_the_deadline_leaves_the_least_wait() {
        let cli = CliSettings {
            call_timeout_ms: 1_000,
            timeout_margin_ms: 60_000,
            ..CliSettings::default()
        };
        assert_eq!(cli.longest_host_wait_ms(), TIMEOUT_MARGIN_MS_LEAST);
    }

    /// An origin is admitted whatever the case of its scheme and its host.
    #[test]
    fn an_origin_is_compared_without_its_case() {
        let http = HttpSettings {
            allowed_origins: SettingList::of(&["http://Tools.Local".to_owned()]),
            ..HttpSettings::default()
        };
        assert!(http.admits_origin("HTTP://tools.local"));
        assert!(!http.admits_origin("http://tools.local.evil"));
    }

    /// `cli.catalog_cache_dir` is marked `admin`: the tool reads again what it finds there.
    #[test]
    fn the_folder_of_the_catalogues_is_marked_admin() {
        let marked = CliSettings::DECL
            .settings
            .iter()
            .find(|setting| setting.name == "cli.catalog_cache_dir")
            .map(|setting| setting.admin);
        assert_eq!(marked, Some(true));
    }
}
