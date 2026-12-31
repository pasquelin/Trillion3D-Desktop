//! The entry point of the host the editor carries
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md,
//! step 3): a terminal, MCP and UTCP reach the commands of the editor and those of the engine
//! through it, one registry, one gate, one catalogue. The bridge of the editor opens it on the
//! thread of the host once the window holds the main track (the first call of a client finds that
//! track open), on a dedicated thread of the scheduler of the host (`ServedBy::spawn_dedicated`),
//! as a host without a window opens its server, when the module `link` is on; it stops with the
//! bridge.
//!
//! The settings `link.*` it opens with are the host's, as its start resolved them; those that take
//! effect without a restart follow their changes. Nothing here runs on the thread of the window.

use std::cmp::Ordering;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use t3dd_base::TrackId;
use t3dd_base::sync::MutexThroughPoison as _;
use t3dd_command::{Effect, Grants, Registry};
use t3dd_engine::ServedBy;
use t3dd_link::{Endpoint, EndpointHandle, HostDescription, LinkDoorbell, LinkSettings};
use t3dd_reflect::value_as;

use crate::engine_host::{HostWake, WindowWaker};

/// What the entry point of a host opens with, kept for the one the editor opens itself once no
/// engine serves it ([`OwnEntry`]).
/// Its values follow those of the host while its own entry point serves: a scope taken back from the
/// agents stays taken back without an engine, and in the next one.
#[derive(Clone)]
pub(crate) struct EntryValues(Arc<Mutex<Kept>>);

/// How far a scope is allowed, the strictest first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    /// Not at all.
    Refused,
    /// Once a person confirms the call.
    OnceConfirmed,
    /// Without a question.
    Granted,
}

impl Level {
    /// What `Grants::admits` says.
    fn of(admitted: Option<bool>) -> Self {
        match admitted {
            None => Self::Refused,
            Some(true) => Self::OnceConfirmed,
            Some(false) => Self::Granted,
        }
    }
}

/// What [`EntryValues`] shares.
struct Kept {
    /// The settings as they stand.
    settings: LinkSettings,
    /// What the host allows the agents by the settings it started with.
    started: Grants,
    /// What the agents are allowed at most, by what was taken back while the hosts before served.
    limit: Grants,
}

impl Kept {
    /// What the agents of the next host are allowed at most: a scope taken back since this one
    /// started, or before and not given again since. Neither what the person added nor what this
    /// host refuses by the settings it started with is in it.
    fn next_limit(&self) -> Grants {
        let now = self.settings.grants_of(false);
        let opened = self.started.within(self.limit);
        // What follows for a scope, by its levels: unchanged, taken back, or given again.
        let follows = |now: Level, opened: Level, limit: Level| match now.cmp(&opened) {
            Ordering::Equal => limit,
            Ordering::Less => now,
            Ordering::Greater => limit.max(now),
        };
        let mut next = Grants::NONE;
        for effect in Effect::ALL {
            let level = |grants: Grants| Level::of(grants.admits(effect));
            next = match follows(level(now), level(opened), level(self.limit)) {
                Level::Refused => next,
                Level::OnceConfirmed => next.under_confirmation(effect),
                Level::Granted => next.grant(effect),
            };
        }
        let admin = |grants: Grants| Level::of(grants.admin().then_some(false));
        let admin = follows(admin(now), admin(opened), admin(self.limit)) == Level::Granted;
        if admin { next.grant_admin() } else { next }
    }
}

impl EntryValues {
    /// The defaults, the private folder `dir`.
    #[cfg(test)]
    pub(crate) fn in_folder(dir: String) -> Self {
        Self::started_with(LinkSettings::default().with_socket_dir(dir))
    }

    /// Those of a host started with `settings`, nothing taken back before.
    fn started_with(settings: LinkSettings) -> Self {
        Self(Arc::new(Mutex::new(Kept {
            started: settings.grants_of(false),
            limit: Grants::NONE.grant_all().grant_admin(),
            settings,
        })))
    }

    /// Those the start of the host `served` resolved; none when its module `link` is off.
    pub(crate) fn of(served: &ServedBy) -> Option<Self> {
        if !served.module_initially_on(t3dd_link::MODULE_NAME) {
            return None;
        }
        served
            .resolved(LinkSettings::DECL)
            .and_then(value_as::<LinkSettings>)
            .cloned()
            .map(Self::started_with)
    }

    /// The agents are allowed no more than what was taken back from them until the host of `before`
    /// left ([`Kept::next_limit`]). Before the entry point opens.
    pub(crate) fn keep_within(&self, before: &Self) {
        let limit = before.0.locked().next_limit();
        let mut kept = self.0.locked();
        kept.limit = limit;
        kept.settings = kept.settings.clone().agents_within(limit);
    }

    /// What the host is to be told, each setting with its value, for its own settings to say what
    /// these allow the agents; none when they say it already.
    pub(crate) fn taken_back(&self) -> Option<Vec<(&'static str, String)>> {
        let kept = self.0.locked();
        (kept.settings.grants_of(false) != kept.started).then(|| kept.settings.agents_said())
    }

    /// The values the next opening takes.
    fn now(&self) -> LinkSettings {
        self.0.locked().settings.clone()
    }

    /// The host changed them to `settings`. The private folder stays the one the host opened, where
    /// a program attached looks for the process again.
    fn follow(&self, settings: &LinkSettings) {
        let mut kept = self.0.locked();
        let dir = kept.settings.socket_dir();
        let dir = dir.map_or_else(String::new, |dir| dir.to_string_lossy().into_owned());
        kept.settings = settings.clone().with_socket_dir(dir);
    }
}

/// The doorbell of the entry point of `registry`, installed in it: one for its whole life.
fn doorbell_of(registry: &Arc<Registry>) -> Result<Arc<LinkDoorbell>, String> {
    let doorbell = LinkDoorbell::new().map_err(|error| format!("its doorbell: {error}"))?;
    doorbell
        .install_in(registry)
        .map_err(|error| format!("its doorbell in the registry: {error}"))?;
    Ok(Arc::new(doorbell))
}

/// The entry point of `registry` open, not served yet; its `doorbell` outlives it.
fn endpoint_of(
    registry: &Arc<Registry>,
    settings: &LinkSettings,
    doorbell: &LinkDoorbell,
) -> Result<Endpoint, String> {
    let host = HostDescription::of(registry);
    Endpoint::open(Arc::clone(registry), settings, &host, doorbell)
        .map_err(|error| format!("its socket: {error}"))
}

/// What the thread of the entry point runs: `endpoint` served until it is stopped, `doorbell` kept
/// until then, its end told to the window by `told`.
fn served_to_its_end(
    endpoint: Endpoint,
    doorbell: Arc<LinkDoorbell>,
    told: Arc<HostWake>,
) -> impl FnOnce() + Send + 'static {
    move || {
        // The doorbell lives as long as the thread that serves: the loop it lent goes back to it.
        let _doorbell = doorbell;
        if let Err(error) = endpoint.serve() {
            t3dd_base::say_error!("t3dd-editor: the entry point of the host stopped: {error}");
        }
        told.set_link_open(false);
    }
}

/// The entry point of the registry the editor made itself, on a thread of its own, while no engine
/// serves it: a program reads there why its project did not open, and asks another. Gone, its files
/// are removed and its thread ended: the one of the next engine takes the same names.
pub(crate) struct OwnEntry {
    registry: Arc<Registry>,
    /// Installed in the registry for its whole life, which takes one: kept from a time to the next.
    doorbell: Arc<LinkDoorbell>,
    /// What serves it now, if it is open.
    serving: Option<(EndpointHandle, std::thread::JoinHandle<()>)>,
}

impl OwnEntry {
    /// The entry point of `registry`, whose track the calling thread plays, not open yet
    /// ([`Self::open`]); a call wakes the loop by `state`.
    pub(crate) fn of(registry: &Arc<Registry>, state: &Arc<HostWake>) -> Result<Self, String> {
        let _first =
            registry.set_track_waker(TrackId::MAIN, Box::new(WindowWaker(Arc::clone(state))));
        Ok(Self {
            registry: Arc::clone(registry),
            doorbell: doorbell_of(registry)?,
            serving: None,
        })
    }

    /// Whether it is the one of `registry`: its doorbell then serves again.
    pub(crate) fn is_of(&self, registry: &Arc<Registry>) -> bool {
        Arc::ptr_eq(&self.registry, registry)
    }

    /// Opens it on `values`, `state` told whether it serves; refused, it may be opened again. Off
    /// the images: it touches files and starts a thread.
    pub(crate) fn open(
        &mut self,
        values: &EntryValues,
        state: &Arc<HostWake>,
    ) -> Result<(), String> {
        self.close();
        let endpoint = endpoint_of(&self.registry, &values.now(), &self.doorbell)?;
        let handle = endpoint.handle();
        state.set_link_open(true);
        let serve = served_to_its_end(endpoint, Arc::clone(&self.doorbell), Arc::clone(state));
        let thread = std::thread::Builder::new()
            .name(t3dd_link::THREAD_NAME.to_owned())
            .spawn(serve)
            .map_err(|error| {
                state.set_link_open(false);
                format!("its thread: {error}")
            })?;
        self.serving = Some((handle, thread));
        Ok(())
    }

    /// Whether it is open.
    pub(crate) fn serves(&self) -> bool {
        self.serving.is_some()
    }

    /// Closes it: its connections cut, its files gone, its thread joined.
    pub(crate) fn close(&mut self) {
        if let Some((handle, thread)) = self.serving.take() {
            handle.stop();
            let _ended = thread.join();
            self.registry.end_accords();
        }
    }
}

impl Drop for OwnEntry {
    fn drop(&mut self) {
        self.close();
    }
}

/// The entry point open and served on its thread: stopped when it goes, its files then gone and its
/// thread ended. The host does not wait for that thread, and the entry point opened next takes the
/// same names: one still ending would remove its files.
pub(crate) struct LinkServing {
    handle: EndpointHandle,
    /// Disconnected once the thread served to its end.
    ended: Receiver<()>,
}

impl LinkServing {
    /// Opens the entry point of the host `served` and serves it on a dedicated thread: its doorbell
    /// installed in the registry, its private folder, its token, its socket and its announcement
    /// made; the values of `link.*` the host holds, `values`, and their changes followed; whether it
    /// serves told to the window by `state`, which it wakes. Off the images: it touches files and
    /// starts a thread. None when `module.link.initial_state` switches the module off: nothing
    /// made, no thread, no socket, no file (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Why it did not open,
    /// otherwise.
    pub(crate) fn open(
        served: &ServedBy,
        values: Option<&EntryValues>,
        state: &Arc<HostWake>,
    ) -> Result<Option<Self>, String> {
        if !served.module_initially_on(t3dd_link::MODULE_NAME) {
            return Ok(None);
        }
        let values = values.ok_or("the host holds no values of the settings link.*")?;
        let registry = served.commands();
        let doorbell = doorbell_of(&registry)?;
        let endpoint = endpoint_of(&registry, &values.now(), &doorbell)?;
        let handle = endpoint.handle();
        // The values that take effect without a restart reach the loop of the entry point as the
        // host changes them; the others wait for the next opening, as the declaration says.
        let (live, kept) = (handle.clone(), values.clone());
        let followed = served.follow(
            LinkSettings::DECL,
            Box::new(move |values| {
                if let Some(settings) = value_as::<LinkSettings>(values) {
                    live.set_live(settings);
                    kept.follow(settings);
                }
            }),
        );
        if !followed {
            t3dd_base::say_error!(
                "t3dd-editor: the entry point does not follow the settings link.*: a change waits \
                 for its next opening"
            );
        }
        // Said open before its thread starts, said cut when its loop ends: a loop that ends at once
        // never leaves the window saying it serves.
        state.set_link_open(true);
        let (ends, ended) = channel();
        let serve = served_to_its_end(endpoint, doorbell, Arc::clone(state));
        served
            .spawn_dedicated(
                t3dd_link::THREAD_NAME,
                Box::new(move || {
                    let _ends: Sender<()> = ends;
                    serve();
                }),
            )
            .map_err(|error| {
                state.set_link_open(false);
                format!("its thread: {}", t3dd_engine::error_text(&error))
            })?;
        Ok(Some(Self { handle, ended }))
    }
}

impl Drop for LinkServing {
    /// The entry point stops: every connection closed, its files removed, its thread ended. Waited
    /// for on the thread of the bridge, whose own end the editor bounds.
    fn drop(&mut self) {
        self.handle.stop();
        // Nothing is sent: it returns as the other end goes.
        let _gone = self.ended.recv();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use serde_json::Value;
    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT};
    use t3dd_link::{ClientCall, ClientIdentity, HostAnnouncement, LinkClient};

    use crate::engine_host::{EDITOR_PROGRAM, EngineHostLink, HostStart, HostWake, arguments};
    use crate::session::{Host, PanelId, Session, StepRate};
    use crate::test_kit::HostTestFolder;

    /// Fixed (structure): the rate the steps of the session of the test are numbered at.
    const RATE_HZ: u32 = 120;

    /// The announcement of the host of this process under `runtime`, once its entry point wrote it.
    pub(crate) fn announcement_under(runtime: &Path) -> Option<PathBuf> {
        let name = t3dd_link::announcement_file_name(std::process::id());
        let mut folders = vec![runtime.to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).ok()?.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.file_name().is_some_and(|file| *file == *name) {
                    return Some(path);
                }
            }
        }
        None
    }

    /// The announcement of this process under `runtime`, once written whole: a client that reads it
    /// sooner looks again.
    pub(crate) fn announced_whole(runtime: &Path) -> Option<PathBuf> {
        announcement_under(runtime).filter(|path| HostAnnouncement::read(path).is_ok())
    }

    /// The envelope `bytes` a client read, as JSON.
    fn said(bytes: &[u8]) -> Value {
        match serde_json::from_slice(bytes) {
            Ok(value) => value,
            Err(error) => panic!("an envelope of the link is JSON: {error}"),
        }
    }

    /// What the host of `announcement` answers a terminal that calls `name` with `args`.
    pub(crate) fn answered_by(announcement: &Path, name: &str, args: &str) -> Value {
        answered_to(true, announcement, (name, args))
    }

    /// What the host of `announcement` answers an agent that calls `name` with `args`.
    pub(crate) fn answered_to_agent(announcement: &Path, name: &str, args: &str) -> Value {
        answered_to(false, announcement, (name, args))
    }

    /// The connection of the agent of the secret `key`, as a client says it on each of its own.
    pub(crate) fn client_of(key: &str, announcement: &Path) -> LinkClient {
        let session = t3dd_command::ClientSession { key: key.into() };
        attached((false, Some(session)), None, announcement)
    }

    /// The connection of the agent of the secret `key` held to `scopes`: that of a client of MCP.
    pub(crate) fn client_of_mcp(
        key: &str,
        scopes: t3dd_command::Grants,
        announcement: &Path,
    ) -> LinkClient {
        let session = t3dd_command::ClientSession { key: key.into() };
        attached((false, Some(session)), Some(scopes), announcement)
    }

    /// The connection of an agent held to `scopes`, as the tool holds that of each of its surfaces;
    /// to none, as a direct one.
    pub(crate) fn client_held_to(
        scopes: Option<t3dd_command::Grants>,
        announcement: &Path,
    ) -> LinkClient {
        attached((false, None), scopes, announcement)
    }

    /// What the host of `announcement` answers a call, of a terminal or of an agent.
    fn answered_to(terminal: bool, announcement: &Path, (name, args): (&str, &str)) -> Value {
        answered_on(
            &mut attached((terminal, None), None, announcement),
            name,
            args,
        )
    }

    /// A connection to the host of `announcement`, of a terminal or of an agent, with its session,
    /// held to `scopes`.
    fn attached(
        (terminal, session): (bool, Option<t3dd_command::ClientSession>),
        scopes: Option<t3dd_command::Grants>,
        announcement: &Path,
    ) -> LinkClient {
        let attached = HostAnnouncement::read(announcement).and_then(|announcement| {
            let token = announcement.read_token()?;
            let identity = ClientIdentity {
                client: String::from("client of the test"),
                terminal,
                session,
                scopes,
                ..ClientIdentity::default()
            };
            let client = LinkClient::attach_as(&announcement, &token, &identity)?;
            client.set_read_timeout(Some(TEST_WAIT_LIMIT))?;
            Ok(client)
        });
        attached.unwrap_or_else(|error| panic!("a client attaches: {error}"))
    }

    /// What the host answers to `name` with `args`, called on the connection `client`.
    pub(crate) fn answered_on(client: &mut LinkClient, name: &str, args: &str) -> Value {
        match client.call(&ClientCall::new(name, args)) {
            Ok(envelope) => said(&envelope),
            Err(error) => panic!("{name}: {error}"),
        }
    }

    /// What a terminal reads through the link, on its own thread: the commands of the domain
    /// `editor` the catalogue lists, the tools of MCP and of the manual of UTCP made from the
    /// catalogue it reads, the codes `error.list` gives, whether it describes `setting.set`, the
    /// state of the editor, and the answer of a panel opened from the terminal.
    struct Read {
        listed: Vec<String>,
        mcp_tools: Vec<String>,
        utcp_tools: Vec<String>,
        codes: Value,
        setting_set: Value,
        state: Value,
        opened: Value,
    }

    /// The host of a server of MCP that knows only the catalogue `catalog`, read by the link: what
    /// `tools/list` answers from. It is asked no call.
    struct CatalogOnly {
        catalog: Vec<u8>,
    }

    impl t3dd_mcp::McpHost for CatalogOnly {
        fn generation(&self) -> u64 {
            1
        }

        fn catalog(&self) -> Vec<u8> {
            self.catalog.clone()
        }

        fn call(&self, _call: &t3dd_mcp::HostCall<'_>) -> Vec<u8> {
            Vec::new()
        }
    }

    /// The names of the tools a server of MCP lists for the full catalogue `catalog`, every tool
    /// on one page.
    fn mcp_tools_of(catalog: &[u8]) -> Result<Vec<String>, String> {
        let settings = t3dd_mcp::McpSettings::default()
            .with_exposure(t3dd_mcp::Exposure::All)
            .with_list_page_size(mcp_page_most())
            .map_err(|refused| format!("{refused:?}"))?;
        let mut server = t3dd_mcp::McpServer::new(
            Box::new(CatalogOnly {
                catalog: catalog.to_vec(),
            }),
            settings,
        );
        let messages = [
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "protocolVersion": t3dd_mcp::PROTOCOL_WITH_INITIALIZE, "capabilities": {},
                "clientInfo": {"name": "test", "version": "1"}}}),
            serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}),
        ];
        let mut input = Vec::new();
        for message in &messages {
            input.extend(message.to_string().into_bytes());
            input.push(b'\n');
        }
        let mut written = Vec::new();
        t3dd_mcp::serve_lines(
            &mut server,
            Box::new(std::io::Cursor::new(input)),
            &mut written,
        )
        .map_err(|error| format!("the server of MCP: {error}"))?;
        let listed = written
            .split(|byte| *byte == b'\n')
            .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
            .find(|line| line["id"] == 2)
            .ok_or("no answer to tools/list")?;
        if listed["result"].get("nextCursor").is_some() {
            return Err(format!("every tool on one page: {listed}"));
        }
        Ok(names_of(&listed["result"]["tools"]))
    }

    /// The names of the tools of the manual of UTCP written for the full catalogue `catalog`.
    fn utcp_tools_of(catalog: &[u8]) -> Result<Vec<String>, String> {
        let endpoints = t3dd_utcp::UtcpEndpoints::new(
            t3dd_utcp::TemplateSet::NONE.with(t3dd_utcp::Template::Cli),
        )
        .with_system(t3dd_utcp::ClientSystem::Unix);
        let manual = t3dd_utcp::utcp_manual(catalog, &endpoints)
            .map_err(|refused| format!("the manual of UTCP: {refused:?}"))?;
        let manual: Value = serde_json::from_slice(manual.as_bytes())
            .map_err(|error| format!("the manual of UTCP is JSON: {error}"))?;
        Ok(names_of(&manual["tools"]))
    }

    /// The names of a list of tools.
    fn names_of(tools: &Value) -> Vec<String> {
        tools
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|tool| tool["name"].as_str().map(str::to_owned))
            .collect()
    }

    /// The most tools a page of a server of MCP holds, as `mcp.list_page_size` declares it: the
    /// whole catalogue of the editor on one page.
    fn mcp_page_most() -> u32 {
        let range = t3dd_mcp::McpSettings::LIST_PAGE_SIZE
            .decl()
            .and_then(|decl| decl.path.first())
            .and_then(|rank| usize::try_from(*rank).ok())
            .and_then(|rank| {
                <t3dd_mcp::McpSettings as t3dd_reflect::Reflected>::TYPE_DESC
                    .fields
                    .get(rank)
            })
            .and_then(|field| field.range);
        match range {
            Some(t3dd_reflect::NumericRange::Unsigned { max, .. }) => {
                t3dd_base::saturated_u32_of(max)
            }
            other => panic!("mcp.list_page_size has unsigned bounds: {other:?}"),
        }
    }

    /// A terminal attached to the host of `announcement` reads [`Read`].
    fn terminal_reads(announcement: &Path) -> Result<Read, String> {
        let announcement =
            HostAnnouncement::read(announcement).map_err(|error| format!("{error}"))?;
        let token = announcement
            .read_token()
            .map_err(|error| format!("{error}"))?;
        let identity = ClientIdentity {
            client: String::from("terminal of the test"),
            terminal: true,
            ..ClientIdentity::default()
        };
        let mut client = LinkClient::attach_as(&announcement, &token, &identity)
            .map_err(|error| format!("{error}"))?;
        let mut call = |name: &str, args: &str| {
            client
                .call(&ClientCall::new(name, args))
                .map(|envelope| said(&envelope))
                .map_err(|error| format!("{name}: {error}"))
        };
        let mut listed = Vec::new();
        let mut cursor = 0_u64;
        loop {
            let page = call(
                "command.list",
                &serde_json::json!({ "domain": "editor", "cursor": cursor }).to_string(),
            )?;
            for entry in page["result"]["commands"].as_array().into_iter().flatten() {
                listed.extend(entry["name"].as_str().map(str::to_owned));
            }
            cursor = page["result"]["next_cursor"].as_u64().unwrap_or(0);
            if cursor == 0 {
                break;
            }
        }
        // The catalogue whole, by the same link: what a server of MCP and a manual of UTCP are
        // made from.
        let catalog = call("command.get_catalog", r#"{"format":"full"}"#)?;
        let catalog = catalog["result"]["catalog"]
            .as_str()
            .ok_or_else(|| format!("the catalogue: {catalog}"))?
            .as_bytes()
            .to_vec();
        let mcp_tools = mcp_tools_of(&catalog)?;
        let utcp_tools = utcp_tools_of(&catalog)?;
        let codes = call("error.list", "{}")?;
        let setting_set = call("command.describe", r#"{"name":"setting.set"}"#)?;
        let state = call("editor.state.get", "{}")?;
        let log = PanelId::Log.rank();
        let opened = call(
            "editor.panel.set",
            &serde_json::json!({ "panel": log, "open": true }).to_string(),
        )?;
        Ok(Read {
            listed,
            mcp_tools,
            utcp_tools,
            codes,
            setting_set,
            state,
            opened,
        })
    }

    /// Plays the boundary of the main track the session holds, as the loop of the window does when
    /// a call wakes it, until `done`.
    fn play_until(host: &mut Host, session: &mut Session, done: &dyn Fn() -> bool) {
        let deadline = std::time::Instant::now() + TEST_WAIT_LIMIT;
        while !done() && std::time::Instant::now() < deadline {
            host.boundary(session);
            while let Some(answer) = host.answer() {
                host.give_back(answer);
            }
            std::thread::sleep(TEST_PAUSE);
        }
    }

    /// The host of the editor started on `folder` with the settings `given`, its main track held
    /// by the session of a window: what the window holds once it opened.
    struct Window {
        link: EngineHostLink,
        host: Host,
        session: Session,
        registry: Arc<t3dd_command::Registry>,
        wake: Arc<HostWake>,
    }

    /// Starts the host of the editor on `folder` with `given` and opens a session that holds its
    /// main track; the status bar says the link cut until then.
    fn held_by_the_window(folder: &HostTestFolder, given: &[(&str, String)]) -> Window {
        let wake = HostWake::new();
        let started = HostStart::begin(
            arguments(&folder.project(), given, &folder.facts_with_runtime()),
            (TEST_WAIT_LIMIT, TEST_WAIT_LIMIT),
            &crate::engine_settings::FOLLOWED,
            (Arc::clone(&wake), EDITOR_PROGRAM),
        )
        .join(TEST_WAIT_LIMIT);
        let (link, mut served) = match started {
            Ok(joined) => joined,
            Err(absent) => panic!("the host starts: {}", absent.why),
        };
        let Some(opener) = served.track.take() else {
            panic!("the editor holds the main track of its host");
        };
        let registry = Arc::clone(&served.commands);
        let settings = crate::engine_settings::EngineSettings::of_host(served.follows);
        let swarm = match crate::swarm::Swarm::new(crate::swarm::BASE_ENTITIES, Some(RATE_HZ)) {
            Ok(swarm) => swarm,
            Err(error) => panic!("a world: {error}"),
        };
        let rate = StepRate {
            hz: RATE_HZ,
            follows_assumed: false,
        };
        assert!(
            !wake.link_open(),
            "the status bar says the link cut until the window holds the track"
        );
        let (host, session) = match Host::open(swarm, (rate, settings), Some(opener), &wake) {
            Ok(opened) => opened,
            Err(error) => panic!("the session takes the track: {error}"),
        };
        Window {
            link,
            host,
            session,
            registry,
            wake,
        }
    }

    /// The entry point the editor opens itself takes the changes of the host, in the folder the host
    /// opened. Fault posed: the folder followed → a program attached no longer finds the editor.
    #[test]
    fn the_values_kept_follow_all_but_the_folder() {
        let kept = super::EntryValues::in_folder("/run/opened".to_owned());
        let changed = t3dd_link::LinkSettings::default().with_socket_dir("/run/other".to_owned());
        kept.follow(&changed);
        assert_eq!(kept.now().socket_dir(), Some(PathBuf::from("/run/opened")));
    }

    /// From one engine to the next, only what was taken back while an engine served is kept, until
    /// it is given again. Faults caught: what an engine refuses by the settings it started with
    /// kept in the next one; what was taken back lost past one engine; what is given again still
    /// refused.
    #[test]
    fn only_what_was_taken_back_goes_from_engine_to_engine() {
        use t3dd_command::{Effect, Grants};
        let given = t3dd_link::LinkSettings::default;
        let told = |limit: Grants| given().agents_within(limit);
        let all = Grants::NONE.grant_all().grant_admin();
        let without = |effect: Effect| {
            Effect::ALL
                .iter()
                .filter(|other| **other != effect)
                .fold(Grants::NONE, |grants, other| grants.grant(*other))
        };
        let edits =
            |values: &super::EntryValues| values.now().grants_of(false).grants(Effect::Edit);
        let after = |before: &super::EntryValues, settings| {
            let next = super::EntryValues::started_with(settings);
            next.keep_within(before);
            next
        };
        // Its own settings refuse to edit: nothing the person took back.
        let refuses = super::EntryValues::started_with(told(without(Effect::Edit)));
        assert!(!edits(&refuses));
        let first = after(&refuses, given());
        assert!(edits(&first), "of the project before alone");
        assert_eq!(first.taken_back(), None);
        // Taken back, then through an engine that refuses it by itself, to a third.
        first.follow(&told(without(Effect::Edit)));
        let second = after(&first, told(without(Effect::Edit)));
        assert_eq!(second.taken_back(), None, "it says so already");
        let third = after(&second, given());
        assert!(!edits(&third), "still taken back");
        assert!(third.taken_back().is_some());
        // Given again, once confirmed: not more in the next one, whatever this one started with.
        let once = without(Effect::Edit).under_confirmation(Effect::Edit);
        for starts in [given(), told(once), told(without(Effect::Edit))] {
            let asks = after(&third, starts);
            asks.follow(&told(once));
            let next = after(&asks, given()).now().grants_of(false);
            assert_eq!(next.admits(Effect::Edit), Some(true));
        }
        // Given again.
        third.follow(&told(all));
        assert!(edits(&after(&third, given())));
    }

    /// One registry in the process, reached by one link (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, step 3; T-PIL-3,
    /// C-8): the window takes the main track of the host and the entry point opens; a terminal
    /// attached to it lists every command of the editor in the one catalogue, finds each of them
    /// among the tools of MCP and of the manual of UTCP made from the catalogue it reads by that
    /// link, has `setting.set` described, reads `editor.state.get` and opens a panel the session
    /// then shows open; the session calls the registry of the host itself; the state the status
    /// bar shows is open while the entry point serves, cut once it stopped. Faults caught: the
    /// editor's own registry beside the host's (a command of the editor unknown to the terminal,
    /// or a registry that is not the host's); a command of the editor missing from one surface;
    /// the entry point never opened; a call of the terminal never played by the window; a status
    /// bar that says the link open when it is not, or cut when it serves.
    #[test]
    fn a_terminal_reaches_the_editor_and_the_host_by_one_link() {
        let mut turn = crate::test_kit::host_turn();
        let folder = turn.alone();
        let Window {
            link,
            mut host,
            mut session,
            registry,
            wake,
        } = held_by_the_window(&folder, &[]);
        assert!(
            std::ptr::eq(host.registry(), &*registry),
            "the session calls the registry of the host: one registry in the process"
        );
        let runtime = folder.runtime();
        let mut announced = None;
        let seen = crate::test_kit::until(|| {
            announced = announcement_under(&runtime);
            announced.is_some()
        });
        let Some(announcement) = announced.filter(|_| seen) else {
            panic!("the entry point of the host announced itself");
        };
        assert!(
            crate::test_kit::until(|| wake.link_open()),
            "the status bar says the link open while it serves"
        );
        let terminal = std::thread::spawn(move || terminal_reads(&announcement));
        play_until(&mut host, &mut session, &|| terminal.is_finished());
        let read = match terminal.join() {
            Ok(Ok(read)) => read,
            Ok(Err(why)) => panic!("the terminal reads: {why}"),
            Err(_) => panic!("the thread of the terminal ends"),
        };
        let mut declared: Vec<&str> = crate::command::commands::SET
            .commands
            .iter()
            .map(|decl| decl.name)
            .collect();
        declared.sort_unstable();
        let mut listed: Vec<&str> = read.listed.iter().map(String::as_str).collect();
        listed.sort_unstable();
        assert_eq!(listed, declared, "every command of the editor, by the link");
        for name in &declared {
            assert!(
                read.mcp_tools.iter().any(|tool| tool == name),
                "{name} is a tool of MCP"
            );
            assert!(
                read.utcp_tools.iter().any(|tool| tool == name),
                "{name} is a tool of the manual of UTCP"
            );
        }
        // The codes of the module `link` in the table of the host, entered by its declaration
        // (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
        let codes = read.codes["result"]["codes"].as_array();
        assert!(
            codes
                .into_iter()
                .flatten()
                .any(|entry| entry["code"] == t3dd_link::codes::WAKER_TAKEN.as_str()),
            "error.list names the codes of link: {}",
            read.codes
        );
        assert_eq!(
            read.setting_set["status"], "done",
            "setting.set by the same link: {}",
            read.setting_set
        );
        assert_eq!(read.state["status"], "done", "{}", read.state);
        assert_eq!(read.state["result"]["tool"], "move", "{}", read.state);
        assert_eq!(read.opened["status"], "done", "{}", read.opened);
        assert!(
            session.editor.open(PanelId::Log),
            "the panel the terminal opened is open"
        );
        drop((host, session));
        link.stop();
        assert!(
            crate::test_kit::until(|| !wake.link_open()),
            "the status bar says the link cut once its loop ended"
        );
    }

    /// A waker of the registry that wakes nothing: what the test of the switch of the module
    /// `link` installs after the stop, taken only when the entry point installed none.
    struct WakesNothing;

    impl t3dd_command::OutboundWaker for WakesNothing {
        fn wake(&self) {}
    }

    /// Whether the entry point of a host started with `module.link.initial_state` at `state`
    /// opened once the window held the track: its doorbell was installed in the registry, which
    /// then refuses another waker. Read after the stop, which the order to open came before; the
    /// window and its session held until then. When `serves` is said, the entry point is first seen
    /// serving, as the status bar says it.
    fn entry_point_opened(state: &str, serves: bool) -> bool {
        let mut turn = crate::test_kit::host_turn();
        let folder = turn.alone();
        let (head, tail) =
            t3dd_settings::key_template_parts(t3dd_module::ModuleStateSettings::INITIAL_STATE_NAME);
        let switch = format!("{head}{}{tail}", t3dd_link::MODULE_NAME.0);
        let Window {
            link,
            host: _host,
            session: _session,
            registry,
            wake,
        } = held_by_the_window(&folder, &[(switch.as_str(), String::from(state))]);
        if serves {
            assert!(
                crate::test_kit::until(|| wake.link_open()),
                "the entry point serves once the window holds the track"
            );
        }
        link.stop();
        !registry.set_waker(Box::new(WakesNothing))
    }

    /// The entry point follows the switch of its module (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`; rule 10 and
    /// DEC-101): `module.link.initial_state` off, nothing of it is made once the window holds the
    /// track; on, it opens. Fault caught: an entry point opened whatever its module says.
    #[test]
    fn the_entry_point_opens_only_when_its_module_is_on() {
        assert!(
            !entry_point_opened("off", false),
            "switched off, nothing opens"
        );
        assert!(entry_point_opened("on", true), "switched on, it opens");
    }

    /// What `editor.mcp_config.copy` copies names the folder of the project, which no other project has,
    /// never its name alone, which another may have (request 376). Fault this test is made to see: the
    /// name of the project copied.
    #[test]
    fn the_configuration_copied_names_the_folder_of_the_project() {
        let mut turn = crate::test_kit::host_turn();
        let folder = turn.alone();
        let Window {
            link,
            mut host,
            mut session,
            registry,
            ..
        } = held_by_the_window(&folder, &[]);
        let project = folder.project().to_string_lossy().into_owned();
        assert_ne!(registry.project(), project, "its name is not its folder");
        assert!(host.call_json("editor.mcp_config.copy", "{}").is_none());
        let copied = crate::test_kit::until(|| {
            host.boundary(&mut session);
            session.editor.copied.is_some()
        });
        assert!(copied, "the command is played");
        let text = session.editor.copied.take().unwrap_or_default();
        let config: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        assert_eq!(
            config["mcpServers"][t3dd_mcp::SERVER_NAME]["args"],
            serde_json::json!(["mcp", "--attach", project]),
            "{text}"
        );
        host.close_after(&mut session, |_, _| ());
        link.stop();
    }

    /// Fixed (structure): the calls of the burst of the tests of the close.
    const BURST: usize = 8;

    /// Fixed (structure): the budget of a boundary at its least, one nanosecond (a thousandth of
    /// a step of a microsecond): each boundary plays one call of the burst, the first, whatever
    /// the speed of the machine, so that the burst needs `BURST` boundaries.
    const LEAST_BUDGET: t3dd_command::BoundaryBudget = t3dd_command::BoundaryBudget {
        budget_permille: 1,
        ..t3dd_command::BoundaryBudget::with_defaults(1_000)
    };

    /// What the close of the editor did with a burst of `BURST` calls of a terminal waiting on
    /// the main track, each boundary held by the least budget: whether calls were left past
    /// `turns` boundaries, the answer of each call, in the order asked, and whether the panel
    /// the calls open is open.
    fn burst_at_the_close(turns: u32) -> (bool, Vec<Option<t3dd_base::ErrorCode>>, bool) {
        let mut turn = crate::test_kit::host_turn();
        let folder = turn.alone();
        let Window {
            mut link,
            host,
            mut session,
            ..
        } = held_by_the_window(&folder, &[]);
        let log = PanelId::Log.rank();
        let args = serde_json::json!({ "panel": log, "open": true }).to_string();
        let mut asked = Vec::new();
        for _ in 0..BURST {
            match link.call("editor.panel.set", &args) {
                t3dd_command::CallTicket::Queued(invocation) => asked.push(invocation),
                t3dd_command::CallTicket::Ready(envelope) => {
                    panic!("the call waits for a boundary: {:?}", envelope.error)
                }
            }
        }
        let mut host = host;
        host.set_budget(LEAST_BUDGET);
        let left = host.play_waiting(&mut session, turns);
        host.close_after(&mut session, |_, _| ());
        let mut came = Vec::new();
        let answered = crate::test_kit::until(|| {
            while let Some(envelope) = link.next_answer() {
                if asked.contains(&envelope.invocation) {
                    came.push(envelope);
                } else {
                    link.give_back(envelope);
                }
            }
            came.len() == asked.len()
        });
        assert!(answered, "every call of the burst is answered");
        let mut codes = Vec::new();
        for invocation in &asked {
            let at = came
                .iter()
                .position(|envelope| envelope.invocation == *invocation);
            let Some(envelope) = at.map(|at| came.swap_remove(at)) else {
                panic!("an answer for each call");
            };
            codes.push(envelope.error_code());
            link.give_back(envelope);
        }
        let open = session.editor.open(PanelId::Log);
        link.stop();
        (left, codes, open)
    }

    /// Calls of a terminal still waiting on the main track when the editor closes, a burst
    /// longer than a boundary plays, are played on the session, not refused (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md):
    /// its last boundaries, as many as calls wait within
    /// `editor.engine_host.close_boundaries`, then the track closed, then the host told to stop.
    /// Fault caught: a track closed before its last boundaries, or after one boundary only, a
    /// call answered `command.unavailable`.
    #[test]
    fn a_call_waiting_at_the_close_is_played_not_refused() {
        let turns = crate::settings::EngineHostSettings::default().close_boundaries;
        assert!(
            usize::try_from(turns).is_ok_and(|turns| turns >= BURST),
            "the default bound holds the burst"
        );
        let (left, codes, open) = burst_at_the_close(turns);
        assert!(!left, "no call left waiting");
        assert_eq!(
            codes,
            vec![None; BURST],
            "each call played on the session, not refused"
        );
        assert!(open, "the panel the calls opened is open");
    }

    /// Past `editor.engine_host.close_boundaries`, what still waits is answered by the closing of
    /// the track: with one boundary, the first call of the burst is played and every other, read by
    /// that boundary and cut by its budget, is answered that no track is open
    /// (`command.not_found`, as the closing answers each call a boundary holds), none left without
    /// an answer, and the close told that work was left. Fault caught: a bound not kept (more
    /// boundaries played than it says), a call left unanswered at the close, calls cut by the
    /// budget not counted as left.
    #[test]
    fn calls_past_the_bound_of_the_close_are_answered_by_the_closing() {
        let (left, codes, open) = burst_at_the_close(1);
        assert!(left, "calls still wait past one boundary");
        let mut expected = vec![Some(t3dd_command::codes::NOT_FOUND); BURST];
        expected[0] = None;
        assert_eq!(
            codes, expected,
            "the first played, the others answered by the closing"
        );
        assert!(open, "the call played opened the panel");
    }
}
