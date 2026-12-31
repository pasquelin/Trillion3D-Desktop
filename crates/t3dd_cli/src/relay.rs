//! The gate as the surfaces of the tool see it (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md §3.1, §3.9.2, §3.12;
//! docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2; docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2): [`ToolHost`] serves the commands of the tool's
//! domains by its own registry, and relays every other one to the host it is attached to. The
//! catalogue the surfaces read is the merge of the two, made once per pair of generations.
//!
//! **Who judges the scopes.** A call to the tool's registry goes through the gate of the
//! registry with the source of its surface (a local source of the scopes of the surface, or the
//! gate of MCP of `mcp.grants`): the registry judges it, a call by name, each step of a batch and
//! each line of a script too, and answers `needs_confirmation` for a class under confirmation. A
//! relayed call is judged here, before anything is sent, and the host is held to the same scopes:
//! the command it reaches and every command it holds — through each call by name, each step of a
//! batch, each line of a script given in its text — by the catalogue of the host; a command of no
//! class known is refused; a class under confirmation answers `needs_confirmation`, unless the host
//! shows its requests to a person: the call then waits there for her answer, that of a terminal too.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use t3dd_base::MessageTemplate;
use t3dd_command::grammar::{TOOL_NAME, domain_of, is_tool_domain};
use t3dd_command::{
    CALL_BY_NAME, Catalog, CatalogCommand, CommandError, Effect, Envelope, FORGETS_WORK, Grants,
    InvocationId, PERSON_COMMANDS, RUN_BATCH, Registry, Script, ScriptLine, Status,
    WrittenEnvelope, codes, take_catalog_commands,
};
use t3dd_link::{ClientCall, LinkError};
use t3dd_mcp::{HostCall, McpHost, McpSettings};
use t3dd_settings::SettingSetDecl;
use t3dd_utcp::{UtcpSettings, refusal_of};

use t3dd_base::sync::MutexThroughPoison;

use crate::codes::{HOST_PROJECT_NOT_OPENED, HOST_UNREACHABLE};
use crate::commands::tool_commands::HostListCommand;
use crate::local_gate::LiveGrants;
use crate::remote::RemoteHost;
use crate::settings::{CliSettings, HttpSettings};
use crate::terminal::DRY_RUN_FIELD;

/// Fixed (format): the command that replays a script, whose lines the tool judges.
pub(crate) const SCRIPT_RUN: &str = "script.run";
/// Fixed (format): the fields of the arguments of a call by name, of a step of a batch and of a
/// line of a script: the command, its arguments.
const NAME_FIELD: &str = "name";
/// Fixed (format): see [`NAME_FIELD`].
const ARGS_FIELD: &str = "args";
/// Fixed (format): the field by which the caller of `command.call`, `job.wait` or `event.read` says
/// how long it waits.
const WAIT_FIELD: &str = "wait_ms";
/// Fixed (format): the field by which the caller of `command.call` gives its key of request.
const KEY_FIELD: &str = t3dd_command::CALL_BY_NAME_KEY_FIELD;
/// Fixed (format): how the key of request of a call of the terminal starts, its rank after it.
const TERMINAL_KEY: &str = "terminal-";
/// Fixed (format): the field of the steps of `command.run_batch`.
const STEPS_FIELD: &str = "steps";
/// Fixed (format): the field of `script.run` that holds its text.
const SCRIPT_FIELD: &str = "script";
/// Fixed (format): the field of `script.run` that names it by its path.
const PATH_FIELD: &str = "path";
/// Fixed (format): the fields of the commands `setting.*` that name settings: one, several, a
/// beginning.
const SETTING_NAME_FIELDS: [&str; 3] = ["name", "names", "prefix"];
/// Fixed (format): the domain of the commands of the settings.
const SETTING_DOMAIN: &str = "setting";
/// Fixed (format): the command that opens another project in an editor, whose link is cut while its
/// engine starts, and the one that reads where the change is: the tool follows it to its end.
const PROJECT_OPEN: &str = "editor.project.open";
/// Fixed (format): the command that makes a project, then opens it as [`PROJECT_OPEN`] does.
const PROJECT_CREATE: &str = "editor.project.create";
/// Fixed (format): see [`PROJECT_OPEN`].
const PROJECT_CHANGE: &str = "editor.project.get_change";
/// Fixed (format): the fields of the result of [`PROJECT_CHANGE`] the tool reads: where the change
/// is, why the project did not open, and what to do about it.
const CHANGE_FIELDS: (&str, &str, &str) = ("state", "error", "remedy");
/// Fixed (text of a refusal): what to do when the editor says why alone.
const REMEDY_UNSAID: &str = "correct what it says";
/// Fixed (format): the number of the call that asked a change, in what the answer of that call gives
/// its reader and in what [`PROJECT_CHANGE`] answers.
const INVOCATION_FIELD: &str = "invocation";
/// Fixed (format): the states of [`PROJECT_CHANGE`] that end a change: the project open here; opened
/// in another editor, none being open here; not open.
const CHANGE_ENDS: (&str, &str, &str) = ("ready", "closed", "failed");
/// Fixed (format): the fields of an envelope the end of a change writes again: its status, and what
/// told the caller to read that end.
const STATUS_FIELD: &str = "status";
/// Fixed (format): see [`STATUS_FIELD`].
const HINT_FIELDS: [&str; 3] = ["hint", "hint_command", "hint_args"];
/// Fixed (structure): the sets of the settings the tool holds itself, whose domains its commands
/// `setting.*` read and write even with a host attached: those of its surfaces, read from their
/// declarations.
const TOOL_SURFACE_SETS: [&SettingSetDecl; 4] = [
    CliSettings::DECL,
    HttpSettings::DECL,
    UtcpSettings::DECL,
    McpSettings::DECL,
];

/// Where a call goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Route {
    /// The tool's registry.
    Tool,
    /// The host the tool is attached to.
    Host,
}

/// What a relayed command asks of the scopes of its caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Asks {
    effect: Effect,
    admin: bool,
}

/// What the host may wait for before it answers a relayed call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Waits {
    /// A person: the call changes something, and the host, when it shows her its requests, may ask
    /// her for reasons of its own (its classes under confirmation, a setting marked `admin`).
    person: bool,
    /// Her answer, most likely: a call of a terminal that destroys or leaves the project, or a script
    /// not read here.
    likely: bool,
    /// The end of the job of a call that reads (an image of the view, for one): its caller asks
    /// once and gets it.
    read: bool,
}

/// The catalogue of today, merged, and what the scopes of a relayed call are read against.
struct Merged {
    /// The pair of generations it was made for: the tool's, the host's.
    generations: (u64, u64),
    /// When it was made.
    made_at: Instant,
    /// Whether the catalogue of the host could not be read: kept, the tool's commands alone,
    /// until `cli.catalog_retry_ms` has passed.
    host_unread: bool,
    /// The catalogue, as JSON.
    bytes: Vec<u8>,
    /// What each command asks.
    asks: HashMap<String, Asks>,
}

impl Merged {
    /// Whether it is read again for the generations `generations`: at once for a new
    /// generation; for a catalogue of the host it could not read, or one read again for a name
    /// it lacks (`again`), once `retry` has passed since it was made.
    fn to_read_again(&self, generations: (u64, u64), retry: Duration, again: bool) -> bool {
        let waited = self.made_at.elapsed() >= retry;
        self.generations != generations || (waited && (self.host_unread || again))
    }
}

/// The gate of the tool: its registry, and the host it is attached to.
pub(crate) struct ToolHost {
    /// The gate of the registry of the tool, with the source of the surface.
    local: Box<dyn McpHost>,
    /// The registry of the tool: what writes the envelopes of the refusals made here.
    registry: Arc<Registry>,
    /// The host the tool is attached to.
    remote: Option<RemoteHost>,
    /// Where the catalogues of hosts are kept, by their fingerprints.
    cache: Option<std::path::PathBuf>,
    /// The scopes of the surface, judged here for what is relayed; `None`: those the link gives
    /// (a terminal, whose person the host knows by the greeting).
    surface_grants: Option<LiveGrants>,
    /// How long a catalogue of the host that could not be read is not read again.
    catalog_retry: Duration,
    /// The pause between two looks at a change of project (`cli.launch_look_ms`).
    change_look: Duration,
    /// Without a host: the refusal said for a command no registry of the tool knows.
    no_host: Option<CommandError>,
    merged: Mutex<Option<Arc<Merged>>>,
    /// The calls of the terminal sent with a key of request ([`Self::terminal_key`]).
    keyed: AtomicU64,
}

impl std::fmt::Debug for ToolHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolHost")
            .field("remote", &self.remote)
            .field(
                "surface_grants",
                &self.surface_grants.as_ref().map(|grants| grants()),
            )
            .finish_non_exhaustive()
    }
}

/// The refusal of a call whose class is not granted to the surface.
static NOT_GRANTED: MessageTemplate = MessageTemplate::checked(
    "{command} is of the class {effect}, not granted to this connection",
    &["command", "effect"],
    Some("grant the class by the scopes of the surface (mcp.grants, http.grants) or by --grant"),
    Some(t3dd_settings::commands::commands::GetCommand::NAME),
);

/// The answer of a relayed call whose class waits for a person.
static TO_CONFIRM: MessageTemplate = MessageTemplate::checked(
    "{command} is of the class {effect}, which waits for a person on this connection",
    &["command", "effect"],
    Some(t3dd_base::joined_text!(
        "a person calls it from a terminal attached to the host (`",
        TOOL_NAME,
        " --attach <pid> call <command>`), which asks the confirmation there",
    )),
    Some(HostListCommand::NAME),
);

/// The refusal of a relayed call reserved to `admin`.
static NOT_ADMIN: MessageTemplate = MessageTemplate::checked(
    "{command} is reserved to admin, not granted to this connection",
    &["command"],
    Some(
        "grant admin by the scopes of the surface (mcp.grants, http.grants), or call it from a terminal",
    ),
    Some(t3dd_settings::commands::commands::GetCommand::NAME),
);

/// The refusal of a relayed call of no class known.
static NO_CLASS: MessageTemplate = MessageTemplate::checked(
    "{command} is in no catalogue the tool reads: its class is not known, and nothing is sent",
    &["command"],
    Some(t3dd_base::joined_text!(
        "`",
        t3dd_command::COMMAND_LIST,
        "` says the commands of the host"
    )),
    Some(t3dd_command::COMMAND_LIST),
);

/// The refusal of a script named by its path, whose calls the tool cannot read.
static SCRIPT_UNREAD: MessageTemplate = MessageTemplate::checked(
    "the script {path} is read by the host: the tool cannot judge its calls by the scopes of this connection",
    &["path"],
    Some("give the text of the script in the field script"),
    None,
);

/// The refusal of a script the tool cannot read, whose calls it cannot judge.
static SCRIPT_NOT_READ: MessageTemplate = MessageTemplate::checked(
    "the script given to script.run is not read, so its calls cannot be judged: {why}",
    &["why"],
    Some("give a script t3dd.script.v1: its header, then one call per line"),
    None,
);

/// The refusal of a call with no answer in time.
static NO_ANSWER: MessageTemplate = MessageTemplate::checked(
    "the host gave no answer to {command} within cli.call_timeout_ms, nor within the time a person \
     has to accept it once it is on her screen; it may still apply it",
    &["command"],
    Some("read the state before calling again, or raise cli.call_timeout_ms"),
    Some("job.list"),
);

/// The answer of a call a person accepted at the terminal, whose end the host did not keep for it.
static ACCEPTED_UNREAD: MessageTemplate = MessageTemplate::checked(
    "{command} was accepted and given to the host, which kept no answer for it: it may have run",
    &["command"],
    Some(
        "read the state before calling again; the host keeps answers with command.request_keys_kept above 0",
    ),
    Some("job.list"),
);

/// The answer of a call a person refused at the terminal, whose end the host did not keep for it.
static REFUSED_THERE: MessageTemplate = MessageTemplate::checked(
    "a person refused {command}: nothing is done",
    &["command"],
    None,
    None,
);

/// The refusal of a call longer than the host reads.
static TOO_LONG: MessageTemplate = MessageTemplate::checked(
    "the call of {command} is {bytes} bytes, past the {most} bytes the host reads: nothing was sent",
    &["command", "bytes", "most"],
    Some("make its arguments smaller, or raise link.max_message_bytes of the host"),
    None,
);

/// The refusal of a host that refused the call.
static REFUSED: MessageTemplate = MessageTemplate::checked(
    t3dd_base::joined_text!(
        "the host refused {command}: {code}",
        t3dd_base::CODE_SEPARATOR,
        "{message}"
    ),
    &["command", "code", "message"],
    None,
    None,
);

/// The end of a change of project that failed, with the remedy the editor gives. What reads the
/// change is named in the hint, as in [`CHANGE_CUT`].
static PROJECT_NOT_OPENED: MessageTemplate = MessageTemplate::checked(
    "the project did not open: {why}; to do: {remedy}",
    &["why", "remedy"],
    Some(t3dd_base::joined_text!(
        "read ",
        PROJECT_CHANGE,
        " for the file and the place of the fault, then call ",
        PROJECT_OPEN,
        " again, for this folder or another: the editor stays open meanwhile"
    )),
    None,
);

/// The link cut before the editor answered a change of project: its engine, which held the entry
/// point, may have left for that change. What reads the change is named in the hint: the registry of
/// the tool, which writes this refusal, does not know that command and would leave its name out.
static CHANGE_CUT: MessageTemplate = MessageTemplate::checked(
    "the link to the editor broke before {command} was answered: the project may be opening",
    &["command"],
    Some(t3dd_base::joined_text!(
        "call ",
        PROJECT_CHANGE,
        " to read where the change is before calling again"
    )),
    None,
);

/// The refusal of a host not reached.
static LOST: MessageTemplate = MessageTemplate::checked(
    "the host is not reached for {command}: {why}",
    &["command", "why"],
    Some(t3dd_base::joined_text!(
        "`",
        TOOL_NAME,
        " hosts` says which hosts answer"
    )),
    Some(HostListCommand::NAME),
);

/// The command a call reaches, through each `command.call` it names, and its arguments: its own
/// name and arguments for any other call. The arguments are read only for a command whose
/// arguments say where it goes or what it holds (`command.call`, `command.run_batch`,
/// `script.run`, `setting.*`): null for any other, which nothing here reads.
fn reached(name: &str, args: &str) -> (String, Value) {
    let read =
        matches!(name, CALL_BY_NAME | RUN_BATCH | SCRIPT_RUN) || domain_of(name) == SETTING_DOMAIN;
    let value = if read {
        serde_json::from_str::<Value>(args).unwrap_or(Value::Null)
    } else {
        Value::Null
    };
    reached_value(name.to_owned(), value)
}

/// [`reached`] on arguments read already.
fn reached_value(mut name: String, mut args: Value) -> (String, Value) {
    while name == CALL_BY_NAME {
        let Some(inner) = args.get(NAME_FIELD).and_then(Value::as_str) else {
            break;
        };
        let inner = inner.to_owned();
        args = args
            .get_mut(ARGS_FIELD)
            .map(Value::take)
            .unwrap_or_default();
        name = inner;
    }
    (name, args)
}

/// Whether the command `name` with `args` reads or writes only settings of the tool's surfaces:
/// a command `setting.*` whose every name and beginning is of [`TOOL_SETTING_DOMAINS`].
fn tool_setting_call(name: &str, args: &Value) -> bool {
    if domain_of(name) != SETTING_DOMAIN {
        return false;
    }
    let mut named = SETTING_NAME_FIELDS
        .iter()
        .filter_map(|field| args.get(*field))
        .flat_map(|value| match value {
            Value::String(text) => vec![text.as_str()],
            Value::Array(texts) => texts.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        })
        .peekable();
    named.peek().is_some()
        && named.all(|setting| {
            let domain = domain_of(setting);
            TOOL_SURFACE_SETS.iter().any(|set| set.domain == domain)
        })
}

/// Every command `name` with `args` reaches: itself, and what it holds — the command of a call
/// by name, each step of a batch, each line of a script given in its text —, each again.
///
/// # Errors
///
/// A script named by its path: its calls cannot be read here.
fn reached_names(name: &str, args: &Value, names: &mut Vec<String>) -> Result<(), CommandError> {
    names.push(name.to_owned());
    let inner = |name: &str, args: &Value, names: &mut Vec<String>| {
        // The arguments of a step or a line may be given as a text of JSON.
        match args {
            Value::String(text) => reached_names_in_text(name, text, names),
            other => reached_names(name, other, names),
        }
    };
    match name {
        CALL_BY_NAME => {
            if let Some(called) = args.get(NAME_FIELD).and_then(Value::as_str) {
                let called_args = args.get(ARGS_FIELD).unwrap_or(&Value::Null);
                inner(called, called_args, names)?;
            }
        }
        RUN_BATCH => {
            for step in args
                .get(STEPS_FIELD)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(called) = step.get(NAME_FIELD).and_then(Value::as_str) {
                    inner(called, step.get(ARGS_FIELD).unwrap_or(&Value::Null), names)?;
                }
            }
        }
        SCRIPT_RUN => {
            let text = args
                .get(SCRIPT_FIELD)
                .and_then(Value::as_str)
                .unwrap_or_default();
            let path = args
                .get(PATH_FIELD)
                .and_then(Value::as_str)
                .unwrap_or_default();
            if text.is_empty() && !path.is_empty() {
                return Err(refusal_of(
                    codes::PERMISSION_DENIED,
                    &SCRIPT_UNREAD,
                    vec![("path", path.to_owned())],
                ));
            }
            // A script the tool cannot read is refused here, never relayed unjudged.
            let script = Script::parse(text).map_err(|why| {
                refusal_of(
                    codes::INVALID_ARGUMENTS,
                    &SCRIPT_NOT_READ,
                    vec![("why", why.to_string())],
                )
            })?;
            for line in &script.lines {
                if let ScriptLine::Call(call) = line {
                    reached_names_in_text(&call.name, &call.args, names)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// [`reached_names`] on arguments given as a text of JSON; a text that is not JSON holds nothing.
fn reached_names_in_text(
    name: &str,
    args: &str,
    names: &mut Vec<String>,
) -> Result<(), CommandError> {
    let read = serde_json::from_str::<Value>(args).unwrap_or(Value::Null);
    reached_names(name, &read, names)
}

/// Whether the call of the arguments `args` forgets work not saved, itself or by what it holds, and
/// so waits for a person when there is some to lose, whatever its class. Read only when their text
/// names [`FORGETS_WORK`].
fn forgets_work(args: &str) -> bool {
    args.contains(FORGETS_WORK)
        && serde_json::from_str::<Value>(args).is_ok_and(|args| forgets(&args))
}

/// Whether `value` gives [`FORGETS_WORK`] anywhere, a text of JSON and the lines of a script too.
fn forgets(value: &Value) -> bool {
    match value {
        Value::Object(fields) => fields.iter().any(|(name, held)| match name.as_str() {
            FORGETS_WORK => t3dd_command::may_forget(held),
            _ => forgets(held),
        }),
        Value::Array(values) => values.iter().any(forgets),
        Value::String(text) => text.lines().any(forgets_work),
        _ => false,
    }
}

/// Whether the call of the arguments `args` only says what it would do.
fn is_dry_run(args: &str) -> bool {
    args.contains(DRY_RUN_FIELD)
        && serde_json::from_str::<Value>(args).is_ok_and(|args| args[DRY_RUN_FIELD] == true)
}

/// How long the host waits for the end of the job of a call that reads, of the arguments `args`:
/// what its caller asks, `most` at most; `most` for a caller that asks nothing, which reads the end
/// in one call.
fn read_wait(args: &str, most: Duration) -> Duration {
    let asked = args
        .contains(WAIT_FIELD)
        .then(|| serde_json::from_str::<Value>(args).ok()?[WAIT_FIELD].as_u64())
        .flatten();
    asked.map_or(most, |asked| Duration::from_millis(asked).min(most))
}

/// Whether `answer` says that its call waits for a person.
pub(crate) fn waits_for_a_person(answer: &[u8]) -> bool {
    let read = WrittenEnvelope::read(answer);
    let code = read.as_ref().and_then(WrittenEnvelope::error_code);
    code == Some(codes::NEEDS_CONFIRMATION.as_str())
}

/// What the terminal says before a call the host `pid` may ask a person about, for `wait` at most:
/// it says nothing else until she answers.
fn waits_there(pid: u32, wait: Duration) -> String {
    let seconds = wait.as_secs();
    format!(
        "if the host {pid} asks the person in front of it, this call waits for her answer, {seconds} s at most: answer in its window, or stop this call to take the question away"
    )
}

impl ToolHost {
    /// The gate of the tool over `local`, the gate of its registry `registry` with the source of
    /// the surface, attached to `remote` when given; the scopes `surface_grants` judged for what
    /// is relayed, when the surface is narrower than the link; the catalogues of hosts kept and
    /// read again as `cli` says (`cli.catalog_cache_dir`, `cli.catalog_retry_ms`). Without a
    /// host, a command no registry of the tool knows is refused by `no_host` (`host.none`, which
    /// says how to reach a host).
    pub(crate) fn new(
        local: Box<dyn McpHost>,
        registry: Arc<Registry>,
        remote: Option<RemoteHost>,
        surface_grants: Option<LiveGrants>,
        cli: &CliSettings,
        no_host: Option<CommandError>,
    ) -> Self {
        Self {
            local,
            registry,
            remote,
            cache: cli.catalog_cache_dir(),
            surface_grants,
            catalog_retry: cli.catalog_retry(),
            change_look: cli.launch_look(),
            no_host,
            merged: Mutex::new(None),
            keyed: AtomicU64::new(0),
        }
    }

    /// The host the tool is attached to.
    pub(crate) fn remote(&self) -> Option<&RemoteHost> {
        self.remote.as_ref()
    }

    /// Cuts every relayed call in flight, and every one after: what the tool does when it stops.
    pub(crate) fn close(&self) {
        if let Some(remote) = &self.remote {
            remote.cut();
        }
    }

    /// Where a call of the command `called` with `called_args` goes (what [`reached`] reads):
    /// the tool's registry for a command of the tool's domains (`host`, `http`, `utcp`, `mcp`,
    /// `cli`, `project`, and the provider `dev`), for a command `setting.*` of the settings of the
    /// tool's surfaces, or when the tool is attached to no host; the host otherwise. A call by name
    /// goes where the command it names goes.
    fn route_of(&self, called: &str, called_args: &Value) -> Route {
        if self.remote.is_none()
            || is_tool_domain(domain_of(called))
            || tool_setting_call(called, called_args)
        {
            Route::Tool
        } else {
            Route::Host
        }
    }

    /// `call` sent where it goes, and where that is: the registry that answered it, for
    /// `job.wait`. Its arguments are read once.
    pub(crate) fn call_routed(&self, call: &HostCall<'_>) -> (Route, Vec<u8>) {
        self.call_routed_with(call, &|call| self.local.call(call))
    }

    /// [`Self::call_routed`], a call the tool's registry answers given to `local` (the terminal:
    /// its gate, which asks a person the confirmation).
    pub(crate) fn call_routed_with(
        &self,
        call: &HostCall<'_>,
        local: &dyn Fn(&HostCall<'_>) -> Vec<u8>,
    ) -> (Route, Vec<u8>) {
        // No host and no refusal for one: the gate of the registry answers, nothing is read here.
        if self.remote.is_none() && self.no_host.is_none() {
            return (Route::Tool, local(call));
        }
        let (called, called_args) = reached(call.name, call.args);
        let route = self.route_of(&called, &called_args);
        let answer = self
            .answered_here(route, call, &called, &called_args)
            .unwrap_or_else(|| local(call));
        (route, answer)
    }

    /// The catalogue of today, merged when a generation changed, or read again when `again` and
    /// it was made longer ago than `cli.catalog_retry_ms`. A catalogue of the host that could not
    /// be read is kept, with the tool's commands alone, until that wait has passed (C11). The lock is never held
    /// while the host is asked: two calls that find it stale at once may both merge, and the last
    /// one is kept.
    fn merged(&self, again: bool) -> Arc<Merged> {
        let generations = (
            self.local.generation(),
            self.remote.as_ref().map_or(0, RemoteHost::generation),
        );
        if let Some(today) = self.merged.locked().as_ref()
            && !today.to_read_again(generations, self.catalog_retry, again)
        {
            return Arc::clone(today);
        }
        let local = self.local.catalog();
        let made = match &self.remote {
            None => merge(local, None, generations),
            Some(remote) => match remote.catalog(self.cache.as_deref()) {
                Ok(host) => merge(local, Some(&host), generations),
                Err(error) => {
                    t3dd_journal::journal!(
                        warn,
                        crate::CHANNEL,
                        "the catalogue of the host is not read ({}): the tool lists its own commands only, and reads it again after cli.catalog_retry_ms",
                        error.to_string().as_str()
                    );
                    Merged {
                        host_unread: true,
                        ..merge(local, None, generations)
                    }
                }
            },
        };
        let made = Arc::new(made);
        *self.merged.locked() = Some(Arc::clone(&made));
        made
    }

    /// What `name` asks of its caller, as the catalogue `merged` says it; the catalogue read
    /// again once when it names no such command (a command the host added since it was read),
    /// and kept in `merged` for the next names.
    fn asks(&self, merged: &mut Arc<Merged>, name: &str) -> Option<Asks> {
        if let Some(asks) = merged.asks.get(name) {
            return Some(*asks);
        }
        *merged = self.merged(true);
        merged.asks.get(name).copied()
    }

    /// The envelope of a call cut by the link or by a stop of the tool: `link.interrupted`.
    pub(crate) fn interrupted(&self) -> Vec<u8> {
        Envelope::link_interrupted(InvocationId::NONE)
            .to_json(&self.registry)
            .into_bytes()
    }

    /// The envelope of a refusal made by the tool, of no call.
    pub(crate) fn refused(&self, error: CommandError) -> Vec<u8> {
        refusal_envelope(&self.registry, error)
    }

    /// The refusal of a relayed call of `name` with `args` by the scopes of the surface, when they
    /// do not admit it or a command it holds; else what the host may wait for. A class under
    /// confirmation goes to a host that shows it to a person, which judges it by the same scopes.
    fn judged(&self, name: &str, args: &Value) -> Result<Waits, CommandError> {
        let Some(grants) = self.surface_grants.as_ref().map(|grants| grants()) else {
            return Ok(self.waits_of_terminal(name, args));
        };
        if let Some(remote) = &self.remote {
            remote.hold_to(grants);
        }
        let asks_person = || {
            let wait = self.remote.as_ref().map(RemoteHost::person_wait_now);
            wait.flatten().is_some()
        };
        let mut waits = Waits {
            read: true,
            ..Waits::default()
        };
        let mut names = Vec::new();
        reached_names(name, args, &mut names)?;
        let mut merged = self.merged(false);
        for called in names {
            let Some(asks) = self.asks(&mut merged, &called) else {
                return Err(refusal_of(
                    codes::PERMISSION_DENIED,
                    &NO_CLASS,
                    vec![("command", called)],
                ));
            };
            let effect = asks.effect.as_str().to_owned();
            waits.read &= asks.effect == Effect::Observe;
            waits.person |= asks.effect != Effect::Observe;
            match grants.admits(asks.effect) {
                Some(false) => {}
                Some(true) if asks_person() => waits.person = true,
                Some(true) => {
                    return Err(refusal_of(
                        codes::NEEDS_CONFIRMATION,
                        &TO_CONFIRM,
                        vec![("command", called), ("effect", effect)],
                    ));
                }
                None => {
                    return Err(refusal_of(
                        codes::PERMISSION_DENIED,
                        &NOT_GRANTED,
                        vec![("command", called), ("effect", effect)],
                    ));
                }
            }
            if asks.admin && !grants.admin() {
                return Err(refusal_of(
                    codes::PERMISSION_DENIED,
                    &NOT_ADMIN,
                    vec![("command", called)],
                ));
            }
        }
        Ok(waits)
    }

    /// What the host may wait for before it answers a call of a terminal, `name` with `args`: the
    /// person in front of it for any call that changes something. The tool ends with its answer, and
    /// what it asked goes with its connection: answered before her, she could never accept it. The
    /// host waits for a client that says its scopes: all of them, which leaves the terminal those the
    /// link gives it, less `approve` — so a call that answers for a program says none.
    fn waits_of_terminal(&self, name: &str, args: &Value) -> Waits {
        let mut names = Vec::new();
        // A script named by its path is not read here: it may ask.
        let unread = reached_names(name, args, &mut names).is_err();
        let merged = self.merged(false);
        let effect = |name: &String| merged.asks.get(name).map(|asks| asks.effect);
        let reads = |name: &String| effect(name) == Some(Effect::Observe);
        let destroys =
            |name: &String| matches!(effect(name), Some(Effect::Destroy | Effect::External));
        let answers = |name: &String| PERSON_COMMANDS.contains(&name.as_str());
        let person = !names.iter().any(answers) && (unread || !names.iter().all(reads));
        if let Some(remote) = self.remote.as_ref().filter(|_| person) {
            remote.hold_to(Grants::NONE.grant_all().grant_admin());
        }
        Waits {
            person,
            likely: person && (unread || names.iter().any(destroys)),
            read: false,
        }
    }

    /// Relays `call` to `remote`, judged first by the scopes of the surface through the command
    /// `called` it reaches, with `called_args`. A call its client cancelled before it is sent is
    /// never sent, and answers nothing. Once sent, one a person has not accepted is taken away from
    /// her ([`RemoteHost::cancel`]); the job of any other, which its answer names, is cancelled by
    /// `job.cancel`, which the server of MCP calls and which is relayed as any call.
    fn relay(
        &self,
        remote: &RemoteHost,
        call: &HostCall<'_>,
        called: &str,
        called_args: &Value,
    ) -> Vec<u8> {
        let waits = match self.judged(called, called_args) {
            Ok(waits) => waits,
            Err(refused) => return self.refused(refused),
        };
        if call
            .cancelled
            .is_some_and(|cancelled| cancelled.load(std::sync::atomic::Ordering::Acquire))
        {
            return Vec::new();
        }
        // Asked before the call: refused at once, its request would come twice on her screen.
        if waits.person
            && (waits.likely || forgets_work(call.args))
            && !is_dry_run(call.args)
            && let Some(wait) = remote.person_wait_now()
            && self.surface_grants.is_none()
        {
            t3dd_base::say_error!("{}", waits_there(remote.announcement().pid, wait));
        }
        let read = if waits.read {
            read_wait(call.args, remote.timeout())
        } else {
            Duration::ZERO
        };
        let sent = ClientCall {
            wait_ms: t3dd_base::saturated_u32_of_u128(read.as_millis()),
            client: call.client,
            session: call.session,
            ..ClientCall::new(call.name, call.args)
        };
        let nobody = remote.person_wait().is_none();
        // Nobody in front of the host: the person at the terminal may be asked, and the call is
        // asked again under its key for its answer.
        let key = (nobody && waits.person && self.surface_grants.is_none()).then(|| {
            self.keyed.fetch_add(1, Ordering::Relaxed);
            self.terminal_key(call)
        });
        let keyed = ClientCall {
            request_key: key.as_ref().and_then(Option::as_deref),
            ..sent
        };
        let mut answer = remote.call_waiting(&keyed, read, call.cancelled);
        // An editor reached before its window: it did nothing but show its request, on a connection
        // that does not wait for her. Let go of with that connection, the call is made again on one
        // that does: what she accepts is done for its caller.
        if nobody
            && waits.person
            && answer
                .as_ref()
                .is_ok_and(|answer| waits_for_a_person(answer))
            && remote.person_wait_now().is_some()
        {
            answer = remote.call_waiting(&sent, read, call.cancelled);
        }
        match answer {
            Ok(envelope) if changes_project(called) => self.change_followed(remote, call, envelope),
            Ok(envelope) => envelope,
            Err(error) => self.link_failed(called, error),
        }
    }

    /// The key of request of the last call of the terminal, `call`: one of its own each; none for a call
    /// that gives its key in its arguments.
    fn terminal_key(&self, call: &HostCall<'_>) -> Option<String> {
        let last = self.keyed.load(Ordering::Relaxed);
        let args = || serde_json::from_str::<Value>(call.args).unwrap_or_default();
        let given = call.name == t3dd_command::CALL_BY_NAME
            && args()[KEY_FIELD]
                .as_str()
                .is_some_and(|key| !key.is_empty());
        (!given).then(|| format!("{TERMINAL_KEY}{last}"))
    }

    /// The answer of `call`, a call of the terminal the host answered by `answer`. A call that waits for
    /// a person, on a host in front of which there is none, is decided by `decide`, the person at the
    /// terminal, as a call of the tool is: accepted, its own answer once it ran; refused, its
    /// cancellation; `None`, no one to ask: `answer`, whose request ends with the tool.
    pub(crate) fn confirmed_there(
        &self,
        call: &HostCall<'_>,
        answer: Vec<u8>,
        decide: &dyn Fn(&Value) -> Option<bool>,
    ) -> Vec<u8> {
        let Some(remote) = self.remote.as_ref().filter(|_| waits_for_a_person(&answer)) else {
            return answer;
        };
        let asked = serde_json::from_slice::<Value>(&answer).unwrap_or_default();
        let Some(token) = crate::local_gate::token_of(&asked) else {
            return answer;
        };
        let Some(approved) = decide(&asked) else {
            return answer;
        };
        let refused = |told: &[u8]| {
            WrittenEnvelope::read(told).is_none_or(|told| told.error_code().is_some())
        };
        let ended = remote.settle(approved, token).and_then(|told| {
            if refused(&told) {
                return Ok(told);
            }
            // Joined under its key to the call she answered: nothing runs twice.
            let key = self.terminal_key(call);
            let wait = remote.timeout();
            let again = ClientCall {
                wait_ms: t3dd_base::saturated_u32_of_u128(wait.as_millis()),
                request_key: key.as_deref(),
                ..ClientCall::new(call.name, call.args)
            };
            let end = remote.call_waiting(&again, wait, None)?;
            if !waits_for_a_person(&end) {
                return Ok(end);
            }
            // Asked anew: the host lost the key. What she accepted is never said not done.
            let (code, said) = if approved {
                (codes::TIMEOUT, &ACCEPTED_UNREAD)
            } else {
                (codes::CANCELLED, &REFUSED_THERE)
            };
            let command = vec![("command", call.name.to_owned())];
            Ok(self.refused(refusal_of(code, said, command)))
        });
        ended.unwrap_or_else(|error| self.link_failed(call.name, error))
    }

    /// The end of the change of project `call` began, `envelope` its answer: the editor opens its
    /// entry point again once the engine of the project serves, and is reached there. Looked at
    /// for as long as a call waits (`cli.call_timeout_ms`); past it, or once its client gives it up,
    /// the answer stays `pending`, which names what reads the end. The call is never sent again.
    fn change_followed(
        &self,
        remote: &RemoteHost,
        call: &HostCall<'_>,
        envelope: Vec<u8>,
    ) -> Vec<u8> {
        let begun = serde_json::from_slice::<Value>(&envelope).unwrap_or_default();
        if begun["hint_command"] != PROJECT_CHANGE {
            return envelope;
        }
        let asked = number_of(&begun["hint_args"][INVOCATION_FIELD]);
        let until = Instant::now() + remote.timeout();
        let read = ClientCall::new(PROJECT_CHANGE, "{}");
        while Instant::now() < until && !remote.is_cut() {
            let given_up = |flag: &AtomicBool| flag.load(std::sync::atomic::Ordering::Acquire);
            if call.cancelled.is_some_and(given_up) {
                break;
            }
            // Cut while the engine changes: looked at again.
            let end = remote.call(&read).ok();
            match end.and_then(|read| change_end(&read, asked)) {
                // Another project was asked since: the end of this one is not known.
                Some(ChangeEnd::Replaced) => break,
                Some(ChangeEnd::Open) => return change_done(begun).unwrap_or(envelope),
                Some(ChangeEnd::Failed { why, remedy }) => {
                    return self.refused(refusal_of(
                        HOST_PROJECT_NOT_OPENED,
                        &PROJECT_NOT_OPENED,
                        vec![("why", why), ("remedy", remedy)],
                    ));
                }
                None => std::thread::sleep(self.change_look),
            }
        }
        envelope
    }

    /// The envelope of a call the link did not carry to its answer.
    fn link_failed(&self, command: &str, error: LinkError) -> Vec<u8> {
        let command = command.to_owned();
        let error = match error {
            LinkError::Interrupted if changes_project(&command) => change_cut(command),
            LinkError::Interrupted => return self.interrupted(),
            LinkError::TimedOut => {
                refusal_of(codes::TIMEOUT, &NO_ANSWER, vec![("command", command)])
            }
            LinkError::TooLarge { bytes, most } => refusal_of(
                codes::LIMIT_EXCEEDED,
                &TOO_LONG,
                vec![
                    ("command", command),
                    ("bytes", bytes.to_string()),
                    ("most", most.to_string()),
                ],
            ),
            LinkError::Refused { code, message } => refusal_of(
                codes::REFUSED_BY_HOST,
                &REFUSED,
                vec![("command", command), ("code", code), ("message", message)],
            ),
            other => refusal_of(
                HOST_UNREACHABLE,
                &LOST,
                vec![("command", command), ("why", other.to_string())],
            ),
        };
        self.refused(error)
    }

    /// Without a host, the refusal of a call of the command `called`, which no registry of the
    /// tool knows.
    fn without_its_host(&self, called: &str) -> Option<Vec<u8>> {
        let refusal = self.no_host.as_ref()?;
        (!is_tool_domain(domain_of(called)) && self.asks(&mut self.merged(false), called).is_none())
            .then(|| self.refused(refusal.clone()))
    }

    /// The answer of `call` made here, `route` saying where it goes, through the command `called`
    /// it reaches with `called_args`: relayed to the host, or refused without a host; `None` for
    /// a call the gate of the tool's registry answers.
    fn answered_here(
        &self,
        route: Route,
        call: &HostCall<'_>,
        called: &str,
        called_args: &Value,
    ) -> Option<Vec<u8>> {
        match (route, &self.remote) {
            (Route::Host, Some(remote)) => Some(self.relay(remote, call, called, called_args)),
            _ => self.without_its_host(called),
        }
    }

    /// `call` sent where `route` says: the registry that answered a call before, for `job.wait`.
    pub(crate) fn call_on(&self, route: Route, call: &HostCall<'_>) -> Vec<u8> {
        let (called, called_args) = reached(call.name, call.args);
        self.answered_here(route, call, &called, &called_args)
            .unwrap_or_else(|| self.local.call(call))
    }
}

/// The answer of the call of `command`, which changes the project, cut by the link: under the code of
/// any call cut, what reads whether the change goes on in place of a call again.
fn change_cut(command: String) -> CommandError {
    refusal_of(
        t3dd_command::codes::LINK_INTERRUPTED,
        &CHANGE_CUT,
        vec![("command", command)],
    )
}

/// How a change of project ended.
#[derive(Debug, PartialEq)]
enum ChangeEnd {
    /// The project is open.
    Open,
    /// It did not open: why, and what to do about it.
    Failed { why: String, remedy: String },
    /// Another call asked another change since.
    Replaced,
}

/// The number `value` holds, a number of 64 bits written as a text.
fn number_of(value: &Value) -> Option<u64> {
    value
        .as_str()
        .map_or_else(|| value.as_u64(), |digits| digits.parse::<u64>().ok())
}

/// Whether the command `name` changes the project of an editor: its link is cut meanwhile.
fn changes_project(name: &str) -> bool {
    [PROJECT_OPEN, PROJECT_CREATE].contains(&name)
}

/// How the change of project the call `asked` began ended, as `read` ([`PROJECT_CHANGE`]) says it;
/// nothing while it goes on, or for an answer that does not say.
fn change_end(read: &[u8], asked: Option<u64>) -> Option<ChangeEnd> {
    let read = serde_json::from_slice::<Value>(read).ok()?;
    let result = &read["result"];
    let (state, error, remedy) = CHANGE_FIELDS;
    let (ready, closed, failed) = CHANGE_ENDS;
    let state = result[state].as_str()?;
    if number_of(&result[INVOCATION_FIELD]) != asked {
        return Some(ChangeEnd::Replaced);
    }
    match state {
        end if end == ready || end == closed => Some(ChangeEnd::Open),
        end if end == failed => {
            let why = result[error].as_str().unwrap_or_default().to_owned();
            let said = result[remedy].as_str().filter(|remedy| !remedy.is_empty());
            let remedy = said.unwrap_or(REMEDY_UNSAID).to_owned();
            Some(ChangeEnd::Failed { why, remedy })
        }
        _ => None,
    }
}

/// The envelope `begun`, `pending`, once what it began is done.
fn change_done(mut begun: Value) -> Option<Vec<u8>> {
    let fields = begun.as_object_mut()?;
    fields.insert(STATUS_FIELD.to_owned(), Status::Done.as_str().into());
    for hint in HINT_FIELDS {
        fields.remove(hint);
    }
    serde_json::to_vec(&begun).ok()
}

/// The envelope of a refusal made by the tool, of no call, written by `registry`.
pub(crate) fn refusal_envelope(registry: &Registry, error: CommandError) -> Vec<u8> {
    let mut envelope = Envelope::link_interrupted(InvocationId::NONE);
    envelope.error = Some(error);
    envelope.to_json(registry).into_bytes()
}

/// The catalogue of the host `host` with the commands of the tool's domains of `local` in place of
/// its own of those domains — `local` alone without a host —, and what each command asks of its
/// caller. A catalogue that cannot be read gives the other alone.
fn merge(local: Vec<u8>, host: Option<&[u8]>, generations: (u64, u64)) -> Merged {
    let commands_of = |bytes: &[u8]| -> Option<(Value, Vec<Value>)> {
        let mut catalog = serde_json::from_slice::<Value>(bytes).ok()?;
        let commands = take_catalog_commands(&mut catalog)?;
        Some((catalog, commands))
    };
    let tool_command = |command: &Value| is_tool_domain(domain_of(name_of(command)));
    let made_at = Instant::now();
    let Some((local_catalog, local_commands)) = commands_of(&local) else {
        return Merged {
            generations,
            made_at,
            host_unread: false,
            bytes: local,
            asks: HashMap::new(),
        };
    };
    let (mut catalog, commands, from_host) = match host.and_then(commands_of) {
        Some((catalog, host_commands)) => {
            let commands: Vec<Value> = host_commands
                .into_iter()
                .filter(|command| !tool_command(command))
                .chain(local_commands.into_iter().filter(tool_command))
                .collect();
            (catalog, commands, true)
        }
        None => (local_catalog, local_commands, false),
    };
    let asks = asks_of(&commands);
    let bytes = if from_host {
        catalog[Catalog::COMMANDS_KEY] = Value::Array(commands);
        serde_json::to_vec(&catalog).unwrap_or(local)
    } else {
        local
    };
    Merged {
        generations,
        made_at,
        host_unread: false,
        bytes,
        asks,
    }
}

/// The name of a command of a catalogue.
fn name_of(command: &Value) -> &str {
    CatalogCommand::name_of(command).unwrap_or_default()
}

/// What each command of `commands` asks of its caller: its class, and `admin`.
fn asks_of(commands: &[Value]) -> HashMap<String, Asks> {
    commands
        .iter()
        .filter_map(|command| {
            let read = CatalogCommand::read(command);
            let effect = read.effect.and_then(Effect::parse)?;
            Some((
                read.name.unwrap_or_default().to_owned(),
                Asks {
                    effect,
                    admin: read.admin,
                },
            ))
        })
        .collect()
}

impl McpHost for ToolHost {
    fn generation(&self) -> u64 {
        self.local
            .generation()
            .wrapping_add(self.remote.as_ref().map_or(0, RemoteHost::generation))
    }

    fn catalog(&self) -> Vec<u8> {
        self.merged(false).bytes.clone()
    }

    fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
        self.call_routed(call).1
    }

    fn call_value(&self, call: &HostCall<'_>) -> Value {
        if self.remote.is_none() && self.no_host.is_none() {
            return self.local.call_value(call);
        }
        let (called, called_args) = reached(call.name, call.args);
        let route = self.route_of(&called, &called_args);
        match self.answered_here(route, call, &called, &called_args) {
            Some(answer) => serde_json::from_slice(&answer).unwrap_or(Value::Null),
            None => self.local.call_value(call),
        }
    }

    fn call_cancelled(&self, cancelled: &AtomicBool) {
        self.local.call_cancelled(cancelled);
        if let Some(remote) = &self.remote {
            remote.cancel(cancelled);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tool_commands::HostListCommand;
    use t3dd_command::{CALL_BY_NAME, RUN_BATCH, SESSION_INFO};
    use t3dd_settings::commands::commands::{GetCommand, ListCommand, SetCommand};

    const LOCAL: &str = r#"{"format":"t3dd.catalog.v1","commands":[
        {"name":"session.info","effect":"observe"},
        {"name":"host.list","effect":"observe"}]}"#;
    const HOST: &str = r#"{"format":"t3dd.catalog.v1","fingerprint":"f","commands":[
        {"name":"session.info","effect":"observe"},
        {"name":"frame.step","effect":"control"},
        {"name":"command.call","effect":"observe"},
        {"name":"command.run_batch","effect":"edit"},
        {"name":"script.run","effect":"edit"},
        {"name":"scene.clear","effect":"destroy"},
        {"name":"link.connection.close","effect":"control","admin":true}]}"#;

    /// The merge keeps the host's commands and adds the tool's domains, each once.
    #[test]
    fn the_catalogue_merges_the_host_and_the_tool() -> Result<(), serde_json::Error> {
        let merged = merge(LOCAL.as_bytes().to_vec(), Some(HOST.as_bytes()), (1, 2));
        let read: Value = serde_json::from_slice(&merged.bytes)?;
        let names: Vec<&str> = read[Catalog::COMMANDS_KEY]
            .as_array()
            .map(|commands| {
                commands
                    .iter()
                    .filter_map(CatalogCommand::name_of)
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(
            names,
            [
                SESSION_INFO,
                "frame.step",
                CALL_BY_NAME,
                RUN_BATCH,
                "script.run",
                "scene.clear",
                "link.connection.close",
                HostListCommand::NAME
            ]
        );
        assert_eq!(read["fingerprint"], "f");
        assert_eq!(
            merged.asks.get("frame.step"),
            Some(&Asks {
                effect: Effect::Control,
                admin: false
            })
        );
        assert_eq!(
            merged
                .asks
                .get("link.connection.close")
                .map(|asks| asks.admin),
            Some(true)
        );
        Ok(())
    }

    /// A catalogue of the host that cannot be read leaves the tool's alone.
    #[test]
    fn an_unreadable_catalogue_of_the_host_leaves_the_tools() {
        let merged = merge(LOCAL.as_bytes().to_vec(), Some(b"not json"), (1, 2));
        assert_eq!(merged.bytes.as_slice(), LOCAL.as_bytes());
        assert_eq!(merged.asks.len(), 2, "the tool's own commands are read");
    }

    /// A catalogue of the host it could not read is not read again at each call, only once
    /// `cli.catalog_retry_ms` has passed; a new generation is read at once (C11, C4).
    #[test]
    fn a_catalogue_unread_waits_before_it_is_read_again() {
        let unread = Merged {
            host_unread: true,
            ..merge(LOCAL.as_bytes().to_vec(), None, (1, 2))
        };
        let long = Duration::from_secs(3_600);
        assert!(!unread.to_read_again((1, 2), long, false));
        assert!(!unread.to_read_again((1, 2), long, true));
        assert!(unread.to_read_again((1, 3), long, false));
        assert!(unread.to_read_again((1, 2), Duration::ZERO, false));
        let read = merge(LOCAL.as_bytes().to_vec(), None, (1, 2));
        assert!(!read.to_read_again((1, 2), Duration::ZERO, false));
        assert!(read.to_read_again((1, 2), Duration::ZERO, true));
    }

    /// Every command a relayed call holds is reached: a call by name of a call by name, the steps
    /// of a batch, the lines of a script given in its text (C2).
    #[test]
    fn every_command_a_call_holds_is_reached() -> Result<(), CommandError> {
        let mut names = Vec::new();
        let args = serde_json::json!({
            "name": RUN_BATCH,
            "args": {"steps": [
                {"name": "frame.step", "args": {}},
                {"name": CALL_BY_NAME, "args": {"name": "scene.clear", "args": {}}},
            ]},
        });
        reached_names(CALL_BY_NAME, &args, &mut names)?;
        assert_eq!(
            names,
            [
                CALL_BY_NAME,
                RUN_BATCH,
                "frame.step",
                CALL_BY_NAME,
                "scene.clear"
            ]
        );
        let script = serde_json::json!({
            "script": "{\"format\":\"t3dd.script.v1\",\"seed\":\"0123456789abcdef\"}\n{\"call\":\"scene.clear\",\"args\":{}}\n"
        });
        let mut lines = Vec::new();
        reached_names(SCRIPT_RUN, &script, &mut lines)?;
        assert!(lines.iter().any(|name| name == "scene.clear"), "{lines:?}");
        let by_path = serde_json::json!({ "path": "project:a.jsonl" });
        assert!(reached_names(SCRIPT_RUN, &by_path, &mut Vec::new()).is_err());
        // A script the tool cannot read is refused, never relayed unjudged.
        let unread = serde_json::json!({ "script": "not a script" });
        assert_eq!(
            reached_names(SCRIPT_RUN, &unread, &mut Vec::new())
                .err()
                .map(|error| error.code()),
            Some(codes::INVALID_ARGUMENTS)
        );
        Ok(())
    }

    /// What forgets work is found wherever a call holds it, and a dry run is told from a call. Fault
    /// posed: the texts not read → a line of a script that waits for a person unknown.
    #[test]
    fn what_forgets_work_is_found_in_what_a_call_holds() {
        let line = r#"{"call":"scene.open","args":{"discard":true}}"#;
        let script = serde_json::json!({ "script": format!("{{}}\n{line}\n") }).to_string();
        let step = r#"{"steps":[{"name":"scene.open","args":{"discard":true}}]}"#;
        for args in [r#"{"discard":true}"#, r#"{"discard":null}"#, step, &script] {
            assert!(forgets_work(args), "{args}");
        }
        for args in ["{}", r#"{"discard":false}"#, r#"{"name":"discard"}"#] {
            assert!(!forgets_work(args), "{args}");
        }
        assert!(is_dry_run(r#"{"name":"scene.open","dry_run":true}"#));
        assert!(!is_dry_run(r#"{"dry_run":false}"#));
    }

    /// A read waits what its caller asks, never past the delay of a call; asked nothing, that whole
    /// delay. Fault this test is made to see: that delay whatever is asked.
    #[test]
    fn a_read_waits_no_longer_than_its_caller_asks() {
        let most = Duration::from_secs(50);
        for (args, wait) in [
            (
                r#"{"name":"editor.capture","wait_ms":40}"#,
                Duration::from_millis(40),
            ),
            (r#"{"id":"0v1","wait_ms":0}"#, Duration::ZERO),
            (r#"{"id":"0v1","wait_ms":90000}"#, most),
            (r#"{"name":"editor.capture"}"#, most),
            ("{}", most),
        ] {
            assert_eq!(read_wait(args, most), wait, "{args}");
        }
    }

    /// A gate of tests that answers every call `done`.
    struct Done;

    impl McpHost for Done {
        fn generation(&self) -> u64 {
            1
        }
        fn catalog(&self) -> Vec<u8> {
            LOCAL.as_bytes().to_vec()
        }
        fn call(&self, _call: &HostCall<'_>) -> Vec<u8> {
            br#"{"format":"t3dd.result.v1","status":"done"}"#.to_vec()
        }
    }

    /// A tool whose gate is [`Done`], its surface granted `grants`.
    fn tool_of(grants: Grants) -> Result<ToolHost, String> {
        let registry = Arc::new(t3dd_command::test_support::surface_modules::registry(
            &[],
            None,
        )?);
        Ok(ToolHost::new(
            Box::new(Done),
            registry,
            None,
            Some(Arc::new(move || grants)),
            &CliSettings::default(),
            None,
        ))
    }

    /// A call of a terminal that a person must confirm waits for her answer: the tool ends with it, and
    /// its connection takes the request away. Her own answer, given from a terminal, is taken as
    /// before. Faults posed: the scopes of the terminal not said → refused at once, nothing left for
    /// her to accept; said for her answer too → she may not give it.
    #[test]
    fn a_call_of_a_terminal_waits_for_the_person_in_front_of_the_host()
    -> t3dd_base::test_support::Outcome {
        use crate::remote::tests::{Served, answered_by_person, token_shown};
        use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, TestFolder, until_within};
        use t3dd_command::test_support::unsaved_work::scenes;
        use t3dd_command::{CONFIRMATION_REJECT, CORE_SET, test_support::test_registry};
        let folder = TestFolder::new("cli-terminal-waits");
        let served = Served::open(folder.path(), &[&scenes::SET])?;
        served.registry.say_unsaved_work(Some(1));
        served.registry.show_confirmations(Box::new(|| {}));
        let terminal = || -> t3dd_base::test_support::Outcome<ToolHost> {
            let identity = t3dd_link::ClientIdentity {
                terminal: true,
                ..t3dd_link::ClientIdentity::default()
            };
            let at = served.announcement.clone();
            let remote = RemoteHost::attach(at, identity, TEST_WAIT_LIMIT)?;
            let registry = Arc::new(test_registry(&[&CORE_SET], Vec::new())?);
            let (cli, remote) = (CliSettings::default(), Some(remote));
            Ok(ToolHost::new(
                Box::new(Done),
                registry,
                remote,
                None,
                &cli,
                None,
            ))
        };
        let (asking, answering) = (terminal()?, terminal()?);
        let mut person = served.person()?;
        let opens = HostCall::new("session.scene.open", r#"{"discard":true}"#);
        let said = waits_there(7, Duration::from_secs(300));
        assert!(said.contains("host 7") && said.contains("300 s"), "{said}");
        std::thread::scope(|scope| {
            let asked = scope.spawn(|| asking.call(&opens));
            let mut token = None;
            let shown = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                token = token_shown(&mut person);
                token.is_some()
            });
            assert!(shown, "no request came");
            let args = serde_json::json!({ "token": token }).to_string();
            let answer = answering.call(&HostCall::new(CONFIRMATION_REJECT, &args));
            let answer = serde_json::from_slice::<Value>(&answer).unwrap_or_default();
            let taken = answer["status"] == "done";
            // So that the call ends, whatever became of that answer.
            let _ended = taken || answered_by_person(&mut person, CONFIRMATION_REJECT);
            let end = asked.join().unwrap_or_default();
            let end = String::from_utf8_lossy(&end).into_owned();
            assert!(taken, "{answer}");
            assert!(end.contains(codes::CANCELLED.as_str()), "{end}");
        });
        served.stop();
        Ok(())
    }

    /// In front of a host that shows its requests to nobody, the person at the terminal decides on its
    /// call: accepted, the call runs once and its own answer comes back; refused, it is cancelled; no
    /// one to ask, nothing is done. Fault this test is made to see: the question never asked → the
    /// token given is dead as the tool ends.
    #[test]
    fn the_person_at_the_terminal_decides_when_nobody_is_in_front_of_the_host()
    -> t3dd_base::test_support::Outcome {
        use crate::remote::tests::Served;
        use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, TestFolder, until_within};
        use t3dd_command::test_support::{TestServiceLot, test_registry, unsaved_work::scenes};
        let folder = TestFolder::new("cli-terminal-decides");
        let served = Served::open(folder.path(), &[&scenes::SET])?;
        let mut lot = TestServiceLot::open(&served.registry)?;
        served.registry.say_unsaved_work(Some(1));
        let identity = t3dd_link::ClientIdentity {
            terminal: true,
            ..t3dd_link::ClientIdentity::default()
        };
        let remote = RemoteHost::attach(served.announcement.clone(), identity, TEST_WAIT_LIMIT)?;
        let tool = ToolHost::new(
            Box::new(Done),
            Arc::new(test_registry(&[&t3dd_command::CORE_SET], Vec::new())?),
            Some(remote),
            None,
            &CliSettings::default(),
            None,
        );
        let opens = HostCall::new("session.scene.open", r#"{"discard":true}"#);
        let decided = |decision: Option<bool>| {
            let asked = tool.call(&opens);
            assert!(waits_for_a_person(&asked), "a person is asked");
            let end = tool.confirmed_there(&opens, asked, &|asked| {
                assert!(asked["error"]["details"]["plan"].is_string(), "{asked}");
                decision
            });
            serde_json::from_slice::<Value>(&end).unwrap_or_default()
        };
        let needs = codes::NEEDS_CONFIRMATION.as_str();
        let left = decided(None);
        assert_eq!(left["error"]["code"], needs);
        // As a script reads it, whole: the plan is there, nothing of a request that ends with the tool.
        let left = crate::entry::without_its_request(left.to_string().as_bytes(), "ask again");
        assert!(waits_for_a_person(&left), "still read as an answer");
        let left = serde_json::from_slice::<Value>(&left).unwrap_or_default();
        assert!(left["error"]["details"]["plan"].is_string(), "{left}");
        assert_eq!(left["error"]["hint"], "ask again");
        for dead in ["token", "t3dd confirm", "confirmation.approve"] {
            assert!(!left.to_string().contains(dead), "{dead}: {left}");
        }
        assert_eq!(
            decided(Some(false))["error"]["code"],
            codes::CANCELLED.as_str()
        );
        assert_eq!(lot.run_boundary(&served.registry), 0, "nothing ran");
        let accepted = std::thread::scope(|scope| {
            let accepted = scope.spawn(|| decided(Some(true)));
            let mut runs = 0;
            let ended = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                runs += lot.run_boundary(&served.registry);
                accepted.is_finished()
            });
            assert!(ended, "no answer came");
            assert_eq!(runs, 1, "run once");
            accepted.join().unwrap_or_default()
        });
        assert_eq!(accepted["status"], "done", "{accepted}");
        // A host that keeps no key asks anew: what she accepted is never said not done, nor what
        // she refused said accepted.
        for (approved, code) in [(false, codes::CANCELLED), (true, codes::TIMEOUT)] {
            let asked = tool.call(&opens);
            let end = tool.confirmed_there(&opens, asked, &|_| {
                tool.keyed.fetch_add(1, Ordering::Relaxed);
                Some(approved)
            });
            let end = serde_json::from_slice::<Value>(&end).unwrap_or_default();
            assert_eq!(end["error"]["code"], code.as_str(), "{end}");
        }
        tool.close();
        served.stop();
        Ok(())
    }

    /// A change of project cut by the link says what reads its state; any other call cut is worth
    /// calling again. Fault posed: every call cut answered alike → no reader named.
    #[test]
    fn a_change_of_project_cut_names_what_reads_it() -> Result<(), String> {
        let tool = tool_of(Grants::NONE)?;
        let cut = |command: &str| {
            let envelope = tool.link_failed(command, LinkError::Interrupted);
            let read = serde_json::from_slice::<Value>(&envelope).unwrap_or_default();
            read["error"].clone()
        };
        let (change, other) = (cut(PROJECT_OPEN), cut("frame.step"));
        assert_eq!(cut(PROJECT_CREATE)["hint"], change["hint"]);
        for error in [&change, &other] {
            assert_eq!(error["code"], "link.interrupted", "{error}");
        }
        let names = |error: &Value| {
            let hint = error["hint"].as_str();
            hint.is_some_and(|hint| hint.contains(PROJECT_CHANGE))
        };
        assert!(names(&change) && !names(&other), "{change} {other}");
        Ok(())
    }

    /// The code of the error of a relayed call judged by `grants`, with `HOST` as the catalogue
    /// of the host.
    fn judged_code(grants: Grants, name: &str, args: &Value) -> Result<Option<String>, String> {
        let host = tool_of(grants)?;
        *host.merged.locked() = Some(Arc::new(merge(
            LOCAL.as_bytes().to_vec(),
            Some(HOST.as_bytes()),
            (1, 0),
        )));
        Ok(host
            .judged(name, args)
            .err()
            .map(|error| error.code().as_str().to_owned()))
    }

    /// A read-only surface cannot reach a command of another class by a call by name, a batch
    /// or a script; a class under confirmation asks for a person, never a refusal; a command of
    /// no class known is refused (C2, C3, C4).
    #[test]
    fn a_relayed_call_is_judged_through_what_it_holds() -> Result<(), String> {
        let read_only = Grants::NONE
            .grant(Effect::Observe)
            .under_confirmation(Effect::Destroy);
        let nested =
            serde_json::json!({"name": CALL_BY_NAME, "args": {"name": "frame.step", "args": {}}});
        assert_eq!(
            judged_code(read_only, CALL_BY_NAME, &nested)?.as_deref(),
            Some("command.permission_denied")
        );
        let batch = serde_json::json!({"steps": [{"name": "scene.clear", "args": {}}]});
        let edit = read_only.grant(Effect::Edit);
        assert_eq!(
            judged_code(edit, RUN_BATCH, &batch)?.as_deref(),
            Some("command.needs_confirmation")
        );
        assert_eq!(
            judged_code(read_only, "no.such.command", &Value::Null)?.as_deref(),
            Some("command.permission_denied")
        );
        assert_eq!(judged_code(read_only, SESSION_INFO, &Value::Null)?, None);
        Ok(())
    }

    /// A change of project ends as the editor says: done once its engine serves, refused with its
    /// reason when it does not start; nothing while it goes on; the change another call asked since is
    /// never taken for it. Faults posed: `reading` taken for an end → a program told the project open
    /// before it is; a failure taken for a success; the number of the call not read → the project a
    /// person went back to said to be the one asked; the remedy not read → the advice of the editor
    /// lost on the way.
    #[test]
    fn a_change_of_project_ends_as_the_editor_says() {
        let answered = |state: &str, error: &str, invocation: &str| {
            let read = serde_json::json!({"format": t3dd_command::RESULT_FORMAT, "status": "done",
                "result": {"state": state, "error": error, "invocation": invocation}});
            change_end(read.to_string().as_bytes(), Some(1))
        };
        let read = |state: &str, error: &str| answered(state, error, "1");
        for going_on in ["reading", "stopping", "starting"] {
            assert_eq!(read(going_on, ""), None, "{going_on}");
        }
        assert_eq!(read("ready", ""), Some(ChangeEnd::Open));
        assert_eq!(
            read("closed", ""),
            Some(ChangeEnd::Open),
            "opened in another"
        );
        let failed = |remedy: &str| ChangeEnd::Failed {
            why: "no disk".to_owned(),
            remedy: remedy.to_owned(),
        };
        assert_eq!(read("failed", "no disk"), Some(failed(REMEDY_UNSAID)));
        let advised = serde_json::json!({"format": t3dd_command::RESULT_FORMAT, "status": "done",
            "result": {"state": "failed", "error": "no disk", "remedy": "plug it in",
                "invocation": "1"}});
        assert_eq!(
            change_end(advised.to_string().as_bytes(), Some(1)),
            Some(failed("plug it in"))
        );
        let (why, remedy) = ("no disk".to_owned(), "plug it in".to_owned());
        let refused = refusal_of(
            HOST_PROJECT_NOT_OPENED,
            &PROJECT_NOT_OPENED,
            vec![("why", why), ("remedy", remedy)],
        );
        let tool = tool_of(Grants::NONE).unwrap_or_else(|why| panic!("{why}"));
        let refused = String::from_utf8_lossy(&tool.refused(refused)).into_owned();
        for said in ["no disk", "plug it in", PROJECT_CHANGE, PROJECT_OPEN] {
            assert!(refused.contains(said), "{said}: {refused}");
        }
        assert_eq!(answered("ready", "", "2"), Some(ChangeEnd::Replaced));
        assert_eq!(change_end(b"cut", Some(1)), None);
        let begun = serde_json::json!({"format": t3dd_command::RESULT_FORMAT, "status": "pending",
            "invocation": "0000000000000001", "hint": "read it", "hint_command": PROJECT_CHANGE,
            "hint_args": {"invocation": "1"}});
        let done = change_done(begun).unwrap_or_default();
        assert_eq!(
            serde_json::from_slice::<Value>(&done).unwrap_or_default(),
            serde_json::json!({"format": t3dd_command::RESULT_FORMAT, "status": "done",
                "invocation": "0000000000000001"})
        );
    }

    /// The settings of the tool's surfaces are read by the tool, whatever host it is attached
    /// to; any other setting by the host.
    #[test]
    fn the_settings_of_the_surfaces_stay_with_the_tool() {
        let names = serde_json::json!({"names": ["mcp.grants", "cli.output"]});
        assert!(tool_setting_call(GetCommand::NAME, &names));
        let mixed = serde_json::json!({"names": ["mcp.grants", "frame.rate"]});
        assert!(!tool_setting_call(GetCommand::NAME, &mixed));
        let one = serde_json::json!({"name": "http.port", "value": "0"});
        assert!(tool_setting_call(SetCommand::NAME, &one));
        assert!(!tool_setting_call(ListCommand::NAME, &Value::Null));
        let (name, args) = reached(
            CALL_BY_NAME,
            r#"{"name":"setting.set","args":{"name":"utcp.templates","value":"[]"}}"#,
        );
        assert!(tool_setting_call(&name, &args));
    }
}
